//! Planet and moon parameters, and the sphere renderer.
//!
//! A body is rendered from its equirectangular texture onto an orthographic
//! sphere: day/night terminator, relief (bump) shading, ocean specular, lava
//! emission, clouds, atmosphere rim + halo, and optional rings with mutual
//! shadows. Rendering is supersampled and parallel over rows.

use crate::par::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

use crate::canvas::Sprite;
use crate::color::{Color, Gradient};
use crate::math::{lerp, smoothstep, Mat3, Vec3};
use crate::noise::Noise;
use crate::presets::PlanetKind;
use crate::rng::{derive_seed, Rng};
use crate::ruin::{self, Ruin, Scar};
use crate::special;
use crate::texture::{self, PlanetTexture};

/// How bodies are lit. Shared by planets, moons and asteroids.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Lighting {
    /// Angle between the light and the viewer, in degrees: 0 = fully lit,
    /// 90 = half lit with a straight terminator, 180 = unlit. Below 90 the
    /// shadow becomes a curved crescent and more of the surface shows.
    pub phase: f32,
    /// Direction the light comes from in the image plane, in degrees
    /// counter-clockwise from the right: 180 = from the left (the sun side).
    pub direction: f32,
    /// Width of the day/night transition (0 = razor sharp).
    pub softness: f32,
    /// Light reaching the night side (keeps a hint of the surface visible).
    pub ambient: f32,
    /// 0 = flat, stylized lit side; 1 = full Lambert falloff toward the terminator.
    pub shading: f32,
    pub color: Color,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            phase: 68.0,
            direction: 180.0,
            softness: 0.16,
            ambient: 0.006,
            shading: 0.5,
            color: Color::WHITE,
        }
    }
}

impl Lighting {
    /// Unit vector pointing toward the light, in view space.
    pub fn vector(&self) -> Vec3 {
        let phase = self.phase.to_radians();
        let dir = self.direction.to_radians();
        Vec3::new(dir.cos() * phase.sin(), dir.sin() * phase.sin(), phase.cos()).normalize()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceStyle {
    /// Height-field worlds: continents, oceans, mountains, craters, ice caps.
    #[default]
    Rocky,
    /// Latitude bands with turbulence: gas giants, ice giants, cloud-covered worlds.
    Banded,
}

/// Full appearance of a planet or moon. Every field has a default coming from
/// the `kind` preset, so configs only need to list what they change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PlanetParams {
    /// Preset the defaults come from (`spacegen presets` lists them).
    pub kind: PlanetKind,
    pub seed: u64,
    /// Roll of the rotation axis in the image plane, degrees.
    pub tilt: f32,
    /// Tilt of the north pole toward the viewer, degrees (also opens the rings).
    pub inclination: f32,
    /// Longitude facing the viewer, degrees.
    pub rotation: f32,
    /// Hue rotation (degrees), saturation and brightness multipliers applied to
    /// every color of the body: a quick way to vary presets.
    pub hue_shift: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub surface: SurfaceParams,
    pub clouds: CloudParams,
    pub atmosphere: AtmosphereParams,
    pub lights: LightsParams,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rings: Option<RingParams>,
    /// How far the world has been destroyed (see [`ruin`]).
    #[serde(skip_serializing_if = "Ruin::is_intact")]
    pub ruin: Ruin,
}

/// City lights, glowing on the night side (and by day with `day`). Cities
/// gather on lowlands and coasts, avoid ice, and spread over water only when
/// `sea` allows it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct LightsParams {
    /// Share of the land in settled regions: 0 = uninhabited, 1 = one city
    /// covering the whole world (an ecumenopolis).
    pub coverage: f32,
    /// How much cities spread over the sea, 0..1: sparse floating cities and
    /// sea platforms at first; at 1 the cities cover the sea like the land.
    pub sea: f32,
    pub color: Color,
    pub intensity: f32,
    /// How much the lights show on the day side, 0..1 (0 = only at night).
    /// The brightest points show first.
    pub day: f32,
    /// A second light color, and the share of the districts that take it.
    pub color2: Color,
    pub color_mix: f32,
    /// Frequency of the settled regions: higher means more, smaller regions.
    pub scale: f32,
    /// Shape of the cities inside settled regions.
    pub pattern: LightPattern,
    /// Size of the pattern: higher means smaller districts and blocks.
    pub pattern_scale: f32,
    /// A second pattern drawn over the first, at `overlay_mix` strength
    /// (0 = none).
    pub overlay: LightPattern,
    pub overlay_mix: f32,
    /// Size of the points of light the cities are made of (1 = default;
    /// 0.5 = half as large, four times as many).
    pub spot_size: f32,
    /// How unequal the points are, 0..1: 0 = all alike, 1 = a few bright
    /// ones among many faint ones.
    pub variation: f32,
}

impl Default for LightsParams {
    fn default() -> Self {
        Self {
            coverage: 0.0,
            sea: 0.0,
            color: Color::hex("#ffb45c").expect("valid color"),
            intensity: 1.2,
            day: 0.0,
            color2: Color::hex("#dfe8ff").expect("valid color"),
            color_mix: 0.0,
            scale: 2.5,
            pattern: LightPattern::Sprawl,
            pattern_scale: 1.0,
            overlay: LightPattern::Clusters,
            overlay_mix: 0.0,
            spot_size: 1.0,
            variation: 0.7,
        }
    }
}

/// How city lights are laid out inside settled regions.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightPattern {
    /// Towns and the roads between them, grown organically.
    #[default]
    Sprawl,
    /// Round districts with ring avenues and radial spokes.
    Rings,
    /// Square city blocks along a street grid.
    Grid,
    /// Highways linking bright hubs.
    Web,
    /// Scattered points: outposts, mining camps, landing fields.
    Dots,
    /// Glowing rings, broken arcs and chains of circles strung on long
    /// lines.
    Arcs,
    /// Long traffic lanes circling the world, bright where they cross.
    Lanes,
    /// A honeycomb of walled cells (hive cities).
    Hive,
    /// Branching glowing veins (mines, undercities).
    Veins,
    /// Star-shaped capitals: long avenues radiating from bright cores.
    Radial,
    /// Circuit-board traces and pads (factory worlds).
    Circuit,
    /// Terraced cities following the elevation lines.
    Contours,
    /// Metropolises: dense clusters of lights fading out from bright cores.
    Clusters,
    /// City belts along the parallels, linked north to south.
    Bands,
    /// Spiral districts winding around their hubs.
    Spirals,
    /// A tangle of curling streets around warped cells (Coruscant-like).
    Filigree,
}

impl LightPattern {
    pub const ALL: [LightPattern; 16] = [
        Self::Sprawl,
        Self::Rings,
        Self::Grid,
        Self::Web,
        Self::Dots,
        Self::Arcs,
        Self::Lanes,
        Self::Hive,
        Self::Veins,
        Self::Radial,
        Self::Circuit,
        Self::Contours,
        Self::Clusters,
        Self::Bands,
        Self::Spirals,
        Self::Filigree,
    ];
}

/// Terrain / band generation and coloring.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SurfaceParams {
    pub style: SurfaceStyle,
    /// Base noise frequency: higher means smaller continents / features.
    pub scale: f32,
    pub octaves: u32,
    pub lacunarity: f32,
    pub persistence: f32,
    /// Domain-warp strength (swirlier, more organic shapes).
    pub warp: f32,
    /// Mix of ridged noise (mountain chains, ice cracks), 0..1.
    pub ridged: f32,
    /// Land colors from lowlands (0) to peaks (1). Band colors for banded worlds.
    pub gradient: Gradient,
    /// Secondary land colors blended in by a low-frequency "biome" noise.
    pub biome_gradient: Gradient,
    pub biome_mix: f32,
    pub biome_scale: f32,
    /// Fraction of the surface covered by liquid (0 = none).
    pub ocean_coverage: f32,
    /// Liquid colors from deep (0) to shallow (1).
    pub ocean_gradient: Gradient,
    /// Liquid self-illumination (lava seas glow on the night side). On banded
    /// worlds the bright bands glow instead (hot giants).
    pub emission: f32,
    /// Specular highlight strength on liquid and on land.
    pub specular: f32,
    pub land_specular: f32,
    /// Polar caps, as a fraction of latitude measured from the poles (0 = none).
    pub ice_caps: f32,
    /// Normalized elevation above which land is snow-covered (>= 1 disables).
    pub snow_line: f32,
    pub ice_color: Color,
    /// Crater density (0..1), size frequency and depth.
    pub craters: f32,
    pub crater_scale: f32,
    pub crater_depth: f32,
    /// Relief shading strength from the height field.
    pub bump: f32,
    /// Banded style: band features from pole to pole, and band-edge turbulence.
    pub bands: f32,
    pub turbulence: f32,
    /// Banded style: oval storms swirling the bands (0 = none, 1 = many),
    /// their size, and the color of their cores.
    pub storms: f32,
    pub storm_size: f32,
    pub storm_color: Color,
    /// Lakes scattered over the land in local hollows: the share of the land
    /// they cover (0..1). They take the liquid colors.
    pub lakes: f32,
    /// Lake frequency: higher means more, smaller lakes.
    pub lake_scale: f32,
    /// A network of narrow lines across the land (0..1): canyons and rifts,
    /// ice cracks, lava rivers or glowing veins.
    pub cracks: f32,
    /// Line frequency, width (0..1), color, glow and how deep they cut.
    pub crack_scale: f32,
    pub crack_width: f32,
    pub crack_color: Color,
    pub crack_glow: f32,
    pub crack_depth: f32,
    /// Wind-blown ripples over the lowlands (sand seas), 0..1, and their frequency.
    pub dunes: f32,
    pub dune_scale: f32,
    /// Elevation steps: mesas, plateaus and stratified colors (0..1).
    pub terraces: f32,
    /// Climate zones: 0 = biomes follow the noise only, 1 = biome colors
    /// gather around the equator and fade toward the poles.
    pub zones: f32,
}

impl Default for SurfaceParams {
    fn default() -> Self {
        Self {
            style: SurfaceStyle::Rocky,
            scale: 1.6,
            octaves: 7,
            lacunarity: 2.1,
            persistence: 0.5,
            warp: 0.35,
            ridged: 0.2,
            gradient: Gradient::from_hex(&[
                (0.0, "#c9b98c"),
                (0.04, "#71864f"),
                (0.25, "#4a6838"),
                (0.5, "#6a6446"),
                (0.72, "#7b6b56"),
                (0.88, "#9c9792"),
                (1.0, "#eef2f4"),
            ]),
            biome_gradient: Gradient::from_hex(&[
                (0.0, "#d6c08c"),
                (0.3, "#b5976a"),
                (0.6, "#8c6c4b"),
                (1.0, "#dad2ca"),
            ]),
            biome_mix: 0.55,
            biome_scale: 1.8,
            ocean_coverage: 0.62,
            ocean_gradient: Gradient::from_hex(&[
                (0.0, "#0a1b30"),
                (0.55, "#163c5e"),
                (0.85, "#265a7e"),
                (1.0, "#45809a"),
            ]),
            emission: 0.0,
            specular: 0.35,
            land_specular: 0.0,
            ice_caps: 0.12,
            snow_line: 0.88,
            ice_color: Color::hex("#eef4f8").expect("valid color"),
            craters: 0.0,
            crater_scale: 4.0,
            crater_depth: 0.4,
            bump: 0.5,
            bands: 8.0,
            turbulence: 0.5,
            storms: 0.0,
            storm_size: 1.0,
            storm_color: Color::hex("#c4683e").expect("valid color"),
            lakes: 0.0,
            lake_scale: 6.0,
            cracks: 0.0,
            crack_scale: 3.0,
            crack_width: 0.3,
            crack_color: Color::hex("#2a1c14").expect("valid color"),
            crack_glow: 0.0,
            crack_depth: 0.3,
            dunes: 0.0,
            dune_scale: 1.0,
            terraces: 0.0,
            zones: 0.0,
        }
    }
}

/// Shape of the main cloud layer.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CloudPattern {
    /// Rolling, warped cloud masses.
    #[default]
    Billows,
    /// Long thin streaks along the winds (cirrus, blizzards, dust).
    Streaks,
    /// Clusters of small puffy convection cells.
    Cells,
    /// Belts along the parallels: cloudy at the equator and at mid-latitudes,
    /// clear in between (the desert belts) and at the poles.
    Belts,
    /// Turbulent eddies, curled and marbled.
    Swirls,
}

impl CloudPattern {
    pub const ALL: [CloudPattern; 5] = [
        CloudPattern::Billows,
        CloudPattern::Streaks,
        CloudPattern::Cells,
        CloudPattern::Belts,
        CloudPattern::Swirls,
    ];
}

/// Clouds: a main layer (shaped by `pattern`, with cyclones and tempests in
/// it) and an optional thin veil above it (high haze, cirrus or mist).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CloudParams {
    /// Maximum cloud opacity (0 disables clouds).
    pub opacity: f32,
    /// Fraction of the sky covered.
    pub coverage: f32,
    pub scale: f32,
    pub octaves: u32,
    pub warp: f32,
    /// 0 = wispy, 1 = hard-edged.
    pub sharpness: f32,
    /// > 1 stretches clouds along latitude lines (wind bands).
    pub stretch: f32,
    pub color: Color,
    pub pattern: CloudPattern,
    /// Spiral storms with a clear eye: 0 = none, 1 = several. They curl the
    /// clouds around them and turn with their hemisphere.
    pub cyclones: f32,
    /// Towering thunderstorm clusters: 0 = none, 1 = many.
    pub tempests: f32,
    /// Size of cyclones and tempests (1 = default).
    pub storm_size: f32,
    /// Lightning flashing in the tempests on the night side (0..1).
    pub lightning: f32,
    /// The veil, a thin layer above the clouds: opacity (0 = none), share of
    /// the sky it covers, frequency (higher = finer wisps) and color.
    pub veil: f32,
    pub veil_coverage: f32,
    pub veil_scale: f32,
    pub veil_color: Color,
}

impl Default for CloudParams {
    fn default() -> Self {
        Self {
            opacity: 0.9,
            coverage: 0.5,
            scale: 3.0,
            octaves: 7,
            warp: 0.8,
            sharpness: 0.35,
            stretch: 1.4,
            color: Color::WHITE,
            pattern: CloudPattern::Billows,
            cyclones: 0.0,
            tempests: 0.0,
            storm_size: 1.0,
            lightning: 0.5,
            veil: 0.0,
            veil_coverage: 0.6,
            veil_scale: 4.0,
            veil_color: Color::WHITE,
        }
    }
}

/// Sunlit air: an exponential shell seen through (rim light inside the disk,
/// a bright limb just outside it) plus a soft outer glow.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AtmosphereParams {
    pub color: Color,
    /// Brightness of the sunlit air (0 = airless).
    pub intensity: f32,
    /// Scale height, in planet radii: how far the air reaches above the surface.
    pub thickness: f32,
    /// Optical depth of a vertical column: thin air only lights the limb,
    /// dense air veils the whole disk.
    pub density: f32,
    /// Tint of the lit surface by the atmosphere (0..1).
    pub haze: f32,
    /// Soft glow around the lit limb: brightness and reach (planet radii).
    pub glow: f32,
    pub glow_size: f32,
}

impl Default for AtmosphereParams {
    fn default() -> Self {
        Self {
            color: Color::hex("#78acff").expect("valid color"),
            intensity: 1.0,
            thickness: 0.035,
            density: 0.09,
            haze: 0.06,
            glow: 0.07,
            glow_size: 0.08,
        }
    }
}

impl AtmosphereParams {
    /// How far the visible air and glow reach beyond the surface (planet radii).
    pub fn reach(&self) -> f32 {
        if self.intensity <= 0.0 {
            return 0.0;
        }
        let air = self.thickness.max(1e-3) * 7.0;
        let glow = if self.glow > 0.0 { self.glow_size.max(1e-3) * 4.5 } else { 0.0 };
        air.max(glow)
    }
}

/// Planetary rings, in the equatorial plane.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RingParams {
    /// Inner and outer radius, in planet radii.
    pub inner: f32,
    pub outer: f32,
    /// Colors from the inner (0) to the outer (1) edge.
    pub gradient: Gradient,
    pub opacity: f32,
    /// Ringlet frequency (fine radial structure).
    pub bands: f32,
    /// Number of dark divisions.
    pub gaps: u32,
}

impl Default for RingParams {
    fn default() -> Self {
        Self {
            inner: 1.35,
            outer: 2.3,
            gradient: Gradient::from_hex(&[(0.0, "#8a7a62"), (0.5, "#cbb991"), (1.0, "#9c8c70")]),
            opacity: 0.75,
            bands: 24.0,
            gaps: 2,
        }
    }
}

impl Default for PlanetParams {
    fn default() -> Self {
        crate::presets::planet(PlanetKind::Terran)
    }
}

impl PlanetParams {
    /// Neutral parameters (Earth-like surface) tagged with `kind`; presets start here.
    pub fn base(kind: PlanetKind) -> Self {
        Self {
            kind,
            seed: 0,
            tilt: 0.0,
            inclination: 8.0,
            rotation: 0.0,
            hue_shift: 0.0,
            saturation: 1.0,
            brightness: 1.0,
            surface: SurfaceParams::default(),
            clouds: CloudParams::default(),
            atmosphere: AtmosphereParams::default(),
            lights: LightsParams::default(),
            rings: None,
            ruin: Ruin::Intact,
        }
    }

    /// Body-to-view rotation.
    pub fn frame(&self) -> Mat3 {
        Mat3::rotation_z(self.tilt.to_radians()).mul_mat(&Mat3::rotation_x(self.inclination.to_radians()))
    }

    /// North pole (and ring-plane normal) in view space.
    pub fn pole(&self) -> Vec3 {
        self.frame().transform(Vec3::new(0.0, 1.0, 0.0))
    }

    pub fn adjust(&self, c: Color) -> Color {
        c.adjusted(self.hue_shift, self.saturation, self.brightness)
    }

    pub fn adjust_gradient(&self, g: &Gradient) -> Gradient {
        g.adjusted(self.hue_shift, self.saturation, self.brightness)
    }

    /// Half size of the rendered sprite in planet radii: the extents plus the
    /// faint outer glow, which layout ignores.
    pub fn sprite_extent(&self) -> f32 {
        if let Some(reach) = special::sprite_reach(self) {
            return reach;
        }
        match self.ruin {
            Ruin::Spread => return 1.0,
            r if r.is_broken() => return r.reach(),
            _ => {}
        }
        let (ex, ey) = self.extents();
        ex.max(ey).max(1.0 + self.atmosphere.reach())
    }

    /// Visual half extents `(horizontal, vertical)` in planet radii, including
    /// the bright part of the atmosphere and the projected rings. Layout uses
    /// these to keep lines and neighbors clear of the body. A broken world
    /// reaches as far as its debris; a spread one is drawn elsewhere (a belt,
    /// a ring around its planet) and keeps a little room.
    pub fn extents(&self) -> (f32, f32) {
        if let Some(e) = special::extents(self) {
            return e;
        }
        match self.ruin {
            Ruin::Spread => return (0.5, 0.5),
            r if r.is_broken() => return (r.reach(), r.reach()),
            _ => {}
        }
        let atm = if self.atmosphere.intensity > 0.0 {
            1.0 + self.atmosphere.thickness.max(0.0)
        } else {
            1.0
        };
        let (mut ex, mut ey) = (atm, atm);
        if let Some(r) = &self.rings {
            // A circle of radius ρ in a plane with unit normal n projects to an
            // ellipse whose half extent along an image axis e is ρ·sqrt(1 - (n·e)²).
            let n = self.pole();
            ex = ex.max(r.outer * (1.0 - n.x * n.x).max(0.0).sqrt());
            ey = ey.max(r.outer * (1.0 - n.y * n.y).max(0.0).sqrt());
        }
        (ex, ey)
    }
}

/// A rendered planet or moon, centered in its sprite.
pub struct RenderedBody {
    pub sprite: Sprite,
    /// Body radius in pixels.
    pub radius: f32,
}

/// Generates the texture and renders a body of `radius` pixels.
pub fn render_planet(params: &PlanetParams, radius: f32, lighting: &Lighting, supersample: usize) -> RenderedBody {
    let ss = supersample.clamp(1, 8);
    // Comets and what people built have no surface to texture.
    if let Some(sprite) = special::render(params, radius, lighting, ss) {
        return RenderedBody { sprite, radius };
    }
    let params = ruin::drawn(params);
    // A field of rocks or a spread world has no surface left to texture.
    if matches!(params.ruin, Ruin::Field | Ruin::Spread) {
        return render_ruin(&params, None, radius, lighting, ss);
    }
    let width = texture::auto_width(radius * ss as f32);
    // A whole world shows one side: only that side is textured. Broken ones
    // show any side on their pieces.
    let tex = if params.ruin.is_broken() {
        texture::generate(&params, width)
    } else {
        texture::generate_seen(&params, width, &params.frame(), params.rotation.to_radians())
    };
    render_with_texture(&params, &tex, radius, lighting, ss)
}

/// What remains of a destroyed world: nothing here when it is spread out
/// (its belt or ring is drawn with the system), else its pieces.
fn render_ruin(params: &PlanetParams, tex: Option<&PlanetTexture>, radius: f32, lighting: &Lighting, ss: usize) -> RenderedBody {
    let sprite = match (params.ruin, tex) {
        (Ruin::Spread, _) => Sprite::new(2, 2),
        (Ruin::Shattered | Ruin::Fragments, Some(tex)) => {
            let shader = Shader::new(params, tex, lighting);
            ruin::render_broken(params, radius, lighting, ss, &|n| shader.surface(n))
        }
        _ => ruin::render_broken(params, radius, lighting, ss, &|_| Color::BLACK),
    };
    RenderedBody { sprite, radius }
}

/// Renders a body of `radius` pixels from an existing texture.
pub fn render_with_texture(
    params: &PlanetParams,
    tex: &PlanetTexture,
    radius: f32,
    lighting: &Lighting,
    supersample: usize,
) -> RenderedBody {
    let ss = supersample.clamp(1, 8);
    if let Some(sprite) = special::render(params, radius, lighting, ss) {
        return RenderedBody { sprite, radius };
    }
    if params.ruin.is_broken() || params.ruin == Ruin::Spread {
        let params = ruin::drawn(params);
        return render_ruin(&params, Some(tex), radius, lighting, ss);
    }
    let half = (radius * params.sprite_extent()).ceil() as usize + 2;
    let size = half * 2 * ss;
    let r = radius.max(0.5) * ss as f32;
    let c = size as f32 * 0.5;
    let shader = Shader::new(params, tex, lighting);
    let mut sprite = Sprite::new(size, size);
    sprite.pixels.par_chunks_mut(size).enumerate().for_each(|(py, row)| {
        let y = (c - (py as f32 + 0.5)) / r;
        for (px, out) in row.iter_mut().enumerate() {
            let x = ((px as f32 + 0.5) - c) / r;
            *out = shader.pixel(x, y);
        }
    });
    RenderedBody {
        sprite: sprite.downsample(ss),
        radius,
    }
}

struct AtmosphereLook {
    color: Color,
    intensity: f32,
    thickness: f32,
    density: f32,
    haze: f32,
    glow: f32,
    glow_size: f32,
    reach: f32,
}

impl AtmosphereLook {
    /// Light scattered toward the viewer along a ray that grazes the planet
    /// at impact parameter `b > 1` (planet radii), before lighting: Chapman
    /// column of an exponential shell, in vertical columns.
    #[inline]
    fn limb_air(&self, b: f32) -> f32 {
        let h = b - 1.0;
        let tau = self.density * (TAU * b / self.thickness).sqrt() * (-h / self.thickness).exp();
        1.0 - (-tau).exp()
    }

    /// Scattering and optical depth looking down at a surface point whose
    /// normal makes cosine `mu` with the view direction.
    #[inline]
    fn surface_air(&self, mu: f32) -> (f32, f32) {
        // Column from the surface to space: H / mu, capped at the grazing
        // value sqrt(pi H / 2), in units of the vertical column H.
        let tau = self.density / (mu * mu + 2.0 * self.thickness / PI).sqrt();
        (1.0 - (-tau).exp(), tau)
    }
}

/// How much of the air above a point with normal·light `l` is sunlit: it stays
/// lit a little past the terminator.
#[inline]
fn air_lit(l: f32) -> f32 {
    smoothstep(-0.22, 0.38, l)
}

struct RingLook {
    inner: f32,
    outer: f32,
    lut: Vec<(Color, f32)>,
}

impl RingLook {
    const SIZE: usize = 1024;

    fn new(params: &PlanetParams, rings: &RingParams) -> Self {
        let noise = Noise::new(derive_seed(params.seed, 77));
        let mut rng = Rng::new(derive_seed(params.seed, 78));
        let ramp = params.adjust_gradient(&rings.gradient).ramp();
        let gaps: Vec<(f32, f32)> = (0..rings.gaps)
            .map(|_| (rng.range(0.2, 0.85), rng.range(0.008, 0.03)))
            .collect();
        let lut = (0..Self::SIZE)
            .map(|i| {
                let t = (i as f32 + 0.5) / Self::SIZE as f32;
                let n = noise.fbm(Vec3::new(t * rings.bands, 0.31, 0.67), 5, 2.2, 0.55);
                let mut density = (0.65 + n * 1.5).clamp(0.05, 1.0);
                for &(center, width) in &gaps {
                    density *= 1.0 - 0.92 * (1.0 - smoothstep(0.0, width, (t - center).abs()));
                }
                density *= smoothstep(0.0, 0.04, t) * smoothstep(1.0, 0.9, t);
                let color = ramp.sample(t) * (0.9 + n * 0.5).clamp(0.6, 1.3);
                (color, (density * rings.opacity).clamp(0.0, 1.0))
            })
            .collect();
        Self {
            inner: rings.inner,
            outer: rings.outer.max(rings.inner + 1e-3),
            lut,
        }
    }

    /// Color and opacity at distance `d` (planet radii) from the center.
    #[inline]
    fn sample(&self, d: f32) -> Option<(Color, f32)> {
        if d < self.inner || d > self.outer {
            return None;
        }
        let t = (d - self.inner) / (self.outer - self.inner);
        let i = ((t * Self::SIZE as f32) as usize).min(Self::SIZE - 1);
        Some(self.lut[i])
    }
}

/// Lightning in the clouds at full strength (linear light, blue-white).
const LIGHTNING: Color = Color::new(0.75, 0.85, 1.0);

struct Shader<'a> {
    tex: &'a PlanetTexture,
    to_body: Mat3,
    to_view: Mat3,
    pole: Vec3,
    light: Vec3,
    half_vec: Vec3,
    light_color: Color,
    ambient: f32,
    softness: f32,
    shading: f32,
    rotation: f32,
    bump: f32,
    cloud_color: Color,
    veil_color: Color,
    lights: Color,
    lights2: Color,
    lights_day: f32,
    atm: Option<AtmosphereLook>,
    ring: Option<RingLook>,
    scar: Option<Scar>,
}

#[inline]
fn over(top: [f32; 4], bottom: [f32; 4]) -> [f32; 4] {
    let k = 1.0 - top[3];
    [
        top[0] + bottom[0] * k,
        top[1] + bottom[1] * k,
        top[2] + bottom[2] * k,
        top[3] + bottom[3] * k,
    ]
}

impl<'a> Shader<'a> {
    fn new(params: &'a PlanetParams, tex: &'a PlanetTexture, lighting: &Lighting) -> Self {
        let to_view = params.frame();
        let light = lighting.vector();
        let a = &params.atmosphere;
        let atm = (a.intensity > 0.0 || a.haze > 0.0).then(|| AtmosphereLook {
            color: params.adjust(a.color),
            intensity: a.intensity.max(0.0),
            thickness: a.thickness.max(1e-3),
            density: a.density.max(0.0),
            haze: a.haze.clamp(0.0, 1.0),
            glow: a.glow.max(0.0),
            glow_size: a.glow_size.max(1e-3),
            reach: a.reach(),
        });
        Self {
            tex,
            to_body: to_view.transpose(),
            to_view,
            pole: to_view.transform(Vec3::new(0.0, 1.0, 0.0)),
            light,
            half_vec: (light + Vec3::new(0.0, 0.0, 1.0)).normalize(),
            light_color: lighting.color,
            ambient: lighting.ambient.max(0.0),
            softness: lighting.softness.max(1e-4),
            shading: lighting.shading.clamp(0.0, 1.0),
            rotation: params.rotation.to_radians(),
            bump: params.surface.bump.max(0.0),
            cloud_color: params.clouds.color,
            veil_color: params.clouds.veil_color,
            lights: params.lights.color * params.lights.intensity.max(0.0),
            lights2: params.lights.color2 * params.lights.intensity.max(0.0),
            lights_day: params.lights.day.clamp(0.0, 1.0),
            atm,
            ring: params.rings.as_ref().map(|r| RingLook::new(params, r)),
            scar: (params.ruin == Ruin::Scarred).then(|| Scar::new(params.seed)),
        }
    }

    /// Premultiplied RGBA for view-plane coordinates in planet radii.
    #[inline]
    fn pixel(&self, x: f32, y: f32) -> [f32; 4] {
        let r2 = x * x + y * y;
        let ring = self.ring_hit(x, y);
        if r2 < 1.0 {
            let z = (1.0 - r2).sqrt();
            let c = self.surface(Vec3::new(x, y, z));
            let body = [c.r, c.g, c.b, 1.0];
            match ring {
                Some((rz, rgba)) if rz > z => over(rgba, body),
                _ => body,
            }
        } else {
            let h = self.halo(x, y, r2);
            let glow = [h.r, h.g, h.b, 0.0];
            match ring {
                Some((_, rgba)) => over(rgba, glow),
                None => glow,
            }
        }
    }

    fn surface(&self, n: Vec3) -> Color {
        let b = self.to_body.transform(n);
        let lon = b.x.atan2(b.z);
        let lat = b.y.clamp(-1.0, 1.0).asin();
        let u = ((lon + self.rotation) / TAU + 0.5).rem_euclid(1.0);
        let v = 0.5 - lat / PI;
        let t = self.tex.sample(u, v);

        let geo = n.dot(self.light);
        let mut nn = n;
        if self.bump > 0.0 {
            let du = 1.0 / self.tex.width as f32;
            let dv = 1.0 / self.tex.height as f32;
            let dh_dlon = (self.tex.height_at(u + du, v) - self.tex.height_at(u - du, v)) / (2.0 * du * TAU);
            let dh_dlat = (self.tex.height_at(u, v - dv) - self.tex.height_at(u, v + dv)) / (2.0 * dv * PI);
            let (slon, clon) = lon.sin_cos();
            let (slat, clat) = lat.sin_cos();
            let east = Vec3::new(clon, 0.0, -slon);
            let north = Vec3::new(-slat * slon, clat, -slat * clon);
            let slope_east = dh_dlon / clat.max(0.15);
            let nb = (b - (east * slope_east + north * dh_dlat) * self.bump).normalize();
            nn = self.to_view.transform(nb);
        }

        let term = smoothstep(-self.softness, self.softness, geo);
        let lambert = lerp(1.0, geo.clamp(0.0, 1.0), self.shading);
        let relief = (1.0 + (nn.dot(self.light) - geo) * 1.5).clamp(0.2, 2.0);
        let limb = 0.85 + 0.15 * n.z;
        let direct = term * lambert * limb * self.ring_shadow(n);
        let ambient = Color::gray(self.ambient);

        let mut col = t.albedo * (self.light_color * (direct * relief) + ambient);
        if t.specular > 0.0 {
            let s = nn.dot(self.half_vec).max(0.0).powf(40.0) * t.specular * direct;
            col = col + self.light_color * s;
        }
        if t.emission > 0.0 {
            col = col + t.albedo * (t.emission * (1.0 - 0.5 * term));
        }
        if t.lights > 0.0 {
            // City lights shine once the sun has set. By day (`day`) the
            // brightest points show in their own color, the dense districts
            // faintly. Clouds veil both below.
            let night = 1.0 - smoothstep(-0.2, 0.06, geo);
            let color = self.lights.lerp(self.lights2, t.light_tint);
            let by_day = (1.0 - night) * self.lights_day * (t.lights * 2.0).min(1.0).powf(1.5);
            col = col.lerp(color, by_day) + color * (t.lights * night);
        }
        if t.cloud > 0.0 {
            let lit_cloud = self.cloud_color * (self.light_color * direct + ambient);
            col = col.lerp(lit_cloud, t.cloud);
        }
        if t.flash > 0.0 {
            // Lightning lights up the storm clouds from within, seen at night.
            let night = 1.0 - smoothstep(-0.25, 0.05, geo);
            col = col + LIGHTNING * (t.flash * night);
        }
        if t.veil > 0.0 {
            // The veil floats above everything else.
            let lit_veil = self.veil_color * (self.light_color * direct + ambient);
            col = col.lerp(lit_veil, t.veil);
        }
        if let Some(scar) = &self.scar {
            col = scar.apply(n, col, self.light_color * direct + ambient);
        }
        if let Some(a) = &self.atm {
            let (air, tau) = a.surface_air(n.z.max(0.0));
            col = col.lerp(a.color * (direct + self.ambient), a.haze * (0.4 + 0.6 * air));
            // Seen through the air: the surface dims toward the limb while the
            // sunlit air in front of it brightens.
            col = col * (-0.5 * tau).exp() + a.color * (a.intensity * air * air_lit(geo));
        }
        col
    }

    /// Air and glow outside the disk (additive).
    #[inline]
    fn halo(&self, x: f32, y: f32, r2: f32) -> Color {
        let Some(a) = &self.atm else {
            return Color::BLACK;
        };
        let b = r2.sqrt();
        let h = b - 1.0;
        if h >= a.reach || a.intensity <= 0.0 {
            return Color::BLACK;
        }
        let l = Vec3::new(x / b, y / b, 0.0).dot(self.light);
        let air = a.limb_air(b) * air_lit(l);
        // The glow wraps a bit further around than the air itself.
        let glow = a.glow * (-h / a.glow_size).exp() * smoothstep(-0.45, 0.55, l);
        let taper = 1.0 - smoothstep(a.reach * 0.55, a.reach, h);
        a.color * (a.intensity * (air + glow) * taper)
    }

    /// Ring sample at view-plane `(x, y)`: depth and premultiplied color.
    #[inline]
    fn ring_hit(&self, x: f32, y: f32) -> Option<(f32, [f32; 4])> {
        let ring = self.ring.as_ref()?;
        let n = self.pole;
        if n.z.abs() < 1e-3 {
            return None; // edge-on
        }
        let z = -(n.x * x + n.y * y) / n.z;
        let p = Vec3::new(x, y, z);
        let (color, alpha) = ring.sample(p.length())?;
        if alpha <= 0.0 {
            return None;
        }
        // Shadow cast by the planet onto the rings.
        let s = -p.dot(self.light);
        let lit = if s > 0.0 {
            smoothstep(0.96, 1.02, (p + self.light * s).length())
        } else {
            1.0
        };
        let c = color * (self.light_color * lerp(0.06, 1.0, lit) + Color::gray(self.ambient));
        Some((z, [c.r * alpha, c.g * alpha, c.b * alpha, alpha]))
    }

    /// Fraction of direct light reaching surface point `s` past the rings.
    #[inline]
    fn ring_shadow(&self, s: Vec3) -> f32 {
        let Some(ring) = &self.ring else {
            return 1.0;
        };
        let nl = self.pole.dot(self.light);
        if nl.abs() < 1e-4 {
            return 1.0;
        }
        let k = -self.pole.dot(s) / nl;
        if k <= 0.0 {
            return 1.0;
        }
        match ring.sample((s + self.light * k).length()) {
            Some((_, a)) => 1.0 - a * 0.85,
            None => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn half_lit_from_the_left() {
        let mut p = presets::planet(PlanetKind::Moon);
        p.seed = 3;
        let body = render_planet(&p, 20.0, &Lighting::default(), 2);
        let s = &body.sprite;
        let c = s.width / 2;
        let left = s.pixels[c * s.width + c - 10];
        let right = s.pixels[c * s.width + c + 10];
        assert_eq!(left[3], 1.0);
        assert_eq!(right[3], 1.0);
        assert!(left[0] > right[0] * 5.0, "left {left:?} right {right:?}");
        // Corners are empty.
        assert_eq!(s.pixels[0][3], 0.0);
    }

    #[test]
    fn city_lights_can_show_by_day() {
        let mut p = presets::planet(PlanetKind::City);
        p.seed = 3;
        p.clouds.opacity = 0.0;
        p.lights.day = 0.0;
        // Fully lit: no night side at all.
        let day = Lighting {
            phase: 0.0,
            ..Lighting::default()
        };
        let red = |p: &PlanetParams| render_planet(p, 40.0, &day, 1).sprite.pixels.iter().map(|px| px[0]).sum::<f32>();
        let night_only = red(&p);
        p.lights.day = 0.6;
        let by_day = red(&p);
        assert!(by_day > night_only * 1.05, "night only {night_only}, by day {by_day}");
    }

    #[test]
    fn rings_widen_the_sprite() {
        let mut p = presets::planet(PlanetKind::GasGiant);
        let plain = render_planet(&p, 10.0, &Lighting::default(), 1).sprite.width;
        p.rings = Some(RingParams::default());
        p.inclination = 20.0;
        let ringed = render_planet(&p, 10.0, &Lighting::default(), 1).sprite.width;
        assert!(ringed > plain + 15);
    }
}
