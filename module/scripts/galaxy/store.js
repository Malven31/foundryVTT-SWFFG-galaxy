// The galaxy's data: one journal entry per world, owned by the GM. Its flags
// hold the settings (`meta`) and the systems:
//   {[id]: {n: name, s: sector, ss: subsector, r: region code, g: grid square,
//           x, y (grid squares), ind?: 1 independent, sw?: SWGalacticMap details,
//           m?: 1 moved by the GM, imp?: 1/0 important (labels) set by the GM}}
// Foundry sends every world document to every client, so players read the
// list too (hidden in the interface only; see docs/DESIGN.md).

import { MODULE } from '../constants.js';

/** Fired (Hooks.callAll) with the changed part of the module's flags. */
export const CHANGED_HOOK = 'swffgGalaxy.changed';

let lastEntry = null;

/** The galaxy journal entry, or null before the first import. */
export function galaxyEntry() {
  // Asked for all the time: the one found last, while it still is.
  const last = lastEntry;
  if (last && game.journal?.get(last.id) === last && last.flags?.[MODULE]?.galaxy === true) return last;
  return (lastEntry = game.journal?.find((j) => j.flags?.[MODULE]?.galaxy === true) ?? null);
}

/** All systems, keyed by id (the live flag object: do not mutate). */
export function systems() {
  return galaxyEntry()?.flags?.[MODULE]?.systems ?? {};
}

/** The galaxy's settings: {version, masterSeed, importedAt, count, enriched, sources}. */
export function meta() {
  return galaxyEntry()?.flags?.[MODULE]?.meta ?? null;
}

/**
 * Saves an imported galaxy. On a re-import, positions the GM moved and the
 * GM's "important" marks are kept; systems missing from the new list go.
 */
export async function saveImport(newSystems, newMeta) {
  const entry = galaxyEntry();
  if (!entry) {
    return JournalEntry.create({
      name: game.i18n.localize('SWFFG_GALAXY.Store.EntryName'),
      ownership: { default: CONST.DOCUMENT_OWNERSHIP_LEVELS.NONE },
      flags: { [MODULE]: { galaxy: true, meta: newMeta, systems: newSystems } },
    });
  }
  const old = systems();
  for (const [id, rec] of Object.entries(newSystems)) {
    const prev = old[id];
    if (!prev) continue;
    if (prev.m) Object.assign(rec, { x: prev.x, y: prev.y, m: 1 });
    if (prev.imp !== undefined) rec.imp = prev.imp;
  }
  // Replace the list as a whole: an update would merge into the old one.
  await entry.update({ [`flags.${MODULE}.-=systems`]: null }, { render: false });
  return entry.update({ [`flags.${MODULE}.systems`]: newSystems, [`flags.${MODULE}.meta`]: newMeta });
}

/** Changes fields of some systems: {id: {field: value}}; a null value removes the field. */
export async function updateSystems(changes) {
  const entry = galaxyEntry();
  if (!entry) return null;
  const update = {};
  for (const [id, patch] of Object.entries(changes)) {
    for (const [k, v] of Object.entries(patch)) {
      if (v === null) update[`flags.${MODULE}.systems.${id}.-=${k}`] = null;
      else update[`flags.${MODULE}.systems.${id}.${k}`] = v;
    }
  }
  return entry.update(update);
}

/** Relays galaxy changes as CHANGED_HOOK, so views don't watch journal entries. */
export function registerStoreHooks() {
  const relay = (doc, change) => {
    if (doc.flags?.[MODULE]?.galaxy !== true) return;
    const flags = change?.flags?.[MODULE];
    if (flags) Hooks.callAll(CHANGED_HOOK, flags);
  };
  Hooks.on('createJournalEntry', (doc) => relay(doc, { flags: { [MODULE]: doc.flags[MODULE] } }));
  Hooks.on('updateJournalEntry', relay);
  Hooks.on('deleteJournalEntry', (doc) => {
    if (doc.flags?.[MODULE]?.galaxy === true) Hooks.callAll(CHANGED_HOOK, { systems: null });
  });
}
