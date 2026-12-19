// Hyperspace routes: lists of systems, in order, drawn as a smooth line
// through them. Stored in the galaxy journal's flags `routes`:
//   {[id]: {n: name, sys: [systemIds], c?: color (0xRRGGBB), major?: 1}}
// The five major routes ship with the module (data/routes.json, names and
// system ids only); their names are translated (RouteNames.<id>). The GM
// edits them and adds their own. Players know routes one by one
// (knowledge.js, 'routes').

import { MODULE, MODULE_PATH } from '../constants.js';
import { slugify } from '../import/appendix.js';
import { galaxyEntry } from './store.js';

/** All routes, keyed by id (the live flag object: do not mutate). */
export function routes() {
  return galaxyEntry()?.flags?.[MODULE]?.routes ?? {};
}

let shipped = null;

/** The major routes shipped with the module: {[id]: {n, sys}}. */
export async function loadShippedRoutes() {
  if (shipped) return shipped;
  const response = await fetch(`${MODULE_PATH}/data/routes.json`);
  shipped = (await response.json()).routes ?? {};
  return shipped;
}

/** The system lists of the shipped routes, for the import (systems on a route are lined up on it). */
export async function shippedRouteLists() {
  return Object.values(await loadShippedRoutes()).map((r) => r.sys);
}

/** A route's shown name: a major route's translation, else its own name. */
export function routeName(id, route = routes()[id]) {
  const key = `SWFFG_GALAXY.RouteNames.${id}`;
  if (route?.major && game.i18n.has(key)) return game.i18n.localize(key);
  return route?.n || id;
}

/** The routes through system `sysId`: [[id, route]], sorted by name. */
export function routesThrough(sysId) {
  return Object.entries(routes())
    .filter(([, r]) => r.sys?.includes(sysId))
    .sort(([a, ra], [b, rb]) => routeName(a, ra).localeCompare(routeName(b, rb)));
}

/**
 * Adds the shipped major routes the galaxy lacks; with `restore`, puts them
 * all back as shipped (their colors stay). GM. Returns the number added.
 */
export async function addShippedRoutes({ restore = false } = {}) {
  const entry = galaxyEntry();
  if (!entry || !game.user.isGM) return 0;
  const have = routes();
  const add = {};
  for (const [id, r] of Object.entries(await loadShippedRoutes())) {
    if (have[id] && !restore) continue;
    add[`flags.${MODULE}.routes.${id}`] = { n: r.n, sys: [...r.sys], major: 1 };
  }
  const count = Object.keys(add).length;
  // routesShipped: they were added once (routes the GM deletes later stay deleted).
  if (count || !entry.flags[MODULE].routesShipped) await entry.update({ ...add, [`flags.${MODULE}.routesShipped`]: 1 });
  return count;
}

/** Were the major routes ever added to this galaxy? */
export const routesShipped = () => !!galaxyEntry()?.flags?.[MODULE]?.routesShipped;

/** Saves route `id` (a new id when null). Returns the id. GM. */
export async function saveRoute(id, { n, sys, c = null, major = false }) {
  const entry = galaxyEntry();
  if (!entry) return null;
  id ??= newRouteId(n);
  const route = { n, sys: [...sys], c, major: major ? 1 : 0 };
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

/**
 * Points along a smooth line through `pts` ([[x, y]]), `steps` per stretch:
 * a centripetal Catmull–Rom spline, which never loops or overshoots between
 * close points. No Foundry dependency.
 */
export function smoothPath(pts, steps = 8) {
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
 * Where to write a route's name along `path` ([[x, y]], canvas pixels):
 * every `every` pixels of its length, starting half that far in. Each spot
 * is {x, y, angle}, the angle turned so the text never reads upside down.
 */
export function labelSpots(path, every) {
  const spots = [];
  let next = every / 2;
  let run = 0;
  for (let i = 1; i < path.length; i++) {
    const [ax, ay] = path[i - 1];
    const [bx, by] = path[i];
    const len = Math.hypot(bx - ax, by - ay);
    while (len > 0 && run + len >= next) {
      const f = (next - run) / len;
      let angle = Math.atan2(by - ay, bx - ax);
      if (angle > Math.PI / 2) angle -= Math.PI;
      else if (angle < -Math.PI / 2) angle += Math.PI;
      spots.push({ x: ax + (bx - ax) * f, y: ay + (by - ay) * f, angle });
      next += every;
    }
    run += len;
  }
  return spots;
}
