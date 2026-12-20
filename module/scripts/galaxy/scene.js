// The galaxy scene: creation, grid-square <-> canvas coordinates, and the
// GM's reference tile (the official map, imported by the GM, hidden from
// players).

import { FRAME, MODULE, MODULE_PATH, REFERENCE_MAP } from '../constants.js';
import { uploadImage } from '../editor-window.js';

const SCENE_PX = FRAME.size * FRAME.square; // 12,000 px

export const isGalaxyScene = (scene) => scene?.flags?.[MODULE]?.galaxyScene === true;

/** The world's galaxy scene, or null. */
export const galaxyScene = () => game.scenes.find(isGalaxyScene) ?? null;

/** Creates the galaxy scene (or returns the existing one). */
export async function createGalaxyScene() {
  const existing = galaxyScene();
  if (existing) return existing;
  return Scene.create({
    name: game.i18n.localize('SWFFG_GALAXY.Scene.Name'),
    width: SCENE_PX,
    height: SCENE_PX,
    padding: 0.05,
    background: { src: `${MODULE_PATH}/assets/galaxy.webp` },
    backgroundColor: '#020306',
    // Foundry's grid measures distances (100 px = 1,000 light-years) and sizes
    // tokens; gridless, so nothing snaps ships off a system's dot. The module
    // draws the galaxy grid itself.
    grid: { type: CONST.GRID_TYPES.GRIDLESS, size: 100, distance: 1000, units: game.i18n.localize('SWFFG_GALAXY.Scene.Units'), alpha: 0 },
    tokenVision: false,
    fog: { exploration: false },
    environment: { globalLight: { enabled: true } },
    // Open on the whole galaxy (Foundry clamps the zoom to what fits).
    initial: { x: SCENE_PX * 0.55, y: SCENE_PX * 0.55, scale: 0.05 },
    flags: { [MODULE]: { galaxyScene: true } },
  });
}

/**
 * Galaxy scenes made before step 5 had a square grid: Foundry snapped dropped
 * and dragged tokens to it (1,000 light-years), often out of a system's
 * reach. The active GM makes them gridless once.
 */
export async function migrateGalaxyScene() {
  const scene = galaxyScene();
  if (!scene || !game.user.isGM || game.users.activeGM?.id !== game.user.id) return;
  if (scene.grid.type !== CONST.GRID_TYPES.GRIDLESS) await scene.update({ 'grid.type': CONST.GRID_TYPES.GRIDLESS });
}

/** Canvas pixels per grid square. */
export const pxPerSquare = (d = canvas.dimensions) => d.sceneWidth / FRAME.size;

/** Grid squares -> canvas pixels. */
export function toCanvas(x, y, d = canvas.dimensions) {
  const k = pxPerSquare(d);
  return { x: d.sceneX + (x - FRAME.x0) * k, y: d.sceneY + (y - FRAME.y0) * k };
}

/** Canvas pixels -> grid squares. */
export function fromCanvas(px, py, d = canvas.dimensions) {
  const k = pxPerSquare(d);
  return { x: (px - d.sceneX) / k + FRAME.x0, y: (py - d.sceneY) / k + FRAME.y0 };
}

/** The reference tile of a scene, or undefined. */
export const referenceTile = (scene) => scene?.tiles.find((t) => t.flags?.[MODULE]?.reference === true);

/**
 * Uploads the official map (a File) to the world's galaxy folder and places
 * it as a hidden tile lined up with the galaxy grid. The calibration is in
 * proportions of the image, so any resolution of the 2025 map fits.
 */
export async function setReferenceMap(scene, file) {
  const ext = file.name.includes('.') ? file.name.slice(file.name.lastIndexOf('.')) : '.jpg';
  const src = await uploadImage(file, `reference-map${ext}`, `worlds/${game.world.id}/galaxy`);
  const d = scene.getDimensions();
  const k = pxPerSquare(d);
  const R = REFERENCE_MAP;
  const squares = R.size / R.step; // the image's width in grid squares
  const corner = toCanvas(-R.x0 / R.step, -R.y0 / R.step, d);
  const data = {
    texture: { src },
    x: Math.round(corner.x),
    y: Math.round(corner.y),
    width: Math.round(squares * k),
    height: Math.round(squares * k),
    hidden: true,
    locked: true,
    alpha: 0.75,
    elevation: 0,
    sort: -1,
    flags: { [MODULE]: { reference: true } },
  };
  const tile = referenceTile(scene);
  if (tile) return tile.update(data);
  return (await scene.createEmbeddedDocuments('Tile', [data]))[0];
}

/** The GM's toggle: show or hide the reference tile on this client. */
export function registerReferenceSettings() {
  game.settings.register(MODULE, 'referenceVisible', { scope: 'client', config: false, type: Boolean, default: true });
}

export function registerReferenceHooks() {
  Hooks.on('refreshTile', (tile) => {
    if (tile.document.flags?.[MODULE]?.reference !== true || !tile.mesh) return;
    tile.mesh.visible = game.user.isGM && game.settings.get(MODULE, 'referenceVisible');
  });
}

/** Shows or hides the reference tile (GM, this client only). */
export async function showReference(visible) {
  await game.settings.set(MODULE, 'referenceVisible', visible);
  const tile = referenceTile(canvas.scene);
  tile?.object?.renderFlags.set({ refresh: true });
}
