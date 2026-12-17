//! Framebuffers: an opaque linear-RGB [`Canvas`] and premultiplied-RGBA
//! [`Sprite`]s (rendered bodies) that get composited onto it.
//!
//! Premultiplied alpha lets one sprite carry both opaque content (a planet
//! disk, alpha 1) and pure additive light (an atmosphere halo, alpha 0).

use rayon::prelude::*;

use crate::color::Color;
use crate::rng::hash32;

/// Opaque image in linear RGB.
#[derive(Clone)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
}

impl Canvas {
    pub fn new(width: usize, height: usize, background: Color) -> Self {
        Self {
            width,
            height,
            pixels: vec![background; width * height],
        }
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            None
        } else {
            Some(y as usize * self.width + x as usize)
        }
    }

    /// Alpha-blends `c` over pixel `(x, y)`.
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: Color, alpha: f32) {
        if let Some(i) = self.index(x, y) {
            let p = &mut self.pixels[i];
            *p = p.lerp(c, alpha.clamp(0.0, 1.0));
        }
    }

    /// Adds light to pixel `(x, y)`.
    #[inline]
    pub fn add(&mut self, x: i32, y: i32, c: Color) {
        if let Some(i) = self.index(x, y) {
            let p = &mut self.pixels[i];
            *p = *p + c;
        }
    }

    /// Composites a premultiplied sprite with its top-left corner at `(x0, y0)`.
    pub fn composite(&mut self, sprite: &Sprite, x0: i32, y0: i32) {
        let (w, h) = (self.width as i32, self.height as i32);
        let sx0 = (-x0).max(0);
        let sx1 = (w - x0).min(sprite.width as i32);
        let sy0 = (-y0).max(0);
        let sy1 = (h - y0).min(sprite.height as i32);
        if sx0 >= sx1 || sy0 >= sy1 {
            return;
        }
        for sy in sy0..sy1 {
            let dst_row = (y0 + sy) as usize * self.width;
            let src_row = sy as usize * sprite.width;
            for sx in sx0..sx1 {
                let s = sprite.pixels[src_row + sx as usize];
                let d = &mut self.pixels[dst_row + (x0 + sx) as usize];
                let k = 1.0 - s[3];
                *d = Color::new(s[0] + d.r * k, s[1] + d.g * k, s[2] + d.b * k);
            }
        }
    }

    /// Composites a sprite centered on `(cx, cy)` (pixel coordinates).
    pub fn composite_centered(&mut self, sprite: &Sprite, cx: f32, cy: f32) {
        let x0 = (cx - sprite.width as f32 * 0.5).round() as i32;
        let y0 = (cy - sprite.height as f32 * 0.5).round() as i32;
        self.composite(sprite, x0, y0);
    }

    /// Composites a sprite resampled to `size` pixels (its width), centered on
    /// `(cx, cy)`, with area-averaged filtering and a brightness `tint`.
    pub fn composite_scaled(&mut self, sprite: &Sprite, cx: f32, cy: f32, size: f32, tint: f32) {
        if size <= 0.0 || sprite.width == 0 {
            return;
        }
        let k = sprite.width as f32 / size; // source pixels per destination pixel
        let dst_h = sprite.height as f32 / k;
        let left = cx - size * 0.5;
        let top = cy - dst_h * 0.5;
        let taps = (k.ceil() as usize).clamp(1, 6);
        let inv_taps = 1.0 / taps as f32;
        let norm = inv_taps * inv_taps;
        let x0 = left.floor().max(0.0) as i32;
        let x1 = ((left + size).ceil() as i32).min(self.width as i32);
        let y0 = top.floor().max(0.0) as i32;
        let y1 = ((top + dst_h).ceil() as i32).min(self.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                let mut acc = [0.0f32; 4];
                for j in 0..taps {
                    let fy = py as f32 + (j as f32 + 0.5) * inv_taps;
                    for i in 0..taps {
                        let fx = px as f32 + (i as f32 + 0.5) * inv_taps;
                        let s = sprite.sample_bilinear((fx - left) * k, (fy - top) * k);
                        for c in 0..4 {
                            acc[c] += s[c];
                        }
                    }
                }
                let a = acc[3] * norm;
                if a <= 0.0 && acc[0] <= 0.0 {
                    continue;
                }
                let d = &mut self.pixels[py as usize * self.width + px as usize];
                let keep = 1.0 - a;
                let s = norm * tint;
                *d = Color::new(acc[0] * s + d.r * keep, acc[1] * s + d.g * keep, acc[2] * s + d.b * keep);
            }
        }
    }

    /// Anti-aliased line segment (capsule) of the given width.
    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Color, alpha: f32) {
        let hw = width * 0.5;
        let pad = hw + 1.0;
        let bx0 = (x0.min(x1) - pad).floor().max(0.0) as i32;
        let bx1 = ((x0.max(x1) + pad).ceil() as i32).min(self.width as i32);
        let by0 = (y0.min(y1) - pad).floor().max(0.0) as i32;
        let by1 = ((y0.max(y1) + pad).ceil() as i32).min(self.height as i32);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = dx * dx + dy * dy;
        for py in by0..by1 {
            for px in bx0..bx1 {
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                let t = if len2 > 0.0 {
                    (((cx - x0) * dx + (cy - y0) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (ex, ey) = (cx - (x0 + t * dx), cy - (y0 + t * dy));
                let cover = (hw + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(px, py, c, cover * alpha);
                }
            }
        }
    }

    /// Anti-aliased polyline of the given width. Joints are not blended twice:
    /// each pixel takes the coverage of its nearest segment.
    pub fn polyline(&mut self, pts: &[(f32, f32)], width: f32, c: Color, alpha: f32) {
        if pts.len() < 2 {
            return;
        }
        let hw = width * 0.5;
        let pad = hw + 1.0;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in pts {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let bx0 = (x0 - pad).floor().max(0.0) as i32;
        let by0 = (y0 - pad).floor().max(0.0) as i32;
        let bx1 = ((x1 + pad).ceil() as i32).min(self.width as i32);
        let by1 = ((y1 + pad).ceil() as i32).min(self.height as i32);
        if bx1 <= bx0 || by1 <= by0 {
            return;
        }
        let bw = (bx1 - bx0) as usize;
        let mut cover = vec![0.0f32; bw * (by1 - by0) as usize];
        for seg in pts.windows(2) {
            let ((ax, ay), (bx, by)) = (seg[0], seg[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let len2 = dx * dx + dy * dy;
            let sx0 = ((ax.min(bx) - pad).floor() as i32).max(bx0);
            let sx1 = ((ax.max(bx) + pad).ceil() as i32).min(bx1);
            let sy0 = ((ay.min(by) - pad).floor() as i32).max(by0);
            let sy1 = ((ay.max(by) + pad).ceil() as i32).min(by1);
            for py in sy0..sy1 {
                let row = (py - by0) as usize * bw;
                for px in sx0..sx1 {
                    let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let t = if len2 > 0.0 {
                        (((cx - ax) * dx + (cy - ay) * dy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let (ex, ey) = (cx - (ax + t * dx), cy - (ay + t * dy));
                    let k = (hw + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                    let cell = &mut cover[row + (px - bx0) as usize];
                    *cell = cell.max(k);
                }
            }
        }
        for py in by0..by1 {
            let row = (py - by0) as usize * bw;
            for px in bx0..bx1 {
                let k = cover[row + (px - bx0) as usize];
                if k > 0.0 {
                    self.blend(px, py, c, k * alpha);
                }
            }
        }
    }

    /// Anti-aliased filled disc of radius `r` (a dot).
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Color, alpha: f32) {
        self.line(cx, cy, cx, cy, r * 2.0, c, alpha);
    }

    /// Anti-aliased filled polygon (even-odd rule, 4x4 coverage samples).
    /// Meant for small shapes such as markers.
    pub fn fill_polygon(&mut self, pts: &[(f32, f32)], c: Color, alpha: f32) {
        if pts.len() < 3 {
            return;
        }
        let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let x0 = min_x.floor().max(0.0) as i32;
        let x1 = (max_x.ceil() as i32).min(self.width as i32);
        let y0 = min_y.floor().max(0.0) as i32;
        let y1 = (max_y.ceil() as i32).min(self.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                let mut inside = 0;
                for j in 0..4 {
                    for i in 0..4 {
                        let sx = px as f32 + (i as f32 + 0.5) / 4.0;
                        let sy = py as f32 + (j as f32 + 0.5) / 4.0;
                        if point_in_polygon(sx, sy, pts) {
                            inside += 1;
                        }
                    }
                }
                if inside > 0 {
                    self.blend(px, py, c, alpha * inside as f32 / 16.0);
                }
            }
        }
    }

    /// Converts to 8-bit sRGB, optionally with triangular dithering (avoids
    /// banding in dark gradients such as nebulas and glows).
    pub fn to_rgb8(&self, dither: bool) -> Vec<u8> {
        let mut out = vec![0u8; self.width * self.height * 3];
        out.par_chunks_mut(self.width * 3)
            .zip(self.pixels.par_chunks(self.width))
            .enumerate()
            .for_each(|(y, (orow, prow))| {
                for (x, c) in prow.iter().enumerate() {
                    let s = c.to_srgb();
                    let d = if dither { dither_noise(x, y) } else { 0.0 };
                    for k in 0..3 {
                        orow[x * 3 + k] = (s[k] * 255.0 + d + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
            });
        out
    }
}

#[inline]
fn point_in_polygon(x: f32, y: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Triangular-distributed dither in `[-1, 1]` LSB, stable per pixel.
#[inline]
fn dither_noise(x: usize, y: usize) -> f32 {
    let h = hash32((x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ 0x2545_F491);
    let a = (h & 0xFFFF) as f32 / 65535.0;
    let b = (h >> 16) as f32 / 65535.0;
    a - b
}

/// Premultiplied linear RGBA image.
#[derive(Clone)]
pub struct Sprite {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 4]>,
}

impl Sprite {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    /// Box-filter downsample by an integer factor (supersampling resolve).
    pub fn downsample(&self, factor: usize) -> Sprite {
        if factor <= 1 {
            return self.clone();
        }
        let (w, h) = (self.width / factor, self.height / factor);
        let mut out = Sprite::new(w, h);
        let inv = 1.0 / (factor * factor) as f32;
        out.pixels.par_chunks_mut(w.max(1)).enumerate().for_each(|(y, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let mut acc = [0.0f32; 4];
                for sy in 0..factor {
                    let base = (y * factor + sy) * self.width + x * factor;
                    for p in &self.pixels[base..base + factor] {
                        for c in 0..4 {
                            acc[c] += p[c];
                        }
                    }
                }
                *o = acc.map(|v| v * inv);
            }
        });
        out
    }

    /// Bilinear sample at continuous pixel coordinates (pixel centers at +0.5).
    /// Outside the sprite is transparent.
    #[inline]
    pub fn sample_bilinear(&self, x: f32, y: f32) -> [f32; 4] {
        let fx = x - 0.5;
        let fy = y - 0.5;
        let x0 = fx.floor();
        let y0 = fy.floor();
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let get = |ix: i32, iy: i32| -> [f32; 4] {
            if ix < 0 || iy < 0 || ix as usize >= self.width || iy as usize >= self.height {
                [0.0; 4]
            } else {
                self.pixels[iy as usize * self.width + ix as usize]
            }
        };
        let (a, b, c, d) = (get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bot = c[i] + (d[i] - c[i]) * tx;
            top + (bot - top) * ty
        })
    }

    /// Converts to straight-alpha 8-bit sRGBA. Additive light (premultiplied
    /// color above alpha, e.g. atmosphere halos) is folded into alpha so the
    /// result is exact when composited over black.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.width * self.height * 4];
        out.par_chunks_mut(4).zip(self.pixels.par_iter()).for_each(|(o, p)| {
            let on_black = Color::new(p[0], p[1], p[2]).to_srgb().map(|v| v.clamp(0.0, 1.0));
            let alpha = p[3].max(on_black[0]).max(on_black[1]).max(on_black[2]).min(1.0);
            if alpha <= 0.0 {
                return;
            }
            for k in 0..3 {
                o[k] = ((on_black[k] / alpha).min(1.0) * 255.0 + 0.5) as u8;
            }
            o[3] = (alpha * 255.0 + 0.5) as u8;
        });
        out
    }

    /// Flattens onto an opaque canvas.
    pub fn flatten(&self, background: Color) -> Canvas {
        let mut c = Canvas::new(self.width, self.height, background);
        c.composite(self, 0, 0);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_over_and_additive() {
        let mut c = Canvas::new(2, 1, Color::gray(0.5));
        let mut s = Sprite::new(2, 1);
        s.pixels[0] = [1.0, 0.0, 0.0, 1.0]; // opaque red
        s.pixels[1] = [0.1, 0.1, 0.1, 0.0]; // pure additive
        c.composite(&s, 0, 0);
        assert_eq!(c.pixels[0], Color::new(1.0, 0.0, 0.0));
        assert!((c.pixels[1].r - 0.6).abs() < 1e-6);
    }

    #[test]
    fn composite_clips_out_of_bounds() {
        let mut c = Canvas::new(4, 4, Color::BLACK);
        let mut s = Sprite::new(3, 3);
        s.pixels.iter_mut().for_each(|p| *p = [1.0, 1.0, 1.0, 1.0]);
        c.composite(&s, -2, 3);
        c.composite(&s, 10, 10);
        let lit = c.pixels.iter().filter(|p| p.r > 0.0).count();
        assert_eq!(lit, 1);
    }

    #[test]
    fn downsample_averages() {
        let mut s = Sprite::new(2, 2);
        s.pixels[0] = [1.0, 1.0, 1.0, 1.0];
        let d = s.downsample(2);
        assert_eq!(d.pixels[0], [0.25; 4]);
    }

    #[test]
    fn line_covers_pixels() {
        let mut c = Canvas::new(20, 5, Color::BLACK);
        c.line(2.0, 2.5, 18.0, 2.5, 2.0, Color::WHITE, 1.0);
        assert!(c.pixels[2 * 20 + 10].r > 0.9);
        assert_eq!(c.pixels[10].r, 0.0);
    }

    #[test]
    fn rgba_conversion_keeps_halo_light() {
        let mut s = Sprite::new(1, 1);
        s.pixels[0] = [0.05, 0.05, 0.05, 0.0];
        let px = s.to_rgba8();
        assert!(px[3] > 0, "additive light must become visible alpha");
    }
}
