//! Bodies drawn without a sphere of land: comets, and what people built
//! (stations, shipyards) or left behind (wrecks). Each is drawn into a sprite
//! centered on the body; `radius` is its size in the layout.
//!
//! - A comet: a bright head in a glowing coma, a straight blue ion tail and a
//!   broad dust tail curving away from it, both streaming up and away from
//!   the star (the star is on the left).
//! - A station: one or two rings of hull plating seen at an angle, on a
//!   central spindle, joined to it by spokes, their windows lit.
//! - A shipyard: a lattice of docks around a hull under construction, plated
//!   from the stern, its ribs still bare toward the bow; work lights, sparks.
//! - A wreck: a warship hull broken in two or three pieces drifting apart,
//!   scorched, its breaks still glowing, debris around.
//!
//! The hull color is the look's surface gradient, the windows its lights
//! color; hue, saturation and brightness apply as on any world.

use std::f32::consts::TAU;

use crate::canvas::Sprite;
use crate::color::Color;
use crate::math::{smoothstep, Vec3};
use crate::noise::Noise;
use crate::par::*;
use crate::planet::{Lighting, PlanetParams};
use crate::presets::PlanetKind;
use crate::rng::{derive_seed, hash32, Rng};

/// Molten metal at a fresh break (linear light).
const EMBER: Color = Color::new(1.0, 0.32, 0.06);

/// Half size of the sprite, in body radii; `None` for worlds with a surface.
pub fn sprite_reach(look: &PlanetParams) -> Option<f32> {
    match look.kind {
        PlanetKind::Comet => Some(CometShape::new(look).reach()),
        PlanetKind::Station | PlanetKind::Shipyard => Some(1.12),
        PlanetKind::Wreck => Some(1.3),
        _ => None,
    }
}

/// Half extents `(horizontal, vertical)` the layout keeps clear, in body
/// radii; `None` for worlds with a surface. A comet's tails reach over the
/// empty space around it: only its head counts.
pub fn extents(look: &PlanetParams) -> Option<(f32, f32)> {
    (!look.kind.has_surface()).then_some((1.0, 1.0))
}

/// Draws a body without a surface, `radius` pixels, supersampled `ss` times;
/// `None` for worlds with a surface (drawn as spheres).
pub fn render(look: &PlanetParams, radius: f32, lighting: &Lighting, ss: usize) -> Option<Sprite> {
    let reach = sprite_reach(look)?;
    let pix = 1.0 / radius.max(0.5);
    Some(match look.kind {
        PlanetKind::Comet => {
            let shape = CometShape::new(look);
            paint(radius, reach, ss, |x, y| shape.shade(x, y))
        }
        PlanetKind::Station => {
            let shape = StationShape::new(look, lighting, pix);
            paint(radius, reach, ss, |x, y| shape.shade(x, y))
        }
        PlanetKind::Shipyard => {
            let shape = ShipyardShape::new(look, lighting, pix);
            paint(radius, reach, ss, |x, y| shape.shade(x, y))
        }
        _ => {
            let shape = WreckShape::new(look, lighting, pix);
            paint(radius, reach, ss, |x, y| shape.shade(x, y))
        }
    })
}

/// A sprite reaching `reach` body radii each way from the body's center,
/// every pixel from `shade(x, y)` (body radii, y up; premultiplied linear
/// RGBA, light above alpha adding to what lies behind).
fn paint(radius: f32, reach: f32, ss: usize, shade: impl Fn(f32, f32) -> [f32; 4] + Sync) -> Sprite {
    let ss = ss.clamp(1, 8);
    let half = (radius * reach).ceil() as usize + 2;
    let size = half * 2 * ss;
    let r = radius.max(0.5) * ss as f32;
    let c = size as f32 * 0.5;
    let mut sprite = Sprite::new(size, size);
    sprite.pixels.par_chunks_mut(size).enumerate().for_each(|(py, row)| {
        let y = (c - (py as f32 + 0.5)) / r;
        for (px, out) in row.iter_mut().enumerate() {
            let x = ((px as f32 + 0.5) - c) / r;
            *out = shade(x, y);
        }
    });
    sprite.downsample(ss)
}

/// `(x, y)` turned by `-angle` (into a frame turned by `angle`), given the
/// angle's `(sin, cos)`.
#[inline]
fn unturn(x: f32, y: f32, (sin, cos): (f32, f32)) -> (f32, f32) {
    (x * cos + y * sin, -x * sin + y * cos)
}

/// The light in a frame turned by `angle` in the picture plane.
fn light_in(lighting: &Lighting, turn: (f32, f32)) -> Vec3 {
    let l = lighting.vector();
    let (x, y) = unturn(l.x, l.y, turn);
    Vec3::new(x, y, l.z)
}

/// Distance from `p` to the segment `a`-`b`, and where along it (0..1).
#[inline]
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    ((p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy), t)
}

/// A lit surface: `base` under the light at normal `n`, never black.
#[inline]
fn lit(base: Color, n: Vec3, light: Vec3, lighting: &Lighting) -> Color {
    let l = n.dot(light).max(0.0);
    base * (lighting.color * (l * 1.05) + Color::gray(lighting.ambient + 0.05))
}

/// An opaque pixel of `color`, plus `glow`.
#[inline]
fn px(color: Color, glow: Color) -> [f32; 4] {
    let c = color + glow;
    [c.r, c.g, c.b, 1.0]
}

/// Only light, adding to what lies behind.
#[inline]
fn light_only(glow: Color) -> [f32; 4] {
    [glow.r, glow.g, glow.b, 0.0]
}

/// 0..1 from an integer cell, for windows and lights.
#[inline]
fn cell_hash(seed: u64, i: i32) -> f32 {
    hash32((seed as u32) ^ (i as u32).wrapping_mul(0x9e37_79b9)) as f32 / u32::MAX as f32
}

// ---- comet ------------------------------------------------------------------

struct CometShape {
    /// Directions of the tails (unit, y up): the ion tail straight away from
    /// the star and up, the dust tail a little higher, curving further.
    ion: (f32, f32),
    dust: (f32, f32),
    ion_len: f32,
    dust_len: f32,
    /// How fast the dust tail curves away (its offset grows as `bend·a²`).
    bend: f32,
    coma: Color,
    ion_color: Color,
    dust_color: Color,
    noise: Noise,
}

impl CometShape {
    fn new(look: &PlanetParams) -> Self {
        let mut rng = Rng::new(derive_seed(look.seed, 0xc0e7));
        let a = rng.range(18.0f32, 30.0).to_radians();
        let d = a + rng.range(7.0f32, 14.0).to_radians();
        let dust_len = rng.range(4.5, 6.5);
        Self {
            ion: (a.cos(), a.sin()),
            dust: (d.cos(), d.sin()),
            ion_len: rng.range(7.0, 9.5),
            dust_len,
            bend: rng.range(15.0f32, 28.0).to_radians().tan() / (2.0 * dust_len),
            coma: look.adjust(Color::hex("#a8f0d8").expect("valid color")),
            ion_color: look.adjust(Color::hex("#7ab8ff").expect("valid color")),
            dust_color: look.adjust(look.surface.gradient.sample(0.8)),
            noise: Noise::new(derive_seed(look.seed, 0xc0e8)),
        }
    }

    fn reach(&self) -> f32 {
        self.ion_len.max(self.dust_len * 1.15) + 0.6
    }

    fn shade(&self, x: f32, y: f32) -> [f32; 4] {
        let rr = x.hypot(y);
        // The head: a bright point in a glowing coma, drawn a little down the tail.
        let (cx, cy) = (x - 0.12 * self.ion.0, y - 0.12 * self.ion.1);
        let core = (-(rr / 0.1).powi(2)).exp();
        let coma = 1.1 * core + 0.75 * (-(rr / 0.3).powi(2)).exp() + 0.3 * (-(cx.hypot(cy) / 0.7).powi(2)).exp();
        let mut glow = self.coma * coma;

        let a = x * self.ion.0 + y * self.ion.1;
        let b = -x * self.ion.1 + y * self.ion.0;
        if a > -0.2 && a < self.ion_len {
            let w = 0.07 + 0.03 * a.max(0.0);
            let across = (b / w).powi(2);
            if across < 9.0 {
                // Streamers along the tail.
                let streak = 0.65 + 0.7 * self.noise.fbm(Vec3::new(a * 0.35, b / w * 0.9, 1.3), 3, 2.0, 0.5).max(-0.5);
                let along = (-a / (self.ion_len * 0.5)).exp()
                    * (1.0 - smoothstep(0.55 * self.ion_len, self.ion_len, a))
                    * smoothstep(-0.2, 0.5, a);
                glow = glow + self.ion_color * (0.42 * (-across).exp() * along * streak);
            }
        }

        let a = x * self.dust.0 + y * self.dust.1;
        let b = -x * self.dust.1 + y * self.dust.0;
        if a > -0.3 && a < self.dust_len {
            let t = a.max(0.0);
            let w = 0.16 + 0.16 * t;
            let off = (b - self.bend * t * t) / w;
            // A sharper edge on the side of the ion tail.
            let off = if off < 0.0 { off * 1.4 } else { off };
            if off.abs() < 3.0 {
                let along = (-t / (self.dust_len * 0.55)).exp()
                    * (1.0 - smoothstep(0.5 * self.dust_len, self.dust_len, t))
                    * smoothstep(-0.3, 0.4, a);
                let grain = 0.85 + 0.3 * self.noise.fbm(Vec3::new(t * 0.6, off * 0.5, 7.7), 2, 2.0, 0.5);
                glow = glow + self.dust_color * (0.38 * (-off * off).exp() * along * grain);
            }
        }
        // The head hides the stars behind it a little.
        let alpha = 0.6 * (1.1 * core).min(1.0);
        [glow.r, glow.g, glow.b, alpha]
    }
}

// ---- station ----------------------------------------------------------------

struct StationShape {
    turn: (f32, f32),
    light: Vec3,
    lighting: Lighting,
    /// Minor over major axis of the rings as seen (how far they are tilted).
    k: f32,
    /// sqrt(1 - k²): how much of the spindle shows.
    sa: f32,
    /// Rings: (offset along the spindle, radius).
    rings: Vec<(f32, f32)>,
    tube: f32,
    spokes: usize,
    phase: f32,
    spindle: f32,
    hub: f32,
    /// Thinnest line drawn (body radii): a fraction of a pixel.
    thin: f32,
    hull: Color,
    windows: Color,
    seed: u64,
}

impl StationShape {
    fn new(look: &PlanetParams, lighting: &Lighting, pix: f32) -> Self {
        let mut rng = Rng::new(derive_seed(look.seed, 0x57a7));
        let k = rng.range(0.3, 0.5);
        let turn = rng.range(-18.0f32, 18.0).to_radians().sin_cos();
        let (rings, tube, spokes, spindle, hub) = match rng.range_usize(0, 2) {
            // One great wheel.
            0 => (vec![(0.0, 0.8)], 0.1, 4, 0.42, 0.17),
            // Two wheels along a long spindle.
            1 => (vec![(-0.3, 0.6), (0.3, 0.6)], 0.085, 3, 0.74, 0.11),
            // A wide wheel around a smaller one.
            _ => (vec![(0.0, 0.86), (0.0, 0.46)], 0.075, 6, 0.3, 0.13),
        };
        Self {
            turn,
            light: light_in(lighting, turn),
            lighting: lighting.clone(),
            k,
            sa: (1.0 - k * k).sqrt(),
            rings,
            tube,
            spokes,
            phase: rng.range(0.0, TAU),
            spindle,
            hub,
            thin: 0.55 * pix,
            hull: look.adjust(look.surface.gradient.sample(0.62)),
            windows: look.adjust(look.lights.color),
            seed: look.seed,
        }
    }

    fn shade(&self, x: f32, y: f32) -> [f32; 4] {
        if x.hypot(y) > 1.1 {
            return [0.0; 4];
        }
        let (u, v) = unturn(x, y, self.turn);
        let (k, sa) = (self.k, self.sa);
        // The nearest surface wins: (depth, color, glow).
        let mut best: Option<(f32, Color, Color)> = None;
        let mut take = |z: f32, c: Color, g: Color| {
            if best.is_none_or(|(bz, _, _)| z > bz) {
                best = Some((z, c, g));
            }
        };

        for &(h, ring) in &self.rings {
            let (oy, oz) = (h * sa, h * k);
            let (qx, qy) = (u, v - oy);
            let f = qx.hypot(qy / k).max(1e-4);
            let grad = ((qx / f).powi(2) + (qy / (k * k * f)).powi(2)).sqrt().max(1e-3);
            let d = (f - ring) / grad;
            if d.abs() < self.tube {
                let s = d / self.tube;
                let phi = (qy / k).atan2(qx);
                let (sp, cp) = phi.sin_cos();
                let out = Vec3::new(cp, k * sp, -sa * sp);
                let face = (1.0 - s * s).max(0.0).sqrt();
                let n = (out * s + Vec3::new(0.0, 0.0, 1.0) * face).normalize();
                let z = oz - sa * ring * sp + self.tube * face;
                // Hull plates, darker seams between them.
                let seam = 1.0 - 0.22 * smoothstep(0.9, 1.0, (phi * 18.0).cos());
                let c = lit(self.hull * seam, n, self.light, &self.lighting);
                // A band of windows along the rim, brighter on the night side.
                let cell = ((phi + TAU) / TAU * 64.0).floor() as i32;
                let on = if cell_hash(self.seed, cell) > 0.45 { 1.0 } else { 0.1 };
                let night = 1.0 - 0.6 * n.dot(self.light).max(0.0);
                let band = 1.0 - smoothstep(0.2, 0.45, s.abs());
                take(z, c, self.windows * (0.6 * band * on * night));
            }
            // Spokes from the hub to the ring.
            for i in 0..self.spokes {
                let a = self.phase + TAU * i as f32 / self.spokes as f32;
                let (sp, cp) = a.sin_cos();
                let end = (ring * cp, oy + ring * k * sp);
                let (dist, t) = segment((u, v), (0.0, oy), end);
                let w = (self.tube * 0.32).max(self.thin);
                if dist < w {
                    let z = oz - sa * ring * sp * t;
                    let n = Vec3::new(0.0, 0.35, 0.94);
                    take(z, lit(self.hull * 0.8, n, self.light, &self.lighting), Color::BLACK);
                }
            }
            // The hub of the ring.
            let hr = u.hypot(v - oy) / self.hub;
            if hr < 1.0 {
                let (nx, ny) = (u / self.hub, (v - oy) / self.hub);
                let n = Vec3::new(nx, ny, (1.0 - hr * hr).max(0.0).sqrt());
                take(oz + self.hub * n.z, lit(self.hull * 0.9, n, self.light, &self.lighting), Color::BLACK);
            }
        }
        // The spindle through the hubs, a beacon at each end.
        let top = (0.0, self.spindle * sa);
        let (dist, t) = segment((u, v), (0.0, -top.1), top);
        let w = (self.hub * 0.38).max(self.thin);
        if dist < w {
            let s = (u / w).clamp(-1.0, 1.0);
            let n = Vec3::new(s, 0.0, (1.0 - s * s).sqrt());
            let z = (2.0 * t - 1.0) * self.spindle * k + w * n.z;
            take(z, lit(self.hull * 0.75, n, self.light, &self.lighting), Color::BLACK);
        }
        let beacon = |p: (f32, f32), c: Color| c * (1.6 * (-((u - p.0).hypot(v - p.1) / 0.05).powi(2)).exp());
        let beacons = beacon(top, Color::new(1.0, 0.18, 0.12)) + beacon((0.0, -top.1), Color::new(0.9, 0.95, 1.0));
        match best {
            Some((_, c, g)) => px(c, g + beacons),
            None => light_only(beacons),
        }
    }
}

// ---- shipyard ---------------------------------------------------------------

/// A warship hull seen from the side (shipyards and wrecks): a long wedge,
/// stern at `u = -0.8`, bow at `0.8`, a tower on top of the stern. Its half
/// height at `u`. Stout enough to read a few pixels wide.
fn hull_half(u: f32) -> f32 {
    0.035 + 0.27 * (0.8 - u) / 1.6
}

/// Whether `(u, v)` is on the hull (its wedge or tower), and the normal of
/// the face: the upper face turns up, the lower down, the tower faces out.
fn hull_at(u: f32, v: f32) -> Option<Vec3> {
    if !(-0.8..=0.8).contains(&u) {
        return None;
    }
    let hh = hull_half(u);
    if v.abs() <= hh {
        // A ridge along the middle: two faces.
        let up = if v >= 0.0 { 1.0 } else { -1.0 };
        return Some(Vec3::new(0.12, 0.55 * up, 0.83).normalize());
    }
    let tower = (-0.7..=-0.44).contains(&u) && v > 0.0 && v <= hh + 0.1 + if u < -0.54 { 0.06 } else { 0.0 };
    tower.then(|| Vec3::new(0.0, 0.25, 0.97).normalize())
}

struct ShipyardShape {
    turn: (f32, f32),
    light: Vec3,
    lighting: Lighting,
    /// How far the plating has come from the stern (u).
    plated: f32,
    w: f32,
    h: f32,
    verticals: usize,
    thin: f32,
    hull: Color,
    lights: Color,
    sparks: Vec<(f32, f32)>,
    noise: Noise,
}

impl ShipyardShape {
    fn new(look: &PlanetParams, lighting: &Lighting, pix: f32) -> Self {
        let mut rng = Rng::new(derive_seed(look.seed, 0x5419));
        let turn = rng.range(-12.0f32, 12.0).to_radians().sin_cos();
        let plated = -0.8 + rng.range(0.35, 0.9) * 1.6;
        let sparks = (0..3)
            .map(|_| {
                let u = (plated + rng.range(-0.05, 0.04)).clamp(-0.75, 0.75);
                (u, rng.range(-0.8, 0.8) * hull_half(u))
            })
            .collect();
        Self {
            turn,
            light: light_in(lighting, turn),
            lighting: lighting.clone(),
            plated,
            w: 0.92,
            h: 0.46,
            verticals: 7,
            thin: 0.55 * pix,
            hull: look.adjust(look.surface.gradient.sample(0.62)),
            lights: look.adjust(look.lights.color),
            sparks,
            noise: Noise::new(derive_seed(look.seed, 0x541a)),
        }
    }

    fn shade(&self, x: f32, y: f32) -> [f32; 4] {
        if x.hypot(y) > 1.1 {
            return [0.0; 4];
        }
        let (u, v) = unturn(x, y, self.turn);
        let (w, h) = (self.w, self.h);
        let step = 2.0 * w / self.verticals as f32;
        let flat = Vec3::new(0.0, 0.3, 0.95);
        let steel = self.hull * 0.55;

        // Work lights along the chords, sparks where the plating ends.
        let mut glow = Color::BLACK;
        for side in [-1.0f32, 1.0] {
            let along = ((u + w) / (step * 0.5)).round() * step * 0.5 - w;
            if along.abs() <= w {
                let d = (u - along).hypot(v - side * h);
                glow = glow + self.lights * (0.9 * (-(d / 0.028).powi(2)).exp());
            }
        }
        for &(su, sv) in &self.sparks {
            let d = (u - su).hypot(v - sv);
            glow = glow + Color::new(0.75, 0.88, 1.0) * (1.4 * (-(d / 0.03).powi(2)).exp());
        }

        // Verticals: the docking clamps, in front of the hull.
        let i = ((u + w) / step).round();
        let vx = -w + i * step;
        if (0.0..=self.verticals as f32).contains(&i) && (u - vx).abs() < 0.016f32.max(self.thin) && v.abs() <= h {
            return px(lit(steel, flat, self.light, &self.lighting), glow);
        }
        // The hull: plated from the stern, bare ribs toward the bow.
        if let Some(n) = hull_at(u, v) {
            if u <= self.plated {
                let plates = 0.86 + 0.14 * self.noise.fbm(Vec3::new(u * 18.0, v * 18.0, 0.5), 2, 2.0, 0.5);
                return px(lit(self.hull * plates, n, self.light, &self.lighting), glow);
            }
            let rib = (u / 0.07).fract().abs() < 0.22 || v.abs() < 0.012 || v.abs() > hull_half(u) - 0.016;
            if rib {
                return px(lit(steel, n, self.light, &self.lighting), glow);
            }
        }
        // Behind the hull: the chords and their bracing.
        let chord = (v.abs() - h).abs() < 0.022f32.max(self.thin) && u.abs() <= w + 0.02;
        let panel = ((u + w) / step).floor();
        let brace = (0.0..self.verticals as f32).contains(&panel) && v.abs() <= h && {
            let (x0, x1) = (-w + panel * step, -w + (panel + 1.0) * step);
            let flip = if panel as i32 % 2 == 0 { 1.0 } else { -1.0 };
            segment((u, v), (x0, -h * flip), (x1, h * flip)).0 < 0.011f32.max(self.thin)
        };
        if chord || brace {
            return px(lit(steel * 0.9, flat, self.light, &self.lighting), glow);
        }
        light_only(glow)
    }
}

// ---- wreck ------------------------------------------------------------------

struct Piece {
    /// Where the piece drifted: offset and turn (sin, cos).
    offset: (f32, f32),
    turn: (f32, f32),
}

struct WreckShape {
    turn: (f32, f32),
    light: Vec3,
    lighting: Lighting,
    /// Where the hull broke (u), stern to bow.
    cuts: Vec<f32>,
    pieces: Vec<Piece>,
    /// Bits of hull around: (x, y, radius).
    debris: Vec<(f32, f32, f32)>,
    hull: Color,
    noise: Noise,
}

impl WreckShape {
    fn new(look: &PlanetParams, lighting: &Lighting, pix: f32) -> Self {
        let mut rng = Rng::new(derive_seed(look.seed, 0x3ec4));
        let turn = rng.range(-30.0f32, 30.0).to_radians().sin_cos();
        let mut cuts = vec![rng.range(-0.25, 0.2)];
        if rng.chance(0.5) {
            cuts.push(cuts[0] + rng.range(0.32, 0.45));
        }
        // The stern drifts back, the pieces before it forward and down,
        // turning more the farther they went.
        let pieces = (0..=cuts.len())
            .map(|i| {
                let f = i as f32;
                let spin = if i == 0 { rng.range(2.0f32, 8.0) } else { -rng.range(6.0f32, 11.0) * f };
                Piece {
                    offset: (-0.08 + 0.15 * f + rng.range(-0.03, 0.03), 0.03 - 0.09 * f + rng.range(-0.02, 0.02)),
                    turn: spin.to_radians().sin_cos(),
                }
            })
            .collect();
        let debris = (0..34)
            .map(|_| {
                let c = *rng.pick(&cuts);
                let (x, y) = (c + 0.08 + rng.gauss() * 0.22, rng.gauss() * 0.22);
                (x, y, rng.range(0.008, 0.03).max(0.5 * pix))
            })
            .collect();
        Self {
            turn,
            light: light_in(lighting, turn),
            lighting: lighting.clone(),
            cuts,
            pieces,
            debris,
            hull: look.adjust(look.surface.gradient.sample(0.62)),
            noise: Noise::new(derive_seed(look.seed, 0x3ec5)),
        }
    }

    /// The jagged line of the break `i`, across the hull.
    #[inline]
    fn jag(&self, i: usize, v: f32) -> f32 {
        0.05 * self.noise.fbm(Vec3::new(v * 9.0, i as f32 * 3.7, 2.1), 3, 2.0, 0.5)
    }

    /// Which piece a point of the hull belongs to.
    fn piece_of(&self, u: f32, v: f32) -> usize {
        self.cuts.iter().enumerate().filter(|&(i, &c)| u + self.jag(i, v) > c).count()
    }

    fn shade(&self, x: f32, y: f32) -> [f32; 4] {
        if x.hypot(y) > 1.3 {
            return [0.0; 4];
        }
        let (u, v) = unturn(x, y, self.turn);
        for (k, piece) in self.pieces.iter().enumerate() {
            let (pu, pv) = unturn(u - piece.offset.0, v - piece.offset.1, piece.turn);
            let Some(n) = hull_at(pu, pv) else { continue };
            if self.piece_of(pu, pv) != k {
                continue;
            }
            let plates = 0.82 + 0.18 * self.noise.fbm(Vec3::new(pu * 16.0, pv * 16.0, 0.3), 2, 2.0, 0.5);
            let scorch = smoothstep(0.0, 0.45, self.noise.fbm(Vec3::new(pu * 5.0, pv * 5.0, 5.5), 3, 2.0, 0.5));
            let base = self.hull * (0.75 * plates * (1.0 - 0.75 * scorch));
            // The breaks still glow, and fires burn here and there.
            let edge = self
                .cuts
                .iter()
                .enumerate()
                .filter(|&(i, _)| i + 1 == k || i == k)
                .map(|(i, &c)| (pu + self.jag(i, pv) - c).abs())
                .fold(1.0f32, f32::min);
            let fire = smoothstep(0.62, 0.8, self.noise.fbm(Vec3::new(pu * 11.0, pv * 11.0, 9.1), 2, 2.0, 0.5) + 0.3);
            let glow = EMBER * ((1.0 - smoothstep(0.0, 0.05, edge)) * 0.9 + fire * 0.5);
            return px(lit(base, n, self.light, &self.lighting), glow);
        }
        for &(dx, dy, r) in &self.debris {
            let d = (u - dx).hypot(v - dy);
            if d < r {
                let (nx, ny) = ((u - dx) / r, (v - dy) / r);
                let n = Vec3::new(nx, ny, (1.0 - nx * nx - ny * ny).max(0.0).sqrt());
                return px(lit(self.hull * 0.6, n, self.light, &self.lighting), Color::BLACK);
            }
        }
        [0.0; 4]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn look(kind: PlanetKind, seed: u64) -> PlanetParams {
        let mut p = presets::planet(kind);
        p.seed = seed;
        p
    }

    /// Share of the sprite that is mostly opaque.
    fn coverage(s: &Sprite) -> f32 {
        s.pixels.iter().filter(|p| p[3] > 0.5).count() as f32 / s.pixels.len() as f32
    }

    #[test]
    fn worlds_are_not_special() {
        assert!(sprite_reach(&presets::planet(PlanetKind::Terran)).is_none());
        assert!(sprite_reach(&presets::planet(PlanetKind::Dwarf)).is_none());
        for k in [PlanetKind::Comet, PlanetKind::Station, PlanetKind::Shipyard, PlanetKind::Wreck] {
            assert!(render(&look(k, 3), 20.0, &Lighting::default(), 2).is_some(), "{k}");
        }
    }

    #[test]
    fn a_comet_s_tails_stream_up_and_away_from_the_star() {
        let s = render(&look(PlanetKind::Comet, 7), 12.0, &Lighting::default(), 2).unwrap();
        let (w, h) = (s.width, s.height);
        let light = |x0: usize, x1: usize, y0: usize, y1: usize| -> f32 {
            let mut sum = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = s.pixels[y * w + x];
                    sum += p[0] + p[1] + p[2];
                }
            }
            sum
        };
        // Upper right (away from the star, up) against lower left.
        let away = light(w / 2 + w / 8, w, 0, h / 2 - h / 16);
        let toward = light(0, w / 2 - w / 8, h / 2 + h / 16, h);
        assert!(away > 20.0 * toward.max(1e-3), "away {away}, toward {toward}");
    }

    #[test]
    fn stations_come_in_every_shape() {
        let shapes: std::collections::HashSet<(usize, usize)> = (0..40)
            .map(|seed| StationShape::new(&look(PlanetKind::Station, seed), &Lighting::default(), 0.05))
            .map(|s| (s.rings.len(), s.spokes))
            .collect();
        assert_eq!(shapes.len(), 3, "{shapes:?}");
    }

    #[test]
    fn built_bodies_fill_part_of_their_disk() {
        for (k, lo, hi) in [(PlanetKind::Station, 0.04, 0.5), (PlanetKind::Shipyard, 0.04, 0.45), (PlanetKind::Wreck, 0.02, 0.35)] {
            for seed in 0..6 {
                let s = render(&look(k, seed), 24.0, &Lighting::default(), 2).unwrap();
                let c = coverage(&s);
                assert!((lo..hi).contains(&c), "{k} seed {seed}: coverage {c}");
            }
        }
    }
}
