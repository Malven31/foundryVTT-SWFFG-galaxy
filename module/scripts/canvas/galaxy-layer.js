// The galaxy layer, on the galaxy scene only: system dots, their labels and
// the C–W / 1–21 grid, sector borders, hyperspace routes and markers, drawn
// in the primary canvas group between drawings and tokens (so ship tokens
// stay on top); a hover card; GM tools (move systems with the "move" tool,
// place markers with the "markers" tool, draw routes, Ctrl + right-click to
// reveal). The shortcuts are listed in the module settings (settings.js):
// keep both in step.
//
// Players see the systems they know (level >= located), and the routes,
// sectors and markers they know. The GM sees everything, dimmed where no
// player knows it, or with "View as" exactly what one player sees.

import { GRID, LEVEL_KEYS, LEVELS, MODULE, REGIONS } from '../constants.js';
import { chooseViewAs, gmView, playersMap, setPlayersMap, VIEW_HOOK, viewer } from '../galaxy/view-as.js';
import { openBulkReveal } from '../apps/bulk-reveal.js';
import { fameRank, famousRank, knowledgeOf, knownByAnyPlayer, knownSet, isImportant, loadCommonKnowledge, players } from '../galaxy/knowledge.js';
import { ensurePopulations, onPopulationChange, populationOf } from '../galaxy/prominence.js';
import { MARKER_KINDS, canSee, markerIcon, markerPlace, markerTint, markers as galaxyMarkers, moveMarker, openMarkerLink } from '../galaxy/markers.js';
import { labelSpots, ROUTE_COLORS, routeColor, routeHasName, routeKind, routeName, routes as galaxyRoutes, SMOOTH_STEPS, smoothPath } from '../galaxy/routes.js';
import { arcPoint, regionOutlines, textArc } from '../galaxy/regions.js';
import { fromCanvas, isGalaxyScene, pxPerSquare, toCanvas } from '../galaxy/scene.js';
import { sectorBorders } from '../galaxy/sectors.js';
import { CHANGED_HOOK, systems as galaxySystems, updateSystems } from '../galaxy/store.js';
import { openMarkerDialog } from '../apps/marker-dialog.js';
import { openRevealDialog } from '../apps/reveal-dialog.js';
import { openRouteEditor } from '../apps/route-editor.js';
import { closeSystemSearch, openSystemSearch } from '../apps/system-search.js';
import { openSystemWindow } from '../apps/system-window.js';
import { SmoothZoom } from './smooth-zoom.js';

const FONT = 'SWFFGGalaxy'; // the letters
const FONT_HALO = 'SWFFGGalaxyHalo'; // their dark outline, drawn underneath
const FONT_SIZE = 36; // the bitmap font's own size; labels are scaled from it
const HALO = 9; // outline thickness at FONT_SIZE
const SORT_LAYER = 650; // primary group: drawings 600 < galaxy < tokens 700
const DOT_PX = 3.2; // dot core radius on screen at a medium zoom
// How much a system stands out, its weight from 0 to 1 (prominence.js): the
// famous and the most populated, then major trade routes, then lanes.
const FAME_WEIGHT = [
  [30, 1], // the 30 most famous (common-knowledge order: Coruscant first)…
  [90, 0.85],
  [Infinity, 0.7], // …any other famous system
];
const POP_WEIGHT = { 12: 1, 11: 0.85, 10: 0.7, 9: 0.45 }; // by order of population (12: trillions; billions are common); fewer: 0
const ROUTE_WEIGHT = { major: 0.5, lane: 0.35, other: 0.35 }; // on a route the viewer knows
const DOT_FAR = [0.6, 1.7]; // dot size from weight 0 to 1, zoomed out…
const DOT_NEAR = [0.9, 1.3]; // …and zoomed in close
const DOT_ZOOM = [50, 400]; // from far to close: grid squares of this many screen pixels
const FAINT_ALPHA = 0.5; // weight 0, zoomed out: faint
const LABEL_WEIGHT = 0.22; // labels grow by this share at weight 1…
const LABEL_TINT = [0xc4c9d4, 0xe6e9ef, 0xffffff]; // …and are grey at weight 0, light below WHITE_FROM, white from it
const WHITE_FROM = 0.8; // from this weight (the 90 most famous, hundreds of billions), white labels and whiter dots
const FIRST_WEIGHT = 0.6; // from this weight (famous, tens of billions), labels show with the most important
const GLOW_FROM = 1; // weight from which a system is ringed (the 30 most famous, trillions)…
const GLOW_SIZE = 3.6; // …a ring and halo this many dot radii wide…
const GLOW_ALPHA = [0.85, 0.4]; // …its strength at weight 1, zoomed out and close
const GLOW_TEX = 64; // the glow texture's radius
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

const ROUTE_COLOR = ROUTE_COLORS.other; // the route being drawn, unless the GM chose a color
// By kind (routes.js): the five major routes, the published map's thinner lanes, the GM's routes.
const ROUTE_WIDTH = { major: 3, lane: 1.5, other: 2 }; // screen pixels
const ROUTE_ALPHA = { major: 0.95, lane: 0.6, other: 0.8 };
const ROUTE_CASING = { color: 0x05070d, extra: 2, alpha: { major: 0.55, lane: 0.3, other: 0.45 } }; // a dark edge under each line
// Region outlines, from zoomed out to zoomed in (grid squares of REGION_DOT_ZOOM screen pixels):
// close small dots far out, so they read as a line and not as systems.
const REGION_DOT_ZOOM = [30, 150];
const REGION_DOT_STEP = [3.5, 7]; // screen pixels between two dots…
const REGION_DOT_PX = [0.7, 1.15]; // …their radius…
const REGION_DOT_TEX = 8; // …(the dot texture's radius)…
const REGION_DOT_COLOR = 0xc3cdf0; // …color…
const REGION_DOT_ALPHA = 0.32; // …and strength
const REGION_DOT_MAX = 9000; // dots drawn at most
// Region names: their own font (Bruno Ace, shipped with Foundry, SIL Open Font License).
const REGION_FONT = 'SWFFGGalaxyRegion';
const REGION_FONT_HALO = 'SWFFGGalaxyRegionHalo';
const REGION_FAMILY = 'Bruno Ace';
const REGION_FONT_SIZE = 48; // the bitmap font's own size
const REGION_HALO = 6; // its dark edge at that size
const REGION_SPACING = 0.12; // room between letters, per unit of font size
const REGION_NAME_ALPHA = 0.5; // their strength…
const REGION_NAME_PX = [10, 1.9]; // …screen size: at least this, at most this many times the label size…
const REGION_NAME_FADE = [160, 320]; // …fading out between these grid square sizes (screen pixels)
const ROUTE_LABEL_EVERY = 4; // grid squares between two names along a route
const ROUTE_LABEL_ZOOM = 45; // route names show once a grid square is this many screen pixels wide
const SECTOR_COLOR = 0xb4c2ff;
const SECTOR_ZOOM = [60, 130]; // sector borders fade in between these grid square sizes
const SECTOR_LABEL_ZOOM = 150; // sector names from this size on
const MARKER_PX = 24; // marker size on screen
const MARKER_TEX = 64; // marker texture size
const clamp01 = (v) => Math.min(1, Math.max(0, v));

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
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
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
        { name: 'markers', title: 'SWFFG_GALAXY.Controls.Markers', icon: 'fas fa-location-dot', visible: gm },
        {
          name: 'route',
          title: 'SWFFG_GALAXY.Controls.Route',
          icon: 'fas fa-route',
          button: true,
          visible: gm,
          onClick: () => openRouteEditor(),
        },
        {
          name: 'showRoutes',
          title: 'SWFFG_GALAXY.Controls.ShowRoutes',
          icon: 'fas fa-bezier-curve',
          toggle: true,
          active: game.settings.get(MODULE, 'showRoutes'),
          onClick: (active) => game.settings.set(MODULE, 'showRoutes', active),
        },
        {
          name: 'showSectors',
          title: 'SWFFG_GALAXY.Controls.ShowSectors',
          icon: 'fas fa-draw-polygon',
          toggle: true,
          active: game.settings.get(MODULE, 'showSectors'),
          onClick: (active) => game.settings.set(MODULE, 'showSectors', active),
        },
        {
          name: 'showRegions',
          title: 'SWFFG_GALAXY.Controls.ShowRegions',
          icon: 'fas fa-bullseye',
          toggle: true,
          active: game.settings.get(MODULE, 'showRegions'),
          onClick: (active) => game.settings.set(MODULE, 'showRegions', active),
        },
        {
          name: 'bulkReveal',
          title: 'SWFFG_GALAXY.Controls.BulkReveal',
          icon: 'fas fa-eye',
          button: true,
          visible: gm,
          onClick: () => openBulkReveal(),
        },
        {
          name: 'viewAs',
          title: 'SWFFG_GALAXY.Controls.ViewAs',
          icon: 'fas fa-user-secret',
          button: true,
          visible: gm,
          onClick: () => chooseViewAs(),
        },
        {
          name: 'playersMap',
          title: 'SWFFG_GALAXY.Controls.PlayersMap',
          icon: 'fas fa-users',
          toggle: true,
          visible: gm,
          active: gm && game.settings.get(MODULE, 'playersMap'),
          onClick: (active) => setPlayersMap(active),
        },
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

  /**
   * Foundry activates again, on the next scene it draws, the layer that was
   * active. Off the galaxy scene, which has no galaxy tools, the tokens' layer
   * stands in: else the galaxy layer stayed active there (tokens out of reach),
   * and back on the galaxy, Foundry looked for its tools among that scene's,
   * failed, and left the canvas hidden (black) and loading.
   */
  activate(options) {
    if (!isGalaxyScene(canvas.scene)) return canvas.tokens.activate();
    return super.activate(options);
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
          if (gmView() || user.id === viewer().id) this.view?.build();
        }),
      ],
      [VIEW_HOOK, Hooks.on(VIEW_HOOK, () => this.view?.build())],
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

  #point(event) {
    return event.interactionData?.origin ?? event.getLocalPosition(canvas.stage);
  }

  #hitAt(event) {
    const p = this.#point(event);
    return this.view?.hitTest(p.x, p.y) ?? null;
  }

  #markerAt(event) {
    const p = this.#point(event);
    return this.view?.markerAt(p.x, p.y) ?? null;
  }

  _onClickLeft(event) {
    const gm = game.user.isGM;
    const tool = game.activeTool;
    // Markers lie over systems: they answer first.
    const markerId = this.#markerAt(event);
    if (markerId) {
      if (gm && tool === 'markers') return openMarkerDialog({ id: markerId });
      return openMarkerLink(galaxyMarkers()[markerId]);
    }
    const id = this.#hitAt(event);
    if (gm && tool === 'markers') {
      if (id) return openMarkerDialog({ sys: id });
      const g = fromCanvas(this.#point(event).x, this.#point(event).y);
      return openMarkerDialog({ at: { x: round3(g.x), y: round3(g.y) } });
    }
    this.view?.select(id);
    if (!id) return;
    // A listener returning false takes the click (the route editor, a datapad being filled).
    if (Hooks.call('swffgGalaxy.systemClicked', id, event) === false) return;
    if (tool === 'inspect') openSystemWindow(id);
  }

  _onClickRight(event) {
    // Foundry sends the right-click as soon as the button goes down, before it
    // knows whether a pan follows: Ctrl (Cmd on Mac) marks the intent.
    if (!game.user.isGM || !game.keyboard.isModifierActive(KeyboardManager.MODIFIER_KEYS.CONTROL)) return;
    const markerId = this.#markerAt(event);
    if (markerId) return openMarkerDialog({ id: markerId });
    const id = this.#hitAt(event);
    if (id) openRevealDialog([id]);
  }

  _canDragLeftStart(user, event) {
    if (!user.isGM) return false;
    if (game.activeTool === 'markers') return !!this.#markerAt(event);
    return game.activeTool === 'move' && !!this.#hitAt(event);
  }

  _onDragLeftStart(event) {
    this.#dragging = game.activeTool === 'markers' ? { marker: this.#markerAt(event) } : { system: this.#hitAt(event) };
  }

  _onDragLeftMove(event) {
    const d = this.#dragging;
    if (!d) return;
    const p = event.interactionData.destination;
    if (d.marker) this.view?.dragMarker(d.marker, p.x, p.y);
    else if (d.system) this.view?.placeEntry(d.system, p.x, p.y);
  }

  async _onDragLeftDrop(event) {
    const d = this.#dragging;
    this.#dragging = null;
    if (!d) return;
    const p = event.interactionData.destination;
    const g = fromCanvas(p.x, p.y);
    // A marker dropped on a system follows it; elsewhere it stays put.
    if (d.marker) {
      const sys = this.view?.hitTest(p.x, p.y);
      await moveMarker(d.marker, sys ? { sys } : { x: round3(g.x), y: round3(g.y) });
      return this.view?.refresh();
    }
    const id = d.system;
    if (!id) return;
    const sys = galaxySystems()[id];
    await updateSystems({ [id]: { x: round3(g.x), y: round3(g.y), m: 1 } });
    const square = `${String.fromCharCode(65 + Math.floor(g.x))}-${Math.floor(g.y) + 1}`;
    if (sys && square !== sys.g) ui.notifications.warn(game.i18n.format('SWFFG_GALAXY.Layer.OutsideSquare', { name: sys.n, grid: sys.g }));
  }

  _onDragLeftCancel(event) {
    const d = this.#dragging;
    this.#dragging = null;
    if (d?.system) this.view?.resetEntry(d.system);
    else if (d?.marker) this.view?.refresh();
  }
}

const round3 = (v) => Math.round(v * 1000) / 1000;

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
  freeLabels = []; // system labels no system holds, kept for reuse (see #freeLabel)
  selected = null;
  routeLines = []; // {id, path (canvas pixels), kind, major, color, dim, labels}
  sectorNames = []; // {label, key, dim, x, y, w}
  markerEntries = new Map(); // id -> {id, m, c (container), px, py, sys, slot, r}
  draft = null; // the route being drawn: {sys: [ids], color}
  #queued = false;
  #fading = new Set(); // entries whose label is fading in or out
  #routeFading = new Set(); // route names fading in or out
  #sectorsQueued = null;
  #offPopulations = null;
  #dotScale = null; // the zoom the dots were last sized for (null: size them again)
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
    this.regionDots = this.addChild(particles()); // the regions' dotted outlines
    this.regionLabels = this.addChild(new PIXI.Container());
    this.sectorLines = this.addChild(new PIXI.Graphics()); // sectors some player knows (all, for a player)
    this.sectorLinesDim = this.addChild(new PIXI.Graphics()); // GM: sectors nobody knows
    this.sectorLabels = this.addChild(new PIXI.Container());
    this.routes = this.addChild(new PIXI.Graphics());
    this.draftLine = this.addChild(new PIXI.Graphics()); // the route being drawn, over the others
    this.routeLabels = this.addChild(new PIXI.Container());
    this.glows = this.addChild(new PIXI.Container()); // halos of the systems that stand out most
    this.dots = this.addChild(particles()); // the systems' dots (see #dotsChanged)
    this.labels = this.addChild(new PIXI.Container());
    this.markerLayer = this.addChild(new PIXI.Container());
    this.ring = this.addChild(new PIXI.Graphics());
    this.dotTexture = makeDotTexture();
    this.markerTexture = makeMarkerTexture();
    this.regionDotTexture = makeRegionDotTexture();
    this.glowTexture = makeGlowTexture();
    this.regionLines = []; // the outlines, canvas pixels: [[x, y]] each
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
    // Populations known (or changed): the systems are weighed again.
    this.#offPopulations = onPopulationChange(() => {
      if (this.destroyed) return;
      this.#weigh();
      this.refresh();
    });
  }

  dispose() {
    canvas.app?.ticker?.remove(this.#tick);
    this.#offPopulations?.();
    clearTimeout(this.#sectorsQueued);
    this.#fading.clear();
    canvas.app?.view?.removeEventListener('pointermove', this.#onMove);
    canvas.app?.view?.removeEventListener('pointerleave', this.#onLeave);
    this.#card.remove();
    if (!this.destroyed) {
      this.parent?.removeChild(this);
      this.destroy({ children: true });
    }
    this.dotTexture.destroy(true);
    this.markerTexture.destroy(true);
    this.regionDotTexture.destroy(true);
    this.glowTexture.destroy(true);
  }

  /**
   * Its bounds: the whole canvas. PIXI asks for them on every frame (the
   * primary group has a filter and a mask), and would otherwise go through
   * every dot, label and letter to work them out.
   */
  calculateBounds() {
    this._bounds.clear();
    const r = canvas.dimensions?.rect;
    if (r) this._bounds.addFrame(this.transform, r.x, r.y, r.x + r.width, r.y + r.height);
    this._bounds.updateID = this._boundsID;
  }

  /** The dots changed (place, size, tint, alpha): sent to the GPU again on the next frame. */
  #dotsChanged() {
    this.dots.onChildrenChange(0);
  }

  /**
   * What this client may see: GM everything; a player (or the GM viewing as
   * one) what they know; the GM's players' map what they know between them,
   * each system at the best level any of them has.
   */
  #viewer() {
    if (gmView()) {
      // The best level any player has, to dim what nobody knows.
      const best = {};
      for (const u of players()) for (const [id, lvl] of Object.entries(knowledgeOf(u))) best[id] = Math.max(best[id] ?? 0, lvl);
      return { gm: !playersMap(), levels: best };
    }
    return { gm: false, levels: knowledgeOf(viewer()) };
  }

  /**
   * The keys of `field` ('routes', 'sectors', 'markers') the map shows only
   * when known: the viewer's, the players' between them (players' map), or
   * null for the GM's map (all of them, dimmed where nobody knows them).
   */
  #knownOnMap(field) {
    if (!gmView()) return knownSet(viewer(), field);
    return playersMap() ? knownByAnyPlayer(field) : null;
  }

  /**
   * (Re)builds everything from the galaxy data. The systems still shown
   * keep their dot and label (making and freeing thousands takes long).
   */
  build() {
    if (this.destroyed) return;
    const all = galaxySystems();
    const viewer = this.#viewer();
    ensureFont(all, this.#extraNames());
    const old = new Map(this.entries);
    const first = !old.size;
    this.entries.clear();
    this.buckets.clear();
    this.#card.dataset.id = ''; // its text is made again on the next hover
    let added = false;
    for (const [id, sys] of Object.entries(all)) {
      const level = viewer.levels[id] ?? LEVELS.UNKNOWN;
      if (!viewer.gm && level < LEVELS.LOCATED) continue;
      const important = isImportant(id, sys);
      const dim = viewer.gm && level < LEVELS.LOCATED ? 0.4 : 1; // GM: nobody knows it
      let entry = old.get(id);
      if (entry) {
        old.delete(id);
        Object.assign(entry, { sys, dim, level, important });
        // Renamed, or the fonts were rebuilt: its label is made again when shown.
        if (entry.label && !labelReusable(entry.label, sys.n)) this.#dropLabel(entry);
      } else {
        const dot = this.dots.addChild(new PIXI.Sprite(this.dotTexture));
        dot.anchor.set(0.5);
        entry = { id, sys, dot, glow: null, weight: 0, dim, label: null, w: 0, level, important, tier: 2, r: 0, px: 0, py: 0, gx: 0, gy: 0, side: null, shown: false, fade: 0, base: 0 };
        added = true;
      }
      this.entries.set(id, entry);
      this.#place(entry, sys.x, sys.y);
    }
    // No longer shown.
    for (const entry of old.values()) {
      this.#dropLabel(entry);
      entry.dot.destroy();
    }
    // New dots in the order of the systems, as a first build draws them.
    if (added && !first) {
      const at = new Map([...this.entries.values()].map((e, i) => [e.dot, i]));
      this.dots.children.sort((a, b) => at.get(a) - at.get(b));
    }
    this.#weigh();
    this.#loadPopulations();
    this.#drawGrid();
    this.#buildRegions();
    this.#buildSectors();
    this.#buildRoutes();
    this.#buildMarkers();
    if (this.selected && !this.entries.has(this.selected)) this.selected = null;
    this.refresh();
  }

  /**
   * How much each system stands out (see systemWeight): its dot's tint and
   * glow, its label's tint, its tier (when its label may show) and the label
   * order: tier, weight, fame, then best known.
   */
  #weigh() {
    const kinds = this.#routeKinds();
    this.glows.removeChildren().forEach((c) => c.destroy());
    // Weights size the dots: sized again on the next refresh.
    this.#dotScale = null;
    this.#dotsChanged();
    const white = foundry.utils.Color.from(0xffffff);
    for (const e of this.entries.values()) {
      const w = systemWeight(e.id, e.sys, kinds.get(e.id));
      e.weight = w;
      const color = foundry.utils.Color.from(REGION_COLORS[e.sys.r] ?? 0xffffff);
      // The brightest systems shine whiter, ringed by a halo of their region's color.
      e.dot.tint = w > WHITE_FROM ? Number(color.mix(white, (w - WHITE_FROM) * 1.5)) : Number(color);
      e.glow = null;
      if (w >= GLOW_FROM) {
        e.glow = this.glows.addChild(new PIXI.Sprite(this.glowTexture));
        e.glow.anchor.set(0.5);
        e.glow.tint = Number(color.mix(white, 0.25));
        e.glow.position.copyFrom(e.dot.position);
      }
      e.tier = e.important || w >= FIRST_WEIGHT ? 0 : e.sys.sw || w > 0 ? 1 : 2;
      if (e.label) e.label.children[1].tint = labelTint(w);
    }
    const rank = new Map([...this.entries.keys()].map((id) => [id, fameRank(id)]));
    const byRank = (a, b) => (rank.get(a.id) === rank.get(b.id) ? 0 : rank.get(a.id) < rank.get(b.id) ? -1 : 1);
    this.order = [...this.entries.values()].sort((a, b) => a.tier - b.tier || b.weight - a.weight || byRank(a, b) || b.level - a.level);
  }

  /** The shown systems' populations: from the generator, in the background the first time (weighed again when known, see the constructor). */
  #loadPopulations(fresh = false) {
    ensurePopulations([...this.entries.keys()], { fresh });
  }

  /** The best kind of route through each system ('major', 'lane', 'other'), among the routes the viewer sees. */
  #routeKinds() {
    const known = this.#knownOnMap('routes');
    const rank = { major: 2, lane: 1, other: 1 };
    const kinds = new Map();
    for (const [id, r] of Object.entries(galaxyRoutes())) {
      if (known && !known[id]) continue;
      const kind = routeKind(r);
      for (const s of r.sys ?? []) if (!kinds.has(s) || rank[kind] > rank[kinds.get(s)]) kinds.set(s, kind);
    }
    return kinds;
  }

  /** Names drawn besides the systems': routes and regions (for the label fonts). */
  #extraNames() {
    const names = Object.entries(galaxyRoutes()).map(([id, r]) => routeName(id, r));
    for (const r of REGIONS) names.push(regionLabel(r).toLocaleUpperCase(game.i18n.lang));
    if (this.draft?.name) names.push(this.draft.name);
    return names;
  }

  /**
   * Galaxy data changed: redraw routes or markers alone, move the systems
   * that moved, rebuild otherwise.
   */
  onGalaxyChange(change) {
    const keys = Object.keys(change ?? {});
    const partial = keys.length > 0 && keys.every((k) => ['systems', 'routes', 'markers'].includes(k));
    if (!partial || ensureFont(galaxySystems(), this.#extraNames())) return this.build();
    if (change.systems !== undefined && !this.#moveSystems(change.systems)) return this.build();
    if (change.routes || change.systems) this.#buildRoutes();
    if (change.routes) {
      this.#weigh(); // systems on a route stand out…
      this.#loadPopulations(true); // …and a major route brings people
    }
    if (change.markers || change.systems) this.#buildMarkers();
    if (change.systems) this.#queueSectors();
    this.refresh();
  }

  /** Moves the systems that moved; false when something else changed. */
  #moveSystems(changed) {
    const ids = changed ? Object.keys(changed) : [];
    const movesOnly =
      ids.length > 0 &&
      ids.length < 50 &&
      ids.every((id) => {
        const keys = Object.keys(changed[id] ?? {});
        return this.entries.has(id) && keys.length && keys.every((k) => ['x', 'y', 'm'].includes(k));
      });
    if (!movesOnly) return false;
    const all = galaxySystems();
    for (const id of ids) {
      const entry = this.entries.get(id);
      entry.sys = all[id];
      this.#unbucket(entry);
      this.#place(entry, entry.sys.x, entry.sys.y);
    }
    return true;
  }

  /* -------------------------------------------- */
  /*  Regions                                     */
  /* -------------------------------------------- */

  /**
   * The regions, for everyone (common knowledge): their outlines (dotted,
   * drawn on refresh) and their names, letter by letter along their ring,
   * tinted like the region's systems (laid out on refresh, see
   * #drawRegions).
   */
  #buildRegions() {
    this.regionLabels.removeChildren().forEach((c) => c.destroy({ children: true }));
    this.regionLines = [];
    this.regionNames = [];
    if (!game.settings.get(MODULE, 'showRegions')) return;
    const lang = game.i18n.lang;
    const texts = {};
    for (const r of REGIONS) texts[r] = regionLabel(r).toLocaleUpperCase(lang);
    ensureRegionFont(Object.values(texts), () => this.#queueSectors());
    const perEm = {};
    for (const r of REGIONS) {
      const widths = regionGlyphWidths(texts[r]); // per unit of font size
      texts[r] = { text: texts[r], widths };
      perEm[r] = widths.reduce((a, w) => a + w, 0) + REGION_SPACING * (widths.length - 1);
    }
    const data = cachedRegions(galaxySystems(), perEm);
    for (const b of data.borders) {
      this.regionLines.push(
        b.pts.map(([x, y]) => {
          const p = toCanvas(x, y);
          return [p.x, p.y];
        }),
      );
    }
    const c = toCanvas(data.center[0], data.center[1]);
    this.regionCenter = [c.x, c.y];
    const pps = pxPerSquare();
    // The region's color, lightened: bright on the dark map.
    const tint = (r) => Number(foundry.utils.Color.from(REGION_COLORS[r] ?? 0xffffff).mix(foundry.utils.Color.from(0xffffff), 0.35));
    for (const n of data.names) {
      const { text, widths } = texts[n.r];
      const name = this.regionLabels.addChild(new PIXI.Container());
      const letters = [...text].map((ch) => {
        if (ch === ' ') return null;
        const letter = name.addChild(makeRegionLetter(ch));
        letter.children[1].tint = tint(n.r);
        return letter;
      });
      const p = toCanvas(n.x, n.y);
      this.regionNames.push({ letters, widths, x: p.x, y: p.y, size: n.em * pps, laid: 0 });
    }
  }

  /**
   * Lays a region name's letters along its curve, `size` canvas pixels high
   * (spacing and bend follow the size).
   */
  #layRegionName(rn, size) {
    const k = size / REGION_FONT_SIZE;
    const gap = REGION_SPACING * size;
    const length = rn.widths.reduce((a, w) => a + w * size, 0) + gap * (rn.widths.length - 1);
    const arc = textArc(this.regionCenter, rn.x, rn.y, length);
    let u = -length / 2;
    rn.widths.forEach((w0, i) => {
      const w = w0 * size;
      const at = arcPoint(arc, u + w / 2);
      u += w + gap;
      const letter = rn.letters[i];
      if (!letter) return;
      letter.position.set(at.x, at.y);
      letter.rotation = at.angle;
      letter.scale.set(k);
    });
    rn.laid = size;
  }

  /**
   * The outlines' dots, sized and spaced on screen for the zoom (closer and
   * smaller far out; sprites reused from one refresh to the next, only
   * where in view), and the names: as big as the map, but never smaller or
   * bigger on screen than REGION_NAME_PX, fading out as you zoom in close.
   */
  #drawRegions(scale, sq, view) {
    const f = 1 - clamp01((sq - REGION_NAME_FADE[0]) / (REGION_NAME_FADE[1] - REGION_NAME_FADE[0]));
    this.regionLabels.visible = f > 0;
    this.regionLabels.alpha = REGION_NAME_ALPHA * f;
    if (f > 0) {
      const least = REGION_NAME_PX[0] / scale;
      const most = (REGION_NAME_PX[1] * game.settings.get(MODULE, 'labelSize')) / scale;
      for (const rn of this.regionNames ?? []) {
        const px = Math.min(most, Math.max(least, rn.size));
        if (Math.abs(px - rn.laid) > px * 0.005) this.#layRegionName(rn, px);
      }
    }
    const z = clamp01((sq - REGION_DOT_ZOOM[0]) / (REGION_DOT_ZOOM[1] - REGION_DOT_ZOOM[0]));
    const step = (REGION_DOT_STEP[0] + (REGION_DOT_STEP[1] - REGION_DOT_STEP[0]) * z) / scale;
    const size = (REGION_DOT_PX[0] + (REGION_DOT_PX[1] - REGION_DOT_PX[0]) * z) / (REGION_DOT_TEX * scale);
    const pool = this.regionDots.children;
    let n = 0;
    const dot = (x, y) => {
      let s = pool[n];
      if (!s) {
        s = this.regionDots.addChild(new PIXI.Sprite(this.regionDotTexture));
        s.anchor.set(0.5);
        s.tint = REGION_DOT_COLOR;
      }
      s.position.set(x, y);
      s.scale.set(size);
      s.alpha = 1;
      n++;
    };
    for (const line of this.regionLines) {
      let walked = 0; // since the last dot
      for (let i = 1; i < line.length && n < REGION_DOT_MAX; i++) {
        const [ax, ay] = line[i - 1];
        const [bx, by] = line[i];
        const len = Math.hypot(bx - ax, by - ay);
        if (!len) continue;
        const seen = Math.max(ax, bx) >= view.x0 && Math.min(ax, bx) <= view.x1 && Math.max(ay, by) >= view.y0 && Math.min(ay, by) <= view.y1;
        if (seen) for (let t = walked > 0 ? step - walked : 0; t <= len && n < REGION_DOT_MAX; t += step) dot(ax + ((bx - ax) * t) / len, ay + ((by - ay) * t) / len);
        walked = (walked + len) % step;
      }
    }
    // Particles show hidden sprites too: the unused ones are made clear.
    for (let i = n; i < pool.length; i++) pool[i].alpha = 0;
    this.regionDots.alpha = REGION_DOT_ALPHA;
    this.regionDots.onChildrenChange(0);
  }

  /* -------------------------------------------- */
  /*  Sectors                                     */
  /* -------------------------------------------- */

  /** Sector borders and region outlines change with the systems: recomputed shortly after the last move. */
  #queueSectors() {
    clearTimeout(this.#sectorsQueued);
    this.#sectorsQueued = setTimeout(() => {
      if (this.destroyed) return;
      this.#buildRegions();
      this.#buildSectors();
      this.refresh();
    }, 400);
  }

  /** The borders and names of the sectors this user knows (the GM: all, dimmed where nobody knows them). */
  #buildSectors() {
    this.sectorLines.clear();
    this.sectorLinesDim.clear();
    const pool = labelPool(this.sectorLabels, 0.5, 0.5);
    this.sectorNames = [];
    if (!game.settings.get(MODULE, 'showSectors')) return pool.done();
    const data = cachedSectors(galaxySystems());
    const only = this.#knownOnMap('sectors');
    const gm = !only; // the GM's map: all, dimmed where nobody knows them
    const known = only ?? knownByAnyPlayer('sectors');
    const shown = (key) => !!key && (gm || !!known[key]);
    for (const g of [this.sectorLines, this.sectorLinesDim]) g.lineStyle({ width: 1, color: SECTOR_COLOR, alpha: 1, native: true });
    for (const b of data.borders) {
      if (!shown(b.a) && !shown(b.b)) continue;
      const g = !gm || known[b.a] || known[b.b] ? this.sectorLines : this.sectorLinesDim;
      const [x0, y0] = b.pts[0];
      const p0 = toCanvas(x0, y0);
      g.moveTo(p0.x, p0.y);
      for (let i = 1; i < b.pts.length; i++) {
        const p = toCanvas(b.pts[i][0], b.pts[i][1]);
        g.lineTo(p.x, p.y);
      }
    }
    for (const [key, sec] of Object.entries(data.sectors)) {
      if (!shown(key)) continue;
      const label = pool.take(sec.name);
      const p = toCanvas(sec.x, sec.y);
      label.position.set(p.x, p.y);
      label.visible = false;
      this.sectorNames.push({ label, key, dim: gm && !known[key], x: p.x, y: p.y, w: label.textWidth / FONT_SIZE, n: sec.n });
    }
    pool.done();
    // Big sectors first when names compete for room.
    this.sectorNames.sort((a, b) => b.n - a.n);
  }

  /* -------------------------------------------- */
  /*  Routes                                      */
  /* -------------------------------------------- */

  /** The routes this user knows (the GM: all, dimmed where nobody knows them), and the one being drawn. */
  #buildRoutes() {
    const pool = labelPool(this.routeLabels, 0.5, 1.1);
    this.#routeFading.clear();
    this.routeLines = [];
    if (!game.settings.get(MODULE, 'showRoutes')) {
      pool.done();
      return this.#strokeRoutes();
    }
    const all = galaxySystems();
    const only = this.#knownOnMap('routes');
    const gm = !only; // the GM's map: all, dimmed where nobody knows them
    const known = only ?? knownByAnyPlayer('routes');
    const every = ROUTE_LABEL_EVERY * pxPerSquare();
    for (const [id, r] of Object.entries(galaxyRoutes())) {
      if (!gm && !known[id]) continue;
      if (this.draft?.id === id) continue; // drawn as the draft
      const path = routePath(r.sys, all);
      if (path.length < 2) continue;
      const kind = routeKind(r);
      const line = { id, path, kind, major: kind === 'major', color: routeColor(r), dim: gm && !known[id], labels: [] };
      // Names along the line: a lane without a name of its own shows its name only on hover.
      if (!routeHasName(id, r)) {
        this.routeLines.push(line);
        continue;
      }
      const name = routeName(id, r);
      for (const spot of labelSpots(path, every, path.length > 2 ? SMOOTH_STEPS : 1)) {
        const label = pool.take(name);
        label.position.set(spot.x, spot.y);
        label.rotation = spot.angle;
        label.visible = false;
        label.on = false; // wanted on screen
        label.fade = 0;
        line.labels.push(label);
      }
      this.routeLines.push(line);
    }
    pool.done();
    this.#strokeRoutes();
  }

  /**
   * The route lines, each on a dark edge, the major routes over the lanes:
   * drawn once, the graphics keep their widths on screen at any zoom.
   */
  #strokeRoutes() {
    const g = this.routes.clear();
    const order = { lane: 0, other: 1, major: 2 };
    const lines = [...this.routeLines].sort((a, b) => order[a.kind] - order[b.kind]);
    for (const line of lines) {
      const casing = ROUTE_CASING.alpha[line.kind] * (line.dim ? 0.5 : 1);
      strokeOnScreen(g, line.path, ROUTE_WIDTH[line.kind] + ROUTE_CASING.extra, ROUTE_CASING.color, casing);
    }
    for (const line of lines) strokeOnScreen(g, line.path, ROUTE_WIDTH[line.kind], line.color, line.dim ? 0.3 : ROUTE_ALPHA[line.kind]);
  }

  /** Shows the route being drawn (null: none). `draft`: {id?, sys: [ids], color, name}. */
  setDraft(draft) {
    const changed = this.draft?.id !== draft?.id;
    this.draft = draft;
    if (changed) this.#buildRoutes();
    this.refresh();
  }

  /**
   * Route lines and names for the zoom: widths stay the same on screen, each
   * line on a dark edge, the major routes over the lanes. A name shows where
   * it covers no system or sector name already placed (`claimAll`), fading
   * in and out like them.
   */
  #drawRoutes(scale, sq, view, claimAll) {
    // The route being drawn changes as it is drawn: drawn on every refresh.
    const g = this.draftLine;
    if (this.draft?.sys?.length) {
      g.clear();
      const all = galaxySystems();
      const path = routePath(this.draft.sys, all);
      if (path.length >= 2) strokeOnScreen(g, path, ROUTE_WIDTH.major, this.draft.color ?? ROUTE_COLOR, 0.95);
      g.lineStyle({ width: 2 / scale, color: 0xffffff, alpha: 0.9 });
      for (const id of this.draft.sys) {
        const s = all[id];
        if (!s) continue;
        const p = toCanvas(s.x, s.y);
        g.drawCircle(p.x, p.y, 7 / scale);
      }
    } else if (g.geometry.graphicsData.length) g.clear();
    const show = sq >= ROUTE_LABEL_ZOOM;
    const k = (game.settings.get(MODULE, 'labelSize') * 0.8) / (FONT_SIZE * scale);
    for (const line of this.routeLines) {
      line.labels.forEach((label, i) => {
        label.scale.set(k);
        label.peak = line.dim ? 0.35 : 0.75;
        const on =
          show &&
          label.x >= view.x0 && label.x <= view.x1 && label.y >= view.y0 && label.y <= view.y1 &&
          claimAll(`r:${line.id}:${i}`, routeLabelBoxes(label, label.textWidth * k, FONT_SIZE * k));
        if (on !== label.on) {
          label.on = on;
          this.#routeFading.add(label);
        }
        label.visible = label.fade > 0;
        label.alpha = label.peak * label.fade;
      });
    }
  }

  /* -------------------------------------------- */
  /*  Markers                                     */
  /* -------------------------------------------- */

  /** The markers this user sees: an icon on a dark disc, tinted by kind. */
  #buildMarkers() {
    for (const me of this.markerEntries.values()) me.c.destroy({ children: true });
    this.markerEntries.clear();
    this.#card.dataset.id = '';
    const all = galaxySystems();
    const slots = new Map(); // system -> markers on it so far
    const party = playersMap() ? knownByAnyPlayer('markers') : null; // the players' map: those shown to some player
    for (const [id, m] of Object.entries(galaxyMarkers())) {
      if (party ? !(m.all || party[id]) : !canSee(viewer(), id, m)) continue;
      const place = markerPlace(m, all);
      if (!place) continue;
      const c = this.markerLayer.addChild(new PIXI.Container());
      const disc = c.addChild(new PIXI.Sprite(this.markerTexture));
      disc.anchor.set(0.5);
      disc.tint = markerTint(m);
      const icon = c.addChild(new PIXI.Sprite(PIXI.Texture.EMPTY));
      icon.anchor.set(0.5);
      icon.tint = markerTint(m);
      loadTexture(markerIcon(m)).then((tex) => {
        if (!tex || icon.destroyed) return;
        icon.texture = tex;
        icon.scale.set((MARKER_TEX * 0.6) / Math.max(tex.width, tex.height, 1));
      });
      const p = toCanvas(place.x, place.y);
      const slot = m.sys ? (slots.get(m.sys) ?? 0) : 0;
      if (m.sys) slots.set(m.sys, slot + 1);
      this.markerEntries.set(id, { id, m, c, px: p.x, py: p.y, sys: m.sys ?? null, slot, r: 0 });
    }
  }

  /** Markers keep their size on screen; on a system, they line up above left of its dot. */
  #placeMarkers(scale, grow) {
    const size = (MARKER_PX * Math.min(1.3, Math.max(0.8, grow))) / scale;
    for (const me of this.markerEntries.values()) {
      me.c.scale.set(size / MARKER_TEX);
      me.r = size / 2;
      if (me.sys) {
        const e = this.entries.get(me.sys);
        const x = e?.dot.x ?? me.px;
        const y = e?.dot.y ?? me.py;
        const edge = e ? (e.r * TEX_EDGE) / TEX_CORE : 0;
        me.c.position.set(x - edge - size * 0.4 - me.slot * size * 1.05, y - edge - size * 0.4);
      } else me.c.position.set(me.px, me.py);
    }
  }

  /** Moves a marker's drawing during a drag (canvas pixels); data unchanged. */
  dragMarker(id, px, py) {
    this.markerEntries.get(id)?.c.position.set(px, py);
  }

  /** The id of the marker under canvas point (px, py), or null. */
  markerAt(px, py) {
    let best = null;
    let bestD = Infinity;
    for (const me of this.markerEntries.values()) {
      const d = Math.hypot(me.c.x - px, me.c.y - py);
      if (d <= me.r * 1.15 && d < bestD) [best, bestD] = [me.id, d];
    }
    return best;
  }

  /** Places an entry at grid coordinates (x, y). */
  #place(entry, x, y) {
    const p = toCanvas(x, y);
    entry.px = p.x;
    entry.py = p.y;
    entry.gx = x;
    entry.gy = y;
    entry.dot.position.set(p.x, p.y);
    this.#dotsChanged();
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
    this.#dotsChanged();
    entry.glow?.position.set(px, py);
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
    // Zoomed out, the systems that matter stand out: bigger, glowing; the others small and faint.
    const near = clamp01((sq - DOT_ZOOM[0]) / (DOT_ZOOM[1] - DOT_ZOOM[0]));
    const glowAlpha = GLOW_ALPHA[0] + (GLOW_ALPHA[1] - GLOW_ALPHA[0]) * near;
    const view = viewRect(80 / scale);
    // Dots change size and strength with the zoom only (or when weighed).
    const zoomed = scale !== this.#dotScale;
    for (const e of this.entries.values()) {
      const w = e.weight;
      const far = DOT_FAR[0] + (DOT_FAR[1] - DOT_FAR[0]) * w;
      const close = DOT_NEAR[0] + (DOT_NEAR[1] - DOT_NEAR[0]) * w;
      const k = far + (close - far) * near;
      e.r = (DOT_PX * grow * k) / scale; // core radius, canvas pixels
      if (zoomed) {
        e.dot.scale.set((DOT_PX * grow * k) / (TEX_CORE * scale));
        e.dot.alpha = e.dim * (w > 0 ? 1 : FAINT_ALPHA + (1 - FAINT_ALPHA) * near);
      }
      if (!e.glow) continue;
      // Glows out of view are neither drawn nor moved along by PIXI.
      const seen = e.dot.x >= view.x0 && e.dot.x <= view.x1 && e.dot.y >= view.y0 && e.dot.y <= view.y1;
      e.glow.visible = seen;
      if (!seen) continue;
      e.glow.position.copyFrom(e.dot.position);
      e.glow.scale.set((e.r * GLOW_SIZE) / GLOW_TEX);
      e.glow.alpha = e.dim * glowAlpha * w;
    }
    if (zoomed) {
      this.#dotScale = scale;
      this.#dotsChanged();
    }
    const labelPx = game.settings.get(MODULE, 'labelSize');
    const maxTier = TIER_ZOOM.reduce((tier, z, i) => (sq >= z ? i : tier), -1);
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
    // Several boxes at once (a slanted route name), or none of them.
    const claimAll = (owner, boxes) => {
      const keys = [];
      for (const [x0, y0, x1, y1] of boxes) {
        for (let cx = Math.floor(x0 / cell); cx <= Math.floor(x1 / cell); cx++) {
          for (let cy = Math.floor(y0 / cell); cy <= Math.floor(y1 / cell); cy++) {
            const key = cx * 65536 + cy;
            const held = taken.get(key);
            if (held !== undefined && held !== owner) return false;
            keys.push(key);
          }
        }
      }
      for (const key of keys) taken.set(key, owner);
      return true;
    };
    // Markers, then the dots (zoomed in closest): labels go around them.
    // Farther out, the names of important systems matter more than the dots.
    this.#placeMarkers(scale, grow);
    for (const me of this.markerEntries.values()) claim(`m:${me.id}`, me.c.x - me.r, me.c.y - me.r, me.c.x + me.r, me.c.y + me.r);
    if (maxTier === TIER_ZOOM.length - 1) {
      for (const e of this.entries.values()) if (inView(e)) claim(e.id, e.dot.x - e.r, e.dot.y - e.r, e.dot.x + e.r, e.dot.y + e.r);
    }
    const sizePx = labelPx * labelGrowth(sq);
    const layout = (e, wanted) => {
      if (!wanted) return this.#fadeOut(e);
      if (!e.label) {
        e.label = this.#takeLabel(e.sys.n);
        e.label.children[1].tint = labelTint(e.weight);
        e.label.visible = false;
        e.w = e.label.textWidth / FONT_SIZE; // width per pixel of height
        this.labelCount++;
      }
      const px = sizePx * (1 + LABEL_WEIGHT * e.weight);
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
      e.base = (sizePx * (1 + LABEL_WEIGHT * e.weight)) / (FONT_SIZE * scale);
      this.#placeLabel(e);
      this.#styleLabel(e);
    }

    // Sector borders fade in as you zoom; their names fill the room left.
    const f = clamp01((sq - SECTOR_ZOOM[0]) / (SECTOR_ZOOM[1] - SECTOR_ZOOM[0]));
    this.sectorLines.alpha = 0.45 * f;
    this.sectorLinesDim.alpha = 0.2 * f;
    this.sectorLines.visible = this.sectorLinesDim.visible = f > 0;
    const showSectorNames = sq >= SECTOR_LABEL_ZOOM;
    const sectorPx = labelPx * 0.95 * labelGrowth(sq);
    const sk = sectorPx / (FONT_SIZE * scale);
    for (const s of this.sectorNames) {
      const h = sectorPx / scale;
      const w = s.w * h;
      const on = showSectorNames && s.x >= view.x0 && s.x <= view.x1 && s.y >= view.y0 && s.y <= view.y1 && claim(`s:${s.key}`, s.x - w / 2, s.y - h / 2, s.x + w / 2, s.y + h / 2);
      s.label.visible = on;
      if (!on) continue;
      s.label.scale.set(sk);
      s.label.alpha = s.dim ? 0.3 : 0.5;
    }

    this.#drawRegions(scale, sq, view);
    this.#drawRoutes(scale, sq, view, claimAll);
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

  /** Takes an entry's label away at once (one is given again when shown). */
  #dropLabel(e) {
    this.#fading.delete(e);
    if (!e.label) return;
    this.#freeLabel(e.label);
    e.label = null;
    e.side = null;
    e.shown = false;
    e.fade = 0;
    this.labelCount--;
  }

  /** A label fully gone: hidden, or handed back when too many are kept. */
  #hideLabel(e) {
    if (!e.label) return;
    e.side = null;
    e.fade = 0;
    if (this.labelCount > MAX_LABELS) {
      this.#freeLabel(e.label);
      e.label = null;
      this.labelCount--;
    } else e.label.visible = false;
  }

  /**
   * Keeps a label no system holds for the next one that needs one: freeing
   * it would cost more (PIXI goes through every label's listeners on the
   * font for each one freed).
   */
  #freeLabel(label) {
    label.visible = false;
    if (label.fontVersion === fontVersion) this.freeLabels.push(label);
    else label.destroy({ children: true });
  }

  /** A system label reading `text`: a free one renamed, else a new one. */
  #takeLabel(text) {
    let label;
    while ((label = this.freeLabels.pop())) {
      if (label.fontVersion === fontVersion && !label.destroyed) break;
      if (!label.destroyed) label.destroy({ children: true });
    }
    if (!label) return this.labels.addChild(makeLabel(text, 0, 0.5));
    for (const part of label.children) {
      part.text = text;
      part.anchor.set(0, 0.5);
    }
    label.textWidth = label.children[1].textWidth;
    label.labelText = text;
    label.alpha = 1;
    label.scale.set(1);
    return label;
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
    if (this.destroyed) return;
    const step = ms / FADE_MS;
    for (const label of this.#routeFading) {
      if (label.destroyed) {
        this.#routeFading.delete(label);
        continue;
      }
      label.fade = label.on ? Math.min(1, label.fade + step) : Math.max(0, label.fade - step);
      label.visible = label.fade > 0;
      label.alpha = label.peak * label.fade;
      if (label.fade === (label.on ? 1 : 0)) this.#routeFading.delete(label);
    }
    if (!this.#fading.size) return;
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

  /** From the dot's center to its label: past the dark border (and the ring, see makeGlowTexture), plus a gap. */
  #labelOffset(entry) {
    return (entry.r * (entry.glow ? 2.2 : TEX_EDGE / TEX_CORE)) + 3 / canvas.stage.scale.x;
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
    const pool = labelPool(this.gridLabels, 0.5, 0.5);
    const add = (text, x, y) => {
      const p = toCanvas(x, y);
      const label = pool.take(text);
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
    pool.done();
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
    const markerId = this.markerAt(p.x, p.y);
    if (markerId) return this.#showMarkerCard(this.markerEntries.get(markerId), event);
    const id = this.hitTest(p.x, p.y);
    if (!id) {
      const line = this.#routeAt(p.x, p.y);
      if (line) return this.#showRouteCard(line, event);
    }
    this.#showCard(id ? this.entries.get(id) : null, event);
  }

  /** The route line drawn nearest canvas point (x, y), within reach on screen; null if none. */
  #routeAt(x, y) {
    const reach = HIT_PX / canvas.stage.scale.x;
    let best = null;
    let bestD = reach;
    for (const line of this.routeLines) {
      const p = line.path;
      for (let i = 1; i < p.length; i++) {
        const [ax, ay] = p[i - 1];
        const [bx, by] = p[i];
        if (Math.max(ax, bx) < x - bestD || Math.min(ax, bx) > x + bestD || Math.max(ay, by) < y - bestD || Math.min(ay, by) > y + bestD) continue;
        const dx = bx - ax;
        const dy = by - ay;
        const k = dx || dy ? Math.min(Math.max(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy), 0), 1) : 0;
        const d = Math.hypot(x - (ax + k * dx), y - (ay + k * dy));
        if (d < bestD) [bestD, best] = [d, line];
      }
    }
    return best;
  }

  /** The hover card of a route: name, kind, its ends as this user knows them; for the GM, who knows it. */
  #showRouteCard(line, event) {
    const card = this.#card;
    const key = `r:${line.id}`;
    if (card.dataset.id !== key) {
      card.dataset.id = key;
      const r = galaxyRoutes()[line.id];
      const all = galaxySystems();
      const gm = gmView();
      // Its ends: the first and last systems shown on this map along it.
      const canSee = (s) => this.entries.has(s);
      const seen = (r?.sys ?? []).filter((s) => all[s] && canSee(s));
      const kind = t({ major: 'Routes.Major', lane: 'Routes.Lane', other: 'Routes.Route' }[routeKind(r)]);
      const lines = [`<strong>${esc(routeName(line.id, r ?? {}, canSee))}</strong>`, `<span>${esc(kind)} · ${esc(fmt('Routes.Systems', { n: r?.sys?.length ?? 0 }))}</span>`];
      // (A lane without a name of its own is already named after these ends.)
      if (seen.length >= 2 && routeHasName(line.id, r)) lines.push(`<span>${esc(fmt('Routes.FromTo', { from: all[seen[0]].n, to: all[seen.at(-1)].n }))}</span>`);
      if (gm) {
        const who = players().filter((u) => knownSet(u, 'routes')[line.id]).map((u) => u.name);
        lines.push(`<em>${esc(who.length ? who.join(', ') : t('Routes.KnownByNone'))}</em>`);
      }
      card.innerHTML = lines.join('');
    }
    card.hidden = false;
    card.style.left = `${(event?.clientX ?? 0) + 16}px`;
    card.style.top = `${(event?.clientY ?? 0) + 12}px`;
  }

  /** The hover card of a marker: name, kind, text; whether it opens a journal; for the GM, who sees it. */
  #showMarkerCard(me, event) {
    const card = this.#card;
    const key = `m:${me.id}`;
    if (card.dataset.id !== key) {
      card.dataset.id = key;
      const m = me.m;
      const kind = MARKER_KINDS[m.k] ? t(`Markers.Kinds.${m.k}`) : '';
      const lines = [`<strong>${esc(m.n)}</strong>`, `<span>${esc(kind)}${m.sys ? ` · ${esc(galaxySystems()[m.sys]?.n ?? '')}` : ''}</span>`];
      if (m.d) lines.push(`<span class="text">${esc(m.d.length > 300 ? `${m.d.slice(0, 300)}…` : m.d).replace(/\n/g, '<br>')}</span>`);
      if (m.j) lines.push(`<em>${esc(t('Markers.ClickToOpen'))}</em>`);
      if (gmView()) {
        const who = m.all ? t('Markers.AllPlayers') : players().filter((u) => knownSet(u, 'markers')[me.id]).map((u) => u.name).join(', ');
        lines.push(`<em>${esc(who || t('Markers.SeenByNobody'))}</em>`);
      }
      card.innerHTML = lines.join('');
    }
    card.hidden = false;
    card.style.left = `${(event?.clientX ?? 0) + 16}px`;
    card.style.top = `${(event?.clientY ?? 0) + 12}px`;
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
      if (gmView()) {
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
let fontVersion = 0; // counts the label fonts' rebuilds: labels made before can't be reused
/** Letters always in the fonts: ASCII, French and other Latin-1 letters, typographic marks. */
const BASE_CHARS = (() => {
  const chars = [];
  for (let c = 32; c < 127; c++) chars.push(String.fromCharCode(c));
  for (let c = 0xc0; c <= 0xff; c++) chars.push(String.fromCharCode(c));
  return [...chars, 'Œ', 'œ', '’', '«', '»', '–', '—', '…'];
})();

/**
 * Builds the label fonts with every character the names use (systems,
 * sectors, and `extra`). Returns true when they were rebuilt: labels drawn
 * with the old ones must be made again. A bitmap font's outline is part of
 * each letter and letters are spaced without it, so each letter's outline
 * would cover the one before. Hence two fonts with the same metrics: the
 * outline alone (drawn first) and the letters with a transparent outline of
 * the same thickness (drawn on top).
 */
function ensureFont(all, extra = []) {
  const chars = new Set(BASE_CHARS);
  for (const s of Object.values(all)) {
    for (const ch of s.n ?? '') chars.add(ch);
    for (const ch of s.s ?? '') chars.add(ch);
  }
  for (const name of extra) for (const ch of name ?? '') chars.add(ch);
  const list = [...chars].sort().join('');
  if (list === fontChars && PIXI.BitmapFont.available[FONT] && PIXI.BitmapFont.available[FONT_HALO]) return false;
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
  fontVersion++;
  return true;
}

/** A label: its outline underneath, its letters on top (see ensureFont). */
function makeLabel(text, anchorX, anchorY) {
  const label = new PIXI.Container();
  for (const fontName of [FONT_HALO, FONT]) {
    const part = label.addChild(new PIXI.BitmapText(text, { fontName, fontSize: FONT_SIZE }));
    part.anchor.set(anchorX, anchorY);
  }
  label.textWidth = label.children[1].textWidth;
  label.labelText = text;
  label.fontVersion = fontVersion;
  return label;
}

/**
 * A container for thousands of sprites of one texture (dots): drawn in one
 * go, its sprites' position, size, tint and alpha sent to the GPU only after
 * `onChildrenChange(0)` (call it when they change). It shows every sprite,
 * hidden or not: hide one with alpha 0.
 */
function particles() {
  return new PIXI.ParticleContainer(8192, { vertices: false, position: false, rotation: false, uvs: false, tint: false }, 16384, true);
}

/** Strokes `path` ([[x, y]]) on `g`, `width` screen pixels wide whatever the zoom. */
function strokeOnScreen(g, path, width, color, alpha) {
  g.lineStyle({ width, color, alpha, cap: PIXI.LINE_CAP.ROUND, join: PIXI.LINE_JOIN.ROUND, scaleMode: PIXI.smooth.LINE_SCALE_MODE.NONE });
  g.moveTo(path[0][0], path[0][1]);
  for (let i = 1; i < path.length; i++) g.lineTo(path[i][0], path[i][1]);
}

/** Can `label` show `text` as it is (same text, fonts not rebuilt since)? */
const labelReusable = (label, text) => label.labelText === text && label.fontVersion === fontVersion;

/**
 * Takes the labels out of `container` to put them back where a name is the
 * same: making and freeing labels is what takes time when a layer is built
 * again. take(text) gives a label (kept or new) back in the container; done()
 * frees the ones not taken.
 */
function labelPool(container, anchorX, anchorY) {
  const spare = new Map(); // text -> [label]
  for (const label of container.removeChildren()) {
    if (label.fontVersion !== fontVersion || label.anchorX !== anchorX || label.anchorY !== anchorY) {
      label.destroy({ children: true });
      continue;
    }
    if (!spare.has(label.labelText)) spare.set(label.labelText, []);
    spare.get(label.labelText).push(label);
  }
  return {
    take(text) {
      const label = spare.get(text)?.pop() ?? Object.assign(makeLabel(text, anchorX, anchorY), { anchorX, anchorY });
      label.rotation = 0;
      label.alpha = 1;
      label.scale.set(1);
      label.visible = true;
      return container.addChild(label);
    },
    done() {
      for (const list of spare.values()) for (const label of list) label.destroy({ children: true });
    },
  };
}

/**
 * Where a slanted route name (anchored above its line, `w` × `h` canvas
 * pixels) lies: [x0, y0, x1, y1] boxes along it, a little inside the letters.
 */
function routeLabelBoxes(label, w, h) {
  const cos = Math.cos(label.rotation);
  const sin = Math.sin(label.rotation);
  const r = h * 0.4;
  const n = Math.max(1, Math.round(w / h));
  const ly = -0.6 * h; // the text's middle, above the line
  const boxes = [];
  for (let i = 0; i < n; i++) {
    const lx = -w / 2 + (w * (i + 0.5)) / n;
    const x = label.x + lx * cos - ly * sin;
    const y = label.y + lx * sin + ly * cos;
    boxes.push([x - r, y - r, x + r, y + r]);
  }
  return boxes;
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

/** A marker's backdrop: a dark disc inside a white ring (tinted by kind). */
function makeMarkerTexture() {
  const r = MARKER_TEX / 2;
  const g = new PIXI.Graphics();
  g.beginFill(0xffffff, 1).drawCircle(0, 0, r).endFill();
  g.beginFill(0x05070d, 0.92).drawCircle(0, 0, r - 4).endFill();
  const texture = canvas.app.renderer.generateTexture(g, { resolution: 1 });
  g.destroy();
  return texture;
}

/** A route's smooth line through its systems, in canvas pixels ([[x, y]]). */
function routePath(ids, all) {
  const pts = (ids ?? []).map((id) => all[id]).filter(Boolean).map((s) => [s.x, s.y]);
  return smoothPath(pts).map(([x, y]) => {
    const p = toCanvas(x, y);
    return [p.x, p.y];
  });
}

let sectorCache = { key: null, data: null };

/** Sector borders, computed again only when a system moved or changed sector. */
function cachedSectors(all) {
  let h = 0;
  let n = 0;
  for (const s of Object.values(all)) {
    n++;
    h = (Math.imul(h, 31) + Math.round(s.x * 1000) * 7 + Math.round(s.y * 1000)) | 0;
    for (let i = 0; i < (s.s?.length ?? 0); i++) h = (Math.imul(h, 31) + s.s.charCodeAt(i)) | 0;
  }
  const key = `${n}:${h}`;
  if (sectorCache.key !== key) sectorCache = { key, data: sectorBorders(all) };
  return sectorCache.data;
}

let regionCache = { key: null, data: null };

/** Region outlines, computed again only when a system moved or changed region (or the names changed). */
function cachedRegions(all, perEm) {
  let h = 0;
  let n = 0;
  for (const s of Object.values(all)) {
    n++;
    h = (Math.imul(h, 31) + Math.round(s.x * 1000) * 7 + Math.round(s.y * 1000)) | 0;
    for (let i = 0; i < (s.r?.length ?? 0); i++) h = (Math.imul(h, 31) + s.r.charCodeAt(i)) | 0;
  }
  const key = `${n}:${h}:${JSON.stringify(perEm)}`;
  if (regionCache.key !== key) regionCache = { key, data: regionOutlines(all, { perEm }) };
  return regionCache.data;
}

/** A region's name on the map: its short form when it has one (the Outer Rim). */
function regionLabel(r) {
  const short = `SWFFG_GALAXY.RegionLabels.${r}`;
  return game.i18n.has(short) ? game.i18n.localize(short) : game.i18n.localize(`SWFFG_GALAXY.Regions.${r}`);
}

let regionFontKey = null;

/**
 * Builds the region names' fonts, letters and dark edge apart as for the
 * labels (see ensureFont), in Bruno Ace: a font shipped with Foundry itself
 * (SIL Open Font License), so the module bundles none. Until Foundry has
 * loaded it the label font stands in, and `onReady` runs once it has.
 */
function ensureRegionFont(texts, onReady) {
  const chars = new Set('ABCDEFGHIJKLMNOPQRSTUVWXYZ');
  for (const text of texts) for (const ch of text) if (ch !== ' ') chars.add(ch);
  const css = `${REGION_FONT_SIZE}px "${REGION_FAMILY}"`;
  const ready = document.fonts.check(css);
  const family = ready ? REGION_FAMILY : (CONFIG.canvasTextStyle?.fontFamily ?? 'Signika');
  const key = `${family}:${[...chars].sort().join('')}`;
  if (key === regionFontKey && PIXI.BitmapFont.available[REGION_FONT] && PIXI.BitmapFont.available[REGION_FONT_HALO]) return;
  regionFontKey = key;
  const base = {
    fontFamily: family,
    fontSize: REGION_FONT_SIZE,
    fontWeight: 'normal',
    strokeThickness: REGION_HALO,
    lineJoin: 'round',
  };
  const fonts = [
    [REGION_FONT_HALO, { ...base, fill: 0x020308, stroke: 0x020308 }],
    [REGION_FONT, { ...base, fill: 0xffffff, stroke: 'rgba(0,0,0,0)' }],
  ];
  for (const [name, style] of fonts) {
    if (PIXI.BitmapFont.available[name]) PIXI.BitmapFont.uninstall(name);
    PIXI.BitmapFont.from(name, style, { chars: [...chars], resolution: 2, padding: 8 });
  }
  if (!ready)
    document.fonts
      .load(css)
      .then((faces) => faces.length && onReady?.())
      .catch(() => {});
}

/** A region name's letter, centred: its dark edge underneath, the letter on top. */
function makeRegionLetter(ch) {
  const letter = new PIXI.Container();
  for (const fontName of [REGION_FONT_HALO, REGION_FONT]) {
    const part = letter.addChild(new PIXI.BitmapText(ch, { fontName, fontSize: REGION_FONT_SIZE }));
    part.anchor.set(0.5, 0.5);
  }
  return letter;
}

/**
 * Each letter's advance in the region font, per unit of font size (a space:
 * a third). Not a lone letter's text width: that counts its edge's room.
 */
function regionGlyphWidths(text) {
  const font = PIXI.BitmapFont.available[REGION_FONT];
  const size = font?.size || REGION_FONT_SIZE;
  return [...text].map((ch) => (ch === ' ' ? 1 / 3 : (font?.chars[ch.codePointAt(0)]?.xAdvance ?? size * 0.6) / size));
}

/**
 * How much a system stands out on the map, from 0 to 1: the most of its fame
 * (famousRank), its population (populationOf, known once generated) and the
 * best route through it (`kind`, see routeKind). The GM's "important" mark
 * raises it to that of the most famous; "not important" leaves only the route.
 */
function systemWeight(id, sys, kind) {
  const route = ROUTE_WEIGHT[kind] ?? 0;
  if (sys.imp === 0) return route;
  const rank = famousRank(id);
  const fame = FAME_WEIGHT.find(([below]) => rank < below)?.[1] ?? 0;
  const pop = POP_WEIGHT[Math.min(12, populationOf(id) ?? 0)] ?? 0;
  return Math.max(fame, pop, route, sys.imp === 1 ? FAME_WEIGHT[1][1] : 0);
}

/** A system label's letters' tint for its weight. */
const labelTint = (w) => (w >= WHITE_FROM ? LABEL_TINT[2] : w > 0 ? LABEL_TINT[1] : LABEL_TINT[0]);

/**
 * The mark of a system that stands out most: a thin ring around its dot, as
 * maps ring their capitals (it shows on the bright core too), in a soft halo
 * fading to nothing; white, tinted. Drawn GLOW_SIZE dot radii wide.
 */
function makeGlowTexture() {
  const size = GLOW_TEX * 2;
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const ctx = c.getContext('2d');
  const g = ctx.createRadialGradient(GLOW_TEX, GLOW_TEX, 0, GLOW_TEX, GLOW_TEX, GLOW_TEX);
  g.addColorStop(0, 'rgba(255,255,255,1)');
  g.addColorStop(0.3, 'rgba(255,255,255,0.55)');
  g.addColorStop(0.65, 'rgba(255,255,255,0.16)');
  g.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, size, size);
  // The ring, just outside the dot's dark border (1.5 dot radii).
  ctx.strokeStyle = 'rgba(255,255,255,1)';
  ctx.lineWidth = (GLOW_TEX / GLOW_SIZE) * 0.32;
  ctx.beginPath();
  ctx.arc(GLOW_TEX, GLOW_TEX, (GLOW_TEX / GLOW_SIZE) * 1.95, 0, Math.PI * 2);
  ctx.stroke();
  return PIXI.Texture.from(c);
}

/** A plain white dot, for the regions' outlines (tinted). */
function makeRegionDotTexture() {
  const g = new PIXI.Graphics();
  g.beginFill(0xffffff, 1).drawCircle(0, 0, REGION_DOT_TEX).endFill();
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
