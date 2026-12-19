// GM dialog for one or more systems: who knows them, at which level, and the
// "important" mark (labelled first on the map). For one system, also its
// sector (which the GM may change, for homebrew sectors) and who knows that
// sector's borders, and who knows each hyperspace route through it. Opened by
// Ctrl + right-clicking a system on the galaxy layer.

import { LEVEL_KEYS } from '../constants.js';
import { isImportant, knows, levelOf, players, setLevel, teach } from '../galaxy/knowledge.js';
import { routeName, routesThrough } from '../galaxy/routes.js';
import { sectorKey } from '../galaxy/sectors.js';
import { systems as galaxySystems, updateSystems } from '../galaxy/store.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export async function openRevealDialog(ids) {
  if (!game.user.isGM) return;
  const all = galaxySystems();
  ids = ids.filter((id) => all[id]);
  if (!ids.length) return;
  const users = players();
  const single = ids.length === 1;
  const options = (selected) =>
    LEVEL_KEYS.map((k, i) => `<option value="${i}" ${i === selected ? 'selected' : ''}>${esc(t(`Levels.${k}`))}</option>`).join('');
  const keep = `<option value="">${esc(t('Reveal.NoChange'))}</option>`;
  const rows = users.map((u) => {
    const level = single ? levelOf(u, ids[0]) : -1;
    return `<div class="form-group"><label>${esc(u.name)}</label><select name="user-${u.id}">${single ? '' : keep}${options(level)}</select></div>`;
  });
  const names = ids.map((id) => all[id].n);
  const important = single && isImportant(ids[0], all[ids[0]]);

  // One system: its sector and its routes, with a checkbox per player.
  const sector = single ? (all[ids[0]].s ?? '') : '';
  const sKey = sector ? sectorKey(sector) : null;
  const through = single ? routesThrough(ids[0]) : [];
  const checks = (prefix, on) =>
    users.map((u) => `<label class="checkbox"><input type="checkbox" name="${prefix}-${u.id}" ${on(u) ? 'checked' : ''}> ${esc(u.name)}</label>`).join('');
  let extra = '';
  if (single) {
    const sectors = [...new Set(Object.values(all).map((s) => s.s).filter(Boolean))].sort((a, b) => a.localeCompare(b));
    extra += `<fieldset class="sector"><legend>${esc(t('Reveal.Sector'))}</legend>
      <div class="form-group"><label>${esc(t('Reveal.SectorName'))}</label><input type="text" name="sector" value="${esc(sector)}" list="swffg-galaxy-reveal-sectors" placeholder="${esc(t('Layer.NoSector'))}"></div>
      <datalist id="swffg-galaxy-reveal-sectors">${sectors.map((s) => `<option value="${esc(s)}"></option>`).join('')}</datalist>
      <p class="hint">${esc(t('Reveal.SectorHint'))}</p>
      ${sKey && users.length ? `<p class="label">${esc(t('Reveal.SectorKnown'))}</p><div class="players">${checks('sector', (u) => knows(u, 'sectors', sKey))}</div>` : ''}
    </fieldset>`;
    for (const [id, route] of through) {
      extra += `<fieldset class="route"><legend><i class="fas fa-route"></i> ${esc(routeName(id, route))}</legend>
        ${users.length ? `<div class="players">${checks(`route-${id}`, (u) => knows(u, 'routes', id))}</div>` : ''}
      </fieldset>`;
    }
  }

  const content = `
    <p class="swffg-galaxy-reveal-names">${esc(names.slice(0, 12).join(', '))}${names.length > 12 ? ' …' : ''}</p>
    <div class="form-group"><label>${esc(t('Reveal.AllPlayers'))}</label><select name="all">${keep}${options(-1)}</select></div>
    <hr>
    ${rows.join('') || `<p>${esc(t('Reveal.NoPlayers'))}</p>`}
    ${single ? `<hr><div class="form-group"><label>${esc(t('Reveal.Important'))}</label><input type="checkbox" name="important" ${important ? 'checked' : ''}></div><p class="hint">${esc(t('Reveal.ImportantHint'))}</p>` : ''}
    ${extra}`;

  const data = await foundry.applications.api.DialogV2.prompt({
    window: { title: single ? names[0] : t('Reveal.Title'), icon: 'fas fa-eye' },
    classes: ['swffg-galaxy-reveal'],
    position: { width: 420 },
    content,
    ok: { label: t('Reveal.Apply'), icon: 'fas fa-check', callback: (event, button) => new FormDataExtended(button.form).object },
    rejectClose: false,
  });
  if (!data) return;

  // "All players" wins over the rows; otherwise each row applies.
  const forAll = data.all === '' || data.all == null ? null : Number(data.all);
  const byLevel = new Map();
  for (const u of users) {
    const row = data[`user-${u.id}`];
    const level = forAll ?? (row === '' || row == null ? null : Number(row));
    if (level === null) continue;
    if (!byLevel.has(level)) byLevel.set(level, []);
    byLevel.get(level).push(u);
  }
  for (const [level, list] of byLevel) await setLevel(list, ids, level);
  if (!single) return;
  const id = ids[0];
  if (!!data.important !== important) await updateSystems({ [id]: { imp: data.important ? 1 : 0 } });

  // Who knows the sector and the routes (the checkboxes are for the sector shown).
  const apply = async (field, key, prefix) => {
    const learn = users.filter((u) => data[`${prefix}-${u.id}`] && !knows(u, field, key));
    const forget = users.filter((u) => !data[`${prefix}-${u.id}`] && knows(u, field, key));
    if (learn.length) await teach(learn, field, [key]);
    if (forget.length) await teach(forget, field, [key], { forget: true });
  };
  if (sKey) await apply('sectors', sKey, 'sector');
  for (const [routeId] of through) await apply('routes', routeId, `route-${routeId}`);
  const newSector = String(data.sector ?? '').trim();
  if (newSector !== sector) await updateSystems({ [id]: { s: newSector || null } });
}
