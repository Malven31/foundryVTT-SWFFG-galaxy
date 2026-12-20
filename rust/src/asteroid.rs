//! Asteroids: irregular rocks ray-marched from a noise-displaced sphere, and
//! asteroid belts scattered from a small library of pre-rendered variants
//! (rendering each rock individually would be wasted work at belt sizes).

use crate::par::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

use crate::canvas::{Canvas, Sprite};
use crate::color::Color;
use crate::math::{lerp, smoothstep, Mat3, OrbitArc, Vec3};
use crate::noise::Noise;
use crate::planet::Lighting;
use crate::rng::{derive_seed, Rng};

/// Appearance of a single asteroid.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AsteroidParams {
    pub seed: u64,
    pub color: Color,
    /// Albedo mottling (0..1).
    pub color_variation: f32,
    /// Large-scale shape deformation.
    pub lumpiness: f32,
    /// Small-scale surface roughness.
    pub roughness: f32,
    /// Stretch along one axis (1 = roughly round).
    pub elongation: f32,
    /// Crater density (0..1).
    pub craters: f32,
    /// Strength of the shadows lumps and crater rims cast on the rock (0..1).
    pub shadows: f32,
}

impl Default for AsteroidParams {
    fn default() -> Self {
        Self {
            seed: 0,
            color: Color::hex("#a29d96").expect("valid color"),
            color_variation: 0.4,
            lumpiness: 0.35,
            roughness: 0.06,
            elongation: 1.35,
            craters: 0.45,
            shadows: 1.0,
        }
    }
}

struct Shape {
    shape: Noise,
    detail: Noise,
    crater: Noise,
    albedo: Noise,
    lump: f32,
    rough: f32,
    craters: f32,
    stretch: f32,
}

impl Shape {
    fn new(p: &AsteroidParams) -> Self {
        Self {
            shape: Noise::new(derive_seed(p.seed, 1)),
            detail: Noise::new(derive_seed(p.seed, 2)),
            crater: Noise::new(derive_seed(p.seed, 4)),
            albedo: Noise::new(derive_seed(p.seed, 5)),
            lump: p.lumpiness.max(0.0),
            rough: p.roughness.max(0.0),
            craters: p.craters.clamp(0.0, 1.0),
            stretch: p.elongation.max(1.0),
        }
    }

    /// Surface radius in direction `d` (unit vector, body space).
    #[inline]
    fn radius(&self, d: Vec3) -> f32 {
        let mut r = 1.0 + self.lump * self.shape.fbm(d * 1.1, 3, 2.0, 0.5) * 2.0;
        if self.rough > 0.0 {
            r += self.rough * self.detail.fbm(d * 4.5, 4, 2.0, 0.5) * 1.6;
            // Fine grit: barely moves the outline, but catches the light.
            r += self.rough * self.detail.fbm(d * 12.0 + Vec3::new(3.1, 7.4, 1.9), 2, 2.1, 0.55) * 0.35;
        }
        if self.craters > 0.0 {
            r += self.crater.craters(d * 3.0, self.craters) * 0.3;
        }
        r
    }

    /// Conservative distance estimate to the surface (radial displacement field).
    #[inline]
    fn sdf(&self, p: Vec3) -> f32 {
        let q = Vec3::new(p.x / self.stretch, p.y, p.z);
        let l = q.length().max(1e-6);
        l - self.radius(q * (1.0 / l))
    }

    /// Radius of a sphere that contains the whole rock.
    fn bound(&self) -> f32 {
        (1.0 + self.lump * 1.25 + self.rough * 1.7 + 0.15) * self.stretch
    }

    /// Light reaching surface point `p` along `light` (body space): 0 in the
    /// shadow of a lump or crater rim, soft at the edges.
    fn shadow(&self, p: Vec3, light: Vec3, bound: f32) -> f32 {
        let mut lit: f32 = 1.0;
        let mut t = 0.02 * bound;
        for _ in 0..40 {
            let q = p + light * t;
            if q.length_squared() > bound * bound {
                break;
            }
            let d = self.sdf(q);
            if d < 1e-4 * bound {
                return 0.0;
            }
            lit = lit.min(10.0 * d / t);
            t += (d * 0.7).max(0.01 * bound);
        }
        smoothstep(0.0, 1.0, lit)
    }
}

/// Renders one asteroid whose bounding sphere is `diameter` pixels wide.
/// The sprite has a 1 px transparent margin.
pub fn render_asteroid(params: &AsteroidParams, diameter: f32, lighting: &Lighting, supersample: usize) -> Sprite {
    let shape = Shape::new(params);
    let bound = shape.bound();
    let mut rng = Rng::new(derive_seed(params.seed, 3));
    let to_view = Mat3::rotation_z(rng.range(0.0, TAU))
        .mul_mat(&Mat3::rotation_y(rng.range(0.0, TAU)))
        .mul_mat(&Mat3::rotation_x(rng.range(0.0, TAU)));
    let to_body = to_view.transpose();

    let ss = supersample.clamp(1, 8);
    let diameter = diameter.max(1.0);
    let size = ((diameter.ceil() as usize).max(2) + 2) * ss;
    let scale = 2.0 * bound / (diameter * ss as f32); // body units per supersampled pixel
    let c = size as f32 * 0.5;
    let light = lighting.vector();
    let light_body = to_body.transform(light);
    let dir = to_body.transform(Vec3::new(0.0, 0.0, -1.0));
    let eps = 1e-3 * bound;
    // Rocks are small: a slightly softer terminator than the planets' keeps
    // them from aliasing, but they get a real dark side.
    let soft = lighting.softness.max(0.04) * 1.2;
    let shadows = params.shadows.clamp(0.0, 1.0);
    let ambient = Color::gray(lighting.ambient.max(0.0) + 0.012);

    let mut sprite = Sprite::new(size, size);
    sprite.pixels.par_chunks_mut(size).enumerate().for_each(|(py, row)| {
        let y = (c - (py as f32 + 0.5)) * scale;
        for (px, out) in row.iter_mut().enumerate() {
            let x = ((px as f32 + 0.5) - c) * scale;
            let r2 = x * x + y * y;
            if r2 >= bound * bound {
                continue;
            }
            // March from where the view ray enters the bounding sphere.
            let zc = (bound * bound - r2).sqrt();
            let origin = to_body.transform(Vec3::new(x, y, zc));
            let t_max = 2.0 * zc;
            let mut t = 0.0;
            let mut hit = None;
            for _ in 0..96 {
                let p = origin + dir * t;
                let d = shape.sdf(p);
                if d < eps {
                    hit = Some(p);
                    break;
                }
                t += (d * 0.6).max(eps * 0.5);
                if t > t_max {
                    break;
                }
            }
            let Some(p) = hit else {
                continue;
            };
            let e = eps * 2.0;
            let nb = Vec3::new(
                shape.sdf(p + Vec3::new(e, 0.0, 0.0)) - shape.sdf(p - Vec3::new(e, 0.0, 0.0)),
                shape.sdf(p + Vec3::new(0.0, e, 0.0)) - shape.sdf(p - Vec3::new(0.0, e, 0.0)),
                shape.sdf(p + Vec3::new(0.0, 0.0, e)) - shape.sdf(p - Vec3::new(0.0, 0.0, e)),
            )
            .normalize();
            let n = to_view.transform(nb);
            let geo = n.dot(light);
            // Contrasty stone: facets turned to the light catch it brightly,
            // the rest falls off fast into shadow.
            let mut diffuse = smoothstep(-soft, soft, geo) * (0.06 + 1.6 * geo.max(0.0).powf(1.6));
            if shadows > 0.0 && diffuse > 0.0 {
                diffuse *= lerp(1.0, shape.shadow(p + nb * (eps * 6.0), light_body, bound), shadows);
            }
            // Broad patches and fine dark specks of darker rock.
            let speck = shape.albedo.perlin(p * 9.0 + Vec3::new(4.2, 1.7, 8.3));
            let mottling = 1.0
                + params.color_variation * (shape.albedo.fbm(p * 2.5, 3, 2.0, 0.5) * 2.0 - smoothstep(0.1, 0.45, speck) * 0.6);
            let col = params.color * mottling.max(0.2) * (lighting.color * diffuse + ambient);
            *out = [col.r, col.g, col.b, 1.0];
        }
    });
    sprite.downsample(ss)
}

/// A belt of rocks crossing the orbit line, scattered along its orbit around
/// the star (an arc that curves back toward the star above and below the line).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BeltParams {
    pub seed: u64,
    /// Number of rocks.
    pub count: usize,
    /// Radial spread across the orbit (standard deviation, in units).
    pub spread_x: f32,
    /// Half-extent along the orbit, on each side of the orbit line (units of
    /// arc length).
    pub spread_y: f32,
    /// Fraction of rocks packed in the dense core near the orbit line.
    pub core: f32,
    /// Rock diameters (units).
    pub size_min: f32,
    pub size_max: f32,
    /// Number of distinct rock shapes rendered and reused.
    pub variants: usize,
    /// Per-rock brightness variation (0..1).
    pub brightness_variation: f32,
    /// Light phase for the rocks, in degrees (see `Lighting::phase`): about
    /// the planets', so rocks show a lit side and a shadowed one.
    pub phase: f32,
    pub asteroid: AsteroidParams,
}

impl Default for BeltParams {
    fn default() -> Self {
        Self {
            seed: 0,
            count: 260,
            spread_x: 11.0,
            spread_y: 420.0,
            core: 0.55,
            size_min: 3.5,
            size_max: 11.0,
            variants: 24,
            brightness_variation: 0.25,
            phase: 66.0,
            asteroid: AsteroidParams::default(),
        }
    }
}

impl BeltParams {
    /// Half-width of the belt across its orbit (units), for layout.
    pub fn half_width(&self) -> f32 {
        self.spread_x.max(0.0) * 2.5 + self.size_max.max(0.0) * 0.5
    }
}

/// One rock of a belt, in units: center, bounding diameter, brightness and
/// which [library](belt_library) sprite it uses.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Rock {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub tint: f32,
    pub variant: usize,
}

/// Library sprite size (bounding diameter, pixels) for a belt drawn at
/// `units` pixels per unit.
pub fn library_px(belt: &BeltParams, units: f32) -> f32 {
    (belt.size_max * units).ceil().max(12.0)
}

/// The belt's distinct rock shapes, rendered at `lib_px` pixels of bounding
/// diameter. Sprites carry a margin: a rock of size `s` is drawn
/// `s * sprite.width / lib_px` wide.
pub fn belt_library(belt: &BeltParams, lib_px: f32, lighting: &Lighting) -> Vec<Sprite> {
    (0..belt.variants.max(1))
        .into_par_iter()
        .map(|i| belt_variant(belt, lib_px, lighting, i))
        .collect()
}

/// Rock shape `i` of a belt's [library](belt_library): each can be rendered
/// on its own (elsewhere), the same.
pub fn belt_variant(belt: &BeltParams, lib_px: f32, lighting: &Lighting, i: usize) -> Sprite {
    let lighting = &Lighting {
        phase: belt.phase,
        ..lighting.clone()
    };
    let mut rng = Rng::new(derive_seed(belt.seed, 500 + i as u64));
    let mut a = belt.asteroid.clone();
    a.seed = rng.seed();
    a.elongation = (a.elongation * rng.range(0.75, 1.25)).max(1.0);
    a.lumpiness *= rng.range(0.7, 1.3);
    render_asteroid(&a, lib_px, lighting, 3)
}

/// Renders a belt along `orbit` (in units). `units` = pixels per unit.
pub fn render_belt(canvas: &mut Canvas, belt: &BeltParams, orbit: &OrbitArc, units: f32, lighting: &Lighting) {
    if belt.count == 0 {
        return;
    }
    let library = belt_library(belt, library_px(belt, units), lighting);
    draw_belt(canvas, belt, orbit, units, &library);
}

/// Draws a belt along `orbit` (in units) from its rock `library` (see
/// [`belt_library`], at [`library_px`]). `units` = pixels per unit.
pub fn draw_belt(canvas: &mut Canvas, belt: &BeltParams, orbit: &OrbitArc, units: f32, library: &[Sprite]) {
    if belt.count == 0 || library.is_empty() {
        return;
    }
    // Library sprites carry a margin around the rock's bounding diameter.
    let sprite_ratio = library[0].width as f32 / library_px(belt, units);
    for r in belt_rocks(belt, orbit) {
        canvas.composite_scaled(&library[r.variant], r.x * units, r.y * units, r.size * units * sprite_ratio, r.tint);
    }
}

/// Where a belt's rocks sit along `orbit` (units), smallest first so large
/// rocks are drawn on top.
pub fn belt_rocks(belt: &BeltParams, orbit: &OrbitArc) -> Vec<Rock> {
    let variants = belt.variants.max(1);
    let mut rng = Rng::new(derive_seed(belt.seed, 1));
    let spread_y = belt.spread_y.max(1e-3);
    let mut rocks: Vec<Rock> = (0..belt.count)
        .map(|_| {
            let sigma = if rng.chance(belt.core) { 0.22 } else { 0.55 };
            // Resample instead of clamping, which would line rocks up at the ends.
            let s = loop {
                let s = rng.gauss() * sigma * spread_y;
                if s.abs() <= spread_y {
                    break s;
                }
            };
            let sn = (s / spread_y).abs();
            let dr = rng.gauss() * belt.spread_x * (1.0 - 0.4 * sn);
            let (x, y) = orbit.point(s, dr);
            let falloff = (-(sn / 0.45).powi(2)).exp();
            let size = belt.size_min + (belt.size_max - belt.size_min) * rng.f32().powf(1.3) * (0.45 + 0.55 * falloff);
            let tint = 1.0 + (rng.f32() * 2.0 - 1.0) * belt.brightness_variation;
            Rock {
                x,
                y,
                size,
                tint,
                variant: rng.range_usize(0, variants - 1),
            }
        })
        .collect();
    // Small rocks first so the large ones sit on top.
    rocks.sort_by(|a, b| a.size.total_cmp(&b.size));
    rocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asteroid_has_lit_and_dark_sides() {
        let p = AsteroidParams {
            seed: 12,
            ..Default::default()
        };
        let s = render_asteroid(&p, 48.0, &Lighting::default(), 2);
        let covered = s.pixels.iter().filter(|p| p[3] > 0.5).count();
        assert!(covered > 200, "rock too small: {covered}");
        let c = s.width / 2;
        let row = &s.pixels[c * s.width..(c + 1) * s.width];
        let left: f32 = row[..c].iter().map(|p| p[0]).sum();
        let right: f32 = row[c..].iter().map(|p| p[0]).sum();
        assert!(left > right, "light comes from the left");
    }

    #[test]
    fn belt_draws_rocks() {
        let mut canvas = Canvas::new(200, 400, Color::BLACK);
        let belt = BeltParams {
            count: 80,
            variants: 4,
            ..Default::default()
        };
        let orbit = OrbitArc {
            x: 250.0,
            y: 500.0,
            radius: f32::INFINITY,
            aspect: 1.0,
        };
        render_belt(&mut canvas, &belt, &orbit, 0.4, &Lighting::default());
        let lit = canvas.pixels.iter().filter(|p| p.r > 0.01).count();
        assert!(lit > 20, "{lit}");
    }

    #[test]
    fn belt_follows_its_orbit() {
        // Star at x = 0: the belt's ends must curve back toward it.
        let (w, h) = (500, 800);
        let mut canvas = Canvas::new(w, h, Color::BLACK);
        let belt = BeltParams {
            count: 400,
            variants: 4,
            spread_y: 350.0,
            ..Default::default()
        };
        let orbit = OrbitArc {
            x: 400.0,
            y: 400.0,
            radius: 400.0,
            aspect: 1.0,
        };
        render_belt(&mut canvas, &belt, &orbit, 1.0, &Lighting::default());
        let mean_x = |rows: std::ops::Range<usize>| {
            let (mut sum, mut n) = (0.0f32, 0.0f32);
            for y in rows {
                for x in 0..w {
                    if canvas.pixels[y * w + x].r > 0.01 {
                        sum += x as f32;
                        n += 1.0;
                    }
                }
            }
            sum / n.max(1.0)
        };
        let middle = mean_x(380..420);
        let top = mean_x(100..180);
        assert!(middle > 380.0, "{middle}");
        assert!(top < middle - 40.0, "top {top} middle {middle}");
    }
}
