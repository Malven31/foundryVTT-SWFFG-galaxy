//! The system's star: limb-darkened disk with granulation, sunspots and a
//! soft outer glow. Besides ordinary stars, a few systems have a red giant,
//! a white dwarf, a neutron star (a pulsar, its two beams sweeping out) or a
//! black hole (a dark shadow ringed by light, in a glowing disk of matter).

use crate::par::*;
use serde::{Deserialize, Serialize};

use crate::canvas::Canvas;
use crate::color::Color;
use crate::math::{smoothstep, Vec3};
use crate::noise::Noise;
use crate::rng::{derive_seed, Rng};

/// What kind of star a system has. Giants and white dwarfs are drawn like
/// any star (their size, color and glow make them); neutron stars add their
/// beams, black holes are drawn on their own.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StarKind {
    /// A main-sequence star: the usual sun.
    #[default]
    Main,
    /// A red giant: huge and cool, its edge a gentle curve.
    Giant,
    /// A white dwarf: small, white-hot and dim.
    WhiteDwarf,
    /// A neutron star (a pulsar): tiny and blue-white, with two beams.
    Neutron,
    /// A black hole in its accretion disk.
    BlackHole,
}

impl StarKind {
    pub const ALL: [StarKind; 5] = [StarKind::Main, StarKind::Giant, StarKind::WhiteDwarf, StarKind::Neutron, StarKind::BlackHole];

    pub fn is_main(&self) -> bool {
        *self == StarKind::Main
    }

    pub fn key(self) -> &'static str {
        match self {
            StarKind::Main => "main",
            StarKind::Giant => "giant",
            StarKind::WhiteDwarf => "white_dwarf",
            StarKind::Neutron => "neutron",
            StarKind::BlackHole => "black_hole",
        }
    }

    /// How far the star is drawn from its center, in radii: a black hole's
    /// disk reaches far past its shadow.
    pub fn reach(self) -> f32 {
        match self {
            StarKind::BlackHole => DISK_OUTER,
            _ => 1.0,
        }
    }
}

/// A black hole's accretion disk, in shadow radii.
const DISK_INNER: f32 = 1.55;
const DISK_OUTER: f32 = 4.2;
/// The disk seen nearly edge-on: its height over its width.
const DISK_FLAT: f32 = 0.17;
/// A pulsar's beams, in star radii.
const BEAM_LENGTH: f32 = 90.0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SunParams {
    /// Ordinary star, giant, white dwarf, neutron star or black hole.
    #[serde(skip_serializing_if = "StarKind::is_main")]
    pub kind: StarKind,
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
            kind: StarKind::Main,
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

impl SunParams {
    /// The right edge of what is drawn of the star (units): where the
    /// planets' room begins.
    pub fn edge(&self) -> f32 {
        self.x + self.reach()
    }

    /// How far the star is drawn from its center (units).
    pub fn reach(&self) -> f32 {
        self.radius * self.kind.reach()
    }
}

/// Draws the star centered at `(cx, cy)` pixels. `units` = pixels per unit.
pub fn render(canvas: &mut Canvas, p: &SunParams, cx: f32, cy: f32, units: f32) {
    match p.kind {
        StarKind::BlackHole => render_black_hole(canvas, p, cx, cy, units),
        StarKind::Neutron => {
            render_beams(canvas, p, cx, cy, units);
            render_disk(canvas, p, cx, cy, units);
        }
        _ => render_disk(canvas, p, cx, cy, units),
    }
}

/// The two beams of a pulsar, out of its poles, tilted from the vertical:
/// narrow at the star, widening and fading as they go.
fn render_beams(canvas: &mut Canvas, p: &SunParams, cx: f32, cy: f32, units: f32) {
    let r = p.radius * units;
    if r <= 0.0 {
        return;
    }
    let mut rng = Rng::new(derive_seed(p.seed, 3));
    let tilt = rng.range(14.0f32, 34.0).to_radians() * if rng.chance(0.5) { 1.0 } else { -1.0 };
    let (dx, dy) = (tilt.sin(), -tilt.cos());
    let length = BEAM_LENGTH * r;
    let color = p.glow_color.unwrap_or(p.color);
    let w = canvas.width;
    let half_w = (length * dx.abs() + r * 8.0).ceil();
    let half_h = (length * dy.abs() + r * 8.0).ceil();
    let x0 = (cx - half_w).floor().max(0.0) as usize;
    let x1 = ((cx + half_w).ceil().max(0.0) as usize).min(w);
    let y0 = (cy - half_h).floor().max(0.0) as usize;
    let y1 = ((cy + half_h).ceil().max(0.0) as usize).min(canvas.height);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    canvas.pixels[y0 * w..y1 * w].par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let py = (y0 + j) as f32 + 0.5 - cy;
        for (i, pix) in row[x0..x1].iter_mut().enumerate() {
            let px = (x0 + i) as f32 + 0.5 - cx;
            let along = (px * dx + py * dy).abs();
            if along < r || along > length {
                continue;
            }
            let across = (px * dy - py * dx).abs();
            let width = r * 0.9 + along * 0.045;
            let fade = (-along / (length * 0.3)).exp() * (1.0 - smoothstep(length * 0.6, length, along));
            let k = (-(across / width).powi(2) * 2.0).exp() * fade * smoothstep(r, r * 3.0, along);
            *pix = *pix + color * (0.55 * k);
        }
    });
}

/// A black hole: a dark shadow ringed by a thin photon ring, in a disk of
/// glowing matter seen nearly edge-on. The disk's near half passes in front
/// of the shadow; its far half, bent by gravity, shows as an arch over the
/// top and a fainter one under the bottom. The side turning toward the
/// viewer is brighter.
fn render_black_hole(canvas: &mut Canvas, p: &SunParams, cx: f32, cy: f32, units: f32) {
    let r = p.radius * units;
    if r <= 0.0 {
        return;
    }
    let mut rng = Rng::new(derive_seed(p.seed, 4));
    let roll = rng.range(-9.0f32, 9.0).to_radians();
    let (cr, sr) = (roll.cos(), roll.sin());
    let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let streaks = Noise::new(derive_seed(p.seed, 5));
    let hot = Color::hex("#fff1d6").expect("valid color");
    let cool = p.color;
    let glow_color = p.glow_color.unwrap_or(p.color);
    let corona_px = (p.corona_size * units).max(0.5);
    let reach = r * DISK_OUTER * 1.08 + corona_px * 4.0;
    let w = canvas.width;
    let x0 = (cx - reach).floor().max(0.0) as usize;
    let x1 = ((cx + reach).ceil().max(0.0) as usize).min(w);
    let y0 = (cy - reach).floor().max(0.0) as usize;
    let y1 = ((cy + reach).ceil().max(0.0) as usize).min(canvas.height);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    // Light of the disk at (u, v) in its own frame (u along it, v across).
    let disk = |u: f32, v: f32| -> Color {
        let rho = (u * u + (v / DISK_FLAT).powi(2)).sqrt() / r;
        if !(DISK_INNER * 0.96..DISK_OUTER).contains(&rho) {
            return Color::BLACK;
        }
        let t = ((rho - DISK_INNER) / (DISK_OUTER - DISK_INNER)).clamp(0.0, 1.0);
        let angle = v.atan2(u * DISK_FLAT);
        let streak = 0.75 + 0.5 * streaks.fbm(Vec3::new(rho * 6.0, angle.cos() * 2.0, angle.sin() * 2.0), 3, 2.0, 0.5);
        let doppler = 1.0 + 0.55 * side * (u / (rho * r)).clamp(-1.0, 1.0);
        let edge = smoothstep(DISK_INNER * 0.96, DISK_INNER * 1.08, rho) * (1.0 - smoothstep(0.75, 1.0, t));
        hot.lerp(cool, t.powf(0.6)) * ((1.0 - t).powf(1.6) * streak * doppler * edge * 1.6)
    };
    canvas.pixels[y0 * w..y1 * w].par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let dy = (y0 + j) as f32 + 0.5 - cy;
        for (i, pix) in row[x0..x1].iter_mut().enumerate() {
            let dx = (x0 + i) as f32 + 0.5 - cx;
            let d = (dx * dx + dy * dy).sqrt();
            let (u, v) = (dx * cr + dy * sr, -dx * sr + dy * cr);
            let shadow = (r - d + 0.5).clamp(0.0, 1.0);
            let mut c = pix.lerp(Color::BLACK, shadow);
            // Faint glow of the hot matter, then the far half of the disk
            // behind the shadow.
            let out = (d - r).max(0.0);
            c = c + glow_color * (p.corona.max(0.0) * (-out / corona_px).exp() * (1.0 - shadow));
            if v < 0.0 {
                c = c + disk(u, v) * (1.0 - shadow);
            }
            // The far half again, lensed into arches above and below.
            if d > r {
                let ring = (-((d - r * 1.28) / (r * 0.14)).powi(2)).exp();
                let above = (-v / d).max(0.0);
                let below = (v / d).max(0.0);
                let doppler = 1.0 + 0.5 * side * (u / d);
                let lensed = ring * (0.9 * above.powf(0.7) + 0.35 * below.powf(0.7)) * doppler;
                c = c + hot.lerp(cool, 0.35) * (lensed * 1.4);
                // A thin, soft ring of light hugging the shadow.
                let photon = (-((d - r * 1.04) / (r * 0.035)).powi(2)).exp();
                c = c + hot.lerp(cool, 0.2) * (photon * 0.55);
            }
            // The near half, in front of everything.
            if v >= 0.0 {
                c = c + disk(u, v);
            }
            *pix = c;
        }
    });
}

/// An ordinary star's disk, granulation, spots and glow.
fn render_disk(canvas: &mut Canvas, p: &SunParams, cx: f32, cy: f32, units: f32) {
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

    fn lum(c: Color) -> f32 {
        0.3 * c.r + 0.55 * c.g + 0.15 * c.b
    }

    #[test]
    fn a_black_hole_is_dark_inside_its_bright_disk() {
        let mut c = Canvas::new(400, 300, Color::gray(0.02));
        let p = SunParams { kind: StarKind::BlackHole, radius: 30.0, color: Color::hex("#ff9a4c").unwrap(), seed: 3, ..Default::default() };
        render(&mut c, &p, 200.0, 150.0, 1.0);
        let at = |x: usize, y: usize| lum(c.pixels[y * 400 + x]);
        // The shadow is black, not even the background shows.
        assert!(at(200, 135) < 0.01, "shadow {}", at(200, 135));
        // The disk shines on both sides, along its plane.
        assert!(at(200 - 70, 150) > 0.1 && at(200 + 70, 150) > 0.1);
        // Light arches over the top of the shadow.
        assert!(at(200, 150 - 38) > 0.05, "arch {}", at(200, 112));
        // Far away, only the background.
        assert!((at(5, 5) - lum(Color::gray(0.02))).abs() < 0.01);
    }

    #[test]
    fn a_pulsar_sends_two_beams() {
        let mut c = Canvas::new(400, 400, Color::BLACK);
        let p = SunParams { kind: StarKind::Neutron, radius: 4.0, seed: 1, ..Default::default() };
        render(&mut c, &p, 200.0, 200.0, 1.0);
        // Light far above and below the star, none far to its sides.
        let column = |y: usize| (0..400).map(|x| lum(c.pixels[y * 400 + x])).fold(0.0, f32::max);
        assert!(column(80) > 0.01 && column(320) > 0.01);
        let side = (0..400).map(|y| lum(c.pixels[y * 400 + 395])).fold(0.0, f32::max);
        assert!(side < column(80) * 0.2);
    }

    #[test]
    fn the_planets_room_starts_past_a_black_hole_s_disk() {
        let p = SunParams { kind: StarKind::BlackHole, radius: 25.0, x: 150.0, ..Default::default() };
        assert_eq!(p.edge(), 150.0 + 25.0 * DISK_OUTER);
        let star = SunParams { radius: 280.0, x: -140.0, ..Default::default() };
        assert_eq!(star.edge(), 140.0);
        // Ordinary stars leave the kind out of their settings.
        assert!(!toml::to_string(&star).unwrap().contains("kind"));
    }
}
