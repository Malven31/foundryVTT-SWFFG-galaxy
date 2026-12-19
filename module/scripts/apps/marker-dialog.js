// GM form for a galaxy marker: name, kind, icon, text, linked journal, and
// who sees it. Opened with the "markers" tool of the galaxy layer (click to
// create, click a marker to edit) and from a system window's marker list.

import { knows, players, teach } from '../galaxy/knowledge.js';
import { MARKER_KINDS, deleteMarker, markers, saveMarker } from '../galaxy/markers.js';
import { systems } from '../galaxy/store.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
// v12's FilePicker is a global; later versions move it.
const FilePickerClass = () => foundry.applications?.apps?.FilePicker?.implementation ?? FilePicker;

/**
 * Opens the form for marker `id`, or for a new one on system `sys` or at
 * grid point `at` ({x, y}). Resolves once saved, deleted or closed.
 */
export async function openMarkerDialog({ id = null, sys = null, at = null } = {}) {
  if (!game.user.isGM) return;
  const old = id ? markers()[id] : null;
  if (id && !old) return;
  const m = old ?? { k: 'objective', n: '', sys, x: at?.x, y: at?.y };
  const users = players();
  const where = m.sys ? systems()[m.sys]?.n : null;
  const kinds = Object.keys(MARKER_KINDS)
    .map((k) => `<option value="${k}" ${k === m.k ? 'selected' : ''}>${esc(t(`Markers.Kinds.${k}`))}</option>`)
    .join('');
  const who = users
    .map((u) => `<label class="checkbox"><input type="checkbox" name="user-${u.id}" ${id && knows(u, 'markers', id) ? 'checked' : ''}> ${esc(u.name)}</label>`)
    .join('');
  const content = `
    ${where ? `<p class="hint">${esc(game.i18n.format('SWFFG_GALAXY.Markers.OnSystem', { name: where }))}</p>` : ''}
    <div class="form-group"><label>${esc(t('Markers.Name'))}</label><input type="text" name="n" value="${esc(m.n)}" autofocus></div>
    <div class="form-group"><label>${esc(t('Markers.Kind'))}</label><select name="k">${kinds}</select></div>
    <div class="form-group"><label>${esc(t('Markers.Icon'))}</label>
      <div class="form-fields"><input type="text" name="img" value="${esc(m.img ?? '')}" placeholder="${esc(t('Markers.IconDefault'))}"><button type="button" class="icon fas fa-file-import" data-pick="img" data-tooltip="${esc(t('Markers.Browse'))}"></button></div></div>
    <div class="form-group stacked"><label>${esc(t('Markers.Text'))}</label><textarea name="d" rows="3">${esc(m.d ?? '')}</textarea></div>
    <div class="form-group"><label>${esc(t('Markers.Journal'))}</label>
      <div class="form-fields"><input type="text" name="j" value="${esc(m.j ?? '')}" placeholder="${esc(t('Markers.JournalDrop'))}"></div></div>
    <fieldset><legend>${esc(t('Markers.Visible'))}</legend>
      <label class="checkbox"><input type="checkbox" name="all" ${m.all ? 'checked' : ''}> ${esc(t('Markers.AllPlayers'))}</label>
      ${who || `<p class="hint">${esc(t('Reveal.NoPlayers'))}</p>`}
    </fieldset>`;

  const buttons = [{ action: 'save', label: t('Markers.Save'), icon: 'fas fa-check', default: true, callback: (event, button) => new FormDataExtended(button.form).object }];
  if (id) buttons.push({ action: 'delete', label: t('Markers.Delete'), icon: 'fas fa-trash', callback: () => 'delete' });
  const result = await foundry.applications.api.DialogV2.wait({
    window: { title: t(id ? 'Markers.Edit' : 'Markers.New'), icon: 'fas fa-location-dot' },
    classes: ['swffg-galaxy-marker-dialog'],
    position: { width: 440 },
    content,
    buttons,
    rejectClose: false,
    render: (_event, element) => wireForm(element),
  });
  if (!result) return;
  if (result === 'delete') {
    const confirmed = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Markers.Delete') },
      content: `<p>${esc(game.i18n.format('SWFFG_GALAXY.Markers.DeleteConfirm', { name: m.n }))}</p>`,
      rejectClose: false,
    });
    if (confirmed) await deleteMarker(id);
    return;
  }
  const name = String(result.n ?? '').trim() || t(`Markers.Kinds.${result.k}`);
  const saved = await saveMarker(id, {
    k: result.k,
    n: name,
    d: String(result.d ?? '').trim(),
    sys: m.sys ?? null,
    x: m.sys ? null : m.x,
    y: m.sys ? null : m.y,
    img: String(result.img ?? '').trim(),
    j: String(result.j ?? '').trim(),
    all: result.all ? 1 : 0,
  });
  if (!saved) return;
  await teach(users.filter((u) => result[`user-${u.id}`]), 'markers', [saved]);
  await teach(users.filter((u) => !result[`user-${u.id}`]), 'markers', [saved], { forget: true });
}

/** The icon picker and the journal drop zone. */
function wireForm(element) {
  element.querySelector('[data-pick=img]')?.addEventListener('click', () => {
    const input = element.querySelector('input[name=img]');
    const FP = FilePickerClass();
    new FP({ type: 'image', current: input.value, callback: (path) => (input.value = path) }).browse();
  });
  const drop = element.querySelector('input[name=j]');
  drop?.addEventListener('dragover', (event) => event.preventDefault());
  drop?.addEventListener('drop', (event) => {
    event.preventDefault();
    const data = TextEditor.getDragEventData(event);
    if (['JournalEntry', 'JournalEntryPage'].includes(data?.type) && data.uuid) drop.value = data.uuid;
    else ui.notifications.warn(t('Markers.JournalOnly'));
  });
}
