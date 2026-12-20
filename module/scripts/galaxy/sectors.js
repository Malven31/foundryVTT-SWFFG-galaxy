// Sector borders, computed from the systems of each sector: every point of
// the map within REACH of a system belongs to the nearest one's sector; the
// borders are the lines where that changes, smoothed. Systems without a
// sector claim nothing. The GM reshapes a sector by moving systems or
// changing their sector (homebrew sectors are new names). Players know
// sectors one by one (knowledge.js, 'sectors', keyed by sectorKey).
//
// No Foundry dependency (also runs under Node for tests).

import { slugify } from '../import/appendix.js';

const CELL = 0.04; // grid squares per cell of the raster
const REACH = 0.45; // grid squares: how far a system's sector reaches
const SMOOTHING = 2; // corner-cutting passes
const SIMPLIFY = 0.25; // cells: points closer than this to the line are dropped

/** A sector's key in flags: its name's slug. */
export const sectorKey = (name) => slugify(name ?? '');

/**
 * The sector borders of `systems` ({id: {s, x, y}}, grid squares):
 *   borders: [{a, b, pts}], a and b the sector keys on either side ('' for
 *            none, a < b), pts the line [[x, y]] in grid squares;
 *   sectors: {key: {name, x, y, n}}, each sector's name, label point (the
 *            mean of its systems) and system count.
 */
export function sectorBorders(systems, { cell = CELL, reach = REACH } = {}) {
  const names = [];
  const index = new Map();
  const points = [];
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const s of Object.values(systems)) {
    if (!s.s) continue;
    const key = sectorKey(s.s);
    if (!key) continue;
    if (!index.has(key)) {
      index.set(key, names.length);
      names.push({ key, name: s.s, x: 0, y: 0, n: 0 });
    }
    const k = index.get(key);
    const sec = names[k];
    sec.x += s.x;
    sec.y += s.y;
    sec.n++;
    points.push([s.x, s.y, k]);
    x0 = Math.min(x0, s.x);
    y0 = Math.min(y0, s.y);
    x1 = Math.max(x1, s.x);
    y1 = Math.max(y1, s.y);
  }
  const sectors = {};
  for (const sec of names) sectors[sec.key] = { name: sec.name, x: sec.x / sec.n, y: sec.y / sec.n, n: sec.n };
  if (!points.length) return { borders: [], sectors };

  // The raster: each cell takes the sector of the nearest system in reach.
  const ox = x0 - reach - cell;
  const oy = y0 - reach - cell;
  const W = Math.ceil((x1 + reach + cell - ox) / cell);
  const H = Math.ceil((y1 + reach + cell - oy) / cell);
  const label = new Int32Array(W * H).fill(-1);
  const dist = new Float32Array(W * H).fill(Infinity);
  const r2 = reach * reach;
  const span = Math.ceil(reach / cell);
  for (const [x, y, k] of points) {
    const ci = Math.floor((x - ox) / cell);
    const cj = Math.floor((y - oy) / cell);
    for (let j = Math.max(0, cj - span); j <= Math.min(H - 1, cj + span); j++) {
      const dy = oy + (j + 0.5) * cell - y;
      for (let i = Math.max(0, ci - span); i <= Math.min(W - 1, ci + span); i++) {
        const dx = ox + (i + 0.5) * cell - x;
        const d = dx * dx + dy * dy;
        const c = j * W + i;
        if (d <= r2 && d < dist[c]) {
          dist[c] = d;
          label[c] = k;
        }
      }
    }
  }
  const at = (i, j) => (i < 0 || j < 0 || i >= W || j >= H ? -1 : label[j * W + i]);

  // Edges between cells of different sectors, grouped by the pair. A vertex
  // (i, j) is the corner at the top left of cell (i, j).
  const groups = new Map(); // "a,b" -> [[v1, v2]]
  const vid = (i, j) => j * (W + 1) + i;
  const add = (p, q, v1, v2) => {
    if (p === q) return;
    const key = p < q ? `${p},${q}` : `${q},${p}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push([v1, v2]);
  };
  for (let j = 0; j < H; j++) for (let i = 0; i <= W; i++) add(at(i - 1, j), at(i, j), vid(i, j), vid(i, j + 1));
  for (let j = 0; j <= H; j++) for (let i = 0; i < W; i++) add(at(i, j - 1), at(i, j), vid(i, j), vid(i + 1, j));

  const toGrid = (v) => [ox + (v % (W + 1)) * cell, oy + Math.floor(v / (W + 1)) * cell];
  const borders = [];
  for (const [pair, edges] of groups) {
    const [p, q] = pair.split(',').map(Number);
    const a = p < 0 ? '' : names[p].key;
    const b = names[q].key;
    for (const chain of chains(edges)) {
      const pts = simplify(smooth(chain.points.map(toGrid), chain.closed), SIMPLIFY * cell);
      borders.push({ a, b, pts });
    }
  }
  return { borders, sectors };
}

/**
 * Joins edges ([[v1, v2]]) into lines: open ones run between vertices where
 * the border meets others (not two edges), closed ones loop. Returns
 * [{points: [vertex ids], closed}].
 */
export function chains(edges) {
  const at = new Map(); // vertex -> edge indexes
  edges.forEach(([v1, v2], e) => {
    for (const v of [v1, v2]) {
      if (!at.has(v)) at.set(v, []);
      at.get(v).push(e);
    }
  });
  const used = new Uint8Array(edges.length);
  const out = [];
  const walk = (start, first) => {
    const points = [start];
    let v = start;
    let e = first;
    while (e !== undefined && !used[e]) {
      used[e] = 1;
      const [v1, v2] = edges[e];
      v = v1 === v ? v2 : v1;
      points.push(v);
      const next = at.get(v);
      if (next.length !== 2) break;
      e = next[0] === e ? next[1] : next[0];
    }
    return points;
  };
  for (const [v, list] of at) {
    if (list.length === 2) continue;
    for (const e of list) if (!used[e]) out.push({ points: walk(v, e), closed: false });
  }
  for (let e = 0; e < edges.length; e++) {
    if (used[e]) continue;
    const points = walk(edges[e][0], e);
    out.push({ points, closed: true });
  }
  return out;
}

/** Cuts the corners of a line (Chaikin), `passes` times, keeping an open line's ends. */
export function smooth(pts, closed, passes = SMOOTHING) {
  let line = pts;
  for (let pass = 0; pass < passes; pass++) {
    if (line.length < 3) return line;
    const out = closed ? [] : [line[0]];
    const n = line.length;
    const last = closed ? n : n - 1;
    for (let i = 0; i < last; i++) {
      const [ax, ay] = line[i];
      const [bx, by] = line[(i + 1) % n];
      out.push([ax * 0.75 + bx * 0.25, ay * 0.75 + by * 0.25], [ax * 0.25 + bx * 0.75, ay * 0.25 + by * 0.75]);
    }
    if (closed) out.push(out[0]);
    else out.push(line[n - 1]);
    line = out;
  }
  return line;
}

/**
 * Drops points within `eps` of the line through their neighbours
 * (Ramer–Douglas–Peucker). A loop (ending where it starts) is cut in two at
 * its farthest point from the start first: measured from a line between
 * two equal ends, it would shrink to nothing.
 */
export function simplify(pts, eps) {
  if (pts.length < 3) return pts;
  const [sx, sy] = pts[0];
  const [ex, ey] = pts[pts.length - 1];
  if (sx === ex && sy === ey) {
    let far = 1;
    let farD = -1;
    for (let i = 1; i < pts.length - 1; i++) {
      const d = Math.hypot(pts[i][0] - sx, pts[i][1] - sy);
      if (d > farD) {
        farD = d;
        far = i;
      }
    }
    if (farD <= 0) return pts;
    return [...simplify(pts.slice(0, far + 1), eps), ...simplify(pts.slice(far), eps).slice(1)];
  }
  const keep = new Uint8Array(pts.length);
  keep[0] = keep[pts.length - 1] = 1;
  const stack = [[0, pts.length - 1]];
  while (stack.length) {
    const [s, e] = stack.pop();
    const [ax, ay] = pts[s];
    const [bx, by] = pts[e];
    const dx = bx - ax;
    const dy = by - ay;
    const len = Math.hypot(dx, dy) || 1e-9;
    let far = -1;
    let farD = eps;
    for (let i = s + 1; i < e; i++) {
      const d = Math.abs((pts[i][0] - ax) * dy - (pts[i][1] - ay) * dx) / len;
      if (d > farD) {
        farD = d;
        far = i;
      }
    }
    if (far >= 0) {
      keep[far] = 1;
      stack.push([s, far], [far, e]);
    }
  }
  return pts.filter((_, i) => keep[i]);
}
