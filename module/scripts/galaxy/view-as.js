// "View as a player" (GM, this client only): the galaxy map, the ships' name
// plates and the system windows show what one player sees, to check a reveal
// before the players do. Nothing is saved; a reload ends it. Foundry itself
// still shows the GM hidden tokens (faded).

import { players } from './knowledge.js';

/** Fired (Hooks.callAll) with the user viewed as, or null back to the GM view. */
export const VIEW_HOOK = 'swffgGalaxy.viewAs';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

let viewing = null; // user id

/** The player the GM views the galaxy as, or null. */
export function viewAs() {
  if (!viewing || !game.user?.isGM) return null;
  return game.users.get(viewing) ?? null;
}

/** Whose knowledge the views show: the player viewed as, else this user. */
export const viewer = () => viewAs() ?? game.user;

/** Does this client show the GM's view (everything, and the GM's tools)? */
export const gmView = () => !!game.user?.isGM && !viewAs();

/** Views the galaxy as player `userId` (null: back to the GM view). GM. */
export function setViewAs(userId) {
  const user = userId ? game.users.get(userId) : null;
  const next = game.user.isGM && user && !user.isGM ? user.id : null;
  if (next === viewing) return;
  viewing = next;
  showBanner();
  Hooks.callAll(VIEW_HOOK, viewAs());
}

/** Asks the GM which player to view as. */
export async function chooseViewAs() {
  if (!game.user.isGM) return;
  const users = players();
  if (!users.length) return ui.notifications.warn(t('ViewAs.NoPlayers'));
  const options = [
    `<option value="">${esc(t('ViewAs.Gm'))}</option>`,
    ...users.map((u) => `<option value="${u.id}" ${u.id === viewing ? 'selected' : ''}>${esc(u.name)}</option>`),
  ].join('');
  const id = await foundry.applications.api.DialogV2.prompt({
    window: { title: t('ViewAs.Title'), icon: 'fas fa-user-secret' },
    classes: ['swffg-galaxy-viewas-dialog'],
    content: `<p class="hint">${esc(t('ViewAs.Hint'))}</p>
      <div class="form-group"><label>${esc(t('ViewAs.Player'))}</label><select name="user">${options}</select></div>`,
    ok: { label: t('ViewAs.Apply'), icon: 'fas fa-check', callback: (event, button) => button.form.elements.user.value },
    rejectClose: false,
  });
  if (id === null || id === undefined) return;
  setViewAs(id || null);
}

/** While viewing as a player: a banner, with the way back to the GM view. */
function showBanner() {
  document.getElementById('swffg-galaxy-viewas')?.remove();
  const user = viewAs();
  if (!user) return;
  const el = document.createElement('div');
  el.id = 'swffg-galaxy-viewas';
  el.innerHTML = `<i class="fas fa-user-secret"></i>
    <span>${esc(game.i18n.format('SWFFG_GALAXY.ViewAs.Banner', { name: user.name }))}</span>
    <button type="button"><i class="fas fa-eye"></i> ${esc(t('ViewAs.Back'))}</button>`;
  el.querySelector('button').addEventListener('click', () => setViewAs(null));
  document.body.append(el);
}
