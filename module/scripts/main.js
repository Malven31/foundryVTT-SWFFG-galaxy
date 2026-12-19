// SWFFG Galaxy Map: entry point.

import { MODULE } from './constants.js';
import { engine, openEditor, registerEditorEntryPoints, registerEditorSettings } from './editor-window.js';
import { GalaxyLayer } from './canvas/galaxy-layer.js';
import { openManager, registerManagerEntryPoints } from './apps/galaxy-manager.js';
import { openRevealDialog } from './apps/reveal-dialog.js';
import { openSystemWindow } from './apps/system-window.js';
import { isGalaxyScene, registerReferenceHooks, registerReferenceSettings, showReference } from './galaxy/scene.js';
import { registerShipHooks } from './galaxy/ships.js';
import { registerStoreHooks } from './galaxy/store.js';
import { registerSystemHooks, systemDefinition } from './galaxy/systems.js';
import { registerGalaxySettings } from './settings.js';

Hooks.once('init', () => {
  registerGalaxySettings();
  registerEditorSettings();
  registerReferenceSettings();
  registerEditorEntryPoints();
  registerManagerEntryPoints();
  registerStoreHooks();
  registerReferenceHooks();
  registerSystemHooks();
  registerShipHooks();

  // The galaxy layer: drawn only on the galaxy scene.
  CONFIG.Canvas.layers.swffgGalaxy = { layerClass: GalaxyLayer, group: 'interface' };
  Hooks.on('getSceneControlButtons', (controls) => {
    if (isGalaxyScene(canvas?.scene)) controls.push(GalaxyLayer.controls());
  });

  game.modules.get(MODULE).api = { openEditor, engine, openManager, openRevealDialog, openSystemWindow, showReference, systemDefinition };
});
