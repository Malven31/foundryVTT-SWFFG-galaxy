// Saving the galaxy to a JSON file and loading it back (GM): a backup, or a
// galaxy moved to another world. The file holds the galaxy's flags (settings,
// systems, routes, markers, common knowledge) and its system pages (settings,
// game data, lore, GM notes); optionally what each player knows, by user
// name (ids differ between worlds). Pictures stay files on disk: loaded in
// another world, a galaxy draws them again.
//
//   {format: 'swffg-galaxy-backup', version: 1, module, world, savedAt,
//    galaxy: {meta, systems, routes, routesShipped, markers, common},
//    pages: [{name, text, flags}],
//    knowledge?: {[user name]: {known, bodies, routes, sectors, markers, commonGiven}}}

import { MODULE } from '../constants.js';
import { players } from './knowledge.js';
import { galaxyEntry } from './store.js';
import { queueMissingPictures } from './systems.js';

export const BACKUP_FORMAT = 'swffg-galaxy-backup';
const BACKUP_VERSION = 1;
const KNOWLEDGE_FIELDS = ['known', 'bodies', 'routes', 'sectors', 'markers', 'commonGiven'];
const BATCH = 100; // pages per request

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);

/** The galaxy as a backup object (null without a galaxy). */
export function backupData({ knowledge = true } = {}) {
  const entry = galaxyEntry();
  if (!entry) return null;
  const galaxy = foundry.utils.deepClone(entry.flags[MODULE]);
  delete galaxy.galaxy;
  const pages = entry.pages
    .filter((p) => p.flags?.[MODULE]?.system)
    .map((p) => ({ name: p.name, text: p.text?.content ?? '', flags: foundry.utils.deepClone(p.flags[MODULE]) }));
  const out = {
    format: BACKUP_FORMAT,
    version: BACKUP_VERSION,
    module: game.modules.get(MODULE)?.version ?? null,
    world: game.world.id,
    savedAt: Date.now(),
    galaxy,
    pages,
  };
  if (knowledge) {
    out.knowledge = {};
    for (const user of players()) {
      const f = user.flags?.[MODULE] ?? {};
      const k = {};
      for (const field of KNOWLEDGE_FIELDS) if (f[field] !== undefined) k[field] = foundry.utils.deepClone(f[field]);
      out.knowledge[user.name] = k;
    }
  }
  return out;
}

/** Downloads the galaxy as a JSON file. */
export function exportGalaxy(options) {
  const data = backupData(options);
  if (!data) return false;
  const d = new Date();
  const date = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
  saveDataToFile(JSON.stringify(data), 'application/json', `galaxy-${game.world.id}-${date}.json`);
  return true;
}

/**
 * Replaces the galaxy with a backup object: its flags and system pages, and
 * with `knowledge` what the players of the same names knew. Picture paths are
 * kept only in the world they were saved in. Returns {systems, pages, users}.
 */
export async function importGalaxy(data, { knowledge = true } = {}) {
  if (data?.format !== BACKUP_FORMAT || !data.galaxy?.systems || !Array.isArray(data.pages)) throw new Error(t('Backup.NotBackup'));
  const flags = { ...data.galaxy, galaxy: true };
  let entry = galaxyEntry();
  if (!entry) {
    entry = await JournalEntry.create({
      name: t('Store.EntryName'),
      ownership: { default: CONST.DOCUMENT_OWNERSHIP_LEVELS.NONE },
      flags: { [MODULE]: flags },
    });
  } else {
    // Replaced whole ("-=" first): an update would merge into the old galaxy.
    const clear = {};
    for (const key of Object.keys(entry.flags[MODULE] ?? {})) if (key !== 'galaxy') clear[`flags.${MODULE}.-=${key}`] = null;
    await entry.update(clear, { render: false });
    await entry.update({ [`flags.${MODULE}`]: flags });
  }

  // The system pages: the file's replace the old ones.
  const old = entry.pages.filter((p) => p.flags?.[MODULE]?.system).map((p) => p.id);
  for (let i = 0; i < old.length; i += BATCH) await entry.deleteEmbeddedDocuments('JournalEntryPage', old.slice(i, i + BATCH));
  const sameWorld = data.world === game.world.id;
  const pages = data.pages
    .filter((p) => p?.flags?.system && flags.systems[p.flags.system])
    .map((p) => {
      const f = foundry.utils.deepClone(p.flags);
      if (!sameWorld) delete f.img;
      return { name: p.name, type: 'text', text: { content: p.text ?? '' }, flags: { [MODULE]: f } };
    });
  for (let i = 0; i < pages.length; i += BATCH) await entry.createEmbeddedDocuments('JournalEntryPage', pages.slice(i, i + BATCH));

  // Knowledge, by user name: replaced whole too.
  let users = 0;
  if (knowledge && data.knowledge) {
    const clears = [];
    const sets = [];
    for (const user of players()) {
      const k = data.knowledge[user.name];
      if (!k) continue;
      const clear = { _id: user.id };
      const set = { _id: user.id };
      for (const field of KNOWLEDGE_FIELDS) {
        if (user.flags?.[MODULE]?.[field] !== undefined) clear[`flags.${MODULE}.-=${field}`] = null;
        if (k[field] !== undefined) set[`flags.${MODULE}.${field}`] = k[field];
      }
      clears.push(clear);
      sets.push(set);
    }
    if (clears.length) await User.updateDocuments(clears);
    if (sets.length) await User.updateDocuments(sets);
    users = sets.length;
  }
  queueMissingPictures();
  return { systems: Object.keys(flags.systems).length, pages: pages.length, users };
}
