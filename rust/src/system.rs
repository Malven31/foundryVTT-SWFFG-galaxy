//! System maps: configuration, layout and composition of one star system.
//!
//! A system belongs to a sector, the wider economic view of space: the config
//! records the sector's name (`sector`) but never draws it.
//!
//! Lengths in system configs are in *units*: 1 unit = 1/1000 of the image
//! height, so a config renders the same at any resolution.
//!
//! Layout: bodies sit on the orbit line between `orbit.padding` past the star
//! and the same `orbit.padding` before the right edge. Gaps follow the bodies'
//! orbital `distance` (see [`Spacing`]) but never drop below `orbit.clearance`
//! of empty space. Belts and the faint orbital arcs follow circles around the
//! star.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::asteroid::{self, BeltParams};
use crate::canvas::{Canvas, Sprite};
use crate::color::Color;
use crate::math::{lerp, OrbitArc};
use crate::nebula::{self, NebulaParams};
use crate::par::*;
use crate::planet::{self, Lighting, PlanetParams, RenderedBody};
use crate::ruin::{self, Ruin};
use crate::starfield::{self, StarfieldParams};
use crate::sun::{self, SunParams};
use crate::text::TextRenderer;

/// Image height in units.
pub const UNITS_PER_HEIGHT: f32 = 1000.0;

/// Largest image width/height (the WebP limit).
pub const MAX_DIMENSION: u32 = 16383;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SystemConfig {
    /// Master seed: bodies without an explicit seed derive theirs from it.
    pub seed: u64,
    /// Names of the system and of the sector it belongs to. Metadata only:
    /// nothing is written on the image unless `title`, `subtitle` or a body's
    /// `label`/`highlight` asks for it.
    pub name: String,
    pub sector: String,
    /// Output size in pixels.
    pub width: u32,
    pub height: u32,
    /// Supersampling of planet renders (small bodies automatically get more).
    pub supersample: u32,
    /// Dither the 8-bit output (prevents banding in dark gradients).
    pub dither: bool,
    /// Text drawn on the image; empty draws nothing.
    pub title: String,
    pub subtitle: String,
    pub lighting: Lighting,
    pub background: Background,
    pub sun: SunParams,
    /// A second star (binary systems), drawn like the first after it. Its `y`
    /// defaults to the orbit line. Orbit temperatures follow the first star.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub companion: Option<SunParams>,
    pub orbit: OrbitStyle,
    pub text: TextStyle,
    /// Adjustments applied on top of every planet and moon.
    pub adjust: Adjust,
    /// Orbits from the star outward: planets and asteroid belts.
    pub bodies: Vec<Body>,
}

/// System-wide adjustments, applied on top of every planet and moon when the
/// map is laid out and rendered. Bodies keep their own settings: these only
/// scale or shift them, so a whole map can be restyled at once (and set back)
/// without touching any body.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Adjust {
    /// Radius multipliers for planets and for moons.
    pub planet_size: f32,
    pub moon_size: f32,
    /// Added to every body's `hue_shift` (degrees).
    pub hue_shift: f32,
    /// Multiply every body's `saturation` and `brightness`.
    pub saturation: f32,
    pub brightness: f32,
    /// Multiply cloud opacity, atmosphere intensity and city-light intensity.
    pub clouds: f32,
    pub atmosphere: f32,
    pub lights: f32,
    /// Multiplies every body's relief shading (`surface.bump`).
    pub relief: f32,
}

/// New maps draw planets a quarter larger and moons half again as large as
/// their own sizes: bodies read well at a glance, and moons hold their own
/// next to their planet. Relief is drawn at a third of the bodies' own
/// strength: seen from afar, surfaces read best with subtle shading.
impl Default for Adjust {
    fn default() -> Self {
        Self {
            planet_size: 1.25,
            moon_size: 1.55,
            relief: 0.33,
            ..Self::IDENTITY
        }
    }
}

impl Adjust {
    /// No adjustment at all: bodies drawn exactly as set.
    pub const IDENTITY: Adjust = Adjust {
        planet_size: 1.0,
        moon_size: 1.0,
        hue_shift: 0.0,
        saturation: 1.0,
        brightness: 1.0,
        clouds: 1.0,
        atmosphere: 1.0,
        lights: 1.0,
        relief: 1.0,
    };

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Applies the color, air and relief adjustments to one body's look.
    pub fn apply(&self, look: &mut PlanetParams) {
        look.hue_shift += self.hue_shift;
        look.saturation *= self.saturation.max(0.0);
        look.brightness *= self.brightness.max(0.0);
        look.clouds.opacity = (look.clouds.opacity * self.clouds.max(0.0)).clamp(0.0, 1.0);
        look.atmosphere.intensity *= self.atmosphere.max(0.0);
        look.lights.intensity *= self.lights.max(0.0);
        look.surface.bump *= self.relief.max(0.0);
    }
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            name: String::new(),
            sector: String::new(),
            width: 4176,
            height: 2880,
            supersample: 2,
            dither: true,
            title: String::new(),
            subtitle: String::new(),
            lighting: Lighting::default(),
            background: Background::default(),
            sun: SunParams::default(),
            companion: None,
            orbit: OrbitStyle::default(),
            text: TextStyle::default(),
            adjust: Adjust::default(),
            bodies: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Background {
    pub color: Color,
    pub stars: StarfieldParams,
    /// Diffuse light along the orbital plane.
    pub band: BandParams,
    /// Nebula layers, drawn in order.
    pub nebulas: Vec<NebulaParams>,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            color: Color::hex("#030303").expect("valid color"),
            stars: StarfieldParams::default(),
            band: BandParams::default(),
            nebulas: vec![NebulaParams::default()],
        }
    }
}

/// Faint glow along the orbit line (zodiacal light): a horizontal gaussian band.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BandParams {
    /// Peak brightness (linear light; 0 disables).
    pub intensity: f32,
    /// Gaussian standard deviation (units).
    pub width: f32,
    pub color: Color,
}

impl Default for BandParams {
    fn default() -> Self {
        Self {
            intensity: 0.004,
            width: 175.0,
            color: Color::hex("#c9d3e4").expect("valid color"),
        }
    }
}

/// Adds the band centered on row `cy` (pixels).
fn render_band(canvas: &mut Canvas, band: &BandParams, cy: f32, units: f32) {
    if band.intensity <= 0.0 || band.width <= 0.0 {
        return;
    }
    let sigma = band.width * units;
    let w = canvas.width;
    canvas.pixels.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let d = (y as f32 + 0.5 - cy) / sigma;
        let k = band.intensity * (-0.5 * d * d).exp();
        if k < 1e-6 {
            return;
        }
        let add = band.color * k;
        for px in row {
            *px = *px + add;
        }
    });
}

/// How the gaps between bodies follow their orbital `distance`. In every mode
/// neighbors keep at least `orbit.clearance` of empty space between them, and
/// the first and last bodies stay `orbit.padding` from the star and the right
/// edge.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// Equal gaps in list order; `distance` is ignored.
    #[default]
    Even,
    /// Gaps proportional to differences in `distance`.
    Linear,
    /// Gaps proportional to differences in sqrt(`distance`).
    Sqrt,
    /// Gaps proportional to distance ratios (ln `distance`): the natural scale
    /// of real systems, where each orbit is a multiple of the previous one.
    Log,
}

/// The cartography: the dashed orbit line, the moon lines and the orbital arcs.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct OrbitStyle {
    pub visible: bool,
    /// Orbit line height (units from the top). Defaults to mid-height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    pub color: Color,
    pub opacity: f32,
    /// Line width, dash and gap lengths (units).
    pub width: f32,
    pub dash: f32,
    pub gap: f32,
    /// Empty space between lines and the bodies they meet (units): the dashed
    /// line, the moon lines and the orbital arcs all stop this far from a body.
    pub margin: f32,
    pub spacing: Spacing,
    /// Empty space between the star and the first body, and the same between
    /// the last body and the right edge (units, from the bodies' visible edges).
    pub padding: f32,
    /// Minimum empty space between neighboring bodies (units).
    pub clearance: f32,
    /// How much the empty space between bodies evens out: 0 follows the
    /// orbits, 1 makes every gap equal. Unset, it grows with the number of
    /// bodies, so crowded systems spread out more evenly (never fully).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evenness: Option<f32>,
    /// Room left before the first body and after the last, as a share of a
    /// gap (0..1). Unset or 0, the first and last bodies sit at the ends of
    /// the span, so a system of two planets has one wide gap between them;
    /// 1 gives each end as much free space as an even gap between two bodies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends: Option<f32>,
    /// Overrides of the span bodies are placed in (units from the left edge).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<f32>,
    /// Vertical / horizontal ratio of orbits around the star (1 = circles):
    /// shapes the asteroid belts, the orbital arcs and where moons sit.
    pub aspect: f32,
    pub moon_line_width: f32,
    /// Default clearance between a body and the next moon along its orbital
    /// arc (units).
    pub moon_spacing: f32,
    pub arcs: ArcStyle,
}

impl Default for OrbitStyle {
    fn default() -> Self {
        Self {
            visible: true,
            y: None,
            color: Color::hex("#5867d0").expect("valid color"),
            opacity: 0.9,
            width: 0.9,
            dash: 15.0,
            gap: 7.5,
            margin: 14.0,
            spacing: Spacing::Even,
            padding: 130.0,
            clearance: 45.0,
            evenness: None,
            ends: None,
            start: None,
            end: None,
            aspect: 1.0,
            moon_line_width: 0.9,
            moon_spacing: 95.0,
            arcs: ArcStyle::default(),
        }
    }
}

impl OrbitStyle {
    /// Evenness for a system of `bodies`: `evenness` when set, else 0 up to
    /// three bodies, then 0.1 more per body, up to 0.6.
    pub fn evenness_for(&self, bodies: usize) -> f32 {
        let auto = (0.1 * (bodies as f32 - 3.0)).clamp(0.0, 0.6);
        self.evenness.unwrap_or(auto).clamp(0.0, 1.0)
    }
}

/// Faint dotted arcs tracing each planet's orbit around the star, fading out
/// with distance from the planet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ArcStyle {
    pub visible: bool,
    pub color: Color,
    /// Opacity next to the planet.
    pub opacity: f32,
    /// Dot diameter and distance between dots (units).
    pub dot: f32,
    pub spacing: f32,
    /// Arc length over which the arc fades out, on each side of the planet (units).
    pub length: f32,
}

impl Default for ArcStyle {
    fn default() -> Self {
        Self {
            visible: true,
            color: Color::hex("#c4c8d2").expect("valid color"),
            opacity: 0.32,
            dot: 1.2,
            spacing: 6.0,
            length: 360.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Right,
}

/// Title, subtitle and label typography. Sizes and positions in units.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TextStyle {
    /// Path to a .ttf/.otf font (relative paths are resolved from the config
    /// file). Defaults to a system font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    pub color: Color,
    pub title_size: f32,
    /// Weight for variable fonts (100-900).
    pub title_weight: f32,
    /// Title baseline position.
    pub title_x: f32,
    pub title_y: f32,
    pub subtitle_size: f32,
    pub subtitle_weight: f32,
    /// Baseline distance from the title.
    pub subtitle_gap: f32,
    /// Subtitle alignment relative to the title block.
    pub subtitle_align: Align,
    pub label_size: f32,
    pub label_weight: f32,
    /// Extra letter spacing, in em.
    pub tracking: f32,
    /// Highlight marker above highlighted planets: a flat-topped bar tapering
    /// to a downward point. Color, width and height (units).
    pub marker_color: Color,
    pub marker_width: f32,
    pub marker_height: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: None,
            color: Color::hex("#efe7c2").expect("valid color"),
            title_size: 64.0,
            title_weight: 700.0,
            title_x: 78.0,
            title_y: 97.0,
            subtitle_size: 32.0,
            subtitle_weight: 650.0,
            subtitle_gap: 53.0,
            subtitle_align: Align::Right,
            label_size: 30.0,
            label_weight: 650.0,
            tracking: 0.01,
            marker_color: Color::hex("#f2b632").expect("valid color"),
            marker_width: 46.0,
            marker_height: 6.0,
        }
    }
}

/// One orbit slot. In TOML: `[[bodies]]` with `type = "planet"` (default) or
/// `type = "belt"`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // a handful per system: boxing buys nothing
pub enum Body {
    Planet(PlanetEntry),
    Belt(BeltEntry),
}

impl Body {
    pub fn x(&self) -> Option<f32> {
        match self {
            Body::Planet(p) => p.x,
            Body::Belt(b) => b.x,
        }
    }

    pub fn distance(&self) -> Option<f32> {
        match self {
            Body::Planet(p) => p.distance,
            Body::Belt(b) => b.distance,
        }
    }

    /// Visible half-width along the orbit line (units), for layout.
    pub fn half_width(&self) -> f32 {
        match self {
            // A world spread into a belt is as wide as that belt.
            Body::Planet(p) if p.look.ruin == Ruin::Spread => ruin::debris_belt(p).half_width(),
            Body::Planet(p) => p.radius * p.look.extents().0,
            Body::Belt(b) => b.belt.half_width(),
        }
    }
}

fn default_planet_radius() -> f32 {
    30.0
}

fn default_moon_radius() -> f32 {
    8.0
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlanetEntry {
    #[serde(default)]
    pub name: String,
    /// Radius (units).
    #[serde(default = "default_planet_radius")]
    pub radius: f32,
    /// Explicit position (units from the left edge), bypassing the spacing rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Orbital distance (any unit, e.g. AU), used by non-`even` spacing modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
    /// Write the name above the planet.
    #[serde(default)]
    pub label: bool,
    /// Write the name with a marker (the featured world of the map).
    #[serde(default)]
    pub highlight: bool,
    /// Editor flag: re-rolling the whole system keeps this body. Not drawn.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moons: Vec<MoonEntry>,
    #[serde(flatten)]
    pub look: PlanetParams,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Below,
    Above,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MoonEntry {
    #[serde(default)]
    pub name: String,
    /// Radius (units).
    #[serde(default = "default_moon_radius")]
    pub radius: f32,
    /// Center distance from the planet center, measured along the planet's
    /// orbital arc (units). Defaults to stacking moons `orbit.moon_spacing` apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
    #[serde(default)]
    pub side: Side,
    /// Write the name next to the moon.
    #[serde(default)]
    pub label: bool,
    #[serde(flatten)]
    pub look: PlanetParams,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BeltEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
    /// Editor flag: re-rolling the whole system keeps this belt. Not drawn.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(flatten)]
    pub belt: BeltParams,
}

fn is_false(v: &bool) -> bool {
    !v
}

/// `v > 0`, false for NaN.
fn positive(v: f32) -> bool {
    v > 0.0
}

impl SystemConfig {
    /// The config as drawn: with [`Adjust`] applied to every planet and moon,
    /// and the debris ring of a moon spread around its planet
    /// ([`ruin::debris_ring_for`]). Borrows when there is nothing to change.
    pub fn adjusted(&self) -> Cow<'_, SystemConfig> {
        let a = &self.adjust;
        let debris = self.bodies.iter().any(|b| matches!(b, Body::Planet(p) if ruin::debris_ring_for(p).is_some()));
        if a.is_identity() && !debris {
            return Cow::Borrowed(self);
        }
        let mut cfg = self.clone();
        cfg.adjust = Adjust::IDENTITY;
        for body in &mut cfg.bodies {
            if let Body::Planet(p) = body {
                if let Some(ring) = ruin::debris_ring_for(p) {
                    p.look.rings = Some(ring);
                    // Opened enough to be seen.
                    if p.look.inclination.abs() < 16.0 {
                        p.look.inclination = 16.0f32.copysign(p.look.inclination);
                    }
                }
                p.radius *= a.planet_size.max(0.01);
                a.apply(&mut p.look);
                for m in &mut p.moons {
                    m.radius *= a.moon_size.max(0.01);
                    a.apply(&mut m.look);
                }
            }
        }
        Cow::Owned(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        let max = MAX_DIMENSION;
        if !(16..=max).contains(&self.width) || !(16..=max).contains(&self.height) {
            bail!("width and height must be within 16..={max} pixels (WebP limit), got {}x{}", self.width, self.height);
        }
        if !(1..=4).contains(&self.supersample) {
            bail!("supersample must be within 1..=4, got {}", self.supersample);
        }
        if !positive(self.orbit.aspect) {
            bail!("orbit.aspect must be > 0");
        }
        if self.orbit.arcs.visible && !positive(self.orbit.arcs.spacing) {
            bail!("orbit.arcs.spacing must be > 0");
        }
        for (i, body) in self.bodies.iter().enumerate() {
            match body {
                Body::Planet(p) => {
                    if !positive(p.radius) {
                        bail!("bodies[{i}] '{}': radius must be > 0", p.name);
                    }
                    for (j, m) in p.moons.iter().enumerate() {
                        if !positive(m.radius) {
                            bail!("bodies[{i}].moons[{j}] '{}': radius must be > 0", m.name);
                        }
                    }
                }
                Body::Belt(b) => {
                    if !positive(b.belt.size_min) || b.belt.size_max < b.belt.size_min {
                        bail!("bodies[{i}] (belt): need 0 < size_min <= size_max");
                    }
                }
            }
        }
        Ok(())
    }

    /// Image width in units.
    pub fn width_units(&self) -> f32 {
        self.width as f32 / self.height as f32 * UNITS_PER_HEIGHT
    }

    /// The span bodies are laid out in (units): their visible edges stay
    /// inside it.
    pub fn placement_span(&self) -> (f32, f32) {
        let o = &self.orbit;
        let start = o.start.unwrap_or(self.sun.edge() + o.padding.max(0.0));
        let end = o.end.unwrap_or(self.width_units() - o.padding.max(0.0));
        (start, end.max(start))
    }

    /// Body centers along the orbit line (units), from the orbit settings.
    pub fn body_positions(&self) -> Vec<f32> {
        let (start, end) = self.placement_span();
        let o = &self.orbit;
        let evenness = o.evenness_for(self.bodies.len());
        let ends = Ends { share: o.ends.unwrap_or(0.0).clamp(0.0, 1.0), padding: o.padding.max(0.0) };
        body_positions(&self.bodies, o.spacing, start, end, o.clearance.max(0.0), evenness, ends)
    }
}

/// Room kept before the first body and after the last ([`body_positions`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    /// 0: none, the first and last bodies at the ends of the span; 1: each
    /// end as empty as an even gap between two bodies.
    pub share: f32,
    /// Empty space the span already leaves at each end (units), counted in.
    pub padding: f32,
}

impl Ends {
    pub const NONE: Ends = Ends { share: 0.0, padding: 0.0 };
}

/// Body centers along the orbit line (units). The first body's visible left
/// edge sits at `start` and the last body's right edge at `end`; the gaps in
/// between follow `spacing` but leave at least `clearance` of empty space
/// between neighbors. `evenness` (0..1) then moves the empty space beyond
/// that clearance toward equal shares. `ends` first keeps back room before
/// the first body and after the last, when an even gap would be emptier than
/// the padding already there: a system of two planets spreads them across
/// the span, a crowded one is unchanged. Bodies with an explicit `x` keep it.
pub fn body_positions(
    bodies: &[Body],
    spacing: Spacing,
    start: f32,
    end: f32,
    clearance: f32,
    evenness: f32,
    ends: Ends,
) -> Vec<f32> {
    let n = bodies.len();
    if n == 0 {
        return Vec::new();
    }
    let half: Vec<f32> = bodies.iter().map(Body::half_width).collect();
    let coord: Vec<f32> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let d = b.distance().unwrap_or((i + 1) as f32).max(1e-6);
            match spacing {
                Spacing::Even => i as f32,
                Spacing::Linear => d,
                Spacing::Sqrt => d.sqrt(),
                Spacing::Log => d.ln(),
            }
        })
        .collect();
    let mut xs = vec![start + half[0]; n];
    if n == 1 {
        xs[0] = (start + end) * 0.5;
    } else {
        let mut span = ((end - half[n - 1]) - (start + half[0])).max(0.0);
        let want: Vec<f32> = coord.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
        let need: Vec<f32> = half.windows(2).map(|h| h[0] + h[1] + clearance).collect();
        // The free space is shared out as n - 1 gaps (`s` each beyond the
        // clearance) and two ends of room `r`, where an end's empty space
        // (padding + r) is `share` of a gap's (clearance + s):
        // free = (n - 1) s + 2 r and r = share (s + clearance) - padding.
        let free = span - need.iter().sum::<f32>();
        let (e, p, gaps_n) = (ends.share, ends.padding, (n - 1) as f32);
        if e > 0.0 && free > 0.0 && e * (free / gaps_n + clearance) > p {
            let s = (free - 2.0 * e * clearance + 2.0 * p) / (gaps_n + 2.0 * e);
            let room = (e * (s + clearance) - p).clamp(0.0, free * 0.5);
            xs[0] += room;
            span -= 2.0 * room;
        }
        let mut gaps = fit_gaps(&want, &need, span);
        let free = span - need.iter().sum::<f32>();
        if evenness > 0.0 && free > 0.0 && spacing != Spacing::Even {
            let even = free / gaps.len() as f32;
            for (g, m) in gaps.iter_mut().zip(&need) {
                *g = m + lerp(*g - m, even, evenness.min(1.0));
            }
        }
        for (i, gap) in gaps.into_iter().enumerate() {
            xs[i + 1] = xs[i] + gap;
        }
    }
    for (x, b) in xs.iter_mut().zip(bodies) {
        if let Some(v) = b.x() {
            *x = v;
        }
    }
    xs
}

/// Gaps proportional to `want`, each at least `need`, summing to `span`.
/// When even the minimums do not fit, they are shrunk proportionally.
fn fit_gaps(want: &[f32], need: &[f32], span: f32) -> Vec<f32> {
    let total_need: f32 = need.iter().sum();
    if total_need >= span {
        let k = if total_need > 0.0 { span / total_need } else { 0.0 };
        return need.iter().map(|m| m * k).collect();
    }
    let total_want: f32 = want.iter().sum();
    if total_want <= 0.0 {
        let extra = (span - total_need) / need.len() as f32;
        return need.iter().map(|m| m + extra).collect();
    }
    // sum(max(need, s * want)) grows with s: bisect for the scale that fills
    // the span. At s = span / total_want the sum is already >= span.
    let sum = |s: f32| want.iter().zip(need).map(|(&w, &m)| (s * w).max(m)).sum::<f32>();
    let (mut lo, mut hi) = (0.0f32, span / total_want);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if sum(mid) < span {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    want.iter().zip(need).map(|(&w, &m)| (hi * w).max(m)).collect()
}

/// Where each moon sits on its planet's orbital arc: signed arc length from
/// the planet (units, positive = below the orbit line).
pub(crate) fn moon_offsets(p: &PlanetEntry, spacing: f32) -> Vec<f32> {
    let mut edge_below = p.radius;
    let mut edge_above = p.radius;
    p.moons
        .iter()
        .map(|m| {
            // A moon spread into a ring is around its planet: it takes no place.
            if m.look.ruin == Ruin::Spread {
                return 0.0;
            }
            let edge = match m.side {
                Side::Below => &mut edge_below,
                Side::Above => &mut edge_above,
            };
            let d = m.distance.unwrap_or(*edge + spacing + m.radius);
            *edge = d + m.radius;
            match m.side {
                Side::Below => d,
                Side::Above => -d,
            }
        })
        .collect()
}

/// Spacing of the points that trace arcs (units).
const ARC_STEP: f32 = 3.0;

/// Resolved geometry, in units (of an already [adjusted](SystemConfig::adjusted) config).
pub(crate) struct Layout {
    /// Pixels per unit at the config's output size.
    pub(crate) units: f32,
    /// Image width in units.
    pub(crate) width: f32,
    pub(crate) line_y: f32,
    pub(crate) sun_x: f32,
    pub(crate) sun_y: f32,
    pub(crate) sun_edge: f32,
    pub(crate) aspect: f32,
    pub(crate) xs: Vec<f32>,
    /// Per body, each moon's signed arc length along the body's orbit.
    pub(crate) moons: Vec<Vec<f32>>,
}

impl Layout {
    pub(crate) fn new(cfg: &SystemConfig) -> Self {
        let units = cfg.height as f32 / UNITS_PER_HEIGHT;
        let line_y = cfg.orbit.y.unwrap_or(UNITS_PER_HEIGHT / 2.0);
        Self {
            units,
            width: cfg.width_units(),
            line_y,
            sun_x: cfg.sun.x,
            sun_y: cfg.sun.y.unwrap_or(line_y),
            sun_edge: cfg.sun.edge(),
            aspect: cfg.orbit.aspect,
            xs: cfg.body_positions(),
            moons: cfg
                .bodies
                .iter()
                .map(|b| match b {
                    Body::Planet(p) => moon_offsets(p, cfg.orbit.moon_spacing),
                    Body::Belt(_) => Vec::new(),
                })
                .collect(),
        }
    }

    /// The orbit around the star through `x` on the orbit line.
    pub(crate) fn orbit(&self, x: f32) -> OrbitArc {
        OrbitArc {
            x,
            y: self.line_y,
            radius: x - self.sun_x,
            aspect: self.aspect,
        }
    }

    /// Center of the moon `s` along the orbit of body `i`.
    pub(crate) fn moon_center(&self, i: usize, s: f32) -> (f32, f32) {
        self.orbit(self.xs[i]).point(s, 0.0)
    }
}

/// A system render plus diagnostics.
pub struct RenderOutput {
    pub canvas: Canvas,
    pub timings: Vec<(&'static str, Duration)>,
    pub warnings: Vec<String>,
}

/// Wall-clock laps. WebAssembly has no clock in `std`: there, no laps.
struct Stopwatch {
    last: Option<Instant>,
    laps: Vec<(&'static str, Duration)>,
}

fn clock() -> Option<Instant> {
    if cfg!(target_arch = "wasm32") { None } else { Some(Instant::now()) }
}

impl Stopwatch {
    fn new() -> Self {
        Self {
            last: clock(),
            laps: Vec::new(),
        }
    }

    fn lap(&mut self, name: &'static str) {
        if let (Some(last), Some(now)) = (self.last, clock()) {
            self.laps.push((name, now - last));
            self.last = Some(now);
        }
    }
}

/// Where the font for titles and labels comes from.
#[derive(Clone, Copy, Debug)]
pub enum FontSource<'a> {
    /// `text.font` (a relative path is resolved from the directory given),
    /// else a system font.
    Files(Option<&'a Path>),
    /// The bytes of a .ttf/.otf file (`text.font` is ignored).
    Bytes(&'a [u8]),
}

/// One planet or moon of a system image: what to render and where, in pixels.
#[derive(Clone, Debug)]
pub struct BodyJob {
    pub look: PlanetParams,
    /// Body radius and center (pixels).
    pub radius: f32,
    pub x: f32,
    pub y: f32,
    pub supersample: usize,
}

impl BodyJob {
    pub fn render(&self, lighting: &Lighting) -> RenderedBody {
        planet::render_planet(&self.look, self.radius, lighting, self.supersample)
    }
}

/// Small bodies need more supersampling to stay smooth.
pub fn supersample_for(base: u32, radius_px: f32) -> usize {
    let base = base.max(1) as usize;
    if radius_px < 16.0 {
        base.max(4)
    } else if radius_px < 48.0 {
        base.max(3)
    } else {
        base
    }
}

/// The planets and moons of a system image, each planet before its moons:
/// the jobs [`finish_system`] expects sprites for.
pub fn body_jobs(cfg: &SystemConfig) -> Vec<BodyJob> {
    let cfg = cfg.adjusted();
    jobs_at(&cfg, &Layout::new(&cfg))
}

fn jobs_at(cfg: &SystemConfig, layout: &Layout) -> Vec<BodyJob> {
    let u = layout.units;
    let job = |look: &PlanetParams, radius: f32, (x, y): (f32, f32)| {
        let r = radius * u;
        BodyJob {
            look: look.clone(),
            radius: r,
            x: x * u,
            y: y * u,
            supersample: supersample_for(cfg.supersample, r),
        }
    };
    let mut jobs = Vec::new();
    for (i, body) in cfg.bodies.iter().enumerate() {
        if let Body::Planet(p) = body {
            jobs.push(job(&p.look, p.radius, (layout.xs[i], layout.line_y)));
            for (m, &s) in p.moons.iter().zip(&layout.moons[i]) {
                jobs.push(job(&m.look, m.radius, layout.moon_center(i, s)));
            }
        }
    }
    jobs
}

/// Renders a system. `base_dir` resolves a relative `text.font` path.
pub fn render_system(cfg: &SystemConfig, base_dir: Option<&Path>) -> Result<RenderOutput> {
    render_system_with(cfg, FontSource::Files(base_dir))
}

/// Renders a system, taking titles and labels from `font`.
pub fn render_system_with(cfg: &SystemConfig, font: FontSource) -> Result<RenderOutput> {
    cfg.validate()?;
    let cfg = &*cfg.adjusted();
    let mut sw = Stopwatch::new();
    let layout = Layout::new(cfg);
    let jobs = jobs_at(cfg, &layout);
    // What lies under the bodies does not depend on them: render it meanwhile.
    let (sprites, mut canvas) = join(
        || jobs.par_iter().map(|j| j.render(&cfg.lighting).sprite).collect::<Vec<Sprite>>(),
        || under_at(cfg, &layout),
    );
    sw.lap("background, orbits, belts + bodies");
    let warnings = finish_at(cfg, &layout, &mut canvas, &jobs, &sprites, font)?;
    sw.lap("composite + text");
    Ok(RenderOutput {
        canvas,
        timings: sw.laps,
        warnings,
    })
}

/// Everything under the cartography, at `width` x `height` pixels: the
/// background color, the light band, nebulas, stars and the star (or two).
/// Smaller sizes give previews (lengths scale with the height).
pub fn render_backdrop(cfg: &SystemConfig, width: usize, height: usize) -> Canvas {
    let u = height as f32 / UNITS_PER_HEIGHT;
    let line_y = cfg.orbit.y.unwrap_or(UNITS_PER_HEIGHT / 2.0);
    let mut canvas = Canvas::new(width, height, cfg.background.color);
    render_band(&mut canvas, &cfg.background.band, line_y * u, u);
    for neb in &cfg.background.nebulas {
        nebula::render(&mut canvas, neb, u);
    }
    starfield::render(&mut canvas, &cfg.background.stars, u);
    for star in std::iter::once(&cfg.sun).chain(&cfg.companion) {
        sun::render(&mut canvas, star, star.x * u, star.y.unwrap_or(line_y) * u, u);
    }
    canvas
}

/// Everything under the bodies of a system image, at its size: the
/// [backdrop](render_backdrop), the cartography and the belts. It does not
/// depend on the bodies: render it while they render, then [`finish_system`].
pub fn render_under(cfg: &SystemConfig) -> Canvas {
    let cfg = &*cfg.adjusted();
    under_at(cfg, &Layout::new(cfg))
}

fn under_at(cfg: &SystemConfig, layout: &Layout) -> Canvas {
    let mut canvas = chart_at(cfg, layout);
    draw_belts_at(cfg, layout, &mut canvas, |_, belt, lib_px| asteroid::belt_library(belt, lib_px, &cfg.lighting));
    canvas
}

/// The [backdrop](render_backdrop) and the cartography: what lies under the
/// belts and bodies. The belts go over it with [`draw_belts`].
pub fn render_chart(cfg: &SystemConfig) -> Canvas {
    let cfg = &*cfg.adjusted();
    chart_at(cfg, &Layout::new(cfg))
}

fn chart_at(cfg: &SystemConfig, layout: &Layout) -> Canvas {
    let mut canvas = render_backdrop(cfg, cfg.width as usize, cfg.height as usize);
    draw_cartography(&mut canvas, cfg, layout, &cartography(cfg, layout));
    canvas
}

/// A belt of a system image (asteroids, or a world spread along its orbit).
struct BeltAt<'a> {
    belt: Cow<'a, BeltParams>,
    orbit: OrbitArc,
}

/// The belts of a system image, in drawing order.
fn belts_at<'a>(cfg: &'a SystemConfig, layout: &Layout) -> Vec<BeltAt<'a>> {
    cfg.bodies
        .iter()
        .enumerate()
        .filter_map(|(i, body)| {
            let belt = match body {
                Body::Belt(b) => Cow::Borrowed(&b.belt),
                // A world spread along its orbit.
                Body::Planet(p) if p.look.ruin == Ruin::Spread => Cow::Owned(ruin::debris_belt(p)),
                Body::Planet(_) => return None,
            };
            Some(BeltAt { belt, orbit: layout.orbit(layout.xs[i]) })
        })
        .collect()
}

/// Draws the belts, each from the rock library `library(belt index, belt,
/// rock size in pixels)` gives.
fn draw_belts_at(
    cfg: &SystemConfig,
    layout: &Layout,
    canvas: &mut Canvas,
    mut library: impl FnMut(usize, &BeltParams, f32) -> Vec<Sprite>,
) {
    for (i, b) in belts_at(cfg, layout).iter().enumerate() {
        if b.belt.count == 0 {
            continue;
        }
        let lib = library(i, &b.belt, asteroid::library_px(&b.belt, layout.units));
        asteroid::draw_belt(canvas, &b.belt, &b.orbit, layout.units, &lib);
    }
}

/// How many rock shapes each belt of a system image is drawn from, in
/// drawing order (0: none drawn): the rocks [`render_rock`] renders.
pub fn rock_counts(cfg: &SystemConfig) -> Vec<usize> {
    let cfg = &*cfg.adjusted();
    belts_at(cfg, &Layout::new(cfg))
        .iter()
        .map(|b| if b.belt.count == 0 { 0 } else { b.belt.variants.max(1) })
        .collect()
}

/// Rock shape `variant` of belt `belt` of a system image (see
/// [`rock_counts`]): the belts' rocks can be rendered apart, like the bodies.
pub fn render_rock(cfg: &SystemConfig, belt: usize, variant: usize) -> Option<Sprite> {
    let cfg = &*cfg.adjusted();
    let layout = Layout::new(cfg);
    let b = belts_at(cfg, &layout).into_iter().nth(belt)?;
    (b.belt.count > 0 && variant < b.belt.variants.max(1))
        .then(|| asteroid::belt_variant(&b.belt, asteroid::library_px(&b.belt, layout.units), &cfg.lighting, variant))
}

/// Draws the belts over [`render_chart`], from the rocks rendered apart
/// (`rocks[belt][variant]`, see [`render_rock`]); those missing are rendered
/// here.
pub fn draw_belts(cfg: &SystemConfig, canvas: &mut Canvas, mut rocks: Vec<Vec<Option<Sprite>>>) {
    let cfg = &*cfg.adjusted();
    draw_belts_at(cfg, &Layout::new(cfg), canvas, |i, belt, lib_px| {
        let mut given = rocks.get_mut(i).map(std::mem::take).unwrap_or_default();
        (0..belt.variants.max(1))
            .map(|v| {
                given
                    .get_mut(v)
                    .and_then(Option::take)
                    .unwrap_or_else(|| asteroid::belt_variant(belt, lib_px, &cfg.lighting, v))
            })
            .collect()
    });
}

/// Completes a system image over what [lies under its bodies](render_under):
/// composites `sprites` (one per [`body_jobs`] entry, in order) and writes
/// the text. Returns the warnings.
pub fn finish_system(cfg: &SystemConfig, canvas: &mut Canvas, sprites: &[Sprite], font: FontSource) -> Result<Vec<String>> {
    let cfg = &*cfg.adjusted();
    let layout = Layout::new(cfg);
    let jobs = jobs_at(cfg, &layout);
    if sprites.len() != jobs.len() {
        bail!("expected {} body sprites, got {}", jobs.len(), sprites.len());
    }
    finish_at(cfg, &layout, canvas, &jobs, sprites, font)
}

fn finish_at(
    cfg: &SystemConfig,
    layout: &Layout,
    canvas: &mut Canvas,
    jobs: &[BodyJob],
    sprites: &[Sprite],
    font: FontSource,
) -> Result<Vec<String>> {
    let mut warnings = placement_warnings_at(cfg, &layout.xs);
    warnings.extend(crowding_warning(cfg, &layout.xs));
    for (job, sprite) in jobs.iter().zip(sprites) {
        canvas.composite_centered(sprite, job.x, job.y);
    }
    if wants_text(cfg) {
        let text = match font {
            FontSource::Files(dir) => {
                let path = cfg.text.font.as_ref().map(|f| resolve(dir, f));
                TextRenderer::load(path.as_deref())?
            }
            FontSource::Bytes(bytes) => Some(TextRenderer::from_bytes(bytes.to_vec())?),
        };
        match text {
            Some(mut text) => draw_text(canvas, cfg, layout, &mut text),
            None => warnings.push("no usable font found, text skipped (set text.font to a .ttf/.otf file)".into()),
        }
    }
    Ok(warnings)
}

/// Whether the config writes anything on the image.
pub fn wants_text(cfg: &SystemConfig) -> bool {
    !cfg.title.is_empty()
        || !cfg.subtitle.is_empty()
        || cfg.bodies.iter().any(|b| match b {
            Body::Planet(p) => p.label || p.highlight || p.moons.iter().any(|m| m.label),
            Body::Belt(_) => false,
        })
}

fn resolve(base_dir: Option<&Path>, file: &str) -> PathBuf {
    let p = PathBuf::from(file);
    match base_dir {
        Some(dir) if p.is_relative() => dir.join(p),
        _ => p,
    }
}

fn body_label(i: usize, p: &PlanetEntry) -> String {
    if p.name.is_empty() {
        format!("bodies[{i}]")
    } else {
        format!("'{}'", p.name)
    }
}

/// Violations of the placement rule (see
/// [`PlanetKind::temperature_range`](crate::presets::PlanetKind::temperature_range)):
/// a planet orbiting outside another whose whole temperature range is colder.
pub fn placement_warnings(cfg: &SystemConfig) -> Vec<String> {
    placement_warnings_at(cfg, &Layout::new(cfg).xs)
}

pub(crate) fn placement_warnings_at(cfg: &SystemConfig, xs: &[f32]) -> Vec<String> {
    let mut planets: Vec<(f32, usize, &PlanetEntry)> = cfg
        .bodies
        .iter()
        .enumerate()
        .zip(xs)
        .filter_map(|((i, b), &x)| match b {
            Body::Planet(p) => Some((x, i, p)),
            Body::Belt(_) => None,
        })
        .collect();
    planets.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    for (j, &(_, oi, outer)) in planets.iter().enumerate() {
        let (outer_lo, _) = outer.look.kind.temperature_range();
        for &(_, ii, inner) in &planets[..j] {
            let (_, inner_hi) = inner.look.kind.temperature_range();
            if inner_hi < outer_lo {
                out.push(format!(
                    "{} ({}, at least {outer_lo} K) orbits outside {} ({}, at most {inner_hi} K): \
                     hot worlds belong near the star, cold ones far out",
                    body_label(oi, outer),
                    outer.look.kind,
                    body_label(ii, inner),
                    inner.look.kind,
                ));
            }
        }
    }
    out
}

/// Reports bodies that had to overlap because the span is too small.
pub(crate) fn crowding_warning(cfg: &SystemConfig, xs: &[f32]) -> Option<String> {
    let crowded = cfg
        .bodies
        .windows(2)
        .zip(xs.windows(2))
        .any(|(b, x)| x[1] - x[0] < b[0].half_width() + b[1].half_width() - 0.5);
    crowded.then(|| {
        "bodies overlap on the orbit line: reduce radii, orbit.padding or orbit.clearance, or widen the image".into()
    })
}

/// Removes `[g0, g1]` from `[a, b]`.
fn subtract((a, b): (f32, f32), (g0, g1): (f32, f32)) -> Vec<(f32, f32)> {
    if g1 <= a || g0 >= b {
        return vec![(a, b)];
    }
    let mut out = Vec::with_capacity(2);
    if g0 > a {
        out.push((a, g0));
    }
    if g1 < b {
        out.push((g1, b));
    }
    out
}

/// The cartography as vector data, in units: what system images draw, and
/// what an editor can draw itself at any zoom.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Cartography {
    /// Dashes of the orbit line, `[x0, x1]` along the line.
    pub dashes: Vec<[f32; 2]>,
    /// Moon lines: polylines along each planet's orbital arc.
    pub moon_lines: Vec<Vec<[f32; 2]>>,
    /// Orbital arc dots: `[x, y, opacity]`.
    pub dots: Vec<[f32; 3]>,
}

/// Lines and dots of the map (none when `orbit.visible` is off). `layout.units`
/// sets the pixel thresholds: dashes at least a pixel long, no slivers.
pub(crate) fn cartography(cfg: &SystemConfig, layout: &Layout) -> Cartography {
    if !cfg.orbit.visible {
        return Cartography::default();
    }
    Cartography {
        dashes: orbit_dashes(cfg, layout),
        moon_lines: moon_lines(cfg, layout),
        dots: arc_dots(cfg, layout),
    }
}

fn draw_cartography(canvas: &mut Canvas, cfg: &SystemConfig, layout: &Layout, carto: &Cartography) {
    let o = &cfg.orbit;
    let a = &o.arcs;
    let u = layout.units;
    let dot_r = (a.dot * 0.5 * u).max(0.5);
    for &[x, y, alpha] in &carto.dots {
        canvas.disc(x * u, y * u, dot_r, a.color, alpha);
    }
    let y = layout.line_y * u;
    let width = (o.width * u).max(0.6);
    for &[x0, x1] in &carto.dashes {
        canvas.line(x0 * u, y, x1 * u, y, width, o.color, o.opacity);
    }
    let width = (o.moon_line_width * u).max(0.6);
    for line in &carto.moon_lines {
        let pts: Vec<(f32, f32)> = line.iter().map(|&[x, y]| (x * u, y * u)).collect();
        canvas.polyline(&pts, width, o.color, o.opacity);
    }
}

/// Dashes of the orbit line, interrupted `margin` before each planet.
fn orbit_dashes(cfg: &SystemConfig, layout: &Layout) -> Vec<[f32; 2]> {
    let o = &cfg.orbit;
    let px = 1.0 / layout.units; // one pixel, in units
    let gaps: Vec<(f32, f32)> = cfg
        .bodies
        .iter()
        .zip(&layout.xs)
        .filter_map(|(b, &x)| match b {
            Body::Planet(p) => {
                let half = p.radius * p.look.extents().0 + o.margin;
                Some((x - half, x + half))
            }
            Body::Belt(_) => None,
        })
        .collect();
    let start = (layout.sun_edge + o.margin).max(0.0);
    let end = layout.width;
    let dash = o.dash.max(px);
    let period = dash + o.gap.max(0.0);
    let mut out = Vec::new();
    let mut s = start;
    while s < end {
        let mut pieces = vec![(s, (s + dash).min(end))];
        for &g in &gaps {
            pieces = pieces.into_iter().flat_map(|p| subtract(p, g)).collect();
        }
        out.extend(pieces.into_iter().filter(|(a, b)| b - a > 0.5 * px).map(|(a, b)| [a, b]));
        s += period;
    }
    out
}

/// Moon lines follow the planet's orbital arc from the planet to each moon,
/// leaving the same `margin` of empty space around every body as the dashed
/// orbit line does.
fn moon_lines(cfg: &SystemConfig, layout: &Layout) -> Vec<Vec<[f32; 2]>> {
    let o = &cfg.orbit;
    let margin = o.margin.max(0.0);
    let mut out = Vec::new();
    for (i, body) in cfg.bodies.iter().enumerate() {
        let Body::Planet(p) = body else {
            continue;
        };
        let orbit = layout.orbit(layout.xs[i]);
        for side in [Side::Below, Side::Above] {
            let sign = if side == Side::Below { 1.0 } else { -1.0 };
            let mut chain: Vec<(f32, f32)> = p
                .moons
                .iter()
                .zip(&layout.moons[i])
                .filter(|(m, _)| m.side == side && m.look.ruin != Ruin::Spread)
                .map(|(m, &s)| (s, m.radius * m.look.extents().1))
                .collect();
            chain.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
            let mut from = sign * (p.radius * p.look.extents().1 + margin);
            for (s, r) in chain {
                let to = s - sign * (r + margin);
                if (to - from) * sign > 0.0 {
                    out.push(orbit.polyline(from, to, ARC_STEP).into_iter().map(|(x, y)| [x, y]).collect());
                }
                from = s + sign * (r + margin);
            }
        }
    }
    out
}

/// An area the orbital arcs keep clear of (units).
enum Keepout {
    Ellipse { x: f32, y: f32, rx: f32, ry: f32 },
    /// A segment widened by `r` (a piece of a moon line).
    Capsule { a: (f32, f32), b: (f32, f32), r: f32 },
}

impl Keepout {
    fn contains(&self, px: f32, py: f32) -> bool {
        match *self {
            Keepout::Ellipse { x, y, rx, ry } => {
                let (dx, dy) = ((px - x) / rx, (py - y) / ry);
                dx * dx + dy * dy < 1.0
            }
            Keepout::Capsule { a, b, r } => {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 {
                    (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (px - a.0 - t * dx).hypot(py - a.1 - t * dy) < r
            }
        }
    }
}

/// The star, every planet and moon (plus `margin`), and the moon lines.
fn keepouts(cfg: &SystemConfig, layout: &Layout) -> Vec<Keepout> {
    let m = cfg.orbit.margin.max(0.0);
    let sun_r = cfg.sun.reach() + m;
    let mut out = vec![Keepout::Ellipse {
        x: layout.sun_x,
        y: layout.sun_y,
        rx: sun_r,
        ry: sun_r,
    }];
    for (i, body) in cfg.bodies.iter().enumerate() {
        let Body::Planet(p) = body else {
            continue;
        };
        let x = layout.xs[i];
        let (ex, ey) = p.look.extents();
        out.push(Keepout::Ellipse {
            x,
            y: layout.line_y,
            rx: p.radius * ex + m,
            ry: p.radius * ey + m,
        });
        let (mut s0, mut s1) = (0.0f32, 0.0f32);
        for (moon, &s) in p.moons.iter().zip(&layout.moons[i]) {
            if moon.look.ruin == Ruin::Spread {
                continue;
            }
            let (ex, ey) = moon.look.extents();
            let r = moon.radius * ex.max(ey) + m;
            let (mx, my) = layout.moon_center(i, s);
            out.push(Keepout::Ellipse { x: mx, y: my, rx: r, ry: r });
            s0 = s0.min(s);
            s1 = s1.max(s);
        }
        if s1 > s0 {
            let r = m * 0.5 + cfg.orbit.moon_line_width;
            let pts = layout.orbit(x).polyline(s0, s1, ARC_STEP);
            out.extend(pts.windows(2).map(|w| Keepout::Capsule { a: w[0], b: w[1], r }));
        }
    }
    out
}

/// Dotted arcs of each planet's orbit, brightest at the planet and fading out
/// along the orbit. They stop short of every body and moon line.
fn arc_dots(cfg: &SystemConfig, layout: &Layout) -> Vec<[f32; 3]> {
    let a = &cfg.orbit.arcs;
    let mut out = Vec::new();
    if !a.visible || a.opacity <= 0.0 || a.length <= 0.0 || a.spacing <= 0.0 {
        return out;
    }
    let keepouts = keepouts(cfg, layout);
    let (w, h) = (layout.width, UNITS_PER_HEIGHT);
    let steps = (a.length / a.spacing).ceil() as usize;
    for (i, body) in cfg.bodies.iter().enumerate() {
        if !matches!(body, Body::Planet(_)) {
            continue;
        }
        let orbit = layout.orbit(layout.xs[i]);
        for k in 1..steps {
            let s = k as f32 * a.spacing;
            let fade = 1.0 - s / a.length;
            let alpha = a.opacity * fade * fade;
            for s in [s, -s] {
                let (x, y) = orbit.point(s, 0.0);
                if x < -a.dot || y < -a.dot || x > w + a.dot || y > h + a.dot {
                    continue;
                }
                if keepouts.iter().any(|k| k.contains(x, y)) {
                    continue;
                }
                out.push([x, y, alpha]);
            }
        }
    }
    out
}

/// Outline of the highlight marker: a straight top edge from `cx - hw` to
/// `cx + hw` at `top`, and a concave lower edge `h·(1 - |x|/hw)³` that tapers
/// the wings and meets in a sharp point at the center.
fn marker_shape(cx: f32, top: f32, hw: f32, h: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 32;
    let mut pts = Vec::with_capacity(STEPS + 2);
    pts.push((cx - hw, top));
    pts.push((cx + hw, top));
    for i in 0..=STEPS {
        let s = 1.0 - 2.0 * i as f32 / STEPS as f32; // 1 -> -1, right to left
        let depth = h * (1.0 - s.abs()).powi(3);
        pts.push((cx + s * hw, top + depth));
    }
    pts
}

fn draw_text(canvas: &mut Canvas, cfg: &SystemConfig, layout: &Layout, text: &mut TextRenderer) {
    let t = &cfg.text;
    let u = layout.units;
    if !cfg.title.is_empty() {
        text.set_weight(t.title_weight);
        text.draw(canvas, &cfg.title, t.title_x * u, t.title_y * u, t.title_size * u, t.tracking, t.color);
    }
    if !cfg.subtitle.is_empty() {
        text.set_weight(t.title_weight);
        let title_w = text.measure(&cfg.title, t.title_size * u, t.tracking);
        text.set_weight(t.subtitle_weight);
        let sub_w = text.measure(&cfg.subtitle, t.subtitle_size * u, t.tracking);
        let x = match t.subtitle_align {
            Align::Left => t.title_x * u,
            Align::Right => (t.title_x * u + title_w - sub_w).max(0.0),
        };
        let baseline = (t.title_y + t.subtitle_gap) * u;
        text.draw(canvas, &cfg.subtitle, x, baseline, t.subtitle_size * u, t.tracking, t.color);
    }

    text.set_weight(t.label_weight);
    let size = t.label_size * u;
    for (i, body) in cfg.bodies.iter().enumerate() {
        let Body::Planet(p) = body else {
            continue;
        };
        let x = layout.xs[i] * u;
        if p.label || p.highlight {
            let top = (layout.line_y - p.radius * p.look.extents().1) * u;
            let mut baseline = top - 14.0 * u;
            if p.highlight {
                let h = t.marker_height * u;
                let marker_top = top - (22.0 + t.marker_height) * u;
                canvas.fill_polygon(&marker_shape(x, marker_top, t.marker_width * 0.5 * u, h), t.marker_color, 1.0);
                baseline = marker_top - 12.0 * u;
            }
            if !p.name.is_empty() {
                let w = text.measure(&p.name, size, t.tracking);
                text.draw(canvas, &p.name, x - w * 0.5, baseline, size, t.tracking, t.color);
            }
        }
        for (m, &s) in p.moons.iter().zip(&layout.moons[i]) {
            if m.label && !m.name.is_empty() && m.look.ruin != Ruin::Spread {
                let (mx, my) = layout.moon_center(i, s);
                let lx = (mx + m.radius + 10.0) * u;
                text.draw(canvas, &m.name, lx, my * u + size * 0.28, size * 0.75, t.tracking, t.color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{self, PlanetKind};

    fn planet_of(kind: PlanetKind, radius: f32) -> Body {
        Body::Planet(PlanetEntry {
            name: String::new(),
            radius,
            x: None,
            distance: None,
            label: false,
            highlight: false,
            locked: false,
            moons: Vec::new(),
            look: presets::planet(kind),
        })
    }

    fn planet(radius: f32) -> Body {
        planet_of(PlanetKind::Barren, radius)
    }

    fn gaps(xs: &[f32]) -> Vec<f32> {
        xs.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn rocks_rendered_apart_draw_the_same_belts() {
        let mut cfg = (0..200u64)
            .map(crate::random::random_system)
            .find(|c| c.bodies.iter().any(|b| matches!(b, Body::Belt(e) if e.belt.count > 0)))
            .expect("a random system with a belt");
        cfg.width = 240;
        cfg.height = 166;
        for b in &mut cfg.bodies {
            if let Body::Belt(e) = b {
                e.belt.variants = 3; // few shapes: quick
            }
        }
        let whole = render_under(&cfg);
        let counts = rock_counts(&cfg);
        assert!(counts.contains(&3), "{counts:?}");
        // Rock 1 of each belt left out: draw_belts renders it.
        let rocks = counts
            .iter()
            .enumerate()
            .map(|(b, &n)| (0..n).map(|v| (v != 1).then(|| render_rock(&cfg, b, v).unwrap())).collect())
            .collect();
        let mut canvas = render_chart(&cfg);
        draw_belts(&cfg, &mut canvas, rocks);
        assert!(whole.pixels == canvas.pixels, "the belts differ");
        assert!(render_rock(&cfg, counts.len(), 0).is_none());
    }

    #[test]
    fn bodies_fill_the_padded_span() {
        let bodies: Vec<Body> = (0..6).map(|i| planet(10.0 + 5.0 * i as f32)).collect();
        let xs = body_positions(&bodies, Spacing::Even, 300.0, 1300.0, 40.0, 0.0, Ends::NONE);
        assert!((xs[0] - bodies[0].half_width() - 300.0).abs() < 1e-2);
        assert!((xs[5] + bodies[5].half_width() - 1300.0).abs() < 1e-2);
    }

    #[test]
    fn ends_keep_few_bodies_off_the_edges() {
        let mut bodies = vec![planet(20.0), planet(30.0)];
        for (b, d) in bodies.iter_mut().zip([0.4, 9.0]) {
            if let Body::Planet(p) = b {
                p.distance = Some(d);
            }
        }
        let (w0, w1) = (bodies[0].half_width(), bodies[1].half_width());
        // Unset: the two planets at the ends of the span, one wide gap.
        let xs = body_positions(&bodies, Spacing::Log, 0.0, 1200.0, 40.0, 0.0, Ends::NONE);
        assert!((xs[0] - w0).abs() < 1e-2 && (xs[1] + w1 - 1200.0).abs() < 1e-2, "{xs:?}");
        // Balanced: as much empty space before, between and after, counting
        // the padding already left at the ends.
        let pad = 100.0;
        let balanced = Ends { share: 1.0, padding: pad };
        let xs = body_positions(&bodies, Spacing::Log, 0.0, 1200.0, 40.0, 0.0, balanced);
        let before = pad + xs[0] - w0;
        let between = (xs[1] - w1) - (xs[0] + w0);
        let after = pad + 1200.0 - (xs[1] + w1);
        assert!((before - between).abs() < 1.0 && (after - between).abs() < 1.0, "{before} {between} {after}");
        // Crowded: the gaps are already narrower than the padding, nothing moves.
        let many: Vec<Body> = (0..10).map(|_| planet(30.0)).collect();
        let tight = |ends| body_positions(&many, Spacing::Even, 0.0, 1200.0, 40.0, 0.0, ends);
        assert_eq!(tight(balanced), tight(Ends::NONE));
        // One body stays centered.
        let one = body_positions(&bodies[..1], Spacing::Log, 0.0, 1200.0, 40.0, 0.0, balanced);
        assert!((one[0] - 600.0).abs() < 1e-2);
    }

    #[test]
    fn even_spacing_has_equal_gaps() {
        let bodies: Vec<Body> = (0..5).map(|_| planet(20.0)).collect();
        let g = gaps(&body_positions(&bodies, Spacing::Even, 0.0, 1000.0, 10.0, 0.5, Ends::NONE));
        assert!(g.iter().all(|x| (x - g[0]).abs() < 1e-2), "{g:?}");
    }

    #[test]
    fn evenness_evens_out_but_never_fully_by_default() {
        let mut bodies: Vec<Body> = (0..8).map(|_| planet(15.0)).collect();
        for (b, d) in bodies.iter_mut().zip([0.3, 0.33, 0.7, 1.0, 1.1, 3.0, 9.0, 10.0]) {
            if let Body::Planet(p) = b {
                p.distance = Some(d);
            }
        }
        let spread = |g: &[f32]| {
            let max = g.iter().copied().fold(0.0, f32::max);
            let min = g.iter().copied().fold(f32::INFINITY, f32::min);
            max / min
        };
        let auto = OrbitStyle::default().evenness_for(bodies.len());
        assert!(auto > 0.3 && auto < 1.0, "{auto}");
        let raw = gaps(&body_positions(&bodies, Spacing::Log, 0.0, 1200.0, 30.0, 0.0, Ends::NONE));
        let even = gaps(&body_positions(&bodies, Spacing::Log, 0.0, 1200.0, 30.0, auto, Ends::NONE));
        assert!(spread(&even) < spread(&raw), "{raw:?} vs {even:?}");
        assert!(spread(&even) > 1.2, "still uneven: {even:?}");
        // Same span, every gap keeps its clearance.
        assert!((raw.iter().sum::<f32>() - even.iter().sum::<f32>()).abs() < 1e-2);
        assert!(even.iter().all(|&g| g >= 60.0 - 1e-2), "{even:?}");
        // Few bodies follow their orbits.
        assert_eq!(OrbitStyle::default().evenness_for(3), 0.0);
    }

    #[test]
    fn distances_make_uneven_gaps_but_keep_clearance() {
        let mut bodies: Vec<Body> = (0..4).map(|_| planet(20.0)).collect();
        for (b, d) in bodies.iter_mut().zip([1.0, 1.2, 4.0, 5.0]) {
            if let Body::Planet(p) = b {
                p.distance = Some(d);
            }
        }
        let g = gaps(&body_positions(&bodies, Spacing::Log, 0.0, 1000.0, 30.0, 0.0, Ends::NONE));
        assert!(g[1] > g[0] * 2.0, "{g:?}");
        let need = 2.0 * bodies[0].half_width() + 30.0;
        assert!(g.iter().all(|&x| x >= need - 1e-2), "{g:?}");
    }

    #[test]
    fn clearance_beats_distances() {
        let mut bodies = vec![planet(30.0), planet(30.0), planet(30.0)];
        for (b, d) in bodies.iter_mut().zip([1.0, 1.01, 10.0]) {
            if let Body::Planet(p) = b {
                p.distance = Some(d);
            }
        }
        let g = gaps(&body_positions(&bodies, Spacing::Linear, 0.0, 1000.0, 50.0, 0.0, Ends::NONE));
        assert!(g[0] >= 110.0 - 1e-2, "{g:?}");
    }

    #[test]
    fn explicit_x_wins() {
        let mut bodies = vec![planet(10.0), planet(10.0)];
        if let Body::Planet(p) = &mut bodies[1] {
            p.x = Some(42.0);
        }
        let xs = body_positions(&bodies, Spacing::Log, 0.0, 100.0, 0.0, 0.0, Ends::NONE);
        assert_eq!(xs[1], 42.0);
    }

    #[test]
    fn placement_rule_flags_cold_inside_hot() {
        let mut cfg = SystemConfig {
            bodies: vec![planet_of(PlanetKind::IceGiant, 30.0), planet_of(PlanetKind::Lava, 15.0)],
            ..Default::default()
        };
        assert_eq!(placement_warnings(&cfg).len(), 1);
        cfg.bodies.reverse();
        assert!(placement_warnings(&cfg).is_empty());
        // Barren worlds fit anywhere.
        cfg.bodies.insert(0, planet_of(PlanetKind::Barren, 10.0));
        assert!(placement_warnings(&cfg).is_empty());
    }

    #[test]
    fn keepouts_cover_moon_lines() {
        let capsule = Keepout::Capsule {
            a: (100.0, 500.0),
            b: (100.0, 600.0),
            r: 5.0,
        };
        assert!(capsule.contains(103.0, 550.0));
        assert!(!capsule.contains(110.0, 550.0));
        assert!(!capsule.contains(100.0, 610.0));
    }

    fn moon(side: Side) -> MoonEntry {
        MoonEntry {
            name: String::new(),
            radius: 8.0,
            distance: None,
            side,
            label: false,
            look: presets::planet(PlanetKind::Moon),
        }
    }

    #[test]
    fn moons_sit_on_the_orbit_arc() {
        let Body::Planet(mut p) = planet(30.0) else { unreachable!() };
        p.moons = vec![moon(Side::Below), moon(Side::Below), moon(Side::Above)];
        let cfg = SystemConfig {
            bodies: vec![Body::Planet(p)],
            ..Default::default()
        };
        let layout = Layout::new(&cfg);
        let (px, py) = (layout.xs[0], layout.line_y);
        let r = px - layout.sun_x;
        let s = &layout.moons[0];
        assert!(s[0] > 0.0 && s[1] > s[0] && s[2] < 0.0, "{s:?}");
        for &s in s {
            let (mx, my) = layout.moon_center(0, s);
            // On the circle around the star, curving toward it.
            assert!(((mx - layout.sun_x).hypot(my - layout.sun_y) - r).abs() < 1e-2);
            assert!(mx < px && (my > py) == (s > 0.0));
        }
        // The moon line keepout follows the arc, not the vertical.
        let keep = keepouts(&cfg, &layout);
        let mid = layout.orbit(px).point(s[1] * 0.5, 0.0);
        assert!(keep.iter().any(|k| matches!(k, Keepout::Capsule { .. }) && k.contains(mid.0, mid.1)));
    }

    #[test]
    fn subtract_intervals() {
        assert_eq!(subtract((0.0, 10.0), (3.0, 5.0)), vec![(0.0, 3.0), (5.0, 10.0)]);
        assert_eq!(subtract((0.0, 10.0), (-5.0, 20.0)), Vec::<(f32, f32)>::new());
        assert_eq!(subtract((0.0, 10.0), (20.0, 30.0)), vec![(0.0, 10.0)]);
    }
}
