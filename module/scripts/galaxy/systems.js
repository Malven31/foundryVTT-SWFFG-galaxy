// Galaxy systems in full: generator settings and game data, generated from
// the system's seed and what is known of it, and its picture.
//
// A system is frozen the first time a player charts it: its settings and
// data are saved in a page of the Galaxy journal entry (page flags `system`,
// `config`, `data`, `generator`, `img`; the page text is the GM's lore) and
// never generated again. The active GM's client freezes systems and renders
// their pictures into worlds/<world>/galaxy/systems. Until then, any client
// can generate a system and render its picture on the fly (not saved).

import { LEVELS, MODULE } from '../constants.js';
import { engine, uploadImage } from '../editor-window.js';
import { systemSeed } from './build.js';
import { knowledgeOf, players } from './knowledge.js';
import { galaxyEntry, meta, systems } from './store.js';

/** A body's name for display: a few famous names are translated (Forest Moon of Endor). */
export function bodyLabel(name) {
  const key = `SWFFG_GALAXY.BodyNames.${name}`;
  return name && game.i18n.has(key) ? game.i18n.localize(key) : name;
}

/** Size of saved and on-the-fly pictures: half the full map, same layout. */
export const PICTURE = { width: 2088, height: 1440 };

/** What is known of a system, for the generator (see rust/src/canon.rs). */
export function canonOf(id) {
  const s = systems()[id];
  if (!s) return null;
  const sw = s.sw ?? {};
  return {
    name: s.n,
    sector: s.s ?? '',
    region: s.r ?? '',
    independent: !!s.ind,
    route: false, // routes come with step 4
    suns: sw.su ?? null,
    moons: sw.mo ?? null,
    slot: sw.po ?? null,
    gravity: sw.gr ?? null,
    day: sw.ld ?? null,
    year: sw.ly ?? null,
    kind: s.k ?? null,
  };
}

export const seedOf = (id) => systemSeed(meta()?.masterSeed ?? 0, id);

/** The page a system is frozen in, or null. */
export function frozenPage(id) {
  return galaxyEntry()?.pages.find((p) => p.flags?.[MODULE]?.system === id) ?? null;
}

/**
 * A system in full: {id, config, data, page, img}. Frozen systems come from
 * their page; the others are generated now and not saved (page null).
 */
export async function systemDefinition(id) {
  const page = frozenPage(id);
  const f = page?.flags?.[MODULE];
  if (f?.config) return { id, config: f.config, data: f.data ?? null, page, img: f.img ?? null };
  const canon = canonOf(id);
  if (!canon) return null;
  const { config, data } = (await engine()).galaxySystem(seedOf(id), canon);
  return { id, config, data, page: null, img: null };
}

/* -------------------------------------------- */
/*  Freezing (active GM only)                   */
/* -------------------------------------------- */

const isFreezer = () => game.user.isGM && game.users.activeGM?.id === game.user.id;
const freezing = new Set();

/** Freezes the systems `ids` not frozen yet. Returns how many were. */
export async function freezeSystems(ids) {
  const entry = galaxyEntry();
  if (!game.user.isGM || !entry) return 0;
  const all = systems();
  const todo = [...new Set(ids)].filter((id) => all[id] && !freezing.has(id) && !frozenPage(id));
  if (!todo.length) return 0;
  todo.forEach((id) => freezing.add(id));
  try {
    const eng = await engine();
    const pages = todo.map((id) => {
      const { config, data } = eng.galaxySystem(seedOf(id), canonOf(id));
      return {
        name: all[id].n,
        type: 'text',
        text: { content: '' },
        flags: { [MODULE]: { system: id, config, data, generator: eng.version, frozenAt: Date.now() } },
      };
    });
    await entry.createEmbeddedDocuments('JournalEntryPage', pages);
  } finally {
    todo.forEach((id) => freezing.delete(id));
  }
  queuePictures(todo);
  return todo.length;
}

/** Freezes every system some player has charted. */
export function freezeCharted() {
  const ids = new Set();
  for (const user of players()) {
    for (const [id, level] of Object.entries(knowledgeOf(user))) if (level >= LEVELS.CHARTED) ids.add(id);
  }
  return freezeSystems([...ids]);
}

export function registerSystemHooks() {
  // Whoever raised a player's knowledge (GM, datapad, common knowledge), the
  // active GM's client freezes what is now charted.
  Hooks.on('updateUser', (user, change) => {
    const known = change.flags?.[MODULE]?.known;
    if (!known || !isFreezer() || user.isGM) return;
    const ids = Object.entries(known)
      .filter(([key, level]) => !key.startsWith('-=') && level >= LEVELS.CHARTED)
      .map(([key]) => key);
    if (ids.length) freezeSystems(ids);
  });
  Hooks.once('ready', async () => {
    if (!isFreezer() || !galaxyEntry()) return;
    await freezeCharted();
    // Pictures a previous session did not finish.
    queuePictures(galaxyEntry().pages.filter((p) => p.flags?.[MODULE]?.system && !p.flags[MODULE].img).map((p) => p.flags[MODULE].system));
  });
}

/* -------------------------------------------- */
/*  Pictures                                    */
/* -------------------------------------------- */

/** Renders a system's picture (WebP blob) with the generator's workers. */
export async function renderPicture(config) {
  const eng = await engine();
  const { blob } = await eng.renderer.exportImage({ ...config, ...PICTURE }, { format: 'image/webp', quality: 0.88 });
  return blob;
}

const saving = new Map(); // id -> Promise<path>

/** Renders and saves a frozen system's picture (GM). Returns its path. */
function savePicture(id) {
  if (!saving.has(id)) {
    const job = (async () => {
      const page = frozenPage(id);
      const f = page?.flags?.[MODULE];
      if (!f?.config) return null;
      if (f.img) return f.img;
      const blob = await renderPicture(f.config);
      const path = await uploadImage(blob, `${id}.webp`, `worlds/${game.world.id}/galaxy/systems`);
      await page.update({ [`flags.${MODULE}.img`]: path });
      return path;
    })();
    saving.set(id, job);
    const done = () => saving.delete(id);
    job.then(done, done);
  }
  return saving.get(id);
}

const queue = [];
let draining = false;

/** Saves the pictures of frozen systems `ids` in the background, one at a time. */
function queuePictures(ids) {
  if (!game.user.isGM) return;
  queue.push(...ids);
  if (draining) return;
  draining = true;
  (async () => {
    try {
      while (queue.length) {
        const id = queue.shift();
        try {
          await savePicture(id);
        } catch (e) {
          console.error(`${MODULE} | picture of ${id} failed:`, e);
        }
      }
    } finally {
      draining = false;
    }
  })();
}

const live = new Map(); // `${id}|${config seed}` -> Promise<object URL>

/**
 * The picture of a system to show: its saved file, else (GM) rendered and
 * saved now, else rendered on the fly for this client.
 */
export function pictureOf(def) {
  if (def.img) return Promise.resolve(def.img);
  if (def.page && game.user.isGM) return savePicture(def.id);
  const key = `${def.id}|${def.config.seed}`;
  if (!live.has(key)) {
    const job = renderPicture(def.config).then((blob) => URL.createObjectURL(blob));
    job.catch(() => live.delete(key));
    live.set(key, job);
  }
  return live.get(key);
}
