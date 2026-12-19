//! The system's star: limb-darkened disk with granulation, sunspots and a
//! soft outer glow.

use crate::par::*;
use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::math::{smoothstep, Vec3};
use crate::noise::Noise;
use crate::rng::derive_seed;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SunParams {
    pub seed: u64,
    pub color: Color,
    /// Radius (units).
    pub radius: f32,
    /// Center x (units from the left edge). Negative values push the star
    /// partly off-image: at `-radius / 2` three quarters of its width are
    /// off the left edge, and orbits around its center run nearly straight.
    pub x: f32,
    /// Center y (units from the top). Defaults to the orbit line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Luminosity (Sun = 1). Not drawn: it sets each orbit's temperature,
    /// which decides what worlds belong there (see `spacegen presets`).
    pub luminosity: f32,
    /// Edge darkening (0..1).
    pub limb_darkening: f32,
    /// Surface mottling contrast and frequency.
    pub granulation: f32,
    pub granulation_scale: f32,
    /// Sunspot amount (0..1).
    pub spots: f32,
    /// Tight glow hugging the limb: brightness (relative to the star color)
    /// and falloff length (units).
    pub glow: f32,
    pub glow_size: f32,
    /// Wide, faint corona around the star: brightness and falloff length (units).
    pub corona: f32,
    pub corona_size: f32,
    /// Glow and corona color (defaults to the star color).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow_color: Option<Color>,
}

impl Default for SunParams {
    fn default() -> Self {
        Self {
            seed: 0,
            color: Color::hex("#dabc66").expect("valid color"),
            radius: 280.0,
            x: -140.0,
            y: None,
            luminosity: 1.0,
            limb_darkening: 0.08,
            granulation: 0.06,
            granulation_scale: 80.0,
            spots: 0.0,
            glow: 0.2,
            glow_size: 5.0,
            corona: 0.03,
            corona_size: 45.0,
            glow_color: None,
        }
    }
}

/// Draws the star centered at `(cx, cy)` pixels. `units` = pixels per unit.
pub fn render(canvas: &mut Canvas, p: &SunParams, cx: f32, cy: f32, units: f32) {
    let r = p.radius * units;
    if r <= 0.0 {
        return;
    }
    let glow_px = (p.glow_size * units).max(0.5);
    let corona_px = (p.corona_size * units).max(0.5);
    let has_glow = p.glow > 0.0 || p.corona > 0.0;
    let mut reach = r + 1.0;
    if p.glow > 0.0 {
        reach = reach.max(r + glow_px * 8.0);
    }
    if p.corona > 0.0 {
        reach = reach.max(r + corona_px * 7.0);
    }
    let w = canvas.width;
    let y0 = (cy - reach).floor().max(0.0) as usize;
    let y1 = ((cy + reach).ceil().max(0.0) as usize).min(canvas.height);
    let x0 = (cx - reach).floor().max(0.0) as usize;
    let x1 = ((cx + reach).ceil().max(0.0) as usize).min(w);
    if y0 >= y1 || x0 >= x1 {
        return;
    }

    let gran = Noise::new(derive_seed(p.seed, 1));
    let spots = Noise::new(derive_seed(p.seed, 2));
    let glow_color = p.glow_color.unwrap_or(p.color);
    let edge_color = p.color * Color::new(1.0, 0.8, 0.55);

    canvas.pixels[y0 * w..y1 * w]
        .par_chunks_mut(w)
        .enumerate()
        .for_each(|(j, row)| {
            let dy = (y0 + j) as f32 + 0.5 - cy;
            for (i, pix) in row[x0..x1].iter_mut().enumerate() {
                let dx = (x0 + i) as f32 + 0.5 - cx;
                let d = (dx * dx + dy * dy).sqrt();
                if d > reach {
                    continue;
                }
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    let rr = (d / r).min(1.0);
                    let mu = (1.0 - rr * rr).max(0.0).sqrt();
                    let limb = 1.0 - p.limb_darkening * (1.0 - mu.powf(0.6));
                    let base = edge_color.lerp(p.color, mu.powf(0.35));
                    let q = Vec3::new(dx / r, dy / r, mu) * p.granulation_scale;
                    let g = 1.0 + p.granulation * gran.fbm(q, 4, 2.0, 0.5) * 2.5;
                    let s = if p.spots > 0.0 {
                        1.0 - p.spots * smoothstep(0.18, 0.3, spots.fbm(q * 0.2, 3, 2.0, 0.5))
                    } else {
                        1.0
                    };
                    *pix = pix.lerp(base * (limb * g * s), cover);
                }
                if has_glow && cover < 1.0 {
                    let out = (d - r).max(0.0);
                    let g = p.glow.max(0.0) * (-out / glow_px).exp() + p.corona.max(0.0) * (-out / corona_px).exp();
                    *pix = *pix + glow_color * (g * (1.0 - cover));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_and_glow() {
        let mut c = Canvas::new(300, 200, Color::BLACK);
        let p = SunParams {
            radius: 60.0,
            ..Default::default()
        };
        render(&mut c, &p, 100.0, 100.0, 1.0);
        let center = c.pixels[100 * 300 + 100];
        let glow = c.pixels[100 * 300 + 165];
        let far = c.pixels[100 * 300 + 299];
        assert!(center.r > 0.5);
        assert!(glow.r > 0.0 && glow.r < center.r);
        assert!(far.r < glow.r);
    }
}
