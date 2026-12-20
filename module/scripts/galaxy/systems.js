// Galaxy systems in full: generator settings and game data, generated from
// the system's seed and what is known of it, and its picture.
//
// A system is frozen the first time a player charts it: its settings and
// data are saved in a page of the Galaxy journal entry (page flags `system`,
// `config`, `data`, `generator`, `img`; the page text is the GM's lore) and
// never generated again. The active GM's client freezes systems and renders
// their pictures into worlds/<world>/galaxy/systems. Until then, any client
// can generate a system and render its picture on the fly (not saved).

import { LEVELS, MODULE, MODULE_PATH } from '../constants.js';
import { withoutText } from '../../editor/text.js';
import { engine, uploadImage } from '../editor-window.js';
import { systemSeed } from './build.js';
import { knowledgeOf, players } from './knowledge.js';
import { onMajorRoute } from './routes.js';
import { galaxyEntry, meta, systems } from './store.js';

/** Stations, shipyards and wrecks bear their world's name ("Kuat Shipyards", rust/src/extras.rs). */
const ORBITER = /^(.+) (Station|Shipyards|Wreck)$/;

/**
 * A body's name for display: a few famous names are translated (Forest Moon
 * of Endor), and what orbits a world after it ("Chantiers navals de Kuat";
 * `{de}` gives the French "de Kuat" or "d'Eriadu").
 */
export function bodyLabel(name) {
  const key = `SWFFG_GALAXY.BodyNames.${name}`;
  if (!name) return name;
  if (game.i18n.has(key)) return game.i18n.localize(key);
  const orbiter = ORBITER.exec(name);
  if (!orbiter) return name;
  const world = bodyLabel(orbiter[1]);
  const de = /^[aeiouyàâäéèêëîïôöùûü]/i.test(world) ? `d'${world}` : `de ${world}`;
  return game.i18n.format(`SWFFG_GALAXY.Orbiters.${orbiter[2]}`, { name: world, de });
}

/** Size of saved and on-the-fly pictures: half the full map, same layout. */
export const PICTURE = { width: 2088, height: 1440 };

let lore = {}; // system id -> what the lore says of its main world (data/lore.json)
let loreLoading = null;

/**
 * Loads (once) what the films, series, books and sourcebooks say of famous
 * worlds: data/lore.json, `{systems: {[id]: {population, species, ...,
 * kind, gravity, day, year, moons: {[name]: {...}}}}}` (see rust/src/canon.rs, Lore).
 */
export function loadLore() {
  loreLoading ??= fetch(`${MODULE_PATH}/data/lore.json`)
    .then((r) => (r.ok ? r.json() : {}))
    .then((data) => (lore = data.systems ?? {}))
    .catch((e) => console.warn(`${MODULE} | lore of famous worlds not loaded:`, e));
  return loreLoading;
}

const LORE_GRAVITY = { light: 0.6, standard: 1, heavy: 1.5 };

/** What is known of a system, for the generator (see rust/src/canon.rs). Call loadLore() first. */
export function canonOf(id) {
  const s = systems()[id];
  if (!s) return null;
  const sw = s.sw ?? {};
  const known = lore[id] ?? null;
  return {
    name: s.n,
    sector: s.s ?? '',
    region: s.r ?? '',
    independent: !!s.ind,
    route: onMajorRoute(id),
    suns: sw.su ?? null,
    moons: sw.mo ?? null,
    slot: sw.po ?? null,
    gravity: sw.gr ?? LORE_GRAVITY[known?.gravity] ?? null,
    day: sw.ld ?? known?.day ?? null,
    year: sw.ly ?? known?.year ?? null,
    kind: s.k ?? known?.kind ?? null,
    lore: known,
  };
}

/** Populations of the first data format (0 none … 5 trillions) as orders of magnitude. */
const OLD_POPULATION = [0, 2, 3, 6, 9, 12];

/**
 * A system's game data in today's format: version 2 counts populations in
 * orders of magnitude (data saved before has no `v`).
 */
export function upgradeData(data) {
  if (!data || (data.v ?? 1) >= 2) return data;
  const body = (b) => {
    if (!b) return b;
    const out = { ...b, moons: (b.moons ?? []).map(body) };
    if (Number.isInteger(b.population)) out.population = OLD_POPULATION[b.population] ?? b.population;
    return out;
  };
  return { ...data, v: 2, bodies: (data.bodies ?? []).map(body) };
}

export const seedOf = (id) => systemSeed(meta()?.masterSeed ?? 0, id);

/**
 * The galaxy's pages by system id (the first of each), built when needed:
 * pages created or deleted drop it (registerSystemHooks).
 */
let pageIndex = null; // {entry, pages: Map}

/** The page a system is frozen in, or null. */
export function frozenPage(id) {
  const entry = galaxyEntry();
  if (!entry) return null;
  if (pageIndex?.entry !== entry) {
    const pages = new Map();
    for (const p of entry.pages) {
      const sys = p.flags?.[MODULE]?.system;
      if (sys && !pages.has(sys)) pages.set(sys, p);
    }
    pageIndex = { entry, pages };
  }
  return pageIndex.pages.get(id) ?? null;
}

/**
 * A system in full: {id, config, data, page, img}. Frozen systems come from
 * their page; the others are generated now and not saved (page null).
 */
export async function systemDefinition(id) {
  const page = frozenPage(id);
  const f = page?.flags?.[MODULE];
  if (f?.config) return { id, config: f.config, data: upgradeData(f.data) ?? null, page, img: f.img ?? null };
  await loadLore();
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
const FREEZE_BATCH = 100; // pages per request

/**
 * About how long the active GM's client takes to draw and save one picture,
 * in seconds: the queue draws one every ~0.9 s on 8 cores, then uploads it.
 */
export const PICTURE_SECONDS = 2;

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
    await loadLore();
    // In batches: a bulk reveal can chart a whole region at once.
    for (let i = 0; i < todo.length; i += FREEZE_BATCH) {
      const pages = todo.slice(i, i + FREEZE_BATCH).map((id) => {
        const { config, data } = eng.galaxySystem(seedOf(id), canonOf(id));
        return {
          name: all[id].n,
          type: 'text',
          text: { content: '' },
          flags: { [MODULE]: { system: id, config, data, generator: eng.version, frozenAt: Date.now() } },
        };
      });
      await entry.createEmbeddedDocuments('JournalEntryPage', pages);
    }
  } finally {
    todo.forEach((id) => freezing.delete(id));
  }
  queuePictures(todo);
  return todo.length;
}

/** The page of system `id`, frozen now if it was not (GM). */
export async function ensureFrozen(id) {
  await freezeSystems([id]);
  return frozenPage(id);
}

/**
 * Game data for an edited config: generated afresh for it, but a body that
 * keeps its name keeps its data (the GM's edits survive moving it or adding
 * others), and the system keeps its faction and Imperial presence. A body
 * destroyed further (or restored) takes its new data: a world turned to
 * rocks has nobody left. Its moons keep theirs.
 */
function carryData(old, oldConfig, fresh, config) {
  if (!old) return fresh;
  const out = { ...fresh, faction: old.faction ?? fresh.faction, imperial: old.imperial ?? fresh.imperial };
  const stage = (b) => b?.ruin ?? 'intact';
  const oldIndex = new Map((oldConfig?.bodies ?? []).map((b, i) => [`${b.type}|${b.name}`, i]));
  out.bodies = (fresh.bodies ?? []).map((bd, i) => {
    const body = config.bodies[i];
    const j = oldIndex.get(`${body?.type}|${body?.name}`);
    const prev = j === undefined ? null : old.bodies?.[j];
    if (!prev) return bd;
    const before = oldConfig.bodies[j];
    const moonIndex = new Map((before.moons ?? []).map((m, k) => [m.name, k]));
    const moons = (bd?.moons ?? []).map((md, k) => {
      const at = moonIndex.get(body.moons?.[k]?.name);
      const same = at !== undefined && stage(before.moons[at]) === stage(body.moons[k]);
      return same ? (prev.moons?.[at] ?? md) : md;
    });
    const own = stage(before) === stage(body) ? prev : bd;
    return bd?.moons ? { ...own, moons } : own;
  });
  return out;
}

/**
 * Saves a system's settings edited in the generator editor (GM): its game
 * data follows (carryData), and its picture is drawn again.
 */
export async function saveEditedConfig(id, config) {
  const page = await ensureFrozen(id);
  if (!page) return null;
  const f = page.flags[MODULE];
  const eng = await engine();
  await loadLore();
  config = eng.normalize(config);
  const data = carryData(upgradeData(f.data), f.config, eng.gameData(config, canonOf(id), seedOf(id)), config);
  // Replaced whole ("-=" first, quietly): an update would merge into the old settings.
  await page.update({ [`flags.${MODULE}.-=config`]: null, [`flags.${MODULE}.-=data`]: null, [`flags.${MODULE}.-=img`]: null }, { [QUIET]: true });
  await page.update({ [`flags.${MODULE}.config`]: config, [`flags.${MODULE}.data`]: data, [`flags.${MODULE}.edited`]: Date.now(), [`flags.${MODULE}.generator`]: eng.version });
  queuePictures([id]);
  return page;
}

/** An update option: a first step of a replacement, which windows ignore. */
export const QUIET = 'swffgGalaxyQuiet';

/** Saves a system's game data edited by the GM ({home, faction, imperial, bodies}), and the GM's notes. */
export async function saveSystemData(id, data, notes = undefined) {
  const page = await ensureFrozen(id);
  if (!page) return null;
  await page.update({ [`flags.${MODULE}.-=data`]: null }, { [QUIET]: true });
  const set = { [`flags.${MODULE}.data`]: data };
  if (notes !== undefined) set[`flags.${MODULE}.notes`] = notes || null;
  return page.update(set);
}

/**
 * Makes system `id` a Foundry scene for an encounter (GM): its full map,
 * without names (players read the names they know in the system window).
 */
export async function createSystemScene(id) {
  const def = await systemDefinition(id);
  if (!def) return null;
  const eng = await engine();
  const cfg = withoutText(def.config);
  const { blob, width, height } = await eng.renderer.exportImage(cfg, { format: 'image/webp', quality: 0.9 });
  const src = await uploadImage(blob, `${id}-scene.webp`, `worlds/${game.world.id}/galaxy/scenes`);
  return Scene.create({
    name: systems()[id]?.n ?? def.config.name,
    width,
    height,
    padding: 0,
    backgroundColor: cfg.background?.color ?? '#000000',
    background: { src },
    grid: { type: CONST.GRID_TYPES.GRIDLESS },
    tokenVision: false,
    flags: { [MODULE]: { systemConfig: def.config, system: id } },
  });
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
  for (const hook of ['createJournalEntryPage', 'deleteJournalEntryPage']) Hooks.on(hook, () => (pageIndex = null));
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
    queueMissingPictures();
  });
}

/** Draws, in the background, the pictures of frozen systems that have none (active GM). */
export function queueMissingPictures() {
  if (!isFreezer() || !galaxyEntry()) return;
  queuePictures(galaxyEntry().pages.filter((p) => p.flags?.[MODULE]?.system && !p.flags[MODULE].img).map((p) => p.flags[MODULE].system));
}

/* -------------------------------------------- */
/*  Pictures                                    */
/* -------------------------------------------- */

/**
 * Renders a system's picture (WebP blob) with the generator's workers, at
 * `scale` of the saved size (same layout). `priority`: lower runs first.
 */
export async function renderPicture(config, { scale = 1, priority = -1 } = {}) {
  const eng = await engine();
  const size = { width: Math.round(PICTURE.width * scale), height: Math.round(PICTURE.height * scale) };
  const { blob } = await eng.renderer.exportImage({ ...config, ...size }, { format: 'image/webp', quality: 0.88, priority });
  return blob;
}

/**
 * While a picture is drawn, smaller versions come first, each sharper than
 * the last: 1/8, 1/4, then 1/2 of the size. They are cheap (a third of the
 * full picture together) and jump the queue.
 */
const STAGES = [8, 4, 2];
const previews = new Map(); // key -> [Promise<object URL>] by stage
const ready = new Set(); // keys whose full picture is done

const pictureKey = (def) => `${def.id}|${def.config.seed}|${def.page?.flags?.[MODULE]?.edited ?? 0}`;

/**
 * Starts (or joins) the previews of `def`'s picture, before the full one is
 * submitted so they run first. `finished` resolves once the full picture is
 * there: true, or false if it failed. Each preview sharper than the last one
 * shown goes to `onStage(url, stage)`, until the full picture is there.
 */
function previewStages(def, finished, onStage) {
  const key = pictureKey(def);
  if (ready.has(key)) return;
  let jobs = previews.get(key);
  if (!jobs) {
    jobs = STAGES.map((div, i) =>
      renderPicture(def.config, { scale: 1 / div, priority: -1 - STAGES.length + i }).then((blob) => URL.createObjectURL(blob)),
    );
    previews.set(key, jobs);
    finished.then((ok) => {
      if (ok) ready.add(key);
      // Kept a little while for windows still swapping to the full picture.
      setTimeout(() => {
        previews.delete(key);
        for (const job of jobs) job.then((url) => URL.revokeObjectURL(url), () => {});
      }, 10000);
    });
  }
  let done = false;
  let shown = -1;
  finished.then(() => (done = true));
  jobs.forEach((job, i) =>
    job.then(
      (url) => {
        if (done || i <= shown) return;
        shown = i;
        onStage(url, i);
      },
      () => {},
    ),
  );
}

const saving = new Map(); // id -> Promise<path>

/**
 * Renders and saves a frozen system's picture (GM). Returns its path.
 * `priority`: of its jobs (pictures saved in the background come after
 * those someone waits for).
 */
function savePicture(id, priority = -1) {
  if (!saving.has(id)) {
    const job = (async () => {
      const page = frozenPage(id);
      const f = page?.flags?.[MODULE];
      if (!f?.config) return null;
      if (f.img) return f.img;
      const blob = await renderPicture(f.config, { priority });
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
let drainers = 0;
/**
 * Pictures saved together: one alone leaves most workers waiting on its
 * largest body.
 */
const PICTURES_AT_ONCE = 2;

/** Saves the pictures of frozen systems `ids` in the background, a few at a time. */
function queuePictures(ids) {
  if (!game.user.isGM) return;
  queue.push(...ids);
  for (; drainers < PICTURES_AT_ONCE && queue.length; drainers++) {
    (async () => {
      try {
        while (queue.length) {
          const id = queue.shift();
          try {
            await savePicture(id, 0);
          } catch (e) {
            console.error(`${MODULE} | picture of ${id} failed:`, e);
          }
        }
      } finally {
        drainers--;
      }
    })();
  }
}

const live = new Map(); // pictureKey -> Promise<object URL>

/**
 * The picture of a system to show: its saved file, else (GM) rendered and
 * saved now, else rendered on the fly for this client. While it is drawn,
 * `onStage(url, stage)` gets smaller, blurrier versions first (previewStages).
 */
export function pictureOf(def, onStage = null) {
  if (def.img) return Promise.resolve(def.img);
  let settle;
  const finished = new Promise((resolve) => (settle = resolve));
  if (onStage) previewStages(def, finished, onStage);
  let full;
  if (def.page && game.user.isGM) full = savePicture(def.id);
  else {
    const key = pictureKey(def);
    if (!live.has(key)) {
      const job = renderPicture(def.config).then((blob) => URL.createObjectURL(blob));
      job.catch(() => live.delete(key));
      live.set(key, job);
    }
    full = live.get(key);
  }
  full.then(() => settle(true), () => settle(false));
  return full;
}
