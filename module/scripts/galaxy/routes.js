// Hyperspace routes: lists of systems, in order, drawn as a smooth line
// through them. Stored in the galaxy journal's flags `routes`:
//   {[id]: {n: name, sys: [systemIds], c?: color (0xRRGGBB), major?: 1, shipped?: 1}}
// The routes of the published map ship with the module (data/routes.json,
// names and system ids only): the five major routes and the thinner lanes
// (`shipped`). Their names are translated (RouteNames.<id>); a lane with no
// known name is named after its two ends. The GM edits them and adds their
// own. Players know routes one by one (knowledge.js, 'routes').

import { MODULE, MODULE_PATH } from '../constants.js';
import { slugify } from '../import/appendix.js';
import { galaxyEntry } from './store.js';

/** All routes, keyed by id (the live flag object: do not mutate). */
export function routes() {
  return galaxyEntry()?.flags?.[MODULE]?.routes ?? {};
}

/** A route's kind: 'major', 'lane' (a thinner route of the published map) or 'other' (the GM's). */
export const routeKind = (r) => (r?.major ? 'major' : r?.shipped ? 'lane' : 'other');

/**
 * Colors by kind: vivid amber for the five major routes, a duller amber for
 * the lanes (the world's settings may change both: setRouteColors), light
 * blue for the GM's own.
 */
export const ROUTE_COLORS = { major: 0xffa62b, lane: 0xc9995e, other: 0x8fd0ff };

/** Sets the colors of the published routes (0xRRGGBB; others are left as they are). */
export function setRouteColors({ major, lane } = {}) {
  if (Number.isFinite(major)) ROUTE_COLORS.major = major;
  if (Number.isFinite(lane)) ROUTE_COLORS.lane = lane;
}

/** A route's color: the GM's choice, else its kind's. */
export const routeColor = (r) => (Number.isFinite(r?.c) ? r.c : ROUTE_COLORS[routeKind(r)]);

let shipped = null;
let shippedVersion = 1;

/**
 * The routes shipped with the module: {[id]: {n, sys, major?: 1, v?}}, `v`
 * the version of routes.json that brought them (absent: 1).
 */
export async function loadShippedRoutes() {
  if (shipped) return shipped;
  const response = await fetch(`${MODULE_PATH}/data/routes.json`);
  const data = await response.json();
  shipped = data.routes ?? {};
  shippedVersion = data.version ?? 1;
  return shipped;
}

/** The version of the shipped routes (after loadShippedRoutes). */
export const shippedRoutesVersion = () => shippedVersion;

/** The system lists of the shipped major routes, for the import (systems on a major route are lined up on it). */
export async function shippedRouteLists() {
  return Object.values(await loadShippedRoutes())
    .filter((r) => r.major)
    .map((r) => r.sys);
}

/** Has the route a name of its own (not one made from its ends)? */
export const routeHasName = (id, route = routes()[id]) =>
  !!route?.n || ((route?.major || route?.shipped) && game.i18n.has(`SWFFG_GALAXY.RouteNames.${id}`));

/**
 * A route's shown name: the translation of a shipped route's name, else its
 * own name, else (a shipped lane with no known name) its two ends, the
 * outermost systems `canSee(systemId)` allows (a player: those located).
 */
export function routeName(id, route = routes()[id], canSee = null) {
  const key = `SWFFG_GALAXY.RouteNames.${id}`;
  if ((route?.major || route?.shipped) && game.i18n.has(key)) return game.i18n.localize(key);
  if (route?.n) return route.n;
  const all = galaxyEntry()?.flags?.[MODULE]?.systems ?? {};
  const ends = (route?.sys ?? []).filter((s) => all[s] && (!canSee || canSee(s)));
  if (ends.length >= 2) return game.i18n.format('SWFFG_GALAXY.Routes.Between', { from: all[ends[0]].n, to: all[ends.at(-1)].n });
  return game.i18n.localize('SWFFG_GALAXY.Routes.Unnamed');
}

/** Is system `sysId` on a major route? */
export function onMajorRoute(sysId) {
  for (const r of Object.values(routes())) if (r.major && r.sys?.includes(sysId)) return true;
  return false;
}

/** The routes through system `sysId`: [[id, route]], sorted by name. */
export function routesThrough(sysId) {
  return Object.entries(routes())
    .filter(([, r]) => r.sys?.includes(sysId))
    .sort(([a, ra], [b, rb]) => routeName(a, ra).localeCompare(routeName(b, rb)));
}

/**
 * Adds the shipped routes the galaxy lacks, those newer than version `since`
 * only (older ones the GM deleted stay deleted); with `restore`, puts them
 * all back as shipped (their colors stay). GM. Returns the ids added.
 */
export async function addShippedRoutes({ restore = false, since = 0 } = {}) {
  const entry = galaxyEntry();
  if (!entry || !game.user.isGM) return [];
  const have = routes();
  const add = {};
  const ids = [];
  for (const [id, r] of Object.entries(await loadShippedRoutes())) {
    if (have[id] && !restore) continue;
    if (!restore && (r.v ?? 1) <= since) continue;
    add[`flags.${MODULE}.routes.${id}`] = { n: r.n ?? '', sys: [...r.sys], major: r.major ? 1 : 0, shipped: 1 };
    ids.push(id);
  }
  // routesShipped: the version of the shipped routes the galaxy got.
  if (ids.length || routesShipped() < shippedVersion) await entry.update({ ...add, [`flags.${MODULE}.routesShipped`]: shippedVersion });
  return ids;
}

/** The version of the shipped routes this galaxy got (0: never). */
export const routesShipped = () => Number(galaxyEntry()?.flags?.[MODULE]?.routesShipped ?? 0);

/** Saves route `id` (a new id when null). Returns the id. GM. */
export async function saveRoute(id, { n, sys, c = null, major = false, shipped = false }) {
  const entry = galaxyEntry();
  if (!entry) return null;
  id ??= newRouteId(n);
  const route = { n, sys: [...sys], c, major: major ? 1 : 0, shipped: shipped ? 1 : 0 };
  await entry.update({ [`flags.${MODULE}.routes.${id}`]: route });
  return id;
}

/** Deletes route `id`, and makes the players forget it. GM. */
export async function deleteRoute(id) {
  const entry = galaxyEntry();
  if (!entry) return;
  await entry.update({ [`flags.${MODULE}.routes.-=${id}`]: null });
  const updates = game.users
    .filter((u) => u.flags?.[MODULE]?.routes?.[id])
    .map((u) => ({ _id: u.id, [`flags.${MODULE}.routes.-=${id}`]: null }));
  if (updates.length) await User.updateDocuments(updates);
}

function newRouteId(name) {
  const base = slugify(name) || 'route';
  const have = routes();
  let id = base;
  for (let i = 2; have[id]; i++) id = `${base}-${i}`;
  return id;
}

/* -------------------------------------------- */
/*  Drawing                                     */
/* -------------------------------------------- */

/** Points per stretch between two stops in a smoothed route line. */
export const SMOOTH_STEPS = 8;

/**
 * Points along a smooth line through `pts` ([[x, y]]), `steps` per stretch:
 * a centripetal Catmull–Rom spline, which never loops or overshoots between
 * close points. No Foundry dependency.
 */
export function smoothPath(pts, steps = SMOOTH_STEPS) {
  if (pts.length < 3) return pts.map((p) => [...p]);
  const n = pts.length;
  // Beyond the ends, mirror the next point.
  const at = (i) => {
    if (i < 0) return [2 * pts[0][0] - pts[1][0], 2 * pts[0][1] - pts[1][1]];
    if (i >= n) return [2 * pts[n - 1][0] - pts[n - 2][0], 2 * pts[n - 1][1] - pts[n - 2][1]];
    return pts[i];
  };
  const knot = (a, b) => Math.max(1e-6, Math.sqrt(Math.hypot(b[0] - a[0], b[1] - a[1])));
  const lerp = (a, b, ta, tb, t) => {
    const f = (t - ta) / (tb - ta);
    return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
  };
  const out = [[...pts[0]]];
  for (let i = 0; i < n - 1; i++) {
    const p0 = at(i - 1);
    const p1 = at(i);
    const p2 = at(i + 1);
    const p3 = at(i + 2);
    const t0 = 0;
    const t1 = t0 + knot(p0, p1);
    const t2 = t1 + knot(p1, p2);
    const t3 = t2 + knot(p2, p3);
    for (let s = 1; s <= steps; s++) {
      const t = t1 + ((t2 - t1) * s) / steps;
      const a1 = lerp(p0, p1, t0, t1, t);
      const a2 = lerp(p1, p2, t1, t2, t);
      const a3 = lerp(p2, p3, t2, t3, t);
      const b1 = lerp(a1, a2, t0, t2, t);
      const b2 = lerp(a2, a3, t1, t3, t);
      out.push(lerp(b1, b2, t1, t2, t));
    }
  }
  return out;
}

/**
 * Where to write a route's name along `path` ([[x, y]], canvas pixels, a
 * stop every `stride` points): about every `every` pixels of its length,
 * starting half that far in, and once on a route shorter than that. Each name
 * goes on the longest stretch between two stops near its place, in the
 * middle, or on a long stretch where it fell but kept clear of the stops, so
 * it sits between two systems rather than on one. Each spot is {x, y, angle},
 * the angle turned so the text never reads upside down.
 */
export function labelSpots(path, every, stride = 1) {
  if (path.length < 2) return [];
  const at = [0]; // length run at each point
  for (let i = 1; i < path.length; i++) at.push(at[i - 1] + Math.hypot(path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]));
  const total = at.at(-1);
  if (!(total > 0)) return [];
  const legs = [];
  for (let i = 0; i < path.length - 1; i += stride) legs.push({ a: at[i], b: at[Math.min(i + stride, path.length - 1)] });
  const point = (t) => {
    let i = 1;
    while (i < at.length - 1 && at[i] < t) i++;
    const [ax, ay] = path[i - 1];
    const [bx, by] = path[i];
    const f = Math.min(1, Math.max(0, (t - at[i - 1]) / (at[i] - at[i - 1] || 1)));
    let angle = Math.atan2(by - ay, bx - ax);
    if (angle > Math.PI / 2) angle -= Math.PI;
    else if (angle < -Math.PI / 2) angle += Math.PI;
    return { x: ax + (bx - ax) * f, y: ay + (by - ay) * f, angle };
  };
  const targets = [];
  for (let t = every / 2; t < total; t += every) targets.push(t);
  if (!targets.length) targets.push(total / 2);
  const spots = [];
  const used = new Set();
  let last = -Infinity;
  for (const t of targets) {
    const near = legs.filter((l) => !used.has(l) && l.b > t - every / 4 && l.a < t + every / 4);
    if (!near.length) continue;
    const leg = near.reduce((p, q) => (q.b - q.a > p.b - p.a ? q : p));
    const len = leg.b - leg.a;
    const pad = Math.min(len / 2, every / 4);
    const place = len < every ? (leg.a + leg.b) / 2 : Math.min(leg.b - pad, Math.max(leg.a + pad, t));
    if (place - last < every / 2) continue;
    if (len < every) used.add(leg);
    last = place;
    spots.push(point(place));
  }
  return spots;
}
