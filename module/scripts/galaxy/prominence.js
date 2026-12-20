// How much a system stands out on the galaxy map from afar (see
// docs/DESIGN.md, Galaxy map): the famous and the most populated first, then
// those on a major trade route, then those on a thinner lane.
//
// A system's population is its most populated body's: from its page once
// frozen (the GM's edits included), else generated from its seed like the
// system window does. Generating takes about half a millisecond a system, so
// it runs in the render workers, in the background, and is kept in this
// browser's storage until the system's generator input changes.

import { MODULE } from '../constants.js';
import { engine } from '../editor-window.js';
import { canonOf, loadLore, seedOf, upgradeData } from './systems.js';
import { galaxyEntry, meta } from './store.js';

const SLICE_MS = 12; // generating time per slice, between frames
const storageKey = () => `${MODULE}.populations.${game.world.id}`;

const populations = new Map(); // system id -> order of magnitude of its most populated body
const listeners = new Set();
let queue = Promise.resolve();

/** A system's population, as an order of magnitude (9: billions), or undefined while unknown. */
export const populationOf = (id) => populations.get(id);

/** Calls `fn` when some populations changed. Returns the function that stops it. */
export function onPopulationChange(fn) {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

const changed = () => {
  for (const fn of listeners) fn();
};

/** The population of a system's game data: its most populated body's. */
function topPopulation(data) {
  let top = 0;
  for (const b of upgradeData(data)?.bodies ?? []) {
    top = Math.max(top, b.population ?? 0);
    for (const m of b.moons ?? []) top = Math.max(top, m.population ?? 0);
  }
  return top;
}

/** FNV-1a: a short fingerprint of a system's generator input. */
function hash(text) {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return h >>> 0;
}

function readCache(version) {
  try {
    const c = JSON.parse(localStorage.getItem(storageKey()) ?? 'null');
    if (c?.v === version && c.s === (meta()?.masterSeed ?? 0)) return c.p ?? {};
  } catch {
    /* none, or unreadable: generated again */
  }
  return {};
}

function writeCache(version, cache) {
  try {
    localStorage.setItem(storageKey(), JSON.stringify({ v: version, s: meta()?.masterSeed ?? 0, p: cache }));
  } catch (e) {
    console.warn(`${MODULE} | populations not kept in this browser:`, e);
  }
}

/** The galaxy's systems with at least 10^`min` inhabitants, outside regions `exclude` (populations generated if needed). */
export async function populousSystems(all, min, exclude = []) {
  const ids = Object.keys(all).filter((id) => !exclude.includes(all[id].r));
  await ensurePopulations(ids);
  return ids.filter((id) => (populations.get(id) ?? 0) >= min);
}

/**
 * Makes the populations of systems `ids` known: at once for frozen and
 * already kept ones, in the background for the others; resolves when they
 * are. The listeners (onPopulationChange) are called once at the end when
 * some changed. Calls run one after the other. Populations known already
 * are kept, unless `fresh` (a route changed: the generator's input too).
 */
export function ensurePopulations(ids, { fresh = false } = {}) {
  queue = queue.then(() => run(fresh ? ids : ids.filter((id) => !populations.has(id)))).catch((e) => console.error(`${MODULE} | populations`, e));
  return queue;
}

async function run(ids) {
  if (!ids.length) return;
  const entry = galaxyEntry();
  if (!entry) return;
  const frozen = new Map();
  for (const page of entry.pages) {
    const f = page.flags?.[MODULE];
    if (f?.system && f.data) frozen.set(f.system, f.data);
  }
  await loadLore();
  const eng = await engine();
  const version = eng.version;
  const cache = readCache(version);
  let moved = false;
  let generated = 0;
  const set = (id, pop) => {
    if (populations.get(id) !== pop) moved = true;
    populations.set(id, pop);
  };
  const todo = []; // {id, h, canon}: to generate
  let slice = performance.now();
  for (const id of ids) {
    if (frozen.has(id)) {
      set(id, topPopulation(frozen.get(id)));
      continue;
    }
    if (performance.now() - slice > SLICE_MS) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      slice = performance.now();
    }
    const canon = canonOf(id);
    if (!canon) continue;
    const h = hash(JSON.stringify(canon));
    const kept = cache[id];
    if (kept?.[0] === h) set(id, kept[1]);
    else todo.push({ id, h, canon });
  }
  const keep = (t, pop) => {
    cache[t.id] = [t.h, pop];
    set(t.id, pop);
    generated++;
  };
  let pops = null;
  if (todo.length) {
    try {
      // In the render workers, all at once.
      pops = await eng.galaxyPopulations(todo.map((t) => [seedOf(t.id), t.canon]));
    } catch (e) {
      console.warn(`${MODULE} | populations not generated in the workers, now here:`, e);
    }
  }
  if (pops) todo.forEach((t, i) => keep(t, pops[i]));
  else {
    for (const t of todo) {
      if (performance.now() - slice > SLICE_MS) {
        await new Promise((resolve) => setTimeout(resolve, 0));
        slice = performance.now();
      }
      try {
        keep(t, topPopulation(eng.galaxySystem(seedOf(t.id), t.canon).data));
      } catch (e) {
        console.warn(`${MODULE} | population of ${t.id} not generated:`, e);
      }
    }
  }
  if (generated) writeCache(version, cache);
  if (moved) changed();
}

/** A frozen system's data changed (the GM's edits): its population follows. */
export function registerProminenceHooks() {
  const onPage = (page) => {
    const f = page.flags?.[MODULE];
    if (!f?.system || !f.data || page.parent !== galaxyEntry()) return;
    const pop = topPopulation(f.data);
    if (populations.get(f.system) === pop) return;
    populations.set(f.system, pop);
    changed();
  };
  Hooks.on('createJournalEntryPage', onPage);
  Hooks.on('updateJournalEntryPage', onPage);
}
