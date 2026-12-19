// The galaxy map's search: type a name, pick a system, and the map flies to
// it. It searches what the galaxy layer shows this user, so players only
// find the systems they know; the GM finds them all. Famous moons find their
// system too (Nar Shaddaa finds Nal Hutta).

import { engine } from '../editor-window.js';
import { bodyLabel } from '../galaxy/systems.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

const MAX_RESULTS = 12;

/** Lowercase, without accents, words separated by single spaces. */
export function normalize(s) {
  return String(s ?? '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

/** How well normalized `key` matches normalized `q` (lower is better), or null. */
function rankOf(key, q) {
  if (key === q) return 0;
  if (key.startsWith(q)) return 1;
  if (key.includes(` ${q}`)) return 2;
  if (key.includes(q)) return 3;
  return null;
}

/**
 * The best matches for `query` among `items` ({key, name, tier, aliases?}):
 * the whole name, then its start, then the start of one of its words, then
 * anywhere; important systems first, then by name. `aliases` are other names
 * ([{key, name}]); a result found by one carries it as `via`.
 */
export function searchSystems(items, query, limit = MAX_RESULTS) {
  const q = normalize(query);
  if (!q) return [];
  const scored = [];
  for (const it of items) {
    let best = rankOf(it.key, q);
    let via = null;
    for (const alias of it.aliases ?? []) {
      const rank = rankOf(alias.key, q);
      if (rank !== null && (best === null || rank < best)) [best, via] = [rank, alias.name];
    }
    if (best !== null) scored.push([best, via ? { ...it, via } : it]);
  }
  scored.sort(([ra, a], [rb, b]) => ra - rb || a.tier - b.tier || a.name.localeCompare(b.name));
  return scored.slice(0, limit).map(([, it]) => it);
}

/** Other names by system name ({name: [names]}), loaded once from the generator. */
let aliases = null;
let aliasesLoading = null;

function loadAliases() {
  aliasesLoading ??= engine()
    .then((eng) => {
      aliases = eng.galaxyAliases();
      instance?.refresh();
    })
    .catch((err) => console.warn('swffg-galaxy | search aliases unavailable', err));
  return aliasesLoading;
}

/** A system's other names, as search keys: original and translated. */
function aliasesOf(name) {
  return (aliases?.[name] ?? []).flatMap((raw) => {
    const shown = bodyLabel(raw);
    const keys = new Set([normalize(raw), normalize(shown)]);
    return [...keys].map((key) => ({ key, name: shown }));
  });
}

let instance = null;

/** Opens the search (or brings it forward), on the galaxy scene only. */
export function openSystemSearch() {
  if (!canvas.swffgGalaxy?.view) return null;
  loadAliases();
  instance ??= new SystemSearch();
  if (instance.rendered) {
    instance.bringToFront();
    instance.focusInput();
  } else instance.render({ force: true });
  return instance;
}

export function closeSystemSearch() {
  instance?.close();
}

class SystemSearch extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    id: 'swffg-galaxy-search',
    classes: ['swffg-galaxy-search'],
    window: { title: 'SWFFG_GALAXY.Search.Title', icon: 'fas fa-magnifying-glass-location' },
    position: { width: 360, height: 'auto', left: 110, top: 70 },
  };

  #items = [];
  #order = null; // the layer's label order the items were built from
  #results = [];
  #active = 0;

  async _renderHTML() {
    return `<input type="search" name="query" placeholder="${esc(t('Search.Placeholder'))}" autocomplete="off" spellcheck="false">
      <ol class="results"></ol>
      <p class="empty" hidden>${esc(t('Search.NoMatch'))}</p>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    const input = this.element.querySelector('input');
    input.addEventListener('input', () => {
      this.#active = 0;
      this.#update();
    });
    input.addEventListener('keydown', (event) => this.#onKey(event));
    this.element.querySelector('.results').addEventListener('click', (event) => {
      const row = event.target.closest('[data-id]');
      if (row) this.#go(row.dataset.id);
    });
    this.#update();
    this.focusInput();
  }

  _onClose(options) {
    instance = null;
    super._onClose?.(options);
  }

  focusInput() {
    const input = this.element?.querySelector('input');
    input?.focus();
    input?.select();
  }

  /** Rebuilds the results (the other names have arrived). */
  refresh() {
    this.#order = null;
    if (this.rendered) this.#update();
  }

  /** What may be found: the systems the galaxy layer shows this user. */
  #source() {
    const view = canvas.swffgGalaxy?.view;
    if (!view) return [];
    if (this.#order !== view.order) {
      this.#order = view.order;
      this.#items = view.order.map((e) => ({
        id: e.id,
        name: e.sys.n,
        key: normalize(e.sys.n),
        aliases: aliasesOf(e.sys.n),
        tier: e.tier,
        sys: e.sys,
        level: e.level,
      }));
    }
    return this.#items;
  }

  #update() {
    const query = this.element.querySelector('input').value;
    this.#results = searchSystems(this.#source(), query);
    this.#active = Math.min(this.#active, Math.max(0, this.#results.length - 1));
    const gm = game.user.isGM;
    const rows = this.#results.map((it, i) => {
      const s = it.sys;
      const where = [s.s || t('Layer.NoSector'), t(`Regions.${s.r}`), s.g].map(esc).join(' · ');
      const unknown = gm && it.level < 1 ? `<em>${esc(t('Layer.KnownByNobody'))}</em>` : '';
      const via = it.via ? ` <small>(${esc(it.via)})</small>` : '';
      return `<li><button type="button" data-id="${esc(it.id)}" class="${i === this.#active ? 'active' : ''}"><strong>${esc(it.name)}${via}</strong><span>${where}</span>${unknown}</button></li>`;
    });
    this.element.querySelector('.results').innerHTML = rows.join('');
    this.element.querySelector('.empty').hidden = !(query.trim() && !this.#results.length);
    this.element.querySelector('.results .active')?.scrollIntoView({ block: 'nearest' });
  }

  #onKey(event) {
    const n = this.#results.length;
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        event.preventDefault();
        if (!n) return;
        this.#active = (this.#active + (event.key === 'ArrowDown' ? 1 : n - 1)) % n;
        this.#update();
        return;
      case 'Enter':
        event.preventDefault();
        if (n) this.#go(this.#results[this.#active].id);
        return;
      case 'Escape':
        // Keybindings are off while typing: Escape is handled here.
        event.preventDefault();
        event.stopPropagation();
        if (event.target.value) {
          event.target.value = '';
          this.#update();
        } else this.close();
    }
  }

  #go(id) {
    canvas.swffgGalaxy?.focusSystem(id);
    this.focusInput(); // ready for the next name
  }
}
