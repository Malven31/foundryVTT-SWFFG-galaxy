// The system window: a galaxy system's picture with clickable bodies, what
// this user knows of them, and the game data. One window per system.
//
// Players see what their level allows (docs/DESIGN.md, "Knowledge"):
//   located  - the system's place only;
//   charted  - the picture and the bodies, names hidden but the main world's
//              and its famous moons' (Nar Shaddaa);
//   detailed - names and game data.
// The GM sees everything, and whether the system is frozen yet. Known bodies
// (the main world, famous moons, those a player's ship orbited) glow, to
// stand out of the picture.
//
// Ships in the system (galaxy/ships.js) show in the picture: at the arrival
// point (top right) or beside the body they orbit. The GM drags one next to
// a body to put it in orbit; its crew then learns the body's name.

import { LEVEL_KEYS, LEVELS, MODULE } from '../constants.js';
import { engine } from '../editor-window.js';
import { bodiesKnown, knows, levelOf } from '../galaxy/knowledge.js';
import { MARKER_KINDS, markerIcon, markers, markersOn, openMarkerLink } from '../galaxy/markers.js';
import { routeName, routesThrough } from '../galaxy/routes.js';
import { galaxyScene, isGalaxyScene } from '../galaxy/scene.js';
import { orbitText, putInOrbit, shipOrbit, shipsIn, shipSystem } from '../galaxy/ships.js';
import { CHANGED_HOOK, systems } from '../galaxy/store.js';
import { bodyLabel, pictureOf, systemDefinition } from '../galaxy/systems.js';
import { openMarkerDialog } from './marker-dialog.js';
import { openRevealDialog } from './reveal-dialog.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const has = (key) => game.i18n.has(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const pct = (v, total) => `${((v / total) * 100).toFixed(3)}%`;

const ORBIT_REACH = 160; // a ship dropped this close to a body's edge orbits it (picture units)

const windows = new Map();

/** Opens (or brings forward) the window of system `id`. */
export function openSystemWindow(id) {
  if (!systems()[id]) return null;
  let win = windows.get(id);
  if (!win) {
    win = new SystemWindow(id);
    windows.set(id, win);
  }
  if (win.rendered) {
    if (win.minimized) win.maximize();
    win.bringToFront();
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
    },
  };

  #hooks = [];
  #shownShips = new Set(); // ids of the tokens drawn in the picture

  constructor(id) {
    super({ id: `swffg-galaxy-system-${id}` });
    this.systemId = id;
    this.def = null; // {id, config, data, page, img}
    this.layout = null; // the generator's scene: positions in units
    this.picture = null;
    this.pictureFailed = false;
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
    this.pictureFailed = false;
  }

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    const mine = (page) => page.flags?.[MODULE]?.system === this.systemId;
    const reload = () => {
      this.reset();
      this.render();
    };
    this.#hooks = [
      ['createJournalEntryPage', Hooks.on('createJournalEntryPage', (page) => mine(page) && reload())],
      ['updateJournalEntryPage', Hooks.on('updateJournalEntryPage', (page) => mine(page) && reload())],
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
          if (!f || user.id !== game.user.id) return;
          if (f.known || f.bodies || f.routes || f.markers) this.render();
        }),
      ],
      // Ships coming, going and moving in this system.
      ...['createToken', 'updateToken', 'deleteToken'].map((hook) => [
        hook,
        Hooks.on(hook, (token) => {
          if (!isGalaxyScene(token.parent)) return;
          if (shipSystem(token) === this.systemId || this.#shownShips.has(token.id)) this.render();
        }),
      ]),
    ];
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    if (!game.user.isGM) return;
    for (const img of this.element.querySelectorAll('.swffg-sys-picture .ship')) {
      img.addEventListener('pointerdown', (event) => this.#dragShip(event, img));
    }
  }

  _onClose(options) {
    for (const [name, id] of this.#hooks) Hooks.off(name, id);
    this.#hooks = [];
    windows.delete(this.systemId);
    super._onClose?.(options);
  }

  async _renderHTML() {
    const id = this.systemId;
    const sys = systems()[id];
    if (!sys) return `<p class="swffg-sys-note">${esc(t('Window.Gone'))}</p>`;
    const level = game.user.isGM ? LEVELS.DETAILED : levelOf(game.user, id);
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
    return `${this.#header(sys)}<div class="swffg-sys-main">${this.#picture()}<aside class="swffg-sys-info">${this.#info()}</aside></div>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  #loadPicture() {
    const def = this.def;
    if (def.img) {
      this.picture = def.img;
      return;
    }
    pictureOf(def).then(
      (url) => {
        if (this.def !== def || !url) return;
        this.picture = url;
        if (this.rendered) this.render();
      },
      (e) => {
        console.error(`${MODULE} | picture of ${def.id}:`, e);
        if (this.def !== def) return;
        this.pictureFailed = true;
        if (this.rendered) this.render();
      },
    );
  }

  /* -------------------------------------------- */

  #header(sys) {
    const where = [sys.s ? `${sys.s}${sys.ss ? ` (${sys.ss})` : ''}` : t('Layer.NoSector'), t(`Regions.${sys.r}`), sys.g];
    if (sys.ind) where.push(t('Layer.Independent'));
    let status = '';
    if (game.user.isGM) {
      const frozen = !!this.def?.page;
      status = this.def ? `<span class="swffg-sys-status${frozen ? '' : ' preview'}">${esc(t(frozen ? 'Window.Frozen' : 'Window.Preview'))}</span>` : '';
    } else {
      status = `<span class="swffg-sys-status">${esc(t(`Levels.${LEVEL_KEYS[this.level]}`))}</span>`;
    }
    const reveal = game.user.isGM ? `<button type="button" data-action="reveal"><i class="fas fa-eye"></i> ${esc(t('Window.Reveal'))}</button>` : '';
    return `<header class="swffg-sys-head"><span class="where">${where.map(esc).join(' · ')}</span>${status}${reveal}</header>`;
  }

  #picture() {
    const L = this.layout;
    const W = L.width;
    const H = L.height;
    const box = (x, y, r) => `left:${pct(x - r, W)};top:${pct(y - r, H)};width:${pct(2 * r, W)};height:${pct(2 * r, H)}`;
    const img = this.picture
      ? `<img src="${esc(this.picture)}" alt="">`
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
    return `<div class="swffg-sys-picture" style="aspect-ratio:${W} / ${H}">${img}${parts.join('')}${this.#shipMarkers()}</div>`;
  }

  /** The ships in the system, at the arrival point (top right) or beside the body they orbit. */
  #shipMarkers() {
    const L = this.layout;
    const ships = shipsIn(this.systemId);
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
        const cls = ['ship', p ? '' : 'arrival', tok.hidden ? 'hidden' : '', game.user.isGM ? 'draggable' : ''].filter(Boolean).join(' ');
        const tip = `${tok.name} — ${orbitText(tok) || t('Ships.Arrival')}`;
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

  /** A body this player learned by orbiting it ("i" or "i.j"). */
  #learned(key) {
    return !game.user.isGM && bodiesKnown(game.user, this.systemId).includes(key);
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
    const ships = shipsIn(this.systemId);
    if (!ships.length) return '';
    const rows = ships.map(
      (tok) =>
        `<li${tok.hidden ? ' class="hidden"' : ''}><img src="${esc(tok.texture.src)}" alt=""><span><strong>${esc(tok.name)}</strong>${esc(orbitText(tok) || t('Ships.Arrival'))}</span></li>`,
    );
    const hint = game.user.isGM ? `<p class="hint">${esc(t('Ships.DragHint'))}</p>` : '';
    return `<section class="ships"><h4>${esc(t('Ships.Title'))}</h4><ul>${rows.join('')}</ul>${hint}</section>`;
  }

  /** The markers on this system this user sees; the GM adds and edits them here. */
  #markerList() {
    const list = markersOn(this.systemId);
    const gm = game.user.isGM;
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

  /** The hyperspace routes through this system that this user knows. */
  #routeList() {
    const gm = game.user.isGM;
    const list = routesThrough(this.systemId).filter(([id]) => gm || knows(game.user, 'routes', id));
    if (!list.length) return '';
    const all = systems();
    const rows = list.map(([id, r]) => {
      // The neighbours along the route, as far as this user knows them.
      const at = r.sys.indexOf(this.systemId);
      const near = [r.sys[at - 1], r.sys[at + 1]]
        .filter((s) => s && all[s] && (gm || levelOf(game.user, s) >= LEVELS.LOCATED))
        .map((s) => all[s].n);
      const next = near.length ? `<small>${esc(near.join(' · '))}</small>` : '';
      return `<li><i class="fas fa-route"></i><span><strong>${esc(routeName(id, r))}</strong>${next}</span></li>`;
    });
    return `<section class="routes"><h4>${esc(t('Routes.Through'))}</h4><ul>${rows.join('')}</ul></section>`;
  }

  #info() {
    const parts = [this.#shipList(), this.#markerList(), this.#routeList()];
    const data = this.def.data;
    const detailed = this.level >= LEVELS.DETAILED;
    if (detailed && data) {
      parts.push(
        `<dl class="system">${row('Faction', val('Faction', data.faction))}${row('Imperial', data.imperial === null || data.imperial === undefined ? t('Data.Unknown') : t(`Data.Imperial.${data.imperial}`))}</dl>`,
      );
    }
    if (this.selected === null) {
      parts.push(`<p class="hint">${esc(t('Window.ClickBody'))}</p>`);
      return parts.join('');
    }
    const [i, j = null] = this.selected.split('.').map(Number);
    const body = this.def.config.bodies[i];
    if (!body) return parts.join('');
    // The look is flattened into the body: its kind is `body.kind`.
    const code = body.type === 'belt' ? null : j === null ? body.kind : body.moons?.[j]?.kind;
    const kind = code ? `<p class="kind">${esc(has(`Kinds.${code}`) ? t(`Kinds.${code}`) : code)}</p>` : '';
    parts.push(`<h3>${esc(this.#bodyName(i, j))}</h3>${kind}`);
    const bd = j === null ? data?.bodies?.[i] : data?.bodies?.[i]?.moons?.[j];
    if (!detailed || !bd) {
      parts.push(`<p class="hint">${esc(t('Window.NoDetails'))}</p>`);
      return parts.join('');
    }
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
    parts.push(`<dl>${rows.join('')}</dl>`);
    return parts.join('');
  }

  /* -------------------------------------------- */

  /** Selects a body: only the marks and the side panel change. */
  static #onBody(event, target) {
    this.selected = target.dataset.body;
    const root = this.element;
    root.querySelectorAll('.spot.selected').forEach((el) => el.classList.remove('selected'));
    target.classList.add('selected');
    root.querySelector('.swffg-sys-info').innerHTML = this.#info();
  }

  static #onReveal() {
    openRevealDialog([this.systemId]);
  }

  /** A marker of the list: the GM edits it, a player opens its journal. */
  static #onMarker(_event, target) {
    const id = target.dataset.id;
    if (game.user.isGM) return openMarkerDialog({ id });
    return openMarkerLink(markers()[id]);
  }

  static #onAddMarker() {
    return openMarkerDialog({ sys: this.systemId });
  }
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
