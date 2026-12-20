// Region outlines and name spots, computed from the systems' regions (`r`).
// The regions from the Deep Core to the Outer Rim are rings around the
// galaxy's center: each boundary between two of them is a closed curve,
// whose distance from the center, in every direction, best separates the
// systems of the inner rings from those of the outer ones there (looking at
// the nearby directions too), then smoothed. The Outer Rim ends where its
// systems thin out. Hutt Space is a patch inside the rims: where Hutt
// systems outweigh the others around them. The Unknown Regions and Wild
// Space lie beyond: only named, where most of their systems are. Each name
// follows its ring's curve where the ring is widest. Regions are common
// knowledge: everyone sees them.
//
// No Foundry dependency (also runs under Node for tests).

import { REGIONS } from '../constants.js';
import { chains, simplify, smooth } from './sectors.js';

/** The rings, from the center out (Hutt Space counts as the Outer Rim). */
const RINGS = ['deep', 'core', 'colonies', 'inner', 'expansion', 'mid', 'outer'];
const BEYOND = ['unknown', 'wild'];
const ANGLES = 180; // directions around the center
const STEP = 0.05; // grid squares between two distances tried
const LOOK = 10; // degrees: how far the nearby directions count (Gaussian sigma)
const SLACK = 0.5; // grid squares: a boundary's farthest from the inner ring's last systems, where nothing tells
const EDGE_SHARE = 0.97; // the Outer Rim ends past this share of its systems…
const EDGE_STRAYS = 1.5; // …leaving out this many strays where it is sparse…
const EDGE_MARGIN = 0.35; // …plus this, in grid squares
const MIN_BAND = 0.25; // grid squares: the thinnest a ring gets
const NAME_EM = [0.26, 0.6]; // a name's font size, in grid squares: from…to
const NAME_BEND = 2; // radians: the most a ring's name curves around the center…
const STRAIGHT = 2.4; // …a name bending more than this is written straight
const SAMPLES = 9; // points checked along a name
// Hutt Space, on a raster.
const CELL = 0.125;
const SIGMA = 0.6;
const HUTT_FLOOR = 1; // Hutt systems, spread out, at least this dense…
const HUTT_SHARE = 0.6; // …and this many for one other system around
const MIN_PATCH = 2; // square²

/**
 * The region outlines of `systems` ({id: {r, x, y}}, grid squares).
 * `perEm`: {region: the name's length per unit of font size}, to fit names.
 *   borders: [{a, b, pts}], the regions inside and outside ('' for none),
 *            pts the closed line [[x, y]] in grid squares;
 *   names:   [{r, x, y, em}], where each name's middle goes and its font
 *            size; it follows the arc around `center` (textArc);
 *   center:  [x, y], the galaxy's center (the Deep Core's systems).
 */
export function regionOutlines(systems, { perEm = {} } = {}) {
  const all = [];
  for (const s of Object.values(systems)) {
    if (!REGIONS.includes(s?.r) || !Number.isFinite(s.x) || !Number.isFinite(s.y)) continue;
    all.push(s);
  }
  if (!all.length) return { borders: [], names: [], center: [0, 0] };
  const center = galaxyCenter(all);
  const lengthOf = (r, em) => (perEm[r] ?? 0.62 * r.length) * em;
  const polar = (s) => {
    const dx = s.x - center[0];
    const dy = s.y - center[1];
    const a = Math.atan2(dy, dx);
    return { r: Math.hypot(dx, dy), bin: (Math.floor(((a + Math.PI) / (2 * Math.PI)) * ANGLES) + ANGLES) % ANGLES };
  };
  const angleOf = (bin) => ((bin + 0.5) / ANGLES) * 2 * Math.PI - Math.PI;
  const at = (bin, dist) => [center[0] + dist * Math.cos(angleOf(bin)), center[1] + dist * Math.sin(angleOf(bin))];
  const borders = [];
  const names = [];

  // 1. The rings present, and each one's systems by direction and distance.
  const ringOf = (s) => RINGS.indexOf(s.r === 'hutt' ? 'outer' : s.r);
  const present = RINGS.filter((r) => all.some((s) => (s.r === 'hutt' ? 'outer' : s.r) === r));
  let reach = 0;
  for (const s of all) if (ringOf(s) >= 0) reach = Math.max(reach, polar(s).r);
  const D = Math.ceil((reach + 1) / STEP); // distances tried
  const hist = present.map(() => new Float32Array(ANGLES * D));
  for (const s of all) {
    const k = present.indexOf(RINGS[ringOf(s)]);
    if (k < 0) continue;
    const p = polar(s);
    hist[k][p.bin * D + Math.min(D - 1, Math.floor(p.r / STEP))] += 1;
  }
  const near = hist.map((h) => blurAround(h, D, LOOK));

  // 2. Each boundary: in each direction, the distance with the fewest
  // systems on the wrong side. Then the Outer Rim's edge.
  const curves = [];
  for (let b = 0; b < present.length - 1; b++) {
    const curve = new Float32Array(ANGLES);
    for (let bin = 0; bin < ANGLES; bin++) curve[bin] = bestSplit(near, b, bin, D) * STEP;
    curves.push(curve);
  }
  const edge = new Float32Array(ANGLES);
  for (let bin = 0; bin < ANGLES; bin++) {
    let beyond = 0;
    for (const h of near) for (let d = 0; d < D; d++) beyond += h[bin * D + d];
    const left = Math.max(beyond * (1 - EDGE_SHARE), EDGE_STRAYS);
    let d = 0;
    for (; d < D && beyond > left; d++) for (const h of near) beyond -= h[bin * D + d];
    edge[bin] = d * STEP + EDGE_MARGIN;
  }
  curves.push(edge);
  // Smooth, inner curves over more directions (fewer systems there), and nested.
  curves.forEach((curve, i) => {
    const mean = curve.reduce((a, v) => a + v, 0) / ANGLES;
    const sigma = Math.min(30, Math.max(6, (180 / Math.PI) * (1.2 / Math.max(mean, 0.1))));
    curve.set(blurRing(curve, sigma));
    for (let bin = 0; bin < ANGLES; bin++) curve[bin] = Math.max(curve[bin], (curves[i - 1]?.[bin] ?? 0) + MIN_BAND);
  });
  curves.forEach((curve, i) => {
    const pts = [];
    for (let bin = 0; bin < ANGLES; bin++) pts.push(at(bin, curve[bin]));
    pts.push(pts[0]);
    borders.push({ a: present[i], b: present[i + 1] ?? '', pts });
  });

  // 3. Hutt Space: a patch where its systems outweigh the others.
  const hutt = huttPatch(all, center, lengthOf);
  borders.push(...hutt.borders);
  names.push(...hutt.names);

  // 4. Ring names: on the ring's middle, where it is widest along the name
  // (and off Hutt Space).
  present.forEach((r, k) => {
    const inner = k === 0 ? null : curves[k - 1];
    const outer = curves[k];
    const width = (bin) => outer[bin] - (inner?.[bin] ?? 0);
    if (!inner) {
      // The Deep Core: a disc, its name across the middle.
      const w = outer.reduce((a, v) => a + v, 0) / ANGLES;
      names.push({ r, x: center[0], y: center[1], em: clampEm(w * 0.45) });
      return;
    }
    const spots = [];
    for (let bin = 0; bin < ANGLES; bin++) {
      const mid = (outer[bin] + inner[bin]) / 2;
      // As big as the ring is wide, but not bending around the center too much.
      const most = Math.min(NAME_EM[1], (NAME_BEND * mid) / lengthOf(r, 1));
      const em = Math.min(most, clampEm(width(bin) * 0.6));
      const span = lengthOf(r, em) / Math.max(mid, 0.1); // radians
      let least = Infinity;
      for (let n = 0; n < SAMPLES; n++) {
        const a = angleOf(bin) + (n / (SAMPLES - 1) - 0.5) * span;
        const b = (Math.floor(((a + Math.PI) / (2 * Math.PI)) * ANGLES) % ANGLES + ANGLES) % ANGLES;
        const off = hutt.covers(center[0] + mid * Math.cos(a), center[1] + mid * Math.sin(a));
        least = Math.min(least, off ? 0 : width(b));
      }
      spots.push({ bin, mid, em: Math.min(most, clampEm(least * 0.6)), score: least });
    }
    spots.sort((p, q) => q.score - p.score);
    const most = r === 'outer' ? 2 : 1;
    const chosen = [];
    for (const s of spots) {
      if (chosen.length >= most) break;
      if (chosen.some((o) => angleGap(s.bin, o.bin) < ANGLES / 3)) continue; // 120° apart at least
      chosen.push(s);
    }
    for (const s of chosen) {
      const [x, y] = at(s.bin, s.mid);
      names.push({ r, x, y, em: s.em });
    }
  });

  // 5. Beyond the rims: the name alone, outside the Outer Rim, where most of
  // the region's systems are.
  const taken = [];
  for (const r of BEYOND) {
    const count = new Float32Array(ANGLES);
    for (const s of all) if (s.r === r) count[polar(s).bin] += 1;
    if (!count.some((v) => v > 0)) continue;
    const dense = blurRing(count, 15);
    let best = -1;
    for (let bin = 0; bin < ANGLES; bin++) {
      if (taken.some((o) => angleGap(bin, o) < ANGLES / 6)) continue;
      if (best < 0 || dense[bin] > dense[best]) best = bin;
    }
    if (best < 0) continue;
    taken.push(best);
    names.push({ r, ...xy(at(best, edge[best] + 0.9)), em: NAME_EM[1] * 0.8 });
  }
  return { borders, names, center };
}

/**
 * The curve a name follows: an arc around the galaxy's `center` through
 * (x, y), or a straight line near the center, where an arc would bend too
 * much. Letters read left to right and stay upright.
 */
export function textArc(center, x, y, length) {
  const dx = x - center[0];
  const dy = y - center[1];
  const R = Math.hypot(dx, dy);
  if (length / Math.max(R, 1e-6) > STRAIGHT) return { curved: false, x, y, length };
  return { curved: true, cx: center[0], cy: center[1], R, theta: Math.atan2(dy, dx), upper: dy <= 0, length };
}

/** The point `u` along a name's curve (from its middle) and the letters' angle there. */
export function arcPoint(arc, u) {
  if (!arc.curved) return { x: arc.x + u, y: arc.y, angle: 0 };
  const th = arc.upper ? arc.theta + u / arc.R : arc.theta - u / arc.R;
  return {
    x: arc.cx + arc.R * Math.cos(th),
    y: arc.cy + arc.R * Math.sin(th),
    angle: arc.upper ? th + Math.PI / 2 : th - Math.PI / 2,
  };
}

const clampEm = (em) => Math.min(NAME_EM[1], Math.max(NAME_EM[0], em));
const xy = ([x, y]) => ({ x, y });
const angleGap = (a, b) => {
  const d = Math.abs(a - b) % ANGLES;
  return Math.min(d, ANGLES - d);
};

/** The Deep Core's middle, or all the systems' when it has none. */
function galaxyCenter(all) {
  const deep = all.filter((s) => s.r === 'deep');
  const use = deep.length ? deep : all;
  return [use.reduce((a, s) => a + s.x, 0) / use.length, use.reduce((a, s) => a + s.y, 0) / use.length];
}

/**
 * Where boundary `b` lies in direction `bin`: the distance (in steps) with
 * the fewest systems of rings 0..b beyond it and of the outer rings within
 * it. When several distances tie, the middle of that stretch, but no farther
 * than SLACK from its start: where a direction is empty (the far west),
 * the boundary stays close to the inner rings.
 */
function bestSplit(near, b, bin, D) {
  const row = bin * D;
  let inside = 0; // inner-ring systems still beyond the distance tried
  for (let k = 0; k <= b; k++) for (let d = 0; d < D; d++) inside += near[k][row + d];
  let outside = 0; // outer-ring systems within it
  let best = Infinity;
  let from = 0;
  let to = 0;
  for (let d = 0; d <= D; d++) {
    const cost = inside + outside;
    if (cost < best - 1e-6) {
      best = cost;
      from = to = d;
    } else if (cost <= best + 1e-6 && to === d - 1) to = d;
    if (d === D) break;
    for (let k = 0; k <= b; k++) inside -= near[k][row + d];
    for (let k = b + 1; k < near.length; k++) outside += near[k][row + d];
  }
  return from + Math.min((to - from) / 2, SLACK / STEP);
}

/** Blurs a histogram (ANGLES rows × D distances) across directions, wrapping around. */
function blurAround(h, D, sigmaDeg) {
  const sigma = (sigmaDeg / 360) * ANGLES;
  const r = Math.ceil(3 * sigma);
  const w = [];
  for (let i = -r; i <= r; i++) w.push(Math.exp(-(i * i) / (2 * sigma * sigma)));
  const out = new Float32Array(h.length);
  for (let bin = 0; bin < ANGLES; bin++) {
    for (let i = -r; i <= r; i++) {
      const src = ((bin + i) % ANGLES + ANGLES) % ANGLES;
      const f = w[i + r];
      const a = src * D;
      const o = bin * D;
      for (let d = 0; d < D; d++) out[o + d] += h[a + d] * f;
    }
  }
  return out;
}

/** Blurs values around the circle (one per direction). */
function blurRing(v, sigmaDeg) {
  const sigma = (sigmaDeg / 360) * ANGLES;
  const r = Math.ceil(3 * sigma);
  const out = new Float32Array(ANGLES);
  for (let bin = 0; bin < ANGLES; bin++) {
    let sum = 0;
    let wsum = 0;
    for (let i = -r; i <= r; i++) {
      const f = Math.exp(-(i * i) / (2 * sigma * sigma));
      sum += v[((bin + i) % ANGLES + ANGLES) % ANGLES] * f;
      wsum += f;
    }
    out[bin] = sum / wsum;
  }
  return out;
}

/**
 * Hutt Space: on a raster, where the Hutt systems, spread out, outweigh
 * all the others; small pieces dropped. Its outline, its name (where the
 * patch is widest along the name), and `covers(x, y)`.
 */
function huttPatch(all, center, lengthOf) {
  const hutt = all.filter((s) => s.r === 'hutt');
  if (!hutt.length) return { borders: [], names: [], covers: () => false };
  const pad = 3 * SIGMA + 1;
  const x0 = Math.min(...hutt.map((s) => s.x)) - pad;
  const y0 = Math.min(...hutt.map((s) => s.y)) - pad;
  const W = Math.ceil((Math.max(...hutt.map((s) => s.x)) + pad - x0) / CELL) + 1;
  const H = Math.ceil((Math.max(...hutt.map((s) => s.y)) + pad - y0) / CELL) + 1;
  const N = W * H;
  const mine = new Float32Array(N);
  const others = new Float32Array(N);
  for (const s of all) {
    const i = Math.floor((s.x - x0) / CELL);
    const j = Math.floor((s.y - y0) / CELL);
    if (i < 0 || j < 0 || i >= W || j >= H) continue;
    (s.r === 'hutt' ? mine : others)[j * W + i] += 1;
  }
  const kernel = gaussian(SIGMA, CELL);
  const tmp = new Float32Array(N);
  blur(mine, tmp, W, H, kernel);
  blur(others, tmp, W, H, kernel);
  const label = new Int8Array(N).fill(-1);
  for (let c = 0; c < N; c++) if (mine[c] >= HUTT_FLOOR && mine[c] >= others[c] * HUTT_SHARE) label[c] = 0;
  mergeSmallPieces(label, W, H, MIN_PATCH / (CELL * CELL), MIN_PATCH / (CELL * CELL));

  const edges = [];
  const lab = (i, j) => (i < 0 || j < 0 || i >= W || j >= H ? -1 : label[j * W + i]);
  const vid = (i, j) => j * (W + 1) + i;
  for (let j = 0; j < H; j++) for (let i = 0; i <= W; i++) if (lab(i - 1, j) !== lab(i, j)) edges.push([vid(i, j), vid(i, j + 1)]);
  for (let j = 0; j <= H; j++) for (let i = 0; i < W; i++) if (lab(i, j - 1) !== lab(i, j)) edges.push([vid(i, j), vid(i + 1, j)]);
  const toGrid = (v) => [x0 + (v % (W + 1)) * CELL, y0 + Math.floor(v / (W + 1)) * CELL];
  const borders = [];
  for (const chain of chains(edges)) {
    const pts = simplify(smooth(chain.points.map(toGrid), chain.closed, 3), 0.2 * CELL);
    if (pts.length >= 2) borders.push({ a: 'hutt', b: '', pts });
  }

  // The name: the biggest that fits in the patch, along its curve.
  const room = clearance(label, W, H);
  const roomAt = (x, y) => {
    const i = Math.floor((x - x0) / CELL);
    const j = Math.floor((y - y0) / CELL);
    return i < 0 || j < 0 || i >= W || j >= H || label[j * W + i] !== 0 ? 0 : room[j * W + i] * CELL;
  };
  const sizes = [NAME_EM[1], 0.42, 0.35, 0.3, NAME_EM[0]];
  let best = null;
  for (let c = 0; c < N; c++) {
    if (label[c] !== 0) continue;
    const x = x0 + ((c % W) + 0.5) * CELL;
    const y = y0 + (Math.floor(c / W) + 0.5) * CELL;
    for (const em of sizes) {
      if (room[c] * CELL < em * 0.5) continue;
      const arc = textArc(center, x, y, lengthOf('hutt', em));
      let least = Infinity;
      for (let n = 0; n < SAMPLES && least > 0; n++) {
        const p = arcPoint(arc, (n / (SAMPLES - 1) - 0.5) * arc.length);
        least = Math.min(least, roomAt(p.x, p.y));
      }
      const fit = Math.min(1, least / (em * 0.5));
      const score = fit * 10 + em + least * 0.1;
      if (!best || score > best.score) best = { x, y, em, score };
      if (fit === 1) break; // the biggest that fits here
    }
  }
  const covers = (x, y) => {
    const i = Math.floor((x - x0) / CELL);
    const j = Math.floor((y - y0) / CELL);
    return i >= 0 && j >= 0 && i < W && j < H && label[j * W + i] === 0;
  };
  return { borders, names: best ? [{ r: 'hutt', x: best.x, y: best.y, em: best.em }] : [], covers };
}

/** Half a Gaussian (from 0 to 3 sigma), in cells. */
function gaussian(sigma, cell) {
  const r = Math.ceil((3 * sigma) / cell);
  const k = new Float32Array(r + 1);
  for (let d = 0; d <= r; d++) k[d] = Math.exp(-((d * cell) ** 2) / (2 * sigma * sigma));
  return k;
}

/** Blurs `f` (W × H) in place, rows then columns; `tmp` is scratch room. */
function blur(f, tmp, W, H, k) {
  const r = k.length - 1;
  tmp.fill(0);
  for (let j = 0; j < H; j++) {
    const row = j * W;
    for (let i = 0; i < W; i++) {
      const v = f[row + i];
      if (!v) continue;
      for (let d = -r; d <= r; d++) {
        const ii = i + d;
        if (ii >= 0 && ii < W) tmp[row + ii] += v * k[Math.abs(d)];
      }
    }
  }
  f.fill(0);
  for (let j = 0; j < H; j++) {
    const row = j * W;
    for (let i = 0; i < W; i++) {
      const v = tmp[row + i];
      if (!v) continue;
      for (let d = -r; d <= r; d++) {
        const jj = j + d;
        if (jj >= 0 && jj < H) f[jj * W + i] += v * k[Math.abs(d)];
      }
    }
  }
}

/**
 * Gives each small piece (4-connected cells of one label) the label most
 * common around it: labelled pieces under `minPiece` cells, gaps (-1) under
 * `minHole` cells that do not reach the raster's edge.
 */
function mergeSmallPieces(label, W, H, minPiece, minHole) {
  const N = W * H;
  const seen = new Uint8Array(N);
  for (let pass = 1; pass <= 6; pass++) {
    seen.fill(0);
    let changed = false;
    for (let c = 0; c < N; c++) {
      if (seen[c]) continue;
      const k = label[c];
      const piece = [c];
      const around = new Map();
      let edge = false;
      seen[c] = 1;
      for (let n = 0; n < piece.length; n++) {
        const v = piece[n];
        const i = v % W;
        const j = (v - i) / W;
        if (i === 0 || j === 0 || i === W - 1 || j === H - 1) edge = true;
        for (const [di, dj] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
          const ni = i + di;
          const nj = j + dj;
          if (ni < 0 || nj < 0 || ni >= W || nj >= H) continue;
          const u = nj * W + ni;
          if (label[u] === k) {
            if (!seen[u]) {
              seen[u] = 1;
              piece.push(u);
            }
          } else around.set(label[u], (around.get(label[u]) ?? 0) + 1);
        }
      }
      const small = k >= 0 ? piece.length < minPiece : !edge && piece.length < minHole;
      if (!small || !around.size) continue;
      const to = [...around].sort((a, b) => b[1] - a[1])[0][0];
      for (const v of piece) label[v] = to;
      changed = true;
    }
    if (!changed) break;
  }
}

/** Each cell's distance, in cells, to the nearest cell of another label or the raster's edge (chamfer 1–√2). */
function clearance(label, W, H) {
  const N = W * H;
  const d = new Float32Array(N);
  const D = Math.SQRT2;
  for (let j = 0; j < H; j++) {
    for (let i = 0; i < W; i++) {
      const c = j * W + i;
      const k = label[c];
      const border =
        i === 0 || j === 0 || i === W - 1 || j === H - 1 ||
        label[c - 1] !== k || label[c + 1] !== k || label[c - W] !== k || label[c + W] !== k;
      d[c] = border ? 0.5 : 1e9;
    }
  }
  for (let j = 1; j < H; j++) {
    for (let i = 1; i < W - 1; i++) {
      const c = j * W + i;
      d[c] = Math.min(d[c], d[c - 1] + 1, d[c - W] + 1, d[c - W - 1] + D, d[c - W + 1] + D);
    }
  }
  for (let j = H - 2; j >= 0; j--) {
    for (let i = W - 2; i >= 1; i--) {
      const c = j * W + i;
      d[c] = Math.min(d[c], d[c + 1] + 1, d[c + W] + 1, d[c + W + 1] + D, d[c + W - 1] + D);
    }
  }
  return d;
}
