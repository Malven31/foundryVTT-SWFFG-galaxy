// GM window that fills a datapad (galaxy/datapads.js): systems with the level
// they reveal, routes, markers, and the borders of the systems' sectors.
// Systems come from a name search, from the galaxy map (while "Pick on the
// map" is on, clicking a system adds or removes it), a whole sector, or what
// a player knows. Every change is saved to the item at once.

import { LEVEL_KEYS, LEVELS } from '../constants.js';
import { clearDatapad, datapadContents, saveDatapad } from '../galaxy/datapads.js';
import { isImportant, knowledgeOf, knownSet, players } from '../galaxy/knowledge.js';
import { markers } from '../galaxy/markers.js';
import { routeName, routes } from '../galaxy/routes.js';
import { systems } from '../galaxy/store.js';
import { normalize, searchSystems } from './system-search.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const LEVELS_SHOWN = [LEVELS.LOCATED, LEVELS.CHARTED, LEVELS.DETAILED];

const editors = new Map(); // item uuid -> editor

/** Opens the datapad editor of `item`. GM. */
export function openDatapadEditor(item) {
  if (!game.user.isGM || !item) return null;
  let win = editors.get(item.uuid);
  if (!win) {
    win = new DatapadEditor(item);
    editors.set(item.uuid, win);
  }
  if (win.rendered) win.bringToFront();
  else win.render({ force: true });
  return win;
}

class DatapadEditor extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    classes: ['swffg-galaxy-datapad-editor'],
    window: { icon: 'fas fa-tablet-screen-button', resizable: true },
    position: { width: 500, height: 'auto' },
    actions: {
      remove: DatapadEditor.#onRemove,
      pick: DatapadEditor.#onPick,
      addSector: DatapadEditor.#onAddSector,
      copyPlayer: DatapadEditor.#onCopyPlayer,
      clearSystems: DatapadEditor.#onClearSystems,
      unmake: DatapadEditor.#onUnmake,
    },
  };

  #hooks = [];
  #items = null; // search items
  picking = false;
  addLevel = LEVELS.CHARTED;

  constructor(item) {
    super({ id: `swffg-galaxy-datapad-${item.uuid.replace(/\./g, '-')}` });
    this.item = item;
  }

  get title() {
    return `${t('Datapads.Title')} : ${this.item.name}`;
  }

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    this.#hooks = [
      ['updateItem', Hooks.on('updateItem', (item) => item.uuid === this.item.uuid && this.render())],
      ['deleteItem', Hooks.on('deleteItem', (item) => item.uuid === this.item.uuid && this.close())],
      // While picking, clicks on the galaxy map add or remove systems (and open no window).
      [
        'swffgGalaxy.systemClicked',
        Hooks.on('swffgGalaxy.systemClicked', (id) => {
          if (!this.picking) return true;
          this.#toggle(id);
          return false;
        }),
      ],
    ];
  }

  _onClose(options) {
    for (const [name, id] of this.#hooks) Hooks.off(name, id);
    this.#hooks = [];
    editors.delete(this.item.uuid);
    super._onClose?.(options);
  }

  async _renderHTML() {
    const c = datapadContents(this.item);
    const all = systems();
    const levelOptions = (selected) =>
      LEVELS_SHOWN.map((l) => `<option value="${l}" ${l === selected ? 'selected' : ''}>${esc(t(`Levels.${LEVEL_KEYS[l]}`))}</option>`).join('');
    const rows = [...c.sys]
      .sort(([a], [b]) => (all[a].n ?? '').localeCompare(all[b].n ?? ''))
      .map(
        ([id, level]) => `<li>
          <span class="name">${esc(all[id].n)} <small>${esc(all[id].g)}</small></span>
          <select data-level="${esc(id)}">${levelOptions(level)}</select>
          <button type="button" class="icon fas fa-xmark" data-action="remove" data-id="${esc(id)}" data-tooltip="${esc(t('Datapads.Remove'))}"></button>
        </li>`,
      )
      .join('');
    const sectors = [...new Set(Object.values(all).map((s) => s.s).filter(Boolean))].sort((a, b) => a.localeCompare(b));
    const users = players();
    const routeRows = Object.entries(routes())
      .sort(([a, ra], [b, rb]) => routeName(a, ra).localeCompare(routeName(b, rb)))
      .map(([id, r]) => `<label class="checkbox"><input type="checkbox" data-route="${esc(id)}" ${c.routes.includes(id) ? 'checked' : ''}> ${esc(routeName(id, r))}</label>`)
      .join('');
    const markerRows = Object.entries(markers())
      .sort(([, a], [, b]) => (a.n ?? '').localeCompare(b.n ?? ''))
      .map(([id, m]) => `<label class="checkbox"><input type="checkbox" data-marker="${esc(id)}" ${c.markers.includes(id) ? 'checked' : ''}> ${esc(m.n)}${m.sys ? ` <small>(${esc(all[m.sys]?.n ?? '')})</small>` : ''}</label>`)
      .join('');
    const playerPicker = users.length
      ? `<div class="form-group"><label>${esc(t('Datapads.CopyPlayer'))}</label><div class="form-fields"><select name="player">${users.map((u) => `<option value="${u.id}">${esc(u.name)}</option>`).join('')}</select><button type="button" data-action="copyPlayer">${esc(t('Datapads.Copy'))}</button></div></div>`
      : '';
    return `
      <p class="hint">${esc(t('Datapads.Hint'))}</p>
      <fieldset class="add">
        <legend>${esc(t('Datapads.AddSystems'))}</legend>
        <div class="form-group"><label>${esc(t('Datapads.AddLevel'))}</label><select name="addLevel">${levelOptions(this.addLevel)}</select></div>
        <div class="search"><input type="search" name="query" placeholder="${esc(t('Search.Placeholder'))}" autocomplete="off"><ol class="results"></ol></div>
        <button type="button" data-action="pick" class="${this.picking ? 'active' : ''}"><i class="fas fa-crosshairs"></i> ${esc(t(this.picking ? 'Datapads.PickStop' : 'Datapads.Pick'))}</button>
        <div class="form-group"><label>${esc(t('Datapads.Sector'))}</label>
          <div class="form-fields"><input type="text" name="sector" list="${this.id}-sectors"><button type="button" data-action="addSector">${esc(t('Datapads.Add'))}</button></div>
          <datalist id="${this.id}-sectors">${sectors.map((s) => `<option value="${esc(s)}"></option>`).join('')}</datalist></div>
        ${playerPicker}
      </fieldset>
      <fieldset class="systems">
        <legend>${esc(fmt('Datapads.Systems', { n: c.sys.length }))}</legend>
        <ul>${rows || `<li class="empty">${esc(t('Datapads.NoSystems'))}</li>`}</ul>
        ${c.sys.length ? `<button type="button" data-action="clearSystems"><i class="fas fa-trash"></i> ${esc(t('Datapads.ClearSystems'))}</button>` : ''}
        <label class="checkbox"><input type="checkbox" name="sectors" ${c.sectors ? 'checked' : ''}> ${esc(t('Datapads.IncludeSectors'))}</label>
      </fieldset>
      <fieldset class="routes"><legend>${esc(t('Datapads.Routes'))}</legend>${routeRows || `<p class="hint">${esc(t('Datapads.NoRoutes'))}</p>`}</fieldset>
      <fieldset class="markers"><legend>${esc(t('Datapads.Markers'))}</legend>${markerRows || `<p class="hint">${esc(t('Datapads.NoMarkers'))}</p>`}</fieldset>
      <footer class="form-footer"><button type="button" data-action="unmake"><i class="fas fa-ban"></i> ${esc(t('Datapads.Unmake'))}</button></footer>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    const root = this.element;
    root.querySelector('select[name=addLevel]').addEventListener('change', (event) => (this.addLevel = Number(event.target.value)));
    const query = root.querySelector('input[name=query]');
    query.addEventListener('input', () => this.#showResults(query.value));
    query.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      const first = root.querySelector('.results [data-id]');
      if (first) this.#add([first.dataset.id]);
    });
    root.querySelector('.results').addEventListener('click', (event) => {
      const row = event.target.closest('[data-id]');
      if (row) this.#add([row.dataset.id]);
    });
    for (const select of root.querySelectorAll('select[data-level]')) {
      select.addEventListener('change', () =>
        this.#update((c) => {
          const row = c.sys.find(([id]) => id === select.dataset.level);
          if (row) row[1] = Number(select.value);
        }),
      );
    }
    root.querySelector('input[name=sectors]').addEventListener('change', (event) => this.#update((c) => (c.sectors = event.target.checked)));
    for (const box of root.querySelectorAll('input[data-route]')) box.addEventListener('change', () => this.#toggleIn('routes', box.dataset.route, box.checked));
    for (const box of root.querySelectorAll('input[data-marker]')) box.addEventListener('change', () => this.#toggleIn('markers', box.dataset.marker, box.checked));
  }

  /** Changes the contents with `change(contents)` and saves them. */
  #update(change) {
    const c = datapadContents(this.item);
    c.sys = c.sys.map(([id, level]) => [id, level]);
    change(c);
    return saveDatapad(this.item, c);
  }

  #toggleIn(field, key, on) {
    return this.#update((c) => {
      c[field] = c[field].filter((k) => k !== key);
      if (on) c[field].push(key);
    });
  }

  /** Adds systems at the chosen level; a system already there keeps the higher level. */
  #add(ids, level = this.addLevel) {
    return this.#update((c) => {
      for (const id of ids) {
        const row = c.sys.find(([s]) => s === id);
        if (row) row[1] = Math.max(row[1], level);
        else c.sys.push([id, level]);
      }
    });
  }

  #toggle(id) {
    const has = datapadContents(this.item).sys.some(([s]) => s === id);
    if (has) return this.#update((c) => (c.sys = c.sys.filter(([s]) => s !== id)));
    return this.#add([id]);
  }

  #showResults(query) {
    // Important systems (Corellia, Coruscant…) come first among equal matches.
    this.#items ??= Object.entries(systems()).map(([id, s]) => ({ id, name: s.n, key: normalize(s.n), tier: isImportant(id, s) ? 0 : 1, sys: s }));
    const rows = searchSystems(this.#items, query, 8).map(
      (it) => `<li><button type="button" data-id="${esc(it.id)}"><strong>${esc(it.name)}</strong> <span>${esc([it.sys.s, it.sys.g].filter(Boolean).join(' · '))}</span></button></li>`,
    );
    this.element.querySelector('.results').innerHTML = rows.join('');
  }

  static #onRemove(_event, target) {
    const id = target.dataset.id;
    return this.#update((c) => (c.sys = c.sys.filter(([s]) => s !== id)));
  }

  static #onPick() {
    this.picking = !this.picking;
    this.render();
  }

  static #onAddSector() {
    const name = this.element.querySelector('input[name=sector]').value.trim();
    if (!name) return;
    const ids = Object.entries(systems())
      .filter(([, s]) => s.s === name)
      .map(([id]) => id);
    if (!ids.length) return ui.notifications.warn(fmt('Datapads.NoSuchSector', { name }));
    return this.#add(ids);
  }

  /** Adds what a player knows: their systems at their levels, their routes and markers. */
  static #onCopyPlayer() {
    const user = game.users.get(this.element.querySelector('select[name=player]')?.value);
    if (!user) return;
    const all = systems();
    return this.#update((c) => {
      for (const [id, level] of Object.entries(knowledgeOf(user))) {
        if (level < LEVELS.LOCATED || !all[id]) continue;
        const row = c.sys.find(([s]) => s === id);
        if (row) row[1] = Math.max(row[1], level);
        else c.sys.push([id, level]);
      }
      c.routes = [...new Set([...c.routes, ...Object.keys(knownSet(user, 'routes')).filter((id) => routes()[id])])];
      c.markers = [...new Set([...c.markers, ...Object.keys(knownSet(user, 'markers')).filter((id) => markers()[id])])];
    });
  }

  static #onClearSystems() {
    return this.#update((c) => (c.sys = []));
  }

  static async #onUnmake() {
    const confirmed = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Datapads.Unmake') },
      content: `<p>${esc(fmt('Datapads.UnmakeConfirm', { name: this.item.name }))}</p>`,
      rejectClose: false,
    });
    if (!confirmed) return;
    await clearDatapad(this.item);
    this.close();
  }
}
