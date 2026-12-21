// "View as a player" (GM, this client only): the galaxy map, the ships' name
// plates and the system windows show what one player sees, to check a reveal
// before the players do. Nothing is saved; a reload ends it. Foundry itself
// still shows the GM hidden tokens (faded).
//
// The players' map (GM, this client, kept across reloads): the galaxy map
// shows only what the players know between them, each system at the best
// level any of them has, as they would see it; the system windows, hover
// cards and tools stay the GM's. Viewing as a player wins while it lasts.

import { MODULE } from '../constants.js';
import { players } from './knowledge.js';

/** Fired (Hooks.callAll) with the user viewed as, or null back to the GM view; also when the players' map is turned on or off. */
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

/** Does the GM's galaxy map show only what the players know between them? */
export const playersMap = () => gmView() && !!game.settings.get(MODULE, 'playersMap');

/** Turns the players' map on or off (this client). GM. */
export function setPlayersMap(on) {
  if (!game.user.isGM) return;
  return game.settings.set(MODULE, 'playersMap', !!on);
}

/** Registers the players' map switch (at init). */
export function registerViewSettings() {
  game.settings.register(MODULE, 'playersMap', {
    scope: 'client',
    config: false,
    type: Boolean,
    default: false,
    onChange: (on) => {
      // Asking for the players' map ends viewing as one player.
      if (on) viewing = null;
      showBanner();
      // The galaxy controls' switch follows (also when turned off from the banner).
      if (canvas?.ready && ui.controls) ui.controls.initialize();
      Hooks.callAll(VIEW_HOOK, viewAs());
    },
  });
  Hooks.on('canvasReady', () => showBanner());
}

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

/**
 * While viewing as a player, or on the galaxy scene with the players' map: a
 * banner, with the way back to the GM's view.
 */
function showBanner() {
  document.getElementById('swffg-galaxy-viewas')?.remove();
  const user = viewAs();
  const party = !user && playersMap() && canvas?.scene?.flags?.[MODULE]?.galaxyScene === true;
  if (!user && !party) return;
  const el = document.createElement('div');
  el.id = 'swffg-galaxy-viewas';
  el.innerHTML = user
    ? `<i class="fas fa-user-secret"></i>
    <span>${esc(game.i18n.format('SWFFG_GALAXY.ViewAs.Banner', { name: user.name }))}</span>
    <button type="button"><i class="fas fa-eye"></i> ${esc(t('ViewAs.Back'))}</button>`
    : `<i class="fas fa-users"></i>
    <span>${esc(t('PlayersMap.Banner'))}</span>
    <button type="button"><i class="fas fa-eye"></i> ${esc(t('PlayersMap.Back'))}</button>`;
  el.querySelector('button').addEventListener('click', () => (user ? setViewAs(null) : setPlayersMap(false)));
  document.body.append(el);
}
