// GM window that fills a knowledge pack: systems with the level they reveal,
// routes, markers, and the borders of the systems' sectors. Two packs use it:
//   - a datapad (galaxy/datapads.js), in a gear item's flags;
//   - the world's common knowledge (galaxy/knowledge.js), in the galaxy's flags.
// Systems come from a name search, from the galaxy map (while "Pick on the
// map" is on, clicking a system adds or removes it), a whole sector, or what
// a player knows. Every change is saved at once.

import { LEVEL_KEYS, LEVELS } from '../constants.js';
import { clearDatapad, datapadContents, saveDatapad } from '../galaxy/datapads.js';
import {
  applyCommonKnowledge,
  commonEdited,
  commonPack,
  isImportant,
  knowledgeOf,
  knownSet,
  loadCommonKnowledge,
  players,
  saveCommonPack,
} from '../galaxy/knowledge.js';
import { markers } from '../galaxy/markers.js';
import { routeName, routes } from '../galaxy/routes.js';
import { CHANGED_HOOK, systems } from '../galaxy/store.js';
import { normalize, searchSystems } from './system-search.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const LEVELS_SHOWN = [LEVELS.LOCATED, LEVELS.CHARTED, LEVELS.DETAILED];

const confirm = (title, text) =>
  foundry.applications.api.DialogV2.confirm({ window: { title }, content: `<p>${esc(text)}</p>`, rejectClose: false });

const editors = new Map(); // target key -> editor

/**
 * Opens the editor of a knowledge pack (GM). `target`:
 *   key           - one window per key;
 *   title, icon, hint;
 *   read()        - the pack {sys: [[id, level]], routes, markers, sectors};
 *   write(pack)   - saves it;
 *   watch         - [[hook, (...args) => bool]]: re-render when true;
 *   closeOn       - [[hook, (...args) => bool]]: close when true;
 *   footer        - [{icon, label, run(editor), disabled()}].
 */
export function openKnowledgeEditor(target) {
  if (!game.user.isGM || !target) return null;
  let win = editors.get(target.key);
  if (!win) {
    win = new KnowledgeEditor(target);
    editors.set(target.key, win);
  }
  if (win.rendered) win.bringToFront();
  else win.render({ force: true });
  return win;
}

/** The datapad editor of a gear item. */
export function openDatapadEditor(item) {
  if (!item) return null;
  return openKnowledgeEditor({
    key: item.uuid,
    title: `${t('Datapads.Title')} : ${item.name}`,
    icon: 'fas fa-tablet-screen-button',
    hint: t('Datapads.Hint'),
    read: () => datapadContents(item),
    write: (pack) => saveDatapad(item, pack),
    watch: [['updateItem', (doc) => doc.uuid === item.uuid]],
    closeOn: [['deleteItem', (doc) => doc.uuid === item.uuid]],
    footer: [
      {
        icon: 'fas fa-ban',
        label: t('Datapads.Unmake'),
        run: async (win) => {
          if (!(await confirm(t('Datapads.Unmake'), fmt('Datapads.UnmakeConfirm', { name: item.name })))) return;
          await clearDatapad(item);
          win.close();
        },
      },
    ],
  });
}

/** The editor of the world's common knowledge. */
export async function openCommonEditor() {
  await loadCommonKnowledge();
  return openKnowledgeEditor({
    key: 'common',
    title: t('Common.Title'),
    icon: 'fas fa-users',
    hint: t('Common.Hint'),
    read: () => {
      const all = systems();
      const pack = commonPack();
      return { ...pack, sys: pack.sys.filter(([id]) => all[id]) };
    },
    write: (pack) => saveCommonPack(pack),
    watch: [[CHANGED_HOOK, (change) => !!change && ('common' in change || '-=common' in change || 'routes' in change || 'markers' in change)]],
    footer: [
      {
        icon: 'fas fa-rotate-left',
        label: t('Common.Reset'),
        disabled: () => !commonEdited(),
        run: async () => {
          if (await confirm(t('Common.Reset'), t('Common.ResetConfirm'))) await saveCommonPack(null);
        },
      },
      {
        icon: 'fas fa-users',
        label: t('Manager.CommonApply'),
        run: async () => {
          const changed = await applyCommonKnowledge(players(), systems(), routes());
          ui.notifications.info(fmt('Manager.CommonDone', { count: changed }));
        },
      },
    ],
  });
}

class KnowledgeEditor extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    classes: ['swffg-galaxy-datapad-editor'],
    window: { resizable: true },
    position: { width: 500, height: 'auto' },
    actions: {
      remove: KnowledgeEditor.#onRemove,
      pick: KnowledgeEditor.#onPick,
      addSector: KnowledgeEditor.#onAddSector,
      copyPlayer: KnowledgeEditor.#onCopyPlayer,
      clearSystems: KnowledgeEditor.#onClearSystems,
      footer: KnowledgeEditor.#onFooter,
    },
  };

  #hooks = [];
  #items = null; // search items
  picking = false;
  addLevel = LEVELS.CHARTED;

  constructor(target) {
    super({ id: `swffg-galaxy-knowledge-${target.key.replace(/[^\w-]/g, '-')}`, window: { icon: target.icon } });
    this.target = target;
  }

  get title() {
    return this.target.title;
  }

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    const on = (list, act) => (list ?? []).map(([hook, test]) => [hook, Hooks.on(hook, (...args) => test(...args) && act())]);
    this.#hooks = [
      ...on(this.target.watch, () => this.render()),
      ...on(this.target.closeOn, () => this.close()),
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
    editors.delete(this.target.key);
    super._onClose?.(options);
  }

  async _renderHTML() {
    const c = this.target.read();
    const all = systems();
    const levelOptions = (selected) =>
      LEVELS_SHOWN.map((l) => `<option value="${l}" ${l === selected ? 'selected' : ''}>${esc(t(`Levels.${LEVEL_KEYS[l]}`))}</option>`).join('');
    const shown = c.sys.filter(([id]) => all[id]);
    const rows = [...shown]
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
    const footer = (this.target.footer ?? [])
      .map((b, i) => `<button type="button" data-action="footer" data-index="${i}" ${b.disabled?.() ? 'disabled' : ''}><i class="${b.icon}"></i> ${esc(b.label)}</button>`)
      .join('');
    return `
      <p class="hint">${esc(this.target.hint)}</p>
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
        <legend>${esc(fmt('Datapads.Systems', { n: shown.length }))}</legend>
        <ul>${rows || `<li class="empty">${esc(t('Datapads.NoSystems'))}</li>`}</ul>
        ${shown.length ? `<button type="button" data-action="clearSystems"><i class="fas fa-trash"></i> ${esc(t('Datapads.ClearSystems'))}</button>` : ''}
        <label class="checkbox"><input type="checkbox" name="sectors" ${c.sectors ? 'checked' : ''}> ${esc(t('Datapads.IncludeSectors'))}</label>
      </fieldset>
      <fieldset class="routes"><legend>${esc(t('Datapads.Routes'))}</legend>${routeRows || `<p class="hint">${esc(t('Datapads.NoRoutes'))}</p>`}</fieldset>
      <fieldset class="markers"><legend>${esc(t('Datapads.Markers'))}</legend>${markerRows || `<p class="hint">${esc(t('Datapads.NoMarkers'))}</p>`}</fieldset>
      ${footer ? `<footer class="form-footer">${footer}</footer>` : ''}`;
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
    const c = this.target.read();
    const copy = { sys: c.sys.map(([id, level]) => [id, level]), routes: [...c.routes], markers: [...c.markers], sectors: c.sectors };
    change(copy);
    return this.target.write(copy);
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
    const has = this.target.read().sys.some(([s]) => s === id);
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

  static async #onClearSystems() {
    if (!(await confirm(t('Datapads.ClearSystems'), t('Datapads.ClearConfirm')))) return;
    return this.#update((c) => (c.sys = []));
  }

  static #onFooter(_event, target) {
    return this.target.footer?.[Number(target.dataset.index)]?.run(this);
  }
}
