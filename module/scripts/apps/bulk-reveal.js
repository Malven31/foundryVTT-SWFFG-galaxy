// GM window to reveal many systems at once: a region, a sector, a hyperspace
// route, or every system within a distance of one, to chosen players, at a
// level. It only raises by default (nobody forgets); "Unknown" makes them
// forget. With a route or a sector, the players can also learn the route or
// the sector's borders. The count of systems follows the form.

import { LEVEL_KEYS, LEVELS, REGIONS } from '../constants.js';
import { players, setLevel, teach } from '../galaxy/knowledge.js';
import { routeName, routes } from '../galaxy/routes.js';
import { sectorKey } from '../galaxy/sectors.js';
import { systems } from '../galaxy/store.js';
import { frozenPage, PICTURE_SECONDS } from '../galaxy/systems.js';
import { normalize, searchSystems } from './system-search.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

const LY_PER_SQUARE = 5000;
const MANY = 50; // charting more systems than this asks first (they are saved and drawn)
const CRITERIA = ['region', 'sector', 'route', 'distance'];

let instance = null;

/** Opens the bulk reveal window. GM. */
export function openBulkReveal() {
  if (!game.user.isGM) return null;
  instance ??= new BulkReveal();
  return instance.render({ force: true });
}

class BulkReveal extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    id: 'swffg-galaxy-bulk-reveal',
    classes: ['swffg-galaxy-bulk'],
    window: { title: 'SWFFG_GALAXY.Bulk.Title', icon: 'fas fa-eye', resizable: true },
    position: { width: 460, height: 'auto' },
    actions: { apply: BulkReveal.#onApply },
  };

  state = { by: 'region', region: 'core', sector: '', route: '', center: '', radius: LY_PER_SQUARE, level: LEVELS.LOCATED, raise: true, alsoTeach: true, users: null };
  #items = null; // search items, for the center system

  async _renderHTML() {
    const s = this.state;
    const all = systems();
    const users = players();
    s.users ??= users.map((u) => u.id);
    const option = (value, label, selected) => `<option value="${esc(value)}" ${selected ? 'selected' : ''}>${esc(label)}</option>`;
    const sectors = [...new Set(Object.values(all).map((x) => x.s).filter(Boolean))].sort((a, b) => a.localeCompare(b));
    const routeList = Object.entries(routes()).sort(([a, ra], [b, rb]) => routeName(a, ra).localeCompare(routeName(b, rb)));
    if (!s.route && routeList.length) s.route = routeList[0][0];
    const levels = [LEVELS.LOCATED, LEVELS.CHARTED, LEVELS.DETAILED, LEVELS.UNKNOWN];
    const playerBoxes = users.length
      ? users.map((u) => `<label class="checkbox"><input type="checkbox" name="user" value="${u.id}" ${s.users.includes(u.id) ? 'checked' : ''}> ${esc(u.name)}</label>`).join('')
      : `<p class="hint">${esc(t('Reveal.NoPlayers'))}</p>`;
    return `
      <p class="hint">${esc(t('Bulk.Hint'))}</p>
      <fieldset>
        <legend>${esc(t('Bulk.Which'))}</legend>
        <div class="form-group"><label>${esc(t('Bulk.By'))}</label><select name="by">${CRITERIA.map((c) => option(c, t(`Bulk.Criteria.${c}`), s.by === c)).join('')}</select></div>
        <div class="form-group by-region"><label>${esc(t('Bulk.Criteria.region'))}</label><select name="region">${REGIONS.map((r) => option(r, t(`Regions.${r}`), s.region === r)).join('')}</select></div>
        <div class="form-group by-sector"><label>${esc(t('Bulk.Criteria.sector'))}</label><input type="text" name="sector" value="${esc(s.sector)}" list="swffg-galaxy-bulk-sectors"><datalist id="swffg-galaxy-bulk-sectors">${sectors.map((x) => `<option value="${esc(x)}"></option>`).join('')}</datalist></div>
        <div class="form-group by-route"><label>${esc(t('Bulk.Criteria.route'))}</label><select name="route">${routeList.map(([id, r]) => option(id, routeName(id, r), s.route === id)).join('')}</select></div>
        <div class="form-group by-distance"><label>${esc(t('Bulk.Center'))}</label><input type="text" name="center" value="${esc(s.center)}" placeholder="${esc(t('Search.Placeholder'))}" autocomplete="off"></div>
        <div class="form-group by-distance"><label>${esc(t('Bulk.Radius'))}</label><input type="number" name="radius" value="${s.radius}" min="0" step="500"></div>
        <label class="checkbox by-route by-sector"><input type="checkbox" name="alsoTeach" ${s.alsoTeach ? 'checked' : ''}> <span class="teach-label"></span></label>
        <p class="count"></p>
      </fieldset>
      <fieldset>
        <legend>${esc(t('Bulk.How'))}</legend>
        <div class="form-group"><label>${esc(t('Bulk.Level'))}</label><select name="level">${levels.map((l) => option(l, t(l === LEVELS.UNKNOWN ? 'Bulk.Forget' : `Levels.${LEVEL_KEYS[l]}`), s.level === l)).join('')}</select></div>
        <label class="checkbox raise"><input type="checkbox" name="raise" ${s.raise ? 'checked' : ''}> ${esc(t('Bulk.RaiseOnly'))}</label>
        <div class="players">${playerBoxes}</div>
      </fieldset>
      <footer class="form-footer"><button type="button" data-action="apply"><i class="fas fa-check"></i> ${esc(t('Reveal.Apply'))}</button></footer>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    const root = this.element;
    const read = () => {
      const s = this.state;
      const value = (name) => root.querySelector(`[name=${name}]`)?.value ?? '';
      const checked = (name) => !!root.querySelector(`[name=${name}]`)?.checked;
      s.by = value('by');
      s.region = value('region');
      s.sector = value('sector').trim();
      s.route = value('route');
      s.center = value('center').trim();
      s.radius = Math.max(0, Number(value('radius')) || 0);
      s.level = Number(value('level'));
      s.raise = checked('raise');
      s.alsoTeach = checked('alsoTeach');
      s.users = [...root.querySelectorAll('[name=user]:checked')].map((el) => el.value);
      this.#show();
    };
    root.addEventListener('input', read);
    root.addEventListener('change', read);
    this.#show();
  }

  /** Shows the fields of the chosen criterion and the count. */
  #show() {
    const root = this.element;
    const s = this.state;
    for (const el of root.querySelectorAll('[class*="by-"]')) el.hidden = !el.classList.contains(`by-${s.by}`);
    const label = root.querySelector('.teach-label');
    if (label) label.textContent = t(s.by === 'route' ? (s.level ? 'Bulk.TeachRoute' : 'Bulk.ForgetRoute') : s.level ? 'Bulk.TeachSector' : 'Bulk.ForgetSector');
    // Forgetting always lowers.
    root.querySelector('.raise').hidden = s.level === LEVELS.UNKNOWN;
    const { ids, center } = this.#selection();
    const parts = [!ids.length ? t('Bulk.CountNone') : ids.length === 1 ? t('Bulk.CountOne') : fmt('Bulk.Count', { n: ids.length.toLocaleString() })];
    if (s.by === 'distance') parts.push(center ? fmt('Bulk.Around', { name: systems()[center].n, ly: s.radius.toLocaleString() }) : t('Bulk.NoCenter'));
    root.querySelector('.count').textContent = parts.join(' · ');
  }

  /** The system named like `query` (exact name first, else the best match), or null. */
  #resolve(query) {
    if (!query) return null;
    const all = systems();
    this.#items ??= Object.entries(all).map(([id, x]) => ({ id, name: x.n, key: normalize(x.n), tier: 0, sys: x }));
    const key = normalize(query);
    return this.#items.find((it) => it.key === key)?.id ?? searchSystems(this.#items, query, 1)[0]?.id ?? null;
  }

  /** The systems the form picks: {ids, center}. */
  #selection() {
    const s = this.state;
    const all = systems();
    const entries = Object.entries(all);
    switch (s.by) {
      case 'region':
        return { ids: entries.filter(([, x]) => x.r === s.region).map(([id]) => id) };
      case 'sector': {
        const key = sectorKey(s.sector);
        return { ids: key ? entries.filter(([, x]) => x.s && sectorKey(x.s) === key).map(([id]) => id) : [] };
      }
      case 'route':
        return { ids: [...new Set(routes()[s.route]?.sys ?? [])].filter((id) => all[id]) };
      case 'distance': {
        const center = this.#resolve(s.center);
        if (!center) return { ids: [], center: null };
        const c = all[center];
        const r = s.radius / LY_PER_SQUARE;
        return { ids: entries.filter(([, x]) => Math.hypot(x.x - c.x, x.y - c.y) <= r).map(([id]) => id), center };
      }
      default:
        return { ids: [] };
    }
  }

  static async #onApply(_event, button) {
    const s = this.state;
    const users = s.users.map((id) => game.users.get(id)).filter(Boolean);
    if (!users.length) return ui.notifications.warn(t('Bulk.NoUsers'));
    const { ids } = this.#selection();
    if (!ids.length) return ui.notifications.warn(t('Bulk.NoSystems'));
    // Charted systems are saved and drawn by the active GM's client: a lot of them takes a while.
    if (s.level >= LEVELS.CHARTED) {
      const fresh = ids.filter((id) => !frozenPage(id)).length;
      if (fresh > MANY) {
        const minutes = Math.ceil((fresh * PICTURE_SECONDS) / 60);
        const ok = await foundry.applications.api.DialogV2.confirm({
          window: { title: t('Bulk.Title') },
          content: `<p>${esc(fmt('Bulk.ManyConfirm', { n: fresh.toLocaleString(), minutes }))}</p>`,
          rejectClose: false,
        });
        if (!ok) return;
      }
    }
    button.disabled = true;
    try {
      const forget = s.level === LEVELS.UNKNOWN;
      let changed = await setLevel(users, ids, s.level, { raise: !forget && s.raise });
      if (s.alsoTeach && s.by === 'route' && s.route) changed = Math.max(changed, await teach(users, 'routes', [s.route], { forget }));
      if (s.alsoTeach && s.by === 'sector' && sectorKey(s.sector)) changed = Math.max(changed, await teach(users, 'sectors', [sectorKey(s.sector)], { forget }));
      ui.notifications.info(fmt('Bulk.Done', { n: ids.length.toLocaleString(), players: changed }));
    } finally {
      button.disabled = false;
    }
  }
}
