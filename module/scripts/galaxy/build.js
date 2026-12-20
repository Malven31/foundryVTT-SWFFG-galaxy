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
 * A smooth density of systems (counts interpolated between square centers),
 * and its peak around a square: random positions follow it, so a crowded
 * square thins out toward empty neighbours instead of ending in a hard edge.
 */
function densityField(entries) {
  const counts = new Map();
  for (const e of entries) {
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
  const peak = (col, row) => {
    let p = 0;
    for (let dc = -1; dc <= 1; dc++) for (let dr = -1; dr <= 1; dr++) p = Math.max(p, countAt(col + dc, row + dr));
    return p;
  };
  return { density, peak };
}

const byId = (a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

/**
 * First guesses inside each square: the SWGalacticMap position when known,
 * else a seeded random one kept away from its neighbours, following the
 * density. The routes line up from these; then `groupBySector` places the
 * systems for good. Deterministic for a given master seed and list.
 */
export function placeSystems(entries, masterSeed) {
  const bySquare = new Map();
  for (const e of entries) {
    if (!bySquare.has(e.grid)) bySquare.set(e.grid, []);
    bySquare.get(e.grid).push(e);
  }
  const { density, peak: peakAt } = densityField(entries);
  for (const list of bySquare.values()) {
    const { col, row } = list[0];
    const peak = peakAt(col, row);
    list.sort(byId);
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

const CELLS = 20; // territory raster: cells per square side
const SITE_EDGE = 0.04; // a sector's site stays this far inside its square
const RELAX_STEPS = 80;
const PULL_STEP = 0.04; // grid squares: the most a site moves toward its kin in one step
const SHARE_STEPS = 150;

/**
 * Keeps sectors whole: sectors do not overlap, but the appendix only gives a
 * system's grid square, where up to a dozen sectors meet. Each square is
 * shared among the sectors listed in it, each taking room for its number of
 * systems; a sector's share lies toward its shares in the neighbouring
 * squares, so that a sector spreads over its squares in one piece.
 *
 * Each (square, sector) has a site, pulled toward the same sector's sites in
 * the neighbouring squares and toward its anchored systems, pushed away from
 * the other sites of its square. The square is then split among its sectors,
 * each part lying around its site and anchored systems and sized for its
 * share ([shareSquare]). Every system not anchored is placed in its sector's
 * part, kept away from its neighbours and following the density. `anchored`
 * (ids): positions that
 * stay, the GM's, the systems of the major routes and the famous ones.
 * Deterministic for a given master seed and list.
 */
export function groupBySector(entries, masterSeed, anchored = new Set()) {
  const squares = new Map();
  for (const e of entries) {
    const key = `${e.col},${e.row}`;
    if (!squares.has(key)) squares.set(key, { key, col: e.col, row: e.row, groups: new Map(), entries: [] });
    const sq = squares.get(key);
    sq.entries.push(e);
    const sector = e.sector || '';
    if (!sq.groups.has(sector)) sq.groups.set(sector, { sector, col: e.col, row: e.row, n: 0, anchors: [], kin: [] });
    const g = sq.groups.get(sector);
    g.n++;
    if (anchored.has(e.id)) g.anchors.push(e);
  }

  // Sites: a seeded start, then relaxed.
  const bySector = new Map();
  for (const sq of squares.values()) {
    for (const g of sq.groups.values()) {
      const rand = mulberry32(hashSeed(`${masterSeed}|sector|${sq.key}|${g.sector}`));
      g.x = sq.col + 0.25 + 0.5 * rand();
      g.y = sq.row + 0.25 + 0.5 * rand();
      if (!g.sector) continue; // systems without a sector form no whole
      if (!bySector.has(g.sector)) bySector.set(g.sector, []);
      bySector.get(g.sector).push(g);
    }
  }
  for (const list of bySector.values()) {
    for (const g of list) g.kin = list.filter((o) => o !== g && Math.abs(o.col - g.col) <= 1 && Math.abs(o.row - g.row) <= 1);
  }
  for (let step = 0; step < RELAX_STEPS; step++) {
    for (const sq of squares.values()) {
      const groups = [...sq.groups.values()];
      const room = 0.8 / Math.sqrt(groups.length); // wanted spacing between the sites of a square
      for (const g of groups) {
        let ax = 0;
        let ay = 0;
        let aw = 0;
        for (const o of g.kin) {
          ax += o.x;
          ay += o.y;
          aw += 1;
        }
        for (const a of g.anchors) {
          ax += a.x * 4;
          ay += a.y * 4;
          aw += 4;
        }
        // A gentle pull (capped), so that the push keeps the sites apart.
        let dx = aw ? (ax / aw - g.x) * 0.3 : 0;
        let dy = aw ? (ay / aw - g.y) * 0.3 : 0;
        const pull = Math.hypot(dx, dy);
        if (pull > PULL_STEP) {
          dx *= PULL_STEP / pull;
          dy *= PULL_STEP / pull;
        }
        for (const o of groups) {
          if (o === g) continue;
          const vx = g.x - o.x;
          const vy = g.y - o.y;
          const d = Math.hypot(vx, vy) || 1e-6;
          if (d < room) {
            const push = (room - d) * 0.25;
            dx += (vx / d) * push;
            dy += (vy / d) * push;
          }
        }
        g.nx = clamp(g.x + dx, sq.col + SITE_EDGE, sq.col + 1 - SITE_EDGE);
        g.ny = clamp(g.y + dy, sq.row + SITE_EDGE, sq.row + 1 - SITE_EDGE);
      }
    }
    for (const sq of squares.values()) {
      for (const g of sq.groups.values()) {
        g.x = g.nx;
        g.y = g.ny;
      }
    }
  }

  const { density, peak: peakAt } = densityField(entries);
  for (const sq of squares.values()) {
    const groups = [...sq.groups.values()];
    const cellsOf = shareSquare(sq, groups);
    const peak = peakAt(sq.col, sq.row);
    const taken = [];
    for (const e of sq.entries) if (anchored.has(e.id)) taken.push([e.x, e.y]);
    const gap = Math.min(MIN_GAP, 0.6 / Math.sqrt(sq.entries.length));
    const list = sq.entries.filter((e) => !anchored.has(e.id)).sort(byId);
    // Only cells inside the margin: clamped there, points would line up along it.
    const inside = (c) => {
      const u = ((c % CELLS) + 0.5) / CELLS;
      const v = (Math.floor(c / CELLS) + 0.5) / CELLS;
      return u >= MARGIN && u <= 1 - MARGIN && v >= MARGIN && v <= 1 - MARGIN;
    };
    for (const e of list) {
      const all = cellsOf.get(e.sector || '');
      const within = all.filter(inside);
      const cells = within.length ? within : all;
      const rand = mulberry32(hashSeed(`${masterSeed}|pos|${e.id}`));
      // A candidate in the sector's part, drawn from the density.
      const candidate = () => {
        let x = 0;
        let y = 0;
        for (let k = 0; k < 40; k++) {
          const c = cells[Math.floor(rand() * cells.length)];
          x = sq.col + ((c % CELLS) + rand()) / CELLS;
          y = sq.row + (Math.floor(c / CELLS) + rand()) / CELLS;
          const off = x < sq.col + MARGIN || x > sq.col + 1 - MARGIN || y < sq.row + MARGIN || y > sq.row + 1 - MARGIN;
          if (!off && rand() <= (density(x, y) / peak) ** SHARPNESS) break;
        }
        return [clamp(x, sq.col + MARGIN, sq.col + 1 - MARGIN), clamp(y, sq.row + MARGIN, sq.row + 1 - MARGIN)];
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

/**
 * Splits a square among its sectors' groups, each taking cells of the
 * raster for its share of the square's systems: a cell goes to the group
 * whose site (or anchored system) is nearest, less the group's weight, so
 * that each part is compact around its sites. The weights grow or shrink until
 * the shares are met, each with its own step, halved whenever it overshoots
 * (sites close together make a part swing from tiny to huge). Returns
 * sector -> [cell indexes] (never empty).
 */
function shareSquare(sq, groups) {
  const total = CELLS * CELLS;
  const out = new Map();
  if (groups.length === 1) {
    out.set(groups[0].sector, Array.from({ length: total }, (_, c) => c));
    return out;
  }
  const n = groups.reduce((a, g) => a + g.n, 0);
  const sites = groups.flatMap((g, k) => [[g.x, g.y, k], ...g.anchors.map((a) => [a.x, a.y, k])]);
  const centers = Array.from({ length: total }, (_, c) => [sq.col + ((c % CELLS) + 0.5) / CELLS, sq.row + (Math.floor(c / CELLS) + 0.5) / CELLS]);
  const weight = new Float64Array(groups.length);
  const step = new Float64Array(groups.length).fill(0.05);
  const before = new Float64Array(groups.length);
  const owner = new Int32Array(total);
  const assign = () => {
    const area = new Float64Array(groups.length);
    for (let c = 0; c < total; c++) {
      const [cx, cy] = centers[c];
      let best = 0;
      let bestD = Infinity;
      for (const [x, y, k] of sites) {
        const d = (cx - x) ** 2 + (cy - y) ** 2 - weight[k];
        if (d < bestD) {
          bestD = d;
          best = k;
        }
      }
      owner[c] = best;
      area[best]++;
    }
    return area;
  };
  for (let i = 0; i < SHARE_STEPS; i++) {
    const area = assign();
    let worst = 0;
    for (let k = 0; k < groups.length; k++) {
      const miss = groups[k].n / n - area[k] / total;
      worst = Math.max(worst, Math.abs(miss) * total);
      if (miss * before[k] < 0) step[k] *= 0.5;
      else step[k] = Math.min(0.5, step[k] * 1.2);
      weight[k] += step[k] * miss;
      before[k] = miss;
    }
    if (worst <= 2) break; // within two cells everywhere
  }
  assign();
  groups.forEach((g) => out.set(g.sector, []));
  for (let c = 0; c < total; c++) out.get(groups[owner[c]].sector).push(c);
  // A group squeezed out keeps the cell under its site.
  for (const g of groups) {
    if (out.get(g.sector).length) continue;
    const i = clamp(Math.floor((g.x - sq.col) * CELLS), 0, CELLS - 1);
    const j = clamp(Math.floor((g.y - sq.row) * CELLS), 0, CELLS - 1);
    out.get(g.sector).push(j * CELLS + i);
  }
  return out;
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
 * {[id]: {n, s, ss, r, g, x, y, ind?, sw?, o?, p?}}. `fixed` ({id: {x, y}})
 * are positions the GM set, and `official` ({id: [x, y]}) the positions
 * measured on the published map (data/positions.json); both stay. `routes`
 * (lists of ids) line their other systems up. Then the systems are grouped by
 * sector ([groupBySector]): only the GM's and the official positions, the
 * systems of the routes and the `landmarks` (ids of famous systems, which
 * keep their SWGalacticMap position) stay where they are. `o` marks an
 * official position, `p` a SWGalacticMap position kept. SWGalacticMap places
 * the other systems in their square regardless of their sector, so those
 * positions are not kept.
 */
export function buildSystems(entries, { masterSeed, routes = [], fixed = {}, official = {}, landmarks = [] }) {
  assignIds(entries);
  placeSystems(entries, masterSeed);
  const reliable = [];
  const keep = [];
  const measured = new Set();
  for (const e of entries) {
    const f = fixed[e.id];
    const o = official[e.id];
    if (f) {
      [e.x, e.y] = [f.x, f.y];
      keep.push(e.id);
    } else if (o) {
      [e.x, e.y] = o;
      measured.add(e.id);
    }
    if (f || o || e.sub) reliable.push(e.id);
  }
  const trusted = alignOnRoutes(entries, routes, reliable, [...keep, ...measured]);
  const famous = new Set(landmarks);
  const anchored = new Set([...keep, ...measured, ...routes.flat()]);
  for (const e of entries) if (e.sub && famous.has(e.id)) anchored.add(e.id);
  groupBySector(entries, masterSeed, anchored);
  const systems = {};
  for (const e of entries) {
    const rec = { n: e.name, s: e.sector, ss: e.subsector, r: e.region, g: e.grid, x: round(e.x), y: round(e.y) };
    if (e.independent) rec.ind = 1;
    if (e.sw) rec.sw = e.sw;
    if (measured.has(e.id)) rec.o = 1;
    else if (e.sub && trusted.has(e.id) && anchored.has(e.id) && !keep.includes(e.id)) rec.p = 1;
    systems[e.id] = rec;
  }
  return systems;
}
