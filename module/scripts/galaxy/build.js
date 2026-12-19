// Turns imported entries into galaxy systems: stable ids, seeds and positions.
//
// Coordinates are in grid squares: x from the left edge of column A, y from
// the top edge of row 1. Square L-9 spans x 11..12, y 8..9.
//
// No Foundry dependency (also runs under Node for tests).

import { slugify } from '../import/appendix.js';

/** A 53-bit hash of a string (cyrb53): stable across runs and browsers. */
export function hashSeed(str, salt = 0) {
  let h1 = 0xdeadbeef ^ salt;
  let h2 = 0x41c6ce57 ^ salt;
  for (let i = 0; i < str.length; i++) {
    const ch = str.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 2654435761);
    h2 = Math.imul(h2 ^ ch, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return 4294967296 * (2097151 & h2) + (h1 >>> 0);
}

/** The generator seed of a system: from the galaxy's master seed and its id. */
export const systemSeed = (masterSeed, id) => hashSeed(`${masterSeed}|${id}`) || 1;

/** A small seeded random generator (mulberry32): returns floats in [0, 1). */
export function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Stable ids: the name's slug, plus the grid square when slugs collide. */
export function assignIds(entries) {
  const count = new Map();
  for (const e of entries) count.set(slugify(e.name), (count.get(slugify(e.name)) ?? 0) + 1);
  const used = new Set();
  for (const e of entries) {
    const base = slugify(e.name);
    let id = count.get(base) > 1 ? `${base}-${e.grid.toLowerCase()}` : base;
    // Same name twice in the same square (not in the appendix, but cheap to guard).
    for (let i = 2; used.has(id); i++) id = `${base}-${e.grid.toLowerCase()}-${i}`;
    used.add(id);
    e.id = id;
  }
  return entries;
}

const MARGIN = 0.07; // keep dots off the square's edges
const MIN_GAP = 0.05; // in squares; relaxed when a square is crowded
const SHARPNESS = 1.5; // how strongly random positions follow the density

/**
 * Positions inside each square: the SWGalacticMap position when known, else
 * a seeded random one kept away from its neighbours. Random positions follow
 * a smooth density (system counts interpolated between square centers), so a
 * crowded square thins out toward empty neighbours instead of ending in a hard
 * edge. Deterministic for a given master seed and list.
 */
export function placeSystems(entries, masterSeed) {
  const bySquare = new Map();
  const counts = new Map();
  for (const e of entries) {
    if (!bySquare.has(e.grid)) bySquare.set(e.grid, []);
    bySquare.get(e.grid).push(e);
    const key = `${e.col},${e.row}`;
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const countAt = (c, r) => counts.get(`${c},${r}`) ?? 0;
  const density = (x, y) => {
    const cx = x - 0.5;
    const cy = y - 0.5;
    const i = Math.floor(cx);
    const j = Math.floor(cy);
    const fx = cx - i;
    const fy = cy - j;
    const top = countAt(i, j) * (1 - fx) + countAt(i + 1, j) * fx;
    const bottom = countAt(i, j + 1) * (1 - fx) + countAt(i + 1, j + 1) * fx;
    return top * (1 - fy) + bottom * fy;
  };
  for (const list of bySquare.values()) {
    const { col, row } = list[0];
    let peak = 0;
    for (let dc = -1; dc <= 1; dc++) for (let dr = -1; dr <= 1; dr++) peak = Math.max(peak, countAt(col + dc, row + dr));
    list.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
    const taken = [];
    for (const e of list) {
      if (e.sub) {
        e.x = e.col + e.sub.x;
        e.y = e.row + e.sub.y;
        taken.push([e.x, e.y]);
      }
    }
    const gap = Math.min(MIN_GAP, 0.6 / Math.sqrt(list.length));
    for (const e of list) {
      if (e.sub) continue;
      const rand = mulberry32(hashSeed(`${masterSeed}|pos|${e.id}`));
      // A candidate drawn from the density (rejection sampling).
      const candidate = () => {
        let x = 0;
        let y = 0;
        for (let k = 0; k < 40; k++) {
          x = e.col + MARGIN + rand() * (1 - 2 * MARGIN);
          y = e.row + MARGIN + rand() * (1 - 2 * MARGIN);
          if (rand() <= (density(x, y) / peak) ** SHARPNESS) break;
        }
        return [x, y];
      };
      let best = null;
      let bestDist = -1;
      for (let i = 0; i < 24; i++) {
        const [x, y] = candidate();
        let d = Infinity;
        for (const [tx, ty] of taken) d = Math.min(d, Math.hypot(tx - x, ty - y));
        if (d >= gap) {
          best = [x, y];
          break;
        }
        if (d > bestDist) {
          bestDist = d;
          best = [x, y];
        }
      }
      [e.x, e.y] = best;
      taken.push(best);
    }
  }
  return entries;
}

const round = (v) => Math.round(v * 1000) / 1000;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const SHARP = (100 * Math.PI) / 180; // a route turning more than this at a system doubles back

/** How much a line turns at `q`, coming from `p` and going on to `n` (radians, 0..π). */
function turnAt(p, q, n) {
  const d = Math.abs(Math.atan2(n.y - q.y, n.x - q.x) - Math.atan2(q.y - p.y, q.x - p.x));
  return d > Math.PI ? 2 * Math.PI - d : d;
}

/**
 * Puts the systems of each route on its line, as on the published map. A
 * member whose position is a guess (not in `reliable`) moves onto the
 * straight line between the nearest reliable members on either side (or the
 * route's ends), in order and spaced as their guessed positions were, then is
 * kept inside its own square. A system on several routes follows the first
 * one; later routes then pass through it.
 *
 * `reliable` positions come from SWGalacticMap (Legends), which does not
 * always agree with the published map: where one makes a route double back,
 * it is treated as a guess too, the worst first, until no route does. Route
 * ends, junctions and the positions in `keep` (set by the GM) always stay.
 * Mutates the entries; returns the ids whose positions stayed reliable.
 */
export function alignOnRoutes(entries, routes, reliable, keep = []) {
  const byId = new Map(entries.map((e) => [e.id, e]));
  const lists = routes.map((ids) => ids.map((id) => byId.get(id)).filter(Boolean)).filter((m) => m.length >= 3);
  const original = new Map();
  const onRoutes = new Map(); // id -> number of routes through it
  for (const members of lists) {
    for (const e of members) {
      original.set(e.id, [e.x, e.y]);
      onRoutes.set(e.id, (onRoutes.get(e.id) ?? 0) + 1);
    }
  }
  const trusted = new Set(reliable);
  const kept = new Set(keep);
  for (let pass = 0; pass <= original.size; pass++) {
    for (const [id, [x, y]] of original) Object.assign(byId.get(id), { x, y });
    lineUp(lists, trusted);
    let worst = null;
    let worstTurn = SHARP;
    for (const members of lists) {
      for (let i = 1; i < members.length - 1; i++) {
        const e = members[i];
        if (!trusted.has(e.id) || kept.has(e.id) || onRoutes.get(e.id) > 1) continue;
        const turn = turnAt(members[i - 1], e, members[i + 1]);
        if (turn > worstTurn) [worst, worstTurn] = [e.id, turn];
      }
    }
    if (!worst) break;
    trusted.delete(worst);
  }
  return trusted;
}

/** One pass of alignOnRoutes: places the members not in `trusted`. */
function lineUp(lists, trusted) {
  const placed = new Set(trusted);
  for (const members of lists) {
    const last = members.length - 1;
    const anchor = members.map((e, i) => i === 0 || i === last || placed.has(e.id));
    let from = 0;
    for (let to = 1; to <= last; to++) {
      if (!anchor[to]) continue;
      const a = members[from];
      const b = members[to];
      // Where each one in between lies along the guessed path, from 0 to 1.
      const steps = [0];
      for (let k = from + 1; k <= to; k++) {
        const p = members[k - 1];
        const q = members[k];
        steps.push(steps.at(-1) + Math.hypot(q.x - p.x, q.y - p.y));
      }
      const total = steps.at(-1) || 1;
      for (let k = from + 1; k < to; k++) {
        const e = members[k];
        const f = steps[k - from] / total;
        e.x = clamp(a.x + (b.x - a.x) * f, e.col + MARGIN, e.col + 1 - MARGIN);
        e.y = clamp(a.y + (b.y - a.y) * f, e.row + MARGIN, e.row + 1 - MARGIN);
      }
      from = to;
    }
    for (const e of members) placed.add(e.id);
  }
}

/**
 * The galaxy's systems from normalized (and possibly enriched) entries:
 * {[id]: {n, s, ss, r, g, x, y, ind?, sw?, p?}}. `p` marks a position from
 * SWGalacticMap. `routes` (lists of ids) line their systems up; `fixed`
 * ({id: {x, y}}) are positions the GM set, which stay.
 */
export function buildSystems(entries, { masterSeed, routes = [], fixed = {} }) {
  assignIds(entries);
  placeSystems(entries, masterSeed);
  const reliable = [];
  const keep = [];
  for (const e of entries) {
    const f = fixed[e.id];
    if (f) {
      [e.x, e.y] = [f.x, f.y];
      keep.push(e.id);
    }
    if (f || e.sub) reliable.push(e.id);
  }
  const trusted = alignOnRoutes(entries, routes, reliable, keep);
  const systems = {};
  for (const e of entries) {
    const rec = { n: e.name, s: e.sector, ss: e.subsector, r: e.region, g: e.grid, x: round(e.x), y: round(e.y) };
    if (e.independent) rec.ind = 1;
    if (e.sw) rec.sw = e.sw;
    if (e.sub && trusted.has(e.id)) rec.p = 1;
    systems[e.id] = rec;
  }
  return systems;
}
