// The system window: a galaxy system's picture with clickable bodies, what
// this user knows of them, and the game data. One window per system.
//
// Players see what their level allows (docs/DESIGN.md, "Knowledge"):
//   located  - the system's place only;
//   charted  - the picture and the bodies, names hidden but the main world's
//              and its famous moons' (Nar Shaddaa);
//   detailed - names and game data.
// The GM sees everything, and whether the system is frozen yet. Known bodies
// (the main world, famous moons) glow, to stand out of the picture.

import { LEVEL_KEYS, LEVELS, MODULE } from '../constants.js';
import { engine } from '../editor-window.js';
import { levelOf } from '../galaxy/knowledge.js';
import { CHANGED_HOOK, systems } from '../galaxy/store.js';
import { bodyLabel, pictureOf, systemDefinition } from '../galaxy/systems.js';
import { openRevealDialog } from './reveal-dialog.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const has = (key) => game.i18n.has(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const pct = (v, total) => `${((v / total) * 100).toFixed(3)}%`;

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
    },
  };

  #hooks = [];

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
      [CHANGED_HOOK, Hooks.on(CHANGED_HOOK, (change) => (change?.systems === null || change?.systems?.[this.systemId]) && this.render())],
      [
        'updateUser',
        Hooks.on('updateUser', (user, change) => {
          if (change.flags?.[MODULE]?.known && user.id === game.user.id) this.render();
        }),
      ],
    ];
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
      return `${this.#header(sys)}<p class="swffg-sys-note">${esc(t(note))}</p>`;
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
    return `<div class="swffg-sys-picture" style="aspect-ratio:${W} / ${H}">${img}${parts.join('')}</div>`;
  }

  #knowsName(i) {
    return this.level >= LEVELS.DETAILED || i === this.def.data?.home;
  }

  /** A famous moon of the main world (Nar Shaddaa). */
  #isFamous(i, j) {
    return !!this.def.data?.bodies?.[i]?.moons?.[j]?.famous;
  }

  /**
   * A body everyone who charts the system knows by name: the main world and
   * its famous moons. They glow in the picture.
   */
  #isKnown(i, j) {
    return j === null ? i === this.def.data?.home : this.#isFamous(i, j);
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
    if (this.level < LEVELS.DETAILED && !this.#isFamous(i, j)) return t('Window.UnknownMoon');
    return bodyLabel(body.moons?.[j]?.name) || fmt('Window.MoonOf', { n: j + 1, planet: body.name });
  }

  #info() {
    const parts = [];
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
