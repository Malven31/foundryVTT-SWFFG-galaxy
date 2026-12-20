// Ships on the galaxy scene (docs/DESIGN.md, "Galaxy scene" and "System
// window"): ordinary Foundry tokens, half a grid unit wide by default.
//
// A token dropped near a system snaps to the top right of its dot and is in
// that system; away from every system it is in deep space. Token flags:
//   system      - the system it is in, or null (deep space);
//   orbit       - the body it orbits, "i" (planet or belt) or "i.j" (moon),
//                 or null (the system's arrival point, where ships come in);
//   orbitName   - that body's name, orbitKind ("planet", "moon", "belt"),
//   orbitFamous - the main world or a famous moon (known with the system).
// When the GM brings a ship into a system, its crew (players with Observer
// permission on its actor) charts the system; when the GM puts it in orbit
// in the system window, the crew learns the body's name. Players moving
// their own ship snap to the systems they know, and reveal nothing.

import { LEVELS, MODULE } from '../constants.js';
import { bodiesKnown, knowledgeOf, learnBodies, levelOf, players, setLevel } from './knowledge.js';
import { galaxyScene, isGalaxyScene, pxPerSquare, toCanvas } from './scene.js';
import { systems } from './store.js';
import { bodyLabel } from './systems.js';
import { VIEW_HOOK, viewer } from './view-as.js';

const SNAP_PX = 28; // a token dropped this close to a dot (screen pixels) enters the system
const SHIP_SIZE = 0.5; // token size on the galaxy scene, grid units
const GAP = 0.012; // from the dot to the token's corner, and between ships (grid squares)
const VOWEL = /^[aeiouâàäéèêëîïôöùûü]/i; // French: "d'Ohann", "de Tatooine"

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);

export const shipSystem = (token) => token?.flags?.[MODULE]?.system ?? null;
export const shipOrbit = (token) => token?.flags?.[MODULE]?.orbit ?? null;

/** The players who crew a token's ship: Observer permission or more on its actor. */
export function crewOf(token) {
  const actor = token?.actor;
  if (!actor) return [];
  return players().filter((u) => actor.testUserPermission(u, 'OBSERVER'));
}

/** The galaxy scene's tokens in system `id` that `user` may see (default: whom this client views as). */
export function shipsIn(id, user = viewer()) {
  const scene = galaxyScene();
  if (!scene) return [];
  return scene.tokens.filter((tok) => shipSystem(tok) === id && (user.isGM || !tok.hidden));
}

/**
 * Where a ship is, as `user` may tell: "Tatooine — en orbite d'Ohann",
 * "Tatooine" (at the arrival point), "Espace profond". A body's name shows
 * only when the user knows it.
 */
export function locationText(token, user = game.user) {
  const id = shipSystem(token);
  if (!id) return t('Ships.DeepSpace');
  const sys = systems()[id];
  const level = user.isGM ? LEVELS.DETAILED : levelOf(user, id);
  if (!sys || level < LEVELS.LOCATED) return t('Ships.UnknownSystem');
  const orbit = orbitText(token, user, level);
  return orbit ? `${sys.n} — ${orbit}` : sys.n;
}

/** "en orbite d'Ohann", "en orbite d'une lune", "dans la ceinture d'astéroïdes", or '' (arrival point). */
export function orbitText(token, user = game.user, level = user.isGM ? LEVELS.DETAILED : levelOf(user, shipSystem(token))) {
  const f = token?.flags?.[MODULE] ?? {};
  if (f.orbit === null || f.orbit === undefined) return '';
  if (f.orbitKind === 'belt') return t('Ships.InBelt');
  const known =
    level >= LEVELS.DETAILED || (f.orbitFamous && level >= LEVELS.CHARTED) || bodiesKnown(user, shipSystem(token)).includes(f.orbit);
  const name = known && f.orbitName ? bodyLabel(f.orbitName) : null;
  if (!name) return t(f.orbitKind === 'moon' ? 'Ships.OrbitingMoon' : 'Ships.OrbitingPlanet');
  return game.i18n.format(`SWFFG_GALAXY.Ships.${VOWEL.test(name) ? 'OrbitingVowel' : 'Orbiting'}`, { body: name });
}

/**
 * Puts a ship in orbit of a body of its system (`orbit`: {key, kind, name,
 * famous}), or back at the arrival point (null). Its crew learns the body's
 * name. GM only.
 */
export async function putInOrbit(token, orbit) {
  if (!game.user.isGM) return;
  await token.update({
    flags: {
      [MODULE]: {
        orbit: orbit?.key ?? null,
        orbitKind: orbit?.kind ?? null,
        orbitName: orbit?.name ?? null,
        orbitFamous: !!orbit?.famous,
      },
    },
  });
  const id = shipSystem(token);
  if (orbit && id && orbit.kind !== 'belt') await learnBodies(crewOf(token), id, [orbit.key]);
}

/* -------------------------------------------- */
/*  Snapping on the galaxy scene                */
/* -------------------------------------------- */

const dims = (scene) => scene.dimensions ?? scene.getDimensions();

/** The system whose dot is nearest canvas point (px, py) within `reach`, among those `user` may see. */
function nearestSystem(scene, px, py, reach, user) {
  const d = dims(scene);
  const known = user.isGM ? null : knowledgeOf(user);
  let best = null;
  let bestD = reach;
  for (const [id, s] of Object.entries(systems())) {
    if (known && (known[id] ?? LEVELS.UNKNOWN) < LEVELS.LOCATED) continue;
    const p = toCanvas(s.x, s.y, d);
    const dist = Math.hypot(p.x - px, p.y - py);
    if (dist < bestD) {
      bestD = dist;
      best = id;
    }
  }
  return best;
}

/** How close a drop must be to a dot, in canvas pixels, at this client's zoom. */
function reachOf(scene) {
  const scale = canvas.ready && canvas.scene?.id === scene.id ? canvas.stage.scale.x : 0.1;
  return SNAP_PX / scale;
}

/** The top-left corner of a `w` × `h` token at the top right of system `id`'s dot, beside the ships already there. */
function snapTo(scene, id, tokenId, w, h) {
  const d = dims(scene);
  const s = systems()[id];
  const p = toCanvas(s.x, s.y, d);
  const gap = GAP * pxPerSquare(d);
  const others = scene.tokens.filter((tok) => tok.id !== tokenId && shipSystem(tok) === id).length;
  return { x: Math.round(p.x + gap + others * (w + gap)), y: Math.round(p.y - gap - h) };
}

/** The system a token centered at (cx, cy) lands in, and where it goes. */
function landing(scene, tokenId, cx, cy, w, h) {
  const id = nearestSystem(scene, cx, cy, reachOf(scene), game.user);
  return { id, at: id ? snapTo(scene, id, tokenId, w, h) : null };
}

const locationFlags = (id) => ({ [MODULE]: { system: id, orbit: null, orbitKind: null, orbitName: null, orbitFamous: false } });

function onPreCreateToken(token, data) {
  const scene = token.parent;
  if (!isGalaxyScene(scene)) return;
  const d = dims(scene);
  const update = {};
  // Ships are small on the galaxy: half a unit, unless the GM sized them.
  if ((data.width ?? 1) === 1 && (data.height ?? 1) === 1) Object.assign(update, { width: SHIP_SIZE, height: SHIP_SIZE });
  // The name plate tells where the ship is: at least on hover.
  if ((token.displayName ?? CONST.TOKEN_DISPLAY_MODES.NONE) === CONST.TOKEN_DISPLAY_MODES.NONE) update.displayName = CONST.TOKEN_DISPLAY_MODES.HOVER;
  const cx = token.x + (token.width * d.size) / 2;
  const cy = token.y + (token.height * d.size) / 2;
  const w = (update.width ?? token.width) * d.size;
  const h = (update.height ?? token.height) * d.size;
  const { id, at } = landing(scene, null, cx, cy, w, h);
  Object.assign(update, at ?? { x: Math.round(cx - w / 2), y: Math.round(cy - h / 2) }, { flags: locationFlags(id) });
  token.updateSource(update);
}

function onPreUpdateToken(token, changes) {
  const scene = token.parent;
  if (!isGalaxyScene(scene) || !('x' in changes || 'y' in changes)) return;
  const d = dims(scene);
  const w = (changes.width ?? token.width) * d.size;
  const h = (changes.height ?? token.height) * d.size;
  const cx = (changes.x ?? token.x) + w / 2;
  const cy = (changes.y ?? token.y) + h / 2;
  const { id, at } = landing(scene, token.id, cx, cy, w, h);
  if (at) Object.assign(changes, at);
  if (id !== shipSystem(token)) foundry.utils.mergeObject(changes, { flags: locationFlags(id) });
}

/** The GM brought a ship into a system: its crew charts it. */
function arrive(token, id) {
  if (!id || !game.user.isGM || !game.settings.get(MODULE, 'arrivalReveal')) return;
  setLevel(crewOf(token), [id], LEVELS.CHARTED, { raise: true });
}

function refreshNameplates() {
  if (!canvas.ready || !isGalaxyScene(canvas.scene)) return;
  for (const tok of canvas.tokens.placeables) tok.renderFlags.set({ refreshNameplate: true });
}

export function registerShipHooks() {
  game.settings.register(MODULE, 'arrivalReveal', {
    name: 'SWFFG_GALAXY.Settings.ArrivalReveal.Name',
    hint: 'SWFFG_GALAXY.Settings.ArrivalReveal.Hint',
    scope: 'world',
    config: true,
    type: Boolean,
    default: true,
  });
  Hooks.on('preCreateToken', onPreCreateToken);
  Hooks.on('preUpdateToken', onPreUpdateToken);
  Hooks.on('createToken', (token, options, userId) => {
    if (userId === game.user.id && isGalaxyScene(token.parent)) arrive(token, shipSystem(token));
  });
  Hooks.on('updateToken', (token, changes, options, userId) => {
    const f = changes.flags?.[MODULE];
    if (!f || !isGalaxyScene(token.parent)) return;
    token.object?.renderFlags.set({ refreshNameplate: true });
    if (userId === game.user.id && 'system' in f) arrive(token, f.system);
  });
  // The nameplate tells where the ship is: "Faucon / Tatooine — en orbite d'Ohann".
  Hooks.on('refreshToken', (token, flags) => {
    if (!flags.refreshNameplate || !isGalaxyScene(token.document.parent)) return;
    token.nameplate.text = `${token.document.name}\n${locationText(token.document, viewer())}`;
    token.nameplate.style.align = 'center';
  });
  Hooks.on('updateUser', (user, change) => {
    if (user.id === viewer().id && change.flags?.[MODULE]) refreshNameplates();
  });
  Hooks.on(VIEW_HOOK, refreshNameplates);
}
