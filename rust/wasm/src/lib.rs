//! WebAssembly bindings of the generator, used by the editor UI (standalone
//! and inside Foundry VTT).
//!
//! Configs cross the boundary as JSON strings with the same fields as the
//! TOML files. Images come back as [`Image`] (8-bit RGBA, sRGB, straight
//! alpha) or [`FloatImage`] (premultiplied linear RGBA, for exact
//! compositing). Seeds are plain numbers: every seed the generator makes
//! fits in 52 bits, which JavaScript numbers hold exactly.

use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

use space_system_generator::asteroid::{self, BeltParams};
use space_system_generator::canon;
use space_system_generator::canvas::{Canvas, Sprite};
use space_system_generator::gamedata;
use space_system_generator::color::Color;
use space_system_generator::config;
use space_system_generator::planet::{self, Lighting, PlanetParams};
use space_system_generator::presets::{self, PlanetKind};
use space_system_generator::random;
use space_system_generator::scene;
use space_system_generator::sun::StarKind;
use space_system_generator::system::{self, Adjust, Background, FontSource, SystemConfig};

type Res<T> = Result<T, JsError>;

fn from_json<T: DeserializeOwned>(text: &str, what: &str) -> Res<T> {
    serde_json::from_str(text).map_err(|e| JsError::new(&format!("invalid {what}: {e}")))
}

fn to_json<T: Serialize>(value: &T) -> Res<String> {
    serde_json::to_string(value).map_err(|e| JsError::new(&e.to_string()))
}

fn system_from_json(text: &str) -> Res<SystemConfig> {
    let cfg: SystemConfig = from_json(text, "system")?;
    cfg.validate().map_err(|e| JsError::new(&format!("{e:#}")))?;
    Ok(cfg)
}

fn kind(name: &str) -> Res<PlanetKind> {
    name.parse().map_err(|e: String| JsError::new(&e))
}

fn seed(v: f64) -> u64 {
    if v.is_finite() && v > 0.0 { v as u64 } else { 0 }
}

/// An 8-bit sRGB RGBA image with straight alpha.
#[wasm_bindgen]
pub struct Image {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

#[wasm_bindgen]
impl Image {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Moves the pixels out: the image is empty afterwards.
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.data)
    }
}

impl Image {
    fn from_sprite(s: &Sprite) -> Self {
        Self {
            width: s.width as u32,
            height: s.height as u32,
            data: s.to_rgba8(),
        }
    }

    fn from_canvas(c: &Canvas, dither: bool) -> Self {
        let rgb = c.to_rgb8(dither);
        let mut data = Vec::with_capacity(c.width * c.height * 4);
        for &[r, g, b] in rgb.as_chunks::<3>().0 {
            data.extend_from_slice(&[r, g, b, 255]);
        }
        Self {
            width: c.width as u32,
            height: c.height as u32,
            data,
        }
    }
}

/// A premultiplied linear RGBA float image: a body sprite on its way to a
/// [`Composer`].
#[wasm_bindgen]
pub struct FloatImage {
    width: u32,
    height: u32,
    data: Vec<f32>,
}

#[wasm_bindgen]
impl FloatImage {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Moves the pixels out (4 floats per pixel).
    pub fn take(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.data)
    }
}

impl FloatImage {
    fn from_sprite(s: Sprite) -> Self {
        FloatImage {
            width: s.width as u32,
            height: s.height as u32,
            data: s.pixels.into_iter().flatten().collect(),
        }
    }
}

/// A sprite from premultiplied RGBA floats (a [`FloatImage`] sent back).
fn sprite_from(width: u32, height: u32, data: &[f32]) -> Res<Sprite> {
    let (w, h) = (width as usize, height as usize);
    if data.len() != w * h * 4 {
        return Err(JsError::new("sprite size does not match its data"));
    }
    let mut sprite = Sprite::new(w, h);
    for (px, c) in sprite.pixels.iter_mut().zip(data.as_chunks::<4>().0) {
        *px = *c;
    }
    Ok(sprite)
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

#[derive(Serialize)]
struct KindInfo {
    name: &'static str,
    description: &'static str,
    /// Family, to group kinds in the editor.
    group: &'static str,
    /// For famous worlds: the planet it is modeled on, and the family it is
    /// built on.
    #[serde(skip_serializing_if = "Option::is_none")]
    famous: Option<&'static str>,
    base: &'static str,
    /// Placement rule: where this kind belongs (K).
    min_kelvin: f32,
    max_kelvin: f32,
    giant: bool,
    habitable: bool,
}

/// The planet kinds, as JSON: `[{name, description, group, famous?, base,
/// min_kelvin, max_kelvin, giant, habitable}]`.
#[wasm_bindgen]
pub fn kinds() -> Res<String> {
    let list: Vec<KindInfo> = PlanetKind::ALL
        .iter()
        .map(|&k| {
            let (lo, hi) = k.temperature_range();
            KindInfo {
                name: k.name(),
                description: k.description(),
                group: k.group(),
                famous: k.famous(),
                base: k.base().name(),
                min_kelvin: lo,
                max_kelvin: hi,
                giant: k.is_giant(),
                habitable: k.is_habitable(),
            }
        })
        .collect();
    to_json(&list)
}

/// The preset look of a kind.
#[wasm_bindgen]
pub fn preset(kind_name: &str) -> Res<String> {
    to_json(&presets::planet(kind(kind_name)?))
}

/// Default settings of the parts of a system, as JSON: `{system, belt,
/// nebula, rings}`. Editors use them for new parts and to reset fields.
#[wasm_bindgen]
pub fn defaults() -> Res<String> {
    #[derive(Serialize)]
    struct Defaults {
        system: SystemConfig,
        belt: BeltParams,
        nebula: space_system_generator::nebula::NebulaParams,
        rings: planet::RingParams,
    }
    to_json(&Defaults {
        system: SystemConfig::default(),
        belt: BeltParams::default(),
        nebula: Default::default(),
        rings: Default::default(),
    })
}

/// A complete random system.
#[wasm_bindgen]
pub fn random_system(seed_value: f64) -> Res<String> {
    to_json(&random::random_system(seed(seed_value)))
}

/// A galaxy system from what is known of it (JSON, see `canon::Canon`), as
/// JSON: `{config, data}` (generator settings and game data).
#[wasm_bindgen]
pub fn galaxy_system(seed_value: f64, canon_json: &str) -> Res<String> {
    let known: canon::Canon = from_json(canon_json, "canon")?;
    to_json(&canon::galaxy_system(seed(seed_value), &known))
}

/// The population of galaxy systems, for `[[seed, canon], ...]` (JSON): of
/// each, the population of its most populated body or moon in the game data
/// [`galaxy_system`] gives (0 if none), without the cost of sending it.
#[wasm_bindgen]
pub fn galaxy_populations(jobs_json: &str) -> Res<Vec<u8>> {
    let jobs: Vec<(f64, canon::Canon)> = from_json(jobs_json, "systems")?;
    Ok(jobs
        .iter()
        .map(|(s, known)| {
            let data = canon::galaxy_system(seed(*s), known).data;
            let top = |b: &gamedata::BodyData| b.moons.iter().fold(b.population.unwrap_or(0), |m, moon| m.max(moon.population.unwrap_or(0)));
            data.bodies.iter().map(top).max().unwrap_or(0)
        })
        .collect())
}

/// Other names to find galaxy systems by, as JSON: `{system: [names]}`
/// (famous moons and renamed main planets: Nal Hutta → Nar Shaddaa).
#[wasm_bindgen]
pub fn galaxy_aliases() -> Res<String> {
    to_json(&canon::aliases())
}

/// The game data of a galaxy system's settings (after the GM edited them).
#[wasm_bindgen]
pub fn game_data(json: &str, canon_json: &str, seed_value: f64) -> Res<String> {
    let cfg = system_from_json(json)?;
    let known: canon::Canon = from_json(canon_json, "canon")?;
    to_json(&gamedata::game_data(&cfg, &known, seed(seed_value)))
}

/// Parses a TOML system config (presets merged, seeds derived) to JSON.
#[wasm_bindgen]
pub fn parse_toml(text: &str) -> Res<String> {
    let cfg = config::parse_system(text, None).map_err(|e| JsError::new(&format!("{e:#}")))?;
    to_json(&cfg)
}

/// Writes a JSON system config as TOML (every field, as `--dump-config` does).
#[wasm_bindgen]
pub fn to_toml(json: &str) -> Res<String> {
    let cfg = system_from_json(json)?;
    config::to_toml(&cfg).map_err(|e| JsError::new(&format!("{e:#}")))
}

/// Checks a JSON system config and returns it with every field filled in.
#[wasm_bindgen]
pub fn normalize(json: &str) -> Res<String> {
    to_json(&system_from_json(json)?)
}

/// The layout of a system (see `scene::Scene`), as JSON.
#[wasm_bindgen]
pub fn scene(json: &str) -> Res<String> {
    to_json(&scene::scene(&system_from_json(json)?))
}

/// A random planet (with moons) for an orbit at `kelvin`. Without `kind`,
/// the placement rule picks one.
#[wasm_bindgen]
pub fn random_planet(seed_value: f64, kind_name: Option<String>, kelvin: f32) -> Res<String> {
    let k = kind_name.as_deref().map(kind).transpose()?;
    to_json(&random::random_planet_entry(seed(seed_value), k, kelvin))
}

/// A random moon for a planet of kind `host` and radius `host_radius`.
#[wasm_bindgen]
pub fn random_moon(seed_value: f64, kind_name: Option<String>, host: &str, host_radius: f32, kelvin: f32) -> Res<String> {
    let k = kind_name.as_deref().map(kind).transpose()?;
    to_json(&random::random_moon_entry(seed(seed_value), k, kind(host)?, host_radius, kelvin))
}

/// A random look for a world of `kind` at `kelvin`.
#[wasm_bindgen]
pub fn random_look(seed_value: f64, kind_name: &str, kelvin: f32) -> Res<String> {
    to_json(&random::random_look(seed(seed_value), kind(kind_name)?, kelvin))
}

/// A random asteroid belt (`outer`: sparse icy debris).
#[wasm_bindgen]
pub fn random_belt(seed_value: f64, outer: bool) -> Res<String> {
    to_json(&random::random_belt_entry(seed(seed_value), outer))
}

/// A random star.
#[wasm_bindgen]
pub fn random_star(seed_value: f64) -> Res<String> {
    to_json(&random::random_star(seed(seed_value)))
}

/// A star of `kind` (main, giant, white_dwarf, neutron, black_hole), shaped
/// for it from the seed.
#[wasm_bindgen]
pub fn star_of_kind(seed_value: f64, kind: &str) -> Res<String> {
    let kind: StarKind = serde_json::from_value(serde_json::Value::String(kind.into())).map_err(|e| JsError::new(&format!("unknown star kind '{kind}': {e}")))?;
    to_json(&random::star_of_kind(seed(seed_value), kind))
}

/// The background with new random stars and nebulas.
#[wasm_bindgen]
pub fn random_background(seed_value: f64, background_json: &str) -> Res<String> {
    let bg: Background = from_json(background_json, "background")?;
    to_json(&random::random_background(seed(seed_value), &bg))
}

/// A random name for a system, sector or world.
#[wasm_bindgen]
pub fn random_name(seed_value: f64) -> String {
    random::random_name(seed(seed_value))
}

/// Sizes the bodies to fit the map, like random systems do.
#[wasm_bindgen]
pub fn fit_system(json: &str) -> Res<String> {
    let mut cfg = system_from_json(json)?;
    random::fit_system(&mut cfg);
    to_json(&cfg)
}

fn adjusted_look(look_json: &str, adjust_json: &str) -> Res<PlanetParams> {
    let mut look: PlanetParams = from_json(look_json, "planet")?;
    if !adjust_json.is_empty() {
        let adjust: Adjust = from_json(adjust_json, "adjust")?;
        adjust.apply(&mut look);
    }
    Ok(look)
}

/// Renders a planet or moon of `radius_px` pixels, with the system's
/// `adjust` applied (pass "" for none). The body is centered in the image.
#[wasm_bindgen]
pub fn render_body(look_json: &str, lighting_json: &str, adjust_json: &str, radius_px: f32, supersample: u32) -> Res<Image> {
    let look = adjusted_look(look_json, adjust_json)?;
    let lighting: Lighting = from_json(lighting_json, "lighting")?;
    let ss = system::supersample_for(supersample, radius_px);
    let body = planet::render_planet(&look, radius_px.max(1.0), &lighting, ss);
    Ok(Image::from_sprite(&body.sprite))
}

/// Everything under the cartography (background, nebulas, stars, the star)
/// at `width` x `height` pixels, opaque.
#[wasm_bindgen]
pub fn render_backdrop(json: &str, width: u32, height: u32) -> Res<Image> {
    let cfg: SystemConfig = from_json(json, "system")?;
    let (w, h) = (width.clamp(16, system::MAX_DIMENSION), height.clamp(16, system::MAX_DIMENSION));
    Ok(Image::from_canvas(&system::render_backdrop(&cfg, w as usize, h as usize), cfg.dither))
}

/// A belt's rock shapes at `lib_px` pixels, stacked top to bottom in one
/// image (each `width` x `width`). A rock of size `s` (units) at `k` pixels
/// per unit is drawn `s * k * width / lib_px` pixels wide.
#[wasm_bindgen]
pub fn render_belt_library(belt_json: &str, lighting_json: &str, lib_px: f32) -> Res<Image> {
    let belt: BeltParams = from_json(belt_json, "belt")?;
    let lighting: Lighting = from_json(lighting_json, "lighting")?;
    let lib = asteroid::belt_library(&belt, lib_px.max(4.0), &lighting);
    let side = lib.first().map_or(1, |s| s.width);
    let mut data = Vec::with_capacity(side * side * 4 * lib.len());
    for s in &lib {
        data.extend_from_slice(&s.to_rgba8());
    }
    Ok(Image {
        width: side as u32,
        height: (side * lib.len()) as u32,
        data,
    })
}

/// How many planets and moons a full-size render of the system has: the
/// jobs for [`render_job`].
#[wasm_bindgen]
pub fn job_count(json: &str) -> Res<usize> {
    Ok(system::body_jobs(&system_from_json(json)?).len())
}

/// The size of each job of [`job_count`], in supersampled pixels of radius:
/// the work grows as its square. Start the largest first, so the image is
/// not left waiting on one that started late.
#[wasm_bindgen]
pub fn job_sizes(json: &str) -> Res<Vec<f32>> {
    Ok(system::body_jobs(&system_from_json(json)?)
        .iter()
        .map(|j| j.radius * j.supersample as f32)
        .collect())
}

/// Renders body `index` of a full-size system image (see [`job_count`]), for
/// a [`Composer`]. Jobs are independent: spread them over workers.
#[wasm_bindgen]
pub fn render_job(json: &str, index: usize) -> Res<FloatImage> {
    let cfg = system_from_json(json)?;
    let jobs = system::body_jobs(&cfg);
    let job = jobs
        .get(index)
        .ok_or_else(|| JsError::new(&format!("no body job {index} (there are {})", jobs.len())))?;
    Ok(FloatImage::from_sprite(job.render(&cfg.lighting).sprite))
}

/// How many rock shapes each belt of a system image is drawn from, in order
/// (0: none): the jobs for [`render_rock`].
#[wasm_bindgen]
pub fn rock_counts(json: &str) -> Res<Vec<u32>> {
    Ok(system::rock_counts(&system_from_json(json)?).into_iter().map(|n| n as u32).collect())
}

/// Renders rock shape `variant` of belt `belt` of a system image (see
/// [`rock_counts`]), for a [`Composer`]: spread them over workers too.
#[wasm_bindgen]
pub fn render_rock(json: &str, belt: usize, variant: usize) -> Res<FloatImage> {
    let cfg = system_from_json(json)?;
    let s = system::render_rock(&cfg, belt, variant).ok_or_else(|| JsError::new(&format!("no rock {variant} in belt {belt}")))?;
    Ok(FloatImage::from_sprite(s))
}

/// Assembles a full-size system image from sprites rendered elsewhere:
/// create it (renders the background and orbits), [`add`](Composer::add) one
/// sprite per body job and [`add_rock`](Composer::add_rock) the belts' rocks,
/// in any order, then [`finish`](Composer::finish).
#[wasm_bindgen]
pub struct Composer {
    cfg: SystemConfig,
    canvas: Canvas,
    sprites: Vec<Option<Sprite>>,
    rocks: Vec<Vec<Option<Sprite>>>,
    warnings: Vec<String>,
}

#[wasm_bindgen]
impl Composer {
    #[wasm_bindgen(constructor)]
    pub fn new(json: &str) -> Res<Composer> {
        let cfg = system_from_json(json)?;
        let jobs = system::body_jobs(&cfg).len();
        let rocks = system::rock_counts(&cfg).into_iter().map(|n| vec![None; n]).collect();
        let canvas = system::render_chart(&cfg);
        Ok(Composer {
            cfg,
            canvas,
            sprites: vec![None; jobs],
            rocks,
            warnings: Vec::new(),
        })
    }

    /// Adds the sprite of job `index` (premultiplied RGBA floats).
    pub fn add(&mut self, index: usize, width: u32, height: u32, data: Vec<f32>) -> Res<()> {
        let slot = self
            .sprites
            .get_mut(index)
            .ok_or_else(|| JsError::new(&format!("no body job {index}")))?;
        *slot = Some(sprite_from(width, height, &data)?);
        Ok(())
    }

    /// Adds rock `variant` of belt `belt` (see [`render_rock`]). Those not
    /// added are rendered by [`finish`](Composer::finish).
    pub fn add_rock(&mut self, belt: usize, variant: usize, width: u32, height: u32, data: Vec<f32>) -> Res<()> {
        let slot = self
            .rocks
            .get_mut(belt)
            .and_then(|b| b.get_mut(variant))
            .ok_or_else(|| JsError::new(&format!("no rock {variant} in belt {belt}")))?;
        *slot = Some(sprite_from(width, height, &data)?);
        Ok(())
    }

    /// Draws the belts, bodies and text, and returns the image.
    /// `font`: a .ttf/.otf file for titles and labels, if the config has any.
    pub fn finish(&mut self, font: Option<Vec<u8>>) -> Res<Image> {
        let sprites: Vec<Sprite> = std::mem::take(&mut self.sprites)
            .into_iter()
            .enumerate()
            .map(|(i, s)| s.ok_or_else(|| JsError::new(&format!("body job {i} was not added"))))
            .collect::<Res<_>>()?;
        let mut canvas = std::mem::replace(&mut self.canvas, Canvas::new(0, 0, Color::BLACK));
        system::draw_belts(&self.cfg, &mut canvas, std::mem::take(&mut self.rocks));
        let font = match &font {
            Some(bytes) => FontSource::Bytes(bytes),
            None => FontSource::Files(None),
        };
        self.warnings = system::finish_system(&self.cfg, &mut canvas, &sprites, font)
            .map_err(|e| JsError::new(&format!("{e:#}")))?;
        Ok(Image::from_canvas(&canvas, self.cfg.dither))
    }

    /// Warnings from [`finish`](Composer::finish), as a JSON list.
    pub fn warnings(&self) -> Res<String> {
        to_json(&self.warnings)
    }
}

/// Renders a whole system image on this thread (slow at full size: prefer a
/// [`Composer`] fed by several workers).
#[wasm_bindgen]
pub fn render_system(json: &str, font: Option<Vec<u8>>) -> Res<Image> {
    let cfg = system_from_json(json)?;
    let font = match &font {
        Some(bytes) => FontSource::Bytes(bytes),
        None => FontSource::Files(None),
    };
    let out = system::render_system_with(&cfg, font).map_err(|e| JsError::new(&format!("{e:#}")))?;
    Ok(Image::from_canvas(&out.canvas, cfg.dither))
}
