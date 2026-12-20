//! Destroyed worlds: the stages a planet or moon goes through once struck,
//! and how each is drawn.
//!
//! - `scarred`: still whole, with a glowing wound where the blast struck
//!   (Jedha, Scarif). The sphere shader draws it ([`Scar`]).
//! - `shattered`: a few large chunks drifting apart. The world's outline
//!   still reads; its molten heart glows between them.
//! - `fragments`: many smaller pieces, spread wider, the glow dying.
//! - `field`: a cloud of rocks where the world was.
//! - `spread`: the rocks spread along the orbit: a belt for a planet
//!   ([`debris_belt`]), a ring around its planet for a moon ([`debris_ring`]).
//!
//! Chunks are cut from the intact world as seen: a Voronoi partition of the
//! disk with ragged borders, each cell pushed outward and turned a little.
//! Every pixel of a chunk shows the intact world's pixel it came from, so
//! continents and clouds still line up across the cracks.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::asteroid::{self, AsteroidParams, BeltParams};
use crate::canvas::Sprite;
use crate::color::{Color, Gradient};
use crate::math::{smoothstep, Vec3};
use crate::noise::Noise;
use crate::par::*;
use crate::planet::{Lighting, PlanetParams, RingParams};
use crate::rng::{derive_seed, Rng};
use crate::system::PlanetEntry;

/// How far a world has been destroyed, from intact to spread out.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Ruin {
    #[default]
    Intact,
    Scarred,
    Shattered,
    Fragments,
    Field,
    Spread,
}

impl Ruin {
    pub const ALL: [Ruin; 6] = [Ruin::Intact, Ruin::Scarred, Ruin::Shattered, Ruin::Fragments, Ruin::Field, Ruin::Spread];

    pub fn key(self) -> &'static str {
        match self {
            Ruin::Intact => "intact",
            Ruin::Scarred => "scarred",
            Ruin::Shattered => "shattered",
            Ruin::Fragments => "fragments",
            Ruin::Field => "field",
            Ruin::Spread => "spread",
        }
    }

    pub fn is_intact(&self) -> bool {
        *self == Ruin::Intact
    }

    /// Broken apart: nothing lives there any more.
    pub fn is_destroyed(self) -> bool {
        self >= Ruin::Shattered
    }

    /// Drawn in pieces around where the world was.
    pub fn is_broken(self) -> bool {
        matches!(self, Ruin::Shattered | Ruin::Fragments | Ruin::Field)
    }

    /// Half size of what is drawn, in radii of the world it was.
    pub fn reach(self) -> f32 {
        match self {
            Ruin::Shattered => 1.3,
            Ruin::Fragments => 1.8,
            Ruin::Field => 1.7,
            _ => 1.0,
        }
    }
}

/// Molten rock, glowing (linear light).
const EMBER: Color = Color::new(1.0, 0.3, 0.05);
/// The heart of a world just broken open.
const CORE: Color = Color::new(1.0, 0.56, 0.2);
/// Ash blown over the land around a blast, and the scorched crater floor.
const ASH: Color = Color::new(0.2, 0.19, 0.18);
const SCORCH: Color = Color::new(0.03, 0.026, 0.022);

/// The rock a world is made of, as its broken pieces and debris show it:
/// its land colors, duller and darker. Never near black: the crust of a dark
/// world still catches the light, and its debris must show against space.
pub fn rock_color(look: &PlanetParams) -> Color {
    let land = look.adjust_gradient(&look.surface.gradient).sample(0.5);
    let luma = |c: Color| 0.3 * c.r + 0.55 * c.g + 0.15 * c.b;
    let rock = Color::gray(luma(land)).lerp(land, 0.5) * 0.8;
    let l = luma(rock);
    if l < ROCK_FLOOR {
        rock.lerp(BARE_ROCK, 1.0 - l / ROCK_FLOOR)
    } else {
        rock
    }
}

/// The darkest rock debris is drawn with (linear luminance, about sRGB 0.33).
const ROCK_FLOOR: f32 = 0.09;
/// Plain grey-brown rock, what a dark world's debris turns to.
const BARE_ROCK: Color = Color::new(0.15, 0.135, 0.12);

/// The look a world is drawn with at its stage: a broken world has lost its
/// air, its rings, its cities and (soon) its clouds.
pub fn drawn(look: &PlanetParams) -> std::borrow::Cow<'_, PlanetParams> {
    if !look.ruin.is_broken() {
        return std::borrow::Cow::Borrowed(look);
    }
    let mut p = look.clone();
    p.atmosphere.intensity = 0.0;
    p.atmosphere.haze = 0.0;
    p.atmosphere.glow = 0.0;
    p.rings = None;
    p.lights.coverage = 0.0;
    p.lights.intensity = 0.0;
    p.clouds.opacity *= if look.ruin == Ruin::Shattered { 0.4 } else { 0.0 };
    std::borrow::Cow::Owned(p)
}

// ---- scarred ----------------------------------------------------------------

/// The wound a blast leaves on a world that survives it: a scorched crater
/// with glowing fissures, ringed by rays of ash. It faces the viewer, a
/// little toward the light, whichever way the world turns.
pub(crate) struct Scar {
    center: Vec3,
    /// Angular radius of the crater (radians).
    size: f32,
    noise: Noise,
}

impl Scar {
    pub(crate) fn new(seed: u64) -> Self {
        let mut rng = Rng::new(derive_seed(seed, 0x5ca2));
        Self {
            center: Vec3::new(rng.range(-0.45, -0.1), rng.range(-0.25, 0.3), 1.0).normalize(),
            size: rng.range(0.3, 0.42),
            noise: Noise::new(derive_seed(seed, 0x5ca3)),
        }
    }

    /// At the view-space surface normal `n`: ash cover, crater floor and heat.
    #[inline]
    pub(crate) fn at(&self, n: Vec3) -> (f32, f32, f32) {
        let a = n.dot(self.center).clamp(-1.0, 1.0).acos();
        if a > self.size * 2.6 {
            return (0.0, 0.0, 0.0);
        }
        let t = a / self.size + self.noise.fbm(n * 4.0, 4, 2.0, 0.5) * 0.7;
        let floor = 1.0 - smoothstep(0.85, 1.05, t);
        // Rays: the ash varies around the crater, not away from it.
        let across = n - self.center * n.dot(self.center);
        let rays = if across.length_squared() > 1e-8 {
            0.5 + self.noise.fbm(across.normalize() * 7.0 + Vec3::new(3.3, 1.1, 8.2), 3, 2.0, 0.5) * 1.4
        } else {
            1.0
        };
        let ash = (1.0 - smoothstep(0.9, 2.3, t)) * rays.clamp(0.15, 1.0);
        let cracks = self.noise.ridged(n * 9.0, 4, 2.1, 0.5);
        let heart = 1.0 - smoothstep(0.0, 0.55, t);
        let heat = floor * (smoothstep(0.55, 0.9, cracks) * 0.9 + heart * 0.7);
        (ash, floor, heat)
    }

    /// The wound over an already shaded surface color.
    #[inline]
    pub(crate) fn apply(&self, n: Vec3, col: Color, lit: Color) -> Color {
        let (ash, floor, heat) = self.at(n);
        if ash <= 0.0 && floor <= 0.0 {
            return col;
        }
        let col = col.lerp(ASH * lit, ash * 0.6);
        let col = col.lerp(SCORCH * lit, floor * 0.92);
        col + EMBER * (heat * 1.6)
    }
}

// ---- shattered, fragments ---------------------------------------------------

struct Chunk {
    /// Where the chunk was on the intact disk (its Voronoi site).
    site: (f32, f32),
    /// How far it has drifted, and its turn (cosine, sine).
    drift: (f32, f32),
    cos: f32,
    sin: f32,
    /// Squared reach from its drifted site, with a margin.
    reach2: f32,
}

/// A world cut into chunks: which chunk each point of the intact disk
/// belongs to, on a grid, with its distance to the chunk's border.
struct Pieces {
    chunks: Vec<Chunk>,
    cells: Vec<(u16, f32)>,
    size: usize,
}

const OUTSIDE: u16 = u16::MAX;

impl Pieces {
    fn new(seed: u64, ruin: Ruin, size: usize) -> Self {
        let mut rng = Rng::new(derive_seed(seed, 0x5a77));
        let (count, push0, push1, turn, ragged) = match ruin {
            Ruin::Shattered => (rng.range_usize(7, 10), 0.035, 0.14, 0.07, 0.07),
            _ => (rng.range_usize(22, 30), 0.1, 0.5, 0.5, 0.05),
        };
        // Sites spread over the disk, none too close to another.
        let spacing = 1.05 / (count as f32).sqrt();
        let mut sites: Vec<(f32, f32)> = Vec::new();
        for _ in 0..6000 {
            if sites.len() >= count {
                break;
            }
            let (r, a) = (rng.f32().sqrt() * 0.97, rng.range(0.0, TAU));
            let p = (r * a.cos(), r * a.sin());
            if sites.iter().all(|s| (s.0 - p.0).hypot(s.1 - p.1) > spacing) {
                sites.push(p);
            }
        }
        let noise = Noise::new(derive_seed(seed, 0x5a78));
        let step = 2.0 / size as f32;
        let mut cells = vec![(OUTSIDE, 0.0f32); size * size];
        cells.par_chunks_mut(size).enumerate().for_each(|(j, row)| {
            let y = -1.0 + (j as f32 + 0.5) * step;
            for (i, cell) in row.iter_mut().enumerate() {
                let x = -1.0 + (i as f32 + 0.5) * step;
                if x * x + y * y > 1.0 + 4.0 * step {
                    continue;
                }
                // Ragged borders: the partition is taken at a warped point.
                let p = Vec3::new(x * 2.5, y * 2.5, 0.37);
                let wx = x + noise.fbm(p, 4, 2.1, 0.5) * ragged * 2.0;
                let wy = y + noise.fbm(p + Vec3::new(5.1, 2.7, 1.3), 4, 2.1, 0.5) * ragged * 2.0;
                let (mut d1, mut d2, mut k1) = (f32::INFINITY, f32::INFINITY, 0usize);
                for (k, s) in sites.iter().enumerate() {
                    let d = (wx - s.0).powi(2) + (wy - s.1).powi(2);
                    if d < d1 {
                        (d2, d1, k1) = (d1, d, k);
                    } else if d < d2 {
                        d2 = d;
                    }
                }
                *cell = (k1 as u16, (d2.sqrt() - d1.sqrt()) * 0.5);
            }
        });
        let mut reach = vec![0.0f32; sites.len()];
        for (idx, &(k, _)) in cells.iter().enumerate() {
            if k == OUTSIDE {
                continue;
            }
            let (x, y) = (-1.0 + ((idx % size) as f32 + 0.5) * step, -1.0 + ((idx / size) as f32 + 0.5) * step);
            let s = sites[k as usize];
            reach[k as usize] = reach[k as usize].max((x - s.0).hypot(y - s.1));
        }
        let chunks = sites
            .iter()
            .zip(reach)
            .map(|(&site, reach)| {
                let len = site.0.hypot(site.1);
                let (ux, uy) = if len > 0.05 {
                    (site.0 / len, site.1 / len)
                } else {
                    let a = rng.range(0.0, TAU);
                    (a.cos(), a.sin())
                };
                let push = (push0 + push1 * len) * rng.range(0.75, 1.3);
                let angle = rng.range(-turn, turn);
                let r = reach + 2.0 * step;
                Chunk {
                    site,
                    drift: (ux * push + rng.range(-0.02, 0.02), uy * push + rng.range(-0.02, 0.02)),
                    cos: angle.cos(),
                    sin: angle.sin(),
                    reach2: r * r,
                }
            })
            .collect();
        Self { chunks, cells, size }
    }

    #[inline]
    fn cell(&self, x: f32, y: f32) -> (u16, f32) {
        let n = self.size as f32;
        let i = (((x + 1.0) * 0.5 * n) as usize).min(self.size - 1);
        let j = (((y + 1.0) * 0.5 * n) as usize).min(self.size - 1);
        self.cells[j * self.size + i]
    }

    /// The chunk covering view point `(x, y)` (radii): where on the intact
    /// disk the point came from, and its distance to the chunk's border.
    #[inline]
    fn hit(&self, x: f32, y: f32) -> Option<(f32, f32, f32)> {
        let mut best = None;
        let mut nearest = -1.0f32;
        for (k, c) in self.chunks.iter().enumerate() {
            let (dx, dy) = (x - c.site.0 - c.drift.0, y - c.site.1 - c.drift.1);
            if dx * dx + dy * dy > c.reach2 {
                continue;
            }
            // Undo the turn about the site.
            let qx = c.site.0 + c.cos * dx + c.sin * dy;
            let qy = c.site.1 - c.sin * dx + c.cos * dy;
            let r2 = qx * qx + qy * qy;
            if r2 >= 1.0 {
                continue;
            }
            let (id, edge) = self.cell(qx, qy);
            if id as usize != k {
                continue;
            }
            // Overlaps are rare: the chunk nearer the viewer wins.
            let z = (1.0 - r2).sqrt();
            if z > nearest {
                nearest = z;
                best = Some((qx, qy, edge));
            }
        }
        best
    }
}

/// Draws a shattered or fragmented world, or a field of rocks, `radius`
/// pixels wide when whole, supersampled `ss` times. `surface` shades the
/// intact world at a view-space normal.
pub(crate) fn render_broken(
    look: &PlanetParams,
    radius: f32,
    lighting: &Lighting,
    ss: usize,
    surface: &(dyn Fn(Vec3) -> Color + Sync),
) -> Sprite {
    let ruin = look.ruin;
    if ruin == Ruin::Field {
        return render_field(look, radius, lighting, ss);
    }
    let reach = ruin.reach();
    let half = (radius * reach).ceil() as usize + 2;
    let size = half * 2 * ss;
    let r = radius.max(0.5) * ss as f32;
    let c = size as f32 * 0.5;
    let pieces = Pieces::new(look.seed, ruin, ((2.0 * r) as usize).clamp(96, 1024));
    let rock = rock_color(look);
    let light = lighting.vector();
    let fresh = ruin == Ruin::Shattered;
    let (heat, face, core_r, dust) = if fresh { (1.0, 0.03, 0.5, 0.05) } else { (0.3, 0.022, 0.4, 0.06) };
    let noise = Noise::new(derive_seed(look.seed, 0x91));
    let mut sprite = Sprite::new(size, size);
    sprite.pixels.par_chunks_mut(size).enumerate().for_each(|(py, row)| {
        let y = (c - (py as f32 + 0.5)) / r;
        for (px, out) in row.iter_mut().enumerate() {
            let x = ((px as f32 + 0.5) - c) / r;
            let rr = x.hypot(y);
            if rr > reach {
                continue;
            }
            if let Some((qx, qy, edge)) = pieces.hit(x, y) {
                let n = Vec3::new(qx, qy, (1.0 - qx * qx - qy * qy).max(0.0).sqrt());
                let mut col = surface(n);
                let side = 1.0 - smoothstep(0.0, face, edge);
                if side > 0.0 {
                    // The broken side: bare rock, and the hot inside at the crack.
                    let lit = lighting.color * (n.dot(light).max(0.0) * 0.8 + lighting.ambient + 0.02);
                    col = col.lerp(rock * 0.45 * lit, side);
                    let hot = heat * (1.0 - smoothstep(0.0, face * 0.5, edge)) * (1.0 - 0.6 * qx.hypot(qy));
                    col = col + EMBER * (hot * 1.3);
                }
                *out = [col.r, col.g, col.b, 1.0];
            } else {
                // Between the chunks: the glow of the core, bright at the
                // heart and gone by the rim, and wisps of dust.
                let flicker = 0.75 + 0.5 * noise.fbm(Vec3::new(x * 3.5, y * 3.5, 0.7), 3, 2.0, 0.5);
                let core = heat * (-(rr / core_r).powi(2) * 3.0).exp() * flicker;
                let haze = dust_at(&noise, x, y, rr, reach) * dust;
                let g = CORE * core + rock * haze;
                *out = [g.r, g.g, g.b, 0.0];
            }
        }
    });
    scatter_grit(&mut sprite, look.seed, ruin, r, c, rock, lighting);
    sprite.downsample(ss)
}

/// Wisps of dust around debris (0..about 1): patchy, thinning outward.
#[inline]
fn dust_at(noise: &Noise, x: f32, y: f32, rr: f32, reach: f32) -> f32 {
    let wisps = (noise.fbm(Vec3::new(x * 2.2, y * 2.2, 4.1), 4, 2.0, 0.5) * 1.8 + 0.15).max(0.0);
    (1.0 - smoothstep(reach * 0.3, reach, rr)) * wisps
}

/// Small debris around the chunks: lit pebbles, some still glowing.
fn scatter_grit(sprite: &mut Sprite, seed: u64, ruin: Ruin, r: f32, c: f32, rock: Color, lighting: &Lighting) {
    let mut rng = Rng::new(derive_seed(seed, 0x6a1));
    let (count, near, far, smin, smax) = match ruin {
        Ruin::Shattered => (70, 0.92, 1.25, 0.006, 0.022),
        _ => (170, 0.3, 1.75, 0.006, 0.03),
    };
    let light = lighting.vector();
    let ambient = Color::gray(lighting.ambient + 0.01);
    for _ in 0..count {
        let a = rng.range(0.0, TAU);
        let d = near + (far - near) * rng.f32().sqrt();
        let rad = (smin + (smax - smin) * rng.f32().powi(2)) * r;
        let tint = rng.range(0.7, 1.15);
        let glow = if ruin == Ruin::Shattered && rng.chance(0.3) { rng.range(0.3, 0.9) } else { 0.0 };
        let (cx, cy) = (c + d * a.cos() * r, c - d * a.sin() * r);
        let reach = rad + 1.0;
        let (x0, x1) = ((cx - reach).floor().max(0.0) as usize, ((cx + reach).ceil().max(0.0) as usize).min(sprite.width));
        let (y0, y1) = ((cy - reach).floor().max(0.0) as usize, ((cy + reach).ceil().max(0.0) as usize).min(sprite.height));
        // A pebble under a pixel lights only part of it.
        let size_cover = (rad / 0.5).min(1.0);
        for py in y0..y1 {
            for px in x0..x1 {
                let (ox, oy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                let cover = (rad + 0.5 - ox.hypot(oy)).clamp(0.0, 1.0) * size_cover;
                if cover <= 0.0 {
                    continue;
                }
                let (dx, dy) = (ox / rad.max(0.5), oy / rad.max(0.5));
                let n = Vec3::new(dx, -dy, (1.0 - dx * dx - dy * dy).max(0.0).sqrt());
                let l = n.dot(light);
                let col = rock * tint * (lighting.color * (smoothstep(-0.1, 0.3, l) * l.max(0.0) * 1.3) + ambient) + EMBER * glow;
                let dst = &mut sprite.pixels[py * sprite.width + px];
                let keep = 1.0 - cover;
                *dst = [col.r * cover + dst[0] * keep, col.g * cover + dst[1] * keep, col.b * cover + dst[2] * keep, cover + dst[3] * keep];
            }
        }
    }
}

// ---- field --------------------------------------------------------------------

/// A cloud of rocks where the world was, thickest at its middle.
fn render_field(look: &PlanetParams, radius: f32, lighting: &Lighting, ss: usize) -> Sprite {
    let reach = Ruin::Field.reach();
    let half = (radius * reach).ceil() as usize + 2;
    let size = half * 2 * ss;
    let r = radius.max(0.5) * ss as f32;
    let c = size as f32 * 0.5;
    // Fresh rock, not yet darkened by ages in space: a little brighter.
    let rock = rock_color(look) * 1.5;
    let noise = Noise::new(derive_seed(look.seed, 0xf1e));
    let mut sprite = Sprite::new(size, size);
    // A faint dust haze first, the rocks over it.
    sprite.pixels.par_chunks_mut(size).enumerate().for_each(|(py, row)| {
        let y = (c - (py as f32 + 0.5)) / r;
        for (px, out) in row.iter_mut().enumerate() {
            let x = ((px as f32 + 0.5) - c) / r;
            let rr = x.hypot(y);
            if rr > reach {
                continue;
            }
            let g = rock * (0.05 * dust_at(&noise, x, y, rr, reach));
            *out = [g.r, g.g, g.b, 0.0];
        }
    });

    let mut rng = Rng::new(derive_seed(look.seed, 0xf1f));
    // Rock sizes: bounding radius, in radii of the world. Large enough to
    // read in a system picture, where a world is a few dozen pixels wide.
    let biggest = 0.26;
    let variants = 8;
    let place = |rng: &mut Rng, spread: f32, s: f32| {
        (0..20).find_map(|_| {
            let (x, y) = (rng.gauss() * spread, rng.gauss() * spread * 0.85);
            (x.hypot(y) + s <= reach * 0.96).then_some((x, y))
        })
    };
    let mut rocks: Vec<(f32, f32, f32, f32, usize)> = Vec::new();
    for _ in 0..rng.range_usize(3, 5) {
        let s = rng.range(0.14, biggest);
        if let Some((x, y)) = place(&mut rng, 0.3, s) {
            rocks.push((x, y, s, rng.range(0.85, 1.1), rng.range_usize(0, variants - 1)));
        }
    }
    for _ in 0..100 {
        let s = 0.03 + 0.14 * rng.f32().powi(2);
        if let Some((x, y)) = place(&mut rng, 0.55, s) {
            rocks.push((x, y, s, rng.range(0.7, 1.15), rng.range_usize(0, variants - 1)));
        }
    }
    // Small rocks first, so the large ones sit on top.
    rocks.sort_by(|a, b| a.2.total_cmp(&b.2));

    let lib_px = (2.0 * biggest * r).ceil().max(6.0);
    let lib: Vec<Sprite> = (0..variants)
        .into_par_iter()
        .map(|i| {
            let mut vr = Rng::new(derive_seed(look.seed, 900 + i as u64));
            let a = AsteroidParams {
                seed: vr.seed(),
                color: rock,
                color_variation: 0.35,
                lumpiness: 0.42 * vr.range(0.7, 1.3),
                roughness: 0.07,
                elongation: 1.45 * vr.range(0.8, 1.2),
                craters: 0.35,
                shadows: 1.0,
            };
            asteroid::render_asteroid(&a, lib_px, lighting, 2)
        })
        .collect();
    let ratio = lib[0].width as f32 / lib_px;
    for (x, y, s, tint, v) in rocks {
        blit_scaled(&mut sprite, &lib[v], c + x * r, c - y * r, 2.0 * s * r * ratio, tint);
    }
    sprite.downsample(ss)
}

/// Composites `src` resampled to `size` pixels wide, centered on `(cx, cy)`.
fn blit_scaled(dst: &mut Sprite, src: &Sprite, cx: f32, cy: f32, size: f32, tint: f32) {
    if size <= 0.0 || src.width == 0 {
        return;
    }
    let k = src.width as f32 / size;
    let h = src.height as f32 / k;
    let (left, top) = (cx - size * 0.5, cy - h * 0.5);
    let taps = (k.ceil() as usize).clamp(1, 4);
    let inv = 1.0 / taps as f32;
    let norm = inv * inv;
    let (x0, x1) = (left.floor().max(0.0) as usize, ((left + size).ceil().max(0.0) as usize).min(dst.width));
    let (y0, y1) = (top.floor().max(0.0) as usize, ((top + h).ceil().max(0.0) as usize).min(dst.height));
    for py in y0..y1 {
        for px in x0..x1 {
            let mut acc = [0.0f32; 4];
            for j in 0..taps {
                let fy = py as f32 + (j as f32 + 0.5) * inv;
                for i in 0..taps {
                    let fx = px as f32 + (i as f32 + 0.5) * inv;
                    let s = src.sample_bilinear((fx - left) * k, (fy - top) * k);
                    for ch in 0..4 {
                        acc[ch] += s[ch];
                    }
                }
            }
            let a = acc[3] * norm;
            if a <= 0.0 {
                continue;
            }
            let d = &mut dst.pixels[py * dst.width + px];
            let keep = 1.0 - a;
            let s = norm * tint;
            *d = [acc[0] * s + d[0] * keep, acc[1] * s + d[1] * keep, acc[2] * s + d[2] * keep, a + d[3] * keep];
        }
    }
}

// ---- spread -------------------------------------------------------------------

/// The belt a planet's debris spreads into along its orbit: at least as
/// thick as a system's own belts (a small world's debris still reads as a
/// belt), its rocks a little brighter, fresh from the world's crust.
pub fn debris_belt(p: &PlanetEntry) -> BeltParams {
    let look = &p.look;
    let mut rng = Rng::new(derive_seed(look.seed, 0xbe17));
    let r = p.radius.max(4.0);
    BeltParams {
        seed: derive_seed(look.seed, 0xbe18),
        count: ((r * 12.0) as usize).clamp(220, 360),
        spread_x: (r * 0.6).clamp(11.0, 20.0),
        spread_y: rng.range(330.0, 450.0),
        core: 0.5,
        size_min: 3.0,
        size_max: (r * 0.45).clamp(10.0, 14.0),
        variants: 20,
        asteroid: AsteroidParams {
            color: rock_color(look) * 1.3,
            color_variation: 0.35,
            ..AsteroidParams::default()
        },
        ..BeltParams::default()
    }
}

/// The ring a moon's debris makes around its planet.
pub fn debris_ring(moon: &PlanetParams) -> RingParams {
    let rock = rock_color(moon);
    let dark = rock * 0.55;
    RingParams {
        inner: 1.3,
        outer: 1.85,
        gradient: Gradient::new(vec![(0.0, dark), (0.45, rock), (1.0, dark)]),
        opacity: 0.6,
        bands: 34.0,
        gaps: 1,
    }
}

/// The debris ring a planet wears when one of its moons is spread around
/// it, unless it has rings already (the debris joins them).
pub fn debris_ring_for(p: &PlanetEntry) -> Option<RingParams> {
    if p.look.rings.is_some() {
        return None;
    }
    p.moons.iter().find(|m| m.look.ruin == Ruin::Spread).map(|m| debris_ring(&m.look))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::render_planet;
    use crate::presets::{self, PlanetKind};

    fn world(ruin: Ruin) -> PlanetParams {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = 7;
        p.ruin = ruin;
        p
    }

    /// How far solid pixels reach from the center (in radii of the world),
    /// covered pixels (alpha > 0.5) and glowing orange pixels.
    fn coverage(ruin: Ruin) -> (f32, usize, usize) {
        let radius = 40.0;
        let s = render_planet(&world(ruin), radius, &Lighting::default(), 2).sprite;
        let c = s.width as f32 * 0.5;
        let solid: Vec<f32> = s
            .pixels
            .iter()
            .enumerate()
            .filter(|(_, p)| p[3] > 0.5)
            .map(|(i, _)| ((i % s.width) as f32 + 0.5 - c).hypot((i / s.width) as f32 + 0.5 - c) / radius)
            .collect();
        let hot = s.pixels.iter().filter(|p| p[0] > 0.25 && p[0] > p[2] * 2.5).count();
        (solid.iter().copied().fold(0.0, f32::max), solid.len(), hot)
    }

    #[test]
    fn stages_round_trip_and_order() {
        for r in Ruin::ALL {
            let json = serde_json::to_string(&r).unwrap();
            assert_eq!(json, format!("\"{}\"", r.key()));
            assert_eq!(serde_json::from_str::<Ruin>(&json).unwrap(), r);
        }
        assert!(!Ruin::Scarred.is_destroyed() && Ruin::Shattered.is_destroyed() && Ruin::Spread.is_destroyed());
        // Intact looks keep their JSON as it was.
        let json = serde_json::to_value(world(Ruin::Intact)).unwrap();
        assert!(json.get("ruin").is_none());
        let json = serde_json::to_value(world(Ruin::Field)).unwrap();
        assert_eq!(json["ruin"], "field");
    }

    #[test]
    fn a_scarred_world_glows_where_it_was_struck() {
        let (_, solid, hot) = coverage(Ruin::Intact);
        let (_, scarred_solid, scarred_hot) = coverage(Ruin::Scarred);
        assert_eq!(solid, scarred_solid, "a scarred world is still whole");
        assert!(scarred_hot > hot + 20, "no glowing wound: {hot} -> {scarred_hot}");
    }

    #[test]
    fn broken_worlds_spread_out_and_thin() {
        let (w0, solid0, _) = coverage(Ruin::Intact);
        let (w1, solid1, hot1) = coverage(Ruin::Shattered);
        let (w2, solid2, hot2) = coverage(Ruin::Fragments);
        let (w3, solid3, _) = coverage(Ruin::Field);
        // The debris reaches farther out than the world did, and spreads.
        assert!(w0 < 1.05 && w1 > 1.05 && w2 > w1 && w3 > w0, "reach {w0} {w1} {w2} {w3}");
        // Chunks keep most of the disk; fragments less; a field far less.
        assert!(solid1 > solid0 * 7 / 10 && solid1 < solid0, "shattered {solid1} of {solid0}");
        assert!(solid2 < solid1, "fragments {solid2} vs shattered {solid1}");
        assert!(solid3 < solid0 / 2 && solid3 > 20, "field {solid3}");
        // Freshly broken, the cracks glow; the fragments have cooled.
        assert!(hot1 > hot2, "glow {hot1} vs {hot2}");
    }

    #[test]
    fn a_spread_body_draws_nothing_by_itself() {
        let s = render_planet(&world(Ruin::Spread), 40.0, &Lighting::default(), 2).sprite;
        assert!(s.pixels.iter().all(|p| p[3] == 0.0 && p[0] == 0.0));
    }

    #[test]
    fn debris_takes_the_world_s_colors() {
        let mut p = presets::planet(PlanetKind::Lava);
        p.seed = 2;
        let rock = rock_color(&p);
        let ring = debris_ring(&p);
        assert_eq!(ring.gradient.sample(0.45), rock);
        assert!(ring.inner > 1.0 && ring.outer > ring.inner);
    }

    #[test]
    fn debris_of_a_dark_world_still_shows() {
        let luma = |c: Color| 0.3 * c.r + 0.55 * c.g + 0.15 * c.b;
        for kind in [PlanetKind::Dark, PlanetKind::Lava, PlanetKind::Crystal, PlanetKind::Terran] {
            let p = presets::planet(kind);
            assert!(luma(rock_color(&p)) >= ROCK_FLOOR * 0.99, "{kind:?}: {:?}", rock_color(&p));
        }
        // A bright world keeps its own color.
        let p = presets::planet(PlanetKind::Crystal);
        let land = p.adjust_gradient(&p.surface.gradient).sample(0.5);
        assert_eq!(rock_color(&p), Color::gray(luma(land)).lerp(land, 0.5) * 0.8);
    }
}
