// Operations on a system config: moving and reordering bodies, adding and
// removing them, and the scoped re-rolls (a body, its looks, the star, the
// background, the whole system but locked bodies). They take a config and
// return a new one, so the store can keep them for undo.

import { newSeed } from './engine.js';
import { clamp, lerp, roman } from './dom.js';

/** Fields of a planet entry that are its look (`PlanetParams`). */
export const LOOK_KEYS = [
  'kind', 'seed', 'tilt', 'inclination', 'rotation', 'hue_shift', 'saturation', 'brightness',
  'surface', 'clouds', 'atmosphere', 'lights', 'rings', 'ruin',
];

/** Only the look of a planet or moon entry. */
export function lookOf(entry) {
  const out = {};
  for (const k of LOOK_KEYS) if (entry[k] !== undefined) out[k] = entry[k];
  return out;
}

const round3 = (v) => Math.round(v * 1000) / 1000;

/** Orbital distance (AU) of a body at `kelvin` around a star of `luminosity`. */
export function kelvinToAu(kelvin, luminosity = 1) {
  return (278.6 * Math.max(luminosity, 1e-4) ** 0.25 / Math.max(kelvin, 1)) ** 2;
}

/** Equilibrium temperature (K) at `au` around a star of `luminosity`. */
export function auToKelvin(au, luminosity = 1) {
  return (278.6 * Math.max(luminosity, 1e-4) ** 0.25) / Math.sqrt(Math.max(au, 1e-4));
}

/** Zone label for a temperature. */
export function zoneOf(kelvin) {
  if (kelvin >= 450) return 'scorched';
  if (kelvin >= 320) return 'hot';
  if (kelvin >= 240) return 'temperate';
  if (kelvin >= 170) return 'cool';
  if (kelvin >= 90) return 'cold';
  return 'frozen';
}

/** Gives every body a distance, from its orbit temperature in `scene`. */
export function materializeDistances(config, scene) {
  const lum = config.sun.luminosity ?? 1;
  config.bodies.forEach((b, i) => {
    if (!(b.distance > 0)) b.distance = round3(kelvinToAu(scene.bodies[i].kelvin, lum));
  });
  return config;
}

const SPACING_FN = {
  linear: [(d) => d, (v) => v],
  sqrt: [Math.sqrt, (v) => v * v],
  log: [Math.log, Math.exp],
};

/** A distance for a body dropped at `x`, between neighbors `prev` and `next` ({x, distance}). */
function distanceAt(prev, next, x, spacing) {
  const [to, from] = SPACING_FN[spacing] ?? SPACING_FN.log;
  if (prev && next) {
    const t = clamp((x - prev.x) / Math.max(next.x - prev.x, 1e-3), 0.06, 0.94);
    return round3(from(lerp(to(prev.distance), to(next.distance), t)));
  }
  if (prev) return round3(prev.distance * (1 + Math.max(0.12, (x - prev.x) / 260)));
  if (next) return round3(next.distance / (1 + Math.max(0.12, (next.x - x) / 260)));
  return 1;
}

/**
 * Moves body `from` to map position `x` (units): it takes its place in the
 * order of orbits, and (except with even spacing) gets a distance between
 * its new neighbors. `pin` fixes it at `x` exactly. Returns {config, index}.
 */
export function moveBody(config, scene, from, x, { pin = false } = {}) {
  const cfg = structuredClone(config);
  const spacing = cfg.orbit.spacing;
  if (spacing !== 'even') materializeDistances(cfg, scene);
  const [body] = cfg.bodies.splice(from, 1);
  const others = scene.bodies
    .map((b, i) => ({ x: b.x, i }))
    .filter((o) => o.i !== from)
    .map((o, k) => ({ x: o.x, distance: cfg.bodies[k].distance }));
  let at = others.findIndex((o) => o.x > x);
  if (at < 0) at = others.length;
  if (pin) body.x = round3(x);
  else delete body.x;
  if (spacing !== 'even') body.distance = distanceAt(others[at - 1], others[at], x, spacing);
  cfg.bodies.splice(at, 0, body);
  return { config: cfg, index: at };
}

/** Moves body `from` to list position `to` (the body list's drag and drop). */
export function reorderBody(config, scene, from, to) {
  if (from === to) return { config, index: from };
  const cfg = structuredClone(config);
  const spacing = cfg.orbit.spacing;
  if (spacing !== 'even') materializeDistances(cfg, scene);
  const [body] = cfg.bodies.splice(from, 1);
  const at = clamp(to, 0, cfg.bodies.length);
  const prev = cfg.bodies[at - 1];
  const next = cfg.bodies[at];
  delete body.x;
  if (spacing !== 'even') {
    const [toS, fromS] = SPACING_FN[spacing] ?? SPACING_FN.log;
    if (prev && next) body.distance = round3(fromS((toS(prev.distance) + toS(next.distance)) / 2));
    else if (prev) body.distance = round3(prev.distance * 1.5);
    else if (next) body.distance = round3(next.distance / 1.5);
  }
  cfg.bodies.splice(at, 0, body);
  return { config: cfg, index: at };
}

/** Moves moon `from` of planet `index` to list position `to`. */
export function reorderMoon(config, index, from, to) {
  const cfg = structuredClone(config);
  const moons = cfg.bodies[index].moons;
  const [m] = moons.splice(from, 1);
  moons.splice(clamp(to, 0, moons.length), 0, m);
  return cfg;
}

/** Signed arc length (units) of point (x, y) along the orbit of a planet at `px`. */
export function arcAt(scene, config, px, x, y) {
  const cx = scene.sun.x;
  const cy = scene.line_y;
  const r = px - cx;
  const aspect = config.orbit.aspect || 1;
  if (!(r > 0)) return (y - cy) / aspect;
  return Math.atan2((y - cy) / aspect, x - cx) * r;
}

/** Places moon `m` of planet `i` at arc length `s` (sets `distance` and `side`). */
export function placeMoon(config, i, m, s) {
  const cfg = structuredClone(config);
  const p = cfg.bodies[i];
  const moon = p.moons[m];
  const min = p.radius + moon.radius + 4;
  moon.side = s < 0 ? 'above' : 'below';
  moon.distance = round3(Math.max(min, Math.abs(s)));
  return cfg;
}

/** Name for the n-th planet of a system: "Eriadu IV". */
function planetName(config, n) {
  return `${config.name || 'Planet'} ${roman(n)}`;
}

/** Where a new body goes: past the last one. */
function nextOrbit(config, scene) {
  const lum = config.sun.luminosity ?? 1;
  const last = config.bodies.length - 1;
  if (last < 0) return { distance: round3(0.6 * Math.sqrt(lum)), index: 0 };
  const d = config.bodies[last].distance ?? kelvinToAu(scene.bodies[last].kelvin, lum);
  return { distance: round3(d * 1.6), index: last + 1 };
}

/** Adds a random planet (of `kind`, or one that fits the orbit) after the last body. */
export function addPlanet(engine, config, scene, kind = null) {
  const cfg = structuredClone(config);
  if (cfg.orbit.spacing !== 'even') materializeDistances(cfg, scene);
  const { distance, index } = nextOrbit(cfg, scene);
  const kelvin = auToKelvin(distance, cfg.sun.luminosity ?? 1);
  const p = engine.randomPlanet(newSeed(), kind, kelvin);
  p.type = 'planet';
  p.distance = distance;
  p.name = planetName(cfg, cfg.bodies.filter((b) => b.type === 'planet').length + 1);
  cfg.bodies.splice(index, 0, p);
  return { config: cfg, index };
}

/** Adds a random asteroid belt after the last body. */
export function addBelt(engine, config, scene) {
  const cfg = structuredClone(config);
  if (cfg.orbit.spacing !== 'even') materializeDistances(cfg, scene);
  const { distance, index } = nextOrbit(cfg, scene);
  const outer = auToKelvin(distance, cfg.sun.luminosity ?? 1) < 80;
  const belt = { type: 'belt', name: `${cfg.name || 'System'} Belt`, distance, ...engine.randomBelt(newSeed(), outer) };
  cfg.bodies.splice(index, 0, belt);
  return { config: cfg, index };
}

/** Adds a random moon to planet `i`. */
export function addMoon(engine, config, scene, i, kind = null) {
  const cfg = structuredClone(config);
  const p = cfg.bodies[i];
  const m = engine.randomMoon(newSeed(), kind, p.kind, p.radius, scene.bodies[i].kelvin);
  p.moons = [...(p.moons ?? []), m];
  return { config: cfg, moon: p.moons.length - 1 };
}

export function duplicateBody(config, i) {
  const cfg = structuredClone(config);
  const copy = structuredClone(cfg.bodies[i]);
  copy.seed = newSeed();
  copy.locked = false;
  if (copy.name) copy.name = `${copy.name} (copy)`;
  delete copy.x;
  if (copy.distance > 0) copy.distance = round3(copy.distance * 1.15);
  for (const m of copy.moons ?? []) m.seed = newSeed();
  cfg.bodies.splice(i + 1, 0, copy);
  return { config: cfg, index: i + 1 };
}

export function removeBody(config, i) {
  const cfg = structuredClone(config);
  cfg.bodies.splice(i, 1);
  return cfg;
}

export function removeMoon(config, i, m) {
  const cfg = structuredClone(config);
  cfg.bodies[i].moons.splice(m, 1);
  return cfg;
}

/** Fields kept when a body gets a new look: its place, size and orientation. */
// A new look keeps how far the world is destroyed.
const KEEP_ON_LOOK = ['type', 'name', 'radius', 'x', 'distance', 'label', 'highlight', 'locked', 'moons', 'side', 'tilt', 'inclination', 'ruin'];

function keep(entry, look, keys = KEEP_ON_LOOK) {
  const out = { ...look };
  for (const k of keys) if (entry[k] !== undefined) out[k] = entry[k];
  if (entry.rings && !look.rings) out.rings = entry.rings;
  return out;
}

/** Same kind, new colors and terrain (moons, size and rings stay). */
export function rerollLook(engine, entry, kelvin, seed = newSeed()) {
  return keep(entry, engine.randomLook(seed, entry.kind, kelvin));
}

/** A new world for this orbit: kind, size, look and moons (name and place stay). */
export function newWorld(engine, entry, kelvin, seed = newSeed()) {
  const p = engine.randomPlanet(seed, null, kelvin);
  return { ...p, type: 'planet', name: entry.name, x: entry.x, distance: entry.distance, label: entry.label, highlight: entry.highlight, locked: entry.locked };
}

/** A new moon in the same place. */
export function newMoon(engine, moon, host, kelvin, seed = newSeed()) {
  const m = engine.randomMoon(seed, null, host.kind, host.radius, kelvin);
  return { ...m, name: moon.name, distance: moon.distance, side: moon.side, label: moon.label };
}

/** Switches to another kind's preset, keeping seed, place and orientation. */
export function changeKind(engine, entry, kind, isMoon = false) {
  const look = engine.preset(kind);
  look.seed = entry.seed;
  look.rotation = entry.rotation ?? look.rotation;
  const out = keep(entry, look);
  if (!isMoon) {
    const giant = engine.kind(kind)?.giant;
    if (giant && out.radius < 34) out.radius = 46;
    if (!giant && engine.kind(entry.kind)?.giant && out.radius > 40) out.radius = 28;
  }
  if (!look.rings && engine.kind(entry.kind)?.giant && !engine.kind(kind)?.giant) delete out.rings;
  return out;
}

/** Applies a saved look (preset) to a planet or moon, keeping place, size and seed. */
export function applyLook(entry, look) {
  return keep(entry, { ...structuredClone(look), seed: entry.seed });
}

/** Global style kept when the whole system is re-rolled. */
const STYLE_KEYS = ['width', 'height', 'supersample', 'dither', 'lighting', 'orbit', 'text', 'title', 'subtitle'];

/**
 * A new random system that keeps the map's style (size, lighting, lines,
 * color adjustments) and every locked body, which stays in the same
 * temperature zone around the new star. Body sizes come with the new system
 * (planets ×1.25, moons ×1.55 by default): it was fitted to the map with them.
 */
export function randomizeSystem(engine, config, scene, seed = newSeed()) {
  const rnd = engine.randomSystem(seed);
  for (const k of STYLE_KEYS) if (config[k] !== undefined) rnd[k] = structuredClone(config[k]);
  if (config.adjust) {
    const { planet_size, moon_size } = rnd.adjust;
    rnd.adjust = { ...structuredClone(config.adjust), planet_size, moon_size };
  }
  rnd.orbit.spacing = 'log';
  const lum0 = config.sun.luminosity ?? 1;
  const lum1 = rnd.sun.luminosity ?? 1;
  const kept = config.bodies
    .map((b, i) => [b, i])
    .filter(([b]) => b.locked)
    .map(([b, i]) => {
      const c = structuredClone(b);
      const d = c.distance > 0 ? c.distance : kelvinToAu(scene.bodies[i].kelvin, lum0);
      c.distance = round3(d * Math.sqrt(lum1 / lum0));
      delete c.x;
      return c;
    });
  if (kept.length) {
    const near = (d) => kept.some((k) => Math.abs(Math.log((d || 1) / k.distance)) < 0.28);
    rnd.bodies = rnd.bodies.filter((b) => !near(b.distance)).concat(kept);
    rnd.bodies.sort((a, b) => (a.distance ?? 0) - (b.distance ?? 0));
  }
  return rnd;
}

/** New looks for every unlocked planet and moon (kinds, sizes and places stay). */
export function rerollAllLooks(engine, config, scene) {
  const cfg = structuredClone(config);
  cfg.bodies.forEach((b, i) => {
    if (b.type !== 'planet' || b.locked) return;
    const kelvin = scene.bodies[i].kelvin;
    const moons = (b.moons ?? []).map((m) => rerollLook(engine, m, kelvin));
    cfg.bodies[i] = { ...rerollLook(engine, b, kelvin), moons };
  });
  return cfg;
}

/** New names for the system, its sector and its bodies. */
export function rerollNames(engine, config) {
  const cfg = structuredClone(config);
  const old = cfg.name;
  cfg.name = engine.randomName(newSeed());
  cfg.sector = engine.randomName(newSeed());
  let n = 0;
  for (const b of cfg.bodies) {
    if (b.locked) continue;
    if (b.type === 'planet') {
      n++;
      b.name = b.name === old ? cfg.name : planetName(cfg, n);
    } else if (b.name?.startsWith(old)) {
      b.name = cfg.name + b.name.slice(old.length);
    }
  }
  return cfg;
}

/** An empty system: a random star and background, no bodies. */
export function emptySystem(engine, base) {
  const cfg = structuredClone(base ?? engine.defaults.system);
  cfg.seed = newSeed();
  cfg.name = engine.randomName(newSeed());
  cfg.sector = engine.randomName(newSeed());
  cfg.sun = engine.randomStar(newSeed());
  cfg.background = engine.randomBackground(newSeed(), cfg.background);
  cfg.orbit.spacing = 'log';
  cfg.bodies = [];
  return cfg;
}

/** The body or moon a selection points at, or null. */
export function selected(config, sel) {
  if (!sel) return null;
  if (sel.type === 'body') return config.bodies[sel.index] ?? null;
  if (sel.type === 'moon') return config.bodies[sel.index]?.moons?.[sel.moon] ?? null;
  if (sel.type === 'sun') return config.sun;
  return null;
}

/** The config path of a selection: `bodies[2]`, `bodies[2].moons[0]`, `sun`. */
export function pathOf(sel) {
  if (sel?.type === 'body') return `bodies[${sel.index}]`;
  if (sel?.type === 'moon') return `bodies[${sel.index}].moons[${sel.moon}]`;
  if (sel?.type === 'sun') return 'sun';
  return '';
}

export function sameSelection(a, b) {
  return a?.type === b?.type && a?.index === b?.index && a?.moon === b?.moon;
}
