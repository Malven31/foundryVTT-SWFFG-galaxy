//! Background stars: gaussian splats with a heavy-tailed brightness
//! distribution and stellar color tints.

use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::rng::{derive_seed, Rng};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct StarfieldParams {
    pub seed: u64,
    /// Stars per (image height)² of area, so the look does not depend on resolution.
    pub density: f32,
    /// Peak brightness of ordinary stars.
    pub brightness: f32,
    /// Fraction of bright, slightly glowing stars.
    pub bright_fraction: f32,
    /// Star size multiplier.
    pub size: f32,
    /// 0 = all white, 1 = full stellar color range.
    pub color_variation: f32,
}

impl Default for StarfieldParams {
    fn default() -> Self {
        Self {
            seed: 0,
            density: 2000.0,
            brightness: 0.5,
            bright_fraction: 0.01,
            size: 1.0,
            color_variation: 0.5,
        }
    }
}

/// Stellar tints from hot blue to cool orange (sRGB).
const TINTS: [(f32, f32, f32); 5] = [
    (0.61, 0.69, 1.0),
    (0.79, 0.84, 1.0),
    (1.0, 0.96, 0.92),
    (1.0, 0.82, 0.63),
    (1.0, 0.71, 0.42),
];

/// Draws the starfield. `units` = pixels per unit (image height / 1000).
pub fn render(canvas: &mut Canvas, p: &StarfieldParams, units: f32) {
    if p.density <= 0.0 || p.brightness <= 0.0 {
        return;
    }
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let count = (p.density * w / h).round() as usize;
    let mut rng = Rng::new(derive_seed(p.seed, 9));
    let sigma = (0.16 * units * p.size).max(0.42);
    for _ in 0..count {
        let x = rng.f32() * w;
        let y = rng.f32() * h;
        let bright = rng.chance(p.bright_fraction);
        let b = if bright {
            p.brightness * rng.range(1.2, 2.6)
        } else {
            p.brightness * (0.04 + 0.96 * rng.f32().powf(3.5))
        };
        let (r, g, bl) = *rng.pick(&TINTS);
        let tint = Color::WHITE.lerp(Color::from_srgb(r, g, bl), p.color_variation.clamp(0.0, 1.0) * rng.f32());
        let s = if bright { sigma * 1.6 } else { sigma };
        splat(canvas, x, y, s, tint * b);
        if bright {
            splat(canvas, x, y, s * 4.0, tint * (b * 0.04));
        }
    }
}

/// Adds a gaussian of peak `c` centered at `(x, y)`.
fn splat(canvas: &mut Canvas, x: f32, y: f32, sigma: f32, c: Color) {
    let r = (sigma * 3.0).ceil() as i32;
    let inv = 1.0 / (2.0 * sigma * sigma);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    for dy in -r..=r {
        for dx in -r..=r {
            let (px, py) = (ix + dx, iy + dy);
            let (ex, ey) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
            let wgt = (-(ex * ex + ey * ey) * inv).exp();
            if wgt > 1e-3 {
                canvas.add(px, py, c * wgt);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_scales_with_aspect_not_resolution() {
        let p = StarfieldParams::default();
        let count = |w: usize, h: usize| {
            let mut c = Canvas::new(w, h, Color::BLACK);
            render(&mut c, &p, h as f32 / 1000.0);
            c.pixels.iter().filter(|px| px.max_channel() > 0.05).count() as f32 / (w * h) as f32
        };
        // Same aspect ratio, different resolution: lit-pixel fraction shrinks
        // with resolution because star count is per image, not per pixel.
        assert!(count(400, 200) > count(800, 400));
    }
}
