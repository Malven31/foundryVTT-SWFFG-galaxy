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

/**
 * The galaxy's systems from normalized (and possibly enriched) entries:
 * {[id]: {n, s, ss, r, g, x, y, ind?, sw?}}.
 */
export function buildSystems(entries, { masterSeed }) {
  assignIds(entries);
  placeSystems(entries, masterSeed);
  const systems = {};
  for (const e of entries) {
    const rec = { n: e.name, s: e.sector, ss: e.subsector, r: e.region, g: e.grid, x: round(e.x), y: round(e.y) };
    if (e.independent) rec.ind = 1;
    if (e.sw) rec.sw = e.sw;
    systems[e.id] = rec;
  }
  return systems;
}
