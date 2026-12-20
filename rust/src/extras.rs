//! Bodies a system gets now and then besides its planets, belts and moons:
//! dwarf planets far out, a comet, and in orbit around its worlds stations,
//! shipyards and wrecks.
//!
//! Rolled from a seed of their own, once the rest of the system is drawn: a
//! system keeps its star, planets, belts and moons whether or not it gets
//! any. Nearly empty systems get none.
//!
//! - Dwarf planets: 30 % of systems, past the outermost orbit (a quarter of
//!   them two).
//! - A comet: 15 % of systems, in a wide gap between two orbits of the inner
//!   and middle system.
//! - Neither joins a crowded system: ten bodies along the line at most.
//! - A station around a settled world (city lights, or the main world) with
//!   room below it (one moon at most): 30 % each, 50 % for city and
//!   industrial worlds, where it is a shipyard a third of the time; two at
//!   most per system. A main world known for its shipyards (Kuat, Fondor)
//!   always has one.
//! - A wreck around a world with room: 6 % of systems; always where the lore
//!   tells of a wreck field (Bracca) or a battle that struck the world
//!   (Scarif).
//!
//! Stations and wrecks orbit closest to their world, before its moons, and
//! bear its name ([`orbiter_name`]); dwarf planets and comets are named like
//! planets. When the lore puts one around a world whose moons fill the
//! picture, its outermost moons give way.

use crate::presets::PlanetKind;
use crate::random;
use crate::rng::{derive_seed, Rng};
use crate::system::{Body, MoonEntry, PlanetEntry, Side, SystemConfig};

const SALT: u64 = 0xe7_7a5e;

/// No dwarf planet nor comet joins a system that has this many bodies along
/// its line (planets and belts).
const MAX_BODIES: usize = 10;

/// What the lore says the main world has in orbit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Known {
    pub shipyard: bool,
    pub wreck: bool,
}

/// The name of a station, shipyard or wreck around the planet `planet`
/// ("Kuat Shipyards"); the module translates the suffix.
pub fn orbiter_name(planet: &str, kind: PlanetKind) -> String {
    let what = match kind {
        PlanetKind::Shipyard => "Shipyards",
        PlanetKind::Wreck => "Wreck",
        _ => "Station",
    };
    format!("{planet} {what}")
}

/// Adds the extras to `cfg`, before it is fitted to the picture. `home`: the
/// main world's index. Returns its index once the extras are in.
pub fn add(cfg: &mut SystemConfig, seed: u64, home: Option<usize>, known: Known) -> Option<usize> {
    let mut rng = Rng::new(derive_seed(seed, SALT));
    let luminosity = cfg.sun.luminosity;
    let mut home = home;
    orbiters(&mut rng, cfg, home, known);
    // Crowded systems get no more: ten bodies at most along the line.
    if rng.chance(0.15)
        && cfg.bodies.len() < MAX_BODIES - 1
        && let Some(i) = comet(&mut rng, cfg, luminosity)
        && home.is_some_and(|h| h >= i)
    {
        home = home.map(|h| h + 1);
    }
    if rng.chance(0.3) {
        let count = if rng.chance(0.25) { 2 } else { 1 };
        for _ in 0..count.min(MAX_BODIES.saturating_sub(cfg.bodies.len())) {
            let last = cfg.bodies.iter().filter_map(Body::distance).fold(0.0f32, f32::max);
            if last <= 0.0 {
                break;
            }
            let d = last * rng.range(1.4, 2.4);
            let kelvin = random::equilibrium_temperature(luminosity, d);
            let mut p = small_planet(&mut rng, PlanetKind::Dwarf, kelvin, (10.5, 13.0));
            p.distance = Some((d * 1000.0).round() / 1000.0);
            cfg.bodies.push(Body::Planet(p));
        }
    }
    home
}

/// A moonless body of `kind`, its radius between `size.0` and `size.1`.
fn small_planet(rng: &mut Rng, kind: PlanetKind, kelvin: f32, size: (f32, f32)) -> PlanetEntry {
    let look = random::random_look_with(rng, kind, kelvin);
    PlanetEntry {
        name: String::new(),
        radius: rng.range(size.0, size.1),
        x: None,
        distance: None,
        label: false,
        highlight: false,
        locked: false,
        moons: Vec::new(),
        look,
    }
}

/// A comet between two orbits of the inner two thirds of the system, the
/// widest gap most likely. Returns where it went.
fn comet(rng: &mut Rng, cfg: &mut SystemConfig, luminosity: f32) -> Option<usize> {
    let d: Vec<Option<f32>> = cfg.bodies.iter().map(Body::distance).collect();
    let inner = (d.len() * 2).div_ceil(3).max(1);
    let gaps: Vec<(usize, f32)> = (0..d.len().saturating_sub(1).min(inner))
        .filter_map(|i| match (d[i], d[i + 1]) {
            (Some(a), Some(b)) if b > a * 2.2 => Some((i, (b / a).ln())),
            _ => None,
        })
        .collect();
    if gaps.is_empty() {
        return None;
    }
    let &i = rng.weighted(&gaps);
    let (a, b) = (d[i]?, d[i + 1]?);
    let at = ((a * b).sqrt() * rng.range(0.9, 1.1)).clamp(a * 1.15, b / 1.15);
    let kelvin = random::equilibrium_temperature(luminosity, at);
    let mut p = small_planet(rng, PlanetKind::Comet, kelvin, (11.5, 14.0));
    p.distance = Some((at * 1000.0).round() / 1000.0);
    cfg.bodies.insert(i + 1, Body::Planet(p));
    Some(i + 1)
}

/// Stations, shipyards and wrecks around the worlds (see the module docs).
fn orbiters(rng: &mut Rng, cfg: &mut SystemConfig, home: Option<usize>, known: Known) {
    use PlanetKind::*;
    let worlds: Vec<usize> = (0..cfg.bodies.len())
        .filter(|&i| matches!(&cfg.bodies[i], Body::Planet(p) if p.look.kind.has_surface() && !p.look.ruin.is_destroyed()))
        .collect();
    // A world with room below it: one moon at most (stacks hold about three).
    let room = |cfg: &SystemConfig, i: usize| matches!(&cfg.bodies[i], Body::Planet(p) if p.moons.len() <= 1);
    let roomy: Vec<usize> = worlds.iter().copied().filter(|&i| room(cfg, i)).collect();
    let wreck_at = if known.wreck {
        home
    } else if rng.chance(0.06) && !roomy.is_empty() {
        Some(*rng.pick(&roomy))
    } else {
        None
    };
    let mut built = 0;
    for &i in &worlds {
        let has_room = room(cfg, i);
        let Body::Planet(p) = &mut cfg.bodies[i] else { continue };
        // Drawn for every world, so that each keeps its roll.
        let (roll, which) = (rng.f32(), rng.f32());
        let is_home = Some(i) == home;
        let urban = matches!(p.look.kind.base(), City | Industrial);
        let settled = p.look.lights.coverage > 0.0 || is_home;
        let kind = if is_home && known.shipyard {
            Some(Shipyard)
        } else if built < 2 && settled && has_room && roll < if urban { 0.5 } else { 0.3 } {
            Some(if urban && which < 0.35 { Shipyard } else { Station })
        } else {
            None
        };
        // What the lore puts in orbit comes first: the outermost moons give
        // way to it when the stack runs off the picture.
        if let Some(k) = kind {
            built += 1;
            let m = orbiter(rng, k, &p.name);
            p.moons.insert(0, m);
        }
        if wreck_at == Some(i) {
            let m = orbiter(rng, Wreck, &p.name);
            p.moons.insert(kind.is_some() as usize, m);
        }
    }
}

fn orbiter(rng: &mut Rng, kind: PlanetKind, planet: &str) -> MoonEntry {
    MoonEntry {
        name: orbiter_name(planet, kind),
        radius: rng.range(12.5, 15.0),
        distance: None,
        side: Side::Below,
        label: false,
        look: random::random_look_with(rng, kind, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canon::{system_config, Canon, Lore};

    fn canon(name: &str) -> Canon {
        Canon {
            name: name.into(),
            sector: "Test".into(),
            region: "mid".into(),
            ..Canon::default()
        }
    }

    fn kinds(cfg: &SystemConfig) -> Vec<PlanetKind> {
        cfg.bodies
            .iter()
            .flat_map(|b| match b {
                Body::Planet(p) => std::iter::once(p.look.kind).chain(p.moons.iter().map(|m| m.look.kind)).collect(),
                Body::Belt(_) => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn some_systems_get_extras_at_about_the_given_odds() {
        let n = 600;
        let (mut dwarf, mut comet, mut built, mut wreck) = (0, 0, 0, 0);
        for seed in 0..n {
            let k = kinds(&system_config(seed, &canon(&format!("Sys{seed}"))));
            dwarf += k.contains(&PlanetKind::Dwarf) as usize;
            comet += k.contains(&PlanetKind::Comet) as usize;
            built += k.iter().any(|k| matches!(k, PlanetKind::Station | PlanetKind::Shipyard)) as usize;
            wreck += k.contains(&PlanetKind::Wreck) as usize;
        }
        let share = |c: usize| c as f32 / n as f32;
        // Nearly empty systems (one in seven) get none.
        assert!((0.18..0.34).contains(&share(dwarf)), "dwarf {}", share(dwarf));
        assert!((0.07..0.19).contains(&share(comet)), "comet {}", share(comet));
        assert!((0.2..0.7).contains(&share(built)), "stations {}", share(built));
        assert!((0.02..0.1).contains(&share(wreck)), "wrecks {}", share(wreck));
    }

    #[test]
    fn orbiters_bear_their_world_s_name_and_moons_keep_their_numbers() {
        for seed in 0..300 {
            let cfg = system_config(seed, &canon(&format!("Sys{seed}")));
            for b in &cfg.bodies {
                let Body::Planet(p) = b else { continue };
                let mut number = 0;
                for m in &p.moons {
                    if m.look.kind.is_artificial() {
                        assert_eq!(m.name, orbiter_name(&p.name, m.look.kind));
                    } else {
                        let n: usize = m.name.rsplit(' ').next().unwrap().parse().expect("a numbered moon");
                        assert!(n > number, "{}: {} after {number}", cfg.name, m.name);
                        number = n;
                    }
                }
            }
        }
    }

    #[test]
    fn a_world_known_for_its_shipyards_has_one() {
        let mut c = canon("Kuat");
        c.lore = Some(Lore {
            features: Some(vec!["shipyard".into()]),
            ..Default::default()
        });
        for seed in 0..20 {
            let cfg = system_config(seed, &c);
            let home = cfg.bodies.iter().find_map(|b| match b {
                Body::Planet(p) if p.name == "Kuat" => Some(p),
                _ => None,
            });
            let home = home.expect("Kuat is there");
            assert!(home.moons.iter().any(|m| m.look.kind == PlanetKind::Shipyard && m.name == "Kuat Shipyards"), "seed {seed}");
        }
    }

    #[test]
    fn nearly_empty_systems_stay_empty() {
        for seed in 0..300 {
            let cfg = system_config(seed, &canon(&format!("Sys{seed}")));
            if random::sparse(seed).is_some() {
                assert!(kinds(&cfg).iter().all(|k| !k.is_special()), "seed {seed}");
            }
        }
    }
}
