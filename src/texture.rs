//! Equirectangular (longitude/latitude) texture generation for planets and moons.
//!
//! Each texel is mapped to a point on the unit sphere and noise is sampled in
//! 3D, so textures are seamless (no seam at the date line, no pinching at the
//! poles) and can be exported for use in 3D tools. Thresholds such as sea
//! level and cloud cover are given as area fractions and resolved with
//! area-weighted quantiles, which keeps parameters intuitive.

use rayon::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::canvas::Canvas;
use crate::color::{Color, Ramp};
use crate::math::{lerp, smoothstep, Vec3};
use crate::noise::Noise;
use crate::planet::{PlanetParams, SurfaceStyle};
use crate::rng::derive_seed;

/// One texel: surface color plus the maps the sphere shader needs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Texel {
    pub albedo: Color,
    /// Normalized land elevation (0 at sea level), used for relief shading.
    pub height: f32,
    pub specular: f32,
    pub emission: f32,
    /// City lights (night side only).
    pub lights: f32,
    /// Cloud opacity.
    pub cloud: f32,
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
            cloud: lerp(self.cloud, o.cloud, t),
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

    /// Surface color with the cloud layer composited, for export.
    pub fn color_canvas(&self, cloud_color: Color) -> Canvas {
        Canvas {
            width: self.width,
            height: self.height,
            pixels: self
                .texels
                .par_iter()
                .map(|t| t.albedo.lerp(cloud_color, t.cloud))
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
    /// Settled regions, and the fine grain of towns and roads (0..1).
    l: f32,
    d: f32,
}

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
}

impl Noises {
    fn new(seed: u64) -> Self {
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
                out.h = h;
                if s.biome_mix > 0.0 || s.ice_caps > 0.0 {
                    out.m = self.biome.fbm(p * s.biome_scale, 4, 2.0, 0.5);
                }
                let lt = &params.lights;
                if lt.coverage > 0.0 {
                    let q = self.city.warp(p * lt.scale.max(0.1), 0.5, 2);
                    out.l = self.city.fbm(q, 4, 2.0, 0.5);
                    // Towns and the roads between them, at a fixed size on the sphere.
                    let towns = self.town.fbm(p * 48.0, 4, 2.1, 0.55);
                    let roads = self.town.ridged(p * 16.0 + Vec3::new(5.3, -2.1, 7.7), 3, 2.2, 0.5);
                    out.d = smoothstep(0.08, 0.4, towns).max(smoothstep(0.9, 0.98, roads) * 0.5);
                }
            }
            SurfaceStyle::Banded => {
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
        let c = &params.clouds;
        if c.opacity > 0.0 {
            let cp = Vec3::new(p.x, p.y * c.stretch, p.z) * c.scale;
            let cp = self.cloud_warp.warp(cp, c.warp, 3);
            out.c = self.cloud.fbm(cp, c.octaves, 2.0, 0.5);
        }
        out
    }
}

struct Stats {
    lo: f32,
    hi: f32,
    sea: f32,
    m_lo: f32,
    m_hi: f32,
    c_thr: f32,
    c_hi: f32,
    l_thr: f32,
    l_hi: f32,
}

impl Stats {
    fn compute(fields: &[Fields], width: usize, height: usize, params: &PlanetParams) -> Stats {
        fn all(get: fn(&Fields) -> f32) -> impl Fn(&Fields) -> Option<f32> {
            move |f| Some(get(f))
        }
        let s = &params.surface;
        let h = quantiles(fields, width, height, all(|f| f.h), &[0.002, s.ocean_coverage.clamp(0.0, 1.0), 0.998]);
        let m = quantiles(fields, width, height, all(|f| f.m), &[0.05, 0.95]);
        let c = if params.clouds.opacity > 0.0 {
            let cover = params.clouds.coverage.clamp(0.0, 1.0);
            quantiles(fields, width, height, all(|f| f.c), &[1.0 - cover, 0.995])
        } else {
            vec![f32::INFINITY, f32::INFINITY]
        };
        let lt = &params.lights;
        let l = if lt.coverage > 0.0 && s.style == SurfaceStyle::Rocky {
            // Coverage counts the land, plus the sea when cities may float.
            let sea = if s.ocean_coverage > 0.0 { h[1] } else { f32::NEG_INFINITY };
            let on_sea = lt.sea > 0.0;
            let get = move |f: &Fields| (on_sea || f.h > sea).then_some(f.l);
            quantiles(fields, width, height, get, &[1.0 - lt.coverage.clamp(0.0, 1.0), 0.995])
        } else {
            vec![f32::INFINITY, f32::INFINITY]
        };
        Stats {
            lo: h[0],
            sea: h[1],
            hi: h[2],
            m_lo: m[0],
            m_hi: m[1],
            c_thr: c[0],
            c_hi: c[1],
            l_thr: l[0],
            l_hi: l[1],
        }
    }
}

/// Area-weighted quantiles (texels near the poles cover less area) of the
/// texels `get` keeps, computed on a subsample for speed.
fn quantiles(
    fields: &[Fields],
    width: usize,
    height: usize,
    get: impl Fn(&Fields) -> Option<f32>,
    qs: &[f32],
) -> Vec<f32> {
    let step = ((((width * height) as f32) / 150_000.0).sqrt().floor() as usize).max(1);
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
        }
    }
}

/// Generates the texture of a body. `width` is rounded to an even number; the
/// height is `width / 2`.
pub fn generate(params: &PlanetParams, width: usize) -> PlanetTexture {
    let width = (width.max(16) + 1) & !1;
    let height = width / 2;
    let noises = Noises::new(params.seed);

    let mut fields = vec![Fields::default(); width * height];
    fields.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) / height as f32;
        for (x, f) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) / width as f32;
            *f = noises.fields(sphere_point(u, v), params);
        }
    });

    let stats = Stats::compute(&fields, width, height, params);
    let ramps = Ramps::new(params);

    let mut texels = vec![Texel::default(); width * height];
    texels
        .par_chunks_mut(width)
        .zip(fields.par_chunks(width))
        .enumerate()
        .for_each(|(y, (trow, frow))| {
            let lat = (0.5 - (y as f32 + 0.5) / height as f32) * PI;
            for (t, f) in trow.iter_mut().zip(frow) {
                *t = colorize(f, lat, &stats, params, &ramps);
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
            Texel {
                albedo: r.land.sample(v),
                height: v,
                specular: s.land_specular,
                emission: 0.0,
                lights: 0.0,
                cloud: 0.0,
            }
        }
    };
    let c = &params.clouds;
    if c.opacity > 0.0 && st.c_thr.is_finite() {
        let span = (st.c_hi - st.c_thr).max(1e-6) * lerp(1.0, 0.12, c.sharpness.clamp(0.0, 1.0));
        t.cloud = smoothstep(st.c_thr, st.c_thr + span, f.c) * c.opacity.clamp(0.0, 1.0);
    }
    t
}

fn rocky(f: &Fields, lat: f32, st: &Stats, params: &PlanetParams, r: &Ramps) -> Texel {
    let s = &params.surface;
    let m = ((f.m - st.m_lo) / (st.m_hi - st.m_lo).max(1e-6)).clamp(0.0, 1.0);
    let has_ocean = s.ocean_coverage > 0.0;
    let sea = if has_ocean { st.sea } else { st.lo };

    // Land: elevation above sea level, normalized.
    let e = ((f.h - sea) / (st.hi - sea).max(1e-6)).clamp(0.0, 1.0);
    let mut albedo = r.land.sample(e);
    if s.biome_mix > 0.0 {
        albedo = albedo.lerp(r.biome.sample(e), smoothstep(0.3, 0.7, m) * s.biome_mix.clamp(0.0, 1.0));
    }
    let mut height = e;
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

    let mut lights = 0.0;
    let lt = &params.lights;
    if lt.coverage > 0.0 && st.l_thr.is_finite() {
        let span = (st.l_hi - st.l_thr).max(1e-6);
        let settled = smoothstep(st.l_thr, st.l_thr + 0.2 * span, f.l);
        if settled > 0.0 {
            // Metropolises at the heart of settled regions shine brightest.
            let core = 0.35 + 0.65 * smoothstep(st.l_thr, st.l_hi, f.l);
            // People settle lowlands and coasts first; a world-city covers the
            // mountains too. Floating cities prefer shallow water.
            let world_city = smoothstep(0.6, 1.0, lt.coverage);
            let lowland = lerp((1.0 - e) * (1.0 - e), 1.0, world_city);
            let land = (1.0 - water) * lowland * (1.0 - ice);
            // World-cities are denser and glow faintly between their hubs.
            let town = lerp(f.d * f.d, f.d, world_city);
            let glow = lerp(0.03, 0.08, world_city);
            // Floating cities are sparse: only the strongest town spots.
            let floating = smoothstep(0.55, 1.0, f.d);
            let sea_cities = water * lt.sea.clamp(0.0, 1.0) * (0.25 + 0.35 * (1.0 - depth)) * floating;
            lights = settled * core * (land * (glow + (1.0 - glow) * town) + sea_cities);
            // By day, cities show as grey sprawl, textured by their blocks.
            let sprawl = settled * land * lerp(0.3, 0.6, world_city);
            albedo = albedo.lerp(r.urban * (0.7 + 0.55 * f.d), sprawl);
        }
    }

    Texel {
        albedo,
        height,
        specular,
        emission,
        lights,
        cloud: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{self, PlanetKind};

    #[test]
    fn ocean_coverage_matches_parameter() {
        let mut p = presets::planet(PlanetKind::Terran);
        p.seed = 11;
        p.surface.ice_caps = 0.0;
        p.surface.ocean_coverage = 0.6;
        let tex = generate(&p, 256);
        let mut water = 0.0;
        let mut total = 0.0;
        for y in 0..tex.height {
            let w = ((0.5 - (y as f32 + 0.5) / tex.height as f32) * PI).cos();
            for x in 0..tex.width {
                total += w;
                if tex.texels[y * tex.width + x].specular > 0.2 {
                    water += w;
                }
            }
        }
        let frac = water / total;
        assert!((frac - 0.6).abs() < 0.06, "water fraction {frac}");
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
        p.lights.sea = 1.0;
        assert!(lit_shares(&p).1 > 0.02, "floating cities");
        // A city world is lit nearly everywhere.
        let mut city = presets::planet(PlanetKind::City);
        city.seed = 3;
        assert!(lit_shares(&city).0 > 0.6);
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
