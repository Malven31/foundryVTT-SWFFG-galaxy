//! Built-in planet kinds and their default parameters.
//!
//! A config picks a `kind` and overrides only what it wants: the loader merges
//! the user's table over the preset (see [`crate::config`]).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::color::{Color, Gradient};
use crate::planet::{PlanetParams, SurfaceStyle};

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
}

impl PlanetKind {
    pub const ALL: [PlanetKind; 13] = [
        PlanetKind::Terran,
        PlanetKind::Forest,
        PlanetKind::Mountain,
        PlanetKind::Ocean,
        PlanetKind::City,
        PlanetKind::Desert,
        PlanetKind::Lava,
        PlanetKind::Ice,
        PlanetKind::Barren,
        PlanetKind::Moon,
        PlanetKind::Toxic,
        PlanetKind::GasGiant,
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
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PlanetKind::Terran => "Earth-like: oceans, continents, biomes, ice caps, clouds",
            PlanetKind::Forest => "Lush forest world: green continents, lakes and narrow seas",
            PlanetKind::Mountain => "Rugged highlands: ridged ranges, snowfields, valley lakes",
            PlanetKind::Ocean => "Water world with scattered islands and heavy clouds",
            PlanetKind::City => "Ecumenopolis: one city covering the world, ablaze at night (Coruscant-like)",
            PlanetKind::Desert => "Mars-like dusty red world, light craters, thin air",
            PlanetKind::Lava => "Dark basalt crust with glowing lava seas",
            PlanetKind::Ice => "Frozen world with ridged cracks",
            PlanetKind::Barren => "Airless cratered rock (Mercury-like)",
            PlanetKind::Moon => "Grey cratered moon with dark maria",
            PlanetKind::Toxic => "Thick yellow cloud deck (Venus-like)",
            PlanetKind::GasGiant => "Banded Jupiter-like giant",
            PlanetKind::IceGiant => "Pale cyan Uranus/Neptune-like giant",
        }
    }

    pub fn is_giant(self) -> bool {
        matches!(self, PlanetKind::GasGiant | PlanetKind::IceGiant)
    }

    /// Worlds people live on in the open: earthlike kinds and city worlds.
    pub fn is_habitable(self) -> bool {
        use PlanetKind::*;
        matches!(self, Terran | Forest | Mountain | Ocean | City)
    }

    /// Placement rule: the range of equilibrium temperatures (kelvin) where
    /// this kind of world belongs. Temperature falls with distance from the
    /// star, so hot kinds sit on inner orbits and cold kinds far out:
    ///
    /// | Kind | K | Zone |
    /// | --- | --- | --- |
    /// | lava | 450+ | scorched inner orbits |
    /// | toxic | 300-750 | hot, inside the habitable zone (Venus) |
    /// | desert | 200-450 | warm to cool rock (Mars) |
    /// | terran, forest, ocean | 240-340 | habitable zone, liquid water |
    /// | mountain | 200-320 | habitable zone and its cold edge |
    /// | city | 200-360 | climate-controlled, around the habitable zone |
    /// | ice | < 210 | past the frost line |
    /// | gas giant | 40-300 | past the frost line (Jupiter, Saturn); rarely warm |
    /// | ice giant | < 110 | outer system (Uranus, Neptune) |
    /// | barren, moon | any | airless rock forms everywhere |
    pub fn temperature_range(self) -> (f32, f32) {
        match self {
            PlanetKind::Lava => (450.0, 5000.0),
            PlanetKind::Toxic => (300.0, 750.0),
            PlanetKind::Desert => (200.0, 450.0),
            PlanetKind::Terran | PlanetKind::Forest => (240.0, 320.0),
            PlanetKind::Ocean => (250.0, 340.0),
            PlanetKind::Mountain => (200.0, 320.0),
            PlanetKind::City => (200.0, 360.0),
            PlanetKind::Ice => (0.0, 210.0),
            PlanetKind::GasGiant => (40.0, 300.0),
            PlanetKind::IceGiant => (0.0, 110.0),
            PlanetKind::Barren | PlanetKind::Moon => (0.0, 5000.0),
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

/// Default parameters for a planet kind.
pub fn planet(kind: PlanetKind) -> PlanetParams {
    let mut p = PlanetParams::base(kind);
    let s = &mut p.surface;
    match kind {
        PlanetKind::Terran => {}
        PlanetKind::Forest => {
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
            p.clouds.coverage = 0.55;
        }
        PlanetKind::Mountain => {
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
            p.clouds.coverage = 0.4;
            p.atmosphere.density = 0.08;
        }
        PlanetKind::City => {
            s.scale = 2.6;
            s.warp = 0.25;
            s.ridged = 0.2;
            s.bump = 0.04;
            s.ocean_coverage = 0.03;
            s.ocean_gradient = g(&[(0.0, "#0c1620"), (1.0, "#26404e")]);
            s.gradient = g(&[
                (0.0, "#4a4c52"),
                (0.3, "#66666a"),
                (0.6, "#8a8780"),
                (0.85, "#a9a59c"),
                (1.0, "#c9c5bb"),
            ]);
            s.biome_gradient = g(&[(0.0, "#3a414e"), (0.35, "#5d6676"), (0.7, "#a49c8c"), (1.0, "#7a6656")]);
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
            p.lights.coverage = 1.0;
            p.lights.intensity = 0.8;
            p.lights.scale = 3.0;
        }
        PlanetKind::Ocean => {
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
        PlanetKind::Desert => {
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
            p.atmosphere.color = c("#e8a47a");
            p.atmosphere.intensity = 0.5;
            p.atmosphere.thickness = 0.025;
            p.atmosphere.density = 0.04;
            p.atmosphere.haze = 0.03;
            p.atmosphere.glow = 0.08;
            p.atmosphere.glow_size = 0.1;
        }
        PlanetKind::Lava => {
            s.warp = 0.5;
            s.ridged = 0.55;
            s.ocean_coverage = 0.4;
            s.ocean_gradient = g(&[(0.0, "#ffd060"), (0.4, "#ff7a18"), (1.0, "#a8200a")]);
            s.emission = 1.0;
            s.specular = 0.1;
            s.gradient = g(&[(0.0, "#1c1412"), (0.5, "#2e2422"), (0.8, "#433633"), (1.0, "#5e504c")]);
            s.biome_gradient = g(&[(0.0, "#120c0b"), (1.0, "#3a2a26")]);
            s.biome_mix = 0.2;
            s.ice_caps = 0.0;
            s.snow_line = 2.0;
            p.clouds.opacity = 0.35;
            p.clouds.coverage = 0.25;
            p.clouds.color = c("#3a3330");
            p.atmosphere.color = c("#ff7a40");
            p.atmosphere.intensity = 0.6;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.05;
            p.atmosphere.haze = 0.05;
            p.atmosphere.glow = 0.16;
            p.atmosphere.glow_size = 0.12;
        }
        PlanetKind::Ice => {
            s.warp = 0.3;
            s.ridged = 0.65;
            s.ocean_coverage = 0.0;
            s.gradient = g(&[(0.0, "#7fa6bf"), (0.35, "#b9d2e2"), (0.7, "#e2eef5"), (1.0, "#ffffff")]);
            s.biome_gradient = g(&[(0.0, "#9fb8c8"), (1.0, "#e8f0f4")]);
            s.biome_mix = 0.35;
            s.craters = 0.15;
            s.ice_caps = 0.0;
            s.snow_line = 2.0;
            s.specular = 0.0;
            s.land_specular = 0.15;
            p.clouds.opacity = 0.25;
            p.clouds.coverage = 0.3;
            p.atmosphere.color = c("#bfe2ff");
            p.atmosphere.intensity = 0.55;
            p.atmosphere.thickness = 0.03;
            p.atmosphere.density = 0.04;
            p.atmosphere.glow = 0.08;
            p.atmosphere.glow_size = 0.1;
        }
        PlanetKind::Barren | PlanetKind::Moon => {
            s.warp = 0.2;
            s.ridged = 0.1;
            s.ocean_coverage = 0.0;
            s.ice_caps = 0.0;
            s.snow_line = 2.0;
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
            p.clouds.opacity = 0.0;
            p.atmosphere.intensity = 0.0;
            p.atmosphere.haze = 0.0;
            p.atmosphere.glow = 0.0;
        }
        PlanetKind::Toxic => {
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
            p.atmosphere.glow = 0.16;
            p.atmosphere.glow_size = 0.14;
        }
        PlanetKind::GasGiant => {
            s.style = SurfaceStyle::Banded;
            s.scale = 2.0;
            s.octaves = 6;
            s.warp = 0.6;
            s.bands = 7.0;
            s.turbulence = 0.45;
            s.bump = 0.0;
            s.specular = 0.0;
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
            p.atmosphere.glow = 0.1;
            p.atmosphere.glow_size = 0.1;
        }
        PlanetKind::IceGiant => {
            s.style = SurfaceStyle::Banded;
            s.scale = 1.5;
            s.octaves = 5;
            s.warp = 0.35;
            s.bands = 5.0;
            s.turbulence = 0.25;
            s.bump = 0.0;
            s.specular = 0.0;
            s.gradient = g(&[(0.0, "#4d93a6"), (0.4, "#6fb9c8"), (0.7, "#8ccfd8"), (1.0, "#b4e6ec")]);
            p.clouds.opacity = 0.0;
            p.atmosphere.color = c("#a8ecff");
            p.atmosphere.intensity = 0.8;
            p.atmosphere.thickness = 0.035;
            p.atmosphere.density = 0.1;
            p.atmosphere.haze = 0.15;
            p.atmosphere.glow = 0.14;
            p.atmosphere.glow_size = 0.12;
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
        let order = [Lava, Toxic, Terran, GasGiant, IceGiant];
        for w in order.windows(2) {
            assert!(w[0].temperature_range().1 > w[1].temperature_range().1, "{} vs {}", w[0], w[1]);
        }
    }
}
