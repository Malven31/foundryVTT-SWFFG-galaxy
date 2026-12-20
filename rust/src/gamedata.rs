//! Game data of galaxy systems, in the era of the Galactic Civil War: who
//! controls the system, how strongly the Empire holds it, and for every
//! planet, moon and belt its climate, terrain, air, gravity, people,
//! government, spaceport, resources and points of interest.
//!
//! Generated from each body's kind, orbit temperature and city lights, the
//! system's region and its seed, then bent to the lore of famous worlds
//! ([`Lore`]). Values are keys the module translates; `None` means unknown
//! (a valid answer, which the GM may also choose).

use serde::{Deserialize, Serialize};

use crate::canon::{self, Canon, Lore};
use crate::planet::PlanetParams;
use crate::presets::PlanetKind;
use crate::rng::{derive_seed, Rng};
use crate::ruin::Ruin;
use crate::scene::orbit_temperatures;
use crate::system::{Body, PlanetEntry, SystemConfig};

/// Population: the order of magnitude of the number of inhabitants (its
/// log10). 0 none, 1 dozens, 2 hundreds, 3 thousands, 4 tens of thousands,
/// 5 hundreds of thousands, 6 millions, 7 tens of millions, 8 hundreds of
/// millions, 9 billions, 10 tens of billions, 11 hundreds of billions,
/// 12 a trillion or more.
pub const MAX_POPULATION: u8 = 12;

/// Version of the data's format. 2: populations are orders of magnitude
/// (version 1, unmarked, had 0 none, 1 hundreds, 2 thousands, 3 millions,
/// 4 billions, 5 trillions).
pub const DATA_VERSION: u8 = 2;

/// Resources the Empire wants to hold.
const VALUABLE: &[&str] = &["rare_metals", "crystals", "gases", "manufacturing"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SystemData {
    /// [`DATA_VERSION`] (0: version 1).
    pub v: u8,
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
    // Destruction last: the neighbors keep the people they had beside the
    // world before it was struck.
    // Comets and what is built in orbit are drawn whole whatever their `ruin`
    // says (the GM may have changed a destroyed world's kind), so their data is too.
    let ruin = |l: &PlanetParams| if l.kind.has_surface() { l.ruin } else { Ruin::Intact };
    for (body, d) in cfg.bodies.iter().zip(&mut bodies) {
        if let Body::Planet(p) = body {
            wreck(d, ruin(&p.look));
            for (m, md) in p.moons.iter().zip(&mut d.moons) {
                wreck(md, ruin(&m.look));
            }
        }
    }

    let all = || bodies.iter().flat_map(|b| std::iter::once(b).chain(&b.moons));
    let max_pop = all().filter_map(|b| b.population).max().unwrap_or(0);
    // Worked resources only: an empty gas giant is no reason for a garrison.
    let valuable = all().any(|b| b.population.unwrap_or(0) >= 2 && b.resources.iter().any(|r| VALUABLE.contains(&r.as_str())));
    let shipyard = all().any(|b| b.features.iter().any(|f| f == "shipyard"));
    let lore = canon.lore.as_ref();
    let imperial = imperial_presence(&mut rng, canon, max_pop, valuable, shipyard);
    let imperial = lore.and_then(|l| l.imperial).map_or(imperial, |p| p.min(3));
    let faction = if canon.independent {
        "independent"
    } else if region == "hutt" {
        "hutt"
    } else if matches!(region, "wild" | "unknown") && imperial == 0 {
        "unclaimed"
    } else {
        "empire"
    };
    let faction = lore.and_then(|l| l.faction.as_deref()).unwrap_or(faction).to_string();

    // Then who rules each world, its spaceport and the rest of its sights.
    for b in &mut bodies {
        politics(&mut rng, b, &faction, imperial, region);
        for m in &mut b.moons {
            politics(&mut rng, m, &faction, imperial, region);
        }
    }
    // The lore has the last word on the main world and its famous moons.
    if let (Some(h), Some(lore)) = (home, lore)
        && let Body::Planet(p) = &cfg.bodies[h]
    {
        if !p.look.ruin.is_destroyed() {
            lore_politics(&mut bodies[h], lore, p.look.ruin);
        }
        for (m, md) in p.moons.iter().zip(&mut bodies[h].moons) {
            if let Some(ml) = lore.moons.get(&m.name).filter(|_| !m.look.ruin.is_destroyed()) {
                lore_politics(md, ml, m.look.ruin);
            }
        }
    }
    SystemData {
        v: DATA_VERSION,
        faction: Some(faction),
        imperial: Some(imperial),
        home,
        bodies,
    }
}

/// Imperial presence (0 none, 1 light, 2 moderate, 3 heavy): a base by
/// region (Core 2, Mid and Outer Rim 1, Hutt and Wild Space none), +1 on a
/// major route, +1 for billions of people, valuable resources or a
/// shipyard, -1 when there is little worth holding, then a seeded roll
/// (-1 30 %, 0 45 %, +1 25 %). Off the major routes, a system with little
/// worth holding is left alone half the time. Systems outside the Empire
/// and Hutt Space (the Empire deals with the Hutts) stay at light at most.
pub fn imperial_presence(rng: &mut Rng, canon: &Canon, max_pop: u8, valuable: bool, shipyard: bool) -> u8 {
    let mut p: i32 = match canon.region.as_str() {
        "core" | "colonies" | "deep" => 2,
        "inner" | "expansion" | "mid" | "outer" => 1,
        _ => 0,
    };
    if canon.route {
        p += 1;
    }
    let worth = max_pop >= 9 || valuable || shipyard;
    if worth {
        p += 1;
    }
    let little = max_pop <= 4 && !valuable;
    if little {
        p -= 1;
    }
    let roll = rng.f32();
    p += if roll < 0.3 {
        -1
    } else if roll < 0.75 {
        0
    } else {
        1
    };
    // Not worth a garrison: the Empire looks elsewhere.
    if !canon.route && !worth && max_pop < 6 && rng.chance(0.5) {
        p = 0;
    }
    if canon.independent || canon.region == "hutt" {
        p = p.min(1);
    }
    p.clamp(0, 3) as u8
}

/// The lore's people and nature of a world (before politics, which follow
/// from them). A world the lore empties or settles gets its people anew,
/// unless the lore names them.
fn lore_nature(rng: &mut Rng, d: &mut BodyData, lore: &Lore, region: &str) {
    let set = |field: &mut Option<String>, v: &Option<String>| {
        if v.is_some() {
            field.clone_from(v);
        }
    };
    if let Some(p) = lore.population {
        let p = p.min(MAX_POPULATION);
        if lore.species.is_none() && (p == 0) != (d.population.unwrap_or(0) == 0) {
            d.species = s(species(rng, p, region));
        }
        d.population = Some(p);
    }
    set(&mut d.species, &lore.species);
    set(&mut d.climate, &lore.climate);
    set(&mut d.atmosphere, &lore.atmosphere);
    if let Some(t) = &lore.terrain {
        d.terrain.clone_from(t);
    }
    if let Some(r) = &lore.resources {
        d.resources.clone_from(r);
    }
}

/// The lore's government, spaceport and sights of a world. A struck world
/// keeps its devastated zone first.
fn lore_politics(d: &mut BodyData, lore: &Lore, ruin: Ruin) {
    if lore.government.is_some() {
        d.government.clone_from(&lore.government);
    }
    if lore.spaceport.is_some() {
        d.spaceport.clone_from(&lore.spaceport);
    }
    if let Some(f) = &lore.features {
        d.features.clone_from(f);
        if ruin == Ruin::Scarred {
            devastate(d);
        }
    }
}

/// Puts the devastated zone first among a struck world's sights (three at most).
fn devastate(d: &mut BodyData) {
    d.features.retain(|f| f != "devastation");
    d.features.insert(0, "devastation".into());
    d.features.truncate(3);
}

/// A planet and its moons. `home`: the canon of the system for its main
/// world. Its moons are never more populated than it, except famous moons
/// (Nar Shaddaa). Around a giant main world the moons may be the settled
/// ones. When the lore gives a population, of the main world or of famous
/// moons (Yavin 4, the Forest Moon of Endor), no other moon, famous or not,
/// outnumbers the largest of them (Kef Bir). When the system is named after
/// a moon (Jedha around NaJedha), the main planet is no more populated than
/// that moon.
fn planet(rng: &mut Rng, p: &PlanetEntry, kelvin: f32, region: &str, home: Option<&Canon>, cap: u8) -> BodyData {
    let lore = home.and_then(|c| c.lore.as_ref());
    let moon_lore = |name: &str| lore.and_then(|l| l.moons.get(name));
    let named_after = home.and_then(|c| moon_lore(c.name.trim())?.population);
    let mut d = world(rng, &p.look, kelvin, region, false, home, home.is_some(), named_after.map_or(cap, |n| cap.min(n)));
    if let Some(l) = lore {
        lore_nature(rng, &mut d, l, region);
    }
    let famous = home.map(|c| canon::famous_moons(&c.name)).unwrap_or_default();
    let is_famous = |name: &str| famous.iter().any(|f| f.name == name);
    // Famous moons the lore counts first: they set the others' bound.
    let mut moons: Vec<Option<BodyData>> = vec![None; p.moons.len()];
    for (slot, m) in moons.iter_mut().zip(&p.moons) {
        if let Some(ml) = moon_lore(&m.name).filter(|ml| is_famous(&m.name) && ml.population.is_some()) {
            let mut md = world(rng, &m.look, kelvin, region, true, None, true, cap);
            md.famous = true;
            lore_nature(rng, &mut md, ml, region);
            *slot = Some(md);
        }
    }
    let counted = lore.is_some_and(|l| l.population.is_some()) || moons.iter().any(Option::is_some);
    let bound = moons.iter().flatten().chain([&d]).filter_map(|b| b.population).max().unwrap_or(0);
    let moon_cap = match home {
        Some(_) if !p.look.kind.is_giant() => d.population.unwrap_or(0),
        Some(_) if counted => bound,
        _ => cap,
    };
    let famous_cap = if counted { bound } else { cap };
    d.moons = p
        .moons
        .iter()
        .zip(moons)
        .map(|(m, done)| {
            done.unwrap_or_else(|| {
                let famous = is_famous(&m.name);
                let mut md = world(rng, &m.look, kelvin, region, true, None, famous, if famous { famous_cap } else { moon_cap });
                md.famous = famous;
                if let Some(ml) = moon_lore(&m.name) {
                    lore_nature(rng, &mut md, ml, region);
                }
                md
            })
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
    if kind.is_special() {
        return minor_body(rng, kind, kelvin, region, cap);
    }
    let mut pop = population(rng, kind, look.lights.coverage, region, settled).min(cap);
    // A dark moon holds an outpost at most.
    if moon && !settled && look.lights.coverage <= 0.0 {
        pop = pop.min(2);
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
    if pop >= 6 && rng.chance(if ind { 0.5 } else { 0.08 }) {
        d.features.push("shipyard".into());
    }
    if pop >= 8 && rng.chance(0.35) {
        d.features.push("trade_hub".into());
    }
    let mined = d.resources.iter().any(|r| matches!(r.as_str(), "ores" | "rare_metals" | "crystals" | "gases"));
    if mined && (2..=5).contains(&pop) && rng.chance(0.5) {
        d.features.push("mining_colony".into());
    }
    d
}

/// A dwarf planet, a comet, or what people built or left in orbit
/// ([`crate::extras`]): a dwarf planet is airless, now and then with a few
/// miners; a comet is ice and frozen gases; a station or a shipyard holds
/// thousands to hundreds of thousands (never more than `cap`), with air and
/// gravity of its own; a wreck is salvage, empty or picked over by a few
/// scavengers.
fn minor_body(rng: &mut Rng, kind: PlanetKind, kelvin: f32, region: &str, cap: u8) -> BodyData {
    use PlanetKind::*;
    let frozen = kelvin < crate::random::FROST_LINE;
    let mut features: Vec<&str> = Vec::new();
    let (climate, terrain, atmosphere, gravity, pop, resources): (&str, &[&str], &str, &str, u8, Vec<&str>) = match kind {
        Dwarf => {
            let pop = if rng.chance(0.12) { span(rng, 1, 3) } else { 0 };
            if pop > 0 && rng.chance(0.5) {
                features.push("mining_colony");
            }
            let (climate, terrain, resources) = if frozen {
                ("frozen", &["craters", "ice_fields"][..], vec!["ores", "water"])
            } else {
                ("airless", &["craters"][..], vec!["ores"])
            };
            (climate, terrain, "none", "light", pop, resources)
        }
        Comet => ("frozen", &["ice_fields"], "none", "none", 0, vec!["water", "gases"]),
        Station | Shipyard => {
            let shipyard = kind == Shipyard;
            if shipyard {
                features.push("shipyard");
            }
            let resources = if shipyard { vec!["manufacturing"] } else { Vec::new() };
            ("controlled", &["station_decks"], "breathable", "standard", span(rng, 3, 5), resources)
        }
        _ => {
            features.push("wreck_field");
            let pop = if rng.chance(0.25) { span(rng, 1, 2) } else { 0 };
            ("airless", &["wreckage"], "none", "none", pop, vec!["salvage"])
        }
    };
    let pop = pop.min(cap);
    BodyData {
        climate: s(climate),
        terrain: list(terrain),
        atmosphere: s(atmosphere),
        gravity: s(gravity),
        population: Some(pop),
        species: s(species(rng, pop, region)),
        resources: list(&resources),
        features: list(&features),
        ..BodyData::default()
    }
}

/// An asteroid belt: rock and ice, sometimes miners, hundreds to tens of
/// thousands (when the main world is inhabited: `cap` > 0), or pirates.
fn belt(rng: &mut Rng, cap: u8) -> BodyData {
    let mut resources = vec!["ores"];
    if rng.chance(0.35) {
        resources.push("rare_metals");
    }
    if rng.chance(0.25) {
        resources.push("water");
    }
    let miners = rng.chance(0.25);
    let pop = if miners { span(rng, 2, 4) } else { 0 }.min(cap);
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

/// What a blast leaves of a world's data ([`Ruin`]). A scarred world keeps
/// a hundredth of its people around a devastated zone; a broken one is an
/// airless remnant where nobody lives, its ores laid bare. Its moons stay as
/// they are.
fn wreck(d: &mut BodyData, ruin: Ruin) {
    match ruin {
        Ruin::Intact => {}
        Ruin::Scarred => {
            let before = d.population.unwrap_or(0);
            let after = before.saturating_sub(2);
            if before > 0 && after == 0 {
                d.species = s("none");
            }
            d.population = Some(after);
            if !d.terrain.iter().any(|t| t == "glassed_wastes") {
                d.terrain.push("glassed_wastes".into());
            }
            devastate(d);
        }
        _ => {
            let fragments = matches!(ruin, Ruin::Shattered | Ruin::Fragments);
            *d = BodyData {
                climate: s("airless"),
                terrain: list(if fragments { &["planet_fragments"] } else { &["asteroids"] }),
                atmosphere: s("none"),
                gravity: s(if ruin == Ruin::Shattered { "light" } else { "none" }),
                population: Some(0),
                species: s("none"),
                resources: list(&["ores", "rare_metals"]),
                features: vec!["world_remnants".into()],
                famous: d.famous,
                moons: std::mem::take(&mut d.moons),
                ..BodyData::default()
            };
        }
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
    d.spaceport = s(spaceport(rng, pop));
    // Stations and wrecks hold no ruins nor wonders of nature.
    let built = d.terrain.iter().any(|t| t == "station_decks" || t == "wreckage");
    let habitable = d.atmosphere.as_deref() == Some("breathable") && !built;
    let surface = d.gravity.as_deref() != Some("none");
    let features = &mut d.features;
    let mut add = |rng: &mut Rng, key: &str, chance: f32| {
        if features.len() < 3 && rng.chance(chance) {
            features.push(key.to_string());
        }
    };
    if imperial >= 2 && pop >= 3 {
        add(rng, "imperial_garrison", 0.25 * (imperial - 1) as f32);
    }
    if imperial <= 1 && pop >= 2 {
        add(rng, "smugglers_den", 0.2);
    }
    if matches!(region, "outer" | "hutt" | "wild") && pop <= 5 {
        add(rng, "pirate_haven", 0.1);
    }
    if faction == "empire" && pop >= 3 {
        add(rng, "rebel_cell", 0.05);
    }
    add(rng, "ancient_ruins", if built { 0.0 } else if habitable { 0.08 } else { 0.04 });
    if habitable {
        add(rng, "natural_wonder", 0.06);
    }
    add(rng, "research_station", 0.04);
    if pop == 0 && surface {
        add(rng, "abandoned_outpost", 0.06);
    }
}

/// How many people a world holds (see [`MAX_POPULATION`]), over the whole
/// scale: city worlds tens of billions to trillions, industrial worlds
/// hundreds of millions to tens of billions; other worlds by the share of
/// their land their city lights cover (a fully settled terran world holds
/// billions, a lit spot here and there thousands to millions), less on harsh
/// worlds (outposts), give or take one order. Dark worlds are empty or hold
/// a few natives or stations.
fn population(rng: &mut Rng, kind: PlanetKind, lights: f32, region: &str, home: bool) -> u8 {
    use PlanetKind::*;
    let cov = lights.max(0.0);
    let harsh = matches!(
        kind.base(),
        Desert | Dune | Canyon | Salt | Oasis | Ice | Crystal | Barren | Moon | Dark | Volcanic | Tundra | Toxic | Lava
    );
    // `chance` of an order between `lo` and `hi`, else nobody.
    let some = |rng: &mut Rng, chance: f32, lo: u8, hi: u8| if rng.chance(chance) { span(rng, lo, hi) } else { 0 };
    let mut pop: u8 = match kind {
        WorldCity => span(rng, 10, 12),
        City => span(rng, 9, 11),
        Industrial => span(rng, 8, 10),
        CloudCity => span(rng, 5, 7),
        _ if cov > 0.0 => {
            // 0.2 of the land lit: tens of millions; ten times more or less
            // lights, three orders more or less.
            let order = 7.5 + 3.3 * (cov / 0.2).log10() - if harsh { 1.5 } else { 0.0 } + rng.range(-1.0, 1.0);
            order.round().clamp(2.0, 11.0) as u8
        }
        _ if kind.is_giant() => some(rng, 0.08, 2, 3),
        _ if kind.is_habitable() => some(rng, 0.5, 2, 6),
        _ => some(rng, 0.12, 1, 3),
    };
    // A world named in the appendix is settled: thousands to millions at
    // least, except giants, which half the time have stations.
    if home {
        if !kind.is_giant() {
            if pop < 3 {
                pop = span(rng, 3, 6);
            }
        } else if pop == 0 && rng.chance(0.5) {
            pop = span(rng, 2, 4);
        }
    }
    if matches!(region, "deep" | "core" | "colonies") && (3..MAX_POPULATION).contains(&pop) && rng.chance(0.3) {
        pop += 1;
    }
    if matches!(region, "wild" | "unknown") && (3..MAX_POPULATION).contains(&pop) && rng.chance(0.4) {
        pop -= 1;
    }
    pop
}

/// An order of population between `lo` and `hi`, both included.
fn span(rng: &mut Rng, lo: u8, hi: u8) -> u8 {
    rng.range_usize(lo as usize, hi as usize) as u8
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

/// Who rules a world. Most worlds of the Empire keep their own government
/// under the Imperial Senate's oversight and a Moff's sector; an Imperial
/// governor rules directly only some of them, more where the Empire holds
/// the system hard.
fn government(rng: &mut Rng, faction: &str, imperial: u8, pop: u8, natives: bool, mined: bool) -> &'static str {
    let tribal = if natives && pop <= 5 { 1.5 } else { 0.0 };
    match faction {
        "hutt" => *rng.weighted(&[("hutt", 3.0), ("syndicate", 2.0), ("planetary", 1.0)]),
        "independent" => *rng.weighted(&[("planetary", 4.0), ("corporate", 1.0), ("tribal", tribal)]),
        "unclaimed" => *rng.weighted(&[("none", 2.0), ("syndicate", 1.0), ("planetary", 1.0), ("tribal", tribal * 2.0)]),
        _ => *rng.weighted(&[
            ("imperial", [0.0, 0.3, 1.0, 2.0][imperial.min(3) as usize]),
            ("planetary", 3.0),
            ("corporate", if mined { 1.5 } else { 0.5 }),
            ("syndicate", if imperial == 0 { 1.0 } else { 0.2 }),
            ("tribal", tribal),
            ("military", 0.15 * imperial as f32),
        ]),
    }
}

/// A world's spaceport, by its population: landing fields for hundreds,
/// limited ports for thousands, standard ports up to tens of millions,
/// stellar ports for hundreds of millions to tens of billions, and the
/// largest grade, "Imperial class", for city worlds of hundreds of billions
/// or more; a quarter of the worlds of thousands to hundreds of millions
/// make do with one grade less.
fn spaceport(rng: &mut Rng, pop: u8) -> &'static str {
    const CLASSES: [&str; 6] = ["none", "landing_field", "limited", "standard", "stellar", "imperial"];
    let mut i = match pop {
        0 => 0,
        1..=2 => 1,
        3..=4 => 2,
        5..=7 => 3,
        8..=10 => 4,
        _ => 5,
    };
    if (3..=8).contains(&pop) && rng.chance(0.25) {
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
            // Core base 2, +1 for billions, roll -1..+1.
            assert!(imperial_presence(&mut Rng::new(seed), &core, 9, true, false) >= 2);
            // Hutt Space base 0, -1 for an empty system: none whatever the roll.
            assert_eq!(imperial_presence(&mut Rng::new(seed), &hutt, 0, false, false), 0);
        }
        // Independent systems stay light at most, even in the Core.
        let indie = Canon { independent: true, ..core };
        for seed in 0..200 {
            assert!(imperial_presence(&mut Rng::new(seed), &indie, 12, true, true) <= 1);
        }
    }

    #[test]
    fn the_empire_does_not_hold_every_world_the_same() {
        // Systems named at random in each region, as the galaxy has them.
        let mut presence = [0usize; 4];
        let (mut governments, mut imperial_rule, mut ports, mut imperial_ports) = (0, 0, 0, 0);
        for seed in 0..400u64 {
            let region = ["core", "inner", "mid", "outer"][seed as usize % 4];
            let c = canon(&format!("Sys{seed}"), region);
            let d = game_data(&system_config(seed, &c), &c, seed);
            presence[d.imperial.unwrap() as usize] += 1;
            for b in d.bodies.iter().filter(|b| b.population.unwrap_or(0) > 0) {
                governments += 1;
                imperial_rule += usize::from(b.government.as_deref() == Some("imperial"));
                ports += 1;
                imperial_ports += usize::from(b.spaceport.as_deref() == Some("imperial"));
            }
        }
        assert!(presence.iter().all(|&n| n >= 20), "presence by level: {presence:?}");
        assert!(imperial_rule * 3 < governments, "{imperial_rule} of {governments} worlds under an Imperial governor");
        assert!(imperial_ports * 20 < ports, "{imperial_ports} of {ports} spaceports of the Imperial class");
    }

    #[test]
    fn populations_cover_the_whole_scale() {
        // Main worlds named in the appendix: no gap between thousands and billions.
        let mut orders = [0usize; MAX_POPULATION as usize + 1];
        for seed in 0..600u64 {
            let region = ["core", "inner", "mid", "outer", "wild"][seed as usize % 5];
            let c = canon(&format!("Sys{seed}"), region);
            let d = game_data(&system_config(seed, &c), &c, seed);
            orders[d.bodies[d.home.unwrap()].population.unwrap() as usize] += 1;
        }
        for order in 3..=9 {
            assert!(orders[order] >= 15, "order {order}: {} main worlds of 600 ({orders:?})", orders[order]);
        }
    }

    #[test]
    fn the_lore_destroys_worlds() {
        // Alderaan: an asteroid field where nobody lives, whatever it held.
        let alderaan = Lore { ruin: Some(Ruin::Field), population: Some(9), species: Some("humans".into()), ..Lore::default() };
        // Jedha: the moon struck but whole, its sights led by the blast.
        let struck = Lore { population: Some(7), features: Some(vec!["ancient_ruins".into(), "smugglers_den".into(), "rebel_cell".into()]), ruin: Some(Ruin::Scarred), ..Lore::default() };
        let jedha = Lore { moons: [("Jedha".to_string(), struck)].into(), ..Lore::default() };
        for seed in 0..20 {
            let c = Canon { lore: Some(alderaan.clone()), ..canon("Alderaan", "core") };
            let cfg = system_config(seed, &c);
            let d = game_data(&cfg, &c, seed);
            let h = d.home.unwrap();
            assert!(matches!(&cfg.bodies[h], Body::Planet(p) if p.look.ruin == Ruin::Field));
            let home = &d.bodies[h];
            assert_eq!((home.population, home.species.as_deref(), home.government.as_deref()), (Some(0), Some("none"), Some("none")));
            assert_eq!(home.terrain, vec!["asteroids"]);
            assert_eq!(home.features[0], "world_remnants");

            let c = Canon { lore: Some(jedha.clone()), ..canon("Jedha", "mid") };
            let cfg = system_config(seed, &c);
            let d = game_data(&cfg, &c, seed);
            let (i, j) = cfg
                .bodies
                .iter()
                .enumerate()
                .find_map(|(i, b)| match b {
                    Body::Planet(p) => p.moons.iter().position(|m| m.name == "Jedha").map(|j| (i, j)),
                    Body::Belt(_) => None,
                })
                .expect("Jedha is a moon");
            let Body::Planet(p) = &cfg.bodies[i] else { unreachable!() };
            assert_eq!(p.moons[j].look.ruin, Ruin::Scarred);
            let moon = &d.bodies[i].moons[j];
            assert_eq!(moon.population, Some(5), "a hundredth of its people left");
            assert_eq!(moon.features, vec!["devastation", "ancient_ruins", "smugglers_den"]);
            assert!(moon.terrain.iter().any(|t| t == "glassed_wastes"));
        }
    }

    #[test]
    fn the_lore_has_the_last_word() {
        let lore = Lore {
            population: Some(5),
            species: Some("mixed".into()),
            government: Some("hutt".into()),
            spaceport: Some("limited".into()),
            features: Some(vec!["smugglers_den".into()]),
            faction: Some("hutt".into()),
            imperial: Some(1),
            moons: [("Forest Moon of Endor".to_string(), Lore { population: Some(7), species: Some("natives".into()), ..Lore::default() })].into(),
            ..Lore::default()
        };
        for seed in 0..20 {
            let c = Canon { lore: Some(lore.clone()), ..canon("Tatooine", "outer") };
            let d = game_data(&system_config(seed, &c), &c, seed);
            let home = &d.bodies[d.home.unwrap()];
            assert_eq!(home.population, Some(5));
            assert_eq!(home.species.as_deref(), Some("mixed"));
            assert_eq!(home.government.as_deref(), Some("hutt"));
            assert_eq!(home.spaceport.as_deref(), Some("limited"));
            assert_eq!(home.features, vec!["smugglers_den"]);
            assert_eq!((d.faction.as_deref(), d.imperial), (Some("hutt"), Some(1)));
            assert_eq!(d.v, DATA_VERSION);
            // No other body outnumbers the main world the lore sized.
            assert!(d.bodies.iter().flat_map(|b| std::iter::once(b).chain(&b.moons)).all(|b| b.population.unwrap() <= 5));
            // A famous moon's own lore.
            let c = Canon { lore: Some(lore.clone()), ..canon("Endor", "outer") };
            let cfg = system_config(seed, &c);
            let d = game_data(&cfg, &c, seed);
            let h = d.home.unwrap();
            let Body::Planet(p) = &cfg.bodies[h] else { panic!("Endor is a planet") };
            let j = p.moons.iter().position(|m| m.name == "Forest Moon of Endor").unwrap();
            assert_eq!(d.bodies[h].moons[j].population, Some(7));
            assert_eq!(d.bodies[h].moons[j].species.as_deref(), Some("natives"));
        }
    }

    #[test]
    fn the_famous_world_is_the_most_populated() {
        let moon = |name: &str, population| (name.to_string(), Lore { population: Some(population), ..Lore::default() });
        // (system, region, lore of the main world, the bound)
        let cases = [
            ("Endor", "outer", Lore { moons: [moon("Forest Moon of Endor", 7)].into(), ..Lore::default() }, 7),
            ("Yavin", "outer", Lore { population: Some(0), moons: [moon("Yavin 4", 3)].into(), ..Lore::default() }, 3),
            ("Jedha", "mid", Lore { moons: [moon("Jedha", 7)].into(), ..Lore::default() }, 7),
        ];
        for seed in 0..60 {
            for (name, region, lore, bound) in &cases {
                let c = Canon { lore: Some(lore.clone()), ..canon(name, region) };
                let d = game_data(&system_config(seed, &c), &c, seed);
                let all: Vec<u8> = d.bodies.iter().flat_map(|b| std::iter::once(b).chain(&b.moons)).map(|b| b.population.unwrap()).collect();
                assert_eq!(all.iter().max(), Some(bound), "{name} (seed {seed}): {all:?}");
            }
            // A world the lore empties has no people left.
            let c = Canon { lore: Some(Lore { population: Some(0), ..Lore::default() }), ..canon("Dagobah", "outer") };
            let d = game_data(&system_config(seed, &c), &c, seed);
            let home = &d.bodies[d.home.unwrap()];
            assert_eq!((home.species.as_deref(), home.government.as_deref()), (Some("none"), Some("none")));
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
            assert!(d.bodies[d.home.unwrap()].population.unwrap() >= 3, "seed {seed}");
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
            assert!(nar.population.unwrap() >= 10, "seed {seed}");
            let c = canon("Jedha", "mid");
            let cfg = system_config(seed, &c);
            let (jedha, _) = moon(&cfg, &game_data(&cfg, &c, seed), "Jedha");
            assert!(jedha.famous && jedha.population.unwrap() >= 3, "seed {seed}");
        }
    }

    #[test]
    fn coruscant_is_a_crowded_world_city() {
        for seed in 0..20 {
            let c = canon("Coruscant", "core");
            let cfg = system_config(seed, &c);
            let d = game_data(&cfg, &c, seed);
            let home = &d.bodies[d.home.unwrap()];
            assert!(home.population.unwrap() >= 10, "seed {seed}");
            assert_eq!(home.terrain, vec!["cityscape"]);
            assert!(matches!(home.spaceport.as_deref(), Some("imperial" | "stellar")), "seed {seed}");
            // The only city world of its system.
            let cities = cfg.bodies.iter().filter(|b| matches!(b, Body::Planet(p) if crate::random::is_city(p.look.kind))).count();
            assert_eq!(cities, 1, "seed {seed}");
        }
    }

    /// `cargo test --lib data_sample -- --ignored --nocapture`: how the
    /// game data spreads over a thousand systems.
    #[test]
    #[ignore]
    fn data_sample() {
        use std::collections::BTreeMap;
        let mut main_pop = [0usize; MAX_POPULATION as usize + 1];
        let mut presence: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
        let mut gov: BTreeMap<String, usize> = BTreeMap::new();
        let mut port: BTreeMap<String, usize> = BTreeMap::new();
        for seed in 0..1000u64 {
            let region = ["core", "colonies", "inner", "expansion", "mid", "outer", "hutt", "wild"][seed as usize % 8];
            let c = canon(&format!("Sys{seed}"), region);
            let d = game_data(&system_config(seed, &c), &c, seed);
            main_pop[d.bodies[d.home.unwrap()].population.unwrap() as usize] += 1;
            presence.entry(region).or_default()[d.imperial.unwrap() as usize] += 1;
            for b in d.bodies.iter().flat_map(|b| std::iter::once(b).chain(&b.moons)).filter(|b| b.population.unwrap_or(0) > 0) {
                *gov.entry(b.government.clone().unwrap_or_default()).or_default() += 1;
                *port.entry(b.spaceport.clone().unwrap_or_default()).or_default() += 1;
            }
        }
        println!("main world population by order 0..12: {main_pop:?}");
        println!("Imperial presence 0..3 by region: {presence:?}");
        println!("governments of inhabited bodies: {gov:?}");
        println!("spaceports of inhabited bodies: {port:?}");
    }

    #[test]
    fn one_city_world_per_system() {
        for seed in 0..500u64 {
            let c = canon(&format!("Sys{seed}"), "core");
            let cfg = system_config(seed, &c);
            let cities = cfg.bodies.iter().filter(|b| matches!(b, Body::Planet(p) if crate::random::is_city(p.look.kind))).count();
            assert!(cities <= 1, "seed {seed}: {cities} city worlds");
            let cfg = crate::random::random_system(seed);
            let cities = cfg.bodies.iter().filter(|b| matches!(b, Body::Planet(p) if crate::random::is_city(p.look.kind))).count();
            assert!(cities <= 1, "random seed {seed}: {cities} city worlds");
        }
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
