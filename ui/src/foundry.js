// Foundry VTT module: the editor in a window, systems kept in the world, and
// exported maps turned into scenes. Rendering runs in WebAssembly workers
// (a module cannot load native code); the page's own UI is the same as the
// standalone app's, mounted in a shadow root so neither styles leak.
//
// API: game.modules.get('space-system-generator').api.open({config?, sceneId?})

import { createEngine } from './engine.js';
import { App, download } from './app.js';

const MODULE = 'space-system-generator';
const CSS_URL = new URL('../styles/app.css', import.meta.url).href;

let enginePromise = null;
const engine = () => (enginePromise ??= createEngine({ native: false }));

let EditorWindow = null;
let instance = null;

const slug = (s) => (s || 'system').toLowerCase().normalize('NFKD').replace(/[^\w]+/g, '-').replace(/^-|-$/g, '') || 'system';
const FilePickerClass = () => foundry.applications?.apps?.FilePicker?.implementation ?? globalThis.FilePicker;
const clone = (v) => foundry.utils.deepClone(v);

// ---- settings -------------------------------------------------------------------

Hooks.once('init', () => {
  game.settings.register(MODULE, 'library', { scope: 'world', config: false, type: Object, default: {} });
  game.settings.register(MODULE, 'presets', { scope: 'world', config: false, type: Object, default: {} });
  game.settings.register(MODULE, 'autosave', { scope: 'client', config: false, type: Object, default: {} });
  game.settings.register(MODULE, 'folder', {
    name: 'Map folder',
    hint: 'Folder of the user data where exported maps are uploaded.',
    scope: 'world',
    config: true,
    type: String,
    default: 'star-systems',
  });
  game.modules.get(MODULE).api = { open };
});

// ---- entry points -----------------------------------------------------------------

const element = (html) => (html instanceof HTMLElement ? html : html?.[0]);

Hooks.on('renderSceneDirectory', (_app, html) => {
  if (!game.user.isGM) return;
  const root = element(html);
  const actions = root?.querySelector('.header-actions');
  if (!actions || actions.querySelector('.ssg-open')) return;
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'ssg-open';
  b.innerHTML = '<i class="fa-solid fa-sun"></i> <span>Star System</span>';
  b.title = 'Create and edit star system maps';
  b.addEventListener('click', () => open());
  actions.append(b);
});

function sceneEntry(li) {
  const el = element(li);
  const id = el?.dataset?.documentId ?? el?.dataset?.entryId;
  return id ? game.scenes.get(id) : null;
}

const sceneContext = (_html, options) => {
  options.push({
    name: 'Edit star system',
    icon: '<i class="fa-solid fa-sun"></i>',
    condition: (li) => game.user.isGM && !!sceneEntry(li)?.getFlag(MODULE, 'config'),
    callback: (li) => {
      const scene = sceneEntry(li);
      open({ config: scene.getFlag(MODULE, 'config'), sceneId: scene.id, name: scene.name });
    },
  });
};
Hooks.on('getSceneDirectoryEntryContext', sceneContext);
Hooks.on('getSceneContextOptions', sceneContext);

/** Opens the editor (or brings it forward), optionally on a given system. */
export async function open({ config = null, sceneId = null, name = null } = {}) {
  if (!game.user.isGM) {
    ui.notifications.warn('Only a GM can edit star systems.');
    return null;
  }
  EditorWindow ??= defineWindow();
  if (instance?.rendered) {
    instance.bringToFront?.() ?? instance.bringToTop?.();
    if (config) instance.load(config, { id: null, name, sceneId });
    return instance;
  }
  instance = new EditorWindow({ initial: config ? { config, doc: { id: null, name, sceneId } } : null });
  await instance.render(true);
  return instance;
}

// ---- the window -------------------------------------------------------------------

function defineWindow() {
  const { ApplicationV2 } = foundry.applications.api;
  return class StarSystemEditor extends ApplicationV2 {
    static DEFAULT_OPTIONS = {
      id: 'space-system-generator',
      classes: ['ssg-window'],
      tag: 'section',
      window: { title: 'Star System Editor', icon: 'fa-solid fa-sun', resizable: true, minimizable: true },
      position: { width: 1400, height: 880 },
    };

    constructor({ initial = null, ...options } = {}) {
      super({
        ...options,
        position: { width: Math.min(1480, window.innerWidth - 60), height: Math.min(940, window.innerHeight - 40) },
      });
      this.initial = initial;
      this.app = null;
    }

    async _renderHTML() {
      return null;
    }

    _replaceHTML(_result, content) {
      if (this.host) return;
      this.host = document.createElement('div');
      this.host.className = 'ssg-host';
      content.append(this.host);
      const shadow = this.host.attachShadow({ mode: 'open' });
      shadow.innerHTML = `<link rel="stylesheet" href="${CSS_URL}"><div class="ssg-mount" style="width:100%;height:100%"></div>`;
      this.boot(shadow.querySelector('.ssg-mount'));
    }

    async boot(mount) {
      mount.innerHTML = '<div class="ssg-loading"><div><div class="orbit"></div>Loading the generator…</div></div>';
      try {
        const eng = await engine();
        let { config, doc } = this.initial ?? {};
        if (!config) {
          const saved = game.settings.get(MODULE, 'autosave');
          if (saved?.config) ({ config, doc } = saved);
        }
        try {
          config = config ? eng.normalize(config) : null;
        } catch (e) {
          console.warn(`${MODULE} | saved system could not be restored:`, e);
          config = null;
        }
        config ??= eng.randomSystem(Math.floor(Math.random() * 2 ** 52));
        mount.replaceChildren();
        this.app = new App({ mount, engine: eng, host: foundryHost(), config, doc: doc ?? { id: null } });
        this.app.root.focus({ preventScroll: true });
      } catch (e) {
        console.error(e);
        mount.innerHTML = '<div class="ssg-loading"><div class="error"></div></div>';
        mount.querySelector('.error').textContent = `The generator failed to load: ${e?.message ?? e}`;
      }
    }

    load(config, doc) {
      this.app?.load(config, doc);
    }

    async _onClose(options) {
      if (this.app) await game.settings.set(MODULE, 'autosave', { config: this.app.store.get(), doc: this.app.doc });
      this.app?.destroy();
      this.app = null;
      if (instance === this) instance = null;
      return super._onClose?.(options);
    }
  };
}

// ---- storage, presets, export targets ------------------------------------------------

function foundryHost() {
  const lib = () => game.settings.get(MODULE, 'library') ?? {};
  const presets = () => game.settings.get(MODULE, 'presets') ?? {};
  return {
    kind: 'foundry',
    storage: {
      get: async (key) => (key === 'autosave' ? game.settings.get(MODULE, 'autosave') : null),
      set: async (key, value) => {
        if (key === 'autosave') await game.settings.set(MODULE, 'autosave', value);
      },
    },
    library: {
      async list() {
        return Object.entries(lib())
          .map(([id, d]) => ({ id, name: d.name, sector: d.config?.sector, bodies: d.config?.bodies?.length, updated: d.updated }))
          .sort((a, b) => (b.updated ?? 0) - (a.updated ?? 0));
      },
      async load(id) {
        return clone(lib()[id]?.config ?? null);
      },
      async save({ id, name, config }) {
        const all = clone(lib());
        const key = id ?? foundry.utils.randomID();
        all[key] = { name, config, updated: Date.now() };
        await game.settings.set(MODULE, 'library', all);
        return key;
      },
      async remove(id) {
        const all = clone(lib());
        delete all[id];
        await game.settings.set(MODULE, 'library', all);
      },
    },
    presets: {
      list: () =>
        Object.entries(presets())
          .map(([name, look]) => ({ name, look }))
          .sort((a, b) => a.name.localeCompare(b.name)),
      async save(name, look) {
        await game.settings.set(MODULE, 'presets', { ...clone(presets()), [name]: look });
      },
      async remove(name) {
        const all = clone(presets());
        delete all[name];
        await game.settings.set(MODULE, 'presets', all);
      },
    },
    get exportTargets() {
      const sceneId = instance?.app?.doc?.sceneId;
      const scene = sceneId ? game.scenes.get(sceneId) : null;
      return [
        ...(scene ? [{ id: 'update', label: `Update "${scene.name}"`, icon: 'scene', run: (app, r) => updateScene(app, r, scene) }] : []),
        { id: 'scene', label: 'Create scene', icon: 'scene', run: (app, r) => createScene(app, r) },
        { id: 'download', label: 'Download', icon: 'export', run: async (_app, r) => download(r.blob, r.filename) },
      ];
    },
  };
}

/** Uploads an exported image to the map folder; returns its path. */
async function upload(blob, filename) {
  const FP = FilePickerClass();
  const folder = (game.settings.get(MODULE, 'folder') || 'star-systems').replace(/^\/+|\/+$/g, '');
  try {
    await FP.createDirectory('data', folder, {});
  } catch {
    // Already there.
  }
  // A fresh name each time, so scenes and caches never show a stale map.
  const dot = filename.lastIndexOf('.');
  const name = `${filename.slice(0, dot)}-${Date.now().toString(36)}${filename.slice(dot)}`;
  const file = new File([blob], name, { type: blob.type });
  const res = await FP.upload('data', folder, file, {}, { notify: false });
  if (!res?.path) throw new Error('the upload failed (check the folder setting and your permission to upload files)');
  return res.path;
}

async function createScene(app, r) {
  const cfg = r.config;
  const src = await upload(r.blob, r.filename);
  const scene = await Scene.create({
    name: cfg.name || 'Star system',
    width: r.width,
    height: r.height,
    padding: 0,
    backgroundColor: cfg.background?.color ?? '#000000',
    background: { src },
    grid: { type: CONST.GRID_TYPES.GRIDLESS },
    tokenVision: false,
    flags: { [MODULE]: { config: cfg } },
  });
  app.doc = { ...app.doc, sceneId: scene.id };
  app.toast(`Created scene "${scene.name}"`, 'info', { label: 'View', onclick: () => scene.view() });
}

async function updateScene(app, r, scene) {
  const src = await upload(r.blob, r.filename);
  // Drop the old config first: flags merge, and removed fields must not survive.
  await scene.unsetFlag(MODULE, 'config');
  await scene.update({
    width: r.width,
    height: r.height,
    'background.src': src,
    backgroundColor: r.config.background?.color ?? scene.backgroundColor,
    [`flags.${MODULE}.config`]: r.config,
  });
  app.toast(`Updated scene "${scene.name}"`, 'info', { label: 'View', onclick: () => scene.view() });
}
