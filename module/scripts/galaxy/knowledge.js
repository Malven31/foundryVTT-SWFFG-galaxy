// What each player knows: User flags `known` = {[systemId]: level}, levels
// from LEVELS (absent = unknown), and `bodies` = {[systemId]: [body keys]},
// the bodies whose names they learned by orbiting them ("i" a planet or
// belt, "i.j" a moon, as in the frozen system). Common knowledge: a shipped
// list of famous systems (data/common-knowledge.json) that every character
// knows; it also marks the systems labelled first on the map.

import { LEVELS, MODULE, MODULE_PATH } from '../constants.js';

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

let common = null;

/** The common-knowledge list: {[id]: level}. */
export async function loadCommonKnowledge() {
  if (common) return common;
  const response = await fetch(`${MODULE_PATH}/data/common-knowledge.json`);
  common = (await response.json()).systems ?? {};
  return common;
}

/** The list once loaded (empty before): for synchronous use while drawing. */
export const commonKnowledge = () => common ?? {};

let ranks = null;

/**
 * A system's place in the common-knowledge list, which runs from the most
 * famous (Coruscant) down: the map labels the famous first. Systems outside
 * the list come after.
 */
export function fameRank(id) {
  if (!common) return Infinity;
  ranks ??= new Map(Object.keys(common).map((key, i) => [key, i]));
  return ranks.get(id) ?? Infinity;
}

/** Gives `users` the common knowledge, raising only. Returns the number of users changed. */
export async function applyCommonKnowledge(users, galaxySystems) {
  const list = await loadCommonKnowledge();
  const byLevel = new Map();
  for (const [id, level] of Object.entries(list)) {
    if (!galaxySystems[id]) continue;
    if (!byLevel.has(level)) byLevel.set(level, []);
    byLevel.get(level).push(id);
  }
  let changed = 0;
  for (const [level, ids] of byLevel) changed = Math.max(changed, await setLevel(users, ids, level, { raise: true }));
  return changed;
}

/** Is a system important (labelled first)? The GM's mark wins over the list. */
export function isImportant(id, sys) {
  if (sys?.imp !== undefined) return !!sys.imp;
  return id in commonKnowledge();
}
