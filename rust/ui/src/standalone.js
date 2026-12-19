// The editor as a page of its own: served by `spacegen ui` (native
// rendering on every core) or by any static web server (WebAssembly workers).
// Library, looks and the last session are kept in the browser's storage.

import { createEngine, newSeed } from './engine.js';
import { App, download } from './app.js';

const PREFIX = 'spacegen.';

function read(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(PREFIX + key)) ?? fallback;
  } catch {
    return fallback;
  }
}

function write(key, value) {
  try {
    localStorage.setItem(PREFIX + key, JSON.stringify(value));
  } catch (e) {
    throw new Error(`browser storage is full or disabled (${e?.name ?? e})`);
  }
}

const newId = () => globalThis.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;

const host = {
  kind: 'standalone',
  storage: {
    get: async (key) => read(key, null),
    set: async (key, value) => write(key, value),
  },
  library: {
    async list() {
      return Object.entries(read('library', {}))
        .map(([id, d]) => ({ id, name: d.name, sector: d.config?.sector, bodies: d.config?.bodies?.length, updated: d.updated }))
        .sort((a, b) => (b.updated ?? 0) - (a.updated ?? 0));
    },
    async load(id) {
      return read('library', {})[id]?.config ?? null;
    },
    async save({ id, name, config }) {
      const lib = read('library', {});
      const key = id ?? newId();
      lib[key] = { name, config, updated: Date.now() };
      write('library', lib);
      return key;
    },
    async remove(id) {
      const lib = read('library', {});
      delete lib[id];
      write('library', lib);
    },
  },
  presets: {
    list: () => read('presets', []),
    async save(name, look) {
      const list = read('presets', []).filter((p) => p.name !== name);
      list.push({ name, look });
      list.sort((a, b) => a.name.localeCompare(b.name));
      write('presets', list);
    },
    async remove(name) {
      write('presets', read('presets', []).filter((p) => p.name !== name));
    },
  },
  exportTargets: [{ id: 'download', label: 'Download', icon: 'export', run: async (_app, r) => download(r.blob, r.filename) }],
};

async function main() {
  const mount = document.getElementById('app');
  mount.innerHTML = '<div class="ssg-loading"><div><div class="orbit"></div>Loading the generator…</div></div>';
  try {
    const engine = await createEngine({ native: true });
    let config = null;
    let doc = null;
    const saved = read('autosave', null);
    if (saved?.config) {
      try {
        config = engine.normalize(saved.config);
        doc = saved.doc ?? null;
      } catch (e) {
        console.warn('[spacegen] last session could not be restored:', e);
      }
    }
    config ??= engine.randomSystem(newSeed());
    mount.replaceChildren();
    const app = new App({ mount, engine, host, config, doc });
    app.root.focus({ preventScroll: true });
    // Keep the very last edits too.
    addEventListener('pagehide', () => write('autosave', { config: app.store.get(), doc: app.doc }));
    globalThis.spacegen = app;
  } catch (e) {
    console.error(e);
    mount.innerHTML = '';
    const box = document.createElement('div');
    box.className = 'ssg-loading';
    box.innerHTML = '<div class="error"></div>';
    box.firstChild.textContent = `The generator failed to load: ${e?.message ?? e}`;
    mount.append(box);
  }
}

main();
