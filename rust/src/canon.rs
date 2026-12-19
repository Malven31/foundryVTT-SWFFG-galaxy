//! Galaxy systems: a random system bent to what is known of a canon system,
//! with its game data.
//!
//! What is known comes from the official appendix (name, sector, region, an
//! asterisk for systems outside the Empire), from SWGalacticMap (suns, the
//! main world's moons, orbit slot, gravity, day and year) and from the GM. The
//! rest is random from the system's seed, like [`random::random_system`]:
//!
//! - the main world bears the system's name; famous worlds get their kind
//!   (Tatooine a sand sea, Hoth a snowball...), on the orbit that suits it
//!   unless SWGalacticMap gives its slot;
//! - a second sun is drawn up and to the right of the first;
//! - the game data follows ([`gamedata`]).

use serde::{Deserialize, Serialize};

use crate::gamedata::{self, SystemData};
use crate::names;
use crate::presets::PlanetKind;
use crate::random::{self, FROST_LINE};
use crate::rng::Rng;
use crate::sun::SunParams;
use crate::system::{BeltEntry, Body, Spacing, SystemConfig, UNITS_PER_HEIGHT};

/// The most planets a system gets for a known orbit slot.
const MAX_SLOT: u32 = 12;
/// The most moons drawn around the main world (more would not fit).
const MAX_HOME_MOONS: u32 = 6;

/// What is known of a galaxy system.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Canon {
    pub name: String,
    pub sector: String,
    /// Region key: `deep`, `core`, `colonies`, `inner`, `expansion`, `mid`,
    /// `outer`, `hutt`, `wild` or `unknown`.
    pub region: String,
    /// Outside the Empire (an asterisk in the appendix).
    pub independent: bool,
    /// On a major hyperspace route.
    pub route: bool,
    /// How many stars; two or more draw a companion.
    pub suns: Option<u32>,
    /// Moons of the main world.
    pub moons: Option<u32>,
    /// The main world's orbit, counted from the star (1 = innermost planet;
    /// belts do not count).
    pub slot: Option<u32>,
    /// The main world's surface gravity (standard = 1).
    pub gravity: Option<f32>,
    /// The main world's day (standard hours) and year (local days).
    pub day: Option<f32>,
    pub year: Option<f32>,
    /// The main world's kind; else from its name, else random.
    pub kind: Option<PlanetKind>,
}

/// A galaxy system: its generator settings and its game data.
#[derive(Serialize, Clone, Debug)]
pub struct GalaxySystem {
    pub config: SystemConfig,
    pub data: SystemData,
}

/// Generates a galaxy system. The same seed and canon always give the same
/// system.
pub fn galaxy_system(seed: u64, canon: &Canon) -> GalaxySystem {
    let config = system_config(seed, canon);
    let data = gamedata::game_data(&config, canon, seed);
    GalaxySystem { config, data }
}

/// Well-known worlds whose kind is not one of the famous kinds (those come
/// from [`PlanetKind::famous`]). Names as in the official appendix.
const LORE_KINDS: &[(&str, PlanetKind)] = {
    use PlanetKind::*;
    &[
        ("Alderaan", Terran),
        ("Chandrila", Terran),
        ("Bothawui", Terran),
        ("Corellia", Industrial),
        ("Kuat", Industrial),
        ("Fondor", Industrial),
        ("Eriadu", Industrial),
        ("Kessel", Industrial),
        ("Hosnian Prime", City),
        ("Jakku", Dune),
        ("Pasaana", Dune),
        ("Lothal", Savanna),
        ("Dantooine", Savanna),
        ("Scarif", Archipelago),
        ("Felucia", Fungal),
        ("Crait", Salt),
        ("Christophsis", Crystal),
        ("Mygeeto", Crystal),
        ("Exegol", Dark),
        ("Malachor", Dark),
        ("Umbara", Dark),
        ("Jedha", Tundra),
        ("Kijimi", Tundra),
        ("Rhen Var", Ice),
        ("Orto Plutonia", Ice),
        ("Yavin", GasGiant),
        ("Takodana", Forest),
        ("Batuu", Forest),
        ("Sorgan", Forest),
        ("Ajan Kloss", Jungle),
        ("Onderon", Jungle),
        ("Mimban", Swamp),
        ("Nal Hutta", Swamp),
        ("Toydaria", Swamp),
        ("Ryloth", Canyon),
        ("Polis Massa", Barren),
        ("Carida", Mountain),
        ("Zeffo", Mountain),
        ("Tython", Mountain),
        ("Vandor", Mountain),
        ("Ando", Ocean),
        ("Manaan", Ocean),
        ("Nevarro", Volcanic),
    ]
};

/// The kind of a world known by name: a famous kind, else the lore table.
pub fn lore_kind(name: &str) -> Option<PlanetKind> {
    let name = name.trim();
    PlanetKind::ALL
        .iter()
        .copied()
        .find(|k| k.famous().is_some_and(|f| f.eq_ignore_ascii_case(name)))
        .or_else(|| LORE_KINDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, k)| k))
}

/// The generator settings of a galaxy system (see the module docs).
pub fn system_config(seed: u64, canon: &Canon) -> SystemConfig {
    let mut rng = Rng::new(seed);
    let name = canon.name.clone();
    let mut cfg = SystemConfig {
        seed,
        name: name.clone(),
        sector: canon.sector.clone(),
        ..SystemConfig::default()
    };
    cfg.orbit.spacing = Spacing::Log;
    cfg.sun = random::star(&mut rng);
    let luminosity = cfg.sun.luminosity;
    random::backdrop(&mut rng, &mut cfg.background);

    let home_kind = canon.kind.or_else(|| lore_kind(&name));
    let slot = canon.slot.filter(|s| (1..=MAX_SLOT).contains(s)).map(|s| s as usize);
    let planets = rng.range_usize(4, 8).max(slot.unwrap_or(0));
    let main_belt = rng.chance(0.65);
    let outer_belt = rng.chance(0.25);
    let slots = planets + main_belt as usize + outer_belt as usize;
    let mut distances = random::orbit_distances(&mut rng, slots, luminosity);
    random::settle_temperate_orbit(&mut rng, &mut distances, luminosity);
    let temps: Vec<f32> = distances.iter().map(|&d| random::equilibrium_temperature(luminosity, d)).collect();
    let outer_slot = outer_belt.then_some(slots - 1);
    // The orbit closest to the frost line, never the first or last planet's.
    let main_slot = main_belt.then(|| {
        let last_planet = slots - 1 - outer_belt as usize;
        (1..last_planet)
            .min_by(|&a, &b| (temps[a] - FROST_LINE).abs().total_cmp(&(temps[b] - FROST_LINE).abs()))
            .expect("at least four planets")
    });
    let planet_orbits: Vec<usize> = (0..slots).filter(|&i| Some(i) != main_slot && Some(i) != outer_slot).collect();

    // Which planet is the main world: the known slot, else the orbit that
    // suits its known kind, else decided once the planets are drawn.
    let home_planet = match (slot, home_kind) {
        (Some(s), _) => Some(s - 1),
        (None, Some(kind)) => Some(best_orbit(kind, planet_orbits.iter().map(|&i| temps[i]))),
        (None, None) => None,
    };

    let mut numeral = 0;
    for (i, (&d, &kelvin)) in distances.iter().zip(&temps).enumerate() {
        let distance = Some((d * 1000.0).round() / 1000.0);
        if Some(i) == main_slot || Some(i) == outer_slot {
            let outer = Some(i) == outer_slot;
            cfg.bodies.push(Body::Belt(BeltEntry {
                name: format!("{name} {}", if outer { "Outer Belt" } else { "Belt" }),
                x: None,
                distance,
                locked: false,
                belt: random::random_belt(&mut rng, outer),
            }));
        } else {
            let home = home_planet == Some(numeral);
            numeral += 1;
            let kind = match home_kind {
                Some(k) if home => k,
                _ => random::pick_kind(&mut rng, kelvin),
            };
            let mut p = random::random_planet(&mut rng, kind, kelvin);
            p.name = format!("{name} {}", names::roman(numeral));
            p.distance = distance;
            cfg.bodies.push(Body::Planet(p));
        }
    }

    let home = match home_planet {
        Some(n) => planet_orbits.get(n).copied(),
        None => random::namesake(&cfg.bodies),
    };
    if let Some(i) = home
        && let Body::Planet(p) = &mut cfg.bodies[i]
    {
        p.name = name;
        if let Some(n) = canon.moons {
            let (kind, radius) = (p.look.kind, p.radius);
            p.moons = (0..n.min(MAX_HOME_MOONS)).map(|_| random::random_moon(&mut rng, kind, radius, temps[i])).collect();
        }
        // The world the system is named after is most likely its home.
        if p.look.lights.coverage <= 0.0
            && let Some((_, coverage)) = random::lights_rule(p.look.kind)
            && rng.chance(0.7)
        {
            p.look.lights = random::settle(&mut rng, p.look.kind, coverage);
        }
    }

    if canon.suns.unwrap_or(1) >= 2 {
        let line_y = cfg.orbit.y.unwrap_or(UNITS_PER_HEIGHT / 2.0);
        cfg.companion = Some(companion(&mut rng, &cfg.sun, line_y));
    }
    random::fit_system(&mut cfg);
    cfg
}

/// The index (among `temps`) of the orbit that best suits `kind`: inside its
/// placement range and nearest the middle of it (on a log scale), else the
/// nearest to the range.
fn best_orbit(kind: PlanetKind, temps: impl Iterator<Item = f32>) -> usize {
    let (lo, hi) = kind.temperature_range();
    let (lo, hi) = (lo.max(30.0), hi.min(2000.0).max(lo.max(30.0)));
    let mid = (lo * hi).sqrt();
    let score = |t: f32| {
        let off = (t.max(1.0) / mid).ln().abs();
        if (lo..=hi).contains(&t) { off } else { 100.0 + off }
    };
    temps
        .enumerate()
        .min_by(|a, b| score(a.1).total_cmp(&score(b.1)))
        .map_or(0, |(i, _)| i)
}

/// A smaller second star, up and to the right of the first one's visible
/// edge, clear of the orbit line.
fn companion(rng: &mut Rng, primary: &SunParams, line_y: f32) -> SunParams {
    let mut c = random::star(rng);
    c.radius = primary.radius * rng.range(0.2, 0.3);
    let angle = rng.range(48.0f32, 62.0).to_radians();
    let reach = primary.radius + c.radius * rng.range(1.5, 2.0);
    c.x = primary.x + reach * angle.cos();
    c.y = Some(line_y - reach * angle.sin());
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canon(name: &str) -> Canon {
        Canon {
            name: name.into(),
            sector: "Arkanis".into(),
            region: "outer".into(),
            ..Canon::default()
        }
    }

    fn planets(cfg: &SystemConfig) -> Vec<&crate::system::PlanetEntry> {
        cfg.bodies
            .iter()
            .filter_map(|b| match b {
                Body::Planet(p) => Some(p),
                Body::Belt(_) => None,
            })
            .collect()
    }

    fn home<'a>(cfg: &'a SystemConfig, name: &str) -> &'a crate::system::PlanetEntry {
        planets(cfg).into_iter().find(|p| p.name == name).expect("a world bears the system's name")
    }

    #[test]
    fn deterministic() {
        let c = canon("Ord Mantell");
        assert_eq!(system_config(42, &c), system_config(42, &c));
        assert_ne!(system_config(42, &c), system_config(43, &c));
    }

    #[test]
    fn the_main_world_bears_the_name_and_famous_kind() {
        for seed in 1..20 {
            let cfg = system_config(seed, &canon("Tatooine"));
            assert_eq!(cfg.name, "Tatooine");
            assert_eq!(home(&cfg, "Tatooine").look.kind, PlanetKind::SandSea);
        }
        assert_eq!(lore_kind("hoth"), Some(PlanetKind::Snowball));
        assert_eq!(lore_kind("Jakku"), Some(PlanetKind::Dune));
        assert_eq!(lore_kind("Nowhere"), None);
    }

    #[test]
    fn known_slot_moons_and_suns_are_applied() {
        let c = Canon {
            suns: Some(2),
            moons: Some(3),
            slot: Some(6),
            ..canon("Tatooine")
        };
        for seed in 1..20 {
            let cfg = system_config(seed, &c);
            let list = planets(&cfg);
            assert!(list.len() >= 6);
            assert_eq!(list[5].name, "Tatooine");
            assert_eq!(list[5].moons.len(), 3);
            let comp = cfg.companion.as_ref().expect("a second sun");
            assert!(comp.radius < cfg.sun.radius);
            assert!(comp.y.unwrap() > 0.0 && comp.y.unwrap() < UNITS_PER_HEIGHT / 2.0);
        }
        assert!(system_config(1, &canon("Tatooine")).companion.is_none());
    }

    #[test]
    fn an_unknown_world_is_still_named() {
        for seed in 1..20 {
            let cfg = system_config(seed, &canon("Zyzzyx"));
            assert!(planets(&cfg).iter().any(|p| p.name == "Zyzzyx"));
            cfg.validate().unwrap();
        }
    }
}
