// What each player knows, in their User flags (players may update their own,
// so they load datapads themselves):
//   known   = {[systemId]: level}, levels from LEVELS (absent = unknown);
//   bodies  = {[systemId]: [body keys]}, the bodies whose names they learned
//             by orbiting them ("i" a planet or belt, "i.j" a moon);
//   routes  = {[routeId]: 1}, the hyperspace routes they know;
//   sectors = {[sectorKey]: 1}, the sectors whose borders they know;
//   markers = {[markerId]: 1}, the markers shown to them.
//   commonGiven = 1, once they had the common knowledge.
// Common knowledge: what every character knows, as a knowledge pack (the
// shape of a datapad's). The shipped list (data/common-knowledge.json: famous
// systems and playable species' homeworlds, the major routes and a few lanes
// with their key stops) unless the GM edited it: then the galaxy's flags
// `common`. Besides the list, the most populated worlds (commonPopulous).
// New players get it automatically. Its order also ranks the systems
// labelled first on the map.

import { LEVELS, MODULE, MODULE_PATH } from '../constants.js';
import { sectorKey } from './sectors.js';

/** A user's knowledge: {[id]: level} (the live flag object: do not mutate). */
export const knowledgeOf = (user) => user?.flags?.[MODULE]?.known ?? {};

export const levelOf = (user, id) => knowledgeOf(user)[id] ?? LEVELS.UNKNOWN;

/** Users who are not GMs. */
export const players = () => game.users.filter((u) => !u.isGM);

/**
 * Sets the level of systems `ids` for `users`. With `raise`, only raises
 * (datapads and common knowledge never make a player forget). Players can
 * only change their own knowledge. Returns the number of users changed.
 */
export async function setLevel(users, ids, level, { raise = false } = {}) {
  const updates = [];
  for (const user of users) {
    if (!game.user.isGM && user.id !== game.user.id) continue;
    const known = knowledgeOf(user);
    const update = {};
    for (const id of ids) {
      const old = known[id] ?? LEVELS.UNKNOWN;
      if (old === level || (raise && level <= old)) continue;
      if (level <= LEVELS.UNKNOWN) update[`flags.${MODULE}.known.-=${id}`] = null;
      else update[`flags.${MODULE}.known.${id}`] = level;
    }
    if (Object.keys(update).length) updates.push({ _id: user.id, ...update });
  }
  if (updates.length) await User.updateDocuments(updates);
  return updates.length;
}

/** The body keys a user learned in system `id` (the live flag array: do not mutate). */
export const bodiesKnown = (user, id) => user?.flags?.[MODULE]?.bodies?.[id] ?? [];

/** Teaches `users` the names of bodies `keys` of system `id`. Returns the number of users changed. */
export async function learnBodies(users, id, keys) {
  const updates = [];
  for (const user of users) {
    if (!game.user.isGM && user.id !== game.user.id) continue;
    const known = bodiesKnown(user, id);
    const add = keys.filter((k) => !known.includes(k));
    if (add.length) updates.push({ _id: user.id, [`flags.${MODULE}.bodies.${id}`]: [...known, ...add] });
  }
  if (updates.length) await User.updateDocuments(updates);
  return updates.length;
}

/** The keys of `field` ('routes', 'sectors' or 'markers') a user knows: {key: 1} (live: do not mutate). */
export const knownSet = (user, field) => user?.flags?.[MODULE]?.[field] ?? {};

export const knows = (user, field, key) => !!knownSet(user, field)[key];

/** The keys of `field` some player knows: {key: 1} (the GM dims the others). */
export function knownByAnyPlayer(field) {
  const out = {};
  for (const user of players()) Object.assign(out, knownSet(user, field));
  return out;
}

/**
 * Teaches `users` the `keys` of `field` ('routes', 'sectors' or 'markers'),
 * or with `forget` makes them forget. Players can only change their own
 * knowledge. Returns the number of users changed.
 */
export async function teach(users, field, keys, { forget = false } = {}) {
  const updates = [];
  for (const user of users) {
    if (!game.user.isGM && user.id !== game.user.id) continue;
    const known = knownSet(user, field);
    const update = {};
    for (const key of keys) {
      if (!key || !!known[key] !== forget) continue;
      if (forget) update[`flags.${MODULE}.${field}.-=${key}`] = null;
      else update[`flags.${MODULE}.${field}.${key}`] = 1;
    }
    if (Object.keys(update).length) updates.push({ _id: user.id, ...update });
  }
  if (updates.length) await User.updateDocuments(updates);
  return updates.length;
}

let shipped = null; // the shipped list, as a knowledge pack
let famous = []; // famous systems nobody knows at first (labelled early all the same)
let routeOnly = new Set(); // systems known only for lying on a common route (labelled after the famous)
let populous = { min: 0, exclude: [] }; // the shipped rule for populated worlds (see commonPopulous)

/**
 * Loads the shipped common-knowledge list (once), as a knowledge pack:
 * {sys: [[id, level]], routes: [ids], markers: [], sectors: 0}, in fame order,
 * then the systems along the common routes (`routeSystems`), located.
 */
export async function loadCommonKnowledge() {
  if (shipped) return shipped;
  const response = await fetch(`${MODULE_PATH}/data/common-knowledge.json`);
  const data = await response.json();
  famous = data.famous ?? [];
  populous = { min: data.populous?.min ?? 0, exclude: data.populous?.exclude ?? [] };
  const sys = Object.entries(data.systems ?? {});
  const listed = new Set(sys.map(([id]) => id));
  routeOnly = new Set((data.routeSystems ?? []).filter((id) => !listed.has(id)));
  for (const id of routeOnly) sys.push([id, LEVELS.LOCATED]);
  shipped = { sys, routes: data.routes ?? [], markers: [], sectors: 0 };
  return shipped;
}

const galaxyFlags = () => game.journal?.find((j) => j.flags?.[MODULE]?.galaxy === true)?.flags?.[MODULE] ?? null;

/**
 * The world's common knowledge, as a knowledge pack (same shape as a
 * datapad's): the GM's edited list in the galaxy's flags `common`, else the
 * shipped one (empty before it is loaded).
 */
export function commonPack() {
  const own = galaxyFlags()?.common;
  if (own) return { sys: own.sys ?? [], routes: own.routes ?? [], markers: own.markers ?? [], sectors: own.sectors ?? 0 };
  return shipped ?? { sys: [], routes: [], markers: [], sectors: 0 };
}

/** Is the common knowledge the GM's own list (not the shipped one)? */
export const commonEdited = () => !!galaxyFlags()?.common;

/**
 * The populated worlds everyone knows besides the list: those of at least
 * 10^min inhabitants (min 0: none), outside regions `exclude`. The GM's
 * choice (galaxy flag `commonPopulous`), else the shipped one.
 */
export function commonPopulous() {
  const own = galaxyFlags()?.commonPopulous;
  return { min: Number.isInteger(own) ? own : populous.min, exclude: populous.exclude };
}

/** Saves the GM's choice of populated worlds everyone knows (10^min inhabitants, 0: none; null: the shipped one). GM. */
export async function saveCommonPopulous(min) {
  const entry = game.journal?.find((j) => j.flags?.[MODULE]?.galaxy === true);
  if (!entry) return null;
  if (min === null) return entry.update({ [`flags.${MODULE}.-=commonPopulous`]: null });
  return entry.update({ [`flags.${MODULE}.commonPopulous`]: min });
}

let ranked = null; // [pack.sys, famous list, Map id -> rank, {id: level}]

function rankings() {
  const sys = commonPack().sys;
  if (ranked?.[0] !== sys || ranked[1] !== famous) {
    // The listed systems, then the famous nobody knows, then those only on a common route.
    const rank = new Map();
    for (const [id] of sys) if (!routeOnly.has(id)) rank.set(id, rank.size);
    for (const id of famous) if (!rank.has(id)) rank.set(id, rank.size);
    for (const [id] of sys) if (!rank.has(id)) rank.set(id, rank.size);
    ranked = [sys, famous, rank, Object.fromEntries(sys)];
  }
  return ranked;
}

/** The common-knowledge systems: {[id]: level} (for synchronous use while drawing). */
export const commonKnowledge = () => rankings()[3];

/**
 * A system's place among the famous: the common-knowledge list, which runs
 * from the most famous (Coruscant) down, then the famous systems nobody
 * knows at first (Dagobah, Byss). The map labels the famous first; other
 * systems come after.
 */
export function fameRank(id) {
  return rankings()[2].get(id) ?? Infinity;
}

/** A famous system's place among the famous (0: Coruscant); Infinity for the others, those known only for lying on a common route included. */
export function famousRank(id) {
  return routeOnly.has(id) ? Infinity : fameRank(id);
}

/**
 * Gives `users` the common knowledge, raising only: its systems, the
 * populated worlds (commonPopulous, located; their populations are generated
 * first if needed), and its routes, markers and sectors that the galaxy has.
 * Marks them as given (`commonGiven`), so new players get it once. Returns
 * the number of users changed.
 */
export async function applyCommonKnowledge(users, galaxySystems, galaxyRoutes = {}) {
  await loadCommonKnowledge();
  const pack = commonPack();
  const byLevel = new Map();
  for (const [id, level] of pack.sys) {
    if (!galaxySystems[id]) continue;
    if (!byLevel.has(level)) byLevel.set(level, []);
    byLevel.get(level).push(id);
  }
  const rule = commonPopulous();
  if (rule.min > 0) {
    const { populousSystems } = await import('./prominence.js');
    const listed = new Set(pack.sys.map(([id]) => id));
    const secret = new Set(famous);
    const ids = (await populousSystems(galaxySystems, rule.min, rule.exclude)).filter((id) => !listed.has(id) && !secret.has(id));
    if (ids.length) byLevel.set(LEVELS.LOCATED, [...(byLevel.get(LEVELS.LOCATED) ?? []), ...ids]);
  }
  let changed = 0;
  for (const [level, ids] of byLevel) changed = Math.max(changed, await setLevel(users, ids, level, { raise: true }));
  changed = Math.max(changed, await teach(users, 'routes', pack.routes.filter((id) => galaxyRoutes[id])));
  const markers = galaxyFlags()?.markers ?? {};
  changed = Math.max(changed, await teach(users, 'markers', pack.markers.filter((id) => markers[id])));
  if (pack.sectors) {
    const keys = [...new Set(pack.sys.map(([id]) => galaxySystems[id]?.s).filter(Boolean).map((s) => sectorKey(s)))];
    changed = Math.max(changed, await teach(users, 'sectors', keys));
  }
  const mark = users.filter((u) => !u.flags?.[MODULE]?.commonGiven).map((u) => ({ _id: u.id, [`flags.${MODULE}.commonGiven`]: 1 }));
  if (mark.length && game.user.isGM) await User.updateDocuments(mark);
  return changed;
}

/**
 * Makes `users` forget all they know (systems, body names, routes, sectors,
 * markers), then gives them the common knowledge again: a fresh start, for a
 * new campaign or once the common knowledge changed (giving it only adds).
 * GM. Returns the number of users reset.
 */
export async function resetKnowledge(users, galaxySystems, galaxyRoutes = {}) {
  if (!game.user.isGM || !users.length) return 0;
  const fields = ['known', 'bodies', 'routes', 'sectors', 'markers', 'commonGiven'];
  const clear = Object.fromEntries(fields.map((f) => [`flags.${MODULE}.-=${f}`, null]));
  await User.updateDocuments(users.map((u) => ({ _id: u.id, ...clear })));
  await applyCommonKnowledge(users, galaxySystems, galaxyRoutes);
  return users.length;
}

/**
 * For routes newly shipped with the module (`ids`, just added to the galaxy):
 * the players who already had the shipped common knowledge learn those it
 * lists, and the systems along the common routes, located (raising only).
 * A GM's own common knowledge is theirs to give. GM. Returns the number of
 * users changed.
 */
export async function giveNewCommonRoutes(ids, galaxySystems, galaxyRoutes = {}) {
  await loadCommonKnowledge();
  if (commonEdited() || !game.user.isGM) return 0;
  const routeIds = ids.filter((id) => shipped.routes.includes(id) && galaxyRoutes[id]);
  if (!routeIds.length) return 0;
  const users = players().filter((u) => u.flags?.[MODULE]?.commonGiven);
  const along = [...routeOnly].filter((id) => galaxySystems[id]);
  const changed = await setLevel(users, along, LEVELS.LOCATED, { raise: true });
  return Math.max(changed, await teach(users, 'routes', routeIds));
}

/** Saves the world's common knowledge (a knowledge pack), or with null goes back to the shipped list. GM. */
export async function saveCommonPack(pack) {
  const entry = game.journal?.find((j) => j.flags?.[MODULE]?.galaxy === true);
  if (!entry) return null;
  if (!pack) return entry.update({ [`flags.${MODULE}.-=common`]: null });
  const data = { sys: pack.sys.map(([id, level]) => [id, level]), routes: [...pack.routes], markers: [...pack.markers], sectors: pack.sectors ? 1 : 0 };
  return entry.update({ [`flags.${MODULE}.common`]: data });
}

/**
 * New players get the common knowledge once (the active GM gives it): when
 * they are created, and at start for those who never had it.
 */
export function registerKnowledgeHooks() {
  const isActiveGM = () => game.user.isGM && game.users.activeGM?.id === game.user.id;
  const give = async (users) => {
    const flags = galaxyFlags();
    if (!flags?.systems || !users.length) return;
    await applyCommonKnowledge(users, flags.systems, flags.routes ?? {});
  };
  Hooks.once('ready', () => {
    if (isActiveGM()) give(players().filter((u) => !u.flags?.[MODULE]?.commonGiven)).catch((e) => console.error(`${MODULE} | common knowledge`, e));
  });
  Hooks.on('createUser', (user) => {
    if (isActiveGM() && !user.isGM) give([user]).catch((e) => console.error(`${MODULE} | common knowledge`, e));
  });
}

/** Is a system important (labelled first)? The GM's mark wins over the lists. */
export function isImportant(id, sys) {
  if (sys?.imp !== undefined) return !!sys.imp;
  return rankings()[2].has(id);
}
