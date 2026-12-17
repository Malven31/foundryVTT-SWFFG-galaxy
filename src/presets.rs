//! Built-in planet kinds and their default parameters.
//!
//! A config picks a `kind` and overrides only what it wants: the loader merges
//! the user's table over the preset (see [`crate::config`]). Every kind is
//! built from the same parameters, so any world can be turned into any other.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::color::{Color, Gradient};
use crate::planet::{LightPattern, PlanetParams, SurfaceStyle};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlanetKind {
    #[default]
    Terran,
    Forest,
    Mountain,
    Ocean,
    City,
    Desert,
    Lava,
    Ice,
    Barren,
    Moon,
    Toxic,
    GasGiant,
    IceGiant,
    Savanna,
    Jungle,
    Swamp,
    Archipelago,
    Storm,
    Fungal,
    Tundra,
    Dune,
    Canyon,
    Oasis,
    Salt,
    Crystal,
    Volcanic,
    Dark,
    Industrial,
    CloudGiant,
    HotGiant,
}

impl PlanetKind {
    /// Every kind, grouped by family (see [`PlanetKind::group`]).
    pub const ALL: [PlanetKind; 30] = [
        PlanetKind::Terran,
        PlanetKind::Forest,
        PlanetKind::Jungle,
        PlanetKind::Savanna,
        PlanetKind::Swamp,
        PlanetKind::Fungal,
        PlanetKind::Mountain,
        PlanetKind::Ocean,
        PlanetKind::Archipelago,
        PlanetKind::Storm,
        PlanetKind::City,
        PlanetKind::Industrial,
        PlanetKind::Desert,
        PlanetKind::Oasis,
        PlanetKind::Dune,
        PlanetKind::Canyon,
        PlanetKind::Salt,
        PlanetKind::Lava,
        PlanetKind::Volcanic,
        PlanetKind::Toxic,
        PlanetKind::Tundra,
        PlanetKind::Ice,
        PlanetKind::Crystal,
        PlanetKind::Barren,
        PlanetKind::Moon,
        PlanetKind::Dark,
        PlanetKind::GasGiant,
        PlanetKind::CloudGiant,
        PlanetKind::HotGiant,
        PlanetKind::IceGiant,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PlanetKind::Terran => "terran",
            PlanetKind::Forest => "forest",
            PlanetKind::Mountain => "mountain",
            PlanetKind::Ocean => "ocean",
            PlanetKind::City => "city",
            PlanetKind::Desert => "desert",
            PlanetKind::Lava => "lava",
            PlanetKind::Ice => "ice",
            PlanetKind::Barren => "barren",
            PlanetKind::Moon => "moon",
            PlanetKind::Toxic => "toxic",
            PlanetKind::GasGiant => "gas_giant",
            PlanetKind::IceGiant => "ice_giant",
            PlanetKind::Savanna => "savanna",
            PlanetKind::Jungle => "jungle",
            PlanetKind::Swamp => "swamp",
            PlanetKind::Archipelago => "archipelago",
            PlanetKind::Storm => "storm",
            PlanetKind::Fungal => "fungal",
            PlanetKind::Tundra => "tundra",
            PlanetKind::Dune => "dune",
            PlanetKind::Canyon => "canyon",
            PlanetKind::Oasis => "oasis",
            PlanetKind::Salt => "salt",
            PlanetKind::Crystal => "crystal",
            PlanetKind::Volcanic => "volcanic",
            PlanetKind::Dark => "dark",
            PlanetKind::Industrial => "industrial",
            PlanetKind::CloudGiant => "cloud_giant",
            PlanetKind::HotGiant => "hot_giant",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PlanetKind::Terran => "Earth-like: oceans, continents, biomes, ice caps, clouds (Alderaan-like)",
            PlanetKind::Forest => "Lush forest world: green continents, lakes and narrow seas (Endor-like)",
            PlanetKind::Mountain => "Rugged highlands: ridged ranges, snowfields, valley lakes",
            PlanetKind::Ocean => "Water world with scattered islands and heavy clouds (Mon Cala-like)",
            PlanetKind::City => "Ecumenopolis: one city covering the world, a filigree of countless lights (Coruscant-like)",
            PlanetKind::Desert => "Mars-like dusty red world, light craters, thin air",
            PlanetKind::Lava => "Dark basalt crust with glowing lava seas",
            PlanetKind::Ice => "Frozen world with ridged cracks (Hoth-like)",
            PlanetKind::Barren => "Airless cratered rock (Mercury-like)",
            PlanetKind::Moon => "Grey cratered moon with dark maria",
            PlanetKind::Toxic => "Thick yellow cloud deck (Venus-like)",
            PlanetKind::GasGiant => "Banded giant with oval storms (Yavin-like)",
            PlanetKind::IceGiant => "Pale cyan Uranus/Neptune-like giant",
            PlanetKind::Savanna => "Golden grasslands, scattered seas, green belts (Lothal-like)",
            PlanetKind::Jungle => "Dense rainforest and winding rivers under heavy clouds (Yavin IV / Kashyyyk-like)",
            PlanetKind::Swamp => "Murky bogs and countless lakes under mist (Dagobah-like)",
            PlanetKind::Archipelago => "Turquoise shallows dotted with island chains (Scarif-like)",
            PlanetKind::Storm => "Ocean world under endless storms (Kamino-like)",
            PlanetKind::Fungal => "Vivid alien flora in magenta, teal and gold (Felucia-like)",
            PlanetKind::Tundra => "Cold steppe, frozen lakes and wide snowfields (Kijimi / Jedha-like)",
            PlanetKind::Dune => "Pale sand seas, rippled dunes and mesas (Tatooine / Jakku-like)",
            PlanetKind::Canyon => "Orange rock cut by canyons and stepped mesas (Geonosis / Utapau-like)",
            PlanetKind::Oasis => "Red desert dotted with small lakes, thin air (a Mars with water)",
            PlanetKind::Salt => "White salt crust cracked open on red soil (Crait-like)",
            PlanetKind::Crystal => "Crystalline ice shot through with glowing veins (Christophsis / Ilum-like)",
            PlanetKind::Volcanic => "Black crust split by rivers of lava (Mustafar-like)",
            PlanetKind::Dark => "Shadowed world of black rock under violet storms (Exegol-like)",
            PlanetKind::Industrial => "Smog-veiled industry, quarries and grid cities (Corellia / Kessel-like)",
            PlanetKind::CloudGiant => "Banded giant wrapped in towering clouds (Bespin-like)",
            PlanetKind::HotGiant => "Scorched giant hugging its star, glowing deep red",
        }
    }

    /// A family, to group kinds in editors.
    pub fn group(self) -> &'static str {
        use PlanetKind::*;
        match self {
            Terran | Forest | Jungle | Savanna | Swamp | Fungal | Mountain => "verdant",
            Ocean | Archipelago | Storm => "water",
            City | Industrial => "settled",
            Desert | Oasis | Dune | Canyon | Salt => "arid",
            Lava | Volcanic | Toxic => "hot",
            Tundra | Ice | Crystal => "frozen",
            Barren | Moon | Dark => "rock",
            GasGiant | CloudGiant | HotGiant | IceGiant => "giant",
        }
    }

    pub fn is_giant(self) -> bool {
        use PlanetKind::*;
        matches!(self, GasGiant | IceGiant | CloudGiant | HotGiant)
    }

    /// Worlds people live on in the open: earthlike kinds and city worlds.
    pub fn is_habitable(self) -> bool {
        use PlanetKind::*;
        matches!(
            self,
            Terran | Forest | Mountain | Ocean | City | Savanna | Jungle | Swamp | Archipelago | Storm | Fungal | Tundra | Industrial
        )
    }

    /// Placement rule: the range of equilibrium temperatures (kelvin) where
    /// this kind of world belongs. Temperature falls with distance from the
    /// star, so hot kinds sit on inner orbits and cold kinds far out:
    ///
    /// | Kind | K | Zone |
    /// | --- | --- | --- |
    /// | hot giant | 600+ | scorched inner orbits |
    /// | lava | 450+ | scorched inner orbits |
    /// | volcanic | 350-2000 | hot inner orbits |
    /// | toxic | 300-750 | hot, inside the habitable zone (Venus) |
    /// | dune, canyon, salt, desert | 200-480 | warm to cool rock |
    /// | terran, forest, jungle, savanna, swamp, fungal, ocean, archipelago | 240-360 | habitable zone |
    /// | mountain, storm, oasis | 200-340 | habitable zone and its cold edge |
    /// | city, industrial | 200-380 | climate-controlled, around the habitable zone |
    /// | tundra | 150-260 | the cold edge |
    /// | ice, crystal | < 220 | past the frost line |
    /// | gas giant, cloud giant | 40-320 | past the frost line; rarely warm |
    /// | ice giant | < 110 | outer system (Uranus, Neptune) |
    /// | barren, moon, dark | any | airless or lifeless rock forms everywhere |
    pub fn temperature_range(self) -> (f32, f32) {
        use PlanetKind::*;
        match self {
            HotGiant => (600.0, 5000.0),
            Lava => (450.0, 5000.0),
            Volcanic => (350.0, 2000.0),
            Toxic => (300.0, 750.0),
            Dune => (260.0, 480.0),
            Canyon | Salt => (200.0, 450.0),
            Desert => (200.0, 450.0),
            Terran | Forest => (240.0, 320.0),
            Jungle | Fungal => (270.0, 360.0),
            Savanna | Swamp => (250.0, 340.0),
            Ocean | Archipelago => (250.0, 340.0),
            Storm => (230.0, 330.0),
            Mountain => (200.0, 320.0),
            Oasis => (210.0, 320.0),
            City | Industrial => (200.0, 380.0),
            Tundra => (150.0, 260.0),
            Ice | Crystal => (0.0, 220.0),
            GasGiant | CloudGiant => (40.0, 320.0),
            IceGiant => (0.0, 110.0),
            Barren | Moon | Dark => (0.0, 5000.0),
        }
    }

    /// Whether the placement rule allows this kind at `kelvin`.
    pub fn allows(self, kelvin: f32) -> bool {
        let (lo, hi) = self.temperature_range();
        (lo..=hi).contains(&kelvin)
    }
}

impl fmt::Display for PlanetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for PlanetKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let wanted = s.trim().to_ascii_lowercase().replace('-', "_");
        PlanetKind::ALL
            .iter()
            .copied()
            .find(|k| k.name() == wanted)
            .ok_or_else(|| {
                let names: Vec<_> = PlanetKind::ALL.iter().map(|k| k.name()).collect();
                format!("unknown planet kind '{s}' (expected one of: {})", names.join(", "))
            })
    }
}

fn g(stops: &[(f32, &str)]) -> Gradient {
    Gradient::from_hex(stops)
}

fn c(hex: &str) -> Color {
    Color::hex(hex).expect("valid built-in color")
}

/// No ice anywhere.
fn no_ice(p: &mut PlanetParams) {
    p.surface.ice_caps = 0.0;
    p.surface.snow_line = 2.0;
}

/// Thin, dry air.
fn thin_air(p: &mut PlanetParams, color: &str) {
    let a = &mut p.atmosphere;
    a.color = c(color);
    a.intensity = 0.5;
    a.thickness = 0.025;
    a.density = 0.04;
    a.haze = 0.03;
    a.glow = 0.04;
    a.glow_size = 0.065;
}

/// Default parameters for a planet kind.
pub fn planet(kind: PlanetKind) -> PlanetParams {
    let mut p = PlanetParams::base(kind);
    match kind {
        PlanetKind::Terran => {}
        PlanetKind::Forest => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.32;
            s.warp = 0.45;
            s.gradient = g(&[
                (0.0, "#8e8a5e"),
                (0.03, "#2f5c27"),
                (0.3, "#22481d"),
                (0.55, "#2e5229"),
                (0.75, "#4c5a3a"),
                (0.88, "#7c786a"),
                (1.0, "#e9eef0"),
            ]);
            s.biome_gradient = g(&[(0.0, "#46772f"), (0.4, "#1a3818"), (0.75, "#5a6e2e"), (1.0, "#3b5a34")]);
            s.biome_mix = 0.5;
            s.biome_scale = 2.4;
            s.ocean_gradient = g(&[(0.0, "#08192a"), (0.55, "#113749"), (0.85, "#1d5560"), (1.0, "#3a7a78")]);
            s.ice_caps = 0.07;
            s.snow_line = 0.92;
            s.lakes = 0.03;
            p.clouds.coverage = 0.55;
        }
        PlanetKind::Jungle => {
            let s = &mut p.surface;
            s.scale = 1.8;
            s.warp = 0.5;
            s.ridged = 0.35;
            s.ocean_coverage = 0.35;
            s.gradient = g(&[
                (0.0, "#5f6a3a"),
                (0.03, "#24481c"),
                (0.3, "#1b3d17"),
                (0.6, "#25451e"),
                (0.8, "#3e4f30"),
                (0.92, "#5d6050"),
                (1.0, "#8f9188"),
            ]);
            s.biome_gradient = g(&[(0.0, "#2f5a1f"), (0.5, "#16321a"), (1.0, "#3e5e22")]);
            s.biome_mix = 0.6;
            s.biome_scale = 3.0;
            s.zones = 0.3;
            s.ocean_gradient = g(&[(0.0, "#06171c"), (0.6, "#0e3438"), (1.0, "#2a5e50")]);
            // Rivers winding down the valleys.
            s.cracks = 0.3;
            s.crack_scale = 2.5;
            s.crack_width = 0.15;
            s.crack_color = c("#163a3a");
            s.crack_depth = 0.5;
            no_ice(&mut p);
            p.clouds.opacity = 0.85;
            p.clouds.coverage = 0.62;
            p.clouds.scale = 4.0;
            p.clouds.sharpness = 0.25;
            p.atmosphere.color = c("#86b8d8");
            p.atmosphere.density = 0.11;
            p.atmosphere.haze = 0.1;
        }
        PlanetKind::Savanna => {
            let s = &mut p.surface;
            s.scale = 1.7;
            s.warp = 0.4;
            s.ridged = 0.25;
            s.ocean_coverage = 0.22;
            s.gradient = g(&[
                (0.0, "#c8b27a"),
                (0.03, "#b89a52"),
                (0.3, "#a88a46"),
                (0.55, "#8e7a46"),
                (0.78, "#7d6c50"),
                (0.92, "#958a7c"),
                (1.0, "#d8d4cc"),
            ]);
            s.biome_gradient = g(&[(0.0, "#6c7a3a"), (0.5, "#4f6a30"), (1.0, "#7a7c4a")]);
            s.biome_mix = 0.45;
            s.zones = 0.5;
            s.ocean_gradient = g(&[(0.0, "#0d2436"), (0.6, "#1e4a60"), (1.0, "#3f7d86")]);
            s.lakes = 0.02;
            s.ice_caps = 0.05;
            s.snow_line = 0.95;
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.35;
            p.atmosphere.color = c("#8ab4e8");
        }
        PlanetKind::Swamp => {
            let s = &mut p.surface;
            s.scale = 2.2;
            s.warp = 0.6;
            s.ridged = 0.1;
            s.bump = 0.3;
            s.ocean_coverage = 0.18;
            s.gradient = g(&[(0.0, "#3c4a2c"), (0.04, "#2e3d22"), (0.35, "#3a4428"), (0.65, "#4c4a30"), (1.0, "#68644a")]);
            s.biome_gradient = g(&[(0.0, "#2a3a26"), (0.5, "#4a5232"), (1.0, "#5c4c34")]);
            s.biome_mix = 0.6;
            s.biome_scale = 3.5;
            s.ocean_gradient = g(&[(0.0, "#141c14"), (0.6, "#243224"), (1.0, "#3e4c32")]);
            s.lakes = 0.18;
            s.lake_scale = 9.0;
            s.specular = 0.12;
            no_ice(&mut p);
            p.clouds.opacity = 0.7;
            p.clouds.coverage = 0.6;
            p.clouds.sharpness = 0.05;
            p.clouds.scale = 3.5;
            p.clouds.warp = 1.0;
            p.clouds.color = c("#c4ccbc");
            p.atmosphere.color = c("#a4c0a0");
            p.atmosphere.density = 0.14;
            p.atmosphere.haze = 0.18;
        }
        PlanetKind::Fungal => {
            let s = &mut p.surface;
            s.scale = 2.0;
            s.warp = 0.6;
            s.ridged = 0.2;
            s.ocean_coverage = 0.2;
            s.gradient = g(&[
                (0.0, "#c09848"),
                (0.04, "#3f8a6c"),
                (0.3, "#2e7a6a"),
                (0.55, "#7a4a8a"),
                (0.8, "#a64c7c"),
                (1.0, "#d8a050"),
            ]);
            s.biome_gradient = g(&[(0.0, "#c8b030"), (0.35, "#d0567a"), (0.7, "#2c9c8a"), (1.0, "#8a3c9a")]);
            s.biome_mix = 0.7;
            s.biome_scale = 3.2;
            s.ocean_gradient = g(&[(0.0, "#1a1036"), (0.6, "#2c2a60"), (1.0, "#3e6a7a")]);
            s.lakes = 0.05;
            no_ice(&mut p);
            p.clouds.opacity = 0.6;
            p.clouds.coverage = 0.45;
            p.clouds.color = c("#f0e4ec");
            p.atmosphere.color = c("#c89ad8");
            p.atmosphere.density = 0.11;
            p.atmosphere.haze = 0.12;
        }
        PlanetKind::Mountain => {
            let s = &mut p.surface;
            s.scale = 2.0;
            s.octaves = 8;
            s.warp = 0.45;
            s.ridged = 0.8;
            s.bump = 1.0;
            s.ocean_coverage = 0.24;
            s.gradient = g(&[
                (0.0, "#7d7a5c"),
                (0.03, "#4e6a3a"),
                (0.18, "#5d6347"),
                (0.35, "#6c6455"),
                (0.5, "#7d766d"),
                (0.62, "#98938c"),
                (0.7, "#e4eaee"),
                (1.0, "#f4f7f9"),
            ]);
            s.biome_gradient = g(&[(0.0, "#5a5446"), (1.0, "#8a8072")]);
            s.biome_mix = 0.35;
            s.ice_caps = 0.16;
            s.snow_line = 0.64;
            s.lakes = 0.04;
            s.lake_scale = 8.0;
            p.clouds.coverage = 0.4;
            p.atmosphere.density = 0.08;
        }
        PlanetKind::City => {
            let s = &mut p.surface;
            s.scale = 2.6;
            s.warp = 0.25;
            s.ridged = 0.2;
            s.bump = 0.04;
            s.ocean_coverage = 0.03;
            s.ocean_gradient = g(&[(0.0, "#0c1620"), (1.0, "#26404e")]);
            // Rust and umber districts under a pale sky.
            s.gradient = g(&[
                (0.0, "#3a2620"),
                (0.3, "#5a3a2e"),
                (0.6, "#7a5442"),
                (0.85, "#9a7460"),
                (1.0, "#b89a86"),
            ]);
            s.biome_gradient = g(&[(0.0, "#4a2e26"), (0.35, "#6e4636"), (0.7, "#9a7a68"), (1.0, "#6a5650")]);
            s.biome_mix = 0.8;
            s.biome_scale = 4.5;
            s.ice_caps = 0.05;
            s.snow_line = 2.0;
            s.specular = 0.2;
            s.land_specular = 0.06;
            p.clouds.opacity = 0.3;
            p.clouds.coverage = 0.25;
            p.clouds.color = c("#d8d4cc");
            p.atmosphere.color = c("#a9bcd8");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.density = 0.1;
            p.atmosphere.haze = 0.1;
            // A tangle of streets made of countless amber lights, over land
            // and sea, with rings and arcs drawn over it, seen by day too,
            // and white districts among the amber ones.
            p.lights.coverage = 1.0;
            p.lights.sea = 1.0;
            p.lights.intensity = 1.0;
            p.lights.color = c("#ffa04a");
            p.lights.color2 = c("#eef2ff");
            p.lights.color_mix = 0.2;
            p.lights.day = 0.45;
            p.lights.scale = 3.0;
            p.lights.pattern = LightPattern::Filigree;
            p.lights.overlay = LightPattern::Arcs;
            p.lights.overlay_mix = 0.6;
        }
        PlanetKind::Industrial => {
            let s = &mut p.surface;
            s.scale = 2.0;
            s.ridged = 0.3;
            s.ocean_coverage = 0.3;
            s.gradient = g(&[(0.0, "#8a8270"), (0.04, "#6a6650"), (0.35, "#6c6458"), (0.65, "#7a7064"), (1.0, "#a8a49c")]);
            s.biome_gradient = g(&[(0.0, "#4a4a44"), (0.5, "#7a6a52"), (1.0, "#5a5a50")]);
            s.biome_mix = 0.6;
            s.biome_scale = 3.0;
            s.ocean_gradient = g(&[(0.0, "#141c22"), (0.6, "#2a3a40"), (1.0, "#4a5a58")]);
            // Quarries: stepped pits.
            s.terraces = 0.35;
            s.craters = 0.15;
            s.crater_scale = 6.0;
            s.ice_caps = 0.05;
            s.snow_line = 2.0;
            p.lights.coverage = 0.55;
            p.lights.sea = 0.2;
            p.lights.intensity = 1.0;
            p.lights.color = c("#ffc070");
            p.lights.pattern = LightPattern::Grid;
            // Smog.
            p.clouds.opacity = 0.55;
            p.clouds.coverage = 0.4;
            p.clouds.sharpness = 0.05;
            p.clouds.color = c("#b8ac98");
            p.atmosphere.color = c("#c8b898");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.density = 0.13;
            p.atmosphere.haze = 0.2;
        }
        PlanetKind::Ocean => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.985;
            s.ocean_gradient = g(&[(0.0, "#0b1a2a"), (0.6, "#1b3850"), (0.9, "#2a536c"), (1.0, "#4a7888")]);
            s.gradient = g(&[(0.0, "#bfb592"), (0.1, "#6f845a"), (0.5, "#56704a"), (1.0, "#8a8775")]);
            s.biome_mix = 0.3;
            s.ice_caps = 0.08;
            // Islands are too low for snow: peaks would show as white specks.
            s.snow_line = 2.0;
            s.specular = 0.15;
            p.clouds.opacity = 0.6;
            p.clouds.coverage = 0.6;
            p.clouds.scale = 4.0;
            p.clouds.sharpness = 0.2;
            p.clouds.stretch = 2.2;
            p.clouds.color = c("#dfe6ea");
            p.atmosphere.color = c("#7fa6d0");
            p.atmosphere.intensity = 0.85;
            p.atmosphere.density = 0.11;
            p.atmosphere.haze = 0.12;
        }
        PlanetKind::Archipelago => {
            let s = &mut p.surface;
            s.scale = 3.2;
            s.warp = 0.5;
            s.ridged = 0.1;
            s.ocean_coverage = 0.9;
            s.gradient = g(&[(0.0, "#e6dcb4"), (0.08, "#7cae5a"), (0.4, "#3f7a3a"), (0.8, "#5c6e48"), (1.0, "#8c8c7a")]);
            s.biome_gradient = g(&[(0.0, "#4f9a4a"), (1.0, "#2e6a34")]);
            s.biome_mix = 0.4;
            s.ocean_gradient = g(&[
                (0.0, "#0a3a5a"),
                (0.45, "#13718e"),
                (0.8, "#28b0b4"),
                (0.95, "#5ad8c8"),
                (1.0, "#a8ecd8"),
            ]);
            s.specular = 0.3;
            no_ice(&mut p);
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.32;
            p.clouds.sharpness = 0.45;
            p.clouds.scale = 4.5;
            p.atmosphere.color = c("#8cc8f0");
            p.atmosphere.intensity = 0.9;
        }
        PlanetKind::Storm => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.995;
            s.ocean_gradient = g(&[(0.0, "#0b1820"), (0.6, "#1a3040"), (1.0, "#2c4858")]);
            s.gradient = g(&[(0.0, "#6e7270"), (1.0, "#8c8e8a")]);
            s.ice_caps = 0.04;
            s.snow_line = 2.0;
            s.specular = 0.25;
            p.clouds.opacity = 0.92;
            p.clouds.coverage = 0.78;
            p.clouds.scale = 3.2;
            p.clouds.warp = 1.6;
            p.clouds.sharpness = 0.3;
            p.clouds.stretch = 2.6;
            p.clouds.color = c("#d4dce2");
            p.atmosphere.color = c("#9cb4d0");
            p.atmosphere.density = 0.13;
            p.atmosphere.haze = 0.16;
        }
        PlanetKind::Desert | PlanetKind::Oasis => {
            let s = &mut p.surface;
            s.scale = 1.8;
            s.warp = 0.45;
            s.ridged = 0.35;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#4d2414"), (0.3, "#87401f"), (0.55, "#b45a2c"), (0.8, "#cf7d45"), (1.0, "#e6a875")]);
            s.biome_gradient = g(&[(0.0, "#3e1e12"), (0.5, "#6e3520"), (1.0, "#a85d3c")]);
            s.biome_mix = 0.45;
            s.biome_scale = 1.2;
            s.ice_caps = 0.05;
            s.snow_line = 2.0;
            s.ice_color = c("#f4ece6");
            s.craters = 0.25;
            s.crater_scale = 5.0;
            s.crater_depth = 0.3;
            s.specular = 0.0;
            p.clouds.opacity = 0.0;
            thin_air(&mut p, "#e8a47a");
            if kind == PlanetKind::Oasis {
                let s = &mut p.surface;
                s.lakes = 0.07;
                s.lake_scale = 7.0;
                s.ocean_gradient = g(&[(0.0, "#0e2a3e"), (0.6, "#1c5068"), (1.0, "#3a8090")]);
                s.specular = 0.35;
                s.ice_caps = 0.08;
                p.clouds.opacity = 0.5;
                p.clouds.coverage = 0.15;
                p.clouds.sharpness = 0.5;
                p.atmosphere.intensity = 0.6;
                p.atmosphere.density = 0.05;
            }
        }
        PlanetKind::Dune => {
            let s = &mut p.surface;
            s.scale = 1.7;
            s.warp = 0.4;
            s.ridged = 0.4;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#d8b880"), (0.3, "#cfa86c"), (0.55, "#b98a56"), (0.75, "#a06e44"), (1.0, "#c8a47c")]);
            s.biome_gradient = g(&[(0.0, "#e8d0a0"), (1.0, "#a87c52")]);
            s.biome_mix = 0.4;
            s.biome_scale = 1.6;
            s.dunes = 0.85;
            s.dune_scale = 1.2;
            s.terraces = 0.35;
            s.specular = 0.0;
            no_ice(&mut p);
            p.clouds.opacity = 0.0;
            thin_air(&mut p, "#f0caa0");
            p.atmosphere.intensity = 0.55;
            p.atmosphere.density = 0.05;
            p.atmosphere.haze = 0.06;
        }
        PlanetKind::Canyon => {
            let s = &mut p.surface;
            s.scale = 2.0;
            s.warp = 0.5;
            s.ridged = 0.55;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#6a2e1a"), (0.25, "#9a4a26"), (0.5, "#c46a34"), (0.75, "#d88c4c"), (1.0, "#e8b070")]);
            s.biome_gradient = g(&[(0.0, "#7a3a22"), (1.0, "#b0623a")]);
            s.biome_mix = 0.4;
            s.terraces = 0.75;
            s.cracks = 0.75;
            s.crack_scale = 2.2;
            s.crack_width = 0.45;
            s.crack_color = c("#3a160c");
            s.crack_depth = 0.8;
            s.craters = 0.15;
            s.specular = 0.0;
            no_ice(&mut p);
            p.clouds.opacity = 0.0;
            thin_air(&mut p, "#f0a070");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.06;
            p.atmosphere.haze = 0.08;
        }
        PlanetKind::Salt => {
            let s = &mut p.surface;
            s.scale = 1.6;
            s.warp = 0.35;
            s.ridged = 0.45;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#f2efe8"), (0.45, "#e6e0d6"), (0.7, "#c8b8a8"), (0.85, "#9a5a44"), (1.0, "#7c3a2a")]);
            s.biome_gradient = g(&[(0.0, "#f8f6f2"), (1.0, "#d8ccc0")]);
            s.biome_mix = 0.4;
            // The red soil shows through the cracked crust.
            s.cracks = 0.6;
            s.crack_scale = 3.5;
            s.crack_width = 0.35;
            s.crack_color = c("#b23a24");
            s.crack_depth = 0.2;
            s.specular = 0.0;
            s.land_specular = 0.12;
            no_ice(&mut p);
            p.clouds.opacity = 0.3;
            p.clouds.coverage = 0.15;
            p.atmosphere.color = c("#d8e4f4");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.density = 0.05;
        }
        PlanetKind::Lava => {
            let s = &mut p.surface;
            s.warp = 0.5;
            s.ridged = 0.55;
            s.ocean_coverage = 0.4;
            s.ocean_gradient = g(&[(0.0, "#ffd060"), (0.4, "#ff7a18"), (1.0, "#a8200a")]);
            s.emission = 1.0;
            s.specular = 0.1;
            s.gradient = g(&[(0.0, "#1c1412"), (0.5, "#2e2422"), (0.8, "#433633"), (1.0, "#5e504c")]);
            s.biome_gradient = g(&[(0.0, "#120c0b"), (1.0, "#3a2a26")]);
            s.biome_mix = 0.2;
            no_ice(&mut p);
            p.clouds.opacity = 0.35;
            p.clouds.coverage = 0.25;
            p.clouds.color = c("#3a3330");
            p.atmosphere.color = c("#ff7a40");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.05;
            p.atmosphere.haze = 0.05;
            p.atmosphere.glow = 0.08;
            p.atmosphere.glow_size = 0.08;
        }
        PlanetKind::Volcanic => {
            let s = &mut p.surface;
            s.scale = 1.8;
            s.warp = 0.5;
            s.ridged = 0.6;
            s.ocean_coverage = 0.06;
            s.gradient = g(&[(0.0, "#140e0c"), (0.4, "#221816"), (0.75, "#33261f"), (1.0, "#4a3a32")]);
            s.biome_gradient = g(&[(0.0, "#0c0807"), (1.0, "#2a1e1a")]);
            s.biome_mix = 0.3;
            s.ocean_gradient = g(&[(0.0, "#ffe080"), (0.4, "#ff8a20"), (1.0, "#b0240a")]);
            s.emission = 1.0;
            s.specular = 0.1;
            s.lakes = 0.03;
            s.lake_scale = 8.0;
            s.cracks = 0.8;
            s.crack_scale = 2.6;
            s.crack_width = 0.35;
            s.crack_color = c("#ff7a1a");
            s.crack_glow = 1.4;
            s.crack_depth = 0.4;
            no_ice(&mut p);
            p.clouds.opacity = 0.45;
            p.clouds.coverage = 0.3;
            p.clouds.color = c("#2c2624");
            p.atmosphere.color = c("#ff6a30");
            p.atmosphere.intensity = 0.55;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.06;
            p.atmosphere.haze = 0.08;
            p.atmosphere.glow = 0.07;
            p.atmosphere.glow_size = 0.08;
        }
        PlanetKind::Tundra => {
            let s = &mut p.surface;
            s.scale = 1.8;
            s.warp = 0.4;
            s.ridged = 0.45;
            s.ocean_coverage = 0.12;
            s.gradient = g(&[
                (0.0, "#7a7668"),
                (0.05, "#6a6a58"),
                (0.3, "#7c7866"),
                (0.55, "#908a7c"),
                (0.7, "#b0aca4"),
                (0.78, "#e6ebee"),
                (1.0, "#f6f8fa"),
            ]);
            s.biome_gradient = g(&[(0.0, "#5a6050"), (1.0, "#a49a86")]);
            s.biome_mix = 0.4;
            s.ocean_gradient = g(&[(0.0, "#1a2a36"), (0.6, "#33505e"), (1.0, "#6a8a96")]);
            s.lakes = 0.06;
            s.lake_scale = 8.0;
            s.ice_caps = 0.32;
            s.snow_line = 0.66;
            s.specular = 0.25;
            p.clouds.opacity = 0.7;
            p.clouds.coverage = 0.5;
            p.clouds.color = c("#eef2f6");
            p.atmosphere.color = c("#a8c4e8");
            p.atmosphere.intensity = 0.8;
        }
        PlanetKind::Ice => {
            let s = &mut p.surface;
            s.warp = 0.3;
            s.ridged = 0.65;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#7fa6bf"), (0.35, "#b9d2e2"), (0.7, "#e2eef5"), (1.0, "#ffffff")]);
            s.biome_gradient = g(&[(0.0, "#9fb8c8"), (1.0, "#e8f0f4")]);
            s.biome_mix = 0.35;
            s.craters = 0.15;
            s.specular = 0.0;
            s.land_specular = 0.15;
            s.cracks = 0.35;
            s.crack_scale = 2.5;
            s.crack_width = 0.12;
            s.crack_color = c("#6e94b0");
            s.crack_depth = 0.25;
            no_ice(&mut p);
            p.clouds.opacity = 0.25;
            p.clouds.coverage = 0.3;
            p.atmosphere.color = c("#bfe2ff");
            p.atmosphere.intensity = 0.55;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.04;
            p.atmosphere.glow = 0.04;
            p.atmosphere.glow_size = 0.065;
        }
        PlanetKind::Crystal => {
            let s = &mut p.surface;
            s.scale = 2.2;
            s.warp = 0.25;
            s.ridged = 0.8;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#3c4a78"), (0.35, "#6a86b8"), (0.7, "#a8c8e8"), (1.0, "#e8f4ff")]);
            s.biome_gradient = g(&[(0.0, "#7a5ab0"), (1.0, "#c0d8f4")]);
            s.biome_mix = 0.4;
            s.biome_scale = 2.5;
            s.cracks = 0.65;
            s.crack_scale = 3.5;
            s.crack_width = 0.2;
            s.crack_color = c("#7cf0ff");
            s.crack_glow = 0.9;
            s.crack_depth = 0.1;
            s.terraces = 0.3;
            s.specular = 0.0;
            s.land_specular = 0.3;
            no_ice(&mut p);
            p.clouds.opacity = 0.2;
            p.clouds.coverage = 0.2;
            p.atmosphere.color = c("#a8d8ff");
            p.atmosphere.intensity = 0.7;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.05;
            p.atmosphere.glow = 0.05;
            p.atmosphere.glow_size = 0.07;
        }
        PlanetKind::Barren | PlanetKind::Moon => {
            let s = &mut p.surface;
            s.warp = 0.2;
            s.ridged = 0.1;
            s.ocean_coverage = 0.0;
            s.specular = 0.0;
            s.craters = 0.75;
            s.crater_scale = 4.5;
            s.crater_depth = 0.55;
            s.bump = 0.8;
            if kind == PlanetKind::Barren {
                s.gradient = g(&[(0.0, "#2f2926"), (0.4, "#5a4e46"), (0.75, "#7e7066"), (1.0, "#a5978a")]);
                s.biome_gradient = g(&[(0.0, "#3e3632"), (1.0, "#6a5f58")]);
                s.biome_mix = 0.4;
                s.biome_scale = 1.4;
            } else {
                s.gradient = g(&[(0.0, "#3c3c3d"), (0.45, "#77767a"), (0.8, "#a8a6a6"), (1.0, "#cfcdca")]);
                s.biome_gradient = g(&[(0.0, "#2e2e30"), (1.0, "#5a5a5c")]);
                s.biome_mix = 0.55;
                s.biome_scale = 1.1;
                s.craters = 0.85;
                s.crater_depth = 0.6;
            }
            no_ice(&mut p);
            p.clouds.opacity = 0.0;
            p.atmosphere.intensity = 0.0;
            p.atmosphere.haze = 0.0;
            p.atmosphere.glow = 0.0;
        }
        PlanetKind::Dark => {
            let s = &mut p.surface;
            s.scale = 1.9;
            s.warp = 0.55;
            s.ridged = 0.7;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#0c0c10"), (0.5, "#18181e"), (0.8, "#24242c"), (1.0, "#34343e")]);
            s.biome_gradient = g(&[(0.0, "#100c14"), (1.0, "#2a2230")]);
            s.biome_mix = 0.4;
            s.craters = 0.2;
            // Lightning-lit fissures.
            s.cracks = 0.35;
            s.crack_scale = 3.0;
            s.crack_width = 0.12;
            s.crack_color = c("#8ab0ff");
            s.crack_glow = 0.45;
            s.crack_depth = 0.2;
            s.specular = 0.0;
            s.land_specular = 0.05;
            no_ice(&mut p);
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.55;
            p.clouds.sharpness = 0.2;
            p.clouds.warp = 1.4;
            p.clouds.color = c("#3a3448");
            p.atmosphere.color = c("#7a6ab8");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.density = 0.1;
            p.atmosphere.haze = 0.15;
        }
        PlanetKind::Toxic => {
            let s = &mut p.surface;
            s.style = SurfaceStyle::Banded;
            s.scale = 1.3;
            s.octaves = 6;
            s.warp = 0.9;
            s.bands = 3.0;
            s.turbulence = 1.4;
            s.bump = 0.0;
            s.specular = 0.0;
            s.gradient = g(&[(0.0, "#9b7a3a"), (0.35, "#c9a862"), (0.7, "#e3cc8e"), (1.0, "#f3e6b8")]);
            p.clouds.opacity = 0.0;
            p.atmosphere.color = c("#f2d98e");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.thickness = 0.045;
            p.atmosphere.density = 0.22;
            p.atmosphere.haze = 0.2;
            p.atmosphere.glow = 0.08;
            p.atmosphere.glow_size = 0.09;
        }
        PlanetKind::GasGiant => {
            let s = &mut p.surface;
            s.style = SurfaceStyle::Banded;
            s.scale = 2.0;
            s.octaves = 6;
            s.warp = 0.6;
            s.bands = 7.0;
            s.turbulence = 0.45;
            s.bump = 0.0;
            s.specular = 0.0;
            s.storms = 0.3;
            s.gradient = g(&[
                (0.0, "#7c4f34"),
                (0.2, "#b8875c"),
                (0.45, "#e2cfac"),
                (0.6, "#f1e7d4"),
                (0.8, "#c09068"),
                (1.0, "#8f6446"),
            ]);
            p.clouds.opacity = 0.0;
            p.atmosphere.color = c("#ffe6c0");
            p.atmosphere.intensity = 0.5;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.07;
            p.atmosphere.haze = 0.05;
            p.atmosphere.glow = 0.05;
            p.atmosphere.glow_size = 0.065;
        }
        PlanetKind::CloudGiant => {
            let s = &mut p.surface;
            s.style = SurfaceStyle::Banded;
            s.scale = 1.8;
            s.octaves = 6;
            s.warp = 0.6;
            s.bands = 6.0;
            s.turbulence = 0.5;
            s.bump = 0.0;
            s.specular = 0.0;
            s.storms = 0.35;
            s.storm_color = c("#f4dcb4");
            s.gradient = g(&[(0.0, "#b86a3a"), (0.25, "#d89a5a"), (0.5, "#f0c890"), (0.7, "#e8b070"), (1.0, "#c07a48")]);
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.4;
            p.clouds.scale = 3.5;
            p.clouds.stretch = 4.0;
            p.clouds.sharpness = 0.4;
            p.clouds.warp = 1.0;
            p.clouds.color = c("#fff4e4");
            p.atmosphere.color = c("#ffd8a8");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.08;
            p.atmosphere.haze = 0.06;
            p.atmosphere.glow = 0.05;
            p.atmosphere.glow_size = 0.065;
        }
        PlanetKind::HotGiant => {
            let s = &mut p.surface;
            s.style = SurfaceStyle::Banded;
            s.scale = 1.6;
            s.octaves = 6;
            s.warp = 0.8;
            s.bands = 5.0;
            s.turbulence = 0.8;
            s.bump = 0.0;
            s.specular = 0.0;
            s.emission = 0.35;
            s.storms = 0.15;
            s.storm_color = c("#ffa040");
            s.gradient = g(&[(0.0, "#2a0c08"), (0.3, "#5a1a10"), (0.55, "#8a3018"), (0.8, "#c0582a"), (1.0, "#4a140c")]);
            p.clouds.opacity = 0.0;
            p.atmosphere.color = c("#ff7040");
            p.atmosphere.intensity = 0.7;
            p.atmosphere.thickness = 0.035;
            p.atmosphere.density = 0.1;
            p.atmosphere.haze = 0.1;
            p.atmosphere.glow = 0.08;
            p.atmosphere.glow_size = 0.08;
        }
        PlanetKind::IceGiant => {
            let s = &mut p.surface;
            s.style = SurfaceStyle::Banded;
            s.scale = 1.5;
            s.octaves = 5;
            s.warp = 0.35;
            s.bands = 5.0;
            s.turbulence = 0.25;
            s.bump = 0.0;
            s.specular = 0.0;
            s.storm_color = c("#2e5c8a");
            s.gradient = g(&[(0.0, "#4d93a6"), (0.4, "#6fb9c8"), (0.7, "#8ccfd8"), (1.0, "#b4e6ec")]);
            p.clouds.opacity = 0.0;
            p.atmosphere.color = c("#a8ecff");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.thickness = 0.035;
            p.atmosphere.density = 0.1;
            p.atmosphere.haze = 0.15;
            p.atmosphere.glow = 0.07;
            p.atmosphere.glow_size = 0.08;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_roundtrip() {
        for k in PlanetKind::ALL {
            assert_eq!(k.name().parse::<PlanetKind>().unwrap(), k);
            assert_eq!(planet(k).kind, k);
        }
        assert_eq!("Gas-Giant".parse::<PlanetKind>().unwrap(), PlanetKind::GasGiant);
        assert!("plasma".parse::<PlanetKind>().is_err());
    }

    #[test]
    fn every_kind_is_listed_once() {
        let mut names: Vec<_> = PlanetKind::ALL.iter().map(|k| k.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PlanetKind::ALL.len());
        for k in PlanetKind::ALL {
            assert_eq!(k.is_giant(), planet(k).surface.style == SurfaceStyle::Banded && k != PlanetKind::Toxic, "{k}");
        }
    }

    #[test]
    fn hot_kinds_are_hotter_than_cold_ones() {
        use PlanetKind::*;
        assert!(Lava.allows(1200.0) && Lava.allows(500.0) && !Lava.allows(300.0));
        assert!(Terran.allows(280.0) && !Terran.allows(150.0));
        assert!(Forest.allows(280.0) && Mountain.allows(220.0) && City.allows(300.0));
        // Giants may drift into the warm zone (hosting habitable moons).
        assert!(GasGiant.allows(280.0) && !GasGiant.allows(400.0));
        assert!(IceGiant.allows(60.0) && !IceGiant.allows(280.0));
        assert!(Barren.allows(50.0) && Barren.allows(1500.0));
        // Zones run hot to cold.
        let order = [HotGiant, Lava, Toxic, Terran, Tundra, IceGiant];
        for w in order.windows(2) {
            assert!(w[0].temperature_range().1 >= w[1].temperature_range().1, "{} vs {}", w[0], w[1]);
        }
    }
}
