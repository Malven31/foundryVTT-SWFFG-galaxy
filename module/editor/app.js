// The editor: wires the store, the map, the panels and the host.
//
// A host adapts the editor to where it runs (scripts/editor-window.js):
//   kind                 'foundry'
//   storage              {get(key), set(key, value)}            (async)
//   library?             {list(), load(id), save({id, name, config}), remove(id)}  (async)
//   save?                {label, run(app)}                     Ctrl+S when there is no library
//   presets              {list(), save(name, look), remove(name)}  (list is sync)
//   exportTargets        [{id, label, icon, run(app, result)}]  where to send an exported image
//   extraActions?        [{label, icon, onclick(app)}]          more entries in the file menu

import { Store, setPath } from './store.js';
import { MapView } from './view.js';
import { BodiesPanel, Inspector } from './panels.js';
import { PlanetEditor } from './planet-editor.js';
import { h, icon, iconButton, button, openMenu, closeMenus, clamp } from './dom.js';
import * as E from './edit.js';
import { newSeed } from './engine.js';
import { wantsText, withoutText, drawText } from './text.js';

const FORMATS = [
  ['image/webp', 'WebP', 'webp'],
  ['image/png', 'PNG', 'png'],
  ['image/jpeg', 'JPEG', 'jpg'],
];

const slug = (s) => (s || 'system').toLowerCase().normalize('NFKD').replace(/[^\w]+/g, '-').replace(/^-|-$/g, '') || 'system';

export function download(blob, name) {
  const url = URL.createObjectURL(blob);
  const a = h('a', { href: url, download: name });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

export class App {
  constructor({ mount, engine, host, config, doc = null }) {
    this.engine = engine;
    this.host = host;
    this.store = new Store(config);
    this.doc = doc ?? { id: null };
    this.selection = null;
    this.previewConfig = null;
    this.editing = null;
    this.lastEdit = 0;
    this._scene = null;

    this.canvas = h('canvas.map', { tabindex: -1, 'aria-label': 'System map' });
    this.stage = h('div.stage', this.canvas);
    this.root = h('div.ssg', { tabindex: -1, dataset: { host: host.kind } });
    this.view = new MapView(this, this.canvas);
    this.bodies = new BodiesPanel(this);
    this.inspector = new Inspector(this);
    this.editor = new PlanetEditor(this);
    this.toasts = h('div.toasts', { role: 'status', 'aria-live': 'polite' });
    this.toolbar = this.buildToolbar();
    this.stage.append(this.bodies.el, this.inspector.el, this.editor.el, this.buildHud());
    this.root.append(this.toolbar, this.stage, this.toasts);
    mount.append(this.root);

    this.store.addEventListener('change', (e) => this.changed(e.detail.reason));
    this.view.addEventListener('sprites', () => this.refreshThumbs());
    this.root.addEventListener('keydown', (e) => this.onKey(e));
    // Keep the host (Foundry) from reacting to keys typed in the editor.
    this.root.addEventListener('keyup', (e) => e.stopPropagation());
    this.root.addEventListener('dragover', (e) => {
      if ([...(e.dataTransfer?.items ?? [])].some((i) => i.kind === 'file')) e.preventDefault();
    });
    this.root.addEventListener('drop', (e) => {
      const file = e.dataTransfer?.files?.[0];
      if (!file) return;
      e.preventDefault();
      this.openFile(file);
    });
    new ResizeObserver(() => this.updateInsets()).observe(this.stage);
    this.statusTimer = setInterval(() => this.updateStatus(), 300);
    this.changed('open');
    requestAnimationFrame(() => this.updateInsets());
  }

  destroy() {
    clearInterval(this.statusTimer);
    this.root.remove();
  }

  // ---- state -----------------------------------------------------------------

  /** The config shown: the store's, or a drag preview. */
  get config() {
    return this.previewConfig ?? this.store.get();
  }

  get scene() {
    return this.sceneFor(this.config);
  }

  sceneFor(cfg) {
    if (this._scene?.config !== cfg) this._scene = { config: cfg, scene: this.engine.scene(cfg) };
    return this._scene.scene;
  }

  /** Commits `cfg` if the core accepts it (one undo step, or merged by `key`). */
  apply(cfg, { key = null, label = 'edit', select } = {}) {
    let scene;
    try {
      scene = this.engine.scene(cfg);
    } catch (e) {
      this.toast(String(e?.message ?? e), 'error');
      this.schedulePanels();
      return false;
    }
    this._scene = { config: cfg, scene };
    if (select !== undefined) this.selection = select;
    this.store.commit(cfg, { key, label });
    return true;
  }

  /** Edits a copy of the config with `fn` (which mutates it or returns a new one). */
  update(fn, label = 'edit', opts = {}) {
    const cfg = structuredClone(this.store.get());
    const out = fn(cfg);
    return this.apply(out?.bodies ? out : cfg, { label, ...opts });
  }

  /** Writes one setting (forms). Edits with the same key merge into one undo step. */
  set(path, value, { key = path } = {}) {
    const cfg = structuredClone(this.store.get());
    setPath(cfg, path, value);
    this.lastEdit = performance.now();
    this.apply(cfg, { key, label: path });
  }

  /** Writes several settings as one undo step (`[path, value]` pairs). */
  setMany(pairs, label = 'randomize') {
    const cfg = structuredClone(this.store.get());
    for (const [path, value] of pairs) setPath(cfg, path, value);
    this.lastEdit = performance.now();
    this.apply(cfg, { key: null, label });
  }

  changed(reason) {
    // Undo inside the editor may take away the moon being edited.
    const ed = this.editing && this.editor.sel;
    if (ed?.type === 'moon' && !this.entryOf(ed)) {
      const planet = { type: 'body', index: ed.index };
      this.editing.sel = planet;
      this.selection = planet;
      this.editor.sel = planet;
      this.view.enterFocus(planet);
    }
    this.validateSelection();
    let scene;
    try {
      scene = this.scene;
    } catch (e) {
      this.toast(String(e?.message ?? e), 'error');
      return;
    }
    this.view.setScene(this.config, scene);
    this.schedulePanels();
    this.updateToolbar();
    if (reason !== 'preview') this.autosave();
  }

  schedulePanels() {
    if (this.panelFrame) return;
    this.panelFrame = requestAnimationFrame(() => {
      this.panelFrame = 0;
      this.bodies.refresh();
      if (this.editing) this.editor.refresh();
      else this.inspector.refresh();
      this.updateTitle();
    });
  }

  refreshThumbs() {
    this.bodies.drawThumbs();
    if (!this.editing) this.inspector.refresh();
  }

  autosave() {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      this.host.storage.set('autosave', { config: this.store.get(), doc: this.doc }).catch?.(() => {});
    }, 700);
  }

  // ---- drag previews (the map) -------------------------------------------------

  preview(cfg, sel) {
    try {
      this._scene = { config: cfg, scene: this.engine.scene(cfg) };
    } catch {
      return;
    }
    this.previewConfig = cfg;
    if (sel) this.selection = sel;
    this.changed('preview');
  }

  commitPreview(label) {
    const cfg = this.previewConfig;
    this.previewConfig = null;
    if (cfg && cfg !== this.store.get()) this.apply(cfg, { label });
    else this.changed('preview');
  }

  cancelPreview() {
    this.previewConfig = null;
    this.changed('preview');
  }

  // ---- selection -----------------------------------------------------------------

  select(sel) {
    const next = sel && sel.type !== 'system' ? sel : null;
    if (E.sameSelection(next, this.selection)) return;
    this.selection = next;
    if (next?.type !== 'sun' && this.inspector.tab === 'star') this.inspector.tab = 'system';
    this.view.invalidate();
    this.schedulePanels();
  }

  validateSelection() {
    const s = this.selection;
    if (!s || s.type === 'sun') return;
    const b = this.config.bodies[s.index];
    if (!b || (s.type === 'moon' && !b.moons?.[s.moon])) this.selection = null;
  }

  entryOf(sel) {
    return E.selected(this.config, sel);
  }

  /** Index of the selected planet (or of the selected moon's planet). */
  selectedPlanetIndex() {
    const s = this.selection;
    if (s?.index == null) return null;
    return this.config.bodies[s.index]?.type === 'planet' ? s.index : null;
  }

  /** Replaces the entry at `sel` with `fn(entry, kelvin)`. */
  replaceEntry(sel, fn, label) {
    const cfg = structuredClone(this.store.get());
    const entry = E.selected(cfg, sel);
    if (!entry) return;
    const kelvin = this.scene.bodies[sel.index]?.kelvin ?? 280;
    const out = fn(entry, kelvin);
    if (sel.type === 'moon') cfg.bodies[sel.index].moons[sel.moon] = out;
    else cfg.bodies[sel.index] = out;
    this.lastEdit = performance.now();
    this.apply(cfg, { label });
  }

  // ---- bodies --------------------------------------------------------------------

  addPlanet(kind = null) {
    const out = E.addPlanet(this.engine, this.store.get(), this.scene, kind);
    this.apply(out.config, { label: 'add planet', select: { type: 'body', index: out.index } });
  }

  addBelt() {
    const out = E.addBelt(this.engine, this.store.get(), this.scene);
    this.apply(out.config, { label: 'add belt', select: { type: 'body', index: out.index } });
  }

  addMoon(index = this.selectedPlanetIndex(), { select = true } = {}) {
    if (index == null) return null;
    const out = E.addMoon(this.engine, this.store.get(), this.scene, index);
    const sel = { type: 'moon', index, moon: out.moon };
    if (!this.apply(out.config, { label: 'add moon', select: select ? sel : undefined })) return null;
    return out.moon;
  }

  removeMoon(index, moon) {
    this.apply(E.removeMoon(this.store.get(), index, moon), { label: 'remove moon', select: { type: 'body', index } });
  }

  toggleLock(i) {
    this.update((c) => {
      c.bodies[i].locked = !c.bodies[i].locked;
    }, 'lock');
  }

  reorderBody(from, to) {
    const out = E.reorderBody(this.store.get(), this.scene, from, to);
    this.apply(out.config, { label: 'reorder', select: { type: 'body', index: out.index } });
  }

  reorderMoon(i, from, to) {
    this.apply(E.reorderMoon(this.store.get(), i, from, to), { label: 'reorder moons', select: { type: 'moon', index: i, moon: to } });
  }

  duplicateSelected() {
    const s = this.selection;
    if (s?.type === 'body') {
      const out = E.duplicateBody(this.store.get(), s.index);
      this.apply(out.config, { label: 'duplicate', select: { type: 'body', index: out.index } });
    } else if (s?.type === 'moon') {
      const cfg = structuredClone(this.store.get());
      const moons = cfg.bodies[s.index].moons;
      const copy = { ...structuredClone(moons[s.moon]), seed: newSeed() };
      delete copy.distance;
      moons.splice(s.moon + 1, 0, copy);
      this.apply(cfg, { label: 'duplicate moon', select: { ...s, moon: s.moon + 1 } });
    }
  }

  deleteSelected() {
    const s = this.selection;
    if (s?.type === 'body') {
      const name = this.config.bodies[s.index].name || 'body';
      if (this.apply(E.removeBody(this.store.get(), s.index), { label: 'delete', select: null })) {
        this.toast(`Deleted ${name}`, 'info', { label: 'Undo', onclick: () => this.store.undo() });
      }
    } else if (s?.type === 'moon') {
      this.removeMoon(s.index, s.moon);
    }
  }

  rerollSelected() {
    const s = this.selection;
    if (!s || s.type === 'sun') return;
    const entry = this.entryOf(s);
    if (entry.type === 'belt') {
      this.replaceEntry(s, (b, kelvin) => ({
        ...b,
        ...this.engine.randomBelt(newSeed(), kelvin < 80),
        type: 'belt', name: b.name, x: b.x, distance: b.distance, locked: b.locked,
      }), 'new belt');
    } else {
      this.replaceEntry(s, (e, kelvin) => E.rerollLook(this.engine, e, kelvin), 'new look');
    }
  }

  newWorldSelected() {
    const s = this.selection;
    if (s?.type === 'body') this.replaceEntry(s, (e, kelvin) => E.newWorld(this.engine, e, kelvin), 'new world');
    else if (s?.type === 'moon') {
      const host = this.config.bodies[s.index];
      this.replaceEntry(s, (m, kelvin) => E.newMoon(this.engine, m, host, kelvin), 'new moon');
    }
  }

  changeKind(sel, kind) {
    this.replaceEntry(sel, (e) => E.changeKind(this.engine, e, kind, sel.type === 'moon'), 'kind');
  }

  resetToPreset(sel) {
    this.replaceEntry(sel, (e) => {
      const preset = this.engine.preset(e.kind);
      const out = E.applyLook(e, preset);
      if (!preset.rings) delete out.rings;
      return out;
    }, 'reset look');
  }

  bodyMenu(anchor, sel) {
    const b = this.entryOf(sel);
    const planet = b?.type === 'planet';
    openMenu(this.root, anchor, [
      planet && { label: 'Edit…', icon: 'edit', hint: 'Enter', onclick: () => this.editBody(sel) },
      { label: planet ? 'New look' : 'New belt', icon: 'dice', hint: 'R', onclick: () => this.rerollSelected() },
      planet && { label: 'New world for this orbit', icon: 'wand', onclick: () => this.newWorldSelected() },
      planet && { label: 'Add moon', icon: 'moon', onclick: () => this.addMoon(sel.index) },
      { label: 'Duplicate', icon: 'copy', hint: 'Ctrl+D', onclick: () => this.duplicateSelected() },
      { label: b?.locked ? 'Unlock' : 'Lock', icon: b?.locked ? 'unlock' : 'lock', hint: 'L', onclick: () => this.toggleLock(sel.index) },
      '-',
      { label: 'Delete', icon: 'trash', hint: 'Del', onclick: () => this.deleteSelected() },
    ].filter(Boolean));
  }

  // ---- planet editor ---------------------------------------------------------------

  editBody(sel) {
    const entry = this.entryOf(sel);
    if (!entry || entry.type === 'belt' || sel.type === 'sun') return;
    if (this.editing) {
      this.editor.retarget(sel);
      return;
    }
    closeMenus(this.root);
    this.view.cancelDrag();
    this.store.begin();
    this.editing = { sel };
    this.selection = sel;
    this.root.classList.add('editing');
    this.editor.open(sel);
    this.updateInsets();
    this.view.enterFocus(sel);
    this.updateToolbar();
    requestAnimationFrame(() => this.editor.el.querySelector('.panel-body')?.scrollTo(0, 0));
  }

  validateEdit() {
    if (!this.editing) return;
    this.store.commitTx('edit body');
    this.closeEditor();
  }

  cancelEdit() {
    if (!this.editing) return;
    this.store.rollback();
    this.closeEditor();
  }

  closeEditor() {
    this.editing = null;
    this.editor.close();
    this.root.classList.remove('editing');
    this.updateInsets();
    this.view.exitFocus();
    this.inspector.key = '';
    this.changed('close editor');
  }

  /** Space covered by the floating panels, so the map frames what is visible. */
  updateInsets() {
    const gap = 12;
    const w = (el) => (el.offsetParent ? el.offsetWidth + gap * 2 : 0);
    const editing = !!this.editing;
    const narrow = this.stage.clientWidth < 760;
    this.view.insets = editing
      ? { l: 0, r: narrow ? 0 : w(this.editor.el), t: 0, b: narrow ? this.stage.clientHeight * 0.5 : 0 }
      : { l: this.root.classList.contains('hide-left') ? 0 : w(this.bodies.el), r: this.root.classList.contains('hide-right') ? 0 : w(this.inspector.el), t: 0, b: 0 };
  }

  // ---- whole system ------------------------------------------------------------------

  /** New random system; locked bodies and the map's style stay. */
  randomizeSystem() {
    const cfg = E.randomizeSystem(this.engine, this.store.get(), this.scene);
    const kept = cfg.bodies.filter((b) => b.locked).length;
    if (this.apply(cfg, { label: 'randomize system', select: null })) {
      this.view.fit();
      this.toast(kept ? `New system: kept ${kept} locked bod${kept > 1 ? 'ies' : 'y'}` : 'New system', 'info', { label: 'Undo', onclick: () => this.store.undo() });
    }
  }

  newRandomSystem() {
    const cfg = this.engine.randomSystem(newSeed());
    this.doc = { id: null };
    if (this.apply(cfg, { label: 'new system', select: null })) this.view.fit();
  }

  newEmptySystem() {
    const cfg = E.emptySystem(this.engine, this.engine.defaults.system);
    this.doc = { id: null };
    if (this.apply(cfg, { label: 'new system', select: null })) this.view.fit();
  }

  rerollAllLooks() {
    this.apply(E.rerollAllLooks(this.engine, this.store.get(), this.scene), { label: 'new looks' });
  }

  randomizeStar() {
    this.update((c) => {
      const s = this.engine.randomStar(newSeed());
      c.sun = s;
    }, 'random star');
  }

  /** Turns the star into one of `kind`, shaped for it (size, place, light). */
  changeStarKind(kind) {
    this.update((c) => {
      c.sun = this.engine.starOfKind(c.sun.seed || newSeed(), kind);
    }, 'star kind');
  }

  randomizeBackground() {
    this.update((c) => {
      c.background = this.engine.randomBackground(newSeed(), c.background);
    }, 'random nebulas');
  }

  rerollNames() {
    this.apply(E.rerollNames(this.engine, this.store.get()), { label: 'new names' });
  }

  fitSizes() {
    try {
      this.apply(this.engine.fit(this.store.get()), { label: 'fit sizes' });
    } catch (e) {
      this.toast(String(e?.message ?? e), 'error');
    }
  }

  /** Writes the global adjustments into every body, then clears them (identity). */
  bakeAdjust() {
    this.update((c) => {
      const a = c.adjust;
      const look = (e) => {
        e.hue_shift = (e.hue_shift ?? 0) + a.hue_shift;
        e.saturation = (e.saturation ?? 1) * a.saturation;
        e.brightness = (e.brightness ?? 1) * a.brightness;
        if (e.clouds) e.clouds.opacity = clamp(e.clouds.opacity * a.clouds, 0, 1);
        if (e.atmosphere) e.atmosphere.intensity *= a.atmosphere;
        if (e.lights) e.lights.intensity *= a.lights;
        if (e.surface) e.surface.bump *= a.relief ?? 1;
      };
      for (const b of c.bodies) {
        if (b.type !== 'planet') continue;
        b.radius *= a.planet_size;
        look(b);
        for (const m of b.moons ?? []) {
          m.radius *= a.moon_size;
          look(m);
        }
      }
      // Baked in: nothing left to apply on top.
      c.adjust = { planet_size: 1, moon_size: 1, hue_shift: 0, saturation: 1, brightness: 1, clouds: 1, atmosphere: 1, lights: 1, relief: 1 };
    }, 'bake adjustments');
  }

  // ---- user presets --------------------------------------------------------------------

  userPresets() {
    try {
      return this.host.presets.list() ?? [];
    } catch {
      return [];
    }
  }

  async saveUserPreset(sel) {
    const entry = this.entryOf(sel);
    const name = await this.prompt('Save look', 'Name', entry.name || `My ${entry.kind.replace(/_/g, ' ')}`);
    if (!name) return;
    const look = E.lookOf(entry);
    delete look.seed;
    delete look.ruin; // how far a world is destroyed is not part of its look
    await this.host.presets.save(name, look);
    this.toast(`Saved look "${name}"`);
    this.editor.key = '';
    this.schedulePanels();
  }

  applyUserPreset(sel, preset) {
    this.replaceEntry(sel, (e) => E.applyLook(e, preset.look), `look ${preset.name}`);
  }

  async deleteUserPreset(name) {
    if (!(await this.confirm('Delete look', `Delete the saved look "${name}"?`))) return;
    await this.host.presets.remove(name);
    this.editor.key = '';
    this.schedulePanels();
  }

  // ---- files and library ------------------------------------------------------------------

  /** Loads a config as a new document. */
  load(config, doc = { id: null }) {
    let cfg;
    try {
      cfg = this.engine.normalize(config);
    } catch (e) {
      this.toast(`Cannot open: ${e?.message ?? e}`, 'error');
      return false;
    }
    if (this.editing) this.cancelEdit();
    this.doc = doc;
    this.selection = null;
    this._scene = null;
    this.store.reset(cfg);
    this.view.fit(false);
    return true;
  }

  async openFile(file) {
    try {
      const text = await file.text();
      const cfg = /\.json$/i.test(file.name) ? JSON.parse(text) : this.engine.parseToml(text);
      if (this.load(cfg)) this.toast(`Opened ${file.name}`);
    } catch (e) {
      this.toast(`Cannot open ${file.name}: ${e?.message ?? e}`, 'error');
    }
  }

  pickFile() {
    const input = h('input', { type: 'file', accept: '.toml,.json,application/json,text/plain' });
    input.addEventListener('change', () => input.files[0] && this.openFile(input.files[0]));
    input.click();
  }

  downloadConfig(format = 'toml') {
    const cfg = this.store.get();
    const name = slug(cfg.name);
    if (format === 'json') download(new Blob([JSON.stringify(cfg, null, 2)], { type: 'application/json' }), `${name}.json`);
    else download(new Blob([this.engine.toToml(cfg)], { type: 'text/plain' }), `${name}.toml`);
  }

  async saveToLibrary(as = false) {
    const cfg = this.store.get();
    let name = cfg.name || 'Unnamed system';
    if (as || !this.doc.id) {
      name = await this.prompt(as ? 'Save as' : 'Save to library', 'Name', name);
      if (!name) return;
    }
    try {
      const id = await this.host.library.save({ id: as ? null : this.doc.id, name, config: cfg });
      this.doc = { id, name };
      this.store.markSaved();
      this.updateToolbar();
      this.autosave();
      this.toast(`Saved "${name}"`);
    } catch (e) {
      this.toast(`Cannot save: ${e?.message ?? e}`, 'error');
    }
  }

  async libraryDialog() {
    const list = h('div.library');
    const fill = async () => {
      const items = await this.host.library.list();
      list.replaceChildren(
        ...(items.length
          ? items.map((it) =>
            h(`div.lib-row${it.id === this.doc.id ? '.current' : ''}`,
              h('div.names', h('div.name', it.name), h('div.sub', [it.sector, it.bodies != null ? `${it.bodies} bodies` : null, it.updated ? new Date(it.updated).toLocaleString() : null].filter(Boolean).join(' · '))),
              button('folder', 'Open', async () => {
                const cfg = await this.host.library.load(it.id);
                if (cfg && this.load(cfg, { id: it.id, name: it.name })) close();
              }, 'small'),
              iconButton('trash', 'Delete', async () => {
                if (!(await this.confirm('Delete', `Delete "${it.name}" from the library?`))) return;
                await this.host.library.remove(it.id);
                if (this.doc.id === it.id) this.doc = { id: null };
                fill();
              })))
          : [h('p.hint', 'The library is empty. Save the current system to keep it here.')]),
      );
    };
    const { close } = this.modal({
      title: 'Library',
      body: [list],
      actions: [
        { label: 'Save current', icon: 'save', onclick: async () => { await this.saveToLibrary(!!this.doc.id); fill(); } },
        { label: 'Close', primary: true, onclick: () => close() },
      ],
    });
    fill();
  }

  // ---- export ------------------------------------------------------------------------

  /** Renders the full-size image: {blob, width, height, warnings}. */
  async renderImage(cfg, { format = 'image/webp', quality = 0.92, onProgress } = {}) {
    const renderer = this.engine.renderer;
    if (renderer.kind === 'native') return renderer.exportImage(cfg, { format, quality, onProgress });
    const text = wantsText(cfg);
    const scene = text ? this.engine.scene(cfg) : null;
    if (text) await document.fonts?.ready;
    return renderer.exportImage(text ? withoutText(cfg) : cfg, {
      format,
      quality,
      onProgress,
      overlay: text
        ? (ctx, w, hh) => {
          ctx.save();
          ctx.scale(hh / 1000, hh / 1000);
          drawText(ctx, cfg, scene);
          ctx.restore();
        }
        : null,
    });
  }

  exportDialog() {
    const cfg0 = this.store.get();
    const state = { format: 'image/webp', quality: 0.92, scale: 1 };
    const sizeLabel = h('span.size-label');
    const update = () => {
      const w = Math.min(16383, Math.round(cfg0.width * state.scale));
      const hh = Math.min(16383, Math.round(cfg0.height * state.scale));
      sizeLabel.textContent = `${w} × ${hh} px`;
      quality.hidden = state.format === 'image/png';
    };
    const seg = (options, key) => {
      const box = h('div.segmented');
      for (const [v, label] of options) {
        const b = h('button', { type: 'button', role: 'radio', 'aria-checked': state[key] === v, onclick: () => {
          state[key] = v;
          box.querySelectorAll('button').forEach((x) => x.setAttribute('aria-checked', x === b));
          update();
        } }, label);
        box.append(b);
      }
      return box;
    };
    const fill = () => qIn.style.setProperty('--fill', `${((qIn.value - 50) / 50) * 100}%`);
    const qIn = h('input.range', { type: 'range', min: 50, max: 100, value: 92, oninput: () => { state.quality = qIn.value / 100; fill(); } });
    fill();
    const quality = h('div.field', h('label.field-label', 'Quality'), qIn);
    const progress = h('div.progress', h('div.bar'));
    progress.hidden = true;
    const targets = this.host.exportTargets ?? [];
    let busy = false;
    const run = async (target) => {
      if (busy) return;
      busy = true;
      progress.hidden = false;
      modal.el.classList.add('busy');
      const bar = progress.firstChild;
      const t0 = performance.now();
      try {
        const cfg = structuredClone(this.store.get());
        cfg.width = Math.min(16383, Math.round(cfg.width * state.scale));
        cfg.height = Math.min(16383, Math.round(cfg.height * state.scale));
        const result = await this.renderImage(cfg, {
          format: state.format,
          quality: state.quality,
          onProgress: (p) => (bar.style.width = `${Math.round(p * 100)}%`),
        });
        const ext = FORMATS.find(([m]) => m === state.format)[2];
        result.config = cfg;
        result.filename = `${slug(cfg.name)}.${ext}`;
        await target.run(this, result);
        for (const w of result.warnings ?? []) this.toast(w, 'warn');
        this.toast(`Exported ${result.width} × ${result.height} in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
        modal.close();
      } catch (e) {
        console.error(e);
        this.toast(`Export failed: ${e?.message ?? e}`, 'error');
      } finally {
        busy = false;
        progress.hidden = true;
        modal.el.classList.remove('busy');
      }
    };
    const modal = this.modal({
      title: 'Export map',
      body: [
        h('div.field', h('label.field-label', 'Format'), seg(FORMATS.map(([m, l]) => [m, l]), 'format')),
        quality,
        h('div.field', h('label.field-label', 'Size'), seg([[0.5, '½'], [1, '1×'], [1.5, '1.5×'], [2, '2×']], 'scale'), sizeLabel),
        h('p.hint', this.engine.renderer.kind === 'native'
          ? `Rendered natively on ${this.engine.renderer.threads} threads.`
          : `Rendered in the browser on ${this.engine.renderer.threads} workers: large maps take a while.`),
        progress,
      ],
      actions: [
        { label: 'Cancel', onclick: () => modal.close() },
        ...targets.map((t, i) => ({ label: t.label, icon: t.icon, primary: i === 0, onclick: () => run(t) })),
      ],
    });
    update();
  }

  // ---- shell ---------------------------------------------------------------------------

  buildToolbar() {
    const menu = (label, ico, items) => {
      const b = h('button.tool', { type: 'button', 'aria-haspopup': 'menu' }, icon(ico), h('span', label), icon('chevron', 12));
      b.addEventListener('click', () => openMenu(this.root, b, typeof items === 'function' ? items() : items));
      return b;
    };
    this.undoBtn = iconButton('undo', 'Undo (Ctrl+Z)', () => this.store.undo());
    this.redoBtn = iconButton('redo', 'Redo (Ctrl+Shift+Z)', () => this.store.redo());
    this.titleEl = h('div.doc-title');
    const fileItems = () => [
      { label: 'New random system', icon: 'dice', onclick: () => this.newRandomSystem() },
      { label: 'New empty system', icon: 'file', onclick: () => this.newEmptySystem() },
      '-',
      ...(this.host.library
        ? [
            { label: 'Library…', icon: 'folder', onclick: () => this.libraryDialog() },
            { label: this.doc.id ? 'Save' : 'Save to library', icon: 'save', hint: 'Ctrl+S', onclick: () => this.saveToLibrary() },
            { label: 'Save as…', icon: 'save', onclick: () => this.saveToLibrary(true) },
            '-',
          ]
        : this.host.save
          ? [{ label: this.host.save.label, icon: 'save', hint: 'Ctrl+S', onclick: () => this.host.save.run(this) }, '-']
          : []),
      { label: 'Open file…', icon: 'folder', hint: 'Ctrl+O', onclick: () => this.pickFile() },
      { label: 'Download config (TOML)', icon: 'file', onclick: () => this.downloadConfig('toml') },
      { label: 'Download config (JSON)', icon: 'file', onclick: () => this.downloadConfig('json') },
      ...(this.host.extraActions ?? []).flatMap((a, i) => [i === 0 ? '-' : null, { ...a, onclick: () => a.onclick(this) }]).filter(Boolean),
    ];
    const rollItems = [
      { label: 'Whole system (keeps locked)', icon: 'dice', onclick: () => this.randomizeSystem() },
      { label: 'Looks of every body', icon: 'planet', onclick: () => this.rerollAllLooks() },
      { label: 'Star', icon: 'sun', onclick: () => this.randomizeStar() },
      { label: 'Nebulas (the stars stay)', icon: 'image', onclick: () => this.randomizeBackground() },
      { label: 'Names', icon: 'edit', onclick: () => this.rerollNames() },
      '-',
      { label: 'Resize bodies to fit the map', icon: 'shrink', onclick: () => this.fitSizes() },
    ];
    this.exportBtn = h('button.tool.primary', { type: 'button', onclick: () => this.exportDialog(), title: 'Export the map (Ctrl+E)' }, icon('export'), h('span', 'Export'));
    return h('header.toolbar',
      h('div.brand', icon('planet', 18)),
      this.titleEl,
      h('div.sep'),
      menu('File', 'folder', fileItems),
      h('div.sep'),
      this.undoBtn,
      this.redoBtn,
      h('div.sep'),
      menu('Randomize', 'dice', rollItems),
      h('span.grow'),
      this.exportBtn);
  }

  buildHud() {
    this.status = h('span.status');
    return h('div.hud',
      iconButton('fit', 'Fit the map (F)', () => this.view.fit()),
      h('button.icon-btn', { type: 'button', title: 'Show or hide the panels (Tab)', onclick: () => this.togglePanels() }, icon('eye')),
      this.status);
  }

  togglePanels() {
    const hidden = !this.root.classList.contains('hide-left');
    this.root.classList.toggle('hide-left', hidden);
    this.root.classList.toggle('hide-right', hidden);
    this.updateInsets();
    if (this.view.autoFit) this.view.fit();
  }

  updateTitle() {
    const c = this.store.get();
    this.titleEl.replaceChildren(
      ...[
        h('span.name', c.name || 'Unnamed system'),
        c.sector ? h('span.sector', c.sector) : null,
        this.store.dirty && this.doc.id ? h('span.dirty', { title: 'Unsaved changes' }, '•') : null,
      ].filter(Boolean),
    );
  }

  updateToolbar() {
    this.undoBtn.disabled = !this.store.canUndo;
    this.redoBtn.disabled = !this.store.canRedo;
    this.exportBtn.disabled = !!this.editing;
    this.updateTitle();
  }

  updateStatus() {
    const r = this.engine.renderer;
    const busy = r.scheduler.busy;
    const label = r.kind === 'native' ? `Native · ${r.threads} threads` : `WebAssembly · ${r.threads} workers`;
    const text = busy ? `${label} · rendering ${busy}` : label;
    if (this.status.textContent !== text) {
      this.status.textContent = text;
      this.status.classList.toggle('busy', busy > 0);
    }
  }

  // ---- keyboard ---------------------------------------------------------------------------

  onKey(e) {
    e.stopPropagation();
    const mod = e.ctrlKey || e.metaKey;
    const typing = e.target.closest?.('input, textarea, select') && e.target.type !== 'checkbox' && e.target.type !== 'range';
    const modal = this.root.querySelector('.modal-back');
    if (modal) {
      if (e.key === 'Escape') modal._close?.();
      return;
    }
    if (e.key === 'Escape') {
      if (this.root.querySelector('.menu')) closeMenus(this.root);
      else if (this.view.cancelDrag()) { /* drag cancelled */ }
      else if (typing) e.target.blur();
      else if (this.editing) this.cancelEdit();
      else this.select(null);
      e.preventDefault();
      return;
    }
    if (mod && e.key === 'Enter' && this.editing) {
      e.preventDefault();
      this.validateEdit();
      return;
    }
    if (mod && !e.altKey) {
      const k = e.key.toLowerCase();
      // Number boxes commit on change: undo the setting, not the keystrokes.
      const numeric = typing && e.target.type === 'number';
      if ((k === 'z' || k === 'y') && numeric) e.target.blur();
      if (k === 'z' && (!typing || numeric)) {
        e.preventDefault();
        if (e.shiftKey) this.store.redo();
        else this.store.undo();
      } else if (k === 'y' && (!typing || numeric)) {
        e.preventDefault();
        this.store.redo();
      } else if (k === 's') {
        e.preventDefault();
        if (this.editing) return;
        if (this.host.library) this.saveToLibrary();
        else this.host.save?.run(this);
      } else if (k === 'o') {
        e.preventDefault();
        if (!this.editing) this.pickFile();
      } else if (k === 'e') {
        e.preventDefault();
        if (!this.editing) this.exportDialog();
      } else if (k === 'd' && !typing) {
        e.preventDefault();
        if (!this.editing) this.duplicateSelected();
      }
      return;
    }
    if (typing) return;
    const s = this.selection;
    switch (e.key) {
      case 'Delete':
      case 'Backspace':
        if (!this.editing) this.deleteSelected();
        break;
      case 'Enter':
        if (s && s.type !== 'sun' && !this.editing) this.editBody(s);
        break;
      case 'r':
      case 'R':
        this.rerollSelected();
        break;
      case 'l':
      case 'L':
        if (s?.type === 'body' && !this.editing) this.toggleLock(s.index);
        break;
      case 'f':
      case 'F':
        if (!this.editing) this.view.fit();
        break;
      case 'Tab':
        if (!this.editing && (e.target === this.root || e.target === this.canvas)) {
          e.preventDefault();
          this.togglePanels();
        }
        break;
      case 'ArrowDown':
      case 'ArrowUp': {
        if (this.editing) break;
        const n = this.config.bodies.length;
        if (!n) break;
        const i = s?.index ?? -1;
        const next = clamp(i + (e.key === 'ArrowDown' ? 1 : -1), 0, n - 1);
        this.select({ type: 'body', index: next });
        e.preventDefault();
        break;
      }
      default:
    }
  }

  // ---- dialogs and toasts ----------------------------------------------------------------------

  modal({ title, body, actions = [], wide = false }) {
    const back = h('div.modal-back');
    const el = h(`div.modal${wide ? '.wide' : ''}`, { role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
      h('div.modal-head', h('span', title), iconButton('close', 'Close', () => close())),
      h('div.modal-body', body),
      h('div.modal-foot', actions.map((a) => button(a.icon ?? null, a.label, a.onclick, a.primary ? 'primary' : ''))));
    back.append(el);
    back.addEventListener('pointerdown', (e) => {
      if (e.target === back && !el.classList.contains('busy')) close();
    });
    const close = () => {
      back.classList.add('closing');
      setTimeout(() => back.remove(), 160);
      this.root.focus({ preventScroll: true });
    };
    back._close = () => !el.classList.contains('busy') && close();
    this.root.append(back);
    requestAnimationFrame(() => (el.querySelector('input:not([type=range])') ?? el.querySelector('.primary'))?.focus());
    return { el, close };
  }

  prompt(title, label, value = '') {
    return new Promise((resolve) => {
      const input = h('input.text', { type: 'text', value });
      let done = false;
      const finish = (v) => {
        if (done) return;
        done = true;
        resolve(v);
        m.close();
      };
      input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') finish(input.value.trim());
      });
      const m = this.modal({
        title,
        body: [h('div.field.wide', h('label.field-label', label), input)],
        actions: [
          { label: 'Cancel', onclick: () => finish(null) },
          { label: 'OK', primary: true, onclick: () => finish(input.value.trim()) },
        ],
      });
      requestAnimationFrame(() => input.select());
    });
  }

  confirm(title, text) {
    return new Promise((resolve) => {
      const m = this.modal({
        title,
        body: [h('p', text)],
        actions: [
          { label: 'Cancel', onclick: () => { resolve(false); m.close(); } },
          { label: 'OK', primary: true, onclick: () => { resolve(true); m.close(); } },
        ],
      });
    });
  }

  toast(text, type = 'info', action = null) {
    const t = h(`div.toast.${type}`, h('span', text),
      action ? h('button.toast-action', { type: 'button', onclick: () => { action.onclick(); t.remove(); } }, action.label) : null);
    this.toasts.append(t);
    while (this.toasts.children.length > 4) this.toasts.firstChild.remove();
    setTimeout(() => {
      t.classList.add('leaving');
      setTimeout(() => t.remove(), 250);
    }, type === 'error' ? 6000 : 3500);
  }
}
