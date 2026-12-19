//! The galaxy map's background: an original spiral galaxy (a bright bulge,
//! logarithmic arms with dust lanes, star-forming knots, disc stars and a
//! starry sky), drawn for the SWFFG Galaxy Map module. It carries no text and
//! no systems: the module draws those over it.
//!
//! Smooth light is computed at reduced resolution and upsampled; stars are
//! drawn at full resolution. Everything comes from the seed.

use crate::par::*;
use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::math::{smoothstep, Vec3};
use crate::noise::Noise;
use crate::rng::{derive_seed, Rng};
use crate::starfield::{self, StarfieldParams};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GalaxyParams {
    pub seed: u64,
    /// Center of the galaxy, as fractions of the image width and height.
    pub center: [f32; 2],
    /// Outer edge of the disc, as a fraction of the image width.
    pub radius: f32,
    /// Number of main arms.
    pub arms: u32,
    /// Pitch angle of the arms in degrees (small = tightly wound).
    pub pitch: f32,
    /// Turns the whole pattern, in degrees.
    pub rotation: f32,
    /// Bulge size, as a fraction of the disc radius.
    pub core_radius: f32,
    pub core_brightness: f32,
    pub disc_brightness: f32,
    /// How much brighter arms are than the disc between them (0..1).
    pub arm_contrast: f32,
    /// Dust lane strength (0..1).
    pub dust: f32,
    /// Disc star density multiplier (0 = none).
    pub stars: f32,
    /// Resolution of the smooth light relative to the image (0.1..1).
    pub resolution: f32,
}

impl Default for GalaxyParams {
    fn default() -> Self {
        Self {
            seed: 1,
            center: [0.5, 0.5],
            radius: 0.48,
            arms: 4,
            pitch: 21.0,
            rotation: 0.0,
            core_radius: 0.16,
            core_brightness: 2.4,
            disc_brightness: 0.36,
            arm_contrast: 1.1,
            dust: 0.6,
            stars: 1.0,
            resolution: 0.5,
        }
    }
}

/// Spiral phase at polar position (r, theta), r normalized to the disc edge.
#[inline]
fn spiral_phase(r: f32, theta: f32, p: &GalaxyParams) -> f32 {
    let tan_pitch = p.pitch.to_radians().tan().max(0.05);
    theta - (r.max(0.02) / 0.2).ln() / tan_pitch + p.rotation.to_radians()
}

/// Arm strength in 0..1 for a spiral phase.
#[inline]
fn arm_wave(phase: f32, arms: f32) -> f32 {
    (0.5 + 0.5 * (arms * phase).cos()).powf(2.5)
}

/// Where arms exist: not in the bulge, fading out past the disc edge.
#[inline]
fn arm_envelope(r: f32) -> f32 {
    smoothstep(0.10, 0.30, r) * (1.0 - smoothstep(0.84, 1.12, r))
}

/// Light of the disc and bulge (no stars) at one point, linear RGB.
struct Light<'a> {
    p: &'a GalaxyParams,
    warp: Noise,
    clumps: Noise,
    dust: Noise,
    knots: Noise,
    slice: f32,
}

/// The arm structure at one point.
struct ArmSample {
    r: f32,
    /// Warped position, shared by every noise lookup at this point.
    q: Vec3,
    phase: f32,
    /// Main arm strength (0..~1.3), clumpy along the arm.
    arm: f32,
    /// Where arms exist (0..1).
    env: f32,
    clump: f32,
    /// Exponential disc profile (0..1).
    disc: f32,
}

impl Light<'_> {
    fn arm_at(&self, dx: f32, dy: f32) -> ArmSample {
        let p = self.p;
        let r = dx.hypot(dy);
        let theta = dy.atan2(dx);
        let arms = p.arms.max(1) as f32;
        // Irregular arms: the phase wobbles with a warped noise field.
        let q = self.warp.warp(Vec3::new(dx * 2.2, dy * 2.2, self.slice), 0.45, 3);
        let wobble = self.warp.fbm(q * 1.4, 4, 2.0, 0.5) * 0.9;
        let phase = spiral_phase(r, theta + wobble, p);
        let clump = (self.clumps.fbm(q * 3.0, 5, 2.1, 0.55) * 1.4 + 0.5).clamp(0.0, 1.2);
        ArmSample {
            r,
            q,
            phase,
            arm: arm_wave(phase, arms) * (0.45 + 0.75 * clump),
            env: arm_envelope(r),
            clump,
            disc: (-r / 0.34).exp() * (1.0 - smoothstep(0.88, 1.18, r)),
        }
    }

    fn at(&self, dx: f32, dy: f32) -> Color {
        let p = self.p;
        let arms = p.arms.max(1) as f32;
        let ArmSample { r, q, phase, arm, env, clump, disc } = self.arm_at(dx, dy);
        // Spurs between the main arms.
        let spur = arm_wave(phase * 2.0 + 0.6, arms) * 0.35 * clump;

        // Disc: brighter along the arms, with a soft grain of unresolved stars.
        let grain = 0.8 + 0.4 * (self.knots.fbm(q * 18.0, 3, 2.0, 0.5) + 0.5).clamp(0.0, 1.0);
        let shape = 0.16 + p.arm_contrast * (arm + spur) * env * grain;
        let disc_light = p.disc_brightness * disc * shape * (0.75 + 0.5 * clump);

        // Bulge: a wide warm glow and a hot center.
        let cr = p.core_radius.max(0.01);
        let bulge = p.core_brightness * ((-(r / cr) * 2.2).exp() + 1.6 * (-(r / (cr * 0.28)).powi(2)).exp());

        // Faint halo far out.
        let halo = 0.035 * (-r / 0.55).exp();

        let warm = Color::from_srgb(1.0, 0.86, 0.64);
        let white = Color::from_srgb(1.0, 0.95, 0.88);
        let blue = Color::from_srgb(0.58, 0.74, 1.0);
        let disc_c = white.lerp(blue, smoothstep(0.12, 0.75, r));
        let c = warm * bulge + disc_c * disc_light + blue * halo;
        self.absorb(c, r, q, phase, env)
    }

    /// Dust: dark lanes on the inner edge of the arms, plus filaments. It
    /// absorbs blue more than red: reddened, darkened light.
    fn absorb(&self, c: Color, r: f32, q: Vec3, phase: f32, env: f32) -> Color {
        let lane = arm_wave(phase - 0.42, self.p.arms.max(1) as f32);
        let fil = self.dust.ridged(q * 4.5, 5, 2.0, 0.5);
        let amount = self.p.dust
            * env
            * (smoothstep(0.35, 0.9, lane) * (0.35 + 0.9 * fil) + 0.25 * smoothstep(0.55, 0.9, fil))
            * (1.0 - smoothstep(0.0, 0.12, (0.12 - r).max(0.0)));
        let a = amount.clamp(0.0, 0.88);
        Color::new(c.r * (1.0 - a * 0.85), c.g * (1.0 - a * 0.92), c.b * (1.0 - a))
    }
}

/// Renders the galaxy into a new canvas of `width` x `height` pixels.
pub fn render(p: &GalaxyParams, width: usize, height: usize) -> Canvas {
    let background = Color::from_srgb(0.006, 0.008, 0.016);
    let mut canvas = Canvas::new(width, height, background);
    let scale = p.radius.max(0.01) * width as f32; // pixels per disc radius
    let (cx, cy) = (p.center[0] * width as f32, p.center[1] * height as f32);

    // Smooth light at reduced resolution, bilinearly upsampled.
    let light = Light {
        p,
        warp: Noise::new(derive_seed(p.seed, 1)),
        clumps: Noise::new(derive_seed(p.seed, 2)),
        dust: Noise::new(derive_seed(p.seed, 3)),
        knots: Noise::new(derive_seed(p.seed, 4)),
        slice: (derive_seed(p.seed, 9) % 1000) as f32 * 0.137,
    };
    let ds = (1.0 / p.resolution.clamp(0.1, 1.0)).round().max(1.0) as usize;
    let (lw, lh) = (width / ds + 2, height / ds + 2);
    let mut low = vec![Color::BLACK; lw * lh];
    low.par_chunks_mut(lw).enumerate().for_each(|(ly, row)| {
        let py = (ly * ds) as f32;
        for (lx, out) in row.iter_mut().enumerate() {
            let px = (lx * ds) as f32;
            *out = light.at((px - cx) / scale, (py - cy) / scale);
        }
    });
    let inv = 1.0 / ds as f32;
    canvas.pixels.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let fy = y as f32 * inv;
        let y0 = (fy.floor() as usize).min(lh - 2);
        let ty = fy - y0 as f32;
        let (r0, r1) = (&low[y0 * lw..(y0 + 1) * lw], &low[(y0 + 1) * lw..(y0 + 2) * lw]);
        for (x, px) in row.iter_mut().enumerate() {
            let fx = x as f32 * inv;
            let x0 = (fx.floor() as usize).min(lw - 2);
            let tx = fx - x0 as f32;
            *px = *px + r0[x0].lerp(r0[x0 + 1], tx).lerp(r1[x0].lerp(r1[x0 + 1], tx), ty);
        }
    });

    // The sky behind the galaxy.
    let units = height as f32 / 1000.0;
    starfield::render(
        &mut canvas,
        &StarfieldParams {
            seed: derive_seed(p.seed, 20),
            density: 7000.0,
            brightness: 0.7,
            ..Default::default()
        },
        units,
    );

    // Disc stars: denser toward the center and along the arms.
    if p.stars > 0.0 {
        let mut rng = Rng::new(derive_seed(p.seed, 30));
        let target = (p.stars * width as f32 * height as f32 * 0.018) as usize;
        let arms = p.arms.max(1) as f32;
        let mut placed = 0;
        let mut tries = 0;
        while placed < target && tries < target * 40 {
            tries += 1;
            // Sample around the center, then keep by density.
            let r = rng.f32().powf(0.75) * 1.1;
            let a = rng.range(0.0, std::f32::consts::TAU);
            let dens = (-r / 0.35).exp() * (0.25 + 0.9 * arm_wave(spiral_phase(r, a, p), arms) * arm_envelope(r)) + 0.03 * (1.0 - smoothstep(0.9, 1.1, r));
            if rng.f32() > dens.min(1.0) {
                continue;
            }
            placed += 1;
            let x = cx + a.cos() * r * scale + rng.gauss() * 0.6;
            let y = cy + a.sin() * r * scale + rng.gauss() * 0.6;
            // Heavy-tailed brightness: most stars faint, a few bright.
            let b = (0.035 * rng.f32().max(1e-4).powf(-0.8)).min(2.0);
            let t = rng.f32();
            let tint = if t < 0.55 {
                Color::from_srgb(1.0, 0.93, 0.85)
            } else if t < 0.85 {
                Color::from_srgb(0.8, 0.88, 1.0)
            } else {
                Color::from_srgb(1.0, 0.78, 0.6)
            };
            splat(&mut canvas, x, y, tint * b);
        }
    }

    // Star clusters (blue-white) and glowing gas clouds (pink) on the arms,
    // as soft round blobs sized for the image, dimmed by the dust they sit in.
    let unit = width as f32 / 4096.0;
    let mut rng = Rng::new(derive_seed(p.seed, 40));
    let target = (width as f32 * height as f32 * 0.0006) as usize;
    let cluster_c = Color::from_srgb(0.74, 0.86, 1.0);
    let gas_c = Color::from_srgb(1.0, 0.45, 0.66);
    let (mut placed, mut tries) = (0, 0);
    while placed < target && tries < target * 60 {
        tries += 1;
        let r = rng.f32().sqrt() * 1.05;
        let a = rng.range(0.0, std::f32::consts::TAU);
        let (dx, dy) = (a.cos() * r, a.sin() * r);
        let s = light.arm_at(dx, dy);
        let dens = (s.arm * s.env).min(1.0).powi(2) * s.disc.sqrt();
        if rng.f32() > dens {
            continue;
        }
        placed += 1;
        let (x, y) = (cx + dx * scale, cy + dy * scale);
        let (radius, c) = if rng.chance(0.88) {
            let b = (0.18 * rng.f32().max(1e-3).powf(-0.5)).min(1.2);
            (rng.range(1.0, 3.2) * unit, cluster_c * b)
        } else {
            (rng.range(3.0, 8.0) * unit, gas_c * rng.range(0.03, 0.10))
        };
        blob(&mut canvas, x, y, radius, light.absorb(c, s.r, s.q, s.phase, s.env));
    }

    tone_map(&mut canvas, 3.5);
    canvas
}

/// A soft round spot (Gaussian, `radius` = its standard deviation).
fn blob(canvas: &mut Canvas, x: f32, y: f32, radius: f32, c: Color) {
    let radius = radius.max(0.5);
    let reach = (radius * 3.0).ceil() as i32;
    let inv = 1.0 / (2.0 * radius * radius);
    let (ix, iy) = (x.round() as i32, y.round() as i32);
    for oy in -reach..=reach {
        for ox in -reach..=reach {
            let (px, py) = (ix + ox, iy + oy);
            let d2 = (px as f32 - x).powi(2) + (py as f32 - y).powi(2);
            let w = (-d2 * inv).exp();
            if w > 0.003 {
                canvas.add(px, py, c * w);
            }
        }
    }
}

/// A star as a 2x2 bilinear splat, so sub-pixel positions keep their light.
fn splat(canvas: &mut Canvas, x: f32, y: f32, c: Color) {
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    canvas.add(ix, iy, c * ((1.0 - tx) * (1.0 - ty)));
    canvas.add(ix + 1, iy, c * (tx * (1.0 - ty)));
    canvas.add(ix, iy + 1, c * ((1.0 - tx) * ty));
    canvas.add(ix + 1, iy + 1, c * (tx * ty));
}

/// Extended Reinhard per channel: keeps the bright core from clipping flat.
fn tone_map(canvas: &mut Canvas, white: f32) {
    let w2 = white * white;
    let f = |v: f32| {
        let v = v.max(0.0);
        v * (1.0 + v / w2) / (1.0 + v)
    };
    let width = canvas.width;
    canvas.pixels.par_chunks_mut(width).for_each(|row| {
        for c in row {
            *c = Color::new(f(c.r), f(c.g), f(c.b));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(c: Color) -> f32 {
        c.r + c.g + c.b
    }

    #[test]
    fn bright_center_dark_corners() {
        let p = GalaxyParams::default();
        let c = render(&p, 96, 96);
        let center = lum(c.pixels[48 * 96 + 48]);
        let corner = lum(c.pixels[2 * 96 + 2]);
        assert!(center > corner * 10.0, "center {center} corner {corner}");
    }

    #[test]
    fn deterministic() {
        let p = GalaxyParams { seed: 7, ..Default::default() };
        let a = render(&p, 64, 64);
        let b = render(&p, 64, 64);
        assert!(a.pixels == b.pixels);
    }
}
