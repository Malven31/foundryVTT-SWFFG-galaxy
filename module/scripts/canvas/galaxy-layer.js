// The galaxy layer, on the galaxy scene only: system dots, their labels and
// the C–W / 1–21 grid, drawn in the primary canvas group between drawings and
// tokens (so ship tokens stay on top); a hover card; GM tools (move systems
// with the "move" tool, Ctrl + right-click to reveal). The shortcuts are
// listed in the module settings (settings.js): keep both in step.
//
// Players see the systems they know (level >= located). The GM sees every
// system, dimmed when no player knows it.

import { GRID, LEVEL_KEYS, LEVELS, MODULE } from '../constants.js';
import { fameRank, knowledgeOf, isImportant, loadCommonKnowledge, players } from '../galaxy/knowledge.js';
import { fromCanvas, isGalaxyScene, pxPerSquare, toCanvas } from '../galaxy/scene.js';
import { CHANGED_HOOK, systems as galaxySystems, updateSystems } from '../galaxy/store.js';
import { openRevealDialog } from '../apps/reveal-dialog.js';
import { closeSystemSearch, openSystemSearch } from '../apps/system-search.js';
import { openSystemWindow } from '../apps/system-window.js';
import { SmoothZoom } from './smooth-zoom.js';

const FONT = 'SWFFGGalaxy'; // the letters
const FONT_HALO = 'SWFFGGalaxyHalo'; // their dark outline, drawn underneath
const FONT_SIZE = 36; // the bitmap font's own size; labels are scaled from it
const HALO = 9; // outline thickness at FONT_SIZE
const SORT_LAYER = 650; // primary group: drawings 600 < galaxy < tokens 700
const DOT_PX = 3.2; // dot core radius on screen at a medium zoom
const IMPORTANT_DOT = 1.3; // important systems: bigger dots…
const IMPORTANT_LABEL = 1.15; // …and labels
const HIT_PX = 9; // hover/click distance on screen
const TEX_CORE = 10; // radius of the dot's colored core in its texture
const TEX_EDGE = 15; // outer radius of its dark border
const LABEL_CELL = 6; // label collision grid, in screen pixels
/** Labels appear by tier once a grid square is this many screen pixels wide. */
const TIER_ZOOM = [25, 170, 420]; // important, with SWGalacticMap data, all
const MAX_LABELS = 900; // label objects kept alive before old ones are freed
const FADE_MS = 200; // labels fade in or out over this long…
const GROW_FROM = 0.8; // …growing from (or shrinking to) this share of their size
const HOLD = 0.8; // a shown label keeps its place while this share of it is free
/** Labels grow slowly with the zoom: their size at a grid square of `sq` screen pixels. */
const labelGrowth = (sq) => Math.min(1.35, Math.max(0.85, (sq / 170) ** 0.2));

/** Dot colors by region (the module's own palette). */
export const REGION_COLORS = {
  deep: 0xfff6e0,
  core: 0xffd166,
  colonies: 0xffa94d,
  inner: 0xff8a9a,
  expansion: 0xd98ee8,
  mid: 0xa5a2f7,
  outer: 0x7cc4ff,
  hutt: 0xff6b5b,
  wild: 0x8fe3c0,
  unknown: 0xb8c0cc,
};

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/* -------------------------------------------- */

export class GalaxyLayer extends InteractionLayer {
  /** @type {GalaxyView|null} */
  view = null;

  #dragging = null;
  #hooks = [];
  #zoom = new SmoothZoom();

  static get layerOptions() {
    return foundry.utils.mergeObject(super.layerOptions, { name: 'swffgGalaxy', zIndex: 180 });
  }

  /** The layer's scene controls (added by main.js on the galaxy scene). */
  static controls() {
    const gm = game.user.isGM;
    return {
      name: 'swffgGalaxy',
      title: 'SWFFG_GALAXY.Controls.Title',
      icon: 'fas fa-galaxy',
      layer: 'swffgGalaxy',
      visible: true,
      activeTool: 'inspect',
      tools: [
        { name: 'inspect', title: 'SWFFG_GALAXY.Controls.Inspect', icon: 'fas fa-magnifying-glass' },
        {
          name: 'search',
          title: 'SWFFG_GALAXY.Controls.Search',
          icon: 'fas fa-magnifying-glass-location',
          button: true,
          onClick: () => openSystemSearch(),
        },
        { name: 'move', title: 'SWFFG_GALAXY.Controls.Move', icon: 'fas fa-up-down-left-right', visible: gm },
        {
          name: 'reference',
          title: 'SWFFG_GALAXY.Controls.Reference',
          icon: 'fas fa-map',
          toggle: true,
          visible: gm,
          active: gm && game.settings.get(MODULE, 'referenceVisible'),
          onClick: (active) => game.modules.get(MODULE).api.showReference(active),
        },
        {
          name: 'manager',
          title: 'SWFFG_GALAXY.Controls.Manager',
          icon: 'fas fa-gear',
          button: true,
          visible: gm,
          onClick: () => game.modules.get(MODULE).api.openManager(),
        },
      ],
    };
  }

  async _draw(options) {
    await super._draw(options);
    if (!isGalaxyScene(canvas.scene)) return;
    await loadCommonKnowledge();
    this.view = new GalaxyView();
    canvas.primary.addChild(this.view);
    this.view.build();
    this.#zoom.install();
    this.#hooks = [
      ['canvasPan', Hooks.on('canvasPan', () => this.view?.queueRefresh())],
      [CHANGED_HOOK, Hooks.on(CHANGED_HOOK, (change) => this.view?.onGalaxyChange(change))],
      [
        'updateUser',
        Hooks.on('updateUser', (user, change) => {
          if (!change.flags?.[MODULE]) return;
          if (game.user.isGM || user.id === game.user.id) this.view?.build();
        }),
      ],
    ];
  }

  /**
   * Centers the view on system `id`, zoomed in enough to read every name
   * around it (never zooms out), selects it and pings it for this user only.
   */
  async focusSystem(id) {
    const e = this.view?.entries.get(id);
    if (!e) return false;
    this.#zoom.stop();
    this.view.select(id);
    const close = (TIER_ZOOM[2] * 1.2) / pxPerSquare();
    const scale = Math.min(CONFIG.Canvas.maxZoom, Math.max(canvas.stage.scale.x, close));
    await canvas.animatePan({ x: e.px, y: e.py, scale, duration: 700 });
    canvas.controls.drawPing({ x: e.px, y: e.py }, { style: 'pulse', user: game.user });
    return true;
  }

  async _tearDown(options) {
    closeSystemSearch();
    for (const [name, id] of this.#hooks) Hooks.off(name, id);
    this.#hooks = [];
    this.#zoom.uninstall();
    this.view?.dispose();
    this.view = null;
    this.#dragging = null;
    return super._tearDown(options);
  }

  /* Clicks and drags reach the layer while it is the active one. */

  #hitAt(event) {
    const p = event.interactionData?.origin ?? event.getLocalPosition(canvas.stage);
    return this.view?.hitTest(p.x, p.y) ?? null;
  }

  _onClickLeft(event) {
    const id = this.#hitAt(event);
    this.view?.select(id);
    if (!id) return;
    Hooks.callAll('swffgGalaxy.systemClicked', id, event);
    if (game.activeTool === 'inspect') openSystemWindow(id);
  }

  _onClickRight(event) {
    // Foundry sends the right-click as soon as the button goes down, before it
    // knows whether a pan follows: Ctrl (Cmd on Mac) marks the intent.
    if (!game.user.isGM || !game.keyboard.isModifierActive(KeyboardManager.MODIFIER_KEYS.CONTROL)) return;
    const id = this.#hitAt(event);
    if (id) openRevealDialog([id]);
  }

  _canDragLeftStart(user, event) {
    return user.isGM && game.activeTool === 'move' && !!this.#hitAt(event);
  }

  _onDragLeftStart(event) {
    this.#dragging = this.#hitAt(event);
  }

  _onDragLeftMove(event) {
    if (!this.#dragging) return;
    const p = event.interactionData.destination;
    this.view?.placeEntry(this.#dragging, p.x, p.y);
  }

  async _onDragLeftDrop(event) {
    const id = this.#dragging;
    this.#dragging = null;
    if (!id) return;
    const p = event.interactionData.destination;
    const g = fromCanvas(p.x, p.y);
    const sys = galaxySystems()[id];
    const round = (v) => Math.round(v * 1000) / 1000;
    await updateSystems({ [id]: { x: round(g.x), y: round(g.y), m: 1 } });
    const square = `${String.fromCharCode(65 + Math.floor(g.x))}-${Math.floor(g.y) + 1}`;
    if (sys && square !== sys.g) ui.notifications.warn(game.i18n.format('SWFFG_GALAXY.Layer.OutsideSquare', { name: sys.n, grid: sys.g }));
  }

  _onDragLeftCancel(event) {
    if (this.#dragging) this.view?.resetEntry(this.#dragging);
    this.#dragging = null;
  }
}

/* -------------------------------------------- */

/**
 * Everything drawn for the galaxy, as one container of the primary group.
 *
 * An entry's label: `side` ('right' or 'left' of the dot, kept while shown),
 * `shown` (wanted on screen), `fade` (0 hidden to 1 shown, animated toward
 * `shown`), `base` (its scale at full size for the zoom).
 */
class GalaxyView extends PIXI.Container {
  entries = new Map(); // id -> {id, sys, dot, label, w, tier, important, level, r, px, py, gx, gy, side, shown, fade, base}
  order = []; // entries by label priority: tier, fame, then best known
  buckets = new Map(); // half-square cell -> [entry]
  labelCount = 0;
  selected = null;
  #queued = false;
  #fading = new Set(); // entries whose label is fading in or out
  #tick;
  #onMove;
  #onLeave;
  #card;

  constructor() {
    super();
    this.sortLayer = SORT_LAYER;
    this.elevation = 0;
    this.eventMode = 'none';
    this.grid = this.addChild(new PIXI.Graphics());
    this.gridLabels = this.addChild(new PIXI.Container());
    this.dots = this.addChild(new PIXI.Container());
    this.labels = this.addChild(new PIXI.Container());
    this.ring = this.addChild(new PIXI.Graphics());
    this.dotTexture = makeDotTexture();
    this.#card = document.createElement('div');
    this.#card.className = 'swffg-galaxy-card';
    this.#card.hidden = true;
    document.body.append(this.#card);
    // DOM listeners on the canvas element: Foundry clears the stage's PIXI
    // listeners once the scene is drawn.
    this.#onMove = (event) => this.#hover(event);
    this.#onLeave = () => this.#showCard(null);
    canvas.app.view.addEventListener('pointermove', this.#onMove);
    canvas.app.view.addEventListener('pointerleave', this.#onLeave);
    this.#tick = () => this.#fadeLabels(canvas.app.ticker.deltaMS);
    canvas.app.ticker.add(this.#tick);
  }

  dispose() {
    canvas.app?.ticker?.remove(this.#tick);
    this.#fading.clear();
    canvas.app?.view?.removeEventListener('pointermove', this.#onMove);
    canvas.app?.view?.removeEventListener('pointerleave', this.#onLeave);
    this.#card.remove();
    if (!this.destroyed) {
      this.parent?.removeChild(this);
      this.destroy({ children: true });
    }
    this.dotTexture.destroy(true);
  }

  /** What this client may see: GM everything; a player what they know. */
  #viewer() {
    if (game.user.isGM) {
      // The best level any player has, to dim what nobody knows.
      const best = {};
      for (const u of players()) for (const [id, lvl] of Object.entries(knowledgeOf(u))) best[id] = Math.max(best[id] ?? 0, lvl);
      return { gm: true, levels: best };
    }
    return { gm: false, levels: knowledgeOf(game.user) };
  }

  /** (Re)builds dots, grid and labels from the galaxy data. */
  build() {
    if (this.destroyed) return;
    const all = galaxySystems();
    const viewer = this.#viewer();
    ensureFont(all);
    this.dots.removeChildren().forEach((c) => c.destroy());
    this.labels.removeChildren().forEach((c) => c.destroy({ children: true }));
    this.#fading.clear();
    this.entries.clear();
    this.buckets.clear();
    this.labelCount = 0;
    for (const [id, sys] of Object.entries(all)) {
      const level = viewer.levels[id] ?? LEVELS.UNKNOWN;
      if (!viewer.gm && level < LEVELS.LOCATED) continue;
      const dot = new PIXI.Sprite(this.dotTexture);
      dot.anchor.set(0.5);
      dot.tint = REGION_COLORS[sys.r] ?? 0xffffff;
      dot.alpha = viewer.gm && level < LEVELS.LOCATED ? 0.4 : 1;
      this.dots.addChild(dot);
      const important = isImportant(id, sys);
      const tier = important ? 0 : sys.sw ? 1 : 2;
      const entry = { id, sys, dot, label: null, w: 0, level, important, tier, r: 0, px: 0, py: 0, gx: 0, gy: 0, side: null, shown: false, fade: 0, base: 0 };
      this.entries.set(id, entry);
      this.#place(entry, sys.x, sys.y);
    }
    const rank = new Map([...this.entries.keys()].map((id) => [id, fameRank(id)]));
    const byRank = (a, b) => (rank.get(a.id) === rank.get(b.id) ? 0 : rank.get(a.id) < rank.get(b.id) ? -1 : 1);
    this.order = [...this.entries.values()].sort((a, b) => a.tier - b.tier || byRank(a, b) || b.level - a.level);
    this.#drawGrid();
    if (this.selected && !this.entries.has(this.selected)) this.selected = null;
    this.refresh();
  }

  /** Galaxy data changed: move what moved, rebuild otherwise. */
  onGalaxyChange(change) {
    const changed = change?.systems;
    const ids = changed ? Object.keys(changed) : [];
    const movesOnly =
      ids.length > 0 &&
      ids.length < 50 &&
      ids.every((id) => {
        const keys = Object.keys(changed[id] ?? {});
        return this.entries.has(id) && keys.length && keys.every((k) => ['x', 'y', 'm'].includes(k));
      });
    if (!movesOnly) return this.build();
    const all = galaxySystems();
    for (const id of ids) {
      const entry = this.entries.get(id);
      entry.sys = all[id];
      this.#unbucket(entry);
      this.#place(entry, entry.sys.x, entry.sys.y);
    }
    this.refresh();
  }

  /** Places an entry at grid coordinates (x, y). */
  #place(entry, x, y) {
    const p = toCanvas(x, y);
    entry.px = p.x;
    entry.py = p.y;
    entry.gx = x;
    entry.gy = y;
    entry.dot.position.set(p.x, p.y);
    const key = cellKey(x, y);
    if (!this.buckets.has(key)) this.buckets.set(key, []);
    this.buckets.get(key).push(entry);
  }

  #unbucket(entry) {
    const list = this.buckets.get(cellKey(entry.gx, entry.gy));
    const i = list?.indexOf(entry) ?? -1;
    if (i >= 0) list.splice(i, 1);
  }

  /** Moves an entry's drawing during a drag (canvas pixels); data unchanged. */
  placeEntry(id, px, py) {
    const entry = this.entries.get(id);
    if (!entry) return;
    entry.dot.position.set(px, py);
    if (entry.label) this.#placeLabel(entry);
    if (this.selected === id) this.#drawRing();
  }

  resetEntry(id) {
    const entry = this.entries.get(id);
    if (entry) this.placeEntry(id, entry.px, entry.py);
  }

  select(id) {
    this.selected = id;
    this.refresh(); // the selected system's label goes first
  }

  /** The id of the system closest to canvas point (px, py), within reach. */
  hitTest(px, py) {
    const g = fromCanvas(px, py);
    const reach = HIT_PX / (canvas.stage.scale.x * pxPerSquare()); // in squares
    let best = null;
    let bestD = reach;
    const c0x = Math.floor((g.x - reach) * 2);
    const c1x = Math.floor((g.x + reach) * 2);
    const c0y = Math.floor((g.y - reach) * 2);
    const c1y = Math.floor((g.y + reach) * 2);
    for (let cx = c0x; cx <= c1x; cx++) {
      for (let cy = c0y; cy <= c1y; cy++) {
        for (const e of this.buckets.get(`${cx},${cy}`) ?? []) {
          const d = Math.hypot(e.gx - g.x, e.gy - g.y);
          // Equally close: the more important system wins.
          if (d < bestD || (d === bestD && (best === null || e.tier < best.tier))) {
            bestD = d;
            best = e;
          }
        }
      }
    }
    return best?.id ?? null;
  }

  queueRefresh() {
    if (this.#queued) return;
    this.#queued = true;
    requestAnimationFrame(() => {
      this.#queued = false;
      this.refresh();
    });
  }

  /**
   * Sizes dots and text for the zoom, and shows the labels that fit: by
   * priority (the selected system, then `order`), each label goes right of
   * its dot, or left where that would overlap a label already placed. A
   * shown label keeps its side: when that gets crowded, it fades out rather
   * than jumping. Labels fade in and out (see #fadeLabels).
   */
  refresh() {
    if (this.destroyed || !canvas.ready) return;
    const scale = canvas.stage.scale.x;
    const sq = pxPerSquare() * scale; // screen pixels per grid square
    const grow = Math.min(2.2, Math.max(0.55, (sq / 120) ** 0.4));
    for (const e of this.entries.values()) {
      const k = e.important ? IMPORTANT_DOT : 1;
      e.r = (DOT_PX * grow * k) / scale; // core radius, canvas pixels
      e.dot.scale.set((DOT_PX * grow * k) / (TEX_CORE * scale));
    }
    const labelPx = game.settings.get(MODULE, 'labelSize');
    const maxTier = TIER_ZOOM.reduce((tier, z, i) => (sq >= z ? i : tier), -1);
    const view = viewRect(80 / scale);
    const inView = (e) => e.px >= view.x0 && e.px <= view.x1 && e.py >= view.y0 && e.py <= view.y1;

    // Label collisions on a coarse screen grid: cell -> the system holding it.
    const cell = LABEL_CELL / scale;
    const taken = new Map();
    const claim = (owner, x0, y0, x1, y1) => {
      const cx0 = Math.floor(x0 / cell);
      const cx1 = Math.floor(x1 / cell);
      const cy0 = Math.floor(y0 / cell);
      const cy1 = Math.floor(y1 / cell);
      for (let cx = cx0; cx <= cx1; cx++) {
        for (let cy = cy0; cy <= cy1; cy++) {
          const held = taken.get(cx * 65536 + cy);
          if (held !== undefined && held !== owner) return false;
        }
      }
      for (let cx = cx0; cx <= cx1; cx++) for (let cy = cy0; cy <= cy1; cy++) taken.set(cx * 65536 + cy, owner);
      return true;
    };
    // Zoomed in closest, no label covers another system's dot; farther out,
    // the names of important systems matter more than the dots under them.
    if (maxTier === TIER_ZOOM.length - 1) {
      for (const e of this.entries.values()) if (inView(e)) claim(e.id, e.dot.x - e.r, e.dot.y - e.r, e.dot.x + e.r, e.dot.y + e.r);
    }
    const sizePx = labelPx * labelGrowth(sq);
    const layout = (e, wanted) => {
      if (!wanted) return this.#fadeOut(e);
      if (!e.label) {
        e.label = this.labels.addChild(makeLabel(e.sys.n, 0, 0.5));
        e.label.visible = false;
        e.w = e.label.textWidth / FONT_SIZE; // width per pixel of height
        this.labelCount++;
      }
      const px = e.important ? sizePx * IMPORTANT_LABEL : sizePx;
      const h = px / scale;
      const w = (e.w * px) / scale;
      const off = this.#labelOffset(e);
      // A shown label holds its place with a smaller box: no flicker.
      const keep = e.shown ? HOLD : 1;
      const fits = (side) => {
        const x0 = side === 'right' ? e.dot.x + off : e.dot.x - off - w;
        const mx = (w * (1 - keep)) / 2;
        const hh = (h * keep) / 2;
        return claim(e.id, x0 + mx, e.dot.y - hh, x0 + w - mx, e.dot.y + hh);
      };
      // While it is on screen at all, even fading, a label keeps its side.
      const side = (e.side ? [e.side] : ['right', 'left']).find(fits);
      if (!side) return this.#fadeOut(e);
      if (side !== e.side) {
        e.side = side;
        setAnchor(e.label, side === 'right' ? 0 : 1, 0.5);
      }
      e.base = px / (FONT_SIZE * scale);
      e.shown = true;
      this.#placeLabel(e);
      this.#styleLabel(e);
      if (e.fade < 1) this.#fading.add(e);
    };
    const first = this.selected ? this.entries.get(this.selected) : null;
    if (first) layout(first, inView(first));
    for (const e of this.order) if (e !== first) layout(e, e.tier <= maxTier && inView(e));
    // Labels fading out still follow the zoom.
    for (const e of this.#fading) {
      if (e.shown || !e.label) continue;
      e.base = (e.important ? sizePx * IMPORTANT_LABEL : sizePx) / (FONT_SIZE * scale);
      this.#placeLabel(e);
      this.#styleLabel(e);
    }

    const gridScale = (labelPx * 1.1) / (FONT_SIZE * scale);
    for (const label of this.gridLabels.children) label.scale.set(gridScale);
    this.#drawRing();
  }

  /** Starts fading a label out (it keeps its side until gone). */
  #fadeOut(e) {
    if (!e.label || !e.shown) return;
    e.shown = false;
    if (e.fade > 0) this.#fading.add(e);
    else this.#hideLabel(e);
  }

  /** A label fully gone: hidden, or freed when too many are kept. */
  #hideLabel(e) {
    if (!e.label) return;
    e.side = null;
    e.fade = 0;
    if (this.labelCount > MAX_LABELS) {
      e.label.destroy({ children: true });
      e.label = null;
      this.labelCount--;
    } else e.label.visible = false;
  }

  /** Beside its dot, on its side. */
  #placeLabel(e) {
    const off = this.#labelOffset(e);
    e.label.position.set(e.dot.x + (e.side === 'left' ? -off : off), e.dot.y);
  }

  /** Alpha and size from the fade: it grows in and shrinks out. */
  #styleLabel(e) {
    const f = e.fade;
    e.label.visible = f > 0;
    e.label.alpha = f * Math.max(0.7, e.dot.alpha);
    const ease = 1 - (1 - f) * (1 - f);
    e.label.scale.set(e.base * (GROW_FROM + (1 - GROW_FROM) * ease));
  }

  /** Moves the fading labels on by `ms` (called every frame). */
  #fadeLabels(ms) {
    if (!this.#fading.size || this.destroyed) return;
    const step = ms / FADE_MS;
    for (const e of this.#fading) {
      if (!e.label) {
        this.#fading.delete(e);
        continue;
      }
      e.fade = e.shown ? Math.min(1, e.fade + step) : Math.max(0, e.fade - step);
      this.#styleLabel(e);
      if (e.fade === (e.shown ? 1 : 0)) {
        this.#fading.delete(e);
        if (!e.shown) this.#hideLabel(e);
      }
    }
  }

  /** From the dot's center to its label: past the dark border, plus a gap. */
  #labelOffset(entry) {
    return (entry.r * TEX_EDGE) / TEX_CORE + 3 / canvas.stage.scale.x;
  }

  #drawGrid() {
    const g = this.grid.clear();
    g.lineStyle({ width: 1, color: 0x9fb4d0, alpha: 0.22, native: true });
    for (let c = GRID.col0; c <= GRID.col1; c++) {
      const a = toCanvas(c, GRID.row0);
      const b = toCanvas(c, GRID.row1);
      g.moveTo(a.x, a.y).lineTo(b.x, b.y);
    }
    for (let r = GRID.row0; r <= GRID.row1; r++) {
      const a = toCanvas(GRID.col0, r);
      const b = toCanvas(GRID.col1, r);
      g.moveTo(a.x, a.y).lineTo(b.x, b.y);
    }
    this.gridLabels.removeChildren().forEach((c) => c.destroy({ children: true }));
    const add = (text, x, y) => {
      const p = toCanvas(x, y);
      const label = this.gridLabels.addChild(makeLabel(text, 0.5, 0.5));
      label.alpha = 0.55;
      label.position.set(p.x, p.y);
    };
    for (let c = GRID.col0; c < GRID.col1; c++) {
      const letter = String.fromCharCode(65 + c);
      add(letter, c + 0.5, GRID.row0 - 0.3);
      add(letter, c + 0.5, GRID.row1 + 0.3);
    }
    for (let r = GRID.row0; r < GRID.row1; r++) {
      add(String(r + 1), GRID.col0 - 0.3, r + 0.5);
      add(String(r + 1), GRID.col1 + 0.3, r + 0.5);
    }
  }

  #drawRing() {
    const g = this.ring.clear();
    const e = this.selected ? this.entries.get(this.selected) : null;
    if (!e) return;
    const scale = canvas.stage.scale.x;
    g.lineStyle({ width: 2 / scale, color: 0xffffff, alpha: 0.9 });
    g.drawCircle(e.dot.x, e.dot.y, (e.r * TEX_EDGE) / TEX_CORE + 3 / scale);
  }

  #hover(event) {
    if (this.destroyed || !canvas.ready) return;
    const p = canvas.canvasCoordinatesFromClient({ x: event.clientX, y: event.clientY });
    const id = this.hitTest(p.x, p.y);
    this.#showCard(id ? this.entries.get(id) : null, event);
  }

  /** The hover card: name, sector, region, grid; for the GM, who knows it. */
  #showCard(entry, event) {
    const card = this.#card;
    if (!entry) {
      card.hidden = true;
      return;
    }
    if (card.dataset.id !== entry.id) {
      card.dataset.id = entry.id;
      const s = entry.sys;
      const sector = s.s ? `${esc(s.s)}${s.ss ? ` (${esc(s.ss)})` : ''}` : esc(t('Layer.NoSector'));
      const lines = [
        `<strong>${esc(s.n)}</strong>`,
        `<span>${sector}</span>`,
        `<span>${esc(t(`Regions.${s.r}`))} · ${esc(s.g)}${s.ind ? ` · ${esc(t('Layer.Independent'))}` : ''}</span>`,
      ];
      if (game.user.isGM) {
        const known = players()
          .map((u) => [u, knowledgeOf(u)[entry.id] ?? 0])
          .filter(([, lvl]) => lvl > 0)
          .map(([u, lvl]) => `${esc(u.name)} (${esc(t(`Levels.${LEVEL_KEYS[lvl]}`))})`);
        lines.push(`<em>${known.length ? known.join(', ') : esc(t('Layer.KnownByNobody'))}</em>`);
      }
      card.innerHTML = lines.join('');
    }
    card.hidden = false;
    card.style.left = `${(event?.clientX ?? 0) + 16}px`;
    card.style.top = `${(event?.clientY ?? 0) + 12}px`;
  }
}

/* -------------------------------------------- */

let fontChars = '';

/**
 * Builds the label fonts with every character the names use. A bitmap
 * font's outline is part of each letter and letters are spaced without it,
 * so each letter's outline would cover the one before. Hence two fonts with
 * the same metrics: the outline alone (drawn first) and the letters with a
 * transparent outline of the same thickness (drawn on top).
 */
function ensureFont(all) {
  const chars = new Set();
  for (let c = 32; c < 127; c++) chars.add(String.fromCharCode(c));
  for (const s of Object.values(all)) for (const ch of s.n ?? '') chars.add(ch);
  const list = [...chars].sort().join('');
  if (list === fontChars && PIXI.BitmapFont.available[FONT] && PIXI.BitmapFont.available[FONT_HALO]) return;
  fontChars = list;
  const base = {
    fontFamily: CONFIG.canvasTextStyle?.fontFamily ?? 'Signika',
    fontSize: FONT_SIZE,
    fontWeight: '600',
    strokeThickness: HALO,
    lineJoin: 'round',
  };
  const fonts = [
    [FONT_HALO, { ...base, fill: 0x020308, stroke: 0x020308 }],
    [FONT, { ...base, fill: 0xf4f7fb, stroke: 'rgba(0,0,0,0)' }],
  ];
  for (const [name, style] of fonts) {
    if (PIXI.BitmapFont.available[name]) PIXI.BitmapFont.uninstall(name);
    PIXI.BitmapFont.from(name, style, { chars: [...chars], resolution: 2, padding: 8 });
  }
}

/** A label: its outline underneath, its letters on top (see ensureFont). */
function makeLabel(text, anchorX, anchorY) {
  const label = new PIXI.Container();
  for (const fontName of [FONT_HALO, FONT]) {
    const part = label.addChild(new PIXI.BitmapText(text, { fontName, fontSize: FONT_SIZE }));
    part.anchor.set(anchorX, anchorY);
  }
  label.textWidth = label.children[1].textWidth;
  return label;
}

/** Sets the anchor of both parts of a label. */
function setAnchor(label, x, y) {
  for (const part of label.children) part.anchor.set(x, y);
}

/** A white core (tinted by region) inside a dark border; the tint leaves black as it is. */
function makeDotTexture() {
  const g = new PIXI.Graphics();
  g.beginFill(0x000000, 0.9).drawCircle(0, 0, TEX_EDGE).endFill();
  g.beginFill(0xffffff, 1).drawCircle(0, 0, TEX_CORE).endFill();
  const texture = canvas.app.renderer.generateTexture(g, { resolution: 2 });
  g.destroy();
  return texture;
}

const cellKey = (x, y) => `${Math.floor(x * 2)},${Math.floor(y * 2)}`;

/** The visible canvas area, with a margin (canvas pixels). */
function viewRect(margin) {
  const tr = canvas.stage.worldTransform;
  const [w, h] = canvas.screenDimensions;
  const a = tr.applyInverse(new PIXI.Point(0, 0));
  const b = tr.applyInverse(new PIXI.Point(w, h));
  return { x0: a.x - margin, y0: a.y - margin, x1: b.x + margin, y1: b.y + margin };
}
