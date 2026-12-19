//! Game data of galaxy systems, in the era of the Galactic Civil War: who
//! controls the system, how strongly the Empire holds it, and for every
//! planet, moon and belt its climate, terrain, air, gravity, people,
//! government, spaceport, resources and points of interest.
//!
//! Generated from each body's kind, orbit temperature and city lights, the
//! system's region and its seed. Values are keys the module translates;
//! `None` means unknown (a valid answer, which the GM may also choose).

use serde::{Deserialize, Serialize};

use crate::canon::{self, Canon};
use crate::planet::PlanetParams;
use crate::presets::PlanetKind;
use crate::rng::{derive_seed, Rng};
use crate::scene::orbit_temperatures;
use crate::system::{Body, PlanetEntry, SystemConfig};

/// Population scale: 0 none, 1 hundreds, 2 thousands, 3 millions,
/// 4 billions, 5 trillions.
pub const MAX_POPULATION: u8 = 5;

/// Resources the Empire wants to hold.
const VALUABLE: &[&str] = &["rare_metals", "crystals", "gases", "manufacturing"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SystemData {
    /// Controlling power: `empire`, `hutt`, `independent` or `unclaimed`.
    pub faction: Option<String>,
    /// Imperial presence: 0 none, 1 light, 2 moderate, 3 heavy.
    pub imperial: Option<u8>,
    /// The body the system is named after (index into the config's bodies).
    pub home: Option<usize>,
    /// One entry per config body, in order.
    pub bodies: Vec<BodyData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct BodyData {
    pub climate: Option<String>,
    pub terrain: Vec<String>,
    /// `breathable`, `thin` (breath mask), `toxic`, `none` or `gas` (giants).
    pub atmosphere: Option<String>,
    /// `light`, `standard`, `heavy` or `none` (no surface).
    pub gravity: Option<String>,
    /// See [`MAX_POPULATION`].
    pub population: Option<u8>,
    /// `none`, `humans`, `near_humans`, `natives`, `mixed` or `unknown`.
    pub species: Option<String>,
    pub government: Option<String>,
    /// `none`, `landing_field`, `limited`, `standard`, `stellar`, `imperial`.
    pub spaceport: Option<String>,
    pub resources: Vec<String>,
    /// Points of interest.
    pub features: Vec<String>,
    /// Day (standard hours) and year (local days), when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<f32>,
    /// A famous moon of the main world (Nar Shaddaa): known by name with it.
    #[serde(skip_serializing_if = "is_false")]
    pub famous: bool,
    pub moons: Vec<BodyData>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

fn list(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// The game data of a system (see the module docs). The main world is the
/// planet that bears the system's name (or [`canon::main_planet`]'s).
pub fn game_data(cfg: &SystemConfig, canon: &Canon, seed: u64) -> SystemData {
    let mut rng = Rng::new(derive_seed(seed, 0x6a3e_d47a));
    let region = canon.region.as_str();
    let main = canon::main_planet(&canon.name);
    let home = cfg.bodies.iter().position(|b| matches!(b, Body::Planet(p) if p.name == main));
    let kelvins = orbit_temperatures(cfg, &cfg.body_positions());

    // Physical traits, people and economy first: the Empire's interest
    // follows from them. The main world comes first: it is the system's
    // population center, so no other body is more populated.
    let mut slots: Vec<Option<BodyData>> = vec![None; cfg.bodies.len()];
    let mut cap = MAX_POPULATION;
    if let Some(h) = home {
        if let Body::Planet(p) = &cfg.bodies[h] {
            let d = planet(&mut rng, p, kelvins[h], region, Some(canon), cap);
            // Around a giant main world, its moons may be the settled ones (Yavin 4).
            cap = std::iter::once(&d).chain(&d.moons).filter_map(|b| b.population).max().unwrap_or(0);
            slots[h] = Some(d);
        }
    }
    let mut bodies: Vec<BodyData> = cfg
        .bodies
        .iter()
        .zip(slots)
        .enumerate()
        .map(|(i, (body, done))| match (done, body) {
            (Some(d), _) => d,
            (None, Body::Planet(p)) => planet(&mut rng, p, kelvins[i], region, None, cap),
            (None, Body::Belt(_)) => belt(&mut rng, cap),
        })
        .collect();

    let all = || bodies.iter().flat_map(|b| std::iter::once(b).chain(&b.moons));
    let max_pop = all().filter_map(|b| b.population).max().unwrap_or(0);
    let valuable = all().any(|b| b.resources.iter().any(|r| VALUABLE.contains(&r.as_str())));
    let shipyard = all().any(|b| b.features.iter().any(|f| f == "shipyard"));
    let imperial = imperial_presence(&mut rng, canon, max_pop, valuable, shipyard);
    let faction = if canon.independent {
        "independent"
    } else if region == "hutt" {
        "hutt"
    } else if matches!(region, "wild" | "unknown") && imperial == 0 {
        "unclaimed"
    } else {
        "empire"
    };

    // Then who rules each world, its spaceport and the rest of its sights.
    for b in &mut bodies {
        politics(&mut rng, b, faction, imperial, region);
        for m in &mut b.moons {
            politics(&mut rng, m, faction, imperial, region);
        }
    }
    SystemData {
        faction: s(faction),
        imperial: Some(imperial),
        home,
        bodies,
    }
}

/// Imperial presence (0 none, 1 light, 2 moderate, 3 heavy): a base by
/// region, +1 on a major route, +1 for a large population, valuable
/// resources or a shipyard, -1 when there is nothing worth controlling, then
/// a seeded roll (-1 25 %, 0 50 %, +1 25 %). Systems outside the Empire stay
/// at light at most.
pub fn imperial_presence(rng: &mut Rng, canon: &Canon, max_pop: u8, valuable: bool, shipyard: bool) -> u8 {
    let mut p: i32 = match canon.region.as_str() {
        "core" | "colonies" => 3,
        "deep" | "inner" | "expansion" => 2,
        "mid" | "outer" => 1,
        _ => 0,
    };
    if canon.route {
        p += 1;
    }
    if max_pop >= 4 || valuable || shipyard {
        p += 1;
    }
    if max_pop <= 1 && !valuable {
        p -= 1;
    }
    let roll = rng.f32();
    p += if roll < 0.25 {
        -1
    } else if roll < 0.75 {
        0
    } else {
        1
    };
    if canon.independent {
        p = p.min(1);
    }
    p.clamp(0, 3) as u8
}

/// A planet and its moons. `home`: the canon of the system for its main
/// world, whose moons are never more populated than it, unless it is a
/// giant (Yavin and its fourth moon) or they are famous (Nar Shaddaa).
fn planet(rng: &mut Rng, p: &PlanetEntry, kelvin: f32, region: &str, home: Option<&Canon>, cap: u8) -> BodyData {
    let mut d = world(rng, &p.look, kelvin, region, false, home, home.is_some(), cap);
    let moon_cap = if home.is_some() && !p.look.kind.is_giant() { d.population.unwrap_or(0) } else { cap };
    let famous = home.map(|c| canon::famous_moons(&c.name)).unwrap_or_default();
    d.moons = p
        .moons
        .iter()
        .map(|m| {
            let is_famous = famous.iter().any(|f| f.name == m.name);
            let mut md = world(rng, &m.look, kelvin, region, true, None, is_famous, if is_famous { cap } else { moon_cap });
            md.famous = is_famous;
            md
        })
        .collect();
    d
}

/// A planet or moon: physical traits, population (at most `cap`), species
/// and resources. `home`: the canon of the system for its main world.
/// `settled`: a world named in the lore (the main world, a famous moon).
#[allow(clippy::too_many_arguments)]
fn world(
    rng: &mut Rng,
    look: &PlanetParams,
    kelvin: f32,
    region: &str,
    moon: bool,
    home: Option<&Canon>,
    settled: bool,
    cap: u8,
) -> BodyData {
    let kind = look.kind;
    let mut pop = population(rng, kind, look.lights.coverage, region, settled).min(cap);
    if moon && !settled && look.lights.coverage <= 0.0 {
        pop = pop.min(1);
    }
    let mut d = BodyData {
        climate: s(climate(kind, kelvin)),
        terrain: list(terrain(kind)),
        atmosphere: s(atmosphere(rng, kind)),
        gravity: s(gravity(rng, kind, moon, home.and_then(|c| c.gravity))),
        population: Some(pop),
        species: s(species(rng, pop, region)),
        resources: list(&resources(rng, kind)),
        day: home.and_then(|c| c.day),
        year: home.and_then(|c| c.year),
        ..BodyData::default()
    };
    // The economy's own sights; politics adds the rest.
    let ind = matches!(kind.base(), PlanetKind::Industrial | PlanetKind::City);
    if pop >= 3 && rng.chance(if ind { 0.5 } else { 0.08 }) {
        d.features.push("shipyard".into());
    }
    if pop >= 4 && rng.chance(0.35) {
        d.features.push("trade_hub".into());
    }
    let mined = d.resources.iter().any(|r| matches!(r.as_str(), "ores" | "rare_metals" | "crystals" | "gases"));
    if mined && (1..=2).contains(&pop) && rng.chance(0.5) {
        d.features.push("mining_colony".into());
    }
    d
}

/// An asteroid belt: rock and ice, sometimes miners (when the main world
/// is inhabited: `cap` > 0) or pirates.
fn belt(rng: &mut Rng, cap: u8) -> BodyData {
    let mut resources = vec!["ores"];
    if rng.chance(0.35) {
        resources.push("rare_metals");
    }
    if rng.chance(0.25) {
        resources.push("water");
    }
    let pop = u8::from(rng.chance(0.25)).min(cap);
    let mut features = Vec::new();
    if pop > 0 {
        features.push("mining_colony".to_string());
    }
    if rng.chance(0.08) {
        features.push("wreck_field".to_string());
    }
    BodyData {
        climate: s("airless"),
        terrain: list(&["asteroids"]),
        atmosphere: s("none"),
        gravity: s("none"),
        population: Some(pop),
        species: s(if pop > 0 { "mixed" } else { "none" }),
        resources: list(&resources),
        features,
        ..BodyData::default()
    }
}

/// Government, spaceport and the sights that depend on who holds the system.
fn politics(rng: &mut Rng, d: &mut BodyData, faction: &str, imperial: u8, region: &str) {
    let pop = d.population.unwrap_or(0);
    let natives = d.species.as_deref() == Some("natives");
    let mined = d.features.iter().any(|f| f == "mining_colony");
    d.government = s(if pop == 0 {
        "none"
    } else {
        government(rng, faction, imperial, pop, natives, mined)
    });
    d.spaceport = s(spaceport(rng, pop, imperial));
    let habitable = d.atmosphere.as_deref() == Some("breathable");
    let surface = d.gravity.as_deref() != Some("none");
    let features = &mut d.features;
    let mut add = |rng: &mut Rng, key: &str, chance: f32| {
        if features.len() < 3 && rng.chance(chance) {
            features.push(key.to_string());
        }
    };
    if imperial >= 2 && pop >= 2 {
        add(rng, "imperial_garrison", 0.3 * (imperial - 1) as f32);
    }
    if imperial <= 1 && pop >= 1 {
        add(rng, "smugglers_den", 0.2);
    }
    if matches!(region, "outer" | "hutt" | "wild") && pop <= 2 {
        add(rng, "pirate_haven", 0.1);
    }
    if faction == "empire" && pop >= 2 {
        add(rng, "rebel_cell", 0.05);
    }
    add(rng, "ancient_ruins", if habitable { 0.08 } else { 0.04 });
    if habitable {
        add(rng, "natural_wonder", 0.06);
    }
    add(rng, "research_station", 0.04);
    if pop == 0 && surface {
        add(rng, "abandoned_outpost", 0.06);
    }
}

fn population(rng: &mut Rng, kind: PlanetKind, lights: f32, region: &str, home: bool) -> u8 {
    use PlanetKind::*;
    let cov = lights.max(0.0);
    let mut pop: u8 = match kind {
        WorldCity => 5,
        City => {
            if rng.chance(0.5) {
                5
            } else {
                4
            }
        }
        Industrial => 4,
        CloudCity => 3,
        _ if cov > 0.45 => 4,
        _ if cov > 0.2 => 3 + rng.chance(0.35) as u8,
        _ if cov > 0.06 => 2 + rng.chance(0.5) as u8,
        _ if cov > 0.0 => 1 + rng.chance(0.5) as u8,
        _ if kind.is_giant() => rng.chance(0.08) as u8,
        _ if kind.is_habitable() => rng.chance(0.5) as u8,
        _ => rng.chance(0.12) as u8,
    };
    // A world named in the appendix is settled: thousands at least, except
    // giants, which half the time have a station or two.
    if home {
        if !kind.is_giant() {
            pop = pop.max(2);
        } else if pop == 0 && rng.chance(0.5) {
            pop = 1;
        }
    }
    if matches!(region, "deep" | "core" | "colonies") && (2..MAX_POPULATION).contains(&pop) && rng.chance(0.3) {
        pop += 1;
    }
    if matches!(region, "wild" | "unknown") && pop >= 2 && pop < MAX_POPULATION && rng.chance(0.4) {
        pop -= 1;
    }
    pop
}

fn climate(kind: PlanetKind, kelvin: f32) -> &'static str {
    use PlanetKind::*;
    if kind.is_giant() {
        return "gas_giant";
    }
    match kind {
        Toxic => "toxic",
        Barren | Moon => "airless",
        Storm | RainWorld | Dark => "stormy",
        Lava | Volcanic | FireWorld | MagmaWorld => "scorching",
        Ice | Snowball | Glacier | Crystal => "frozen",
        Tundra => "cold",
        Jungle | Swamp | Bog | TreeWorld | RainJungle | Fungal => "tropical",
        Desert | Dune | SandSea | Canyon | RedRock | Salt | Oasis | GlassDesert | Sinkhole | TombWorld => {
            if kelvin > 320.0 {
                "hot"
            } else {
                "arid"
            }
        }
        _ if kelvin < 250.0 => "cold",
        _ if kelvin > 320.0 => "hot",
        _ => "temperate",
    }
}

fn terrain(kind: PlanetKind) -> &'static [&'static str] {
    use PlanetKind::*;
    if kind.is_giant() {
        return &["gas"];
    }
    match kind {
        Terran => &["oceans", "plains", "forests"],
        Forest | ForestMoon => &["forests", "lakes"],
        Mountain => &["mountains", "valleys"],
        Ocean | Storm | RainWorld => &["oceans"],
        City | WorldCity => &["cityscape"],
        Industrial => &["industrial_zones", "cityscape"],
        Desert => &["deserts", "craters"],
        Lava => &["lava_seas"],
        Ice => &["ice_fields"],
        Barren | Moon => &["craters"],
        Toxic | Dark => &["rocky_wastes"],
        Savanna => &["grasslands", "seas"],
        Jungle => &["jungles", "rivers"],
        Swamp | Bog => &["swamps", "lakes"],
        Archipelago => &["islands", "shallows"],
        Fungal => &["fungal_forests"],
        Tundra => &["tundra", "snowfields"],
        Dune => &["dunes", "mesas"],
        SandSea => &["dunes", "rocky_wastes"],
        Canyon | TombWorld => &["canyons", "mesas"],
        RedRock => &["canyons", "mesas", "craters"],
        Oasis => &["deserts", "lakes"],
        Salt => &["salt_flats"],
        Crystal => &["crystal_fields"],
        Volcanic | FireWorld => &["volcanoes", "lava_rivers"],
        MagmaWorld => &["ash_plains", "volcanoes"],
        Snowball => &["ice_fields", "snowfields"],
        Glacier => &["glaciers", "ice_fields"],
        TreeWorld => &["forests", "shallows"],
        Garden => &["plains", "swamps", "lakes"],
        Sinkhole => &["plains", "sinkholes"],
        RedMist => &["forests", "swamps"],
        DeepSea => &["oceans", "reefs"],
        RainJungle => &["jungles", "swamps"],
        GlassDesert => &["glassed_wastes"],
        IslandSea => &["oceans", "islands"],
        _ => &[],
    }
}

fn atmosphere(rng: &mut Rng, kind: PlanetKind) -> &'static str {
    use PlanetKind::*;
    match kind {
        // Its city floats in a breathable layer.
        CloudCity => "breathable",
        _ if kind.is_giant() => "gas",
        Barren | Moon => "none",
        Toxic | Lava | MagmaWorld => "toxic",
        Desert | Oasis | Crystal | Dark | Volcanic | GlassDesert | Ice => "thin",
        // Famous worlds keep their canon air.
        _ if kind.famous().is_none() && rng.chance(0.1) => "thin",
        _ => "breathable",
    }
}

fn gravity(rng: &mut Rng, kind: PlanetKind, moon: bool, known: Option<f32>) -> &'static str {
    if let Some(g) = known {
        return if g < 0.8 {
            "light"
        } else if g > 1.25 {
            "heavy"
        } else {
            "standard"
        };
    }
    if kind.is_giant() {
        return "none";
    }
    if moon || matches!(kind, PlanetKind::Barren | PlanetKind::Moon) {
        return if rng.chance(0.7) { "light" } else { "standard" };
    }
    *rng.weighted(&[("standard", 0.74), ("light", 0.13), ("heavy", 0.13)])
}

fn species(rng: &mut Rng, pop: u8, region: &str) -> &'static str {
    if pop == 0 {
        return "none";
    }
    let weights: &[(&str, f32)] = match region {
        "deep" | "core" | "colonies" => &[("humans", 0.55), ("near_humans", 0.15), ("mixed", 0.25), ("natives", 0.05)],
        "inner" | "expansion" | "mid" => &[("humans", 0.35), ("near_humans", 0.15), ("mixed", 0.3), ("natives", 0.2)],
        "unknown" => &[("unknown", 0.4), ("natives", 0.4), ("mixed", 0.1), ("humans", 0.1)],
        _ => &[("humans", 0.25), ("near_humans", 0.1), ("mixed", 0.35), ("natives", 0.3)],
    };
    *rng.weighted(weights)
}

fn resources(rng: &mut Rng, kind: PlanetKind) -> Vec<&'static str> {
    use PlanetKind::*;
    if kind.is_giant() {
        return vec!["gases"];
    }
    let pool: &[(&str, f32)] = match kind {
        Terran | Forest | Garden | ForestMoon | RedMist | Savanna | Mountain => {
            &[("food", 3.0), ("timber", 2.0), ("water", 1.0), ("exotic_life", 1.0), ("ores", 1.0)]
        }
        Jungle | Swamp | Bog | TreeWorld | RainJungle | Fungal => &[("timber", 2.0), ("exotic_life", 3.0), ("food", 1.0)],
        Ocean | Archipelago | Storm | RainWorld | DeepSea | IslandSea => &[("water", 2.0), ("food", 2.0), ("exotic_life", 1.0)],
        City | WorldCity | Industrial => &[("manufacturing", 4.0), ("ores", 1.0)],
        Lava | Volcanic | FireWorld | MagmaWorld => &[("ores", 2.0), ("rare_metals", 2.0)],
        Toxic => &[("gases", 2.0), ("ores", 1.0)],
        Ice | Snowball | Glacier | Tundra => &[("water", 2.0), ("ores", 1.0), ("crystals", 0.5)],
        Crystal => &[("crystals", 3.0), ("rare_metals", 1.0)],
        Barren | Moon | Dark => &[("ores", 3.0), ("rare_metals", 1.0)],
        // Deserts, canyons and the like.
        _ => &[("ores", 3.0), ("rare_metals", 1.0), ("crystals", 0.5), ("water", 0.3)],
    };
    let count = *rng.weighted(&[(0usize, 0.1), (1, 0.55), (2, 0.35)]);
    let mut out: Vec<&str> = Vec::new();
    for _ in 0..count * 3 {
        if out.len() == count {
            break;
        }
        let r = *rng.weighted(pool);
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

fn government(rng: &mut Rng, faction: &str, imperial: u8, pop: u8, natives: bool, mined: bool) -> &'static str {
    let tribal = if natives && pop <= 2 { 1.5 } else { 0.0 };
    match faction {
        "hutt" => *rng.weighted(&[("hutt", 3.0), ("syndicate", 2.0), ("planetary", 1.0)]),
        "independent" => *rng.weighted(&[("planetary", 4.0), ("corporate", 1.0), ("tribal", tribal)]),
        "unclaimed" => *rng.weighted(&[("none", 2.0), ("syndicate", 1.0), ("planetary", 1.0), ("tribal", tribal * 2.0)]),
        _ if imperial >= 3 && pop >= 2 => "imperial",
        _ => *rng.weighted(&[
            ("imperial", imperial as f32),
            ("planetary", 2.0),
            ("corporate", if mined { 1.5 } else { 0.5 }),
            ("syndicate", if imperial == 0 { 1.0 } else { 0.2 }),
            ("tribal", tribal),
            ("military", 0.2 * imperial as f32),
        ]),
    }
}

fn spaceport(rng: &mut Rng, pop: u8, imperial: u8) -> &'static str {
    const CLASSES: [&str; 6] = ["none", "landing_field", "limited", "standard", "stellar", "imperial"];
    let mut i = pop.min(4) as usize;
    if pop >= MAX_POPULATION || (pop == 4 && imperial >= 3 && rng.chance(0.3)) {
        i = 5;
    } else if i >= 2 && rng.chance(0.25) {
        i -= 1;
    }
    CLASSES[i]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::system_config;

    fn canon(name: &str, region: &str) -> Canon {
        Canon {
            name: name.into(),
            region: region.into(),
            ..Canon::default()
        }
    }

    #[test]
    fn one_entry_per_body_and_deterministic() {
        let c = canon("Ord Mantell", "mid");
        let cfg = system_config(7, &c);
        let d = game_data(&cfg, &c, 7);
        assert_eq!(d.bodies.len(), cfg.bodies.len());
        assert_eq!(d, game_data(&cfg, &c, 7));
        let home = d.home.expect("the main world is found by name");
        assert!(matches!(&cfg.bodies[home], Body::Planet(p) if p.name == "Ord Mantell"));
        for (b, body) in d.bodies.iter().zip(&cfg.bodies) {
            if let Body::Planet(p) = body {
                assert_eq!(b.moons.len(), p.moons.len());
            }
        }
    }

    #[test]
    fn imperial_presence_follows_the_rule() {
        let core = canon("A", "core");
        let hutt = canon("B", "hutt");
        for seed in 0..200 {
            // Core base 3, +1 for billions, roll -1..+1, clamped to 3.
            assert!(imperial_presence(&mut Rng::new(seed), &core, 4, true, false) >= 3);
            // Hutt Space base 0, -1 for an empty system: none whatever the roll.
            assert_eq!(imperial_presence(&mut Rng::new(seed), &hutt, 0, false, false), 0);
        }
        // Independent systems stay light at most, even in the Core.
        let indie = Canon { independent: true, ..core };
        for seed in 0..200 {
            assert!(imperial_presence(&mut Rng::new(seed), &indie, 5, true, true) <= 1);
        }
    }

    #[test]
    fn factions_follow_region_and_asterisk() {
        for seed in 0..30 {
            let c = canon("Nal Hutta", "hutt");
            assert_eq!(game_data(&system_config(seed, &c), &c, seed).faction.as_deref(), Some("hutt"));
            let c = Canon {
                independent: true,
                ..canon("Hapes", "inner")
            };
            assert_eq!(game_data(&system_config(seed, &c), &c, seed).faction.as_deref(), Some("independent"));
        }
    }

    #[test]
    fn the_main_world_is_the_population_center() {
        for (name, region) in [("Tatooine", "outer"), ("Ord Mantell", "mid"), ("Bespin", "outer"), ("Rhen Var", "wild")] {
            for seed in 0..40 {
                let c = canon(name, region);
                let d = game_data(&system_config(seed, &c), &c, seed);
                let h = d.home.expect("main world");
                let main = &d.bodies[h];
                // A giant main world counts with its moons (Bespin, Yavin).
                let giant = matches!(&system_config(seed, &c).bodies[h], Body::Planet(p) if p.look.kind.is_giant());
                let top = if giant {
                    std::iter::once(main).chain(&main.moons).filter_map(|b| b.population).max().unwrap()
                } else {
                    main.population.unwrap()
                };
                let others = d.bodies.iter().enumerate().flat_map(|(i, b)| {
                    let own = (i != h).then_some(b);
                    let moons = if i == h && giant { &[][..] } else { &b.moons[..] };
                    own.into_iter().chain(moons)
                });
                for b in others {
                    assert!(b.population.unwrap() <= top, "{name} seed {seed}: a body outnumbers the main world");
                }
            }
        }
        // Settled unless a giant: thousands at least.
        for seed in 0..40 {
            let c = canon("Tatooine", "outer");
            let d = game_data(&system_config(seed, &c), &c, seed);
            assert!(d.bodies[d.home.unwrap()].population.unwrap() >= 2, "seed {seed}");
        }
    }

    #[test]
    fn famous_moons_are_settled_and_flagged() {
        for seed in 0..40 {
            let c = canon("Nal Hutta", "hutt");
            // The data of the moon named `name` around the main world.
            let moon = |cfg: &SystemConfig, d: &SystemData, name: &str| {
                let h = d.home.expect("main world");
                let Body::Planet(p) = &cfg.bodies[h] else { panic!("the main world is a planet") };
                let j = p.moons.iter().position(|m| m.name == name).expect("the famous moon is drawn");
                (d.bodies[h].moons[j].clone(), d.bodies[h].moons.iter().filter(|m| m.famous).count())
            };
            let cfg = system_config(seed, &c);
            let (nar, famous) = moon(&cfg, &game_data(&cfg, &c, seed), "Nar Shaddaa");
            assert!(nar.famous && famous == 1, "seed {seed}");
            // The Smugglers' Moon may outnumber Nal Hutta itself.
            assert_eq!(nar.population, Some(5), "seed {seed}");
            let c = canon("Jedha", "mid");
            let cfg = system_config(seed, &c);
            let (jedha, _) = moon(&cfg, &game_data(&cfg, &c, seed), "Jedha");
            assert!(jedha.famous && jedha.population.unwrap() >= 2, "seed {seed}");
        }
    }

    #[test]
    fn coruscant_is_a_crowded_world_city() {
        let c = canon("Coruscant", "core");
        let cfg = system_config(3, &c);
        let d = game_data(&cfg, &c, 3);
        let home = &d.bodies[d.home.unwrap()];
        assert_eq!(home.population, Some(5));
        assert_eq!(home.terrain, vec!["cityscape"]);
        assert_eq!(home.spaceport.as_deref(), Some("imperial"));
    }

    #[test]
    fn known_gravity_and_day_apply_to_the_main_world() {
        let c = Canon {
            gravity: Some(1.6),
            day: Some(23.0),
            year: Some(304.0),
            ..canon("Tatooine", "outer")
        };
        let cfg = system_config(5, &c);
        let d = game_data(&cfg, &c, 5);
        let home = &d.bodies[d.home.unwrap()];
        assert_eq!(home.gravity.as_deref(), Some("heavy"));
        assert_eq!(home.day, Some(23.0));
        assert_eq!(home.year, Some(304.0));
        assert_eq!(home.atmosphere.as_deref(), Some("breathable"));
    }
}
