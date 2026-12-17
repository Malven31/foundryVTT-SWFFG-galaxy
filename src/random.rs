//! Random system generation from a seed.
//!
//! Produces a complete [`SystemConfig`] (which can be dumped to TOML and
//! edited). The recipe:
//!
//! 1. A star type sets the star's color and luminosity.
//! 2. Orbits run from a scorched inner orbit to the cold outskirts, log-spaced
//!    with uneven gaps: some neighbors close, some far apart. Most systems get
//!    an orbit in the temperate zone.
//! 3. Each orbit's equilibrium temperature decides which worlds may form there
//!    (the placement rule, [`PlanetKind::temperature_range`]) and how likely
//!    each one is ([`kind_weight`]): lava worlds hug the star, earthlike
//!    worlds fill the temperate zone, giants and ice lie far out. The main
//!    asteroid belt sits near the frost line; sometimes a debris belt rings
//!    the outskirts.
//! 4. Sizes follow the orbit too ([`planet_radius`]).
//! 5. Moons follow their planet's zone and can be worlds of their own
//!    (Mars-like, earthlike...), sized after their planet.
//! 6. Settled worlds get city lights ([`random_lights`]).
//! 7. Planets shrink if the bodies would crowd the map.
//!
//! Nothing is written on the image: the system, sector and planet names are
//! kept in the config as metadata.

use crate::asteroid::BeltParams;
use crate::color::{Color, Gradient};
use crate::math::{lerp, smoothstep};
use crate::names;
use crate::nebula::NebulaParams;
use crate::planet::{LightsParams, PlanetParams, RingParams};
use crate::presets::{self, PlanetKind};
use crate::rng::Rng;
use crate::system::{BeltEntry, Body, MoonEntry, PlanetEntry, Side, Spacing, SystemConfig};

/// Star colors with their luminosity (Sun = 1), weighted by how common they
/// should be.
const STARS: &[((&str, f32), f32)] = &[
    (("#f6d67a", 1.0), 4.0), // yellow, Sun-like
    (("#f4b25e", 0.5), 3.0), // orange
    (("#ee8a52", 0.2), 1.6), // deep orange
    (("#f7ecd2", 2.5), 1.5), // white
    (("#d2defa", 8.0), 0.6), // blue-white
];

/// Kinds that form on an orbit of their own.
const PLANET_KINDS: [PlanetKind; 12] = [
    PlanetKind::Lava,
    PlanetKind::Toxic,
    PlanetKind::Desert,
    PlanetKind::Terran,
    PlanetKind::Forest,
    PlanetKind::Mountain,
    PlanetKind::Ocean,
    PlanetKind::City,
    PlanetKind::Ice,
    PlanetKind::GasGiant,
    PlanetKind::IceGiant,
    PlanetKind::Barren,
];

/// Where water freezes (K): rock forms inside, ice and giants outside. The
/// main asteroid belt sits here.
const FROST_LINE: f32 = 170.0;

/// Temperatures (K) where earthlike worlds thrive.
const TEMPERATE: (f32, f32) = (255.0, 315.0);

/// Smallest radius (units) of planets and moons, so every body reads at a
/// glance on the full map.
const MIN_RADIUS: f32 = 14.0;
const MIN_MOON_RADIUS: f32 = 8.0;

/// How far below the orbit line a planet's moons may reach (units of arc,
/// moon edge included): the stack stays inside the image.
const MAX_MOON_REACH: f32 = 420.0;

const NEBULA_PALETTES: &[[&str; 3]] = &[
    ["#1d4f63", "#2a6f86", "#3b4f9a"],
    ["#4a2a6a", "#6a3a8a", "#2a3a7a"],
    ["#6a2a2a", "#8a4a2a", "#4a2a5a"],
    ["#1a3a7a", "#2a5aa0", "#4a6ab0"],
    ["#1e5a40", "#2a7a6a", "#1d4f63"],
];

const RING_PALETTES: &[[&str; 3]] = &[
    ["#8a7a62", "#cbb991", "#9c8c70"],
    ["#6e7f86", "#b8c8cc", "#8c9ea4"],
    ["#7a5e4a", "#b89272", "#8a6a52"],
];

const ROCK_COLORS: &[&str] = &["#8f8a84", "#857a70", "#9a948e", "#7a746e"];
const ICY_ROCK_COLORS: &[&str] = &["#8e969e", "#9aa2a8", "#868c94"];

/// City light colors, from sodium orange to white.
const LIGHT_COLORS: &[&str] = &["#ffb45c", "#ffc070", "#ffd49a", "#f4e4c8"];

fn hex(s: &str) -> Color {
    Color::hex(s).expect("valid built-in color")
}

fn gradient3(p: &[&str; 3]) -> Gradient {
    Gradient::from_hex(&[(0.0, p[0]), (0.5, p[1]), (1.0, p[2])])
}

/// Equilibrium temperature (K) of a dark body `distance` AU from a star of
/// `luminosity` (Sun = 1).
pub fn equilibrium_temperature(luminosity: f32, distance: f32) -> f32 {
    278.6 * luminosity.max(1e-4).powf(0.25) / distance.max(1e-4).sqrt()
}

/// How often a kind appears at `kelvin`, wherever the placement rule allows
/// it. Lava worlds take over the hottest orbits, earthlike worlds are favored
/// in the temperate zone, and giants rarely drift into it.
pub fn kind_weight(kind: PlanetKind, kelvin: f32) -> f32 {
    use PlanetKind::*;
    match kind {
        Lava => 2.0 + 4.0 * smoothstep(500.0, 900.0, kelvin),
        Toxic => 1.4,
        Desert => 1.8,
        Terran => 3.2,
        Forest => 2.0,
        Ocean => 1.8,
        Mountain => 1.4,
        City => 0.5,
        Ice => 1.4,
        GasGiant if kelvin > 190.0 => 0.6,
        GasGiant => 3.0,
        IceGiant => 2.6,
        Barren => 1.0,
        Moon => 0.0,
    }
}

/// A complete random system.
pub fn random_system(seed: u64) -> SystemConfig {
    let mut rng = Rng::new(seed);
    let name = names::name(&mut rng);
    let sector = names::name(&mut rng);
    let mut cfg = SystemConfig {
        seed,
        name: name.clone(),
        sector,
        ..SystemConfig::default()
    };
    cfg.orbit.spacing = Spacing::Log;

    let &(color, luminosity) = rng.weighted(STARS);
    cfg.sun.seed = rng.seed();
    cfg.sun.color = hex(color);
    cfg.sun.radius = rng.range(170.0, 240.0);
    cfg.sun.x = -cfg.sun.radius * rng.range(0.0, 0.2);
    cfg.sun.spots = rng.range(0.0, 0.3);

    cfg.background.stars.seed = rng.seed();
    let layers = rng.range_usize(1, 2);
    cfg.background.nebulas = (0..layers).map(|_| random_nebula(&mut rng, 0.02)).collect();

    let planets = rng.range_usize(4, 8);
    let main_belt = rng.chance(0.65);
    let outer_belt = rng.chance(0.25);
    let slots = planets + main_belt as usize + outer_belt as usize;
    let mut distances = orbit_distances(&mut rng, slots, luminosity);
    settle_temperate_orbit(&mut rng, &mut distances, luminosity);
    let temps: Vec<f32> = distances.iter().map(|&d| equilibrium_temperature(luminosity, d)).collect();
    let outer_slot = outer_belt.then_some(slots - 1);
    // The orbit closest to the frost line, never the first or last planet's.
    let main_slot = main_belt.then(|| {
        let last_planet = slots - 1 - outer_belt as usize;
        (1..last_planet)
            .min_by(|&a, &b| (temps[a] - FROST_LINE).abs().total_cmp(&(temps[b] - FROST_LINE).abs()))
            .expect("at least four planets")
    });

    let mut numeral = 0;
    for (i, (&d, &kelvin)) in distances.iter().zip(&temps).enumerate() {
        let distance = Some((d * 1000.0).round() / 1000.0);
        if Some(i) == main_slot || Some(i) == outer_slot {
            let outer = Some(i) == outer_slot;
            cfg.bodies.push(Body::Belt(BeltEntry {
                name: format!("{name} {}", if outer { "Outer Belt" } else { "Belt" }),
                x: None,
                distance,
                belt: random_belt(&mut rng, outer),
            }));
        } else {
            numeral += 1;
            let kind = pick_kind(&mut rng, kelvin);
            let mut p = random_planet(&mut rng, kind, kelvin);
            p.name = format!("{name} {}", names::roman(numeral));
            p.distance = distance;
            cfg.bodies.push(Body::Planet(p));
        }
    }
    if let Some(i) = namesake(&cfg.bodies)
        && let Body::Planet(p) = &mut cfg.bodies[i]
    {
        p.name = name;
        // The world the system is named after is most likely its home.
        if p.look.lights.coverage <= 0.0
            && let Some((_, coverage)) = lights_rule(p.look.kind)
            && rng.chance(0.7)
        {
            p.look.lights = settle(&mut rng, p.look.kind, coverage);
        }
    }
    fit_to_span(&mut cfg);
    fit_moons(&mut cfg);
    cfg
}

/// Orbital distances (AU), innermost first: from a scorched inner orbit to the
/// cold outskirts, log-spaced with uneven steps (close pairs, wide gaps).
fn orbit_distances(rng: &mut Rng, n: usize, luminosity: f32) -> Vec<f32> {
    let habitable = luminosity.max(1e-4).sqrt(); // where Earth-like temperatures are
    let inner = habitable * rng.range(0.12, 0.4);
    let outer = habitable * rng.range(8.0, 40.0);
    let steps: Vec<f32> = (1..n)
        .map(|_| {
            let r = rng.f32();
            if r < 0.15 {
                rng.range(0.25, 0.45) // close neighbors
            } else if r < 0.8 {
                rng.range(0.6, 1.1)
            } else {
                rng.range(1.5, 2.2) // wide gap
            }
        })
        .collect();
    let total = steps.iter().sum::<f32>().max(1e-6);
    let ln_span = (outer / inner).ln();
    let mut acc = 0.0;
    let mut out = Vec::with_capacity(n);
    out.push(inner);
    for s in steps {
        acc += s;
        out.push(inner * (ln_span * acc / total).exp());
    }
    out
}

/// Most systems get an orbit in the temperate zone: when none falls there,
/// the closest orbit moves in, as far as its neighbors allow.
fn settle_temperate_orbit(rng: &mut Rng, distances: &mut [f32], luminosity: f32) {
    let temp = |d: f32| equilibrium_temperature(luminosity, d);
    let in_zone = |d: f32| (TEMPERATE.0..=TEMPERATE.1).contains(&temp(d));
    if distances.iter().any(|&d| in_zone(d)) || !rng.chance(0.8) {
        return;
    }
    let mid = 0.5 * (TEMPERATE.0 + TEMPERATE.1);
    let off = |d: f32| (temp(d) - mid).abs();
    let Some(i) = (0..distances.len()).min_by(|&a, &b| off(distances[a]).total_cmp(&off(distances[b]))) else {
        return;
    };
    // Temperature falls as 1 / sqrt(distance).
    let wanted = distances[i] * (temp(distances[i]) / mid).powi(2);
    let lo = if i > 0 { distances[i - 1] * 1.15 } else { 0.0 };
    let hi = distances.get(i + 1).map_or(f32::INFINITY, |d| d / 1.15);
    if lo < hi {
        distances[i] = wanted.clamp(lo, hi);
    }
}

/// A kind of world the placement rule allows at `kelvin`, by [`kind_weight`].
fn pick_kind(rng: &mut Rng, kelvin: f32) -> PlanetKind {
    let allowed: Vec<(PlanetKind, f32)> = PLANET_KINDS
        .iter()
        .filter(|k| k.allows(kelvin))
        .map(|&k| (k, kind_weight(k, kelvin)))
        .collect();
    // Never empty: barren worlds are allowed everywhere.
    *rng.weighted(&allowed)
}

/// The planet the system is named after: its first habitable world, else its
/// largest rocky one.
fn namesake(bodies: &[Body]) -> Option<usize> {
    let planets = || {
        bodies.iter().enumerate().filter_map(|(i, b)| match b {
            Body::Planet(p) => Some((i, p)),
            Body::Belt(_) => None,
        })
    };
    planets()
        .find(|(_, p)| p.look.kind.is_habitable())
        .or_else(|| {
            planets()
                .filter(|(_, p)| !p.look.kind.is_giant())
                .max_by(|a, b| a.1.radius.total_cmp(&b.1.radius))
        })
        .map(|(i, _)| i)
}

/// Share of the placement span the bodies may cover; the rest is empty space.
/// The more bodies, the more room is kept between them.
fn fill_share(bodies: usize) -> f32 {
    lerp(0.62, 0.42, ((bodies as f32 - 4.0) / 6.0).clamp(0.0, 1.0))
}

/// Shrinks the planets when the bodies would cover more than their
/// [`fill_share`] of the placement span. Sizes compress as they shrink
/// (`r' = c·r^p`, with `p` falling from 1 toward 0.6): big worlds give up the
/// most, small ones stay readable (never below [`MIN_RADIUS`]) and the order
/// of sizes holds. Moons shrink with their planet, down to [`MIN_MOON_RADIUS`].
fn fit_to_span(cfg: &mut SystemConfig) {
    let (start, end) = cfg.placement_span();
    let span = end - start;
    let n = cfg.bodies.len();
    let budget = (fill_share(n) * span).min(span - cfg.orbit.clearance * n.saturating_sub(1) as f32);
    let mut belts = 0.0;
    // (radius, visible width per unit of radius)
    let mut planets = Vec::new();
    for b in &cfg.bodies {
        match b {
            Body::Planet(p) => planets.push((p.radius, 2.0 * b.half_width() / p.radius)),
            Body::Belt(_) => belts += 2.0 * b.half_width(),
        }
    }
    let target = budget - belts;
    let total: f32 = planets.iter().map(|&(r, k)| r * k).sum();
    if total <= 0.0 || total <= target {
        return;
    }
    let p = (0.5 + 0.5 * (target / total).max(0.0)).clamp(0.6, 1.0);
    let sized = |c: f32, r: f32| (c * r.powf(p)).max(r.min(MIN_RADIUS)).min(r);
    let total_at = |c: f32| planets.iter().map(|&(r, k)| k * sized(c, r)).sum::<f32>();
    // At `hi`, c·r^p >= r for every planet: nothing shrinks.
    let (mut lo, mut hi) = (0.0f32, planets.iter().map(|&(r, _)| r.powf(1.0 - p)).fold(1.0, f32::max));
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if total_at(mid) <= target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    for b in &mut cfg.bodies {
        if let Body::Planet(pl) = b {
            let r = sized(lo, pl.radius);
            let k = r / pl.radius;
            pl.radius = r;
            for m in &mut pl.moons {
                m.radius = (m.radius * k).max(m.radius.min(MIN_MOON_RADIUS));
            }
        }
    }
}

/// Keeps moons at most half their planet's size (but readable), and drops the
/// outermost ones when the stack would run off the image.
fn fit_moons(cfg: &mut SystemConfig) {
    let spacing = cfg.orbit.moon_spacing;
    for b in &mut cfg.bodies {
        if let Body::Planet(p) = b {
            let max = (p.radius * 0.5).max(MIN_MOON_RADIUS);
            let mut edge = p.radius;
            let mut kept = 0;
            for m in &mut p.moons {
                m.radius = m.radius.min(max);
                edge += spacing + 2.0 * m.radius;
                if edge > MAX_MOON_REACH {
                    break;
                }
                kept += 1;
            }
            p.moons.truncate(kept);
        }
    }
}

/// Size rules by orbit (radius in units, before the map is fitted):
///
/// - Rocky worlds are largest in the temperate zone and shrink toward the
///   star (Mercury) and past the frost line (Mars, icy dwarfs). About one in
///   seven is an outlier: a super-Earth or a dwarf.
/// - Gas giants are largest just past the frost line (Jupiter) and shrink
///   outward (Saturn); ice giants are mid-sized, smaller far out.
/// - Every world varies by about ±18 % around its rule, and none is smaller
///   than [`MIN_RADIUS`]: the smallest worlds stay readable at a glance.
pub fn planet_radius(rng: &mut Rng, kind: PlanetKind, kelvin: f32) -> f32 {
    // A bell curve over log-temperature, peaking at `peak` kelvin.
    let bell = |peak: f32, width: f32| {
        let x = (kelvin.max(1.0) / peak).ln() / width;
        (-0.5 * x * x).exp()
    };
    let (small, large, zone) = match kind {
        PlanetKind::GasGiant => (46.0, 74.0, bell(130.0, 0.8)),
        PlanetKind::IceGiant => (32.0, 48.0, bell(70.0, 0.8)),
        _ => (17.0, 34.0, bell(290.0, 0.35)),
    };
    let mut r = lerp(small, large, zone) * rng.range(0.82, 1.18);
    if !kind.is_giant() {
        let roll = rng.f32();
        if roll < 0.08 {
            r *= 1.25; // super-Earth
        } else if roll < 0.15 {
            r *= 0.8; // dwarf
        }
    }
    r.max(MIN_RADIUS)
}

/// Varied looks for a kind at `kelvin`. Colder worlds grow ice caps and snow,
/// hotter ones dry out.
fn random_look(rng: &mut Rng, kind: PlanetKind, kelvin: f32) -> PlanetParams {
    use PlanetKind::*;
    let mut look = presets::planet(kind);
    look.seed = rng.seed();
    look.rotation = rng.range(0.0, 360.0);
    look.hue_shift = match kind {
        Barren | Ice if rng.chance(0.3) => rng.range(-80.0, 80.0),
        GasGiant | IceGiant => rng.range(-25.0, 25.0),
        Forest => rng.range(-16.0, 16.0), // teal to olive canopies
        _ => rng.range(-8.0, 8.0),
    };
    look.saturation = rng.range(0.85, 1.15);
    if look.clouds.opacity > 0.0 {
        look.clouds.coverage = (look.clouds.coverage * rng.range(0.7, 1.3)).clamp(0.05, 0.9);
    }
    let s = &mut look.surface;
    s.scale *= rng.range(0.85, 1.2);
    let warmth = ((kelvin - 285.0) / 35.0).clamp(-1.0, 1.0);
    match kind {
        Terran => {
            s.ocean_coverage = rng.range(0.38, 0.8);
            s.ice_caps = (0.12 - 0.07 * warmth + rng.range(-0.03, 0.05)).clamp(0.03, 0.3);
            s.biome_mix = (0.5 + 0.25 * warmth + rng.range(-0.15, 0.15)).clamp(0.15, 0.85);
            s.biome_scale *= rng.range(0.8, 1.3);
        }
        Forest => {
            s.ocean_coverage = rng.range(0.18, 0.45);
            s.ice_caps = (0.07 - 0.04 * warmth + rng.range(-0.02, 0.03)).clamp(0.0, 0.2);
            s.biome_mix = rng.range(0.3, 0.65);
        }
        Mountain => {
            s.ocean_coverage = rng.range(0.1, 0.35);
            s.snow_line = (0.64 + 0.08 * warmth + rng.range(-0.05, 0.05)).clamp(0.5, 0.8);
            s.ice_caps = (0.16 - 0.06 * warmth).clamp(0.05, 0.3);
        }
        Ocean => s.ocean_coverage = rng.range(0.93, 0.99),
        City => s.ocean_coverage = rng.range(0.0, 0.06),
        _ if s.ocean_coverage > 0.0 => {
            s.ocean_coverage = (s.ocean_coverage * rng.range(0.85, 1.08)).min(0.97);
        }
        _ => {}
    }
    look.lights = random_lights(rng, kind);
    look
}

fn random_planet(rng: &mut Rng, kind: PlanetKind, kelvin: f32) -> PlanetEntry {
    use PlanetKind::*;
    let mut look = random_look(rng, kind, kelvin);
    look.tilt = rng.range(-14.0, 14.0);
    look.inclination = rng.range(4.0, 18.0);
    let ringed = (kind.is_giant() && rng.chance(0.5)) || (kind == Ice && rng.chance(0.1));
    if ringed {
        look.rings = Some(RingParams {
            inner: rng.range(1.25, 1.45),
            outer: rng.range(1.85, 2.3),
            gradient: gradient3(rng.pick(RING_PALETTES)),
            opacity: rng.range(0.55, 0.85),
            bands: rng.range(14.0, 32.0),
            gaps: rng.range_usize(0, 3) as u32,
        });
        look.inclination = rng.range(10.0, 22.0);
    }
    let radius = planet_radius(rng, kind, kelvin);
    let moon_count = match kind {
        GasGiant | IceGiant => rng.range_usize(0, 3),
        _ if kind.is_habitable() && rng.chance(0.6) => rng.range_usize(1, 2),
        _ if rng.chance(0.3) => 1,
        _ => 0,
    };
    PlanetEntry {
        name: String::new(),
        radius,
        x: None,
        distance: None,
        label: false,
        highlight: false,
        moons: (0..moon_count).map(|_| random_moon(rng, kind, radius, kelvin)).collect(),
        look,
    }
}

/// Moons follow the placement rule of their planet's orbit and can be worlds
/// of their own: Mars-like deserts, earthlike or ocean moons (more often
/// around giants, like Endor), lava moons heated by a giant's tides (Io).
/// They are sized after their planet: worlds with air at a third to a half
/// of it, airless moons smaller; never below [`MIN_MOON_RADIUS`].
fn random_moon(rng: &mut Rng, host: PlanetKind, host_radius: f32, kelvin: f32) -> MoonEntry {
    use PlanetKind::*;
    let giant = host.is_giant();
    let options = [
        (Moon, 6.0),
        (Barren, 1.5),
        (Ice, 1.5),
        (Lava, if giant { 0.4 } else { 0.2 }),
        (Desert, 1.0),
        (Terran, if giant { 1.4 } else { 0.6 }),
        (Forest, if giant { 1.0 } else { 0.4 }),
        (Ocean, if giant { 0.7 } else { 0.3 }),
        (Mountain, 0.4),
        (Toxic, 0.3),
    ];
    let allowed: Vec<(PlanetKind, f32)> = options
        .into_iter()
        .filter(|&(k, _)| k.allows(kelvin) || (k == Lava && giant))
        .collect();
    let kind = *rng.weighted(&allowed);
    let airless = matches!(kind, Moon | Barren | Ice | Lava);
    let share = if !airless {
        rng.range(0.34, 0.5)
    } else if giant {
        rng.range(0.15, 0.28)
    } else {
        rng.range(0.3, 0.45)
    };
    MoonEntry {
        name: String::new(),
        radius: (host_radius * share).max(MIN_MOON_RADIUS),
        distance: None,
        side: Side::Below,
        label: false,
        look: random_look(rng, kind, kelvin),
    }
}

/// City-light rule per kind: the chance a world is settled, and the share of
/// its land the settled regions cover. `None` for worlds that stay dark.
fn lights_rule(kind: PlanetKind) -> Option<(f32, (f32, f32))> {
    use PlanetKind::*;
    match kind {
        Terran => Some((0.6, (0.25, 0.6))),
        Forest => Some((0.4, (0.12, 0.35))),
        Mountain => Some((0.45, (0.15, 0.4))),
        Ocean => Some((0.5, (0.3, 0.6))),
        Desert => Some((0.25, (0.06, 0.2))),
        Ice => Some((0.12, (0.04, 0.12))),
        Barren | Moon => Some((0.08, (0.03, 0.08))),
        Lava | Toxic | GasGiant | IceGiant | City => None,
    }
}

/// City lights, by kind of world:
///
/// - city worlds glow everywhere (their preset);
/// - earthlike worlds are often settled, lights crowding lowlands and coasts;
///   a quarter of settled terran worlds also build out over the sea;
/// - ocean worlds hold floating cities, their lights spread over the water;
/// - deserts, ice worlds and airless rock sometimes hold sparse outposts;
/// - lava, toxic and giant worlds stay dark.
fn random_lights(rng: &mut Rng, kind: PlanetKind) -> LightsParams {
    let preset = presets::planet(kind).lights;
    if kind == PlanetKind::City {
        return LightsParams {
            color: hex(rng.pick(LIGHT_COLORS)),
            ..preset
        };
    }
    match lights_rule(kind) {
        Some((chance, coverage)) if rng.chance(chance) => settle(rng, kind, coverage),
        _ => preset,
    }
}

/// Lights of a settled world.
fn settle(rng: &mut Rng, kind: PlanetKind, (lo, hi): (f32, f32)) -> LightsParams {
    LightsParams {
        coverage: rng.range(lo, hi),
        sea: match kind {
            PlanetKind::Ocean => rng.range(0.5, 1.0),
            PlanetKind::Terran if rng.chance(0.25) => rng.range(0.15, 0.4),
            _ => 0.0,
        },
        color: hex(rng.pick(LIGHT_COLORS)),
        scale: rng.range(2.0, 3.5),
        ..LightsParams::default()
    }
}

/// A rocky belt, or (`outer`) sparse icy debris on the outskirts.
fn random_belt(rng: &mut Rng, outer: bool) -> BeltParams {
    let mut belt = BeltParams {
        seed: rng.seed(),
        count: rng.range_usize(160, 340),
        spread_y: rng.range(300.0, 440.0),
        spread_x: rng.range(8.0, 14.0),
        ..BeltParams::default()
    };
    belt.asteroid.color = hex(rng.pick(ROCK_COLORS));
    if outer {
        belt.count = rng.range_usize(110, 200);
        belt.spread_x = rng.range(13.0, 20.0);
        belt.spread_y = rng.range(380.0, 480.0);
        belt.core = 0.35;
        belt.size_max = 8.0;
        belt.asteroid.color = hex(rng.pick(ICY_ROCK_COLORS));
    }
    belt
}

/// A random nebula layer with a coherent palette.
pub fn random_nebula(rng: &mut Rng, intensity: f32) -> NebulaParams {
    NebulaParams {
        seed: rng.seed(),
        gradient: gradient3(rng.pick(NEBULA_PALETTES)),
        intensity: intensity * rng.range(0.7, 1.3),
        scale: rng.range(1.5, 3.0),
        warp: rng.range(0.8, 1.6),
        coverage: rng.range(0.45, 0.7),
        sharpness: rng.range(1.3, 2.2),
        filaments: rng.range(0.1, 0.5),
        ..NebulaParams::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::placement_warnings;

    fn planets(cfg: &SystemConfig) -> impl Iterator<Item = &PlanetEntry> {
        cfg.bodies.iter().filter_map(|b| match b {
            Body::Planet(p) => Some(p),
            Body::Belt(_) => None,
        })
    }

    #[test]
    fn random_systems_are_valid_reproducible_and_textless() {
        for seed in 0..40 {
            let a = random_system(seed);
            a.validate().unwrap();
            assert_eq!(a, random_system(seed));
            assert!(a.title.is_empty() && a.subtitle.is_empty(), "seed {seed}: text on the image");
            assert!(!a.name.is_empty() && !a.sector.is_empty());
            for p in planets(&a) {
                assert!(!p.label && !p.highlight && p.moons.iter().all(|m| !m.label));
                let max = (p.radius * 0.5).max(MIN_MOON_RADIUS);
                assert!(p.moons.iter().all(|m| m.radius <= max), "seed {seed}: moon too big");
            }
        }
    }

    #[test]
    fn bodies_stay_readable_and_inside_the_image() {
        let (mut smallest, mut largest) = (f32::INFINITY, 0.0f32);
        for seed in 0..80 {
            let cfg = random_system(seed);
            for p in planets(&cfg) {
                assert!(p.radius >= MIN_RADIUS - 1e-3, "seed {seed}: planet radius {}", p.radius);
                smallest = smallest.min(p.radius);
                largest = largest.max(p.radius);
                let mut edge = p.radius;
                for m in &p.moons {
                    assert!(m.radius >= MIN_MOON_RADIUS - 1e-3, "seed {seed}: moon radius {}", m.radius);
                    edge += cfg.orbit.moon_spacing + 2.0 * m.radius;
                }
                assert!(edge <= MAX_MOON_REACH, "seed {seed}: moons reach {edge}");
            }
        }
        // Sizes still vary widely.
        assert!(largest > 2.5 * smallest, "{smallest}..{largest}");
    }

    #[test]
    fn random_systems_follow_the_placement_rule() {
        for seed in 0..80 {
            let cfg = random_system(seed);
            let w = placement_warnings(&cfg);
            assert!(w.is_empty(), "seed {seed}: {w:?}");
        }
    }

    #[test]
    fn random_systems_fit_between_the_paddings() {
        for seed in 0..60 {
            let cfg = random_system(seed);
            let (start, end) = cfg.placement_span();
            let b = &cfg.bodies;
            let xs = cfg.body_positions();
            let n = xs.len();
            assert!(xs[0] - b[0].half_width() >= start - 0.5, "seed {seed}");
            assert!(xs[n - 1] + b[n - 1].half_width() <= end + 0.5, "seed {seed}");
            for i in 1..n {
                let room = xs[i] - xs[i - 1] - b[i].half_width() - b[i - 1].half_width();
                assert!(room >= cfg.orbit.clearance - 0.5, "seed {seed}: bodies {} and {i} too close", i - 1);
            }
        }
    }

    /// Empty space between neighbors (units).
    fn empty_gaps(cfg: &SystemConfig) -> Vec<f32> {
        let xs = cfg.body_positions();
        let b = &cfg.bodies;
        (1..xs.len())
            .map(|i| xs[i] - xs[i - 1] - b[i].half_width() - b[i - 1].half_width())
            .collect()
    }

    #[test]
    fn crowded_systems_keep_room_but_stay_uneven() {
        let mut crowded = 0;
        for seed in 0..120 {
            let cfg = random_system(seed);
            if cfg.bodies.len() < 9 {
                continue;
            }
            crowded += 1;
            let g = empty_gaps(&cfg);
            let mean = g.iter().sum::<f32>() / g.len() as f32;
            let min = g.iter().copied().fold(f32::INFINITY, f32::min);
            let max = g.iter().copied().fold(0.0, f32::max);
            assert!(mean >= 55.0, "seed {seed}: mean gap {mean}");
            assert!(min >= 0.45 * mean, "seed {seed}: {g:?}");
            assert!(max > 1.1 * min, "seed {seed}: perfectly even {g:?}");
        }
        assert!(crowded >= 5, "only {crowded} crowded systems");
    }

    #[test]
    fn random_gaps_are_uneven() {
        let uneven = (0..30)
            .filter(|&seed| {
                let xs = random_system(seed).body_positions();
                let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
                let max = gaps.iter().copied().fold(0.0, f32::max);
                let min = gaps.iter().copied().fold(f32::INFINITY, f32::min);
                max > 1.4 * min
            })
            .count();
        assert!(uneven >= 15, "only {uneven}/30 systems have uneven gaps");
    }

    #[test]
    fn hot_orbits_favor_lava_and_temperate_ones_earthlike_worlds() {
        let share = |kelvin: f32, pick: fn(PlanetKind) -> bool| {
            let allowed: Vec<PlanetKind> = PLANET_KINDS.iter().copied().filter(|k| k.allows(kelvin)).collect();
            let total: f32 = allowed.iter().map(|&k| kind_weight(k, kelvin)).sum();
            allowed.iter().filter(|&&k| pick(k)).map(|&k| kind_weight(k, kelvin)).sum::<f32>() / total
        };
        assert!(share(800.0, |k| k == PlanetKind::Lava) > 0.75);
        assert!(share(500.0, |k| k == PlanetKind::Lava) > 0.3);
        assert!(share(285.0, PlanetKind::is_habitable) > 0.65);
        assert!(share(150.0, PlanetKind::is_giant) > 0.5);
    }

    #[test]
    fn most_systems_have_an_earthlike_world() {
        let lived = (0..60)
            .filter(|&seed| planets(&random_system(seed)).any(|p| p.look.kind.is_habitable()))
            .count();
        assert!(lived >= 40, "only {lived}/60 systems have an earthlike world");
    }

    #[test]
    fn sizes_follow_the_orbit() {
        let mut rng = Rng::new(5);
        let mut mean = |kind, kelvin| (0..400).map(|_| planet_radius(&mut rng, kind, kelvin)).sum::<f32>() / 400.0;
        let temperate = mean(PlanetKind::Terran, 290.0);
        assert!(temperate > 1.8 * mean(PlanetKind::Lava, 900.0));
        assert!(temperate > 1.4 * mean(PlanetKind::Ice, 120.0));
        let jupiter = mean(PlanetKind::GasGiant, 150.0);
        assert!(jupiter > 1.2 * mean(PlanetKind::GasGiant, 35.0));
        assert!(jupiter > 1.5 * temperate);
        assert!(mean(PlanetKind::IceGiant, 60.0) < jupiter);
    }

    #[test]
    fn moons_can_be_worlds_and_settled_worlds_glow() {
        let systems: Vec<SystemConfig> = (0..80).map(random_system).collect();
        let all = || systems.iter().flat_map(planets);
        let world_moons = all()
            .flat_map(|p| &p.moons)
            .filter(|m| m.look.kind.is_habitable() || m.look.kind == PlanetKind::Desert)
            .count();
        assert!(world_moons >= 5, "only {world_moons} planet-like moons");
        let lit = all().filter(|p| p.look.lights.coverage > 0.0).count();
        assert!(lit >= 20, "only {lit} lit planets");
        for p in all() {
            let k = p.look.kind;
            if matches!(k, PlanetKind::Lava | PlanetKind::Toxic) || k.is_giant() {
                assert_eq!(p.look.lights.coverage, 0.0, "{k} should stay dark");
            }
            if k == PlanetKind::City {
                assert_eq!(p.look.lights.coverage, 1.0);
            }
            if p.look.lights.sea > 0.0 {
                assert!(matches!(k, PlanetKind::Ocean | PlanetKind::Terran), "{k} with sea cities");
            }
        }
    }

    #[test]
    fn random_system_roundtrips_through_toml() {
        let cfg = random_system(99);
        let text = crate::config::to_toml(&cfg).unwrap();
        let again = crate::config::parse_system(&text, None).unwrap();
        assert_eq!(cfg, again);
    }

    #[test]
    fn random_system_renders() {
        let mut cfg = random_system(7);
        cfg.width = 580;
        cfg.height = 400;
        cfg.supersample = 1;
        let out = crate::system::render_system(&cfg, None).unwrap();
        assert_eq!((out.canvas.width, out.canvas.height), (580, 400));
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    }
}
