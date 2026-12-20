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
//! 6. Each world varies its preset: colors, flora and seas, lakes, cracks,
//!    dunes, terraces, climate zones, storms ([`random_look`]).
//! 7. Settled worlds get city lights in various patterns ([`random_lights`]).
//! 8. Planets shrink if the bodies would crowd the map (at their drawn size,
//!    global adjustments included).
//!
//! Nothing is written on the image: the system, sector and planet names are
//! kept in the config as metadata. The starry sky is the same for every
//! system; only the nebulas change.

use crate::asteroid::BeltParams;
use crate::color::{Color, Gradient};
use crate::math::{lerp, smoothstep};
use crate::names;
use crate::nebula::NebulaParams;
use crate::planet::{CloudParams, CloudPattern, LightPattern, LightsParams, PlanetParams, RingParams, SurfaceStyle};
use crate::presets::{self, PlanetKind};
use crate::rng::{derive_seed, Rng};
use crate::sun::{StarKind, SunParams};
use crate::system::{Background, BeltEntry, Body, MoonEntry, OrbitStyle, PlanetEntry, Side, Spacing, SystemConfig};

/// Star colors with their luminosity (Sun = 1), weighted by how common they
/// should be.
const STARS: &[((&str, f32), f32)] = &[
    (("#f6d67a", 1.0), 4.0), // yellow, Sun-like
    (("#f4b25e", 0.5), 3.0), // orange
    (("#ee8a52", 0.2), 1.6), // deep orange
    (("#f7ecd2", 2.5), 1.5), // white
    (("#d2defa", 8.0), 0.6), // blue-white
];

/// Kinds that form on an orbit of their own: every kind but bare moons and
/// the bodies placed on purpose ([`PlanetKind::is_special`]).
const PLANET_KINDS: [PlanetKind; PlanetKind::ALL.len() - 6] = {
    let mut out = [PlanetKind::Terran; PlanetKind::ALL.len() - 6];
    let mut i = 0;
    let mut j = 0;
    while i < PlanetKind::ALL.len() {
        if !matches!(PlanetKind::ALL[i], PlanetKind::Moon) && !PlanetKind::ALL[i].is_special() {
            out[j] = PlanetKind::ALL[i];
            j += 1;
        }
        i += 1;
    }
    out
};

/// Where water freezes (K): rock forms inside, ice and giants outside. The
/// main asteroid belt sits here.
pub(crate) const FROST_LINE: f32 = 170.0;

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

/// City light colors: mostly sodium orange to white, sometimes cool or neon.
const LIGHT_COLORS: &[(&str, f32)] = &[
    ("#ffb45c", 3.0),
    ("#ffc070", 3.0),
    ("#ffd49a", 2.0),
    ("#f4e4c8", 2.0),
    ("#ff9a3c", 1.5), // deep amber
    ("#bfe0ff", 1.0), // cool white
    ("#9fd0ff", 0.6), // blue
    ("#ff6a4a", 0.4), // red
    ("#ff7ad8", 0.3), // magenta neon
    ("#8cffc0", 0.3), // green neon
    ("#c0a0ff", 0.3), // violet
];

/// Second light colors: whites, and accents among the districts.
const SECOND_LIGHT_COLORS: &[(&str, f32)] = &[
    ("#f4f6ff", 3.0),
    ("#fff0d0", 2.0),
    ("#bfe0ff", 2.0),
    ("#ffd27a", 1.0),
    ("#7ae8ff", 1.0),
    ("#ff5a3c", 1.0),
    ("#ff7ae0", 0.6),
    ("#8cffb0", 0.6),
];

/// Ecumenopolis surfaces: land and district colors.
const CITY_PALETTES: &[([&str; 5], [&str; 3])] = &[
    // Grey steel and concrete.
    (["#4a4c52", "#66666a", "#8a8780", "#a9a59c", "#c9c5bb"], ["#3a414e", "#6a707c", "#a49c8c"]),
    // Sandstone.
    (["#4e463c", "#6e6252", "#8e806a", "#aa9c84", "#c8bca2"], ["#5a5044", "#8a7a62", "#b0a088"]),
    // Dark steel and smog.
    (["#16191e", "#22272e", "#323a44", "#4a5462", "#6a7584"], ["#1c2028", "#3a4250", "#5a6070"]),
    // Violet haze.
    (["#2c2632", "#443c4c", "#5e5468", "#7c7086", "#9c90a6"], ["#352e3c", "#5a4e64", "#857890"]),
    // Pale marble.
    (["#7a7874", "#97948e", "#b0aca4", "#c8c4ba", "#e0dcd2"], ["#8a8680", "#aaa69c", "#cfc9bc"]),
    // Black glass and bronze.
    (["#120e0c", "#24201c", "#3c3228", "#5a4a38", "#7c6a52"], ["#1a1612", "#4a3c2c", "#6e5a42"]),
];

/// Alternative flora for verdant worlds (biome colors).
const FLORA: &[[&str; 3]] = &[
    ["#7a6a2a", "#5a4a1a", "#8a7a3a"], // olive and gold
    ["#8a3a2a", "#5a2418", "#a0562e"], // red
    ["#2a6a5a", "#1a4a44", "#3a7a6a"], // teal
    ["#6a3a7a", "#3a2050", "#8a4a8a"], // purple
    ["#9a8a4a", "#6a6a30", "#b0a060"], // dry grass
    ["#3a5a7a", "#22384e", "#4a6a8a"], // blue
    ["#a0602a", "#704018", "#c08040"], // autumn
];

/// Vivid alien flora (fungal worlds).
const VIVID: &[[&str; 3]] = &[
    ["#d0567a", "#2c9c8a", "#c8b030"],
    ["#e07030", "#8a3c9a", "#30a0c0"],
    ["#40c070", "#c040a0", "#e0d040"],
    ["#ff8a60", "#5060d0", "#60d0b0"],
];

/// Alternative seas, deep to shallow.
const SEAS: &[[&str; 3]] = &[
    ["#06201e", "#0e4a44", "#3a8a7a"], // green-teal
    ["#141a2e", "#2a2a5a", "#5a5a9a"], // indigo
    ["#1e1a10", "#3a3420", "#6a6440"], // murky
    ["#0a1830", "#1a4a7a", "#3a90b8"], // bright blue
    ["#200a18", "#4a1a3a", "#7a3a5a"], // wine
];

/// Glowing veins and lightning.
const GLOWS: &[&str] = &["#7cf0ff", "#b080ff", "#ff60c0", "#80ff90", "#ffd060", "#60a0ff"];

/// Soils showing through salt flats.
const SALT_SOILS: &[&str] = &["#b23a24", "#8a3a5a", "#3a6a8a", "#c07a2a"];

const STORM_COLORS: &[&str] = &["#c4683e", "#f0e0c0", "#5a3a2a", "#8a2a2a", "#2e4a7a", "#e8c070", "#fff4e0"];

/// Band colors of gas giants.
const GIANT_PALETTES: &[[&str; 5]] = &[
    ["#a88a5a", "#d8c08a", "#f0e4c0", "#c8a870", "#9a7a50"], // pale gold
    ["#3a6a5a", "#6a9a7a", "#b0d0b0", "#7aa088", "#4a7060"], // green
    ["#6a3a5a", "#9a5a7a", "#d8a8c0", "#a86a8a", "#704060"], // rose
    ["#2a3a6a", "#4a6a9a", "#a0b8d8", "#5a7aaa", "#33467a"], // blue
    ["#7a3a1a", "#b86a3a", "#f0c080", "#c87a40", "#8a4a24"], // rust
    ["#4a4a50", "#7a7a80", "#c8c8cc", "#8a8a90", "#5a5a60"], // silver
    ["#5a4a2a", "#8a7a4a", "#c8b88a", "#6a6a3a", "#4a3a20"], // khaki
];

/// Band colors of ice giants.
const ICE_GIANT_PALETTES: &[[&str; 5]] = &[
    ["#2a4a8a", "#3a6ab0", "#6a9ad0", "#4a7ab8", "#2e5296"], // deep blue
    ["#5a9a8a", "#7ab8a8", "#a8d8c8", "#88c0b0", "#6aa898"], // sea green
    ["#6a7aa0", "#8a9ac0", "#b8c8e0", "#98a8c8", "#7888b0"], // lavender
];

fn hex(s: &str) -> Color {
    Color::hex(s).expect("valid built-in color")
}

fn gradient3(p: &[&str; 3]) -> Gradient {
    Gradient::from_hex(&[(0.0, p[0]), (0.5, p[1]), (1.0, p[2])])
}

fn gradient5(p: &[&str; 5]) -> Gradient {
    Gradient::from_hex(&[(0.0, p[0]), (0.25, p[1]), (0.5, p[2]), (0.75, p[3]), (1.0, p[4])])
}

/// `lo..hi` with probability `chance`, else 0.
fn maybe(rng: &mut Rng, chance: f32, lo: f32, hi: f32) -> f32 {
    if rng.chance(chance) { rng.range(lo, hi) } else { 0.0 }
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
        Volcanic => 1.5 + 1.5 * smoothstep(400.0, 700.0, kelvin),
        HotGiant => 1.2,
        Toxic => 1.4,
        Desert => 1.8,
        // Sand seas take over the warm side of the dry zone.
        Dune => 0.6 + 1.2 * smoothstep(300.0, 380.0, kelvin),
        Canyon | Oasis => 0.8,
        Salt => 0.5,
        Terran => 3.2,
        Forest => 2.0,
        Ocean => 1.8,
        Mountain => 1.4,
        Savanna | Jungle => 1.4,
        Swamp | Archipelago => 1.0,
        Storm | Fungal => 0.8,
        City | Industrial => 0.5,
        // Tundra fades out past the frost line, where ice takes over.
        Tundra => 1.4 * smoothstep(150.0, 200.0, kelvin),
        Ice => 1.4,
        Crystal => 0.6,
        GasGiant if kelvin > 190.0 => 0.6,
        GasGiant => 3.0,
        CloudGiant if kelvin > 190.0 => 0.3,
        CloudGiant => 1.5,
        IceGiant => 2.6,
        Barren => 1.0,
        Dark => 0.4,
        Moon => 0.0,
        // Famous worlds turn up now and then, where their family would.
        CloudCity if kelvin > 190.0 => 0.1,
        _ => 0.3,
    }
}

/// How generated systems lay out their bodies: by orbital distance (log),
/// mostly evened out, and with as much room before the first body and after
/// the last as between two bodies, so that a system of two or three planets
/// spreads them across the picture instead of pushing them to its edges.
pub(crate) fn balanced_orbits(orbit: &mut OrbitStyle) {
    orbit.spacing = Spacing::Log;
    orbit.evenness = Some(BALANCE);
    orbit.ends = Some(1.0);
}

/// How far generated layouts even out the gaps between bodies (0..1).
const BALANCE: f32 = 0.7;

/// A complete random system.
pub fn random_system(seed: u64) -> SystemConfig {
    let mut rng = Rng::new(seed);
    let mut name = names::name(&mut rng);
    let sector = names::name(&mut rng);
    // Now and then a system known only by its survey designation ("AX-456",
    // its planets "AX-456 II"), and comets by theirs. A stream of its own:
    // the rest of the system stays as it was.
    let mut survey = Rng::new(derive_seed(seed, SURVEY));
    if survey.chance(0.06) {
        name = names::designation(&mut survey);
    }
    let mut cfg = SystemConfig {
        seed,
        name: name.clone(),
        sector,
        ..SystemConfig::default()
    };
    balanced_orbits(&mut cfg.orbit);
    cfg.sun = star(&mut rng);
    if let Some(kind) = exotic_star(seed, false) {
        shape_star(&mut Rng::new(derive_seed(seed, EXOTIC_SHAPE)), &mut cfg.sun, kind);
    }
    let luminosity = cfg.sun.luminosity;
    backdrop(&mut rng, &mut cfg.background);

    let planets = rng.range_usize(4, 8);
    let main_belt = rng.chance(0.65);
    let outer_belt = rng.chance(0.25);
    let empty = sparse(seed);
    let (planets, main_belt, outer_belt) = empty.map_or((planets, main_belt, outer_belt), |(n, outer)| (n, false, outer));
    let slots = planets + main_belt as usize + outer_belt as usize;
    // A nearly empty system keeps its orbits where they fall: often a lone
    // rock or giant, not always a temperate world.
    let distances = if empty.is_some() {
        sparse_distances(&mut rng, slots, luminosity)
    } else {
        let mut d = orbit_distances(&mut rng, slots, luminosity);
        settle_temperate_orbit(&mut rng, &mut d, luminosity);
        d
    };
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
    let mut city = false;
    for (i, (&d, &kelvin)) in distances.iter().zip(&temps).enumerate() {
        let distance = Some((d * 1000.0).round() / 1000.0);
        if Some(i) == main_slot || Some(i) == outer_slot {
            let outer = Some(i) == outer_slot;
            cfg.bodies.push(Body::Belt(BeltEntry {
                name: format!("{name} {}", if outer { "Outer Belt" } else { "Belt" }),
                x: None,
                distance,
                locked: false,
                belt: random_belt(&mut rng, outer),
            }));
        } else {
            numeral += 1;
            let kind = pick_planet_kind(&mut rng, kelvin, &mut city);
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
    if empty.is_none() {
        let home = cfg.bodies.iter().position(|b| matches!(b, Body::Planet(p) if p.name == cfg.name));
        crate::extras::add(&mut cfg, seed, home, crate::extras::Known::default());
        // Dwarf planets go on with the numerals, comets get names of their
        // own, or a survey designation.
        for b in &mut cfg.bodies {
            if let Body::Planet(p) = b
                && p.name.is_empty()
            {
                p.name = if p.look.kind == PlanetKind::Comet {
                    let name = names::world_name(&mut rng);
                    if survey.chance(0.4) { names::designation(&mut survey) } else { name }
                } else {
                    numeral += 1;
                    format!("{} {}", cfg.name, names::roman(numeral))
                };
            }
        }
    }
    fit_system(&mut cfg);
    cfg
}

/// A random star: type (color and luminosity), size, position and spots.
pub(crate) fn star(rng: &mut Rng) -> SunParams {
    let &(color, luminosity) = rng.weighted(STARS);
    let mut sun = SunParams {
        seed: rng.seed(),
        color: hex(color),
        luminosity,
        ..SunParams::default()
    };
    // Large and three quarters off the left edge: the orbit lines around its
    // center run nearly straight across the map.
    sun.radius = rng.range(250.0, 320.0);
    sun.x = -sun.radius * rng.range(0.46, 0.54);
    sun.spots = rng.range(0.0, 0.3);
    sun
}

/// Salts of a system's seed: whether its star is out of the ordinary, and
/// its shape when it is. Rolled apart from the rest of the system, so the
/// ordinary systems keep their stars.
const EXOTIC_ROLL: u64 = 0x57a2_c1d5;
/// Survey designations come from a stream of their own (see [`random_system`]).
const SURVEY: u64 = 0x5375_7276;
pub(crate) const EXOTIC_SHAPE: u64 = 0x57a2_c1d6;

/// Whether a system's star is out of the ordinary, from its seed: a red
/// giant (5 %), a white dwarf (3 %), a neutron star (1 %) or a black hole
/// (0.4 %; 3 % in the Deep Core, crowded with them).
pub(crate) fn exotic_star(seed: u64, deep_core: bool) -> Option<StarKind> {
    let roll = Rng::new(derive_seed(seed, EXOTIC_ROLL)).f32();
    let hole = if deep_core { 0.03 } else { 0.004 };
    let odds = [(StarKind::BlackHole, hole), (StarKind::Neutron, 0.01), (StarKind::WhiteDwarf, 0.03), (StarKind::Giant, 0.05)];
    let mut edge = 0.0;
    odds.into_iter().find_map(|(kind, p)| {
        edge += p;
        (roll < edge).then_some(kind)
    })
}

/// Shapes `sun` into a star of `kind`: a red giant huge and cool, mostly off
/// the left edge; a white dwarf or a neutron star small, near the edge, dim
/// (its worlds frozen); a black hole far enough in for its disk to show
/// whole, warmed by it. Ordinary stars stay as they are.
pub(crate) fn shape_star(rng: &mut Rng, sun: &mut SunParams, kind: StarKind) {
    sun.kind = kind;
    match kind {
        StarKind::Main => {}
        StarKind::Giant => {
            sun.color = hex(rng.pick(&["#ff8f52", "#ffa462", "#f57a48"]));
            sun.luminosity = rng.range(60.0, 400.0);
            sun.radius = rng.range(700.0, 900.0);
            sun.x = -sun.radius * rng.range(0.82, 0.86);
            sun.limb_darkening = 0.3;
            sun.granulation = 0.12;
            sun.granulation_scale = rng.range(18.0, 30.0);
            sun.spots = rng.range(0.1, 0.35);
            (sun.glow, sun.glow_size, sun.corona, sun.corona_size) = (0.25, 9.0, 0.05, 80.0);
            sun.glow_color = None;
        }
        StarKind::WhiteDwarf => {
            sun.color = hex("#eef3ff");
            sun.luminosity = rng.range(0.003, 0.03);
            sun.radius = rng.range(10.0, 15.0);
            sun.x = rng.range(80.0, 120.0);
            (sun.limb_darkening, sun.granulation, sun.spots) = (0.02, 0.0, 0.0);
            (sun.glow, sun.glow_size, sun.corona, sun.corona_size) = (0.9, 5.0, 0.16, 55.0);
            sun.glow_color = Some(hex("#b9cdff"));
        }
        StarKind::Neutron => {
            sun.color = hex("#e4edff");
            sun.luminosity = rng.range(0.0005, 0.004);
            sun.radius = rng.range(4.0, 6.0);
            sun.x = rng.range(90.0, 130.0);
            (sun.limb_darkening, sun.granulation, sun.spots) = (0.0, 0.0, 0.0);
            (sun.glow, sun.glow_size, sun.corona, sun.corona_size) = (1.6, 3.5, 0.22, 45.0);
            sun.glow_color = Some(hex("#9dbbff"));
        }
        StarKind::BlackHole => {
            sun.color = hex(rng.pick(&["#ff9a4c", "#ffb35e", "#ff8640"]));
            sun.luminosity = rng.range(0.03, 0.3);
            sun.radius = rng.range(22.0, 30.0);
            sun.x = sun.radius * kind.reach() + rng.range(25.0, 60.0);
            (sun.limb_darkening, sun.granulation, sun.spots) = (0.0, 0.0, 0.0);
            (sun.glow, sun.glow_size, sun.corona, sun.corona_size) = (0.0, 1.0, 0.05, 60.0);
            sun.glow_color = Some(hex("#ffb070"));
        }
    }
}

/// A star of `kind` (the editor's choice), shaped for it from `seed`.
pub fn star_of_kind(seed: u64, kind: StarKind) -> SunParams {
    let mut rng = Rng::new(seed);
    let mut sun = star(&mut rng);
    shape_star(&mut rng, &mut sun, kind);
    sun
}

/// Random nebula layers, keeping the background's other settings: the starry
/// sky stays the same from one system to the next.
pub(crate) fn backdrop(rng: &mut Rng, bg: &mut Background) {
    let layers = rng.range_usize(1, 2);
    bg.nebulas = (0..layers).map(|_| random_nebula(rng, 0.02)).collect();
}

// Seeded pieces of a random system, for editors: each re-rolls one part and
// leaves the rest of the system alone.

/// A random star.
pub fn random_star(seed: u64) -> SunParams {
    star(&mut Rng::new(seed))
}

/// `bg` with new random nebulas (the stars stay).
pub fn random_background(seed: u64, bg: &Background) -> Background {
    let mut out = bg.clone();
    backdrop(&mut Rng::new(seed), &mut out);
    out
}

/// A random planet for an orbit at `kelvin`, with its moons. Without `kind`,
/// the kind is picked by the placement rule.
pub fn random_planet_entry(seed: u64, kind: Option<PlanetKind>, kelvin: f32) -> PlanetEntry {
    let mut rng = Rng::new(seed);
    let kind = kind.unwrap_or_else(|| pick_kind(&mut rng, kelvin));
    let mut p = random_planet(&mut rng, kind, kelvin);
    let max = (p.radius * 0.5).max(MIN_MOON_RADIUS);
    for m in &mut p.moons {
        m.radius = m.radius.min(max);
    }
    p
}

/// A random moon for a planet of `host` kind and radius, at `kelvin`.
/// Without `kind`, the kind is picked like in random systems.
pub fn random_moon_entry(seed: u64, kind: Option<PlanetKind>, host: PlanetKind, host_radius: f32, kelvin: f32) -> MoonEntry {
    let mut rng = Rng::new(seed);
    let mut m = random_moon(&mut rng, host, host_radius, kelvin);
    if let Some(k) = kind {
        m.look = random_look_with(&mut rng, k, kelvin);
    }
    m.radius = m.radius.min((host_radius * 0.5).max(MIN_MOON_RADIUS));
    m
}

/// A random look for a world of `kind` at `kelvin`: same kind, new colors,
/// terrain, clouds and city lights. Orientation and rings are kept by callers.
pub fn random_look(seed: u64, kind: PlanetKind, kelvin: f32) -> PlanetParams {
    random_look_with(&mut Rng::new(seed), kind, kelvin)
}

/// A random asteroid belt (`outer`: sparse icy debris).
pub fn random_belt_entry(seed: u64, outer: bool) -> BeltParams {
    random_belt(&mut Rng::new(seed), outer)
}

/// A random name for a system, sector or world.
pub fn random_name(seed: u64) -> String {
    names::name(&mut Rng::new(seed))
}

/// Sizes bodies to fit the map, like random systems: planets shrink when the
/// bodies would crowd it, moons stay at most half their planet's size, and
/// moons that would run off the image are dropped.
pub fn fit_system(cfg: &mut SystemConfig) {
    fit_to_span(cfg);
    fit_moons(cfg);
}

/// Orbital distances (AU), innermost first: from a scorched inner orbit to the
/// cold outskirts, log-spaced with uneven steps (close pairs, wide gaps).
pub(crate) fn orbit_distances(rng: &mut Rng, n: usize, luminosity: f32) -> Vec<f32> {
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
pub(crate) fn settle_temperate_orbit(rng: &mut Rng, distances: &mut [f32], luminosity: f32) {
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
pub(crate) fn pick_kind(rng: &mut Rng, kelvin: f32) -> PlanetKind {
    pick_kind_where(rng, kelvin, |_| true)
}

/// Like [`pick_kind`], among the kinds `keep` accepts (barren worlds always
/// pass the placement rule, so keep them).
pub(crate) fn pick_kind_where(rng: &mut Rng, kelvin: f32, keep: impl Fn(PlanetKind) -> bool) -> PlanetKind {
    let allowed: Vec<(PlanetKind, f32)> = PLANET_KINDS
        .iter()
        .filter(|&&k| k.allows(kelvin) && keep(k))
        .map(|&k| (k, kind_weight(k, kelvin)))
        .collect();
    if allowed.is_empty() {
        return PlanetKind::Barren;
    }
    *rng.weighted(&allowed)
}

/// A city world (an ecumenopolis): one per system at most.
pub(crate) fn is_city(kind: PlanetKind) -> bool {
    kind.base() == PlanetKind::City
}

/// A kind for one more planet of a system: a city world only if the system
/// has none yet (`city`, set when one is drawn).
pub(crate) fn pick_planet_kind(rng: &mut Rng, kelvin: f32, city: &mut bool) -> PlanetKind {
    let kind = if *city { pick_kind_where(rng, kelvin, |k| !is_city(k)) } else { pick_kind(rng, kelvin) };
    *city |= is_city(kind);
    kind
}

/// The planet the system is named after: its first habitable world, else its
/// largest rocky one.
pub(crate) fn namesake(bodies: &[Body]) -> Option<usize> {
    let planets = || {
        bodies.iter().enumerate().filter_map(|(i, b)| match b {
            Body::Planet(p) => Some((i, p)),
            Body::Belt(_) => None,
        })
    };
    let largest = |giants: bool| planets().filter(|(_, p)| giants || !p.look.kind.is_giant()).max_by(|a, b| a.1.radius.total_cmp(&b.1.radius));
    planets()
        .find(|(_, p)| p.look.kind.is_habitable())
        .or_else(|| largest(false))
        // A lone giant still bears the system's name.
        .or_else(|| largest(true))
        .map(|(i, _)| i)
}

/// About one system in seven is nearly empty: `Some((planets, outer belt))`,
/// one or two bodies in all. Drawn from a seed of its own, so that the other
/// systems stay as they were.
pub(crate) fn sparse(seed: u64) -> Option<(usize, bool)> {
    let mut rng = Rng::new(crate::rng::derive_seed(seed, 0x5a7e_0e11));
    if !rng.chance(1.0 / 7.0) {
        return None;
    }
    let planets = rng.range_usize(1, 2);
    Some((planets, planets == 1 && rng.chance(0.35)))
}

/// Orbits of a nearly empty system: anywhere from close in to far out, apart
/// from each other (a lone planet is not always the hot innermost one).
pub(crate) fn sparse_distances(rng: &mut Rng, n: usize, luminosity: f32) -> Vec<f32> {
    let habitable = luminosity.max(1e-4).sqrt();
    let mut d = habitable * rng.range(0.25f32.ln(), 5.0f32.ln()).exp();
    (0..n)
        .map(|_| {
            let here = d;
            d *= rng.range(2.0, 6.0);
            here
        })
        .collect()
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
/// Sizes are judged as drawn, with the global size adjustments applied.
fn fit_to_span(cfg: &mut SystemConfig) {
    let (start, end) = cfg.placement_span();
    let span = end - start;
    let n = cfg.bodies.len();
    let budget = (fill_share(n) * span).min(span - cfg.orbit.clearance * n.saturating_sub(1) as f32);
    let (ps, ms) = drawn_scales(cfg);
    let mut belts = 0.0;
    // (drawn radius, visible width per unit of radius)
    let mut planets = Vec::new();
    for b in &cfg.bodies {
        match b {
            Body::Planet(p) => planets.push((p.radius * ps, 2.0 * b.half_width() / p.radius)),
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
            let shown = pl.radius * ps;
            let r = sized(lo, shown);
            let k = r / shown;
            pl.radius = r / ps;
            for m in &mut pl.moons {
                let shown = m.radius * ms;
                m.radius = (shown * k).max(shown.min(MIN_MOON_RADIUS)) / ms;
            }
        }
    }
}

/// The global planet and moon size adjustments.
fn drawn_scales(cfg: &SystemConfig) -> (f32, f32) {
    (cfg.adjust.planet_size.max(0.01), cfg.adjust.moon_size.max(0.01))
}

/// Keeps moons at most half their planet's size (but readable), and drops the
/// outermost ones when the stack would run off the image. The size cap holds
/// on the bodies' own sizes, the global adjustments sit on top; the stack is
/// measured as drawn. Stations and wrecks may reach most of their planet's
/// size: they are drawn in lines that would not read smaller.
fn fit_moons(cfg: &mut SystemConfig) {
    let spacing = cfg.orbit.moon_spacing;
    let (ps, ms) = drawn_scales(cfg);
    for b in &mut cfg.bodies {
        if let Body::Planet(p) = b {
            let max = (p.radius * 0.5).max(MIN_MOON_RADIUS / ms);
            let built = (p.radius * 0.8).max(MIN_MOON_RADIUS / ms);
            for m in &mut p.moons {
                m.radius = m.radius.min(if m.look.kind.is_artificial() { built } else { max });
            }
            let mut edge = p.radius * ps;
            let kept = p
                .moons
                .iter()
                .take_while(|m| {
                    edge += spacing + 2.0 * m.radius * ms;
                    edge <= MAX_MOON_REACH
                })
                .count();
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
    let (small, large, zone) = match kind.base() {
        PlanetKind::GasGiant | PlanetKind::CloudGiant => (46.0, 74.0, bell(130.0, 0.8)),
        // Hot giants are puffed up by their star.
        PlanetKind::HotGiant => (48.0, 66.0, bell(1200.0, 0.7)),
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
/// hotter ones dry out. Beyond its preset, each kind may take other flora,
/// seas or band colors, and the features of its relatives: lakes on deserts,
/// rivers in jungles, canyons, dunes, glowing veins, storms on giants...
pub(crate) fn random_look_with(rng: &mut Rng, kind: PlanetKind, kelvin: f32) -> PlanetParams {
    use PlanetKind::*;
    if kind.famous().is_some() {
        return famous_look(rng, kind);
    }
    let mut look = presets::planet(kind);
    look.seed = rng.seed();
    look.rotation = rng.range(0.0, 360.0);
    look.hue_shift = match kind {
        Barren | Ice | Moon | Dwarf if rng.chance(0.3) => rng.range(-80.0, 80.0),
        Crystal | Fungal => rng.range(-70.0, 70.0),
        Dark | Toxic | Salt => rng.range(-35.0, 35.0),
        GasGiant | IceGiant | CloudGiant | HotGiant => rng.range(-25.0, 25.0),
        Forest | Jungle | Swamp => rng.range(-16.0, 16.0), // teal to olive canopies
        _ => rng.range(-8.0, 8.0),
    };
    look.saturation = rng.range(0.85, 1.15);
    look.brightness = rng.range(0.92, 1.08);
    if look.clouds.opacity > 0.0 {
        look.clouds.coverage = (look.clouds.coverage * rng.range(0.7, 1.3)).clamp(0.05, 0.9);
    }
    let warmth = ((kelvin - 285.0) / 35.0).clamp(-1.0, 1.0);
    let s = &mut look.surface;
    s.scale *= rng.range(0.85, 1.2);
    s.warp = (s.warp * rng.range(0.8, 1.25)).min(1.5);
    if s.style == SurfaceStyle::Rocky {
        s.ridged = (s.ridged + rng.range(-0.12, 0.12)).clamp(0.0, 1.0);
    }
    let flora = |rng: &mut Rng, s: &mut crate::planet::SurfaceParams, chance: f32| {
        if rng.chance(chance) {
            s.biome_gradient = gradient3(rng.pick(FLORA));
        }
    };
    let seas = |rng: &mut Rng, s: &mut crate::planet::SurfaceParams, chance: f32| {
        if rng.chance(chance) {
            s.ocean_gradient = gradient3(rng.pick(SEAS));
        }
    };
    match kind {
        Terran => {
            s.ocean_coverage = rng.range(0.38, 0.8);
            s.ice_caps = (0.12 - 0.07 * warmth + rng.range(-0.03, 0.05)).clamp(0.03, 0.3);
            s.biome_mix = (0.5 + 0.25 * warmth + rng.range(-0.15, 0.15)).clamp(0.15, 0.85);
            s.biome_scale *= rng.range(0.8, 1.3);
            s.zones = maybe(rng, 0.5, 0.2, 0.8);
            s.lakes = maybe(rng, 0.4, 0.01, 0.05);
            flora(rng, s, 0.3);
            seas(rng, s, 0.2);
        }
        Forest => {
            s.ocean_coverage = rng.range(0.18, 0.45);
            s.ice_caps = (0.07 - 0.04 * warmth + rng.range(-0.02, 0.03)).clamp(0.0, 0.2);
            s.biome_mix = rng.range(0.3, 0.65);
            s.lakes = rng.range(0.0, 0.06);
            flora(rng, s, 0.3);
        }
        Jungle => {
            s.ocean_coverage = rng.range(0.2, 0.5);
            s.cracks = rng.range(0.15, 0.45);
            s.zones = rng.range(0.0, 0.5);
            flora(rng, s, 0.3);
        }
        Savanna => {
            s.ocean_coverage = rng.range(0.1, 0.35);
            s.zones = rng.range(0.3, 0.8);
            s.lakes = maybe(rng, 0.5, 0.01, 0.05);
            s.terraces = maybe(rng, 0.2, 0.2, 0.5);
            flora(rng, s, 0.35);
        }
        Swamp => {
            s.ocean_coverage = rng.range(0.05, 0.3);
            s.lakes = rng.range(0.1, 0.28);
            flora(rng, s, 0.3);
        }
        Fungal => {
            s.ocean_coverage = rng.range(0.1, 0.35);
            s.biome_mix = rng.range(0.5, 0.85);
            s.lakes = rng.range(0.0, 0.08);
            if rng.chance(0.6) {
                s.biome_gradient = gradient3(rng.pick(VIVID));
            }
            seas(rng, s, 0.4);
        }
        Mountain => {
            s.ocean_coverage = rng.range(0.1, 0.35);
            s.snow_line = (0.64 + 0.08 * warmth + rng.range(-0.05, 0.05)).clamp(0.5, 0.8);
            s.ice_caps = (0.16 - 0.06 * warmth).clamp(0.05, 0.3);
            s.lakes = rng.range(0.0, 0.07);
            s.terraces = maybe(rng, 0.15, 0.2, 0.5);
            flora(rng, s, 0.2);
        }
        Ocean => {
            s.ocean_coverage = rng.range(0.93, 0.99);
            seas(rng, s, 0.35);
        }
        Archipelago => {
            s.ocean_coverage = rng.range(0.82, 0.94);
            s.scale *= rng.range(1.0, 1.4);
        }
        Storm => s.ocean_coverage = rng.range(0.96, 1.0),
        City => {
            s.ocean_coverage = rng.range(0.0, 0.08);
            // Rust (the preset) or another face of the ecumenopolis.
            if rng.chance(0.6) {
                let (land, districts) = rng.pick(CITY_PALETTES);
                s.gradient = gradient5(land);
                s.biome_gradient = gradient3(districts);
            }
        }
        Industrial => {
            s.ocean_coverage = rng.range(0.1, 0.4);
            s.terraces = rng.range(0.15, 0.6);
        }
        Desert => {
            s.lakes = maybe(rng, 0.2, 0.01, 0.04);
            s.dunes = maybe(rng, 0.4, 0.3, 0.8);
            s.terraces = maybe(rng, 0.25, 0.2, 0.6);
            s.cracks = maybe(rng, 0.25, 0.3, 0.7);
        }
        Oasis => {
            s.lakes = rng.range(0.03, 0.12);
            s.dunes = maybe(rng, 0.3, 0.3, 0.7);
            seas(rng, s, 0.3);
        }
        Dune => {
            s.dunes = rng.range(0.6, 1.0);
            s.dune_scale *= rng.range(0.8, 1.3);
            s.terraces = rng.range(0.0, 0.6);
            s.lakes = maybe(rng, 0.1, 0.005, 0.02);
        }
        Canyon => {
            s.cracks = rng.range(0.5, 0.9);
            s.crack_width = rng.range(0.3, 0.6);
            s.terraces = rng.range(0.4, 0.9);
        }
        Salt => {
            s.cracks = rng.range(0.4, 0.8);
            s.crack_color = hex(rng.pick(SALT_SOILS));
        }
        Lava => {
            s.ocean_coverage = (s.ocean_coverage * rng.range(0.7, 1.3)).min(0.8);
            if rng.chance(0.4) {
                s.cracks = rng.range(0.3, 0.7);
                s.crack_color = hex("#ff7a1a");
                s.crack_glow = rng.range(0.8, 1.4);
            }
        }
        Volcanic => {
            s.cracks = rng.range(0.6, 0.95);
            s.crack_glow = rng.range(1.0, 1.8);
            s.lakes = rng.range(0.0, 0.06);
        }
        Toxic => {
            s.bands = rng.range(2.0, 5.0);
            s.turbulence *= rng.range(0.7, 1.4);
            s.storms = maybe(rng, 0.3, 0.1, 0.4);
        }
        Tundra => {
            s.lakes = rng.range(0.03, 0.1);
            s.ice_caps = (0.32 - 0.1 * warmth + rng.range(-0.08, 0.1)).clamp(0.15, 0.5);
            flora(rng, s, 0.25);
        }
        Ice => {
            s.cracks = maybe(rng, 0.6, 0.2, 0.6);
            if rng.chance(0.15) {
                s.crack_color = hex(rng.pick(GLOWS));
                s.crack_glow = rng.range(0.3, 0.8);
            }
        }
        Crystal => {
            s.cracks = rng.range(0.4, 0.85);
            s.crack_color = hex(rng.pick(GLOWS));
            s.crack_glow = rng.range(0.6, 1.3);
        }
        Barren | Moon => {
            s.craters = (s.craters * rng.range(0.6, 1.2)).min(1.0);
            s.cracks = maybe(rng, 0.2, 0.15, 0.4);
            s.terraces = maybe(rng, 0.1, 0.2, 0.5);
        }
        Dark => {
            s.cracks = rng.range(0.15, 0.5);
            s.crack_color = hex(rng.pick(GLOWS));
            s.crack_glow = rng.range(0.0, 0.8);
        }
        Dwarf => {
            s.craters = (s.craters * rng.range(0.6, 1.4)).min(1.0);
            s.biome_mix = rng.range(0.25, 0.65);
            // Inside the frost line: bare grey rock, little ice (Ceres).
            if kelvin > FROST_LINE {
                s.gradient = Gradient::from_hex(&[(0.0, "#2c2a28"), (0.45, "#5c5854"), (0.8, "#8a8580"), (1.0, "#b4aea6")]);
                s.biome_mix = rng.range(0.1, 0.3);
            }
        }
        GasGiant | CloudGiant => {
            s.bands = rng.range(4.0, 12.0);
            s.turbulence *= rng.range(0.6, 1.6);
            s.storms = rng.range(0.0, 0.7);
            s.storm_size = rng.range(0.6, 1.5);
            s.storm_color = hex(rng.pick(STORM_COLORS));
            if rng.chance(0.5) {
                s.gradient = gradient5(rng.pick(GIANT_PALETTES));
            }
        }
        HotGiant => {
            s.bands = rng.range(3.0, 8.0);
            s.emission = rng.range(0.2, 0.5);
            s.storms = rng.range(0.0, 0.4);
        }
        IceGiant => {
            s.bands = rng.range(3.0, 7.0);
            s.storms = maybe(rng, 0.4, 0.1, 0.4);
            if rng.chance(0.3) {
                s.gradient = gradient5(rng.pick(ICE_GIANT_PALETTES));
            }
        }
        _ => {} // famous worlds returned above
    }
    // Weather.
    let c = &mut look.clouds;
    match kind {
        Storm => c.coverage = rng.range(0.65, 0.88),
        Jungle => c.coverage = rng.range(0.5, 0.8),
        // Some giants carry a high cloud deck (Bespin).
        GasGiant if rng.chance(0.25) => {
            c.opacity = rng.range(0.5, 0.8);
            c.coverage = rng.range(0.2, 0.45);
            c.scale = 3.5;
            c.stretch = 4.0;
            c.sharpness = 0.4;
            c.color = hex("#fff4e4");
        }
        _ => {}
    }
    dress_clouds(rng, kind, c);
    look.lights = random_lights(rng, kind);
    look
}

/// A famous world stays recognizable: its own terrain, clouds and lights,
/// only the seed, the spin and small shifts of color, scale and weather.
fn famous_look(rng: &mut Rng, kind: PlanetKind) -> PlanetParams {
    let mut look = presets::planet(kind);
    look.seed = rng.seed();
    look.rotation = rng.range(0.0, 360.0);
    look.hue_shift = rng.range(-5.0, 5.0);
    look.saturation = rng.range(0.92, 1.08);
    look.brightness = rng.range(0.95, 1.05);
    look.surface.scale *= rng.range(0.9, 1.12);
    let c = &mut look.clouds;
    if c.opacity > 0.0 {
        c.coverage = (c.coverage * rng.range(0.85, 1.15)).clamp(0.05, 0.9);
        c.scale *= rng.range(0.9, 1.15);
        c.storm_size = (c.storm_size * rng.range(0.85, 1.15)).max(0.3);
    }
    if look.lights.coverage > 0.0 {
        look.lights.pattern_scale = rng.range(0.85, 1.2);
    }
    look
}

/// Weather beyond the preset, for worlds with clouds: another shape now and
/// then (streaks on deserts and ice, puffy cells over jungles, belts and
/// eddies over seas), a thin veil above the clouds, cyclones over the seas
/// and tempests with lightning over steamy lands.
fn dress_clouds(rng: &mut Rng, kind: PlanetKind, c: &mut CloudParams) {
    use CloudPattern::*;
    use PlanetKind::*;
    if c.opacity <= 0.0 {
        return;
    }
    c.scale *= rng.range(0.8, 1.3);
    c.warp = (c.warp * rng.range(0.8, 1.25)).min(2.0);
    c.sharpness = (c.sharpness + rng.range(-0.15, 0.15)).clamp(0.0, 1.0);
    if rng.chance(0.55) {
        let patterns: &[(CloudPattern, f32)] = match kind {
            _ if kind.is_giant() => &[(Streaks, 3.0), (Belts, 1.0), (Swirls, 1.0), (Billows, 1.0)],
            Desert | Oasis | Dune | Canyon | Salt => &[(Streaks, 3.0), (Billows, 1.0), (Cells, 0.5)],
            Tundra | Ice | Crystal => &[(Streaks, 2.0), (Billows, 2.0), (Swirls, 0.5)],
            Jungle | Swamp | Fungal => &[(Cells, 2.0), (Billows, 2.0), (Swirls, 1.0)],
            Ocean | Archipelago | Storm => &[(Billows, 2.0), (Swirls, 2.0), (Cells, 1.0), (Belts, 1.0)],
            _ => &[(Billows, 3.0), (Belts, 1.5), (Cells, 1.0), (Swirls, 1.0), (Streaks, 0.7)],
        };
        c.pattern = *rng.weighted(patterns);
    }
    let (veil, cyclones, tempests) = match kind {
        Storm => (0.6, 0.85, 0.7),
        Ocean | Archipelago => (0.35, 0.45, 0.25),
        Jungle => (0.35, 0.2, 0.7),
        Swamp | City | Industrial | Toxic => (0.7, 0.1, 0.2),
        Terran | Forest | Savanna | Mountain | Fungal => (0.35, 0.2, 0.25),
        Tundra => (0.35, 0.15, 0.05),
        Dark => (0.4, 0.15, 0.7),
        _ if kind.is_giant() => (0.5, 0.0, 0.15),
        _ => (0.3, 0.05, 0.1),
    };
    if c.veil > 0.0 {
        c.veil = (c.veil * rng.range(0.7, 1.3)).min(0.8);
    } else if rng.chance(veil) {
        c.veil = rng.range(0.12, 0.45);
        c.veil_color = c.color;
    }
    if c.veil > 0.0 {
        c.veil_coverage = rng.range(0.35, 0.85);
        c.veil_scale = rng.range(2.5, 7.0);
    }
    if c.cyclones > 0.0 || rng.chance(cyclones) {
        c.cyclones = rng.range(0.15, 0.75);
    }
    if c.tempests > 0.0 || rng.chance(tempests) {
        c.tempests = rng.range(0.1, 0.6);
        c.lightning = rng.range(0.3, 1.0);
    }
    c.storm_size = rng.range(0.7, 1.4);
}

pub(crate) fn random_planet(rng: &mut Rng, kind: PlanetKind, kelvin: f32) -> PlanetEntry {
    use PlanetKind::*;
    let mut look = random_look_with(rng, kind, kelvin);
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
        _ if kind.is_giant() => rng.range_usize(0, 3),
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
        locked: false,
        moons: (0..moon_count).map(|_| random_moon(rng, kind, radius, kelvin)).collect(),
        look,
    }
}

/// Moons follow the placement rule of their planet's orbit and can be worlds
/// of their own: Mars-like deserts, earthlike or jungle moons (more often
/// around giants, like Endor or Yavin IV), lava and volcanic moons heated by
/// a giant's tides (Io), crystal and tundra moons out in the cold.
/// They are sized after their planet: worlds with air at a third to a half
/// of it, airless moons smaller; never below [`MIN_MOON_RADIUS`].
pub(crate) fn random_moon(rng: &mut Rng, host: PlanetKind, host_radius: f32, kelvin: f32) -> MoonEntry {
    use PlanetKind::*;
    let giant = host.is_giant();
    let around_giant = |w: f32, other: f32| if giant { w } else { other };
    let options = [
        (Moon, 6.0),
        (Barren, 1.5),
        (Ice, 1.5),
        (Dark, 0.15),
        (Lava, around_giant(0.4, 0.2)),
        (Volcanic, around_giant(0.4, 0.15)),
        (Desert, 1.0),
        (Dune, 0.5),
        (Canyon, 0.4),
        (Oasis, 0.4),
        (Salt, 0.3),
        (Terran, around_giant(1.4, 0.6)),
        (Forest, around_giant(1.0, 0.4)),
        (Jungle, around_giant(0.8, 0.2)),
        (Savanna, 0.4),
        (Swamp, 0.3),
        (Fungal, 0.2),
        (Ocean, around_giant(0.7, 0.3)),
        (Mountain, 0.4),
        (Tundra, 0.6),
        (Crystal, 0.4),
        (Toxic, 0.3),
        // Famous moons: Endor around its giant, and a few others.
        (ForestMoon, around_giant(0.6, 0.1)),
        (Snowball, 0.15),
        (SandSea, 0.1),
        (Sinkhole, 0.1),
        (MagmaWorld, around_giant(0.15, 0.0)),
    ];
    let tidal = |k: PlanetKind| giant && matches!(k.base(), Lava | Volcanic);
    let allowed: Vec<(PlanetKind, f32)> = options
        .into_iter()
        .filter(|&(k, w)| w > 0.0 && (k.allows(kelvin) || tidal(k)))
        .collect();
    let kind = *rng.weighted(&allowed);
    moon_of_kind(rng, kind, giant, host_radius, kelvin)
}

/// A moon of `kind` around a host of `host_radius` (a giant: `giant`).
pub(crate) fn moon_of_kind(rng: &mut Rng, kind: PlanetKind, giant: bool, host_radius: f32, kelvin: f32) -> MoonEntry {
    use PlanetKind::*;
    let airless = matches!(kind.base(), Moon | Barren | Ice | Lava | Volcanic);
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
        look: random_look_with(rng, kind, kelvin),
    }
}

/// City-light rule per kind: the chance a world is settled, and the share of
/// its land the settled regions cover. `None` for worlds that stay dark.
pub(crate) fn lights_rule(kind: PlanetKind) -> Option<(f32, (f32, f32))> {
    use PlanetKind::*;
    match kind {
        Terran => Some((0.6, (0.25, 0.6))),
        Savanna => Some((0.55, (0.2, 0.5))),
        Forest => Some((0.4, (0.12, 0.35))),
        Jungle => Some((0.35, (0.08, 0.25))),
        Mountain => Some((0.45, (0.15, 0.4))),
        Ocean | Archipelago => Some((0.5, (0.3, 0.6))),
        Storm => Some((0.45, (0.2, 0.5))),
        Swamp => Some((0.2, (0.04, 0.12))),
        Fungal => Some((0.25, (0.06, 0.2))),
        Tundra => Some((0.3, (0.06, 0.2))),
        Desert | Dune | Canyon => Some((0.3, (0.04, 0.15))),
        Oasis => Some((0.3, (0.06, 0.18))),
        Salt | Dark => Some((0.15, (0.03, 0.1))),
        Ice | Crystal => Some((0.12, (0.04, 0.12))),
        Volcanic => Some((0.1, (0.02, 0.06))),
        Barren | Moon => Some((0.08, (0.03, 0.08))),
        // Famous worlds keep the lights of their preset.
        _ => None,
    }
}

/// City lights, by kind of world:
///
/// - city worlds are lit everywhere, most of them over the sea too, in any
///   pattern (most often a Coruscant-like filigree, arcs or rings), often seen by day;
/// - industrial worlds are half covered by grids, circuits and highways;
/// - earthlike worlds are often settled, lights crowding lowlands and coasts;
///   a quarter of settled terran worlds also build out over the sea;
/// - ocean, archipelago and storm worlds hold floating cities;
/// - deserts, ice worlds and airless rock sometimes hold outposts;
/// - a few gas giants hold cities aloft in their clouds;
/// - lava, toxic and other giant worlds stay dark.
///
/// Settled worlds then vary: a second color among the districts, a second
/// pattern over the first, lights showing by day.
fn random_lights(rng: &mut Rng, kind: PlanetKind) -> LightsParams {
    use LightPattern::*;
    let preset = presets::planet(kind).lights;
    let mut lights = match kind {
        PlanetKind::City => LightsParams {
            pattern: *rng.weighted(&[
                (Filigree, 3.0),
                (Arcs, 2.0),
                (Rings, 2.0),
                (Grid, 1.2),
                (Hive, 1.0),
                (Circuit, 1.0),
                (Radial, 1.0),
                (Lanes, 1.0),
                (Web, 0.8),
                (Bands, 0.8),
                (Spirals, 0.6),
                (Veins, 0.6),
                (Clusters, 0.6),
                (Contours, 0.5),
            ]),
            pattern_scale: rng.range(0.75, 1.35),
            sea: if rng.chance(0.7) { 1.0 } else { rng.range(0.2, 0.5) },
            // The overlay is rolled with the rest of the dress below.
            overlay_mix: 0.0,
            ..preset
        },
        PlanetKind::Industrial => LightsParams {
            coverage: rng.range(0.4, 0.85),
            sea: rng.range(0.0, 0.3),
            pattern: *rng.weighted(&[
                (Grid, 3.0),
                (Circuit, 2.5),
                (Web, 2.0),
                (Lanes, 1.0),
                (Hive, 1.0),
                (Bands, 1.0),
                (Veins, 0.6),
                (Filigree, 0.5),
            ]),
            pattern_scale: rng.range(0.75, 1.3),
            ..preset
        },
        PlanetKind::GasGiant | PlanetKind::CloudGiant if rng.chance(0.08) => LightsParams {
            coverage: rng.range(0.03, 0.1),
            scale: rng.range(3.0, 6.0),
            pattern: *rng.weighted(&[(Clusters, 2.0), (Dots, 2.0), (Rings, 0.6), (Spirals, 0.4)]),
            pattern_scale: rng.range(0.8, 1.4),
            ..LightsParams::default()
        },
        _ => match lights_rule(kind) {
            Some((chance, coverage)) if rng.chance(chance) => settle(rng, kind, coverage),
            _ => return preset,
        },
    };
    let urban = match kind {
        PlanetKind::City => 1.0,
        PlanetKind::Industrial => 0.7,
        _ => (lights.coverage * 1.5).min(0.6),
    };
    dress_lights(rng, &mut lights, urban);
    lights
}

/// Lights of a settled world. Harsh worlds mostly hold outposts; rugged ones
/// often build in terraces.
pub(crate) fn settle(rng: &mut Rng, kind: PlanetKind, (lo, hi): (f32, f32)) -> LightsParams {
    use LightPattern::*;
    use PlanetKind::*;
    let harsh = matches!(kind, Desert | Dune | Canyon | Salt | Oasis | Ice | Crystal | Barren | Moon | Dark | Volcanic | Tundra);
    let pattern = if harsh && rng.chance(0.6) {
        *rng.weighted(&[(Dots, 4.0), (Clusters, 2.0), (Veins, 0.6), (Hive, 0.6), (Rings, 0.5), (Circuit, 0.4)])
    } else {
        let rugged = matches!(kind, Mountain | Canyon | Tundra | Crystal);
        *rng.weighted(&[
            (Sprawl, 6.0),
            (Clusters, 2.5),
            (Web, 2.0),
            (Grid, 1.0),
            (Lanes, 0.8),
            (Radial, 0.6),
            (Dots, 0.6),
            (Rings, 0.5),
            (Contours, if rugged { 2.5 } else { 0.4 }),
            (Veins, 0.4),
            (Arcs, 0.4),
            (Hive, 0.3),
            (Bands, 0.3),
            (Spirals, 0.2),
            (Circuit, 0.2),
            (Filigree, 0.3),
        ])
    };
    LightsParams {
        coverage: rng.range(lo, hi),
        sea: match kind {
            Ocean | Archipelago => rng.range(0.25, 0.6),
            Storm => rng.range(0.2, 0.5),
            Terran if rng.chance(0.25) => rng.range(0.1, 0.35),
            _ => 0.0,
        },
        scale: rng.range(2.0, 3.5),
        pattern,
        pattern_scale: rng.range(0.75, 1.35),
        ..LightsParams::default()
    }
}

/// Variety on settled worlds, the more the more `urban` (0..1) they are: the
/// light color, the size and unevenness of the points of light, a second
/// color among the districts, a second pattern drawn over the first, lights
/// showing by day.
fn dress_lights(rng: &mut Rng, l: &mut LightsParams, urban: f32) {
    use LightPattern::*;
    l.color = hex(rng.weighted(LIGHT_COLORS));
    l.spot_size = rng.range(0.7, 1.4);
    l.variation = rng.range(0.4, 0.95);
    if rng.chance(0.2 + 0.4 * urban) {
        l.color2 = hex(rng.weighted(SECOND_LIGHT_COLORS));
        l.color_mix = rng.range(0.1, 0.5);
    }
    if rng.chance(0.15 + 0.45 * urban) {
        l.overlay = *rng.weighted(&[
            (Clusters, 3.0),
            (Lanes, 2.0),
            (Dots, 1.5),
            (Web, 1.0),
            (Veins, 1.0),
            (Sprawl, 1.0),
            (Arcs, 0.8),
            (Filigree, 0.8),
            (Radial, 0.6),
        ]);
        l.overlay_mix = rng.range(0.35, 0.9);
    }
    if rng.chance(0.04 + 0.6 * urban * urban) {
        l.day = rng.range(0.15, 0.6);
    }
}

/// A rocky belt, or (`outer`) sparse icy debris on the outskirts.
pub(crate) fn random_belt(rng: &mut Rng, outer: bool) -> BeltParams {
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
                let max = |m: &MoonEntry| (p.radius * if m.look.kind.is_artificial() { 0.8 } else { 0.5 }).max(MIN_MOON_RADIUS);
                assert!(p.moons.iter().all(|m| m.radius <= max(m)), "seed {seed}: moon too big");
            }
        }
    }

    #[test]
    fn every_system_shares_the_sky_and_the_default_sizes() {
        for seed in 0..10 {
            let cfg = random_system(seed);
            assert_eq!(cfg.background.stars, crate::starfield::StarfieldParams::default());
            assert_eq!((cfg.adjust.planet_size, cfg.adjust.moon_size), (1.25, 1.55));
            assert_eq!(cfg.adjust.relief, 0.33);
        }
        let bg = random_background(3, &Background::default());
        assert_eq!(bg.stars, Background::default().stars);
    }

    #[test]
    fn a_few_systems_have_a_star_out_of_the_ordinary() {
        let mut count = [0usize; 5];
        for seed in 0..5000u64 {
            let k = exotic_star(seed, false).unwrap_or(StarKind::Main);
            count[StarKind::ALL.iter().position(|&s| s == k).unwrap()] += 1;
        }
        let share = |i: usize| count[i] as f32 / 5000.0;
        assert!((0.85..0.93).contains(&share(0)), "{count:?}");
        assert!((0.04..0.065).contains(&share(1)) && (0.02..0.04).contains(&share(2)), "{count:?}");
        assert!(count[3] > 20 && count[4] > 5, "{count:?}");
        let deep = (0..2000u64).filter(|&s| exotic_star(s, true) == Some(StarKind::BlackHole)).count();
        assert!(deep > 35, "{deep} black holes of 2000 Deep Core systems");
        // Each kind keeps its planets clear of it and renders.
        for kind in StarKind::ALL {
            let sun = star_of_kind(7, kind);
            assert_eq!(sun.kind, kind);
            assert!(sun.edge() > 0.0 && sun.edge() < 400.0, "{kind:?}: edge {}", sun.edge());
            let mut cfg = random_system(11);
            cfg.sun = sun;
            fit_system(&mut cfg);
            assert!(cfg.placement_span().0 > cfg.sun.edge());
        }
    }

    /// Seeds of random systems with each kind of star, to look at them:
    /// `cargo test --release --lib exotic_star_seeds -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn exotic_star_seeds() {
        for kind in StarKind::ALL {
            let seeds: Vec<u64> = (0..20000u64).filter(|&s| exotic_star(s, false).unwrap_or(StarKind::Main) == kind).take(4).collect();
            println!("{}: {seeds:?}", kind.key());
        }
    }

    #[test]
    fn stars_sit_three_quarters_off_the_left_edge() {
        for seed in 0..50 {
            let sun = random_star(seed);
            assert!(sun.radius >= 250.0, "seed {seed}: star too small ({})", sun.radius);
            // Share of the star's width that shows on the map.
            let shown = (sun.x + sun.radius) / (2.0 * sun.radius);
            assert!((0.22..=0.28).contains(&shown), "seed {seed}: {shown:.2} of the star shows");
        }
    }

    #[test]
    fn worlds_are_diverse() {
        use std::collections::HashSet;
        let systems: Vec<SystemConfig> = (0..120).map(random_system).collect();
        let worlds: Vec<&PlanetParams> = systems
            .iter()
            .flat_map(planets)
            .flat_map(|p| std::iter::once(&p.look).chain(p.moons.iter().map(|m| &m.look)))
            .collect();
        let kinds: HashSet<PlanetKind> = worlds.iter().map(|l| l.kind).collect();
        assert!(kinds.len() >= 24, "only {} kinds: {kinds:?}", kinds.len());
        let count = |f: fn(&PlanetParams) -> bool| worlds.iter().filter(|l| f(l)).count();
        assert!(count(|l| l.surface.lakes > 0.0 && l.surface.ocean_coverage == 0.0) >= 5, "dry worlds with lakes");
        assert!(count(|l| l.surface.cracks > 0.0) >= 10, "cracked worlds");
        assert!(count(|l| l.surface.crack_glow > 0.0) >= 3, "glowing veins");
        assert!(count(|l| l.surface.dunes > 0.0) >= 5, "dune seas");
        assert!(count(|l| l.surface.storms > 0.0) >= 10, "giant storms");
        assert!(count(|l| l.kind.is_giant() && l.clouds.opacity > 0.0) >= 3, "cloudy giants");
        let lit: Vec<_> = worlds.iter().filter(|l| l.lights.coverage > 0.0).map(|l| &l.lights).collect();
        let patterns: HashSet<_> = lit.iter().map(|l| l.pattern).collect();
        assert!(patterns.len() >= 12, "light patterns {patterns:?}");
        let colors: HashSet<_> = lit.iter().map(|l| format!("{:?}", l.color)).collect();
        assert!(colors.len() >= 8, "light colors {}", colors.len());
        let share = |f: fn(&LightsParams) -> bool| lit.iter().filter(|l| f(l)).count() as f32 / lit.len() as f32;
        assert!((0.05..0.5).contains(&share(|l| l.day > 0.0)), "lit by day {}", share(|l| l.day > 0.0));
        assert!((0.1..0.6).contains(&share(|l| l.color_mix > 0.0)), "two colors {}", share(|l| l.color_mix > 0.0));
        assert!((0.1..0.6).contains(&share(|l| l.overlay_mix > 0.0)), "overlays {}", share(|l| l.overlay_mix > 0.0));
        assert!(lit.iter().any(|l| l.sea >= 1.0), "no paved seas");
    }

    #[test]
    fn bodies_stay_readable_and_inside_the_image() {
        let (mut smallest, mut largest) = (f32::INFINITY, 0.0f32);
        for seed in 0..80 {
            let cfg = random_system(seed);
            let cfg = cfg.adjusted();
            for p in planets(&cfg) {
                // Dwarf planets and comets are smaller on purpose.
                let least = if p.look.kind.is_special() { 10.0 } else { MIN_RADIUS };
                assert!(p.radius >= least - 1e-3, "seed {seed}: {} radius {}", p.look.kind, p.radius);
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
            let cfg = cfg.adjusted();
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
            let cfg = random_system(seed).adjusted().into_owned();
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
        let molten = |k| matches!(k, PlanetKind::Lava | PlanetKind::Volcanic | PlanetKind::HotGiant);
        assert!(share(800.0, molten) > 0.75);
        assert!(share(500.0, molten) > 0.4);
        assert!(share(800.0, |k| k == PlanetKind::Lava) > 0.4);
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
            if matches!(k, PlanetKind::Lava | PlanetKind::Toxic | PlanetKind::IceGiant | PlanetKind::HotGiant) {
                assert_eq!(p.look.lights.coverage, 0.0, "{k} should stay dark");
            }
            if k.is_giant() {
                // At most a few cities aloft.
                assert!(p.look.lights.coverage <= 0.1, "{k} lit {}", p.look.lights.coverage);
            }
            if k.base() == PlanetKind::City {
                assert_eq!(p.look.lights.coverage, 1.0);
            }
            if p.look.lights.sea > 0.0 {
                use PlanetKind::*;
                assert!(matches!(k.base(), Ocean | Terran | Archipelago | Storm | Industrial | City), "{k} with sea cities");
            }
        }
    }

    #[test]
    fn famous_worlds_turn_up_and_stay_recognizable() {
        let systems: Vec<SystemConfig> = (0..120).map(random_system).collect();
        let famous: std::collections::HashSet<PlanetKind> = systems
            .iter()
            .flat_map(planets)
            .flat_map(|p| std::iter::once(p.look.kind).chain(p.moons.iter().map(|m| m.look.kind)))
            .filter(|k| k.famous().is_some())
            .collect();
        assert!(famous.len() >= 12, "only {} famous kinds: {famous:?}", famous.len());
        let mut moons = systems.iter().flat_map(planets).flat_map(|p| &p.moons);
        assert!(moons.any(|m| m.look.kind == PlanetKind::ForestMoon), "no forest moon");
        // A rolled famous world keeps its preset's palette, weather and lights.
        for k in PlanetKind::ALL.iter().copied().filter(|k| k.famous().is_some()) {
            let preset = presets::planet(k);
            for seed in 0..5 {
                let look = random_look(seed, k, 280.0);
                assert_eq!(look.surface.gradient, preset.surface.gradient, "{k}");
                assert_eq!(look.clouds.pattern, preset.clouds.pattern, "{k}");
                assert_eq!(look.clouds.veil, preset.clouds.veil, "{k}");
                assert_eq!(look.lights.pattern, preset.lights.pattern, "{k}");
                assert_eq!(look.lights.coverage, preset.lights.coverage, "{k}");
                assert!(look.hue_shift.abs() <= 5.0);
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
