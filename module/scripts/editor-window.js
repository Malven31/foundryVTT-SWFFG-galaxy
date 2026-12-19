// The star system editor in a Foundry window. Rendering runs in WebAssembly
// workers; the editor's own UI is mounted in a shadow root so neither styles
// leak.
//
// Used two ways:
//   - one-off systems, outside the galaxy ("Star System" button of the scene
//     directory): export to a new scene, update that scene, or download;
//   - galaxy systems (later): `openEditor({config, save})`, where `save` writes
//     the edited settings back to the galaxy.

import { createEngine } from '../editor/engine.js';
import { App, download } from '../editor/app.js';
import { MODULE } from './constants.js';

const CSS_URL = new URL('../styles/editor.css', import.meta.url).href;

let enginePromise = null;
/** The generator, loaded once per page and shared with the galaxy. */
export const engine = () => (enginePromise ??= createEngine({ native: false }));

let EditorWindow = null;
let instance = null;

// v12's FilePicker is a top-level class of Foundry's scripts: a global
// binding, but not a property of globalThis.
const FilePickerClass = () => foundry.applications?.apps?.FilePicker?.implementation ?? FilePicker;
const clone = (v) => foundry.utils.deepClone(v);
const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);

// ---- settings -------------------------------------------------------------------

export function registerEditorSettings() {
  game.settings.register(MODULE, 'editorPresets', { scope: 'world', config: false, type: Object, default: {} });
  game.settings.register(MODULE, 'editorAutosave', { scope: 'client', config: false, type: Object, default: {} });
  game.settings.register(MODULE, 'mapFolder', {
    name: 'SWFFG_GALAXY.Settings.MapFolder.Name',
    hint: 'SWFFG_GALAXY.Settings.MapFolder.Hint',
    scope: 'world',
    config: true,
    type: String,
    default: 'star-systems',
  });
}

// ---- entry points -----------------------------------------------------------------

const element = (html) => (html instanceof HTMLElement ? html : html?.[0]);

export function registerEditorEntryPoints() {
  Hooks.on('renderSceneDirectory', (_app, html) => {
    if (!game.user.isGM) return;
    const root = element(html);
    const actions = root?.querySelector('.header-actions');
    if (!actions || actions.querySelector('.swffg-galaxy-editor-open')) return;
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'swffg-galaxy-editor-open';
    b.innerHTML = `<i class="fa-solid fa-sun"></i> <span>${t('Editor.Button')}</span>`;
    b.title = t('Editor.ButtonHint');
    b.addEventListener('click', () => openEditor());
    actions.append(b);
  });

  const sceneEntry = (li) => {
    const el = element(li);
    const id = el?.dataset?.documentId ?? el?.dataset?.entryId;
    return id ? game.scenes.get(id) : null;
  };
  const sceneContext = (_html, options) => {
    options.push({
      name: 'SWFFG_GALAXY.Editor.EditScene',
      icon: '<i class="fa-solid fa-sun"></i>',
      condition: (li) => game.user.isGM && !!sceneEntry(li)?.getFlag(MODULE, 'systemConfig'),
      callback: (li) => {
        const scene = sceneEntry(li);
        openEditor({ config: scene.getFlag(MODULE, 'systemConfig'), sceneId: scene.id, name: scene.name });
      },
    });
  };
  Hooks.on('getSceneDirectoryEntryContext', sceneContext);
}

/**
 * Opens the editor (or brings it forward), optionally on a given system.
 * `save`: {label, run(app)} for Ctrl+S and the File menu (galaxy systems).
 */
export async function openEditor({ config = null, sceneId = null, name = null, save = null } = {}) {
  if (!game.user.isGM) {
    ui.notifications.warn(t('Editor.GmOnly'));
    return null;
  }
  EditorWindow ??= defineWindow();
  if (instance?.rendered) {
    instance.bringToFront?.() ?? instance.bringToTop?.();
    instance.save = save;
    if (config) instance.load(config, { id: null, name, sceneId });
    return instance;
  }
  instance = new EditorWindow({ initial: config ? { config, doc: { id: null, name, sceneId } } : null, save });
  await instance.render(true);
  return instance;
}

// ---- the window -------------------------------------------------------------------

function defineWindow() {
  const { ApplicationV2 } = foundry.applications.api;
  return class StarSystemEditor extends ApplicationV2 {
    static DEFAULT_OPTIONS = {
      id: 'swffg-galaxy-editor',
      classes: ['ssg-window'],
      tag: 'section',
      window: { title: 'SWFFG_GALAXY.Editor.Title', icon: 'fa-solid fa-sun', resizable: true, minimizable: true },
      position: { width: 1400, height: 880 },
    };

    constructor({ initial = null, save = null, ...options } = {}) {
      super({
        ...options,
        position: { width: Math.min(1480, window.innerWidth - 60), height: Math.min(940, window.innerHeight - 40) },
      });
      this.initial = initial;
      this.save = save;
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
      mount.innerHTML = `<div class="ssg-loading"><div><div class="orbit"></div>${t('Editor.Loading')}</div></div>`;
      try {
        const eng = await engine();
        let { config, doc } = this.initial ?? {};
        if (!config) {
          const saved = game.settings.get(MODULE, 'editorAutosave');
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
        this.app = new App({ mount, engine: eng, host: foundryHost(this), config, doc: doc ?? { id: null } });
        this.app.root.focus({ preventScroll: true });
      } catch (e) {
        console.error(e);
        mount.innerHTML = '<div class="ssg-loading"><div class="error"></div></div>';
        mount.querySelector('.error').textContent = `${t('Editor.LoadFailed')} ${e?.message ?? e}`;
      }
    }

    load(config, doc) {
      this.app?.load(config, doc);
    }

    async _onClose(options) {
      if (this.app) await game.settings.set(MODULE, 'editorAutosave', { config: this.app.store.get(), doc: this.app.doc });
      this.app?.destroy();
      this.app = null;
      if (instance === this) instance = null;
      return super._onClose?.(options);
    }
  };
}

// ---- storage, presets, export targets ------------------------------------------------

function foundryHost(win) {
  const presets = () => game.settings.get(MODULE, 'editorPresets') ?? {};
  return {
    kind: 'foundry',
    storage: {
      get: async (key) => (key === 'autosave' ? game.settings.get(MODULE, 'editorAutosave') : null),
      set: async (key, value) => {
        if (key === 'autosave') await game.settings.set(MODULE, 'editorAutosave', value);
      },
    },
    get save() {
      return win.save ?? undefined;
    },
    presets: {
      list: () =>
        Object.entries(presets())
          .map(([name, look]) => ({ name, look }))
          .sort((a, b) => a.name.localeCompare(b.name)),
      async save(name, look) {
        await game.settings.set(MODULE, 'editorPresets', { ...clone(presets()), [name]: look });
      },
      async remove(name) {
        const all = clone(presets());
        delete all[name];
        await game.settings.set(MODULE, 'editorPresets', all);
      },
    },
    get exportTargets() {
      const sceneId = instance?.app?.doc?.sceneId;
      const scene = sceneId ? game.scenes.get(sceneId) : null;
      return [
        ...(scene ? [{ id: 'update', label: `${t('Editor.UpdateScene')} "${scene.name}"`, icon: 'scene', run: (app, r) => updateScene(app, r, scene) }] : []),
        { id: 'scene', label: t('Editor.CreateScene'), icon: 'scene', run: (app, r) => createScene(app, r) },
        { id: 'download', label: t('Editor.Download'), icon: 'export', run: async (_app, r) => download(r.blob, r.filename) },
      ];
    },
  };
}

/** Uploads an image to `folder` (under the user data); returns its path. */
export async function uploadImage(blob, filename, folder = game.settings.get(MODULE, 'mapFolder') || 'star-systems') {
  const FP = FilePickerClass();
  folder = folder.replace(/^\/+|\/+$/g, '');
  let path = '';
  for (const part of folder.split('/')) {
    path = path ? `${path}/${part}` : part;
    try {
      await FP.createDirectory('data', path, {});
    } catch {
      // Already there.
    }
  }
  // A fresh name each time, so scenes and caches never show a stale map.
  const dot = filename.lastIndexOf('.');
  const name = `${filename.slice(0, dot)}-${Date.now().toString(36)}${filename.slice(dot)}`;
  const file = new File([blob], name, { type: blob.type });
  const res = await FP.upload('data', folder, file, {}, { notify: false });
  if (!res?.path) throw new Error(t('Editor.UploadFailed'));
  return res.path;
}

async function createScene(app, r) {
  const cfg = r.config;
  const src = await uploadImage(r.blob, r.filename);
  const scene = await Scene.create({
    name: cfg.name || t('Editor.DefaultSceneName'),
    width: r.width,
    height: r.height,
    padding: 0,
    backgroundColor: cfg.background?.color ?? '#000000',
    background: { src },
    grid: { type: CONST.GRID_TYPES.GRIDLESS },
    tokenVision: false,
    flags: { [MODULE]: { systemConfig: cfg } },
  });
  app.doc = { ...app.doc, sceneId: scene.id };
  app.toast(`${t('Editor.SceneCreated')} "${scene.name}"`, 'info', { label: t('Editor.View'), onclick: () => scene.view() });
}

async function updateScene(app, r, scene) {
  const src = await uploadImage(r.blob, r.filename);
  // Drop the old config first: flags merge, and removed fields must not survive.
  await scene.unsetFlag(MODULE, 'systemConfig');
  await scene.update({
    width: r.width,
    height: r.height,
    'background.src': src,
    backgroundColor: r.config.background?.color ?? scene.backgroundColor,
    [`flags.${MODULE}.systemConfig`]: r.config,
  });
  app.toast(`${t('Editor.SceneUpdated')} "${scene.name}"`, 'info', { label: t('Editor.View'), onclick: () => scene.view() });
}
