//! Nebulas: domain-warped fractal gas with optional ridged filaments.
//!
//! Gas is smooth, so it is computed at reduced resolution and bilinearly
//! upsampled, then added to the canvas as light.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::{Color, Gradient};
use crate::math::{lerp, smoothstep, Vec3};
use crate::noise::Noise;
use crate::rng::derive_seed;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct NebulaParams {
    pub seed: u64,
    /// Gas colors; which color shows is driven by a separate low-frequency
    /// noise and by density, so one nebula mixes its hues.
    pub gradient: Gradient,
    /// Overall brightness (linear light, so small values still show: sRGB
    /// encoding lifts dark tones). System backgrounds want a faint haze
    /// (~0.01-0.05); stand-alone nebula images around 1.
    pub intensity: f32,
    /// Feature frequency across the image height (higher = smaller clouds).
    pub scale: f32,
    pub octaves: u32,
    /// Domain-warp strength (swirls).
    pub warp: f32,
    /// Fraction of the area covered by gas (0..1).
    pub coverage: f32,
    /// Contrast exponent: higher = wispier clouds with darker gaps.
    pub sharpness: f32,
    /// Ridged filament mix (0..1).
    pub filaments: f32,
    /// Optional localization: center (units from the top-left corner) ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center: Option<[f32; 2]>,
    /// ... and radius (units) of the region the nebula fades out over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// Computation resolution relative to the image (0.05..1).
    pub resolution: f32,
}

impl Default for NebulaParams {
    fn default() -> Self {
        Self {
            seed: 0,
            gradient: Gradient::from_hex(&[(0.0, "#1d4f63"), (0.5, "#2a6f86"), (1.0, "#3b4f9a")]),
            intensity: 0.015,
            scale: 2.2,
            octaves: 6,
            warp: 1.2,
            coverage: 0.6,
            sharpness: 1.3,
            filaments: 0.15,
            center: None,
            radius: None,
            resolution: 0.25,
        }
    }
}

/// Adds a nebula layer to the canvas. `units` = pixels per unit.
pub fn render(canvas: &mut Canvas, p: &NebulaParams, units: f32) {
    if p.intensity <= 0.0 || p.coverage <= 0.0 {
        return;
    }
    let ds = (1.0 / p.resolution.clamp(0.05, 1.0)).round().max(1.0) as usize;
    let (w, h) = (canvas.width, canvas.height);
    let (lw, lh) = (w / ds + 2, h / ds + 2);

    let density = Noise::new(derive_seed(p.seed, 1));
    let warper = Noise::new(derive_seed(p.seed, 2));
    let filaments = Noise::new(derive_seed(p.seed, 3));
    let tint = Noise::new(derive_seed(p.seed, 4));
    let ramp = p.gradient.ramp();
    let slice = (derive_seed(p.seed, 9) % 1000) as f32 * 0.137;
    let freq = p.scale / h as f32;
    let threshold = 1.0 - p.coverage.clamp(0.0, 1.0);
    let region = match (p.center, p.radius) {
        (Some(c), Some(r)) if r > 0.0 => Some((c[0] * units, c[1] * units, r * units)),
        _ => None,
    };

    let mut low = vec![Color::BLACK; lw * lh];
    low.par_chunks_mut(lw).enumerate().for_each(|(ly, row)| {
        let py = (ly * ds) as f32;
        for (lx, out) in row.iter_mut().enumerate() {
            let px = (lx * ds) as f32;
            let q = warper.warp(Vec3::new(px * freq, py * freq, slice), p.warp, 4);
            let mut d = (density.fbm(q, p.octaves, 2.0, 0.55) * 1.5 + 0.5).clamp(0.0, 1.0);
            if p.filaments > 0.0 {
                let r = filaments.ridged(q * 1.7, 5, 2.0, 0.5);
                d = lerp(d, (d * r * 2.0).min(1.0), p.filaments.clamp(0.0, 1.0));
            }
            let mut v = smoothstep(threshold, 1.0, d).powf(p.sharpness.max(0.1));
            if let Some((cx, cy, r)) = region {
                v *= 1.0 - smoothstep(0.35, 1.0, (px - cx).hypot(py - cy) / r);
            }
            if v <= 0.0 {
                continue;
            }
            let hue = (tint.fbm(q * 0.6, 3, 2.0, 0.5) * 1.5 + 0.5).clamp(0.0, 1.0);
            *out = ramp.sample((hue * 0.65 + v * 0.35).clamp(0.0, 1.0)) * (v * p.intensity);
        }
    });

    let inv = 1.0 / ds as f32;
    canvas.pixels.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let fy = (y as f32 + 0.5) * inv;
        let y0 = (fy.floor() as usize).min(lh - 2);
        let ty = fy - y0 as f32;
        let (r0, r1) = (&low[y0 * lw..(y0 + 1) * lw], &low[(y0 + 1) * lw..(y0 + 2) * lw]);
        for (x, px) in row.iter_mut().enumerate() {
            let fx = (x as f32 + 0.5) * inv;
            let x0 = (fx.floor() as usize).min(lw - 2);
            let tx = fx - x0 as f32;
            let top = r0[x0].lerp(r0[x0 + 1], tx);
            let bottom = r1[x0].lerp(r1[x0 + 1], tx);
            *px = *px + top.lerp(bottom, ty);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_light_and_respects_region() {
        let mut c = Canvas::new(200, 100, Color::BLACK);
        let p = NebulaParams {
            seed: 3,
            intensity: 1.0,
            coverage: 0.9,
            center: Some([50.0, 50.0]),
            radius: Some(40.0),
            ..Default::default()
        };
        render(&mut c, &p, 1.0);
        let near: f32 = (0..100).map(|x| c.pixels[50 * 200 + x].max_channel()).sum();
        let far: f32 = (150..200).map(|x| c.pixels[50 * 200 + x].max_channel()).sum();
        assert!(near > 0.0);
        assert_eq!(far, 0.0);
    }
}
