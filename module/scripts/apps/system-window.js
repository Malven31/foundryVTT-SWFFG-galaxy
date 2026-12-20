// The system window: a galaxy system's picture with clickable bodies, what
// this user knows of them, and the game data. One window per system.
//
// Players see what their level allows (docs/DESIGN.md, "Knowledge"):
//   located  - the system's place only;
//   charted  - the picture and the bodies, names hidden but the main world's
//              and its famous moons' (Nar Shaddaa);
//   detailed - names, game data and the system's lore (its page's text).
// The GM sees everything, and whether the system is frozen yet; with "View
// as" (galaxy/view-as.js), exactly what one player sees. Known bodies (the
// main world, famous moons, those a player's ship orbited) glow, to stand out
// of the picture.
//
// The picture comes in stages (galaxy/systems.js, pictureOf): small blurry
// versions first, swapped in place, then the full one. It sits in a view of
// its own proportions (the side panel scrolls beside it, never stretches it),
// fitted and centered whenever the window opens; the wheel zooms toward the
// cursor, a drag pans, a double-click (or the corner button) fits it again.
// Clicking the selected body again, or empty space, deselects it: the side
// panel keeps the system's data alone. A picture that fails to load is drawn
// again on the fly.
//
// Ships in the system (galaxy/ships.js) show in the picture: at the arrival
// point (top right) or beside the body they orbit. The GM drags one next to
// a body to put it in orbit (also while viewing as a player); its crew then
// learns the body's name.
//
// The GM's tools: who knows the system (levels to change), "Edit" (the
// generator editor on its saved settings; saving draws the picture again),
// "Data" (game data and GM notes, never shown to players), "Lore" (the page's
// text), "Create scene" (a Foundry scene for an encounter).

import { LEVEL_KEYS, LEVELS, MODULE } from '../constants.js';
import { engine, openEditor } from '../editor-window.js';
import { bodiesKnown, knows, levelOf, players, setLevel } from '../galaxy/knowledge.js';
import { MARKER_KINDS, markerIcon, markers, markersOn, openMarkerLink } from '../galaxy/markers.js';
import { routeName, routesThrough } from '../galaxy/routes.js';
import { galaxyScene, isGalaxyScene } from '../galaxy/scene.js';
import { orbitText, putInOrbit, shipOrbit, shipsIn, shipSystem } from '../galaxy/ships.js';
import { CHANGED_HOOK, systems } from '../galaxy/store.js';
import { bodyLabel, createSystemScene, ensureFrozen, pictureOf, QUIET, saveEditedConfig, saveSystemData, systemDefinition } from '../galaxy/systems.js';
import { gmView, VIEW_HOOK, viewAs, viewer } from '../galaxy/view-as.js';
import { openMarkerDialog } from './marker-dialog.js';
import { openRevealDialog } from './reveal-dialog.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const has = (key) => game.i18n.has(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const pct = (v, total) => `${((v / total) * 100).toFixed(3)}%`;

const ORBIT_REACH = 160; // a ship dropped this close to a body's edge orbits it (picture units)
const FINAL = Infinity; // the stage of the full picture
const MAX_ZOOM = 5; // times the fitted size
const DRAG_PX = 4; // a press that moves farther pans instead of clicking

const windows = new Map();

/** How far a world is destroyed, in order (rust/src/ruin.rs). */
const RUINS = ['intact', 'scarred', 'shattered', 'fragments', 'field', 'spread'];
/** Stages where the world is gone (Ruin::is_destroyed). */
const DESTROYED = new Set(RUINS.slice(2));
/** Bodies without a surface, never destroyed in stages (PlanetKind::has_surface). */
const UNBREAKABLE = new Set(['comet', 'station', 'shipyard', 'wreck']);

/** A destruction stage's name; spread out, a planet becomes a belt and a moon a ring. */
function ruinLabel(stage, moon) {
  return t(`Ruins.${stage === 'spread' ? (moon ? 'spread_ring' : 'spread_belt') : stage}`);
}

/** Opens (or brings forward) the window of system `id`. */
export function openSystemWindow(id) {
  if (!systems()[id]) return null;
  let win = windows.get(id);
  if (!win) {
    win = new SystemWindow(id);
    windows.set(id, win);
  }
  // Opened again: the system is read and drawn afresh, fitted in the view.
  win.reset();
  win.resetView();
  if (win.rendered) {
    if (win.minimized) win.maximize();
    win.bringToFront();
    win.render();
  } else win.render({ force: true });
  return win;
}

class SystemWindow extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    classes: ['swffg-galaxy-system'],
    window: { icon: 'fas fa-sun', resizable: true },
    position: { width: 1160, height: 'auto' },
    actions: {
      body: SystemWindow.#onBody,
      reveal: SystemWindow.#onReveal,
      marker: SystemWindow.#onMarker,
      addMarker: SystemWindow.#onAddMarker,
      edit: SystemWindow.#onEdit,
      data: SystemWindow.#onData,
      lore: SystemWindow.#onLore,
      scene: SystemWindow.#onScene,
      fit: SystemWindow.#onFit,
    },
  };

  #hooks = [];
  #shownShips = new Set(); // ids of the tokens drawn in the picture
  #view = { z: 1, cx: 0.5, cy: 0.5 }; // zoom (1: fitted) and the picture point at the view's center (fractions)
  #resize = null; // ResizeObserver: the picture is fitted again when the window changes size
  #swallowClick = false; // the click that ends a pan selects nothing
  #retried = false; // the picture was drawn again after failing to load

  constructor(id) {
    super({ id: `swffg-galaxy-system-${id}` });
    this.systemId = id;
    this.def = null; // {id, config, data, page, img}
    this.layout = null; // the generator's scene: positions in units
    this.picture = null; // what the picture shows: a preview, then the full picture
    this.pictureStage = -1; // its stage: 0, 1, 2 for the previews, FINAL
    this.pictureFailed = false;
    this.lore = ''; // the page's text, enriched
    this.selected = null; // "i" (body) or "i.j" (moon)
    this.level = LEVELS.UNKNOWN;
  }

  get title() {
    return systems()[this.systemId]?.n ?? t('Window.Title');
  }

  /** Drops what was loaded, so the next render reads the system again. */
  reset() {
    this.def = null;
    this.layout = null;
    this.picture = null;
    this.pictureStage = -1;
    this.pictureFailed = false;
    this.#retried = false;
  }

  /** The whole picture, centered in the view. */
  resetView() {
    this.#view = { z: 1, cx: 0.5, cy: 0.5 };
    this.#applyView();
  }

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    const mine = (page) => page.flags?.[MODULE]?.system === this.systemId;
    const reload = () => {
      this.reset();
      this.render();
    };
    // A change of this system's knowledge, for the GM's "Known by" panel.
    const touches = (f) => !!f.known && (this.systemId in f.known || `-=${this.systemId}` in f.known);
    this.#hooks = [
      ['createJournalEntryPage', Hooks.on('createJournalEntryPage', (page) => mine(page) && reload())],
      // The first step of a replacement (QUIET) is followed by the second.
      ['updateJournalEntryPage', Hooks.on('updateJournalEntryPage', (page, _change, opts) => mine(page) && !opts?.[QUIET] && reload())],
      ['deleteJournalEntryPage', Hooks.on('deleteJournalEntryPage', (page) => mine(page) && reload())],
      [
        CHANGED_HOOK,
        Hooks.on(CHANGED_HOOK, (change) => {
          if (!change) return;
          if (change.systems === null || change.systems?.[this.systemId] || 'routes' in change || 'markers' in change) this.render();
        }),
      ],
      [
        'updateUser',
        Hooks.on('updateUser', (user, change) => {
          const f = change.flags?.[MODULE];
          if (!f) return;
          if (user.id === viewer().id) {
            if (f.known || f.bodies || f.routes || f.markers) this.render();
          } else if (gmView() && touches(f)) this.render();
        }),
      ],
      [VIEW_HOOK, Hooks.on(VIEW_HOOK, () => this.render())],
      // Ships coming, going and moving in this system.
      ...['createToken', 'updateToken', 'deleteToken'].map((hook) => [
        hook,
        Hooks.on(hook, (token) => {
          if (!isGalaxyScene(token.parent)) return;
          if (shipSystem(token) === this.systemId || this.#shownShips.has(token.id)) this.render();
        }),
      ]),
    ];
    // The GM's "Known by" panel (redrawn when a body is selected): one listener for all renders.
    this.element.addEventListener('change', (event) => {
      if (event.target.matches?.('select[data-ruin]')) return this.#setRuin(event.target.value);
      const select = event.target.closest?.('select[data-user-level]');
      const user = select && gmView() ? game.users.get(select.dataset.userLevel) : null;
      if (user) setLevel([user], [this.systemId], Number(select.value));
    });
    // Pan and zoom of the picture: listeners on the window, which outlives the renders.
    const el = this.element;
    el.addEventListener('wheel', (event) => this.#onWheel(event), { passive: false });
    el.addEventListener('pointerdown', (event) => this.#onPointerDown(event));
    el.addEventListener('dblclick', (event) => this.#onDoubleClick(event));
    el.addEventListener('contextmenu', (event) => event.target.closest?.('.swffg-sys-view') && event.preventDefault());
    // Before Foundry's actions: the click ending a pan, and clicks on empty space (deselect).
    el.addEventListener('click', (event) => this.#onClickCapture(event), { capture: true });
    this.#resize = new ResizeObserver(() => this.#applyView());
    this.#resize.observe(el);
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    this.#applyView();
    const img = this.element.querySelector('.swffg-sys-picture img.backdrop');
    img?.addEventListener('error', () => this.#pictureBroken(), { once: true });
    // Moving ships is the GM's, even while viewing as a player.
    if (!game.user.isGM) return;
    for (const ship of this.element.querySelectorAll('.swffg-sys-picture .ship')) {
      ship.addEventListener('pointerdown', (event) => this.#dragShip(event, ship));
    }
  }

  _onClose(options) {
    for (const [name, id] of this.#hooks) Hooks.off(name, id);
    this.#hooks = [];
    this.#resize?.disconnect();
    this.#resize = null;
    windows.delete(this.systemId);
    super._onClose?.(options);
  }

  async _renderHTML() {
    const id = this.systemId;
    const sys = systems()[id];
    if (!sys) return `<p class="swffg-sys-note">${esc(t('Window.Gone'))}</p>`;
    const gm = gmView();
    const level = gm ? LEVELS.DETAILED : levelOf(viewer(), id);
    this.level = level;
    if (level < LEVELS.CHARTED) {
      const note = level >= LEVELS.LOCATED ? 'Window.LocatedOnly' : 'Window.Unknown';
      const extras = level >= LEVELS.LOCATED ? `<div class="swffg-sys-extras">${this.#markerList()}${this.#routeList()}</div>` : '';
      return `${this.#header(sys)}<p class="swffg-sys-note">${esc(t(note))}</p>${extras}`;
    }
    if (!this.def) {
      this.def = await systemDefinition(id);
      this.layout = (await engine()).scene(this.def.config);
      const home = this.def.data?.home;
      if (this.selected === null && home !== null && home !== undefined) this.selected = String(home);
      this.#loadPicture();
    }
    // The lore: players read it once they know the system in detail.
    const text = this.def.page?.text?.content ?? '';
    this.lore = level >= LEVELS.DETAILED && text.trim() ? await TextEditor.enrichHTML(text, { secrets: gm, relativeTo: this.def.page }) : '';
    return `${this.#header(sys)}<div class="swffg-sys-main">${this.#picture()}<aside class="swffg-sys-info">${this.#info()}</aside></div>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  /** Loads the picture of the system read (`source`: what to draw it from, the system by default). */
  #loadPicture(source = this.def) {
    const def = this.def;
    if (source.img) {
      this.picture = source.img;
      this.pictureStage = FINAL;
      return;
    }
    pictureOf(source, (url, stage) => this.def === def && this.#showPicture(url, stage)).then(
      (url) => this.def === def && url && this.#showPicture(url, FINAL),
      (e) => {
        console.error(`${MODULE} | picture of ${def.id}:`, e);
        if (this.def !== def) return;
        // A preview already there stays.
        if (this.picture) return this.#showPicture(this.picture, FINAL);
        this.pictureFailed = true;
        if (this.rendered) this.render();
      },
    );
  }

  /** Shows picture `url` of `stage` if sharper than the one shown: swapped in place, decoded first (no blank frame). */
  async #showPicture(url, stage) {
    if (stage <= this.pictureStage) return;
    const probe = new Image();
    probe.src = url;
    await probe.decode().catch(() => {});
    if (stage <= this.pictureStage) return; // a sharper one came meanwhile
    this.picture = url;
    this.pictureStage = stage;
    if (!this.rendered) return;
    const img = this.element.querySelector('.swffg-sys-picture img.backdrop');
    if (!img) return this.render(); // the first one: the loading text goes
    img.src = url;
    img.classList.toggle('preview', stage !== FINAL);
    const busy = this.element.querySelector('.swffg-sys-refining');
    if (busy) busy.hidden = stage === FINAL;
  }

  /** The picture did not load (its file gone, say): drawn again on the fly, once. */
  #pictureBroken() {
    if (this.#retried || !this.def) return;
    this.#retried = true;
    console.warn(`${MODULE} | picture of ${this.systemId} did not load (${this.picture}); drawing it again`);
    this.picture = null;
    this.pictureStage = -1;
    this.#loadPicture({ ...this.def, img: null, page: null });
    this.render();
  }

  /* -------------------------------------------- */
  /*  View: fit, zoom, pan                        */
  /* -------------------------------------------- */

  /**
   * Places the picture in the view: fitted (whole and centered) times the
   * zoom, the view's center on the chosen point. Zoomed in, the picture's
   * edges stay outside the view; where it is smaller than the view, centered.
   */
  #applyView() {
    const view = this.element?.querySelector('.swffg-sys-view');
    const pic = view?.querySelector('.swffg-sys-picture');
    if (!pic || !this.layout) return;
    const vw = view.clientWidth;
    const vh = view.clientHeight;
    if (!vw || !vh) return;
    const v = this.#view;
    const s = Math.min(vw / this.layout.width, vh / this.layout.height) * v.z;
    const w = this.layout.width * s;
    const h = this.layout.height * s;
    const clamp = (c, size, room) => (size <= room ? 0.5 : Math.min(Math.max(c, room / 2 / size), 1 - room / 2 / size));
    v.cx = clamp(v.cx, w, vw);
    v.cy = clamp(v.cy, h, vh);
    Object.assign(pic.style, { width: `${w}px`, height: `${h}px`, left: `${vw / 2 - v.cx * w}px`, top: `${vh / 2 - v.cy * h}px` });
    view.classList.toggle('zoomed', v.z > 1.001);
  }

  /** The wheel zooms toward the cursor: the picture point under it stays there. */
  #onWheel(event) {
    const view = event.target.closest?.('.swffg-sys-view');
    const pic = view?.querySelector('.swffg-sys-picture');
    if (!pic || !this.layout) return;
    event.preventDefault();
    const vr = view.getBoundingClientRect();
    const sc = vr.width / view.clientWidth || 1; // the window's own scale (Foundry's UI scale)
    const dy = event.deltaMode === 1 ? event.deltaY * 33 : event.deltaMode === 2 ? event.deltaY * vr.height : event.deltaY;
    const z0 = this.#view.z;
    const z = Math.min(Math.max(z0 * Math.exp(-dy * 0.0015), 1), MAX_ZOOM);
    if (z === z0) return;
    const r = pic.getBoundingClientRect();
    const fx = (event.clientX - r.left) / r.width;
    const fy = (event.clientY - r.top) / r.height;
    const w = pic.offsetWidth * (z / z0);
    const h = pic.offsetHeight * (z / z0);
    const left = (event.clientX - vr.left) / sc - fx * w;
    const top = (event.clientY - vr.top) / sc - fy * h;
    this.#view = { z, cx: (view.clientWidth / 2 - left) / w, cy: (view.clientHeight / 2 - top) / h };
    this.#applyView();
  }

  /** A press that moves pans the picture (any button); one that stays put clicks. */
  #onPointerDown(event) {
    const view = event.target.closest?.('.swffg-sys-view');
    if (!view || event.button > 2 || event.target.closest('.ship.draggable, .swffg-sys-fit')) return;
    const pic = view.querySelector('.swffg-sys-picture');
    if (!pic) return;
    const start = { x: event.clientX, y: event.clientY, cx: this.#view.cx, cy: this.#view.cy };
    let panning = false;
    const move = (ev) => {
      const dx = ev.clientX - start.x;
      const dy = ev.clientY - start.y;
      if (!panning && Math.hypot(dx, dy) < DRAG_PX) return;
      panning = true;
      view.classList.add('panning');
      const r = pic.getBoundingClientRect();
      this.#view.cx = start.cx - dx / r.width;
      this.#view.cy = start.cy - dy / r.height;
      this.#applyView();
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      view.classList.remove('panning');
      if (panning) {
        this.#swallowClick = true;
        setTimeout(() => (this.#swallowClick = false), 0); // no click follows a pan of the right button
      }
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
  }

  /** A double-click on empty space fits the picture again. */
  #onDoubleClick(event) {
    if (!event.target.closest?.('.swffg-sys-view') || event.target.closest('.spot, .ship, button')) return;
    this.resetView();
  }

  /** Before Foundry's actions: the click ending a pan does nothing; a click on empty space deselects. */
  #onClickCapture(event) {
    if (this.#swallowClick) {
      this.#swallowClick = false;
      event.stopImmediatePropagation();
      event.preventDefault();
      return;
    }
    const view = event.target.closest?.('.swffg-sys-view');
    if (view && !event.target.closest('.spot, .ship, button')) this.#select(null);
  }

  static #onFit() {
    this.resetView();
  }

  /* -------------------------------------------- */

  #header(sys) {
    const where = [sys.s ? `${sys.s}${sys.ss ? ` (${sys.ss})` : ''}` : t('Layer.NoSector'), t(`Regions.${sys.r}`), sys.g];
    if (sys.ind) where.push(t('Layer.Independent'));
    const gm = gmView();
    let status = '';
    if (gm) {
      const frozen = !!this.def?.page;
      status = this.def ? `<span class="swffg-sys-status${frozen ? '' : ' preview'}">${esc(t(frozen ? 'Window.Frozen' : 'Window.Preview'))}</span>` : '';
    } else {
      const as = viewAs();
      if (as) status = `<span class="swffg-sys-status view-as"><i class="fas fa-user-secret"></i> ${esc(as.name)}</span>`;
      status += `<span class="swffg-sys-status">${esc(t(`Levels.${LEVEL_KEYS[this.level]}`))}</span>`;
    }
    const button = (action, icon, label) => `<button type="button" data-action="${action}"><i class="fas ${icon}"></i> ${esc(t(label))}</button>`;
    const tools = gm
      ? `<nav class="swffg-sys-tools">${[
          button('reveal', 'fa-eye', 'Window.Reveal'),
          this.def ? button('edit', 'fa-sliders', 'Window.Edit') : '',
          this.def ? button('data', 'fa-table-list', 'Window.Data') : '',
          this.def ? button('lore', 'fa-book-open', 'Window.Lore') : '',
          this.def ? button('scene', 'fa-map', 'Window.CreateScene') : '',
        ].join('')}</nav>`
      : '';
    return `<header class="swffg-sys-head"><span class="where">${where.map(esc).join(' · ')}</span>${status}${tools}</header>`;
  }

  #picture() {
    const L = this.layout;
    const W = L.width;
    const H = L.height;
    const box = (x, y, r) => `left:${pct(x - r, W)};top:${pct(y - r, H)};width:${pct(2 * r, W)};height:${pct(2 * r, H)}`;
    const final = this.pictureStage === FINAL;
    const img = this.picture
      ? `<img class="backdrop${final ? '' : ' preview'}" src="${esc(this.picture)}" alt="">
         <span class="swffg-sys-refining"${final ? ' hidden' : ''}><i class="fas fa-spinner fa-spin"></i> ${esc(t('Window.Refining'))}</span>`
      : `<div class="swffg-sys-loading">${this.pictureFailed ? esc(t('Window.PictureFailed')) : `<i class="fas fa-spinner fa-spin"></i> ${esc(t('Window.Rendering'))}`}</div>`;
    const parts = [];
    L.bodies.forEach((b, i) => {
      const name = this.#bodyName(i, null);
      const cls = (key) => `spot${this.selected === key ? ' selected' : ''}`;
      if (b.type === 'belt') {
        // A band across the orbit line: the belt's arc reaches much higher and lower.
        const style = `left:${pct(b.x - b.half_width, W)};top:${pct(b.y - 180, H)};width:${pct(2 * b.half_width, W)};height:${pct(360, H)}`;
        parts.push(`<button type="button" class="${cls(String(i))} belt" data-action="body" data-body="${i}" style="${style}" data-tooltip="${esc(name)}"></button>`);
        return;
      }
      const r = Math.max(b.radius * 1.1, 12);
      const known = this.#isKnown(i, null) ? ' known' : '';
      parts.push(`<button type="button" class="${cls(String(i))}${known}" data-action="body" data-body="${i}" style="${box(b.x, b.y, r)}" data-tooltip="${esc(name)}"></button>`);
      if (this.#knowsName(i)) parts.push(`<span class="label" style="left:${pct(b.x, W)};top:${pct(b.y - r - 6, H)}">${esc(name)}</span>`);
      b.moons.forEach((m, j) => {
        const key = `${i}.${j}`;
        const mr = Math.max(m.radius * 1.15, 8);
        const moonName = this.#bodyName(i, j);
        const knownMoon = this.#isKnown(i, j);
        parts.push(
          `<button type="button" class="${cls(key)} moon${knownMoon ? ' known' : ''}" data-action="body" data-body="${key}" style="${box(m.x, m.y, mr)}" data-tooltip="${esc(moonName)}"></button>`,
        );
        // Moons sit in a column under their planet: the name goes beside.
        if (knownMoon) parts.push(`<span class="label moon-label" style="left:${pct(m.x + mr + 6, W)};top:${pct(m.y, H)}">${esc(moonName)}</span>`);
      });
    });
    const fit = `<button type="button" class="swffg-sys-fit" data-action="fit" data-tooltip="${esc(t('Window.Fit'))}"><i class="fas fa-expand"></i></button>`;
    return `<div class="swffg-sys-view" style="aspect-ratio:${W} / ${H}"><div class="swffg-sys-picture">${img}${parts.join('')}${this.#shipMarkers()}</div>${fit}</div>`;
  }

  /** The ships in the system, at the arrival point (top right) or beside the body they orbit. */
  #shipMarkers() {
    const L = this.layout;
    const mover = game.user.isGM; // even while viewing as a player
    const ships = shipsIn(this.systemId, viewer());
    this.#shownShips = new Set(ships.map((tok) => tok.id));
    const count = new Map(); // place -> ships already there
    return ships
      .map((tok) => {
        const orbit = shipOrbit(tok);
        const p = orbit === null ? null : this.#orbitPoint(orbit);
        const place = p ? orbit : 'arrival';
        const k = count.get(place) ?? 0;
        count.set(place, k + 1);
        // The arrival point is the top-right corner: ships there line up
        // leftward; beside a body, rightward (CSS, by --k).
        const at = p ?? { x: L.width * 0.98, y: L.height * 0.03 };
        const cls = ['ship', p ? '' : 'arrival', tok.hidden ? 'hidden' : '', mover ? 'draggable' : ''].filter(Boolean).join(' ');
        const tip = `${tok.name} — ${orbitText(tok, viewer()) || t('Ships.Arrival')}`;
        const style = `left:${pct(at.x, L.width)};top:${pct(at.y, L.height)};--k:${k}`;
        return `<img class="${cls}" data-token="${esc(tok.id)}" src="${esc(tok.texture.src)}" style="${style}" data-tooltip="${esc(tip)}" alt="" draggable="false">`;
      })
      .join('');
  }

  /**
   * Where a ship orbiting body `key` ("i" or "i.j") stands: its lower right,
   * clear of the name above and of the moons below (picture units).
   */
  #orbitPoint(key) {
    const [i, j] = String(key).split('.').map(Number);
    const b = this.layout.bodies[i];
    if (!b) return null;
    if (b.type === 'belt') return { x: b.x, y: b.y + 60 };
    const body = Number.isInteger(j) ? b.moons?.[j] : b;
    if (!body) return null;
    const r = Math.max(body.radius, 12);
    return { x: body.x + r * 0.7, y: body.y + r * 0.7 };
  }

  /** The body nearest picture point (x, y), within reach: {key, kind, name, famous}, or null. */
  #bodyAt(x, y) {
    const cfg = this.def.config;
    const data = this.def.data;
    let best = null;
    let bestD = ORBIT_REACH;
    const consider = (d, orbit) => {
      if (d < bestD) [bestD, best] = [d, orbit];
    };
    this.layout.bodies.forEach((b, i) => {
      if (b.type === 'belt') {
        // Inside the band: a planet or moon close by still wins.
        if (Math.abs(x - b.x) <= b.half_width && Math.abs(y - b.y) <= 180) consider(40, { key: String(i), kind: 'belt', name: null, famous: false });
        return;
      }
      const planet = cfg.bodies[i];
      consider(Math.hypot(x - b.x, y - b.y) - b.radius, { key: String(i), kind: 'planet', name: planet?.name ?? null, famous: i === data?.home });
      b.moons.forEach((m, j) => {
        const famous = !!data?.bodies?.[i]?.moons?.[j]?.famous;
        consider(Math.hypot(x - m.x, y - m.y) - m.radius, { key: `${i}.${j}`, kind: 'moon', name: planet?.moons?.[j]?.name ?? null, famous });
      });
    });
    return best;
  }

  /** GM: drag a ship next to a body to put it in orbit (away from every body: back to the arrival point). */
  #dragShip(event, img) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const pic = img.closest('.swffg-sys-picture');
    const L = this.layout;
    const at = (ev) => {
      const r = pic.getBoundingClientRect();
      return { fx: (ev.clientX - r.left) / r.width, fy: (ev.clientY - r.top) / r.height };
    };
    img.setPointerCapture(event.pointerId);
    img.classList.add('dragging');
    const move = (ev) => {
      const { fx, fy } = at(ev);
      img.style.left = `${(fx * 100).toFixed(3)}%`;
      img.style.top = `${(fy * 100).toFixed(3)}%`;
    };
    const up = async (ev) => {
      img.removeEventListener('pointermove', move);
      img.removeEventListener('pointerup', up);
      img.removeEventListener('pointercancel', up);
      img.classList.remove('dragging');
      if (ev.type === 'pointercancel') return this.render();
      const { fx, fy } = at(ev);
      const token = galaxyScene()?.tokens.get(img.dataset.token);
      if (token) await putInOrbit(token, this.#bodyAt(fx * L.width, fy * L.height));
      else this.render();
    };
    img.addEventListener('pointermove', move);
    img.addEventListener('pointerup', up);
    img.addEventListener('pointercancel', up);
  }

  #knowsName(i) {
    return this.level >= LEVELS.DETAILED || i === this.def.data?.home || this.#learned(String(i));
  }

  /** A famous moon of the main world (Nar Shaddaa). */
  #isFamous(i, j) {
    return !!this.def.data?.bodies?.[i]?.moons?.[j]?.famous;
  }

  /** A body the viewed player learned by orbiting it ("i" or "i.j"). */
  #learned(key) {
    return !gmView() && bodiesKnown(viewer(), this.systemId).includes(key);
  }

  /**
   * A body this user knows by name besides the full detail: the main world,
   * its famous moons, those their ship orbited. They glow in the picture.
   */
  #isKnown(i, j) {
    if (j === null) return i === this.def.data?.home || this.#learned(String(i));
    return this.#isFamous(i, j) || this.#learned(`${i}.${j}`);
  }

  /** A body's name as this user knows it (`j`: moon index, or null). */
  #bodyName(i, j) {
    const cfg = this.def.config;
    const body = cfg.bodies[i];
    if (j === null) {
      if (body.type === 'belt') {
        if (body.name === `${cfg.name} Belt`) return t('Window.Belt');
        if (body.name === `${cfg.name} Outer Belt`) return t('Window.OuterBelt');
        return body.name || t('Window.Belt');
      }
      return this.#knowsName(i) ? bodyLabel(body.name) || t('Window.UnknownPlanet') : t('Window.UnknownPlanet');
    }
    if (this.level < LEVELS.DETAILED && !this.#isKnown(i, j)) return t('Window.UnknownMoon');
    return bodyLabel(body.moons?.[j]?.name) || fmt('Window.MoonOf', { n: j + 1, planet: body.name });
  }

  /** The ships present, for the side panel. */
  #shipList() {
    const ships = shipsIn(this.systemId, viewer());
    if (!ships.length) return '';
    const rows = ships.map(
      (tok) =>
        `<li${tok.hidden ? ' class="hidden"' : ''}><img src="${esc(tok.texture.src)}" alt=""><span><strong>${esc(tok.name)}</strong>${esc(orbitText(tok, viewer()) || t('Ships.Arrival'))}</span></li>`,
    );
    const hint = game.user.isGM ? `<p class="hint">${esc(t('Ships.DragHint'))}</p>` : '';
    return `<section class="ships"><h4>${esc(t('Ships.Title'))}</h4><ul>${rows.join('')}</ul>${hint}</section>`;
  }

  /** The markers on this system the viewed user sees; the GM adds and edits them here. */
  #markerList() {
    const list = markersOn(this.systemId, viewer());
    const gm = gmView();
    if (!list.length && !gm) return '';
    const rows = list.map(([id, m]) => {
      const kind = MARKER_KINDS[m.k] ? t(`Markers.Kinds.${m.k}`) : '';
      const text = m.d ? `<span class="text">${esc(m.d)}</span>` : '';
      const link = m.j ? ` <i class="fas fa-book-open" data-tooltip="${esc(t('Markers.ClickToOpen'))}"></i>` : '';
      const tint = (MARKER_KINDS[m.k] ?? MARKER_KINDS.objective).color.toString(16).padStart(6, '0');
      // The GM edits a marker; a player opens its journal, if any.
      const clickable = gm || m.j;
      const tag = clickable ? 'button type="button" data-action="marker"' : 'div';
      return `<li><${tag} data-id="${esc(id)}" class="marker-row">
          <img src="${esc(markerIcon(m))}" alt="" style="${m.img ? '' : `background:#${tint}`}">
          <span><strong>${esc(m.n)}${link}</strong><small>${esc(kind)}</small>${text}</span>
        </${clickable ? 'button' : 'div'}></li>`;
    });
    const add = gm ? `<button type="button" class="add" data-action="addMarker"><i class="fas fa-location-dot"></i> ${esc(t('Markers.New'))}</button>` : '';
    return `<section class="markers"><h4>${esc(t('Markers.Title'))}</h4>${rows.length ? `<ul>${rows.join('')}</ul>` : ''}${add}</section>`;
  }

  /** The hyperspace routes through this system that the viewed user knows. */
  #routeList() {
    const gm = gmView();
    const user = viewer();
    const list = routesThrough(this.systemId).filter(([id]) => gm || knows(user, 'routes', id));
    if (!list.length) return '';
    const all = systems();
    const canSee = (s) => gm || levelOf(user, s) >= LEVELS.LOCATED;
    const rows = list.map(([id, r]) => {
      // The neighbours along the route, as far as this user knows them.
      const at = r.sys.indexOf(this.systemId);
      const near = [r.sys[at - 1], r.sys[at + 1]]
        .filter((s) => s && all[s] && canSee(s))
        .map((s) => all[s].n);
      const next = near.length ? `<small>${esc(near.join(' · '))}</small>` : '';
      return `<li><i class="fas fa-route"></i><span><strong>${esc(routeName(id, r, canSee))}</strong>${next}</span></li>`;
    });
    return `<section class="routes"><h4>${esc(t('Routes.Through'))}</h4><ul>${rows.join('')}</ul></section>`;
  }

  /** GM: every player's level for this system, to change. */
  #knownBy() {
    const users = players();
    if (!users.length) return '';
    const id = this.systemId;
    const options = (lvl) =>
      [LEVELS.UNKNOWN, LEVELS.LOCATED, LEVELS.CHARTED, LEVELS.DETAILED]
        .map((l) => `<option value="${l}" ${l === lvl ? 'selected' : ''}>${esc(t(`Levels.${LEVEL_KEYS[l]}`))}</option>`)
        .join('');
    const rows = users.map((u) => `<li><span>${esc(u.name)}</span><select data-user-level="${u.id}">${options(levelOf(u, id))}</select></li>`).join('');
    return `<section class="known-by"><h4>${esc(t('Window.KnownBy'))}</h4><ul>${rows}</ul></section>`;
  }

  #info() {
    const gm = gmView();
    const parts = [this.#shipList(), this.#markerList(), this.#routeList(), gm ? this.#knownBy() : ''];
    const data = this.def.data;
    const detailed = this.level >= LEVELS.DETAILED;
    // A star out of the ordinary shows in the picture: named from "charted" on.
    const star = this.def.config?.sun?.kind;
    const rows = star && star !== 'main' && this.level >= LEVELS.CHARTED ? [row('Star', val('Star', star))] : [];
    if (detailed && data) {
      rows.push(row('Faction', val('Faction', data.faction)));
      rows.push(row('Imperial', data.imperial === null || data.imperial === undefined ? t('Data.Unknown') : t(`Data.Imperial.${data.imperial}`)));
    }
    if (rows.length) parts.push(`<dl class="system">${rows.join('')}</dl>`);
    parts.push(this.#bodyInfo(detailed));
    if (this.lore) parts.push(`<section class="lore"><h4>${esc(t('Window.Lore'))}</h4><div class="text">${this.lore}</div></section>`);
    const notes = gm ? this.def.page?.flags?.[MODULE]?.notes : null;
    if (notes) parts.push(`<section class="notes"><h4>${esc(t('Window.GmNotes'))}</h4><p>${esc(notes).replace(/\n/g, '<br>')}</p></section>`);
    return parts.join('');
  }

  /** The selected body: its name, kind and (in detail) its game data. */
  #bodyInfo(detailed) {
    if (this.selected === null) return `<p class="hint">${esc(t('Window.ClickBody'))}</p>`;
    const [i, j = null] = this.selected.split('.').map(Number);
    const body = this.def.config.bodies[i];
    if (!body) return '';
    // The look is flattened into the body: its kind is `body.kind`.
    const entry = body.type === 'belt' ? null : j === null ? body : body.moons?.[j];
    const code = entry?.kind;
    const stage = entry?.ruin ?? 'intact';
    // A destroyed world was that kind of world once.
    let kindName = code && (has(`Kinds.${code}`) ? t(`Kinds.${code}`) : code);
    if (kindName && DESTROYED.has(stage)) kindName = fmt('Ruins.Formerly', { kind: kindName.toLocaleLowerCase(game.i18n.lang) });
    const kind = kindName ? `<p class="kind">${esc(kindName)}</p>` : '';
    const ruin = stage !== 'intact' ? `<p class="ruin">${esc(ruinLabel(stage, j !== null))}</p>` : '';
    // Comets, stations, shipyards and wrecks are not destroyed in stages.
    const breakable = entry && !UNBREAKABLE.has(code);
    const head = `<section class="body"><h3>${esc(this.#bodyName(i, j))}</h3>${kind}${ruin}${breakable && gmView() ? this.#ruinPicker(stage, j !== null) : ''}`;
    const data = this.def.data;
    const bd = j === null ? data?.bodies?.[i] : data?.bodies?.[i]?.moons?.[j];
    if (!detailed || !bd) return `${head}<p class="hint">${esc(t('Window.NoDetails'))}</p></section>`;
    const rows = [
      row('Climate', val('Climate', bd.climate)),
      row('Terrain', vals('Terrain', bd.terrain)),
      row('Atmosphere', val('Atmosphere', bd.atmosphere)),
      row('Gravity', val('Gravity', bd.gravity)),
      row('Population', bd.population === null || bd.population === undefined ? t('Data.Unknown') : t(`Data.Population.${bd.population}`)),
      row('Species', val('Species', bd.species)),
      row('Government', val('Government', bd.government)),
      row('Spaceport', val('Spaceport', bd.spaceport)),
      row('Resources', vals('Resources', bd.resources)),
      row('Features', vals('Features', bd.features)),
    ];
    if (bd.day) rows.push(row('Day', fmt('Data.Hours', { n: bd.day })));
    if (bd.year) rows.push(row('Year', fmt('Data.Days', { n: bd.year })));
    return `${head}<dl>${rows.join('')}</dl></section>`;
  }

  /** GM: how far the selected body is destroyed, to change. */
  #ruinPicker(stage, moon) {
    const options = RUINS.map((r) => `<option value="${r}" ${r === stage ? 'selected' : ''}>${esc(ruinLabel(r, moon))}</option>`).join('');
    return `<label class="ruin-picker">${esc(t('Ruins.Label'))} <select data-ruin>${options}</select></label>`;
  }

  /** GM: sets how far the selected body is destroyed; its data and picture follow. */
  async #setRuin(stage) {
    if (this.selected === null || !gmView()) return;
    const [i, j = null] = this.selected.split('.').map(Number);
    const page = await ensureFrozen(this.systemId);
    const config = foundry.utils.deepClone(page?.flags?.[MODULE]?.config);
    const body = config?.bodies?.[i];
    const entry = j === null ? body : body?.moons?.[j];
    if (!entry || body.type === 'belt') return;
    if (stage === 'intact') delete entry.ruin;
    else entry.ruin = stage;
    await saveEditedConfig(this.systemId, config);
  }

  /* -------------------------------------------- */

  /** Selects a body; the selected one again deselects it. */
  static #onBody(event, target) {
    const key = target.dataset.body;
    this.#select(key === this.selected ? null : key);
  }

  /** Selects body `key` ("i", "i.j"), or none (null): only the marks and the side panel change. */
  #select(key) {
    if (key === this.selected || !this.def) return;
    this.selected = key;
    const root = this.element;
    root.querySelectorAll('.spot.selected').forEach((el) => el.classList.remove('selected'));
    if (key !== null) root.querySelector(`.spot[data-body="${key}"]`)?.classList.add('selected');
    const info = root.querySelector('.swffg-sys-info');
    if (info) info.innerHTML = this.#info();
  }

  static #onReveal() {
    openRevealDialog([this.systemId]);
  }

  /** A marker of the list: the GM edits it, a player opens its journal. */
  static #onMarker(_event, target) {
    const id = target.dataset.id;
    if (gmView()) return openMarkerDialog({ id });
    return openMarkerLink(markers()[id]);
  }

  static #onAddMarker() {
    return openMarkerDialog({ sys: this.systemId });
  }

  /** GM: the generator editor on the system's saved settings (saved now if it was not). */
  static async #onEdit() {
    const id = this.systemId;
    const name = systems()[id]?.n;
    const page = await ensureFrozen(id);
    const config = page?.flags?.[MODULE]?.config;
    if (!config) return;
    await openEditor({
      config,
      name,
      save: {
        label: t('Window.SaveToGalaxy'),
        run: async (app) => {
          await saveEditedConfig(id, app.store.get());
          ui.notifications.info(fmt('Window.Saved', { name }));
        },
      },
    });
  }

  /** GM: the system's game data, the selected body's, and the GM's notes. */
  static async #onData() {
    const def = this.def;
    if (!def) return;
    const data = foundry.utils.deepClone(def.data ?? { bodies: [] });
    const notes = def.page?.flags?.[MODULE]?.notes ?? '';
    const sel = this.selected === null ? null : this.selected.split('.').map(Number);
    const bd = sel ? (sel.length === 1 ? data.bodies?.[sel[0]] : data.bodies?.[sel[0]]?.moons?.[sel[1]]) : null;
    const bodyName = sel ? this.#bodyName(sel[0], sel.length === 1 ? null : sel[1]) : '';
    const result = await dataDialog(this.title, data, notes, bd && typeof bd === 'object' ? bd : null, bodyName);
    if (!result) return;
    await saveSystemData(this.systemId, data, result.notes);
  }

  /** GM: the system's lore, the text of its page (saved now if it was not). */
  static async #onLore() {
    const page = await ensureFrozen(this.systemId);
    page?.sheet.render(true);
  }

  /** GM: a Foundry scene of the system, for an encounter. */
  static async #onScene(_event, button) {
    button.disabled = true;
    ui.notifications.info(fmt('Window.SceneMaking', { name: this.title }));
    try {
      const scene = await createSystemScene(this.systemId);
      if (scene) ui.notifications.info(fmt('Window.SceneMade', { name: scene.name }));
    } catch (e) {
      console.error(`${MODULE} | scene of ${this.systemId}:`, e);
      ui.notifications.error(t('Window.SceneFailed'));
    } finally {
      button.disabled = false;
    }
  }
}

/** The words of a data group (Data.<group> in the language file), with `extra` values not in it. */
function vocabulary(group, extra = []) {
  const words = Object.keys(foundry.utils.getProperty(game.i18n.translations, `SWFFG_GALAXY.Data.${group}`) ?? {});
  for (const v of extra) if (v !== null && v !== undefined && !words.includes(String(v))) words.push(String(v));
  return words;
}

/**
 * The game data form (GM): the system's faction, Imperial presence and notes;
 * the selected body's data if `bd`. Changes `data` and `bd` in place; returns
 * {notes}, or null if cancelled.
 */
async function dataDialog(title, data, notes, bd, bodyName) {
  const label = (group, k) => {
    const s = val(group, k);
    return s.charAt(0).toUpperCase() + s.slice(1);
  };
  const pick = (name, group, value) => {
    const options = [`<option value="">${esc(t('Data.Unknown'))}</option>`]
      .concat(vocabulary(group, [value]).map((k) => `<option value="${esc(k)}" ${String(value) === k ? 'selected' : ''}>${esc(label(group, k))}</option>`))
      .join('');
    return `<div class="form-group"><label>${esc(t(`Data.Fields.${name}`))}</label><select name="${name}">${options}</select></div>`;
  };
  const checks = (name, group, values) => {
    const boxes = vocabulary(group, values ?? [])
      .map((k) => `<label class="checkbox"><input type="checkbox" name="${name}" value="${esc(k)}" ${values?.includes(k) ? 'checked' : ''}> ${esc(label(group, k))}</label>`)
      .join('');
    return `<fieldset class="checks"><legend>${esc(t(`Data.Fields.${name}`))}</legend>${boxes}</fieldset>`;
  };
  const number = (name, value, unit) =>
    `<div class="form-group"><label>${esc(t(`Data.Fields.${name}`))}</label><div class="form-fields"><input type="number" name="${name}" value="${value ?? ''}" min="0" step="any"><span class="units">${esc(t(unit))}</span></div></div>`;
  const body = bd
    ? `<fieldset class="body"><legend>${esc(bodyName)}</legend>
        ${pick('Climate', 'Climate', bd.climate)}${pick('Atmosphere', 'Atmosphere', bd.atmosphere)}${pick('Gravity', 'Gravity', bd.gravity)}
        ${pick('Population', 'Population', bd.population)}${pick('Species', 'Species', bd.species)}${pick('Government', 'Government', bd.government)}
        ${pick('Spaceport', 'Spaceport', bd.spaceport)}${number('Day', bd.day, 'Data.HoursUnit')}${number('Year', bd.year, 'Data.DaysUnit')}
        ${checks('Terrain', 'Terrain', bd.terrain)}${checks('Resources', 'Resources', bd.resources)}${checks('Features', 'Features', bd.features)}
      </fieldset>`
    : `<p class="hint">${esc(t('Window.DataNoBody'))}</p>`;
  const content = `
    <fieldset class="system"><legend>${esc(title)}</legend>
      ${pick('Faction', 'Faction', data.faction)}${pick('Imperial', 'Imperial', data.imperial)}
      <div class="form-group stacked"><label>${esc(t('Window.GmNotes'))}</label><textarea name="notes" rows="4">${esc(notes)}</textarea><p class="hint">${esc(t('Window.GmNotesHint'))}</p></div>
    </fieldset>
    ${body}`;
  const form = await foundry.applications.api.DialogV2.prompt({
    window: { title: `${t('Window.Data')} : ${title}`, icon: 'fas fa-table-list' },
    classes: ['swffg-galaxy-data-dialog'],
    position: { width: 600 },
    content,
    ok: { label: t('Markers.Save'), icon: 'fas fa-check', callback: (event, button) => button.form },
    rejectClose: false,
  });
  if (!form) return null;
  const value = (name) => form.elements[name]?.value ?? '';
  const orNull = (v) => (v === '' ? null : v);
  const num = (v) => (v === '' ? null : Number(v));
  const many = (name) => [...form.querySelectorAll(`input[name="${name}"]:checked`)].map((el) => el.value);
  data.faction = orNull(value('Faction'));
  data.imperial = num(value('Imperial'));
  if (bd) {
    Object.assign(bd, {
      climate: orNull(value('Climate')),
      atmosphere: orNull(value('Atmosphere')),
      gravity: orNull(value('Gravity')),
      population: num(value('Population')),
      species: orNull(value('Species')),
      government: orNull(value('Government')),
      spaceport: orNull(value('Spaceport')),
      day: num(value('Day')),
      year: num(value('Year')),
      terrain: many('Terrain'),
      resources: many('Resources'),
      features: many('Features'),
    });
  }
  return { notes: value('notes').trim() };
}

/** A translated value of `group` (null: unknown; a key without translation shows as is). */
function val(group, key) {
  if (key === null || key === undefined) return t('Data.Unknown');
  return has(`Data.${group}.${key}`) ? t(`Data.${group}.${key}`) : key;
}

function vals(group, keys) {
  if (!keys) return t('Data.Unknown');
  return keys.length ? keys.map((k) => val(group, k)).join(', ') : t('Data.None');
}

function row(label, value) {
  return `<dt>${esc(t(`Data.Fields.${label}`))}</dt><dd>${esc(value)}</dd>`;
}
