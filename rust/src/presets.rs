//! Built-in planet kinds and their default parameters.
//!
//! A config picks a `kind` and overrides only what it wants: the loader merges
//! the user's table over the preset (see [`crate::config`]). Every kind is
//! built from the same parameters, so any world can be turned into any other.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::color::{Color, Gradient};
use crate::planet::{CloudPattern, LightPattern, PlanetParams, SurfaceStyle};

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
    // Famous worlds: each one a take on an iconic planet, built on a family.
    WorldCity,
    Bog,
    SandSea,
    Snowball,
    ForestMoon,
    TreeWorld,
    FireWorld,
    RainWorld,
    CloudCity,
    RedRock,
    Garden,
    Sinkhole,
    TombWorld,
    RedMist,
    DeepSea,
    Glacier,
    RainJungle,
    MagmaWorld,
    GlassDesert,
    IslandSea,
    // Placed on purpose ([`crate::extras`]), never by the placement rule.
    Dwarf,
    Comet,
    Station,
    Shipyard,
    Wreck,
}

impl PlanetKind {
    /// Every kind, grouped by family (see [`PlanetKind::group`]), famous
    /// worlds first.
    pub const ALL: [PlanetKind; 55] = [
        PlanetKind::WorldCity,
        PlanetKind::Garden,
        PlanetKind::ForestMoon,
        PlanetKind::TreeWorld,
        PlanetKind::RainJungle,
        PlanetKind::Bog,
        PlanetKind::RedMist,
        PlanetKind::IslandSea,
        PlanetKind::DeepSea,
        PlanetKind::RainWorld,
        PlanetKind::SandSea,
        PlanetKind::GlassDesert,
        PlanetKind::Sinkhole,
        PlanetKind::RedRock,
        PlanetKind::TombWorld,
        PlanetKind::FireWorld,
        PlanetKind::MagmaWorld,
        PlanetKind::Snowball,
        PlanetKind::Glacier,
        PlanetKind::CloudCity,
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
        PlanetKind::Dwarf,
        PlanetKind::Comet,
        PlanetKind::GasGiant,
        PlanetKind::CloudGiant,
        PlanetKind::HotGiant,
        PlanetKind::IceGiant,
        PlanetKind::Station,
        PlanetKind::Shipyard,
        PlanetKind::Wreck,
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
            PlanetKind::WorldCity => "world_city",
            PlanetKind::Bog => "bog",
            PlanetKind::SandSea => "sand_sea",
            PlanetKind::Snowball => "snowball",
            PlanetKind::ForestMoon => "forest_moon",
            PlanetKind::TreeWorld => "tree_world",
            PlanetKind::FireWorld => "fire_world",
            PlanetKind::RainWorld => "rain_world",
            PlanetKind::CloudCity => "cloud_city",
            PlanetKind::RedRock => "red_rock",
            PlanetKind::Garden => "garden",
            PlanetKind::Sinkhole => "sinkhole",
            PlanetKind::TombWorld => "tomb_world",
            PlanetKind::RedMist => "red_mist",
            PlanetKind::DeepSea => "deep_sea",
            PlanetKind::Glacier => "glacier",
            PlanetKind::RainJungle => "rain_jungle",
            PlanetKind::MagmaWorld => "magma_world",
            PlanetKind::GlassDesert => "glass_desert",
            PlanetKind::IslandSea => "island_sea",
            PlanetKind::Dwarf => "dwarf",
            PlanetKind::Comet => "comet",
            PlanetKind::Station => "station",
            PlanetKind::Shipyard => "shipyard",
            PlanetKind::Wreck => "wreck",
        }
    }

    /// Bodies the generator places on purpose ([`crate::extras`]), never by
    /// the placement rule: dwarf planets, comets, stations, shipyards, wrecks.
    pub const fn is_special(self) -> bool {
        use PlanetKind::*;
        matches!(self, Dwarf | Comet | Station | Shipyard | Wreck)
    }

    /// Built, not formed: stations, shipyards and wrecks.
    pub const fn is_artificial(self) -> bool {
        use PlanetKind::*;
        matches!(self, Station | Shipyard | Wreck)
    }

    /// A sphere of land and air. Comets and what people built are drawn
    /// otherwise ([`crate::special`]), and cannot be destroyed in stages.
    pub const fn has_surface(self) -> bool {
        use PlanetKind::*;
        !matches!(self, Comet | Station | Shipyard | Wreck)
    }

    /// The iconic planet a famous kind is modeled on; `None` for the others.
    pub fn famous(self) -> Option<&'static str> {
        use PlanetKind::*;
        Some(match self {
            WorldCity => "Coruscant",
            Bog => "Dagobah",
            SandSea => "Tatooine",
            Snowball => "Hoth",
            ForestMoon => "Endor",
            TreeWorld => "Kashyyyk",
            FireWorld => "Mustafar",
            RainWorld => "Kamino",
            CloudCity => "Bespin",
            RedRock => "Geonosis",
            Garden => "Naboo",
            Sinkhole => "Utapau",
            TombWorld => "Moraband",
            RedMist => "Dathomir",
            DeepSea => "Mon Cala",
            Glacier => "Ilum",
            RainJungle => "Rodia",
            MagmaWorld => "Sullust",
            GlassDesert => "Mandalore",
            IslandSea => "Ahch-To",
            _ => return None,
        })
    }

    /// The family a famous kind is built on (its placement, size and
    /// habitability); the kind itself for the others.
    pub fn base(self) -> PlanetKind {
        use PlanetKind::*;
        match self {
            WorldCity => City,
            Bog => Swamp,
            SandSea => Dune,
            Snowball | Glacier => Ice,
            ForestMoon | RedMist => Forest,
            TreeWorld | RainJungle => Jungle,
            FireWorld | MagmaWorld => Volcanic,
            RainWorld => Storm,
            DeepSea | IslandSea => Ocean,
            CloudCity => CloudGiant,
            RedRock => Canyon,
            Garden => Terran,
            Sinkhole | GlassDesert => Desert,
            TombWorld => Dark,
            _ => self,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PlanetKind::Terran => "Earth-like: oceans, continents, biomes, ice caps, clouds (Alderaan-like)",
            PlanetKind::Forest => "Lush forest world: green continents, lakes and narrow seas",
            PlanetKind::Mountain => "Rugged highlands: ridged ranges, snowfields, valley lakes",
            PlanetKind::Ocean => "Water world with scattered islands and heavy clouds",
            PlanetKind::City => "Ecumenopolis: one city covering the world, a filigree of countless lights",
            PlanetKind::Desert => "Mars-like dusty red world, light craters, thin air",
            PlanetKind::Lava => "Dark basalt crust with glowing lava seas",
            PlanetKind::Ice => "Frozen world with ridged cracks",
            PlanetKind::Barren => "Airless cratered rock (Mercury-like)",
            PlanetKind::Moon => "Grey cratered moon with dark maria",
            PlanetKind::Toxic => "Thick yellow cloud deck (Venus-like)",
            PlanetKind::GasGiant => "Banded giant with oval storms (Yavin-like)",
            PlanetKind::IceGiant => "Pale cyan Uranus/Neptune-like giant",
            PlanetKind::Savanna => "Golden grasslands, scattered seas, green belts (Lothal-like)",
            PlanetKind::Jungle => "Dense rainforest and winding rivers under heavy clouds (Yavin IV-like)",
            PlanetKind::Swamp => "Murky bogs and countless lakes under mist",
            PlanetKind::Archipelago => "Turquoise shallows dotted with island chains (Scarif-like)",
            PlanetKind::Storm => "Ocean world under endless storms",
            PlanetKind::Fungal => "Vivid alien flora in magenta, teal and gold (Felucia-like)",
            PlanetKind::Tundra => "Cold steppe, frozen lakes and wide snowfields (Kijimi / Jedha-like)",
            PlanetKind::Dune => "Pale sand seas, rippled dunes and mesas (Jakku-like)",
            PlanetKind::Canyon => "Orange rock cut by canyons and stepped mesas",
            PlanetKind::Oasis => "Red desert dotted with small lakes, thin air (a Mars with water)",
            PlanetKind::Salt => "White salt crust cracked open on red soil (Crait-like)",
            PlanetKind::Crystal => "Crystalline ice shot through with glowing veins (Christophsis-like)",
            PlanetKind::Volcanic => "Black crust split by rivers of lava",
            PlanetKind::Dark => "Shadowed world of black rock under violet storms (Exegol-like)",
            PlanetKind::Industrial => "Smog-veiled industry, quarries and grid cities (Corellia / Kessel-like)",
            PlanetKind::CloudGiant => "Banded giant wrapped in towering clouds",
            PlanetKind::HotGiant => "Scorched giant hugging its star, glowing deep red",
            PlanetKind::WorldCity => "Coruscant: rust-brown city from pole to pole, amber filigree and rings of light day and night, ice caps, high smog",
            PlanetKind::Bog => "Dagobah: dark green bogs and countless pools under thick fog and low clouds",
            PlanetKind::SandSea => "Tatooine: pale tan sand seas and rocky wastes, cloudless, a few lonely outposts",
            PlanetKind::Snowball => "Hoth: white ice and snow ridges swept by blizzard streaks",
            PlanetKind::ForestMoon => "Endor: deep green forest, small lakes and narrow seas, scattered white clouds",
            PlanetKind::TreeWorld => "Kashyyyk: giant forest and coastal shallows under towering storm cells",
            PlanetKind::FireWorld => "Mustafar: black rock torn by glowing lava rivers under ash clouds and volcanic lightning",
            PlanetKind::RainWorld => "Kamino: endless grey-blue sea under spiralling storms, lightning and stilt cities",
            PlanetKind::CloudCity => "Bespin: salmon and cream banded giant under drifting cloud belts, a city floating in them",
            PlanetKind::RedRock => "Geonosis: red-orange rock, mesas and canyons, meteor craters and a ring of debris",
            PlanetKind::Garden => "Naboo: green plains, swamps and lakes, blue seas and soft clouds",
            PlanetKind::Sinkhole => "Utapau: pale lime plains pierced by huge dark sinkholes under swirling clouds",
            PlanetKind::TombWorld => "Moraband: blood-red canyons and dust storms under a crimson sky",
            PlanetKind::RedMist => "Dathomir: crimson forests and swamps under scattered white clouds",
            PlanetKind::DeepSea => "Mon Cala: deep blue ocean, reefs and floating cities under great cyclones",
            PlanetKind::Glacier => "Ilum: white ice sheets with blue crevasses under swirling snow clouds",
            PlanetKind::RainJungle => "Rodia: green swamp-jungle mottled under swirling rain clouds",
            PlanetKind::MagmaWorld => "Sullust: ochre ash plains split by a red-hot network of lava, smoking volcanoes",
            PlanetKind::GlassDesert => "Mandalore: pale grey-beige wasteland of glassed sand under dust",
            PlanetKind::IslandSea => "Ahch-To: grey ocean dotted with rocky islets under heavy grey clouds",
            PlanetKind::Dwarf => "Dwarf planet: a small world of ice and tan rock far out, cratered, airless (Pluto-like)",
            PlanetKind::Comet => "Comet: a bright head in a glowing coma, its tails streaming away from the star",
            PlanetKind::Station => "Space station: rings of hull plating on a central spindle, windows lit",
            PlanetKind::Shipyard => "Orbital shipyard: a lattice of docks around a hull under construction, work lights",
            PlanetKind::Wreck => "Derelict: a warship hull broken in pieces, scorched, still smouldering",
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
            Dwarf | Comet => "minor",
            GasGiant | CloudGiant | HotGiant | IceGiant => "giant",
            Station | Shipyard | Wreck => "built",
            _ => "famous",
        }
    }

    pub fn is_giant(self) -> bool {
        use PlanetKind::*;
        matches!(self.base(), GasGiant | IceGiant | CloudGiant | HotGiant)
    }

    /// Worlds people live on in the open: earthlike kinds and city worlds.
    pub fn is_habitable(self) -> bool {
        use PlanetKind::*;
        matches!(
            self.base(),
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
    /// | dwarf, comet, station, shipyard, wreck | any | placed on purpose ([`crate::extras`]) |
    ///
    /// Famous worlds follow their family (see [`PlanetKind::base`]).
    pub fn temperature_range(self) -> (f32, f32) {
        use PlanetKind::*;
        match self.base() {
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
            Dwarf | Comet | Station | Shipyard | Wreck => (0.0, 5000.0),
            famous => unreachable!("{famous} has no family"),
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
            // Steamy convection and thunderstorms.
            p.clouds.pattern = CloudPattern::Cells;
            p.clouds.tempests = 0.3;
            p.clouds.lightning = 0.6;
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
            // Mist hanging over the bogs.
            p.clouds.veil = 0.35;
            p.clouds.veil_coverage = 0.7;
            p.clouds.veil_color = c("#b4c0a8");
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
            // Smog.
            p.clouds.veil = 0.3;
            p.clouds.veil_coverage = 0.65;
            p.clouds.veil_color = c("#a89a84");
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
            p.clouds.cyclones = 0.3;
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
            // Cyclones, thunderstorms and a high grey veil.
            p.clouds.cyclones = 0.7;
            p.clouds.tempests = 0.4;
            p.clouds.lightning = 0.8;
            p.clouds.veil = 0.25;
            p.clouds.veil_color = c("#c8d0d8");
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
            p.clouds.pattern = CloudPattern::Streaks; // blizzards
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
            p.clouds.tempests = 0.5;
            p.clouds.lightning = 1.0;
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
            p.clouds.veil = 0.3;
            p.clouds.veil_color = c("#fff0dc");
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
        PlanetKind::Dwarf => {
            // Pale ice over tan and rust-brown plains, craters, no air.
            let s = &mut p.surface;
            s.warp = 0.35;
            s.ridged = 0.2;
            s.ocean_coverage = 0.0;
            s.specular = 0.0;
            s.land_specular = 0.1;
            s.craters = 0.55;
            s.crater_scale = 4.0;
            s.crater_depth = 0.45;
            s.bump = 0.6;
            s.gradient = g(&[(0.0, "#4a3528"), (0.35, "#8a6a52"), (0.7, "#c8b49c"), (1.0, "#efe6da")]);
            s.biome_gradient = g(&[(0.0, "#6a3a24"), (1.0, "#e8dcc8")]);
            s.biome_mix = 0.45;
            s.biome_scale = 1.3;
            no_ice(&mut p);
            p.clouds.opacity = 0.0;
            p.atmosphere.intensity = 0.0;
            p.atmosphere.haze = 0.0;
            p.atmosphere.glow = 0.0;
        }
        // Drawn without a surface ([`crate::special`]): the gradient gives the
        // hull (or the comet's dust), the lights their windows.
        PlanetKind::Comet | PlanetKind::Station | PlanetKind::Shipyard | PlanetKind::Wreck => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.0;
            s.specular = 0.0;
            s.craters = 0.0;
            s.gradient = match kind {
                PlanetKind::Comet => g(&[(0.0, "#5a5048"), (0.6, "#e8dcc0"), (1.0, "#fff4e0")]),
                PlanetKind::Wreck => g(&[(0.0, "#2a2a2c"), (0.6, "#6a6866"), (1.0, "#8a8682")]),
                _ => g(&[(0.0, "#3a3e44"), (0.6, "#a4a8ae"), (1.0, "#d4d6da")]),
            };
            no_ice(&mut p);
            p.clouds.opacity = 0.0;
            p.atmosphere.intensity = 0.0;
            p.atmosphere.haze = 0.0;
            p.atmosphere.glow = 0.0;
            p.lights.color = c("#ffd49a");
            p.lights.color2 = c("#bfe0ff");
        }
        _ => return famous_world(kind),
    }
    p
}

/// Light settings for a famous world: `coverage` of the land, `pattern`,
/// `color`, the rest as defaults.
fn lit(p: &mut PlanetParams, coverage: f32, pattern: LightPattern, color: &str) {
    p.lights.coverage = coverage;
    p.lights.pattern = pattern;
    p.lights.color = c(color);
}

/// Famous worlds: the preset of their family, reworked after the planet
/// they are modeled on.
fn famous_world(kind: PlanetKind) -> PlanetParams {
    use LightPattern::*;
    use PlanetKind::*;
    let mut p = planet(kind.base());
    p.kind = kind;
    match kind {
        WorldCity => {
            // Polar caps and a smog veil over the rust-and-amber city.
            let s = &mut p.surface;
            s.ocean_coverage = 0.0;
            s.ice_caps = 0.07;
            s.ice_color = c("#d8d6d2");
            p.clouds.opacity = 0.25;
            p.clouds.coverage = 0.22;
            p.clouds.color = c("#cdc6bc");
            p.clouds.veil = 0.08;
            p.clouds.veil_coverage = 0.5;
            p.clouds.veil_color = c("#a08a72");
            p.lights.intensity = 1.15;
            p.lights.day = 0.65;
            p.lights.color_mix = 0.25;
            p.lights.overlay_mix = 0.7;
            // A warm, thin haze: the rust city shows through by day.
            p.atmosphere.color = c("#c8bcb0");
            p.atmosphere.density = 0.07;
            p.atmosphere.haze = 0.03;
        }
        Garden => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.5;
            s.gradient = g(&[
                (0.0, "#bdb48c"),
                (0.03, "#5a8a40"),
                (0.25, "#447a38"),
                (0.5, "#5e8448"),
                (0.72, "#7a8462"),
                (0.88, "#a6a89a"),
                (1.0, "#eef2f4"),
            ]);
            s.biome_gradient = g(&[(0.0, "#78a84e"), (0.5, "#3c6c36"), (1.0, "#5c8c5c")]);
            s.biome_mix = 0.55;
            s.zones = 0.3;
            s.lakes = 0.06;
            s.lake_scale = 8.0;
            s.ice_caps = 0.06;
            s.ocean_gradient = g(&[(0.0, "#0c2a48"), (0.55, "#1a5272"), (0.85, "#2e7c92"), (1.0, "#5aa2aa")]);
            p.clouds.opacity = 0.8;
            p.clouds.coverage = 0.32;
            p.clouds.pattern = CloudPattern::Swirls;
            p.clouds.cyclones = 0.2;
            lit(&mut p, 0.15, Sprawl, "#ffd080");
            p.lights.intensity = 0.9;
        }
        ForestMoon => {
            // Land-dominated: deep green forest, small seas, long white streaks.
            let s = &mut p.surface;
            s.ocean_coverage = 0.14;
            s.lakes = 0.06;
            s.gradient = g(&[
                (0.0, "#6a7a4a"),
                (0.03, "#2a5a26"),
                (0.3, "#1e4a1e"),
                (0.55, "#2a5428"),
                (0.75, "#3e5a34"),
                (0.9, "#6a7262"),
                (1.0, "#dfe6e8"),
            ]);
            s.biome_gradient = g(&[(0.0, "#3c7a30"), (0.5, "#16401a"), (1.0, "#4a6a2a")]);
            s.ocean_gradient = g(&[(0.0, "#0a2234"), (0.55, "#164a5e"), (0.85, "#24706e"), (1.0, "#4a9488")]);
            p.clouds.opacity = 0.85;
            p.clouds.coverage = 0.42;
            p.clouds.pattern = CloudPattern::Streaks;
            p.clouds.stretch = 2.2;
            p.clouds.sharpness = 0.4;
        }
        TreeWorld => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.4;
            s.scale = 2.2;
            s.zones = 0.2;
            s.cracks = 0.15;
            s.gradient = g(&[
                (0.0, "#7a8a4a"),
                (0.03, "#2e5a22"),
                (0.3, "#24501e"),
                (0.6, "#2e5226"),
                (0.82, "#46583a"),
                (1.0, "#7a8072"),
            ]);
            s.ocean_gradient = g(&[(0.0, "#0a2a3a"), (0.5, "#13506a"), (0.85, "#2a8a8a"), (1.0, "#6ac0b0")]);
            p.clouds.coverage = 0.55;
            p.clouds.tempests = 0.45;
            p.clouds.lightning = 0.7;
            p.clouds.storm_size = 1.2;
            lit(&mut p, 0.08, Clusters, "#ffb060");
        }
        RainJungle => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.3;
            s.gradient = g(&[(0.0, "#7aa850"), (0.05, "#5a9a40"), (0.35, "#3e7e32"), (0.7, "#4e8a40"), (1.0, "#86a870")]);
            s.biome_gradient = g(&[(0.0, "#8cbc60"), (0.5, "#2e6a2a"), (1.0, "#5a9a48")]);
            s.biome_mix = 0.7;
            s.biome_scale = 2.5;
            s.ocean_gradient = g(&[(0.0, "#10342a"), (0.6, "#1e5a40"), (1.0, "#3a7a5a")]);
            p.clouds.opacity = 0.85;
            p.clouds.coverage = 0.55;
            p.clouds.color = c("#eef4ea");
            p.clouds.pattern = CloudPattern::Swirls;
            p.clouds.cyclones = 0.55;
            p.clouds.storm_size = 1.2;
            p.clouds.tempests = 0.0;
            p.atmosphere.color = c("#90e0a0");
            p.atmosphere.haze = 0.12;
            lit(&mut p, 0.1, Clusters, "#d8ff9a");
        }
        Bog => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#3a4a32"), (0.04, "#2a3a24"), (0.35, "#34462a"), (0.65, "#46523a"), (1.0, "#5a6250")]);
            s.biome_gradient = g(&[(0.0, "#22341e"), (0.5, "#3e5030"), (1.0, "#566048")]);
            s.biome_mix = 0.7;
            s.ocean_coverage = 0.2;
            s.ocean_gradient = g(&[(0.0, "#1a241c"), (0.6, "#2a382a"), (1.0, "#46564a")]);
            s.lakes = 0.22;
            p.clouds.opacity = 0.7;
            p.clouds.coverage = 0.5;
            p.clouds.color = c("#b4beb0");
            p.clouds.veil = 0.3;
            p.clouds.veil_coverage = 0.75;
            p.clouds.veil_scale = 5.0;
            p.clouds.veil_color = c("#86967f");
            p.atmosphere.color = c("#a0b8a0");
            p.atmosphere.density = 0.13;
            p.atmosphere.haze = 0.14;
        }
        RedMist => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.2;
            s.ocean_gradient = g(&[(0.0, "#1e0c0e"), (0.6, "#3a1416"), (1.0, "#5a2424")]);
            s.gradient = g(&[
                (0.0, "#a05a4a"),
                (0.03, "#9a2a22"),
                (0.3, "#8a2420"),
                (0.55, "#a8382c"),
                (0.75, "#7a2a24"),
                (0.9, "#a06a5a"),
                (1.0, "#e0d0cc"),
            ]);
            s.biome_gradient = g(&[(0.0, "#c0453a"), (0.5, "#6a1a1a"), (1.0, "#9a4a38")]);
            s.biome_mix = 0.6;
            s.lakes = 0.05;
            s.ice_caps = 0.0;
            p.clouds.opacity = 0.8;
            p.clouds.coverage = 0.42;
            p.clouds.color = c("#f4ecea");
            p.clouds.veil = 0.2;
            p.clouds.veil_coverage = 0.6;
            p.clouds.veil_color = c("#d07070");
            p.atmosphere.color = c("#e89090");
            p.atmosphere.haze = 0.12;
        }
        IslandSea => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.93;
            s.scale = 3.5;
            s.gradient = g(&[(0.0, "#8a8a7a"), (0.1, "#5a6a4a"), (0.5, "#4a5a40"), (0.8, "#6a6a5a"), (1.0, "#8a8a84")]);
            s.ocean_gradient = g(&[(0.0, "#1a2630"), (0.6, "#2c3c48"), (0.9, "#4a5a64"), (1.0, "#6a7a80")]);
            s.ice_caps = 0.1;
            p.clouds.opacity = 0.85;
            p.clouds.coverage = 0.62;
            p.clouds.sharpness = 0.15;
            p.clouds.stretch = 1.4;
            p.clouds.color = c("#d8dcdc");
            p.clouds.cyclones = 0.0;
            p.clouds.veil = 0.2;
            p.clouds.veil_color = c("#c0c4c4");
            p.atmosphere.color = c("#a0b4c4");
            p.atmosphere.intensity = 0.8;
        }
        DeepSea => {
            let s = &mut p.surface;
            s.ocean_coverage = 0.97;
            s.ocean_gradient = g(&[(0.0, "#0a2a50"), (0.5, "#165a8a"), (0.8, "#2a80b0"), (0.95, "#5ab0d0"), (1.0, "#a0e0e8")]);
            p.clouds.opacity = 0.85;
            p.clouds.coverage = 0.45;
            p.clouds.sharpness = 0.35;
            p.clouds.cyclones = 0.6;
            p.clouds.storm_size = 1.5;
            lit(&mut p, 0.08, Clusters, "#a0e0ff");
            p.lights.sea = 1.0;
            p.atmosphere.color = c("#7ab0ff");
        }
        RainWorld => {
            // Dark teal seas under grey-teal storms.
            p.surface.ocean_gradient = g(&[(0.0, "#06161e"), (0.6, "#0e2a36"), (1.0, "#1a3e4a")]);
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.75;
            p.clouds.color = c("#5e767e");
            p.clouds.pattern = CloudPattern::Swirls;
            p.clouds.cyclones = 0.6;
            p.clouds.tempests = 0.65;
            p.clouds.lightning = 1.0;
            p.clouds.veil = 0.4;
            p.clouds.veil_coverage = 0.75;
            p.clouds.veil_color = c("#365860");
            p.atmosphere.color = c("#6ab0c0");
            p.atmosphere.intensity = 0.9;
            lit(&mut p, 0.06, Dots, "#e8f0ff");
            p.lights.sea = 1.0;
        }
        SandSea => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#d8b07a"), (0.3, "#c89a62"), (0.55, "#b88452"), (0.75, "#a06e44"), (1.0, "#c8a070")]);
            s.biome_gradient = g(&[(0.0, "#e4c690"), (1.0, "#a2764c")]);
            s.dunes = 0.7;
            // The rocky wastes.
            s.cracks = 0.35;
            s.crack_scale = 2.0;
            s.crack_width = 0.12;
            s.crack_color = c("#5a3a24");
            s.crack_depth = 0.2;
            p.clouds.opacity = 0.6;
            p.clouds.coverage = 0.12;
            p.clouds.sharpness = 0.5;
            p.clouds.pattern = CloudPattern::Cells;
            lit(&mut p, 0.04, Dots, "#ffc880");
        }
        GlassDesert => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#9a9480"), (0.3, "#b0a890"), (0.55, "#c4bca4"), (0.8, "#d0c8b4"), (1.0, "#e0dacc")]);
            s.biome_gradient = g(&[(0.0, "#8a8470"), (1.0, "#c8c0a8")]);
            s.biome_mix = 0.35;
            s.land_specular = 0.25;
            s.craters = 0.2;
            s.cracks = 0.25;
            s.crack_width = 0.1;
            s.crack_color = c("#6a6250");
            s.dunes = 0.3;
            s.ice_caps = 0.0;
            p.clouds.opacity = 0.4;
            p.clouds.coverage = 0.25;
            p.clouds.color = c("#d8d0c0");
            p.clouds.pattern = CloudPattern::Streaks;
            p.clouds.veil = 0.3;
            p.clouds.veil_color = c("#c8bca8");
            p.atmosphere.color = c("#d8ccb0");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.haze = 0.15;
            // Domed cities.
            lit(&mut p, 0.05, Rings, "#a8d0ff");
        }
        Sinkhole => {
            let s = &mut p.surface;
            // Sinkhole floors take the dark low end of the gradient.
            s.gradient = g(&[(0.0, "#2a3010"), (0.15, "#7a9a2c"), (0.4, "#a0bc40"), (0.7, "#bccc58"), (1.0, "#dce6a0")]);
            s.biome_gradient = g(&[(0.0, "#80a830"), (1.0, "#c0d060")]);
            s.biome_mix = 0.45;
            s.craters = 0.55;
            s.crater_scale = 3.0;
            s.crater_depth = 0.9;
            s.lakes = 0.03;
            s.ice_caps = 0.0;
            p.clouds.opacity = 0.75;
            p.clouds.coverage = 0.38;
            p.clouds.color = c("#f4f8e8");
            p.clouds.pattern = CloudPattern::Swirls;
            p.clouds.cyclones = 0.45;
            p.clouds.storm_size = 1.3;
            p.atmosphere.color = c("#c8f080");
            p.atmosphere.intensity = 0.9;
            p.atmosphere.density = 0.08;
            p.atmosphere.haze = 0.15;
            lit(&mut p, 0.05, Dots, "#ffd890");
        }
        RedRock => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#5a2010"), (0.25, "#8a3418"), (0.5, "#b0502a"), (0.75, "#c86a38"), (1.0, "#d88a50")]);
            s.craters = 0.4;
            s.crater_scale = 4.0;
            s.crater_depth = 0.45;
            s.cracks = 0.6;
            s.terraces = 0.6;
            p.rings = Some(crate::planet::RingParams {
                inner: 1.4,
                outer: 2.1,
                gradient: g(&[(0.0, "#6a4a3a"), (0.5, "#a07858"), (1.0, "#7a5a48")]),
                opacity: 0.55,
                bands: 30.0,
                gaps: 1,
            });
            p.atmosphere.color = c("#f08050");
            // Hive spires.
            lit(&mut p, 0.05, Hive, "#ffa050");
        }
        TombWorld => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#2a0806"), (0.3, "#5a120c"), (0.6, "#8a2216"), (0.85, "#a83a24"), (1.0, "#c06040")]);
            s.biome_gradient = g(&[(0.0, "#3a0c08"), (1.0, "#7a1e14")]);
            s.biome_mix = 0.45;
            s.cracks = 0.5;
            s.crack_color = c("#1a0404");
            s.crack_glow = 0.0;
            s.crack_width = 0.25;
            s.terraces = 0.5;
            p.clouds.opacity = 0.45;
            p.clouds.coverage = 0.3;
            p.clouds.color = c("#c06048");
            p.clouds.pattern = CloudPattern::Streaks;
            p.clouds.tempests = 0.25;
            p.clouds.lightning = 0.6;
            p.clouds.veil = 0.3;
            p.clouds.veil_color = c("#a03828");
            p.atmosphere.color = c("#ff5a40");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.haze = 0.2;
        }
        FireWorld => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#1a0a06"), (0.35, "#3a140c"), (0.65, "#5a2014"), (0.85, "#7a3020"), (1.0, "#8a4a3a")]);
            s.biome_gradient = g(&[(0.0, "#200806"), (1.0, "#6a1a0c")]);
            s.ocean_coverage = 0.12;
            s.ocean_gradient = g(&[(0.0, "#ffe080"), (0.4, "#ff7a18"), (1.0, "#c02008")]);
            s.cracks = 0.95;
            s.crack_glow = 2.0;
            s.crack_color = c("#ff5a10");
            s.crack_width = 0.4;
            // Ash clouds and volcanic lightning.
            p.clouds.opacity = 0.5;
            p.clouds.coverage = 0.35;
            p.clouds.color = c("#4a3a36");
            p.clouds.pattern = CloudPattern::Streaks;
            p.clouds.tempests = 0.35;
            p.clouds.lightning = 0.8;
            p.clouds.veil = 0.25;
            p.clouds.veil_color = c("#5a4038");
            p.atmosphere.color = c("#ff4a20");
            p.atmosphere.glow = 0.09;
            lit(&mut p, 0.03, Dots, "#ffd8a0");
        }
        MagmaWorld => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#4a3010"), (0.3, "#7a5420"), (0.6, "#a07028"), (0.85, "#b08838"), (1.0, "#806040")]);
            s.biome_gradient = g(&[(0.0, "#5a3a14"), (1.0, "#c09040")]);
            s.ocean_coverage = 0.04;
            s.lakes = 0.04;
            s.cracks = 0.85;
            s.crack_color = c("#ff4a10");
            s.crack_glow = 1.6;
            s.crack_scale = 2.0;
            s.crack_width = 0.25;
            p.clouds.opacity = 0.35;
            p.clouds.coverage = 0.25;
            p.clouds.color = c("#5a4a40");
            p.clouds.veil = 0.2;
            p.clouds.veil_color = c("#8a6a48");
            p.atmosphere.color = c("#ffa050");
            // Cities underground, glimpsed along the vents.
            lit(&mut p, 0.06, Veins, "#ffc070");
        }
        Snowball => {
            let s = &mut p.surface;
            // Blue ice showing through the snow.
            s.gradient = g(&[(0.0, "#8ab4d8"), (0.35, "#d0e2f0"), (0.7, "#f0f6fa"), (1.0, "#ffffff")]);
            s.biome_gradient = g(&[(0.0, "#5a90c4"), (0.45, "#a8c8e4"), (1.0, "#f4f8fc")]);
            s.biome_mix = 0.6;
            s.biome_scale = 2.6;
            s.cracks = 0.25;
            s.crack_color = c("#6a9cc8");
            // Blizzards.
            p.clouds.opacity = 0.55;
            p.clouds.coverage = 0.45;
            p.clouds.color = c("#f8fbff");
            p.clouds.stretch = 3.0;
            p.clouds.sharpness = 0.3;
            p.atmosphere.color = c("#c8e4ff");
            p.atmosphere.intensity = 0.75;
            p.atmosphere.density = 0.06;
        }
        Glacier => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#8a96a0"), (0.35, "#b8c4cc"), (0.7, "#dde4ea"), (1.0, "#f4f6f8")]);
            s.biome_gradient = g(&[(0.0, "#a0acb6"), (1.0, "#e8ecef")]);
            s.cracks = 0.4;
            s.crack_color = c("#7ab8ff");
            s.crack_glow = 0.2;
            p.clouds.opacity = 0.8;
            p.clouds.coverage = 0.55;
            p.clouds.color = Color::WHITE;
            p.clouds.pattern = CloudPattern::Swirls;
            p.clouds.cyclones = 0.75;
            p.clouds.storm_size = 1.6;
            p.atmosphere.color = c("#d0e4ff");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.density = 0.06;
        }
        CloudCity => {
            let s = &mut p.surface;
            s.gradient = g(&[(0.0, "#c8683a"), (0.25, "#e08a50"), (0.5, "#eaa068"), (0.75, "#f0b480"), (1.0, "#d87c48")]);
            s.bands = 9.0;
            s.turbulence = 0.35;
            s.storms = 0.15;
            s.storm_color = c("#f8c8a0");
            p.clouds.opacity = 0.6;
            p.clouds.coverage = 0.35;
            p.clouds.color = c("#ffe0c8");
            p.clouds.pattern = CloudPattern::Belts;
            p.clouds.stretch = 5.0;
            p.clouds.veil_color = c("#ffd8b8");
            p.atmosphere.color = c("#ffc8a0");
            // The city floating in the clouds.
            lit(&mut p, 0.03, Clusters, "#ffd090");
            p.lights.scale = 4.0;
        }
        _ => {}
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
    fn famous_worlds_stand_on_a_family() {
        let famous: Vec<_> = PlanetKind::ALL.iter().copied().filter(|k| k.famous().is_some()).collect();
        assert_eq!(famous.len(), 20);
        for k in famous {
            let base = k.base();
            assert!(base.famous().is_none() && base != k, "{k}");
            assert_eq!(k.group(), "famous");
            assert!(k.description().starts_with(k.famous().unwrap()), "{k}");
            assert_eq!(k.temperature_range(), base.temperature_range());
            assert_eq!(k.is_giant(), base.is_giant());
            // Its own look, not a copy of its family's.
            let (look, family) = (planet(k), planet(base));
            assert_eq!(look.kind, k);
            assert_ne!(
                (look.surface, look.clouds, look.lights),
                (family.surface, family.clouds, family.lights),
                "{k} looks like {base}"
            );
        }
        for k in PlanetKind::ALL.iter().filter(|k| k.famous().is_none()) {
            assert_eq!(k.base(), *k);
            assert_ne!(k.group(), "famous");
        }
        assert_eq!("world-city".parse::<PlanetKind>().unwrap(), PlanetKind::WorldCity);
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
