// GM dialog for one or more systems: who knows them, at which level, and the
// "important" mark (labelled first on the map). Opened by right-clicking a
// system on the galaxy layer.

import { LEVEL_KEYS } from '../constants.js';
import { isImportant, levelOf, players, setLevel } from '../galaxy/knowledge.js';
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
  const content = `
    <p class="swffg-galaxy-reveal-names">${esc(names.slice(0, 12).join(', '))}${names.length > 12 ? ' …' : ''}</p>
    <div class="form-group"><label>${esc(t('Reveal.AllPlayers'))}</label><select name="all">${keep}${options(-1)}</select></div>
    <hr>
    ${rows.join('') || `<p>${esc(t('Reveal.NoPlayers'))}</p>`}
    ${single ? `<hr><div class="form-group"><label>${esc(t('Reveal.Important'))}</label><input type="checkbox" name="important" ${important ? 'checked' : ''}></div><p class="hint">${esc(t('Reveal.ImportantHint'))}</p>` : ''}`;

  const data = await foundry.applications.api.DialogV2.prompt({
    window: { title: single ? names[0] : t('Reveal.Title'), icon: 'fas fa-eye' },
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
  if (single && !!data.important !== important) await updateSystems({ [ids[0]]: { imp: data.important ? 1 : 0 } });
}
