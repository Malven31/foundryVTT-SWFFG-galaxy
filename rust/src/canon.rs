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
//! - as in Star Wars, the other planets have names of their own (Ohann and
//!   Adriana around Tatooine), now and then a numbered family (Vandor-1,
//!   Vandor-2 around Coruscant); moons bear their planet's name and their
//!   number from it outward (Yavin 4, the fourth moon of Yavin), except
//!   famous moons with names of their own ([`FAMOUS_MOONS`]: Nar Shaddaa);
//!   a few lifeless bodies nobody named keep a survey designation
//!   ("AX-456", "OHS1782-03"; [`designate`]);
//! - a second sun is drawn up and to the right of the first;
//! - a world the lore says was destroyed is drawn so ([`Lore::ruin`]);
//! - dwarf planets, a comet, stations and wrecks now and then ([`extras`]):
//!   stations and wrecks bear their world's name ("Kuat Shipyards") and
//!   leave its moons' numbers alone;
//! - the game data follows ([`gamedata`]).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::extras;
use crate::gamedata::{self, SystemData};
use crate::names;
use crate::presets::PlanetKind;
use crate::random::{self, FROST_LINE};
use crate::rng::{derive_seed, Rng};
use crate::ruin::Ruin;
use crate::sun::{StarKind, SunParams};
use crate::system::{BeltEntry, Body, MoonEntry, SystemConfig, UNITS_PER_HEIGHT};

/// The most planets a system gets for a known orbit slot.
const MAX_SLOT: u32 = 12;
/// The most moons drawn around the main world (more would not fit).
const MAX_HOME_MOONS: u32 = 6;
/// Names come from their own random stream: naming never changes the rest.
const NAMES_SALT: u64 = 0x4e61_6d65;
/// The chance that neighboring planets without moons form a numbered family.
const FAMILY_CHANCE: f32 = 0.12;
/// Survey designations come from a stream of their own ([`designate`]).
const SURVEY_SALT: u64 = 0x5375_7276;
/// When only famous moons are left and they still run off the picture,
/// they shrink by this much, at most this many times.
const FAMOUS_SHRINK: f32 = 0.8;
const FAMOUS_SHRINK_STEPS: usize = 5;

/// A famous moon of a system's main world. It takes its place among the
/// planet's other moons, and is never the one left out of the picture.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct FamousMoon {
    /// The system, as in the official appendix.
    pub system: &'static str,
    /// The moon's own name, or its planet's name and number (Yavin 4).
    pub name: &'static str,
    /// Its number from the planet outward, when it is named by number.
    pub number: Option<usize>,
    pub kind: PlanetKind,
}

/// Famous moons, as in the films, series and reference books.
pub const FAMOUS_MOONS: &[FamousMoon] = {
    use PlanetKind::*;
    const fn moon(system: &'static str, name: &'static str, kind: PlanetKind) -> FamousMoon {
        FamousMoon { system, name, number: None, kind }
    }
    &[
        // The fourth of Yavin's 26 moons.
        FamousMoon { system: "Yavin", name: "Yavin 4", number: Some(4), kind: Jungle },
        // The Smugglers' Moon, a city of towers.
        moon("Nal Hutta", "Nar Shaddaa", WorldCity),
        // Endor is a gas giant with nine moons; the largest is the forest moon.
        moon("Endor", "Forest Moon of Endor", ForestMoon),
        moon("Endor", "Kef Bir", Ocean),
        moon("Naboo", "Ohma-D'un", Ocean),
        moon("Naboo", "Rori", Swamp),
        // The cold desert moon of the planet NaJedha.
        moon("Jedha", "Jedha", Tundra),
        // The Iktotchi homeworld, a rocky desert moon of Iktotchon scoured by
        // windstorms.
        moon("Iktotch", "Iktotch", Desert),
    ]
};

/// Systems whose main planet does not bear the system's name, because the
/// famous world is its moon (Jedha orbits NaJedha).
const MAIN_PLANETS: &[(&str, &str)] = &[("Jedha", "NaJedha"), ("Iktotch", "Iktotchon")];

/// The famous moons of `system`'s main world, in order.
pub fn famous_moons(system: &str) -> Vec<FamousMoon> {
    let system = system.trim();
    FAMOUS_MOONS.iter().filter(|f| f.system.eq_ignore_ascii_case(system)).copied().collect()
}

/// The name of `system`'s main planet: the system's own name, unless its
/// famous world is a moon.
pub fn main_planet(system: &str) -> &str {
    MAIN_PLANETS
        .iter()
        .find(|(s, _)| s.eq_ignore_ascii_case(system.trim()))
        .map_or(system, |&(_, planet)| planet)
}

/// Other names to find a system by: its main planet when renamed, and its
/// famous moons (Nar Shaddaa finds Nal Hutta).
pub fn aliases() -> std::collections::BTreeMap<&'static str, Vec<&'static str>> {
    let mut map: std::collections::BTreeMap<&'static str, Vec<&'static str>> = Default::default();
    let all = MAIN_PLANETS.iter().copied().chain(FAMOUS_MOONS.iter().map(|f| (f.system, f.name)));
    for (system, name) in all {
        if !name.eq_ignore_ascii_case(system) {
            map.entry(system).or_default().push(name);
        }
    }
    map
}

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
    /// What the films, series, books and sourcebooks say of the main world.
    pub lore: Option<Lore>,
}

/// What the lore says of a world: each value set replaces the generated one.
/// Values are the game data's keys (see [`gamedata::BodyData`]); the
/// population is an order of magnitude (see [`gamedata::MAX_POPULATION`]).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Lore {
    pub population: Option<u8>,
    pub species: Option<String>,
    pub government: Option<String>,
    pub spaceport: Option<String>,
    pub climate: Option<String>,
    pub terrain: Option<Vec<String>>,
    pub atmosphere: Option<String>,
    pub resources: Option<Vec<String>>,
    pub features: Option<Vec<String>>,
    /// The system's controlling power and Imperial presence.
    pub faction: Option<String>,
    pub imperial: Option<u8>,
    /// How far the world has been destroyed (Alderaan, Jedha).
    pub ruin: Option<Ruin>,
    /// The lore of the main world's moons, by name (Nar Shaddaa, Yavin 4).
    pub moons: std::collections::BTreeMap<String, Lore>,
}

impl Lore {
    /// The kind of world its climate and terrain describe, for a main world
    /// whose kind is not known otherwise: the first terrain (the main one
    /// comes first) that suits the climate, else the climate's usual world.
    /// A tropical world is never drawn as lava. `None` when the lore says
    /// neither.
    pub fn look(&self) -> Option<PlanetKind> {
        let climate = self.climate.as_deref();
        let terrain = self.terrain.as_deref().unwrap_or_default();
        let thin = matches!(self.atmosphere.as_deref(), Some("thin" | "none"));
        // Oceans make a water world only when nothing but water and islands
        // is listed; elsewhere they are a terran world's seas.
        let water = terrain.first().is_some_and(|t| t == "oceans")
            && terrain.iter().all(|t| matches!(t.as_str(), "oceans" | "seas" | "islands" | "reefs" | "shallows"));
        // Cities cover the whole world only when nothing else is listed;
        // elsewhere the land around them sets the look.
        let city = terrain.iter().all(|t| t == "cityscape" || t == "industrial_zones");
        terrain
            .iter()
            .filter(|t| city || *t != "cityscape")
            .filter_map(|t| terrain_kind(t, thin, water))
            .find(|&k| climate.is_none_or(|c| suits_climate(k, c)))
            .or_else(|| climate.and_then(climate_kind))
    }
}

/// The kind of world a lore terrain stands for; `None` for terrains found on
/// many kinds (lakes, rivers, seas, rocky wastes).
fn terrain_kind(terrain: &str, thin: bool, water: bool) -> Option<PlanetKind> {
    use PlanetKind::*;
    Some(match terrain {
        "cityscape" => City,
        "industrial_zones" => Industrial,
        "gas" => GasGiant,
        "lava_seas" => Lava,
        "lava_rivers" | "volcanoes" | "ash_plains" => Volcanic,
        "crystal_fields" => Crystal,
        "fungal_forests" => Fungal,
        "salt_flats" => Salt,
        "glaciers" | "ice_fields" => Ice,
        "snowfields" | "tundra" => Tundra,
        "swamps" => Swamp,
        "jungles" => Jungle,
        "dunes" => Dune,
        // Sand under breathable air; a dusty red world under thin air.
        "deserts" => {
            if thin {
                Desert
            } else {
                Dune
            }
        }
        "canyons" | "mesas" => Canyon,
        "islands" | "shallows" | "reefs" => Archipelago,
        "oceans" if water => Ocean,
        "grasslands" => Savanna,
        "plains" => Terran,
        "forests" => Forest,
        "mountains" | "valleys" => Mountain,
        "craters" => Barren,
        _ => return None,
    })
}

/// Whether a kind of world can have this lore climate.
fn suits_climate(kind: PlanetKind, climate: &str) -> bool {
    use PlanetKind::*;
    match climate {
        "temperate" => matches!(
            kind,
            Terran | Forest | Mountain | Ocean | Archipelago | Storm | Savanna | Jungle | Swamp | Fungal | City | Industrial | Canyon | Oasis | Salt | Crystal | Dark | Dune | Desert
        ),
        "tropical" => matches!(
            kind,
            Terran | Forest | Mountain | Ocean | Archipelago | Storm | Savanna | Jungle | Swamp | Fungal | City | Industrial | Canyon | Oasis | Dune | Desert
        ),
        "arid" => matches!(kind, Desert | Dune | Canyon | Salt | Oasis | Savanna | Mountain | Barren | City | Industrial | Crystal | Dark),
        "hot" => matches!(
            kind,
            Desert | Dune | Canyon | Salt | Oasis | Savanna | Jungle | Swamp | Fungal | Volcanic | Toxic | Barren | City | Industrial | Mountain | Terran
        ),
        "cold" => matches!(
            kind,
            Tundra | Ice | Mountain | Forest | Crystal | Barren | Dark | City | Industrial | Terran | Ocean | Storm | Salt | Desert | Canyon
        ),
        "frozen" => matches!(kind, Ice | Tundra | Crystal | Mountain | Barren | Moon | Dark),
        "scorching" => matches!(kind, Volcanic | Lava | Desert | Dune | Canyon | Salt | Barren | Toxic),
        "stormy" => matches!(
            kind,
            Storm | Ocean | Archipelago | Dark | Terran | Forest | Jungle | Swamp | Mountain | Toxic | Industrial | Tundra | Ice
        ),
        "toxic" => matches!(kind, Toxic | Volcanic | Lava | Swamp | Industrial | Barren | Dark | Desert | Fungal),
        "airless" => matches!(kind, Barren | Moon | Ice | Crystal | Desert | Dark | Salt | Volcanic),
        "gas_giant" => kind.is_giant(),
        _ => true,
    }
}

/// The usual world of a lore climate, when no terrain says better.
fn climate_kind(climate: &str) -> Option<PlanetKind> {
    use PlanetKind::*;
    Some(match climate {
        "temperate" => Terran,
        "tropical" => Jungle,
        "arid" | "hot" => Dune,
        "cold" => Tundra,
        "frozen" => Ice,
        "scorching" => Volcanic,
        "stormy" => Storm,
        "toxic" => Toxic,
        "airless" => Barren,
        "gas_giant" => GasGiant,
        _ => return None,
    })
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
        ("Kijimi", Tundra),
        ("Rhen Var", Ice),
        ("Orto Plutonia", Ice),
        ("Yavin", GasGiant),
        // Endor is the gas giant; the forest world is its moon.
        ("Endor", GasGiant),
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

/// The kind of a world known by name: the lore table, else a famous kind
/// (the table first: the "Endor" kind is the forest moon, Endor a giant).
pub fn lore_kind(name: &str) -> Option<PlanetKind> {
    let name = name.trim();
    LORE_KINDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, k)| k).or_else(|| {
        PlanetKind::ALL.iter().copied().find(|k| k.famous().is_some_and(|f| f.eq_ignore_ascii_case(name)))
    })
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
    random::balanced_orbits(&mut cfg.orbit);
    cfg.sun = random::star(&mut rng);
    // The main world's kind: set by the lore, else known by name, else what
    // its lore climate and terrain describe, else drawn with the others.
    let home_kind = canon.kind.or_else(|| lore_kind(&name)).or_else(|| canon.lore.as_ref().and_then(Lore::look));
    // Now and then a star out of the ordinary; never around a famous world,
    // two suns, or a main world known to be habitable (a giant still warms
    // one, far out).
    let exotic = random::exotic_star(seed, canon.region == "deep").filter(|&k| {
        canon.lore.is_none() && canon.suns.unwrap_or(1) < 2 && (k == StarKind::Giant || !home_kind.is_some_and(PlanetKind::is_habitable))
    });
    if let Some(kind) = exotic {
        random::shape_star(&mut Rng::new(derive_seed(seed, random::EXOTIC_SHAPE)), &mut cfg.sun, kind);
    }
    let luminosity = cfg.sun.luminosity;
    random::backdrop(&mut rng, &mut cfg.background);

    let slot = canon.slot.filter(|s| (1..=MAX_SLOT).contains(s)).map(|s| s as usize);
    let planets = rng.range_usize(4, 8).max(slot.unwrap_or(0));
    let main_belt = rng.chance(0.65);
    let outer_belt = rng.chance(0.25);
    // About one system in seven is nearly empty: never a famous one (the lore
    // often names its other worlds), nor one whose main world's known orbit
    // lies farther out.
    let empty = random::sparse(seed).filter(|&(n, _)| canon.lore.is_none() && slot.is_none_or(|s| s <= n));
    let (planets, main_belt, outer_belt) = empty.map_or((planets, main_belt, outer_belt), |(n, outer)| (n, false, outer));
    let slots = planets + main_belt as usize + outer_belt as usize;
    // A nearly empty system keeps its orbits where they fall (see random_system).
    let distances = if empty.is_some() {
        random::sparse_distances(&mut rng, slots, luminosity)
    } else {
        let mut d = random::orbit_distances(&mut rng, slots, luminosity);
        random::settle_temperate_orbit(&mut rng, &mut d, luminosity);
        d
    };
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
    // One city world per system at most, the main world's if it is one.
    let mut city = home_kind.is_some_and(random::is_city);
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
                _ => random::pick_planet_kind(&mut rng, kelvin, &mut city),
            };
            let mut p = random::random_planet(&mut rng, kind, kelvin);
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
        p.name = main_planet(&name).to_string();
        let lore = canon.lore.as_ref();
        if let Some(r) = lore.and_then(|l| l.ruin) {
            p.look.ruin = r;
        }
        let (kind, radius) = (p.look.kind, p.radius);
        if let Some(n) = canon.moons {
            p.moons = (0..n.min(MAX_HOME_MOONS)).map(|_| random::random_moon(&mut rng, kind, radius, temps[i])).collect();
        }
        // Famous moons take their place among the others, anywhere but a
        // numbered one (Yavin 4 has at most three moons before it). They are
        // settled, and named now.
        let famous = famous_moons(&name);
        while p.moons.len() < famous.len() {
            p.moons.push(random::random_moon(&mut rng, kind, radius, temps[i]));
        }
        let mut free: Vec<usize> = (0..p.moons.len()).collect();
        for f in &famous {
            let fits: Vec<usize> = free.iter().copied().filter(|&k| f.number.is_none_or(|n| k < n)).collect();
            let k = *rng.pick(if fits.is_empty() { &free } else { &fits });
            free.retain(|&x| x != k);
            let mut moon = random::moon_of_kind(&mut rng, f.kind, kind.is_giant(), radius, temps[i]);
            if moon.look.lights.coverage <= 0.0
                && let Some((_, coverage)) = random::lights_rule(f.kind)
            {
                moon.look.lights = random::settle(&mut rng, f.kind, coverage);
            }
            moon.name = f.name.to_string();
            if let Some(r) = lore.and_then(|l| l.moons.get(f.name)?.ruin) {
                moon.look.ruin = r;
            }
            p.moons[k] = moon;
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
    // Dwarf planets, a comet, stations and wrecks, now and then; what the
    // lore puts in orbit of the main world always.
    let home = if empty.is_some() {
        home
    } else {
        let lore = canon.lore.as_ref();
        let has = |key: &str| lore.and_then(|l| l.features.as_ref()).is_some_and(|f| f.iter().any(|x| x == key));
        let known = extras::Known {
            shipyard: has("shipyard"),
            wreck: has("wreck_field") || lore.and_then(|l| l.ruin) == Some(Ruin::Scarred),
        };
        extras::add(&mut cfg, seed, home, known)
    };
    let mut cfg = fit_keeping_famous(cfg, home);
    name_bodies(seed, &mut cfg, home);
    cfg
}

/// Fits the system to the picture. Fitting drops the moons that would run
/// off it, the outermost first: when a famous moon would go, the nearest
/// ordinary moon before it goes instead; when only famous moons are left
/// before it, they shrink.
fn fit_keeping_famous(mut cfg: SystemConfig, home: Option<usize>) -> SystemConfig {
    let names: Vec<&str> = famous_moons(&cfg.name).iter().map(|f| f.name).collect();
    let famous = |m: &MoonEntry| names.contains(&m.name.as_str());
    let mut shrinks = FAMOUS_SHRINK_STEPS;
    loop {
        let mut fitted = cfg.clone();
        random::fit_system(&mut fitted);
        let Some(h) = home.filter(|_| !names.is_empty()) else { return fitted };
        let (Body::Planet(all), Body::Planet(kept)) = (&mut cfg.bodies[h], &fitted.bodies[h]) else {
            return fitted;
        };
        let shown = kept.moons.len();
        let Some(lost) = all.moons.iter().skip(shown).position(famous).map(|k| k + shown) else {
            return fitted;
        };
        if let Some(r) = (0..lost).rev().find(|&j| !famous(&all.moons[j])) {
            all.moons.remove(r);
        } else if shrinks > 0 {
            shrinks -= 1;
            all.moons.iter_mut().filter(|m| famous(m)).for_each(|m| m.radius *= FAMOUS_SHRINK);
        } else {
            return fitted;
        }
    }
}

/// Names the planets but the main world (already named), and every moon
/// (see the module docs). Belts keep the system's name.
fn name_bodies(seed: u64, cfg: &mut SystemConfig, home: Option<usize>) {
    let mut rng = Rng::new(derive_seed(seed, NAMES_SALT));
    let famous = famous_moons(&cfg.name);
    let mut used = HashSet::from([cfg.name.to_lowercase(), main_planet(&cfg.name).to_lowercase()]);
    used.extend(famous.iter().map(|f| f.name.to_lowercase()));
    // Planets first, then the dwarf planets and comets: the extras never
    // change the planets' names.
    let special = |i: usize| matches!(&cfg.bodies[i], Body::Planet(p) if p.look.kind.is_special());
    let planets: Vec<usize> = (0..cfg.bodies.len())
        .filter(|&i| Some(i) != home && matches!(cfg.bodies[i], Body::Planet(_)) && !special(i))
        .collect();
    let extras: Vec<usize> = (0..cfg.bodies.len()).filter(|&i| special(i)).collect();
    let moonless = |i: usize| matches!(&cfg.bodies[i], Body::Planet(p) if p.moons.is_empty());
    // Neighbors: nothing but dwarf planets or comets between them.
    let neighbors = |a: usize, b: usize| a < b && (a + 1..b).all(special);

    // A numbered family: two or three neighboring orbits.
    let mut family: Vec<usize> = Vec::new();
    if rng.chance(FAMILY_CHANCE) {
        let starts: Vec<usize> = (0..planets.len().saturating_sub(1))
            .filter(|&k| neighbors(planets[k], planets[k + 1]) && moonless(planets[k]) && moonless(planets[k + 1]))
            .collect();
        if !starts.is_empty() {
            let k = *rng.pick(&starts);
            family = vec![planets[k], planets[k + 1]];
            if let Some(&third) = planets.get(k + 2)
                && neighbors(planets[k + 1], third)
                && moonless(third)
                && rng.chance(0.5)
            {
                family.push(third);
            }
        }
    }
    let base = (!family.is_empty()).then(|| fresh_name(&mut rng, &mut used));
    for &i in planets.iter().chain(&extras) {
        let name = match family.iter().position(|&f| f == i) {
            Some(k) => format!("{}-{}", base.as_deref().expect("a family has a name"), k + 1),
            None => fresh_name(&mut rng, &mut used),
        };
        if let Body::Planet(p) = &mut cfg.bodies[i] {
            p.name = name;
        }
    }
    designate(seed, cfg, home, &family);
    // Moons are numbered from their planet outward. Giants have many small
    // moons too small to draw, so the numbers of the drawn ones skip some.
    // The main world's famous moons keep their names and take their place
    // in the count; the moons before a numbered one stay below its number.
    // Stations, shipyards and wrecks bear their world's name, out of the count.
    for (i, body) in cfg.bodies.iter_mut().enumerate() {
        if let Body::Planet(p) = body {
            let giant = p.look.kind.is_giant();
            let natural: Vec<usize> = (0..p.moons.len()).filter(|&j| !p.moons[j].look.kind.is_artificial()).collect();
            let fixed: Vec<Option<&FamousMoon>> = natural
                .iter()
                .map(|&j| if Some(i) == home { famous.iter().find(|f| f.name == p.moons[j].name) } else { None })
                .collect();
            let mut number = 0;
            for (q, &j) in natural.iter().enumerate() {
                number = match fixed[q] {
                    Some(FamousMoon { number: Some(n), .. }) => *n,
                    _ => {
                        let step = if giant { rng.range_usize(1, 3) } else { 1 };
                        let room = fixed[q + 1..]
                            .iter()
                            .enumerate()
                            .find_map(|(d, f)| f.and_then(|f| f.number).map(|n| n.saturating_sub(d + 1)));
                        (number + step).min(room.unwrap_or(usize::MAX)).max(number + 1)
                    }
                };
                if fixed[q].is_none() {
                    p.moons[j].name = format!("{} {number}", p.name);
                }
            }
            for m in p.moons.iter_mut().filter(|m| m.look.kind.is_artificial()) {
                m.name = extras::orbiter_name(&p.name, m.look.kind);
            }
        }
    }
}

/// Survey designations: a lifeless body without moons of its own that nobody
/// bothered to name keeps the entry of the survey that charted it. Half the
/// systems were charted by one survey listing its bodies by orbit
/// ("OHS1782-03", the third orbit); elsewhere each has a code of its own
/// ("AX-456"), as comets always do. Most often a comet, then a dwarf planet,
/// now and then a planet; never the main world or a numbered family. From a
/// stream of its own: the other names stay as they were.
fn designate(seed: u64, cfg: &mut SystemConfig, home: Option<usize>, family: &[usize]) {
    let mut rng = Rng::new(derive_seed(seed, SURVEY_SALT));
    let entry = rng.chance(0.5).then(|| names::survey_entry(&mut rng));
    for i in 0..cfg.bodies.len() {
        let Body::Planet(p) = &mut cfg.bodies[i] else { continue };
        let kind = p.look.kind;
        // Rolled for every planet, so each keeps its roll when others change.
        let roll = rng.chance(match kind {
            PlanetKind::Comet => 0.4,
            PlanetKind::Dwarf => 0.25,
            _ => 0.05,
        });
        let lifeless = !kind.is_habitable() && !kind.is_artificial() && p.look.lights.coverage <= 0.0;
        let moonless = p.moons.iter().all(|m| m.look.kind.is_artificial());
        if !roll || !lifeless || !moonless || Some(i) == home || family.contains(&i) {
            continue;
        }
        p.name = match &entry {
            Some(e) if kind != PlanetKind::Comet => format!("{e}-{:02}", i + 1),
            _ => names::designation(&mut rng),
        };
    }
}

/// A world name not used yet in the system.
fn fresh_name(rng: &mut Rng, used: &mut HashSet<String>) -> String {
    loop {
        let name = names::world_name(rng);
        if used.insert(name.to_lowercase()) {
            return name;
        }
    }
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

    /// The planets, not the dwarf planets and comets ([`extras`]).
    fn planets(cfg: &SystemConfig) -> Vec<&crate::system::PlanetEntry> {
        cfg.bodies
            .iter()
            .filter_map(|b| match b {
                Body::Planet(p) if !p.look.kind.is_special() => Some(p),
                _ => None,
            })
            .collect()
    }

    /// A planet's moons, not its stations and wrecks.
    fn natural(p: &crate::system::PlanetEntry) -> impl Iterator<Item = &MoonEntry> {
        p.moons.iter().filter(|m| !m.look.kind.is_artificial())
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
    fn the_lore_climate_and_terrain_choose_the_look() {
        use PlanetKind::*;
        let lore = |climate: Option<&str>, terrain: &[&str], atmosphere: Option<&str>| Lore {
            climate: climate.map(Into::into),
            terrain: (!terrain.is_empty()).then(|| terrain.iter().map(|t| t.to_string()).collect()),
            atmosphere: atmosphere.map(Into::into),
            ..Lore::default()
        };
        // Iego: a tropical world of canyons is never lava.
        let iego = lore(Some("tropical"), &["canyons", "deserts", "rocky_wastes"], None);
        assert_eq!(iego.look(), Some(Canyon));
        assert_eq!(lore(Some("frozen"), &[], None).look(), Some(Ice));
        assert_eq!(lore(Some("temperate"), &["plains", "cityscape"], None).look(), Some(Terran));
        assert_eq!(lore(Some("temperate"), &["cityscape"], None).look(), Some(City));
        assert_eq!(lore(None, &["cityscape", "industrial_zones"], None).look(), Some(City));
        assert_eq!(lore(Some("temperate"), &["cityscape", "mountains", "oceans"], None).look(), Some(Mountain));
        assert_eq!(lore(Some("temperate"), &["oceans", "islands"], None).look(), Some(Ocean));
        assert_eq!(lore(Some("temperate"), &["oceans", "plains", "forests"], None).look(), Some(Terran));
        assert_eq!(lore(Some("arid"), &["deserts"], Some("thin")).look(), Some(Desert));
        assert_eq!(lore(Some("arid"), &["deserts"], None).look(), Some(Dune));
        // A terrain the climate rules out gives way to the next one.
        assert_eq!(lore(Some("temperate"), &["volcanoes", "forests"], None).look(), Some(Forest));
        assert_eq!(lore(Some("tropical"), &["lava_rivers"], None).look(), Some(Jungle));
        assert_eq!(lore(Some("gas_giant"), &[], None).look(), Some(GasGiant));
        assert_eq!(lore(None, &["swamps"], None).look(), Some(Swamp));
        assert_eq!(lore(None, &["rocky_wastes"], None).look(), None);
        assert_eq!(Lore::default().look(), None);

        // A world not known by name takes the look its lore describes,
        // whatever the seed, with or without a known orbit.
        let c = Canon { lore: Some(iego), ..canon("Iego") };
        for seed in 0..40 {
            assert_eq!(home(&system_config(seed, &c), "Iego").look.kind, Canyon, "seed {seed}");
        }
        let c = Canon { slot: Some(1), ..c };
        for seed in 0..40 {
            assert_eq!(home(&system_config(seed, &c), "Iego").look.kind, Canyon, "seed {seed}");
        }
        // The lore's own kind and the names table still come first.
        let c = Canon { kind: Some(Mountain), ..c };
        assert_eq!(home(&system_config(3, &c), "Iego").look.kind, Mountain);
        let hoth = Canon { lore: Some(lore(Some("tropical"), &[], None)), ..canon("Hoth") };
        assert_eq!(home(&system_config(3, &hoth), "Hoth").look.kind, Snowball);
    }

    #[test]
    fn about_one_system_in_seven_is_nearly_empty() {
        let n = 2000;
        let mut empty = 0;
        for seed in 0..n {
            let cfg = system_config(seed, &canon("Ord Mantell"));
            let bodies = cfg.bodies.len();
            if bodies <= 2 {
                empty += 1;
                // Still a world bearing the system's name.
                home(&cfg, "Ord Mantell");
            } else {
                assert!(bodies >= 4, "seed {seed}: {bodies} bodies");
            }
        }
        let share = empty as f32 / n as f32;
        assert!((0.11..0.18).contains(&share), "{share}");
        // Famous systems keep their crowd.
        let lore = Canon { lore: Some(Lore::default()), ..canon("Tatooine") };
        assert!((0..300).all(|seed| system_config(seed, &lore).bodies.len() >= 4));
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
            assert_eq!(natural(list[5]).count(), 3);
            let comp = cfg.companion.as_ref().expect("a second sun");
            assert!(comp.radius < cfg.sun.radius);
            assert!(comp.y.unwrap() > 0.0 && comp.y.unwrap() < UNITS_PER_HEIGHT / 2.0);
        }
        assert!(system_config(1, &canon("Tatooine")).companion.is_none());
    }

    #[test]
    fn planets_have_names_of_their_own_and_moons_their_planets() {
        let mut families = 0;
        for seed in 1..200 {
            let cfg = system_config(seed, &Canon { moons: Some(2), ..canon("Tatooine") });
            let list = planets(&cfg);
            let names: HashSet<&str> = list.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names.len(), list.len(), "seed {seed}: two planets share a name");
            for p in &list {
                assert!(!p.name.is_empty());
                // Only the main world bears the system's name; no "Tatooine II".
                assert!(p.name == "Tatooine" || !p.name.starts_with("Tatooine"), "seed {seed}: {}", p.name);
                let mut last = 0;
                for (j, m) in natural(p).enumerate() {
                    let number: usize = m
                        .name
                        .strip_prefix(&format!("{} ", p.name))
                        .and_then(|n| n.parse().ok())
                        .unwrap_or_else(|| panic!("seed {seed}: moon {} of {}", m.name, p.name));
                    assert!(number > last, "seed {seed}: {} after number {last}", m.name);
                    if !p.look.kind.is_giant() {
                        assert_eq!(number, j + 1, "seed {seed}: {}", m.name);
                    }
                    last = number;
                }
                if p.name.ends_with("-1") {
                    families += 1;
                    let base = p.name.trim_end_matches("-1");
                    assert!(names.contains(format!("{base}-2").as_str()), "seed {seed}: a family of one");
                }
            }
        }
        assert!((5..60).contains(&families), "{families} numbered families in 199 systems");
        // Naming draws from its own stream: the rest of the system is unchanged.
        let a = system_config(9, &canon("Tatooine"));
        assert_eq!(home(&a, "Tatooine").look, home(&system_config(9, &canon("Tatooine")), "Tatooine").look);
    }

    #[test]
    fn a_few_lifeless_bodies_keep_a_survey_designation() {
        // Names and families ("Vandor-1") have lower-case letters, codes none.
        let coded = |name: &str| name.chars().any(|c| c.is_ascii_digit()) && !name.chars().any(|c| c.is_lowercase());
        let (mut systems, mut bodies, mut comets) = (0, 0, 0);
        for seed in 1..400 {
            let cfg = system_config(seed, &canon("Tatooine"));
            let mut any = false;
            for b in &cfg.bodies {
                let Body::Planet(p) = b else { continue };
                if !coded(&p.name) {
                    continue;
                }
                any = true;
                bodies += 1;
                comets += usize::from(p.look.kind == PlanetKind::Comet);
                assert!(!p.look.kind.is_habitable() && p.look.lights.coverage <= 0.0, "seed {seed}: {} is settled", p.name);
                assert_eq!(natural(p).count(), 0, "seed {seed}: {} has moons", p.name);
                // What orbits it bears its code.
                for m in &p.moons {
                    assert!(m.name.starts_with(&p.name), "seed {seed}: {} around {}", m.name, p.name);
                }
            }
            systems += usize::from(any);
        }
        // Sparingly: a system in five or so, and comets among them.
        assert!((30..160).contains(&systems), "{systems} systems of 399 with designations ({bodies} bodies)");
        assert!(comets > 0, "no comet designated");
    }

    #[test]
    fn yavin_4_is_the_jungle_fourth_moon_of_yavin() {
        let mut positions = HashSet::new();
        for seed in 1..40 {
            let cfg = system_config(seed, &canon("Yavin"));
            let yavin = home(&cfg, "Yavin");
            assert_eq!(yavin.look.kind, PlanetKind::GasGiant);
            let at = yavin.moons.iter().position(|m| m.name == "Yavin 4").expect("Yavin 4 is drawn");
            assert_eq!(yavin.moons[at].look.kind, PlanetKind::Jungle);
            let numbers: Vec<usize> = natural(yavin).map(|m| m.name.trim_start_matches("Yavin ").parse().unwrap()).collect();
            assert!(numbers.windows(2).all(|w| w[0] < w[1]), "seed {seed}: {numbers:?}");
            positions.insert(at);
        }
        assert!(positions.len() > 1, "Yavin 4 always at the same place: {positions:?}");
    }

    #[test]
    fn famous_moons_take_their_place_among_the_others() {
        let cases: [(&str, &str, &[(&str, PlanetKind)]); 5] = [
            ("Nal Hutta", "Nal Hutta", &[("Nar Shaddaa", PlanetKind::WorldCity)]),
            ("Endor", "Endor", &[("Forest Moon of Endor", PlanetKind::ForestMoon), ("Kef Bir", PlanetKind::Ocean)]),
            ("Naboo", "Naboo", &[("Ohma-D'un", PlanetKind::Ocean), ("Rori", PlanetKind::Swamp)]),
            ("Jedha", "NaJedha", &[("Jedha", PlanetKind::Tundra)]),
            ("Iktotch", "Iktotchon", &[("Iktotch", PlanetKind::Desert)]),
        ];
        for (system, planet, moons) in cases {
            for seed in 1..60 {
                // SWGalacticMap gives Endor nine moons: still the famous ones first.
                let c = Canon { moons: (system == "Endor").then_some(9), ..canon(system) };
                let cfg = system_config(seed, &c);
                let main = home(&cfg, planet);
                for (name, kind) in moons {
                    let m = main.moons.iter().find(|m| m.name == *name);
                    let m = m.unwrap_or_else(|| panic!("{system} seed {seed}: {name} left out"));
                    assert_eq!(m.look.kind, *kind, "{system} seed {seed}");
                }
                // The others are still numbered outward.
                let numbers: Vec<usize> = main.moons.iter().filter_map(|m| m.name.strip_prefix(&format!("{planet} "))?.parse().ok()).collect();
                assert!(numbers.windows(2).all(|w| w[0] < w[1]), "{system} seed {seed}: {numbers:?}");
                cfg.validate().unwrap();
            }
        }
        assert_eq!(home(&system_config(1, &canon("Endor")), "Endor").look.kind, PlanetKind::GasGiant);
        // No planet of Jedha bears the system's name: the moon does.
        assert!(planets(&system_config(1, &canon("Jedha"))).iter().all(|p| p.name != "Jedha"));
        let aliases = aliases();
        assert_eq!(aliases["Nal Hutta"], ["Nar Shaddaa"]);
        assert_eq!(aliases["Jedha"], ["NaJedha"]);
        assert_eq!(aliases["Iktotch"], ["Iktotchon"]);
        assert!(!aliases.contains_key("Tatooine"));
    }

    /// `cargo test --lib naming_sample -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn naming_sample() {
        let systems = [(1, "Tatooine"), (2, "Yavin"), (3, "Coruscant"), (4, "Bespin"), (5, "Lothal"), (6, "Duro")];
        let famous = [(7, "Nal Hutta"), (8, "Endor"), (9, "Naboo"), (10, "Jedha")];
        for (seed, name) in systems.into_iter().chain(famous) {
            let cfg = system_config(seed, &canon(name));
            let line: Vec<String> = cfg
                .bodies
                .iter()
                .map(|b| match b {
                    Body::Planet(p) if p.moons.is_empty() => p.name.clone(),
                    Body::Planet(p) => {
                        let moons: Vec<&str> = p.moons.iter().map(|m| m.name.as_str()).collect();
                        format!("{} ({})", p.name, moons.join(", "))
                    }
                    Body::Belt(b) => format!("[{}]", b.name),
                })
                .collect();
            println!("{name}: {}", line.join(" | "));
        }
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
