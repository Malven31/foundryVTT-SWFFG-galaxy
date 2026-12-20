// GM window to draw a hyperspace route: while it is open, clicking systems on
// the galaxy map adds them, in order, and the route is drawn as you go. Also
// edits an existing route (from the galaxy manager's route list).

import { routeName, routes, saveRoute } from '../galaxy/routes.js';
import { systems } from '../galaxy/store.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const DEFAULT_COLOR = 0x8fd0ff;
const hex = (n) => `#${(n ?? DEFAULT_COLOR).toString(16).padStart(6, '0')}`;

let instance = null;

/** Opens the editor for route `id`, or for a new route. GM. */
export function openRouteEditor(id = null) {
  if (!game.user.isGM) return null;
  if (instance && instance.routeId !== id) instance.close();
  instance ??= new RouteEditor(id);
  instance.render({ force: true });
  return instance;
}

class RouteEditor extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    id: 'swffg-galaxy-route-editor',
    classes: ['swffg-galaxy-route-editor'],
    window: { title: 'SWFFG_GALAXY.Routes.EditorTitle', icon: 'fas fa-route' },
    position: { width: 340, height: 'auto', left: 110, top: 70 },
    actions: {
      remove: RouteEditor.#onRemove,
      undo: RouteEditor.#onUndo,
      reverse: RouteEditor.#onReverse,
      save: RouteEditor.#onSave,
      cancel: RouteEditor.#onCancel,
    },
  };

  #hook = null;

  constructor(id) {
    super();
    this.routeId = id;
    const r = id ? routes()[id] : null;
    this.major = !!r?.major;
    this.draft = { n: r ? routeName(id, r) : '', sys: [...(r?.sys ?? [])], c: Number.isFinite(r?.c) ? r.c : null };
    this.shownName = this.draft.n; // a shipped route keeps its (translated) name unless the GM renames it
  }

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    // Clicks on systems build the route (and open no system window).
    this.#hook = Hooks.on('swffgGalaxy.systemClicked', (id) => {
      this.#add(id);
      return false;
    });
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    const root = this.element;
    root.querySelector('input[name=n]')?.addEventListener('input', (event) => (this.draft.n = event.target.value));
    root.querySelector('input[name=c]')?.addEventListener('input', (event) => {
      this.draft.c = parseInt(event.target.value.slice(1), 16);
      this.#show();
    });
    this.#show();
  }

  _onClose(options) {
    Hooks.off('swffgGalaxy.systemClicked', this.#hook);
    canvas.swffgGalaxy?.view?.setDraft(null);
    instance = null;
    super._onClose?.(options);
  }

  async _renderHTML() {
    const all = systems();
    const rows = this.draft.sys
      .map((id, i) => `<li><span>${esc(all[id]?.n ?? id)}</span><button type="button" class="icon fas fa-xmark" data-action="remove" data-index="${i}" data-tooltip="${esc(t('Routes.Remove'))}"></button></li>`)
      .join('');
    const name = this.major
      ? `<p class="route-name">${esc(this.draft.n)}</p>`
      : `<input type="text" name="n" value="${esc(this.draft.n)}" placeholder="${esc(t('Routes.NamePlaceholder'))}">`;
    return `
      <div class="form-group"><label>${esc(t('Routes.Name'))}</label>${name}</div>
      <div class="form-group"><label>${esc(t('Routes.Color'))}</label><input type="color" name="c" value="${hex(this.draft.c)}"></div>
      <p class="hint">${esc(t('Routes.ClickHint'))}</p>
      <ol class="route-systems">${rows || `<li class="empty">${esc(t('Routes.NoSystems'))}</li>`}</ol>
      <div class="route-tools">
        <button type="button" data-action="undo" ${this.draft.sys.length ? '' : 'disabled'}><i class="fas fa-rotate-left"></i> ${esc(t('Routes.Undo'))}</button>
        <button type="button" data-action="reverse" ${this.draft.sys.length > 1 ? '' : 'disabled'}><i class="fas fa-arrow-right-arrow-left"></i> ${esc(t('Routes.Reverse'))}</button>
      </div>
      <footer class="form-footer">
        <button type="button" data-action="save" ${this.draft.sys.length > 1 ? '' : 'disabled'}><i class="fas fa-check"></i> ${esc(t('Routes.Save'))}</button>
        <button type="button" data-action="cancel"><i class="fas fa-xmark"></i> ${esc(t('Routes.Cancel'))}</button>
      </footer>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  /** The draft on the galaxy map. */
  #show() {
    canvas.swffgGalaxy?.view?.setDraft({ id: this.routeId, sys: this.draft.sys, color: this.draft.c ?? DEFAULT_COLOR, name: this.draft.n });
  }

  #add(id) {
    if (this.draft.sys.at(-1) === id) return;
    this.draft.sys.push(id);
    this.render();
  }

  static #onRemove(_event, target) {
    this.draft.sys.splice(Number(target.dataset.index), 1);
    this.render();
  }

  static #onUndo() {
    this.draft.sys.pop();
    this.render();
  }

  static #onReverse() {
    this.draft.sys.reverse();
    this.render();
  }

  static async #onSave() {
    const name = this.draft.n.trim() || t('Routes.DefaultName');
    if (this.draft.sys.length < 2) return;
    const old = this.routeId ? routes()[this.routeId] : null;
    const keep = this.major || (!!old?.shipped && name === this.shownName);
    await saveRoute(this.routeId, { n: keep ? (old.n ?? '') : name, sys: this.draft.sys, c: this.draft.c, major: this.major, shipped: keep && !!old.shipped });
    ui.notifications.info(game.i18n.format('SWFFG_GALAXY.Routes.Saved', { name }));
    this.close();
  }

  static #onCancel() {
    this.close();
  }
}
