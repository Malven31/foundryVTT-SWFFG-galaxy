// Datapads: SWFFG gear items carrying galaxy knowledge, in their flags:
//   datapad = {sys: [[systemId, level]], routes: [routeIds],
//              markers: [markerIds], sectors: 1 (the borders of the sectors
//              of its systems)}
// The GM fills one (the "Datapad" button of a gear sheet's title bar).
// Anyone who can see the item (Observer on the character or the ship whose
// cargo holds it, or on the item itself) loads it into their own map, from
// the item sheet. Loading never lowers what they know.

import { MODULE } from '../constants.js';
import { openDatapadEditor } from '../apps/knowledge-editor.js';
import { knows, levelOf, setLevel, teach } from './knowledge.js';
import { markers } from './markers.js';
import { routes } from './routes.js';
import { sectorKey } from './sectors.js';
import { systems } from './store.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const fmt = (key, data) => game.i18n.format(`SWFFG_GALAXY.${key}`, data);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export const datapadOf = (item) => item?.flags?.[MODULE]?.datapad ?? null;
export const isDatapad = (item) => !!datapadOf(item);

/** What a datapad holds, leaving out what the galaxy no longer has. */
export function datapadContents(item) {
  const d = datapadOf(item) ?? {};
  const all = systems();
  const rs = routes();
  const ms = markers();
  return {
    sys: (d.sys ?? []).filter(([id]) => all[id]),
    routes: (d.routes ?? []).filter((id) => rs[id]),
    markers: (d.markers ?? []).filter((id) => ms[id]),
    sectors: !!d.sectors,
  };
}

/** Saves a datapad's contents (makes the item a datapad). GM. */
export function saveDatapad(item, c) {
  const data = { sys: c.sys.map(([id, level]) => [id, level]), routes: [...c.routes], markers: [...c.markers], sectors: c.sectors ? 1 : 0 };
  return item.update({ [`flags.${MODULE}.datapad`]: data });
}

/** The item is a plain item again. GM. */
export function clearDatapad(item) {
  return item.update({ [`flags.${MODULE}.-=datapad`]: null });
}

/** "1 system", "12 systems": `key` is the singular (System, Route, Marker, Sector). */
const count = (n, key) => fmt(`Datapads.Count.${n === 1 ? key : `${key}s`}`, { n });

/** A short list of what a datapad holds: "12 systems · 2 routes". */
export function datapadSummary(c) {
  const parts = [];
  if (c.sys.length) parts.push(count(c.sys.length, 'System'));
  if (c.routes.length) parts.push(count(c.routes.length, 'Route'));
  if (c.markers.length) parts.push(count(c.markers.length, 'Marker'));
  if (c.sectors && c.sys.length) parts.push(t('Datapads.Count.WithSectors'));
  return parts.join(' · ') || t('Datapads.Empty');
}

/** May this user load the datapad? Players who can see the item (not the GM, who knows everything). */
export const canLoad = (item, user = game.user) => !user.isGM && item.testUserPermission(user, 'OBSERVER');

/**
 * Loads a datapad into `user`'s map: raises their systems, teaches its routes,
 * markers and sectors. Returns what was new: {systems, routes, markers, sectors}.
 */
export async function loadDatapad(item, user = game.user) {
  const c = datapadContents(item);
  const all = systems();
  const byLevel = new Map();
  for (const [id, level] of c.sys) {
    if (level <= levelOf(user, id)) continue;
    if (!byLevel.has(level)) byLevel.set(level, []);
    byLevel.get(level).push(id);
  }
  for (const [level, ids] of byLevel) await setLevel([user], ids, level, { raise: true });
  const fresh = (field, keys) => [...new Set(keys)].filter((k) => k && !knows(user, field, k));
  const newRoutes = fresh('routes', c.routes);
  const newMarkers = fresh('markers', c.markers);
  const newSectors = c.sectors ? fresh('sectors', c.sys.map(([id]) => (all[id]?.s ? sectorKey(all[id].s) : null))) : [];
  await teach([user], 'routes', newRoutes);
  await teach([user], 'markers', newMarkers);
  await teach([user], 'sectors', newSectors);
  const raised = [...byLevel.values()].reduce((n, ids) => n + ids.length, 0);
  return { systems: raised, routes: newRoutes.length, markers: newMarkers.length, sectors: newSectors.length };
}

/** Loads a datapad for this user and says what it brought. */
async function loadAndTell(item) {
  const got = await loadDatapad(item);
  const parts = [
    [got.systems, 'System'],
    [got.routes, 'Route'],
    [got.markers, 'Marker'],
    [got.sectors, 'Sector'],
  ]
    .filter(([n]) => n)
    .map(([n, key]) => count(n, key));
  if (!parts.length) return ui.notifications.info(t('Datapads.NothingNew'));
  ui.notifications.info(fmt('Datapads.Loaded', { name: item.name, what: parts.join(', ') }));
}

export function registerDatapadHooks() {
  // The GM's "Datapad" button, in the title bar of gear sheets.
  Hooks.on('getItemSheetHeaderButtons', (sheet, buttons) => {
    const item = sheet.document ?? sheet.item;
    if (!game.user.isGM || item?.type !== 'gear') return;
    buttons.unshift({
      label: 'SWFFG_GALAXY.Datapads.Button',
      class: 'swffg-galaxy-datapad',
      icon: 'fas fa-tablet-screen-button',
      onclick: () => openDatapadEditor(item),
    });
  });
  // On a datapad's sheet: what it holds, and the button that loads it.
  Hooks.on('renderItemSheet', (sheet, html) => {
    const item = sheet.document ?? sheet.item;
    if (!isDatapad(item)) return;
    const root = html instanceof HTMLElement ? html : html?.[0];
    const form = root?.matches?.('form') ? root : root?.querySelector('form');
    if (!form || form.querySelector('.swffg-galaxy-datapad-block')) return;
    const c = datapadContents(item);
    const block = document.createElement('section');
    block.className = 'swffg-galaxy-datapad-block';
    block.innerHTML = `<i class="fas fa-tablet-screen-button"></i>
      <div class="summary"><strong>${esc(t('Datapads.Title'))}</strong><span>${esc(datapadSummary(c))}</span></div>
      ${canLoad(item) ? `<button type="button" data-load><i class="fas fa-download"></i> ${esc(t('Datapads.Load'))}</button>` : ''}
      ${game.user.isGM ? `<button type="button" data-edit><i class="fas fa-pen"></i> ${esc(t('Datapads.Edit'))}</button>` : ''}`;
    block.querySelector('[data-load]')?.addEventListener('click', () => loadAndTell(item));
    block.querySelector('[data-edit]')?.addEventListener('click', () => openDatapadEditor(item));
    const header = form.querySelector('.sheet-header');
    if (header) header.after(block);
    else form.prepend(block);
  });
}
