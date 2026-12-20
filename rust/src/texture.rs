//! Equirectangular (longitude/latitude) texture generation for planets and moons.
//!
//! Each texel is mapped to a point on the unit sphere and noise is sampled in
//! 3D, so textures are seamless (no seam at the date line, no pinching at the
//! poles) and can be exported for use in 3D tools. Thresholds such as sea
//! level and cloud cover are given as area fractions and resolved with
//! area-weighted quantiles, which keeps parameters intuitive.
//!
//! Every world is built from the same layers, each off by default:
//!
//! - terrain (height field) or latitude bands, colored by gradients;
//! - biomes, optionally gathered by latitude (climate zones);
//! - oceans, and lakes in local hollows;
//! - terraces (mesas), dunes, craters, polar caps and snow;
//! - a crack network (canyons, ice cracks, lava rivers, glowing veins);
//! - storms swirling the bands of giants;
//! - city lights: many points of light of uneven brightness, laid out in
//!   sixteen patterns (plus an overlay), in two colors, on land, sea or sky;
//! - and clouds.

use crate::par::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::canvas::Canvas;
use crate::color::{Color, Ramp};
use crate::math::{lerp, smoothstep, Mat3, Vec3};
use crate::noise::{Cell, Noise};
use crate::planet::{CloudParams, CloudPattern, LightPattern, LightsParams, PlanetParams, SurfaceStyle};
use crate::rng::{derive_seed, Rng};

/// One texel: surface color plus the maps the sphere shader needs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Texel {
    pub albedo: Color,
    /// Normalized land elevation (0 at sea level), used for relief shading.
    pub height: f32,
    pub specular: f32,
    pub emission: f32,
    /// City lights (night side; by day too with `lights.day`).
    pub lights: f32,
    /// Which light color: 0 = `lights.color`, 1 = `lights.color2`.
    pub light_tint: f32,
    /// Cloud opacity.
    pub cloud: f32,
    /// Opacity of the veil, the thin layer above the clouds.
    pub veil: f32,
    /// Lightning in the clouds (night side).
    pub flash: f32,
}

impl Texel {
    #[inline]
    fn lerp(&self, o: &Texel, t: f32) -> Texel {
        Texel {
            albedo: self.albedo.lerp(o.albedo, t),
            height: lerp(self.height, o.height, t),
            specular: lerp(self.specular, o.specular, t),
            emission: lerp(self.emission, o.emission, t),
            lights: lerp(self.lights, o.lights, t),
            light_tint: lerp(self.light_tint, o.light_tint, t),
            cloud: lerp(self.cloud, o.cloud, t),
            veil: lerp(self.veil, o.veil, t),
            flash: lerp(self.flash, o.flash, t),
        }
    }
}

/// An equirectangular texture: `width = 2 * height`, u = longitude, v = latitude
/// (north at the top).
pub struct PlanetTexture {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<Texel>,
}

/// Unit-sphere direction for texture coordinates `(u, v)` in `[0, 1]`.
#[inline]
pub fn sphere_point(u: f32, v: f32) -> Vec3 {
    let lon = (u - 0.5) * TAU;
    let lat = (0.5 - v) * PI;
    from_lat_lon(lat, lon)
}

#[inline]
fn from_lat_lon(lat: f32, lon: f32) -> Vec3 {
    let (slat, clat) = lat.sin_cos();
    let (slon, clon) = lon.sin_cos();
    Vec3::new(clat * slon, slat, clat * clon)
}

/// Texture width giving about one texel per rendered pixel at the equator.
pub fn auto_width(radius_px: f32) -> usize {
    let w = (TAU * radius_px).ceil() as usize;
    (w.div_ceil(16) * 16).clamp(128, 8192)
}

impl PlanetTexture {
    #[inline]
    fn coords(&self, u: f32, v: f32) -> (usize, usize, usize, usize, f32, f32) {
        let x = u * self.width as f32 - 0.5;
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let xf = x.floor();
        let x0 = (xf as i64).rem_euclid(self.width as i64) as usize;
        let x1 = if x0 + 1 == self.width { 0 } else { x0 + 1 };
        let y0 = y.floor() as usize;
        let y1 = (y0 + 1).min(self.height - 1);
        (x0, x1, y0, y1, x - xf, y - y0 as f32)
    }

    /// Bilinear sample, wrapping in longitude.
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> Texel {
        let (x0, x1, y0, y1, fx, fy) = self.coords(u, v);
        let w = self.width;
        let t = &self.texels;
        let top = t[y0 * w + x0].lerp(&t[y0 * w + x1], fx);
        let bottom = t[y1 * w + x0].lerp(&t[y1 * w + x1], fx);
        top.lerp(&bottom, fy)
    }

    /// Bilinear sample of the height map only.
    #[inline]
    pub fn height_at(&self, u: f32, v: f32) -> f32 {
        let (x0, x1, y0, y1, fx, fy) = self.coords(u, v);
        let w = self.width;
        let h = |i: usize| self.texels[i].height;
        let top = lerp(h(y0 * w + x0), h(y0 * w + x1), fx);
        let bottom = lerp(h(y1 * w + x0), h(y1 * w + x1), fx);
        lerp(top, bottom, fy)
    }

    /// Surface color with the clouds and the veil composited, for export.
    pub fn color_canvas(&self, clouds: &CloudParams) -> Canvas {
        Canvas {
            width: self.width,
            height: self.height,
            pixels: self
                .texels
                .par_iter()
                .map(|t| t.albedo.lerp(clouds.color, t.cloud).lerp(clouds.veil_color, t.veil))
                .collect(),
        }
    }

    /// A data map as raw 8-bit grayscale RGB (no gamma), for export.
    pub fn map_rgb8(&self, get: impl Fn(&Texel) -> f32 + Sync) -> Vec<u8> {
        self.texels
            .par_iter()
            .flat_map_iter(|t| {
                let v = (get(t).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                [v, v, v]
            })
            .collect()
    }
}

#[derive(Clone, Copy, Default)]
struct Fields {
    /// Height, biome mix, clouds.
    h: f32,
    m: f32,
    c: f32,
    /// Settled regions; inside them, the city lights (spots), the density
    /// of the pattern (0..1) and its second color share (0..1). Cities are
    /// only drawn where settled.
    l: f32,
    d: f32,
    g: f32,
    t: f32,
    /// Lake noise, crack lines (0..1), dune ripples (0..1), storm cores (0..1).
    lk: f32,
    k: f32,
    u: f32,
    s: f32,
    /// Clouds of cyclones and tempests (0..1, on top of the cloud noise `c`),
    /// the clear eyes of cyclones (0..1), the veil noise and lightning (0..1).
    cb: f32,
    ce: f32,
    cv: f32,
    fl: f32,
}

/// A spiral storm of the cloud layer: its center and tangent frame, angular
/// radius (radians) and turn (+1 north, -1 south).
struct Cyclone {
    center: Vec3,
    e1: Vec3,
    e2: Vec3,
    size: f32,
    spin: f32,
}

/// Cyclones of a cloud layer, kept apart: the first is the largest.
fn cyclones(c: &CloudParams, seed: u64) -> Vec<Cyclone> {
    if c.opacity <= 0.0 || c.cyclones <= 0.0 {
        return Vec::new();
    }
    let mut rng = Rng::new(derive_seed(seed, 20));
    let n = 1 + (c.cyclones.clamp(0.0, 1.0) * 5.0).round() as usize;
    let mut out: Vec<Cyclone> = Vec::with_capacity(n);
    for i in 0..n * 6 {
        if out.len() == n {
            break;
        }
        let spin = if rng.chance(0.5) { 1.0 } else { -1.0 };
        // Never on the equator, where they cannot turn, nor at the poles.
        let lat = spin * rng.range(0.2, 0.9);
        let lon = rng.range(-PI, PI);
        let big = if i == 0 { 1.0 } else { rng.range(0.45, 0.85) };
        let size = c.storm_size.max(0.05) * 0.26 * big;
        let center = from_lat_lon(lat, lon);
        if out.iter().any(|o| o.center.dot(center).clamp(-1.0, 1.0).acos() < (o.size + size) * 1.7) {
            continue;
        }
        let (e1, e2) = tangent_frame(center);
        out.push(Cyclone { center, e1, e2, size, spin });
    }
    out
}

/// Rotates `p` about the unit axis `k` by `angle` (Rodrigues).
#[inline]
fn rotate(p: Vec3, k: Vec3, angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    p * c + k.cross(p) * s + k * (k.dot(p) * (1.0 - c))
}

/// An oval storm of a banded world (angles in radians).
struct Storm {
    lat: f32,
    lon: f32,
    size: f32,
    spin: f32,
}

/// How strongly lakes prefer low ground over the lake noise alone.
const LAKE_LOWLAND: f32 = 0.8;

/// Width of the streets, avenues and rings of city patterns, in radians.
const LINE: f32 = 0.006;
/// Faint glow over settled regions, between the points of light.
const CITY_GLOW: f32 = 0.02;
/// Glow of the densest structures (streets, rings) between their points.
const STREET_GLOW: f32 = 0.25;
/// Share of the points of a district lit in the other color, when there
/// are two.
const SPOT_FLIP: f32 = 0.06;

/// One size of the points of light cities are made of.
struct SpotSize {
    /// Points per radian (one per cell of a jittered grid).
    freq: f32,
    /// Share of the light this size gives at density `x`: `weight * x^power`
    /// (before the shares are normalized).
    weight: f32,
    power: i32,
    /// Mean brightness of a point.
    gain: f32,
}

/// Large bright points where the pattern is dense, many small faint ones
/// wherever it is not empty.
const SPOT_SIZES: [SpotSize; 3] = [
    SpotSize { freq: 45.0, weight: 0.55, power: 2, gain: 2.4 },
    SpotSize { freq: 100.0, weight: 0.3, power: 1, gain: 1.5 },
    SpotSize { freq: 220.0, weight: 0.15, power: 0, gain: 0.8 },
];
/// Mean light of the points at density 1; it goes as the density squared,
/// like the glow of the streets, so lines too fine for a texel can be
/// dimmed without losing light (see `Noises::line`).
const SPOT_LIGHT: f32 = 0.35;
/// Radius of a point, in cells of its grid.
const SPOT_R: f32 = 0.25;
/// Light of one point per unit volume of its grid (a Gaussian of radius
/// `SPOT_R`, pi^1.5 r^3, cut off at twice that radius): the mean light of
/// points lit everywhere.
const SPOT_VOLUME: f32 = 5.568_328 * SPOT_R * SPOT_R * SPOT_R * 0.954;

struct Noises {
    terrain: Noise,
    warper: Noise,
    detail: Noise,
    biome: Noise,
    crater: Noise,
    cloud: Noise,
    cloud_warp: Noise,
    city: Noise,
    town: Noise,
    lake: Noise,
    crack: Noise,
    dune: Noise,
    /// Which districts take the second light color.
    tint: Noise,
    /// Where the spots of light of each size sit.
    spot: [Noise; 3],
    /// The veil and the tempests.
    veil: Noise,
    tempest: Noise,
    cyclones: Vec<Cyclone>,
    storms: Vec<Storm>,
    /// Axes of the great circles traffic lanes follow.
    lanes: Vec<Vec3>,
    /// Angular size of a texel: thin lines are never thinner, so they stay
    /// smooth at any resolution without moving.
    px: f32,
    /// City light goes as the pattern's value to the power 1 / `line_root`.
    line_root: f32,
}

impl Noises {
    fn new(params: &PlanetParams, width: usize) -> Self {
        let seed = params.seed;
        let mut rng = Rng::new(derive_seed(seed, 16));
        let lanes = (0..24)
            .map(|_| {
                let z = rng.range(-1.0, 1.0);
                let a = rng.range(0.0, TAU);
                let r = (1.0 - z * z).max(0.0).sqrt();
                Vec3::new(r * a.cos(), r * a.sin(), z)
            })
            .collect();
        let s = &params.surface;
        let storms = if s.style == SurfaceStyle::Banded && s.storms > 0.0 {
            let mut rng = Rng::new(derive_seed(seed, 14));
            let n = 1 + (s.storms.clamp(0.0, 1.0) * 7.0).round() as usize;
            (0..n)
                .map(|i| {
                    // The first storm is the great one, the others smaller.
                    let big = if i == 0 { 1.0 } else { rng.range(0.3, 0.65) };
                    Storm {
                        lat: rng.range(-0.9, 0.9),
                        lon: rng.range(-PI, PI),
                        size: s.storm_size.max(0.05) * 0.16 * big * rng.range(0.85, 1.15),
                        spin: if rng.chance(0.75) { 1.0 } else { -1.0 },
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            terrain: Noise::new(derive_seed(seed, 1)),
            warper: Noise::new(derive_seed(seed, 2)),
            detail: Noise::new(derive_seed(seed, 3)),
            biome: Noise::new(derive_seed(seed, 4)),
            crater: Noise::new(derive_seed(seed, 5)),
            cloud: Noise::new(derive_seed(seed, 6)),
            cloud_warp: Noise::new(derive_seed(seed, 7)),
            city: Noise::new(derive_seed(seed, 8)),
            town: Noise::new(derive_seed(seed, 9)),
            lake: Noise::new(derive_seed(seed, 10)),
            crack: Noise::new(derive_seed(seed, 11)),
            dune: Noise::new(derive_seed(seed, 12)),
            tint: Noise::new(derive_seed(seed, 15)),
            spot: [17, 18, 19].map(|k| Noise::new(derive_seed(seed, k))),
            veil: Noise::new(derive_seed(seed, 21)),
            tempest: Noise::new(derive_seed(seed, 22)),
            cyclones: cyclones(&params.clouds, seed),
            storms,
            lanes,
            px: TAU / width.max(16) as f32,
            // Light goes as the density squared; the density as the pattern
            // (world-cities) or its square (towns gather on it); see `city`.
            line_root: 1.0 / (2.0 * (2.0 - smoothstep(0.6, 1.0, params.lights.coverage))),
        }
    }

    fn fields(&self, p: Vec3, params: &PlanetParams) -> Fields {
        let s = &params.surface;
        let mut out = Fields::default();
        match s.style {
            SurfaceStyle::Rocky => {
                let q = self.warper.warp(p * s.scale, s.warp, 3);
                let mut h = self.terrain.fbm(q, s.octaves, s.lacunarity, s.persistence);
                if s.ridged > 0.0 {
                    let r = self.detail.ridged(q * 1.3, s.octaves.min(6), s.lacunarity, 0.5);
                    h = lerp(h, (r - 0.35) * 0.6, s.ridged.clamp(0.0, 1.0));
                }
                if s.craters > 0.0 {
                    let mut amp = s.crater_depth;
                    let mut freq = s.crater_scale;
                    for o in 0..3 {
                        let offset = Vec3::new(o as f32 * 37.1, o as f32 * -11.3, 0.0);
                        h += self.crater.craters(p * freq + offset, s.craters) * amp;
                        amp *= 0.5;
                        freq *= 2.1;
                    }
                }
                if s.cracks > 0.0 {
                    out.k = self.cracks(p, params);
                    h -= out.k * s.crack_depth * 0.2;
                }
                out.h = h;
                if s.biome_mix > 0.0 || s.ice_caps > 0.0 || s.zones > 0.0 {
                    out.m = self.biome.fbm(p * s.biome_scale, 4, 2.0, 0.5);
                }
                if s.lakes > 0.0 {
                    out.lk = self.lake.fbm(p * s.lake_scale.max(0.1), 4, 2.0, 0.5);
                }
                if s.dunes > 0.0 {
                    let dq = self.dune.warp(p * (5.0 * s.dune_scale.max(0.05)), 0.5, 2);
                    // Ridges long along the parallels, packed north to south.
                    out.u = self.dune.ridged(Vec3::new(dq.x * 0.6, dq.y * 4.0, dq.z * 0.6) * 3.0, 3, 2.0, 0.5);
                }
            }
            SurfaceStyle::Banded => {
                let (p, storm) = self.swirl(p);
                out.s = storm;
                let lat_n = p.y.clamp(-1.0, 1.0).asin() / FRAC_PI_2;
                // Zonal winds: eddies are long in longitude and thin in latitude.
                let zonal = Vec3::new(p.x, p.y * 3.0, p.z);
                let q = self.warper.warp(zonal * s.scale, s.warp, 3);
                let turb = self.terrain.fbm(q, s.octaves, s.lacunarity, s.persistence);
                let arg = lat_n * s.bands + turb * s.turbulence * 4.0;
                let band = self.biome.fbm(Vec3::new(arg, 0.37, 0.71), 4, 2.0, 0.5);
                let streak = self.detail.perlin(Vec3::new(q.x * 3.0, arg * 6.0, q.z * 3.0)) * 0.12;
                out.h = band + streak;
            }
        }
        let lt = &params.lights;
        if lt.coverage > 0.0 {
            // Settled regions (on giants: cities aloft); their pattern is
            // drawn later, only where they are settled.
            let q = self.city.warp(p * lt.scale.max(0.1), 0.5, 2);
            out.l = self.city.fbm(q, 4, 2.0, 0.5);
        }
        if params.clouds.opacity > 0.0 {
            self.clouds(p, &params.clouds, &mut out);
        }
        out
    }

    /// The cloud fields at `p`: the main layer's noise in its pattern, curled
    /// by the cyclones; the clouds of the cyclones and tempests themselves
    /// with the cyclones' eyes and the lightning; the veil's noise.
    fn clouds(&self, p: Vec3, c: &CloudParams, out: &mut Fields) {
        // Cyclones curl the clouds around them, most at their center, and add
        // spiral arms around a dense eyewall and a clear eye.
        let mut q = p;
        let mut boost: f32 = 0.0;
        for cy in &self.cyclones {
            let d = p.dot(cy.center).clamp(-1.0, 1.0).acos();
            let r = d / cy.size;
            if r >= 2.2 {
                continue;
            }
            q = rotate(q, cy.center, cy.spin * 3.5 * (-r * r * 1.1).exp());
            let theta = p.dot(cy.e2).atan2(p.dot(cy.e1));
            // Two logarithmic spiral arms, winding in toward the eye.
            let arm = 0.5 + 0.5 * (2.0 * theta - cy.spin * 3.2 * (r + 0.04).ln()).cos();
            let arms = (-r * r * 0.55).exp() * (0.25 + 0.95 * arm.powf(1.5));
            let wall = (-((r - 0.17) / 0.09).powi(2)).exp();
            let core = 1.0 - smoothstep(0.15, 0.7, r);
            boost = boost.max((arms + 0.7 * wall + 0.7 * core).min(1.0));
            out.ce = out.ce.max(1.0 - smoothstep(0.05, 0.11, r));
        }

        let sp = Vec3::new(q.x, q.y * c.stretch, q.z) * c.scale;
        let oct = c.octaves.max(1);
        out.c = match c.pattern {
            CloudPattern::Billows => self.cloud.fbm(self.cloud_warp.warp(sp, c.warp, 3), oct, 2.0, 0.5),
            CloudPattern::Streaks => {
                // Thin ridges drawn out along the winds, in patches.
                let w = self.cloud_warp.warp(Vec3::new(sp.x, sp.y * 2.5, sp.z), c.warp * 0.8, 3);
                let streaks = self.cloud.ridged(w, oct.min(6), 2.0, 0.55);
                let patches = self.cloud_warp.fbm(sp * 0.6, 3, 2.0, 0.5);
                streaks * 0.6 + patches * 1.2
            }
            CloudPattern::Cells => {
                // Puffs of many sizes on a jittered grid, gathered in clusters.
                let w = self.cloud_warp.warp(sp, c.warp * 0.5, 2);
                let cell = self.cloud.cells(w * 3.5);
                let puff = 1.0 - smoothstep(0.1, 0.8, cell.d1 * (0.55 + 0.9 * cell.rand(0)));
                let gather = self.cloud.fbm(w * 0.5, 3, 2.0, 0.5);
                let detail = self.cloud_warp.fbm(w * 4.0, oct.min(4), 2.0, 0.5);
                1.3 * gather + 0.4 * puff + 0.15 * detail
            }
            CloudPattern::Belts => {
                let lat = q.y.clamp(-1.0, 1.0).asin();
                let n = self.cloud.fbm(self.cloud_warp.warp(sp, c.warp, 3), oct, 2.0, 0.5);
                n + 0.22 * (6.0 * lat).cos()
            }
            CloudPattern::Swirls => {
                // Warped twice: eddies inside eddies.
                let w = self.cloud_warp.warp(sp, c.warp + 0.6, 3);
                let w = self.cloud.warp(w * 1.4, c.warp + 0.4, 3);
                self.cloud.fbm(w, oct, 2.0, 0.5)
            }
        };

        if c.tempests > 0.0 {
            // Towering storm clusters on part of a grid: a dense lumpy core
            // and its anvil, spread downwind (east).
            let size = c.storm_size.max(0.05);
            let share = c.tempests.clamp(0.0, 1.0) * 0.6;
            let lightning = c.lightning.clamp(0.0, 1.0);
            let mut lump = None;
            sites(&self.tempest, p, 3.0 / size, 0.75, |s| {
                let cell = &s.cell;
                if cell.rand(0) >= share {
                    return;
                }
                // The anvil reaches 2.15 radii downwind: within the sites' reach.
                let rad = 0.18 + 0.16 * cell.rand(1);
                let k = s.d / rad;
                let anvil = ((s.x - 0.5 * rad) / (1.5 * rad)).hypot(s.y / (0.9 * rad));
                if k >= 1.6 && anvil >= 1.4 {
                    return;
                }
                let n = *lump.get_or_insert_with(|| self.tempest.fbm(p * (18.0 / size), 4, 2.0, 0.5));
                let tower = 1.0 - smoothstep(0.55, 1.05, k + 0.5 * n);
                let spread = 0.9 * (1.0 - smoothstep(0.5, 1.1, anvil + 0.4 * n));
                boost = boost.max(tower.max(spread));
                if lightning > 0.0 && k < 1.0 {
                    // A few flashes around the core, some of them dim.
                    for j in 0..4 {
                        let lit = cell.rand(10 + j);
                        if lit < 0.3 {
                            continue;
                        }
                        let ox = (cell.rand(20 + j) - 0.5) * 1.1 * rad;
                        let oy = (cell.rand(30 + j) - 0.5) * 1.1 * rad;
                        let q = (s.x - ox).hypot(s.y - oy) / (0.22 * rad);
                        out.fl = out.fl.max((-q * q).exp() * lit * lightning * 1.4);
                    }
                }
            });
        }
        // The layer's own texture breaks up the storms' clouds.
        out.cb = boost * (0.85 + 0.4 * out.c).clamp(0.6, 1.1);

        if c.veil > 0.0 {
            // Thin wisps along the winds.
            let vp = Vec3::new(p.x, p.y * 1.6 * c.stretch.max(0.3), p.z) * c.veil_scale.max(0.1);
            out.cv = self.veil.fbm(self.veil.warp(vp, 1.0, 3), 5, 2.0, 0.5);
        }
    }

    /// Crack lines (0..1): the zero crossings of a warped noise form a
    /// meandering network; a second noise keeps only part of it unless
    /// `cracks` is high.
    fn cracks(&self, p: Vec3, params: &PlanetParams) -> f32 {
        let s = &params.surface;
        let scale = s.crack_scale.max(0.1);
        let cq = self.crack.warp(p * scale, 0.5, 2);
        let n = self.crack.fbm(cq, 4, 2.0, 0.5);
        let width = 0.006 + 0.05 * s.crack_width.clamp(0.0, 1.0);
        let line = 1.0 - smoothstep(width * 0.35, width, n.abs());
        if line <= 0.0 {
            return 0.0;
        }
        let reach = self.crack.fbm(p * (scale * 0.4) + Vec3::new(9.1, 3.3, -4.7), 3, 2.0, 0.5);
        let mask = smoothstep(-0.08, 0.08, reach + (s.cracks.clamp(0.0, 1.0) - 0.5) * 0.7);
        line * mask
    }

    /// Swirls `p` around the storms of a banded world: returns the point to
    /// sample the bands at, and how deep inside a storm core it is (0..1).
    fn swirl(&self, p: Vec3) -> (Vec3, f32) {
        if self.storms.is_empty() {
            return (p, 0.0);
        }
        let mut lat = p.y.clamp(-1.0, 1.0).asin();
        let mut lon = p.x.atan2(p.z);
        let mut core: f32 = 0.0;
        for st in &self.storms {
            let c = st.lat.cos().max(0.2);
            let mut dlon = lon - st.lon;
            dlon -= TAU * (dlon / TAU).round();
            // Local frame in radians of arc: east, north. Ovals are twice as
            // wide as tall; the swirl turns in the oval's own frame.
            let (x, y) = (dlon * c * 0.5, lat - st.lat);
            let d = (x * x + y * y).sqrt() / st.size;
            if d >= 1.6 {
                continue;
            }
            let a = st.spin * 2.6 * (-d * d * 1.8).exp();
            let (sa, ca) = a.sin_cos();
            let (rx, ry) = (x * ca - y * sa, x * sa + y * ca);
            lon = st.lon + rx * 2.0 / c;
            lat = st.lat + ry;
            core = core.max(1.0 - smoothstep(0.3, 0.85, d));
        }
        (from_lat_lon(lat.clamp(-FRAC_PI_2, FRAC_PI_2), lon), core)
    }

    /// City lights inside a settled region, where `amount` (0..1) says how
    /// settled: the light of the points the cities are made of, the density
    /// of the pattern there (0..1), and the share of the second color (0..1).
    fn city(&self, p: Vec3, h: f32, lt: &LightsParams, amount: f32) -> (f32, f32, f32) {
        let ps = lt.pattern_scale.max(0.05);
        let (mut d, mut k) = self.city_pattern(p, h, lt.pattern, ps);
        let mix = lt.overlay_mix.clamp(0.0, 1.0);
        if mix > 0.0 {
            // The overlay is drawn finer, so a pattern can overlay itself.
            let (d2, k2) = self.city_pattern(p, h, lt.overlay, ps * 1.6);
            if d2 * mix > d {
                (d, k) = (d2 * mix, k2);
            }
        }
        // Towns gather on the pattern's structures; a world-city fills it.
        // Some quarters are busier than others.
        let d = d.clamp(0.0, 1.0);
        let world_city = smoothstep(0.6, 1.0, lt.coverage);
        let quarter = spread01(self.tint.perlin(p * 7.0 + Vec3::new(11.3, -4.2, 6.1)));
        let density = d * lerp(d, 1.0, world_city) * amount * (0.55 + 0.45 * quarter);
        // Districts drawn below `color_mix` take the second color, and a few
        // points of every district the other one.
        let m = lt.color_mix.clamp(0.0, 1.0);
        let (tint, flip) = if m <= 0.0 {
            (0.0, 0.0)
        } else if m >= 1.0 {
            (1.0, 0.0)
        } else {
            (1.0 - smoothstep(m - 0.01, m + 0.01, k), SPOT_FLIP)
        };
        let (spots, other) = self.spots(p, density, lt, flip);
        // Streets and rings glow between their points, so they read as
        // threads of light; a faint glow covers the whole settled region.
        // Both glow in the first color: the second one is only in points.
        let light = spots + STREET_GLOW * density * density + CITY_GLOW * amount;
        let second = (spots - other) * tint + other * (1.0 - tint);
        (light, density, (second / light.max(1e-6)).clamp(0.0, 1.0))
    }

    /// The points of light cities are made of, at `density` (0..1): more of
    /// them, and larger ones, where it is high, of uneven brightness. Points
    /// finer than a texel are drawn wider and dimmer, then averaged out, so
    /// a city keeps its light at every resolution. Returns their light and
    /// the part of it from the `flip` share of points in the other color.
    fn spots(&self, p: Vec3, density: f32, lt: &LightsParams, flip: f32) -> (f32, f32) {
        if density <= 0.0 {
            return (0.0, 0.0);
        }
        let size = lt.spot_size.clamp(0.2, 5.0);
        let var = lt.variation.clamp(0.0, 1.0);
        let x = density.min(1.0);
        let share = |s: &SpotSize| s.weight * x.powi(s.power);
        let total = SPOT_LIGHT * x * x / SPOT_SIZES.iter().map(share).sum::<f32>();
        let (mut light, mut other) = (0.0, 0.0);
        for (s, noise) in SPOT_SIZES.iter().zip(&self.spot) {
            // How many points of this size light, for its share of the light.
            let chance = (total * share(s) / (s.gain * SPOT_VOLUME)).min(1.0);
            if chance <= 0.0 {
                continue;
            }
            let f = s.freq / size;
            let mean = chance * s.gain * SPOT_VOLUME;
            // Radius in cells of the grid: at least about half a texel.
            let need = SPOT_R.max(0.55 * self.px * f);
            let sharp = 1.0 - smoothstep(0.3, 0.42, need);
            let (mut l, mut o) = (mean, mean * flip);
            if sharp > 0.0 {
                let r = need.min(0.42);
                // Wider points are dimmer: the same light in all.
                let gain = s.gain * (SPOT_R / r).powi(3);
                let inv = 1.0 / (r * r);
                let (mut sum, mut sec) = (0.0, 0.0);
                noise.points_near(p * f, 2.0 * r, |c| {
                    let gate = c.rand(1);
                    let on = smoothstep(gate - 0.05, gate + 0.05, chance);
                    if on > 0.0 {
                        // Brightness averaging 1: a few bright, many faint.
                        let b = 1.0 + var * (4.0 * c.rand(2).powi(3) - 1.0);
                        let v = on * b * (-c.d1 * inv).exp();
                        sum += v;
                        if c.rand(3) < flip {
                            sec += v;
                        }
                    }
                });
                l = lerp(mean, sum * gain, sharp);
                o = lerp(mean * flip, sec * gain, sharp);
            }
            light += l;
            other += o;
        }
        (light, other)
    }

    /// A line `w` wide at distance `d`, both in units of a pattern drawn at
    /// `f` per radian: lines finer than a texel are drawn one texel wide and
    /// dimmer, so they stay smooth and keep their light (light goes as a
    /// power of the density, `line_root` undoes it).
    #[inline]
    fn line(&self, d: f32, w: f32, f: f32) -> f32 {
        let min = self.px * f;
        if w >= min {
            hair(d, w)
        } else {
            hair(d, min) * (w / min).powf(self.line_root)
        }
    }

    /// Two parts of a pattern that may overlap once drawn a texel wide (say
    /// close rings): their lights add up. Apart, the brighter one shows.
    #[inline]
    fn add(&self, a: f32, b: f32) -> f32 {
        let g = 1.0 / self.line_root;
        (a.powf(g) + b.powf(g)).powf(self.line_root).min(1.0)
    }

    /// One city pattern at scale `ps`: its density (0..1; the points of
    /// light follow it), and a number in 0..1 telling its districts apart.
    fn city_pattern(&self, p: Vec3, h: f32, pattern: LightPattern, ps: f32) -> (f32, f32) {
        // How busy the districts are, and which they are.
        let busy = || spread01(self.town.fbm(p * (14.0 * ps), 2, 2.0, 0.5));
        let region = || spread01(self.tint.fbm(p * (9.0 * ps), 3, 2.0, 0.5));
        match pattern {
            LightPattern::Sprawl => {
                // Towns of every size and the roads between them.
                let towns = smoothstep(-0.05, 0.35, self.town.fbm(p * (26.0 * ps), 3, 2.0, 0.5));
                let roads = self.town.ridged(p * (34.0 * ps) + Vec3::new(5.3, -2.1, 7.7), 3, 2.2, 0.5);
                let v = (towns * (0.35 + 0.65 * busy())).max(smoothstep(0.9, 0.98, roads) * 0.8);
                (v, region())
            }
            LightPattern::Rings => {
                let (v, k) = self.ring_districts(p, 18.0 * ps);
                (v.max(0.15 * busy()), k)
            }
            LightPattern::Grid => {
                // A 3D lattice, turned off the axes, cuts the sphere into
                // blocks; every fourth street is a bright avenue.
                let f = 32.0 * ps;
                let q = turned(p) * f;
                let off = |v: f32| (v - v.round()).abs();
                let streets = |q: Vec3, w: f32, f: f32| {
                    let (x, y, z) = (self.line(off(q.x), w, f), self.line(off(q.y), w, f), self.line(off(q.z), w, f));
                    self.add(self.add(x, y), z)
                };
                let a = q * 0.25;
                let block = self.town.lattice(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32, 1);
                let fill = if block < 0.25 { 0.5 + 0.2 * busy() } else { 0.12 + 0.25 * block * busy() };
                let v = fill.max(self.add(streets(q, LINE * f * 0.8, f) * 0.75, streets(a, LINE * f * 0.325, f * 0.25)));
                (v, region())
            }
            LightPattern::Web => {
                let roads = self.town.ridged(p * (26.0 * ps) + Vec3::new(5.3, -2.1, 7.7), 3, 2.2, 0.5);
                let hub = self.city.cells(p * (16.0 * ps));
                let hubs = (-(hub.d1 / 0.22).powi(2)).exp();
                (smoothstep(0.86, 0.96, roads).max(hubs).max(0.12 * busy()), region())
            }
            LightPattern::Dots => {
                // Outposts: small clusters of lights, far apart.
                let c = self.town.cells(p * (24.0 * ps));
                if c.rand(1) > 0.6 {
                    (0.0, c.rand(4))
                } else {
                    let size = 0.2 + 0.25 * c.rand(2);
                    ((-(c.d1 / size).powi(2)).exp() * (0.7 + 0.3 * c.rand(3)) * 1.2, c.rand(4))
                }
            }
            LightPattern::Arcs => self.arcs(p, 16.0 * ps, busy()),
            LightPattern::Lanes => {
                let n = (10.0 + 10.0 * ps).round().clamp(6.0, 24.0) as usize;
                let (line, near, cross, i) = self.lanes(p, n, LINE * 1.2, 0.25);
                // Towns string along the lanes and crowd where they cross.
                let v = line.max((near * cross).powi(6)).max(busy() * near.powi(3) * 0.6).max(0.08 * busy());
                (v, lane_key(i))
            }
            LightPattern::Hive => {
                let f = 30.0 * ps;
                let c = self.town.cells(p * f);
                // d2 - d1 grows twice as fast as the distance to the wall.
                let wall = self.line(c.d2 - c.d1, 2.0 * LINE * f, f) * 0.85;
                let fill = if c.rand(1) < 0.3 { 0.35 + 0.25 * c.rand(2) } else { 0.06 + 0.12 * c.rand(2) };
                let fb = f * 0.3;
                let big = self.city.cells(p * fb);
                let rampart = self.line(big.d2 - big.d1, 3.0 * LINE * fb, fb);
                let v = wall.max(fill * (0.6 + 0.4 * busy())).max(rampart);
                (v, if rampart > wall { big.rand(3) } else { c.rand(3) })
            }
            LightPattern::Veins => {
                // Zero crossings of two warped noises: trunks, and twigs
                // branching off near them.
                let s = 6.0 * ps;
                let trunk = self.city.fbm(self.city.warp(p * s, 0.6, 2), 3, 2.0, 0.5);
                let near = 1.0 - smoothstep(0.0, 0.1, trunk.abs());
                let twig = self.town.fbm(self.town.warp(p * (s * 3.0), 0.5, 2), 3, 2.0, 0.5);
                let v = self
                    .line(trunk, LINE * s * 1.5, s)
                    .max(self.line(twig, LINE * s * 3.0, s * 3.0) * near * 0.75)
                    .max(near * 0.2 * busy())
                    .max(0.05 * busy());
                (v, region())
            }
            LightPattern::Radial => self.radial(p, 9.0 * ps, busy()),
            LightPattern::Circuit => {
                // Traces along a turned lattice, each stretch on or off,
                // with pads where they meet and a few lit chips.
                let f = 32.0 * ps;
                let q = turned(p) * f;
                let w = LINE * f;
                let (ix, iy, iz) = (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
                let (rx, ry, rz) = (q.x.round() as i32, q.y.round() as i32, q.z.round() as i32);
                let (dx, dy, dz) = ((q.x - rx as f32).abs(), (q.y - ry as f32).abs(), (q.z - rz as f32).abs());
                let on = |x, y, z, k| self.town.lattice(x, y, z, k) < 0.45;
                let mut v: f32 = 0.0;
                if on(rx, iy, iz, 1) {
                    v = v.max(self.line(dx, w, f));
                }
                if on(ix, ry, iz, 2) {
                    v = v.max(self.line(dy, w, f));
                }
                if on(ix, iy, rz, 3) {
                    v = v.max(self.line(dz, w, f));
                }
                v *= 0.85;
                let pad = |a: f32, b: f32, k| {
                    if self.town.lattice(rx, ry, rz, k) < 0.3 {
                        self.line(a.max(b), w * 2.0, f)
                    } else {
                        0.0
                    }
                };
                v = v.max(pad(dx, dy, 4)).max(pad(dx, dz, 5)).max(pad(dy, dz, 6));
                if self.town.lattice(ix, iy, iz, 7) < 0.08 {
                    v = v.max(0.5 * smoothstep(0.15, 0.25, dx.min(dy).min(dz)));
                }
                (v.max(0.06 * busy()), self.town.lattice(ix, iy, iz, 8))
            }
            LightPattern::Contours => {
                // Terraces: lit streets along the elevation lines, every
                // fourth one a bright avenue.
                let x = h * (14.0 * ps) + self.tint.perlin(p * 8.0) * 0.2;
                let level = x.round();
                let line = 1.0 - smoothstep(0.04, 0.11, (x - level).abs());
                let major = if (level as i32).rem_euclid(4) == 0 { 1.0 } else { 0.6 };
                ((line * major * (0.5 + 0.5 * busy())).max(0.1 * busy()), region())
            }
            LightPattern::Clusters => {
                // Metropolises: lights thinning out from a dense core.
                let c = self.city.cells(p * (12.0 * ps));
                let size = 0.3 + 0.35 * c.rand(1);
                let dens = if c.rand(0) < 0.8 { (-(c.d1 / size).powi(2) * 1.5).exp() } else { 0.0 };
                ((dens * (0.75 + 0.25 * busy())).max(0.05 * busy()), c.rand(2))
            }
            LightPattern::Bands => {
                // Belts of city along the parallels, lined by avenues; lit
                // belts are linked north to south.
                let n = 20.0 * ps;
                let lat = p.y.clamp(-1.0, 1.0).asin();
                // One belt spans PI / (2n) radians of latitude.
                let fb = 2.0 * n / PI;
                let b = lat * fb + self.tint.fbm(p * 3.0, 2, 2.0, 0.5) * 0.6;
                let band = b.floor();
                let edge = (b - band).min(1.0 - (b - band));
                let bi = band as i32;
                let mut v = self.line(edge, LINE * fb, fb) * 0.85;
                if self.town.lattice(bi, 7, 3, 1) < 0.55 {
                    v = v.max((0.3 + 0.3 * busy()) * smoothstep(0.05, 0.15, edge));
                    let links = n * (2.0 + 4.0 * self.town.lattice(bi, 7, 3, 2));
                    let fl = links / TAU;
                    let m = p.x.atan2(p.z) * fl;
                    v = v.max(self.line(m - m.round(), LINE * fl, fl) * 0.7);
                } else {
                    v = v.max(0.06 * busy());
                }
                (v, self.town.lattice(bi, 7, 3, 3))
            }
            LightPattern::Spirals => self.spirals(p, 10.0 * ps, busy()),
            LightPattern::Filigree => {
                // A tangle of curling streets: the walls of warped cells, big
                // and small, and loops around some of their hearts.
                let f = 10.0 * ps;
                let c = self.town.cells(self.city.warp(p * f, 0.45, 1));
                let wall = self.line(c.d2 - c.d1, 2.0 * LINE * f, f);
                let fs = f * 2.6;
                let small = self.city.cells(self.tint.warp(p * fs, 0.4, 1));
                let lane = self.line(small.d2 - small.d1, 1.4 * LINE * fs, fs) * 0.65;
                let curl = if c.rand(2) < 0.5 {
                    self.line(c.d1 - (0.18 + 0.12 * c.rand(1)), LINE * f, f) * 0.85
                } else {
                    0.0
                };
                let fill = (0.08 + 0.17 * c.rand(3)) * (0.5 + 0.5 * busy());
                (wall.max(lane).max(curl).max(fill), c.rand(4))
            }
        }
    }

    /// Round districts, `f` per radian: a ring avenue around each, inner
    /// rings, spokes and a bright hub.
    fn ring_districts(&self, p: Vec3, f: f32) -> (f32, f32) {
        let c = self.town.cells(p * f);
        let v = p * f - c.center;
        let len = v.length();
        let r = 0.3 + 0.2 * c.rand(1);
        let key = c.rand(5);
        if len > r * 1.15 {
            return (0.0, key);
        }
        let w = LINE * f;
        let rim = self.line(len - r, w, f);
        let n = 1 + (c.rand(2) * 3.0) as u32;
        let ring = (1..=n)
            .map(|i| self.line(len - r * i as f32 / (n + 1) as f32, w, f) * 0.7)
            .fold(0.0f32, |a, b| self.add(a, b));
        // Spokes, by the angle around the hub in its tangent plane.
        let (e1, e2) = tangent_frame(c.center.normalize());
        let sector = TAU / (4.0 + (c.rand(3) * 4.0).floor() * 2.0);
        let a = (v.dot(e2).atan2(v.dot(e1)) - c.rand(6) * TAU).rem_euclid(sector);
        let spoke = self.line(a.min(sector - a) * len, w, f) * 0.75 * smoothstep(0.1, 0.25, len / r);
        let hub = 1.0 - smoothstep(0.0, 0.08, len);
        let fill = (0.15 + 0.2 * c.rand(4)) * (1.0 - smoothstep(r * 0.95, r * 1.1, len));
        // At low resolution a district is a texel or two: its parts add up.
        let lines = self.add(self.add(rim, ring), spoke);
        (self.add(self.add(lines, hub), fill), key)
    }

    /// Glowing rings, broken arcs and chains of circles strung on lines,
    /// `f` per radian, long lanes between them and a sprawl.
    fn arcs(&self, p: Vec3, f: f32, busy: f32) -> (f32, f32) {
        let w = LINE * f;
        let mut best = (0.0f32, 1.0f32);
        sites(&self.town, p, f, 0.75, |s| {
            let c = s.cell;
            if c.rand(0) > 0.6 {
                return;
            }
            let big = 0.22 + 0.43 * c.rand(1).powf(1.5);
            if s.d > big * 1.15 + w {
                return;
            }
            let theta = s.y.atan2(s.x);
            // A ring of radius `r`; most are broken into an arc.
            let ring = |r: f32, k: u32| {
                let line = self.line(s.d - r, w, f);
                let h = c.rand(10 + k);
                if line <= 0.0 || h < 0.4 {
                    return line;
                }
                let span = (0.3 + 0.65 * h) * TAU;
                if (theta - c.rand(30 + k) * TAU).rem_euclid(TAU) < span {
                    line
                } else {
                    0.0
                }
            };
            let circle = |x: f32, y: f32, r: f32| self.line(((s.x - x).powi(2) + (s.y - y).powi(2)).sqrt() - r, w, f);
            let kind = c.rand(2);
            let mut v: f32 = 0.0;
            if kind < 0.45 {
                // A target: concentric rings.
                let n = 2 + (c.rand(3) * 4.0) as u32;
                for i in 1..=n {
                    v = v.max(ring(big * i as f32 / n as f32, i) * if i == n { 1.0 } else { 0.75 });
                }
            } else if kind < 0.75 {
                // A chain: rings strung on a line through a central ring.
                let (sa, ca) = (c.rand(3) * PI).sin_cos();
                let (along, across) = (s.x * ca + s.y * sa, s.y * ca - s.x * sa);
                v = ring(big * 0.32, 1).max(self.line(across, w, f) * 0.8 * (1.0 - smoothstep(big * 0.85, big, along.abs())));
                let beads = 2 + (c.rand(4) * 3.0) as u32;
                for j in 0..beads {
                    let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                    let br = big * (0.05 + 0.1 * c.rand(50 + j));
                    let at = side * (big * 0.4 + (big * 0.6 - br) * c.rand(40 + j));
                    v = v.max(circle(at * ca, at * sa, br) * 0.9);
                }
            } else {
                // A great broken arc, an inner one, and small rings on it.
                v = ring(big, 1).max(ring(big * 0.6, 2) * 0.6);
                for j in 0..1 + (c.rand(4) * 3.0) as u32 {
                    let (sa, ca) = (c.rand(50 + j) * TAU).sin_cos();
                    v = v.max(circle(big * ca, big * sa, big * (0.06 + 0.09 * c.rand(60 + j))));
                }
            }
            if c.rand(5) < 0.45 {
                // Spokes from the hub, past the outer ring.
                let sector = TAU / (3.0 + (c.rand(6) * 6.0).floor());
                let a = (theta - c.rand(7) * TAU).rem_euclid(sector);
                let end = big * (1.0 + 0.12 * c.rand(8));
                let span = smoothstep(big * 0.08, big * 0.2, s.d) * (1.0 - smoothstep(end * 0.9, end, s.d));
                v = v.max(self.line(a.min(sector - a) * s.d, w, f) * 0.7 * span);
            }
            // The hub, and the district inside the outer ring.
            v = v.max(1.0 - smoothstep(0.0, big * 0.1, s.d));
            v = v.max((0.12 + 0.14 * c.rand(9)) * (1.0 - smoothstep(big * 0.9, big * 1.05, s.d)));
            if v > best.0 {
                best = (v, c.rand(9));
            }
        });
        let (line, near, cross, i) = self.lanes(p, 10, LINE, 0.6);
        let lane = (line * 0.8).max(cross.powi(4) * near);
        if lane > best.0 {
            best = (lane, lane_key(i));
        }
        // A sprawl between the districts, in the first color.
        let base = 0.06 + 0.18 * busy;
        if base > best.0 { (base, 1.0) } else { best }
    }

    /// Star-shaped capitals, `f` per radian: avenues radiating from a bright
    /// core, ring roads, and towns along the avenues.
    fn radial(&self, p: Vec3, f: f32, busy: f32) -> (f32, f32) {
        let w = LINE * f;
        let mut best = (0.0f32, 1.0f32);
        sites(&self.city, p, f, 0.75, |s| {
            let c = s.cell;
            if c.rand(0) > 0.7 {
                return;
            }
            let big = 0.35 + 0.4 * c.rand(1);
            if s.d > big {
                return;
            }
            let t = s.d / big;
            let sector = TAU / (8.0 + (c.rand(2) * 14.0).floor());
            let a = (s.y.atan2(s.x) - c.rand(3) * TAU).rem_euclid(sector);
            let off = a.min(sector - a) * s.d;
            let fade = 1.0 - smoothstep(0.35, 1.0, t);
            let mut spokes = self.line(off, w, f);
            let spacing = sector * s.d;
            if spacing < self.px * f {
                // Near the hub the spokes merge into one lit area.
                spokes = spokes.max((w / spacing).min(1.0).powf(self.line_root));
            }
            let spokes = spokes * fade * smoothstep(0.02, 0.06, t);
            let rings = 1 + (c.rand(4) * 3.0) as u32;
            let ring = (1..=rings)
                .map(|i| self.line(s.d - big * i as f32 / (rings + 1) as f32, w, f))
                .fold(0.0f32, |a, b| self.add(a, b));
            let core = 1.0 - smoothstep(0.0, 0.12, t);
            let towns = (1.0 - smoothstep(0.0, w * 6.0, off)) * fade * 0.5;
            let v = self.add(spokes, ring * 0.6 * fade).max(core).max(towns).max(0.25 * fade * busy);
            if v > best.0 {
                best = (v, c.rand(5));
            }
        });
        (best.0.max(0.06 * busy), best.1)
    }

    /// Spiral districts, `f` per radian: arms winding out of a bright hub.
    fn spirals(&self, p: Vec3, f: f32, busy: f32) -> (f32, f32) {
        let w = LINE * f;
        let mut best = (0.0f32, 1.0f32);
        sites(&self.city, p, f, 0.75, |s| {
            let c = s.cell;
            if c.rand(0) > 0.55 {
                return;
            }
            let big = 0.3 + 0.42 * c.rand(1);
            if s.d > big {
                return;
            }
            let t = s.d / big;
            let arms = 2.0 + (c.rand(2) * 3.0).floor();
            let twist = (2.0 + 3.0 * c.rand(3)) * if c.rand(4) < 0.5 { 1.0 } else { -1.0 };
            // Logarithmic spiral arms; distance = phase / its gradient.
            let a = (arms * s.y.atan2(s.x) - twist * t.max(1e-3).ln()).rem_euclid(TAU);
            let dist = a.min(TAU - a) * s.d / (arms * arms + twist * twist).sqrt();
            let fade = 1.0 - smoothstep(0.45, 1.0, t);
            let arm = self.line(dist, w * 1.3, f) * fade * smoothstep(0.03, 0.1, t);
            let lane = (1.0 - smoothstep(0.0, w * 8.0, dist)) * fade * (0.2 + 0.25 * busy);
            let v = arm.max(lane).max(1.0 - smoothstep(0.0, 0.12, t));
            if v > best.0 {
                best = (v, c.rand(5));
            }
        });
        (best.0.max(0.06 * busy), best.1)
    }

    /// The first `n` traffic lanes, `w` radians wide: lines along great
    /// circles, broken into stretches by `broken` (0..1). Returns the
    /// brightest line, the nearness (0..1) of the nearest and second-nearest
    /// lanes (both high where lanes cross), and the index of the brightest.
    fn lanes(&self, p: Vec3, n: usize, w: f32, broken: f32) -> (f32, f32, f32, usize) {
        let (mut line, mut near1, mut near2, mut idx) = (0.0f32, 0.0f32, 0.0f32, 0);
        let halo = w * 10.0;
        for (i, axis) in self.lanes.iter().take(n).enumerate() {
            let d = p.dot(*axis).abs();
            if d > halo {
                continue;
            }
            let keep = if broken > 0.0 {
                smoothstep(-0.04, 0.04, self.tint.perlin(p * 3.0 + *axis * 11.0) + 0.35 - broken * 0.7)
            } else {
                1.0
            };
            if keep <= 0.0 {
                continue;
            }
            let l = self.line(d, w, 1.0) * keep;
            if l > line {
                (line, idx) = (l, i);
            }
            let near = (1.0 - d / halo) * keep;
            if near > near1 {
                (near1, near2) = (near, near1);
            } else if near > near2 {
                near2 = near;
            }
        }
        (line, near1, near2, idx)
    }
}

/// A thin line: 1 on it, fading to 0 at distance `w`.
#[inline]
fn hair(d: f32, w: f32) -> f32 {
    1.0 - smoothstep(0.0, w, d.abs())
}

/// Two unit vectors spanning the tangent plane at `n` (a unit vector).
#[inline]
fn tangent_frame(n: Vec3) -> (Vec3, Vec3) {
    let up = if n.y.abs() > 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let e1 = n.cross(up).normalize();
    (e1, n.cross(e1))
}

/// A point turned off the axes, so lattices don't line up with the poles.
#[inline]
fn turned(p: Vec3) -> Vec3 {
    Vec3::new(0.8 * p.x + 0.6 * p.z, p.y * 0.96 + p.x * 0.28, -0.6 * p.x + 0.8 * p.z)
}

/// Spreads a noise value (most within ±0.3) over 0..1.
#[inline]
fn spread01(x: f32) -> f32 {
    0.5 + 0.5 * (x * 5.0).tanh()
}

/// A number in 0..1 telling lane `i` from the others.
#[inline]
fn lane_key(i: usize) -> f32 {
    (i as f32 * 0.618_034 + 0.31).fract()
}

/// A site of a pattern scattered over the sphere: the point's offset from it
/// in its tangent plane (`x`, `y`, `d` = distance), and its cell.
struct Site {
    x: f32,
    y: f32,
    d: f32,
    cell: Cell,
}

/// Visits the sites within `reach` (at most 0.75) of `p`, at frequency `f`:
/// the points of a jittered grid near the sphere of radius `f`, projected on
/// it, about one per two square units. Distances are in units of that sphere.
fn sites(noise: &Noise, p: Vec3, f: f32, reach: f32, mut visit: impl FnMut(Site)) {
    let q = p * f;
    noise.neighbors(q, |c| {
        // Points off the shell are skipped; projected, a kept one moves at
        // most 0.25, so every site within reach is among the neighbors.
        if c.d1 > reach + 0.25 {
            return;
        }
        let r = c.center.length();
        if (r - f).abs() > 0.25 {
            return;
        }
        let s = c.center * (f / r);
        let v = q - s;
        let d = v.length();
        if d > reach {
            return;
        }
        let (e1, e2) = tangent_frame(s * (1.0 / f));
        visit(Site {
            x: v.dot(e1),
            y: v.dot(e2),
            d,
            cell: c,
        });
    });
}

struct Stats {
    lo: f32,
    hi: f32,
    sea: f32,
    m_lo: f32,
    m_hi: f32,
    c_thr: f32,
    c_hi: f32,
    v_thr: f32,
    v_hi: f32,
    l_thr: f32,
    l_hi: f32,
    lake_thr: f32,
}

impl Stats {
    fn compute(fields: &[Fields], width: usize, height: usize, params: &PlanetParams) -> Stats {
        fn all(get: fn(&Fields) -> f32) -> impl Fn(&Fields) -> Option<f32> {
            move |f| Some(get(f))
        }
        let s = &params.surface;
        let h = quantiles(fields, width, height, all(|f| f.h), &[0.002, s.ocean_coverage.clamp(0.0, 1.0), 0.998]);
        let m = quantiles(fields, width, height, all(|f| f.m), &[0.05, 0.95]);
        let clouds = &params.clouds;
        let c = if clouds.opacity > 0.0 {
            let cover = clouds.coverage.clamp(0.0, 1.0);
            quantiles(fields, width, height, all(|f| f.c), &[1.0 - cover, 0.995])
        } else {
            vec![f32::INFINITY, f32::INFINITY]
        };
        let v = if clouds.opacity > 0.0 && clouds.veil > 0.0 {
            let cover = clouds.veil_coverage.clamp(0.0, 1.0);
            quantiles(fields, width, height, all(|f| f.cv), &[1.0 - cover, 0.995])
        } else {
            vec![f32::INFINITY, f32::INFINITY]
        };
        let rocky = s.style == SurfaceStyle::Rocky;
        // Dry land: above the sea when there is one.
        let sea = if s.ocean_coverage > 0.0 { h[1] } else { f32::NEG_INFINITY };
        let lt = &params.lights;
        let l = if lt.coverage > 0.0 {
            // Coverage counts the land, plus the sea when cities may float
            // (on giants, the whole sky).
            let anywhere = lt.sea > 0.0 || !rocky;
            let get = move |f: &Fields| (anywhere || f.h > sea).then_some(f.l);
            quantiles(fields, width, height, get, &[1.0 - lt.coverage.clamp(0.0, 1.0), 0.995])
        } else {
            vec![f32::INFINITY, f32::INFINITY]
        };
        let lake_thr = if s.lakes > 0.0 && rocky {
            let (base, span) = (if sea.is_finite() { sea } else { h[0] }, (h[2] - h[0]).max(1e-6));
            let get = move |f: &Fields| (f.h > sea).then_some(lake_score(f, base, span));
            quantiles(fields, width, height, get, &[1.0 - s.lakes.clamp(0.0, 1.0)])[0]
        } else {
            f32::INFINITY
        };
        Stats {
            lo: h[0],
            sea: h[1],
            hi: h[2],
            m_lo: m[0],
            m_hi: m[1],
            c_thr: c[0],
            c_hi: c[1],
            v_thr: v[0],
            v_hi: v[1],
            l_thr: l[0],
            l_hi: l[1],
            lake_thr,
        }
    }
}

/// Lakes fill hollows: the lake noise, lowered with elevation.
#[inline]
fn lake_score(f: &Fields, base: f32, span: f32) -> f32 {
    f.lk - LAKE_LOWLAND * (f.h - base) / span
}

/// The statistics read every `step`-th texel of every `step`-th row, from
/// the first: about 150,000 texels at most.
fn stats_step(width: usize, height: usize) -> usize {
    ((((width * height) as f32) / 150_000.0).sqrt().floor() as usize).max(1)
}

/// Area-weighted quantiles (texels near the poles cover less area) of the
/// texels `get` keeps, computed on a subsample for speed (see [`stats_step`]).
fn quantiles(
    fields: &[Fields],
    width: usize,
    height: usize,
    get: impl Fn(&Fields) -> Option<f32>,
    qs: &[f32],
) -> Vec<f32> {
    let step = stats_step(width, height);
    let mut samples: Vec<(f32, f64)> = Vec::with_capacity((width / step + 1) * (height / step + 1));
    for y in (0..height).step_by(step) {
        let lat = (0.5 - (y as f32 + 0.5) / height as f32) * PI;
        let w = lat.cos().max(1e-4) as f64;
        for f in fields[y * width..(y + 1) * width].iter().step_by(step) {
            if let Some(v) = get(f) {
                samples.push((v, w));
            }
        }
    }
    if samples.is_empty() {
        return vec![f32::INFINITY; qs.len()];
    }
    samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = samples.iter().map(|s| s.1).sum();
    qs.iter()
        .map(|&q| {
            let target = q.clamp(0.0, 1.0) as f64 * total;
            let mut acc = 0.0;
            for &(v, w) in &samples {
                acc += w;
                if acc >= target {
                    return v;
                }
            }
            samples.last().map_or(0.0, |s| s.0)
        })
        .collect()
}

struct Ramps {
    land: Ramp,
    biome: Ramp,
    ocean: Ramp,
    ice: Color,
    urban: Color,
    crack: Color,
    storm: Color,
}

impl Ramps {
    fn new(params: &PlanetParams) -> Self {
        let s = &params.surface;
        Self {
            land: params.adjust_gradient(&s.gradient).ramp(),
            biome: params.adjust_gradient(&s.biome_gradient).ramp(),
            ocean: params.adjust_gradient(&s.ocean_gradient).ramp(),
            ice: params.adjust(s.ice_color),
            urban: Color::hex("#8a8884").expect("valid color"),
            crack: params.adjust(s.crack_color),
            storm: params.adjust(s.storm_color),
        }
    }
}

/// Generates the texture of a body. `width` is rounded to an even number; the
/// height is `width / 2`.
pub fn generate(params: &PlanetParams, width: usize) -> PlanetTexture {
    generate_where(params, width, |_| true)
}

/// Generates the texture of a body as seen from `to_view` (the body's frame,
/// [`PlanetParams::frame`]) turned by `rotation` (radians, as the shader
/// turns it): only the texels a disk drawn that way samples, the side facing
/// the viewer and its edge. The others are left empty, so the texture is only
/// for that view. Where computed, texels are those of [`generate`].
pub fn generate_seen(params: &PlanetParams, width: usize, to_view: &Mat3, rotation: f32) -> PlanetTexture {
    let height = ((width.max(16) + 1) & !1) / 2;
    // The shader samples points facing the viewer (view z >= 0), then texels
    // up to two away from them in each direction (bilinear, and the bump's
    // neighbors): 4 texel steps of arc at most, π/height each. Kept wider.
    let reach = (6.0 * PI / height as f32).min(FRAC_PI_2).sin();
    let (sin_r, cos_r) = rotation.sin_cos();
    let to_view = *to_view;
    generate_where(params, width, move |p| {
        // Texture longitude is the body's plus the rotation: turn it back.
        let b = Vec3::new(p.x * cos_r - p.z * sin_r, p.y, p.z * cos_r + p.x * sin_r);
        to_view.transform(b).z >= -reach
    })
}

/// The texture, with the texels whose point `keep` refuses left empty, except
/// those the statistics sample (see [`quantiles`]): the statistics, and so
/// every texel computed, are those of the whole texture.
fn generate_where(params: &PlanetParams, width: usize, keep: impl Fn(Vec3) -> bool + Sync) -> PlanetTexture {
    let width = (width.max(16) + 1) & !1;
    let height = width / 2;
    let noises = Noises::new(params, width);
    let step = stats_step(width, height);

    let mut fields = vec![Fields::default(); width * height];
    fields.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) / height as f32;
        let sampled_row = y % step == 0;
        for (x, f) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) / width as f32;
            let p = sphere_point(u, v);
            if (sampled_row && x % step == 0) || keep(p) {
                *f = noises.fields(p, params);
            }
        }
    });

    let stats = Stats::compute(&fields, width, height, params);
    let ramps = Ramps::new(params);

    let lt = &params.lights;
    let mut texels = vec![Texel::default(); width * height];
    texels
        .par_chunks_mut(width)
        .zip(fields.par_chunks(width))
        .enumerate()
        .for_each(|(y, (trow, frow))| {
            let v = (y as f32 + 0.5) / height as f32;
            let lat = (0.5 - v) * PI;
            for (x, (t, f)) in trow.iter_mut().zip(frow).enumerate() {
                if !keep(sphere_point((x as f32 + 0.5) / width as f32, v)) {
                    continue;
                }
                let mut f = *f;
                // City patterns are only drawn where the regions are settled.
                if let Some((_, amount)) = settlement(f.l, &stats, lt) {
                    let u = (x as f32 + 0.5) / width as f32;
                    (f.d, f.g, f.t) = noises.city(sphere_point(u, v), f.h, lt, amount);
                }
                *t = colorize(&f, lat, &stats, params, &ramps);
            }
        });
    PlanetTexture { width, height, texels }
}

fn colorize(f: &Fields, lat: f32, st: &Stats, params: &PlanetParams, r: &Ramps) -> Texel {
    let s = &params.surface;
    let mut t = match s.style {
        SurfaceStyle::Rocky => rocky(f, lat, st, params, r),
        SurfaceStyle::Banded => {
            let v = ((f.h - st.lo) / (st.hi - st.lo).max(1e-6)).clamp(0.0, 1.0);
            let mut albedo = r.land.sample(v);
            if f.s > 0.0 {
                // Storm cores take their own color, textured by the swirled bands.
                albedo = albedo.lerp(r.storm * (0.75 + 0.5 * v), f.s * 0.85);
            }
            Texel {
                albedo,
                height: v,
                specular: s.land_specular,
                // Hot giants glow from their bright bands.
                emission: s.emission * v,
                // Cities aloft, in the clouds of giants.
                lights: f.d,
                light_tint: f.t,
                ..Texel::default()
            }
        }
    };
    let c = &params.clouds;
    if c.opacity > 0.0 && st.c_thr.is_finite() {
        let span = (st.c_hi - st.c_thr).max(1e-6) * lerp(1.0, 0.12, c.sharpness.clamp(0.0, 1.0));
        let layer = smoothstep(st.c_thr, st.c_thr + span, f.c);
        // Cyclones and tempests stand out whatever the coverage; eyes are clear.
        let storms = smoothstep(0.25, 0.65, f.cb);
        t.cloud = layer.max(storms) * (1.0 - f.ce) * c.opacity.clamp(0.0, 1.0);
        t.flash = f.fl;
        if st.v_thr.is_finite() {
            // The veil is always soft.
            let span = (st.v_hi - st.v_thr).max(1e-6) * 0.8;
            t.veil = smoothstep(st.v_thr, st.v_thr + span, f.cv) * c.veil.clamp(0.0, 1.0);
        }
    }
    t
}

fn rocky(f: &Fields, lat: f32, st: &Stats, params: &PlanetParams, r: &Ramps) -> Texel {
    let s = &params.surface;
    let mut m = ((f.m - st.m_lo) / (st.m_hi - st.m_lo).max(1e-6)).clamp(0.0, 1.0);
    if s.zones > 0.0 {
        // Climate: biome colors gather at the equator, the noise still
        // frays the edges of the zones.
        let warm = 1.0 - lat.abs() / FRAC_PI_2;
        let zoned = (warm * 1.3 - 0.15 + (m - 0.5) * 0.6).clamp(0.0, 1.0);
        m = lerp(m, zoned, s.zones.clamp(0.0, 1.0));
    }
    let has_ocean = s.ocean_coverage > 0.0;
    let sea = if has_ocean { st.sea } else { st.lo };

    // Land: elevation above sea level, normalized.
    let mut e = ((f.h - sea) / (st.hi - sea).max(1e-6)).clamp(0.0, 1.0);
    if s.terraces > 0.0 {
        // Flat steps and steep risers: mesas, with banded strata.
        let x = e * 7.0;
        let stepped = (x.floor() + smoothstep(0.7, 1.0, x.fract())) / 7.0;
        e = lerp(e, stepped, s.terraces.clamp(0.0, 1.0));
    }
    let mut albedo = r.land.sample(e);
    if s.biome_mix > 0.0 || s.zones > 0.0 {
        let mix = s.biome_mix.max(s.zones).clamp(0.0, 1.0);
        albedo = albedo.lerp(r.biome.sample(e), smoothstep(0.3, 0.7, m) * mix);
    }
    let mut height = e;
    if s.dunes > 0.0 {
        // Sand seas fill the lowlands.
        let sand = s.dunes.clamp(0.0, 1.0) * (1.0 - smoothstep(0.25, 0.7, e));
        albedo = albedo * (1.0 + (f.u - 0.45) * 0.5 * sand);
        height += f.u * 0.04 * sand;
    }
    let mut specular = s.land_specular;
    let mut emission = 0.0;
    let mut water = 0.0;
    let depth = ((sea - f.h) / (sea - st.lo).max(1e-6)).clamp(0.0, 1.0);

    if has_ocean {
        let coast = 0.004 * (st.hi - st.lo);
        water = 1.0 - smoothstep(sea - coast, sea + coast, f.h);
        albedo = albedo.lerp(r.ocean.sample(1.0 - depth), water);
        height *= 1.0 - water;
        specular = lerp(specular, s.specular, water);
        emission = s.emission * water * (0.55 + 0.45 * depth);
    }

    if st.lake_thr.is_finite() {
        let base = if has_ocean { sea } else { st.lo };
        let score = lake_score(f, base, (st.hi - st.lo).max(1e-6));
        let lake = smoothstep(st.lake_thr, st.lake_thr + 0.012, score) * (1.0 - water);
        if lake > 0.0 {
            // Lakes are shallow: the light end of the liquid colors.
            let ldepth = ((score - st.lake_thr) / 0.1).clamp(0.0, 1.0);
            albedo = albedo.lerp(r.ocean.sample(1.0 - 0.55 * ldepth), lake);
            specular = lerp(specular, s.specular, lake);
            emission = lerp(emission, s.emission * (0.55 + 0.3 * ldepth), lake);
            height *= 1.0 - lake;
            water = water.max(lake);
        }
    }

    let mut ice: f32 = 0.0;
    if s.ice_caps > 0.0 {
        let latn = lat.abs() / FRAC_PI_2 + (m - 0.5) * 0.12;
        let edge = 1.0 - s.ice_caps;
        ice = smoothstep(edge - 0.02, edge + 0.02, latn);
    }
    if s.snow_line < 1.0 {
        ice = ice.max(smoothstep(s.snow_line, s.snow_line + 0.06, e) * (1.0 - water));
    }
    if ice > 0.0 {
        albedo = albedo.lerp(r.ice, ice);
        specular = lerp(specular, s.land_specular.max(0.15), ice);
        emission *= 1.0 - ice;
    }

    // Cracks cut through land and ice alike (ice cracks, lava rivers, veins).
    let crack = f.k * (1.0 - water);
    if crack > 0.0 {
        albedo = albedo.lerp(r.crack, crack);
        emission = emission.max(s.crack_glow.max(0.0) * crack);
        height *= 1.0 - 0.5 * crack * s.crack_depth.clamp(0.0, 1.0);
    }

    let mut lights = 0.0;
    let lt = &params.lights;
    if let Some((settled, _)) = settlement(f.l, st, lt) {
        // People settle lowlands and coasts first; a world-city covers the
        // mountains and most of the ice too.
        let world_city = smoothstep(0.6, 1.0, lt.coverage);
        let lowland = lerp((1.0 - e) * (1.0 - e), 1.0, world_city);
        let land = (1.0 - water) * lowland * (1.0 - ice * (1.0 - 0.6 * world_city));
        // Over the sea: floating cities where the pattern is densest (more
        // of them as `sea` grows), brighter in shallow water, until (`sea`
        // → 1) the cities pave the sea like the land.
        let sea = lt.sea.clamp(0.0, 1.0);
        let paved = smoothstep(0.5, 1.0, sea);
        let afloat = if sea > 0.0 {
            let from = 0.12 - 0.1 * sea;
            let floating = smoothstep(from, from + 0.1, f.g) * (0.5 + 0.5 * (1.0 - depth));
            lerp(floating, 1.0, paved)
        } else {
            0.0
        };
        lights = f.d * (land + water * afloat);
        // By day, cities show as grey sprawl textured by their pattern, and
        // paved seas lose their shine.
        let built = settled * (land + water * paved) * lerp(0.3, 0.6, world_city);
        // Towns are grey; a world-city takes the colors of its land.
        let urban = r.urban.lerp(r.land.sample(0.5), world_city);
        albedo = albedo.lerp(urban * (0.75 + 0.5 * f.g), built);
        specular = lerp(specular, s.land_specular, settled * water * paved);
    }

    Texel {
        albedo,
        height,
        specular,
        emission,
        lights,
        light_tint: f.t,
        ..Texel::default()
    }
}

/// Where the settled-region field `l` is settled: how settled (0..1), and
/// how much of the city pattern shows there (0..1). Metropolises at the
/// heart of settled regions are densest, their edges thin out; a world-city
/// is dense nearly everywhere.
fn settlement(l: f32, st: &Stats, lt: &LightsParams) -> Option<(f32, f32)> {
    if lt.coverage <= 0.0 || !st.l_thr.is_finite() || l <= st.l_thr {
        return None;
    }
    let span = (st.l_hi - st.l_thr).max(1e-6);
    let settled = smoothstep(st.l_thr, st.l_thr + 0.2 * span, l);
    let core = 0.35 + 0.65 * smoothstep(st.l_thr, st.l_hi, l);
    let world_city = smoothstep(0.6, 1.0, lt.coverage);
    Some((settled, settled * lerp(core, 1.0, 0.6 * world_city)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{self, PlanetKind};

    /// Area-weighted share of texels matching `pick`.
    fn share(tex: &PlanetTexture, pick: impl Fn(&Texel) -> bool) -> f32 {
        let (mut hit, mut total) = (0.0, 0.0);
        for y in 0..tex.height {
            let w = ((0.5 - (y as f32 + 0.5) / tex.height as f32) * PI).cos();
            for x in 0..tex.width {
                total += w;
                if pick(&tex.texels[y * tex.width + x]) {
                    hit += w;
                }
            }
        }
        hit / total
    }

    /// Area-weighted mean of `get` over the texels.
    fn mean(tex: &PlanetTexture, get: impl Fn(&Texel) -> f32) -> f32 {
        let (mut sum, mut total) = (0.0, 0.0);
        for y in 0..tex.height {
            let w = ((0.5 - (y as f32 + 0.5) / tex.height as f32) * PI).cos();
            for x in 0..tex.width {
                total += w;
                sum += w * get(&tex.texels[y * tex.width + x]);
            }
        }
        sum / total
    }

    #[test]
    fn ocean_coverage_matches_parameter() {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = 11;
        p.surface.ice_caps = 0.0;
        p.surface.ocean_coverage = 0.6;
        let frac = share(&generate(&p, 256), |t| t.specular > 0.2);
        assert!((frac - 0.6).abs() < 0.06, "water fraction {frac}");
    }

    #[test]
    fn lakes_dot_dry_worlds() {
        let mut p = presets::planet(PlanetKind::Desert);
        p.seed = 5;
        p.surface.ice_caps = 0.0;
        p.surface.lakes = 0.08;
        p.surface.specular = 0.4;
        let frac = share(&generate(&p, 256), |t| t.specular > 0.2);
        assert!((0.03..0.12).contains(&frac), "lake fraction {frac}");
        p.surface.lakes = 0.0;
        assert_eq!(share(&generate(&p, 256), |t| t.specular > 0.2), 0.0);
    }

    #[test]
    fn glowing_cracks_light_the_crust() {
        let mut p = presets::planet(PlanetKind::Barren);
        p.seed = 2;
        p.surface.cracks = 0.8;
        p.surface.crack_glow = 1.5;
        let glowing = share(&generate(&p, 256), |t| t.emission > 0.3);
        assert!((0.01..0.4).contains(&glowing), "glowing share {glowing}");
    }

    #[test]
    fn storms_and_patterns_render() {
        let mut g = presets::planet(PlanetKind::GasGiant);
        g.seed = 3;
        g.surface.storms = 0.6;
        g.surface.storm_color = Color::hex("#ff0000").unwrap();
        let red = share(&generate(&g, 256), |t| t.albedo.r > t.albedo.g * 1.6);
        assert!(red > 0.002, "storm cores {red}");
        let mut city = presets::planet(PlanetKind::City);
        city.seed = 3;
        city.lights.color_mix = 0.5;
        city.lights.overlay_mix = 0.0;
        let mut wrong = Vec::new();
        for pattern in LightPattern::ALL {
            city.lights.pattern = pattern;
            let (small, large) = (generate(&city, 256), generate(&city, 1024));
            let light = mean(&large, |t| t.lights);
            // Points too fine for a texel are averaged out: a city keeps its
            // light at every resolution.
            let drift = mean(&small, |t| t.lights) / light.max(1e-6) - 1.0;
            // Both colors show.
            let second = mean(&large, |t| t.lights * t.light_tint) / light.max(1e-6);
            eprintln!("{pattern:?}: light {light:.4}, drift {drift:+.3}, second color {second:.2}");
            if !(0.02..0.25).contains(&light) || drift.abs() > 0.25 || !(0.05..0.9).contains(&second) {
                wrong.push(format!("{pattern:?}: light {light:.4}, drift {drift:+.3}, second color {second:.2}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn city_lights_are_many_uneven_points() {
        let mut city = presets::planet(PlanetKind::City);
        city.seed = 5;
        city.lights.day = 0.0;
        let tex = generate(&city, 2048);
        let (w, h) = (tex.width, tex.height);
        let at = |x: usize, y: usize| tex.texels[y * w + x % w].lights;
        // Points: texels brighter than their eight neighbors, between the
        // polar circles.
        let mut peaks = Vec::new();
        for y in h / 4..3 * h / 4 {
            for x in 0..w {
                let v = at(x, y);
                let neighbors = [(w - 1, 0), (1, 0), (0, 1), (w - 1, 1), (1, 1), (0, usize::MAX), (w - 1, usize::MAX), (1, usize::MAX)];
                if v > 0.05 && neighbors.iter().all(|&(dx, dy)| v > at(x + dx, y.wrapping_add(dy))) {
                    peaks.push(v);
                }
            }
        }
        peaks.sort_unstable_by(f32::total_cmp);
        let n = peaks.len();
        let (median, top) = (peaks[n / 2], peaks[n * 99 / 100]);
        eprintln!("{n} points, median {median:.3}, top 1% {top:.3}");
        assert!(n > 30_000, "{n} points");
        assert!(top > median * 4.0, "median {median}, top 1% {top}");
        // Even points make an even city.
        city.lights.variation = 0.0;
        let even = generate(&city, 2048);
        let spread = |t: &PlanetTexture| {
            let lit: Vec<f32> = t.texels.iter().map(|t| t.lights).filter(|&l| l > 0.05).collect();
            let m = lit.iter().sum::<f32>() / lit.len() as f32;
            (lit.iter().map(|l| (l - m).powi(2)).sum::<f32>() / lit.len() as f32).sqrt() / m
        };
        assert!(spread(&even) < spread(&tex), "{} vs {}", spread(&even), spread(&tex));
    }

    #[test]
    fn overlays_add_light() {
        let mut city = presets::planet(PlanetKind::City);
        city.seed = 3;
        city.lights.pattern = LightPattern::Arcs;
        city.lights.overlay_mix = 0.0;
        let alone = mean(&generate(&city, 256), |t| t.lights);
        city.lights.overlay = LightPattern::Lanes;
        city.lights.overlay_mix = 1.0;
        let both = mean(&generate(&city, 256), |t| t.lights);
        assert!(both > alone * 1.05, "{alone} -> {both}");
    }

    #[test]
    fn cities_can_pave_the_sea() {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = 3;
        p.lights.coverage = 1.0;
        let land_only = share(&generate(&p, 256), |t| t.lights > 0.005);
        p.lights.sea = 1.0;
        let tex = generate(&p, 256);
        let everywhere = share(&tex, |t| t.lights > 0.005);
        assert!(land_only < 0.6 && everywhere > 0.9, "land only {land_only}, with the sea {everywhere}");
        // Paved seas lose their shine.
        let shiny = share(&tex, |t| t.specular > 0.2);
        assert!(shiny < 0.1, "shiny share {shiny}");
    }

    #[test]
    fn giants_can_hold_cities_aloft() {
        let mut g = presets::planet(PlanetKind::GasGiant);
        g.seed = 4;
        assert_eq!(share(&generate(&g, 256), |t| t.lights > 0.0), 0.0);
        g.lights.coverage = 0.1;
        g.lights.pattern = LightPattern::Clusters;
        let lit = share(&generate(&g, 256), |t| t.lights > 0.0);
        assert!((0.05..0.15).contains(&lit), "lit share {lit}");
    }

    /// Lit share of land and of sea texels.
    fn lit_shares(p: &PlanetParams) -> (f32, f32) {
        let tex = generate(p, 256);
        let (mut land, mut land_lit, mut sea, mut sea_lit) = (0.0, 0.0, 0.0, 0.0);
        for t in &tex.texels {
            let lit = (t.lights > 0.005) as u32 as f32;
            if t.specular > 0.2 {
                sea += 1.0;
                sea_lit += lit;
            } else {
                land += 1.0;
                land_lit += lit;
            }
        }
        (land_lit / f32::max(land, 1.0), sea_lit / f32::max(sea, 1.0))
    }

    #[test]
    fn city_lights_follow_their_rules() {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = 3;
        assert_eq!(lit_shares(&p), (0.0, 0.0), "uninhabited worlds stay dark");
        p.lights.coverage = 0.4;
        let (land, sea) = lit_shares(&p);
        // Only coastal texels, half land, show on the sea side.
        assert!(land > 0.08 && sea < 0.005, "land {land}, sea {sea}");
        p.lights.sea = 0.4;
        let afloat = lit_shares(&p).1;
        assert!(afloat > 0.02, "floating cities {afloat}");
        // A city world is lit nearly everywhere.
        let mut city = presets::planet(PlanetKind::City);
        city.seed = 3;
        assert!(lit_shares(&city).0 > 0.6);
    }

    /// A cloudy world with no storms nor veil, to test one cloud feature at
    /// a time.
    fn calm_clouds(seed: u64) -> PlanetParams {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = seed;
        let c = &mut p.clouds;
        c.opacity = 1.0;
        c.coverage = 0.5;
        c.cyclones = 0.0;
        c.tempests = 0.0;
        c.veil = 0.0;
        p
    }

    #[test]
    fn cloud_patterns_differ_and_keep_their_coverage() {
        let mut p = calm_clouds(6);
        let maps: Vec<Vec<f32>> = CloudPattern::ALL
            .iter()
            .map(|&pattern| {
                p.clouds.pattern = pattern;
                let tex = generate(&p, 256);
                let cloudy = share(&tex, |t| t.cloud > 0.1);
                assert!((0.25..0.75).contains(&cloudy), "{pattern:?} covers {cloudy}");
                tex.texels.iter().map(|t| t.cloud).collect()
            })
            .collect();
        for (i, a) in maps.iter().enumerate() {
            for b in &maps[i + 1..] {
                let diff = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32;
                assert!(diff > 0.08, "two patterns look alike ({diff})");
            }
        }
    }

    #[test]
    fn cyclones_and_tempests_thicken_the_clouds() {
        let mut p = calm_clouds(8);
        let calm = generate(&p, 256);
        let thick = |tex: &PlanetTexture| share(tex, |t| t.cloud > 0.9);
        p.clouds.cyclones = 0.8;
        let cyclones = generate(&p, 256);
        assert!(thick(&cyclones) > thick(&calm) + 0.01, "{} vs {}", thick(&cyclones), thick(&calm));
        p.clouds.cyclones = 0.0;
        p.clouds.tempests = 0.6;
        p.clouds.lightning = 1.0;
        let tempests = generate(&p, 256);
        assert!(thick(&tempests) > thick(&calm) + 0.01, "{} vs {}", thick(&tempests), thick(&calm));
        // Lightning flashes inside the tempests only.
        assert_eq!(calm.texels.iter().map(|t| t.flash).fold(0.0, f32::max), 0.0);
        assert_eq!(cyclones.texels.iter().map(|t| t.flash).fold(0.0, f32::max), 0.0);
        let flashes = share(&tempests, |t| t.flash > 0.1);
        assert!((0.0005..0.1).contains(&flashes), "lightning share {flashes}");
        p.clouds.lightning = 0.0;
        assert_eq!(generate(&p, 128).texels.iter().map(|t| t.flash).fold(0.0, f32::max), 0.0);
    }

    #[test]
    fn veil_covers_its_share() {
        let mut p = calm_clouds(9);
        assert!(generate(&p, 128).texels.iter().all(|t| t.veil == 0.0));
        p.clouds.veil = 0.4;
        p.clouds.veil_coverage = 0.6;
        let tex = generate(&p, 256);
        let veiled = share(&tex, |t| t.veil > 0.05);
        assert!((0.35..0.85).contains(&veiled), "veil share {veiled}");
        let top = tex.texels.iter().map(|t| t.veil).fold(0.0, f32::max);
        assert!(top <= 0.4 + 1e-4 && top > 0.3, "veil peaks at {top}");
    }

    #[test]
    fn seamless_in_longitude() {
        let mut p = presets::planet(PlanetKind::Barren);
        p.seed = 4;
        let tex = generate(&p, 256);
        let y = tex.height / 2;
        let first = tex.texels[y * tex.width].albedo;
        let last = tex.texels[y * tex.width + tex.width - 1].albedo;
        let diff = (first.r - last.r).abs() + (first.g - last.g).abs() + (first.b - last.b).abs();
        assert!(diff < 0.08, "seam difference {diff}");
    }

    #[test]
    fn auto_width_is_bounded() {
        assert_eq!(auto_width(1.0), 128);
        assert_eq!(auto_width(1e6), 8192);
        assert_eq!(auto_width(100.0) % 16, 0);
    }
}
