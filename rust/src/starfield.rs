//! Background stars: tiny gaussian splats with a heavy-tailed brightness
//! distribution and stellar color tints.
//!
//! The defaults follow the Eriadu reference map: many single-pixel stars,
//! most of them faint, a few hundred clearly visible, no glow. Every star
//! keeps its light at any resolution: below the smallest size a pixel can
//! show, a star is drawn at that size but dimmer, so previews and zoomed-out
//! views are exactly as dark as the full image.

use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::rng::{derive_seed, Rng};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(from = "StarfieldFields")]
pub struct StarfieldParams {
    pub seed: u64,
    /// Stars per (image height)² of area, so the look does not depend on resolution.
    pub density: f32,
    /// Peak brightness of the brightest ordinary stars (linear light).
    pub brightness: f32,
    /// Spread of brightness among ordinary stars: 0 = all at `brightness`,
    /// 1 = spread over three decades (most stars faint, a few bright).
    pub variation: f32,
    /// Fraction of bright, slightly glowing stars.
    pub bright_fraction: f32,
    /// Peak brightness of the bright stars.
    pub bright_intensity: f32,
    /// Star size multiplier.
    pub size: f32,
    /// 0 = all white, 1 = full stellar color range.
    pub color_variation: f32,
}

impl Default for StarfieldParams {
    fn default() -> Self {
        Self {
            seed: 0,
            density: 13000.0,
            brightness: 0.95,
            variation: 0.72,
            bright_fraction: 0.0008,
            bright_intensity: 0.8,
            size: 0.75,
            color_variation: 0.3,
        }
    }
}

/// Every field optional, to recognize saved skies from before `variation`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct StarfieldFields {
    seed: Option<u64>,
    density: Option<f32>,
    brightness: Option<f32>,
    variation: Option<f32>,
    bright_fraction: Option<f32>,
    bright_intensity: Option<f32>,
    size: Option<f32>,
    color_variation: Option<f32>,
}

impl From<StarfieldFields> for StarfieldParams {
    fn from(f: StarfieldFields) -> Self {
        let d = Self::default();
        // A full dump from before `variation` and `bright_intensity` existed
        // (every old field present, no new one): its brightness scale no
        // longer means the same, so it gets the reference sky.
        let legacy = f.variation.is_none()
            && f.bright_intensity.is_none()
            && f.seed.is_some()
            && f.density.is_some()
            && f.brightness.is_some()
            && f.bright_fraction.is_some()
            && f.size.is_some()
            && f.color_variation.is_some();
        if legacy {
            return d;
        }
        Self {
            seed: f.seed.unwrap_or(d.seed),
            density: f.density.unwrap_or(d.density),
            brightness: f.brightness.unwrap_or(d.brightness),
            variation: f.variation.unwrap_or(d.variation),
            bright_fraction: f.bright_fraction.unwrap_or(d.bright_fraction),
            bright_intensity: f.bright_intensity.unwrap_or(d.bright_intensity),
            size: f.size.unwrap_or(d.size),
            color_variation: f.color_variation.unwrap_or(d.color_variation),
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

/// Smallest drawn star (gaussian sigma, pixels): below it a star would only
/// flicker between pixels.
const MIN_SIGMA: f32 = 0.42;

/// Star sigma in units at `size` 1.
const SIGMA_UNITS: f32 = 0.16;

/// Draws the starfield. `units` = pixels per unit (image height / 1000).
pub fn render(canvas: &mut Canvas, p: &StarfieldParams, units: f32) {
    if p.density <= 0.0 || (p.brightness <= 0.0 && p.bright_intensity <= 0.0) {
        return;
    }
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let count = (p.density * w / h).round() as usize;
    let mut rng = Rng::new(derive_seed(p.seed, 9));
    let sigma = SIGMA_UNITS * units * p.size.max(0.01);
    let span = 3.0 * p.variation.clamp(0.0, 1.0);
    let tint_amount = p.color_variation.clamp(0.0, 1.0);
    for _ in 0..count {
        // Every star draws the same numbers whatever its kind, so changing
        // one setting never reshuffles the rest of the sky.
        let x = rng.f32() * w;
        let y = rng.f32() * h;
        let bright = rng.f32() < p.bright_fraction;
        let magnitude = rng.f32();
        let flare = rng.range(0.6, 1.4);
        let (r, g, b) = *rng.pick(&TINTS);
        let tint = Color::WHITE.lerp(Color::from_srgb(r, g, b), tint_amount * rng.f32());
        if bright {
            let peak = p.bright_intensity * flare;
            splat(canvas, x, y, sigma * 1.4, tint * peak);
            splat(canvas, x, y, sigma * 4.5, tint * (peak * 0.025));
        } else {
            // Heavy tail: most stars sit near the faint end (fitted on the
            // Eriadu reference: magnitude spread ∝ sqrt of the rank).
            let peak = p.brightness * 10f32.powf(-span * magnitude.sqrt());
            splat(canvas, x, y, sigma, tint * peak);
        }
    }
}

/// Adds a gaussian star of peak `c` and width `sigma` (pixels) centered at
/// `(x, y)`. Its light (`c · 2πσ²`) is kept whatever the size it is drawn
/// at: stars narrower than [`MIN_SIGMA`] spread it over that width.
fn splat(canvas: &mut Canvas, x: f32, y: f32, sigma: f32, c: Color) {
    let light = c * (std::f32::consts::TAU * sigma * sigma);
    let s = sigma.max(MIN_SIGMA);
    // Pixel-sized stars sit on a pixel: crisp points, like the reference,
    // instead of smudges shared between neighbors.
    let (x, y) = if s < 0.6 { (x.floor() + 0.5, y.floor() + 0.5) } else { (x, y) };
    let r = (s * 3.0).ceil() as i32;
    let inv = 1.0 / (2.0 * s * s);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let weight = |dx: i32, dy: i32| {
        let (ex, ey) = ((ix + dx) as f32 + 0.5 - x, (iy + dy) as f32 + 0.5 - y);
        (-(ex * ex + ey * ey) * inv).exp()
    };
    // Small stars land on a few pixels: their weights are normalized so the
    // light stays the same wherever the center falls. Wide ones integrate
    // to 2πs² already.
    let total = if s < 1.5 {
        (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).map(|(dx, dy)| weight(dx, dy)).sum::<f32>()
    } else {
        std::f32::consts::TAU * s * s
    };
    if total <= 0.0 {
        return;
    }
    let scale = 1.0 / total;
    for dy in -r..=r {
        for dx in -r..=r {
            let k = weight(dx, dy) * scale;
            if k > 1e-4 {
                canvas.add(ix + dx, iy + dy, light * k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total_light(c: &Canvas) -> f32 {
        c.pixels.iter().map(|p| p.r + p.g + p.b).sum()
    }

    #[test]
    fn the_sky_is_as_bright_at_every_resolution() {
        let p = StarfieldParams::default();
        let mean = |w: usize, h: usize| {
            let mut c = Canvas::new(w, h, Color::BLACK);
            render(&mut c, &p, h as f32 / 1000.0);
            total_light(&c) / (w * h) as f32
        };
        let full = mean(2088, 1440);
        for (w, h) in [(696, 480), (348, 240)] {
            let small = mean(w, h);
            assert!((small / full - 1.0).abs() < 0.03, "{w}x{h}: {small} vs {full}");
        }
    }

    #[test]
    fn most_stars_are_faint() {
        let p = StarfieldParams::default();
        // A strip of a full-size map (2880 px tall), where one star is about
        // one pixel; smaller images spread the same light thinner.
        let (w, h) = (1000, 2880);
        let mut c = Canvas::new(w, h, Color::BLACK);
        render(&mut c, &p, h as f32 / 1000.0);
        let lit = |t: f32| c.pixels.iter().filter(|px| px.max_channel() > t).count();
        // Many faint stars, a few hundred clearly visible ones, a handful of
        // bright ones.
        assert!(lit(0.003) > 5 * lit(0.1), "{} vs {}", lit(0.003), lit(0.1));
        assert!(lit(0.1) > 100, "{}", lit(0.1));
        assert!(lit(0.45) < lit(0.1) / 8, "{} vs {}", lit(0.45), lit(0.1));
    }

    #[test]
    fn old_saved_skies_get_the_reference_sky() {
        let old = "seed = 5\ndensity = 2000\nbrightness = 0.5\nbright_fraction = 0.01\nsize = 1\ncolor_variation = 0.5\n";
        let p: StarfieldParams = toml::from_str(old).unwrap();
        assert_eq!(p, StarfieldParams::default());
        // Settings written by hand are kept.
        let partial: StarfieldParams = toml::from_str("density = 5000").unwrap();
        assert_eq!(partial.density, 5000.0);
        assert_eq!(partial.brightness, StarfieldParams::default().brightness);
    }
}
