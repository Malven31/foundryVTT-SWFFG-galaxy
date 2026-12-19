// Markers on the galaxy map: objectives, waypoints, dangers, rumours or any
// icon, on a system or anywhere. Stored in the galaxy journal's flags
// `markers`:
//   {[id]: {k: kind, n: name, d?: text, sys?: system id (follows it),
//           x?, y? (grid squares, free markers), img?: custom icon,
//           j?: linked journal entry or page (uuid), all?: 1 shown to all}}
// Players see the markers shown to all, and those in their knowledge
// (knowledge.js, 'markers'): the GM's choice, or loaded from a datapad.

import { MODULE } from '../constants.js';
import { knows } from './knowledge.js';
import { galaxyEntry, systems } from './store.js';

/** Marker kinds: their icon and color. "custom" uses the marker's own image. */
export const MARKER_KINDS = {
  objective: { icon: 'icons/svg/target.svg', color: 0xffc94d },
  waypoint: { icon: 'icons/svg/direction.svg', color: 0x6fd3ff },
  danger: { icon: 'icons/svg/hazard.svg', color: 0xff5c5c },
  rumour: { icon: 'icons/svg/cowled.svg', color: 0xc69cff },
  custom: { icon: 'icons/svg/book.svg', color: 0xffffff },
};

/** All markers, keyed by id (the live flag object: do not mutate). */
export function markers() {
  return galaxyEntry()?.flags?.[MODULE]?.markers ?? {};
}

export const markerIcon = (m) => m.img || (MARKER_KINDS[m.k] ?? MARKER_KINDS.objective).icon;

/** The icon's tint: a custom image keeps its own colors. */
export const markerTint = (m) => (m.img ? 0xffffff : (MARKER_KINDS[m.k] ?? MARKER_KINDS.objective).color);

/** Does `user` see marker `id`? */
export const canSee = (user, id, m) => !!user?.isGM || !!m?.all || knows(user, 'markers', id);

/** Where a marker stands, in grid squares: its system's place, or its own. Null when its system is gone. */
export function markerPlace(m, all = systems()) {
  if (m.sys) {
    const s = all[m.sys];
    return s ? { x: s.x, y: s.y } : null;
  }
  return Number.isFinite(m.x) && Number.isFinite(m.y) ? { x: m.x, y: m.y } : null;
}

/** The markers on system `sysId` that `user` sees: [[id, marker]], by name. */
export function markersOn(sysId, user = game.user) {
  return Object.entries(markers())
    .filter(([id, m]) => m.sys === sysId && canSee(user, id, m))
    .sort(([, a], [, b]) => (a.n ?? '').localeCompare(b.n ?? ''));
}

/** Saves marker `id` (a new id when null), replacing it whole. Returns the id. GM. */
export async function saveMarker(id, marker) {
  const entry = galaxyEntry();
  if (!entry) return null;
  id ??= foundry.utils.randomID();
  const fields = ['k', 'n', 'd', 'sys', 'x', 'y', 'img', 'j', 'all'];
  const old = markers()[id] ?? {};
  const update = {};
  for (const f of fields) {
    const v = marker[f];
    if (v === undefined || v === null || v === '' || v === false) {
      if (f in old) update[`flags.${MODULE}.markers.${id}.-=${f}`] = null;
    } else update[`flags.${MODULE}.markers.${id}.${f}`] = v;
  }
  await entry.update(update);
  return id;
}

/** Moves marker `id` onto system `sysId`, or to free grid point (x, y). GM. */
export function moveMarker(id, { sys = null, x = null, y = null }) {
  const m = markers()[id];
  if (!m) return null;
  return saveMarker(id, { ...m, sys, x: sys ? null : x, y: sys ? null : y });
}

/** Deletes marker `id`, and makes the players forget it. GM. */
export async function deleteMarker(id) {
  const entry = galaxyEntry();
  if (!entry) return;
  await entry.update({ [`flags.${MODULE}.markers.-=${id}`]: null });
  const updates = game.users
    .filter((u) => u.flags?.[MODULE]?.markers?.[id])
    .map((u) => ({ _id: u.id, [`flags.${MODULE}.markers.-=${id}`]: null }));
  if (updates.length) await User.updateDocuments(updates);
}

/** Opens the journal entry or page a marker links to, when this user may see it. */
export async function openMarkerLink(m) {
  if (!m?.j) return false;
  const doc = await fromUuid(m.j).catch(() => null);
  if (!doc?.testUserPermission(game.user, 'LIMITED')) {
    ui.notifications.warn(game.i18n.localize('SWFFG_GALAXY.Markers.NoAccess'));
    return false;
  }
  if (doc.documentName === 'JournalEntryPage') doc.parent.sheet.render(true, { pageId: doc.id });
  else doc.sheet.render(true);
  return true;
}
