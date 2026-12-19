// SWFFG Galaxy Map: entry point.

import { MODULE } from './constants.js';
import { engine, openEditor, registerEditorEntryPoints, registerEditorSettings } from './editor-window.js';
import { GalaxyLayer } from './canvas/galaxy-layer.js';
import { openManager, registerManagerEntryPoints } from './apps/galaxy-manager.js';
import { openDatapadEditor } from './apps/datapad-editor.js';
import { openMarkerDialog } from './apps/marker-dialog.js';
import { openRevealDialog } from './apps/reveal-dialog.js';
import { openRouteEditor } from './apps/route-editor.js';
import { openSystemWindow } from './apps/system-window.js';
import { loadDatapad, registerDatapadHooks } from './galaxy/datapads.js';
import { addShippedRoutes, routesShipped } from './galaxy/routes.js';
import { isGalaxyScene, registerReferenceHooks, registerReferenceSettings, showReference } from './galaxy/scene.js';
import { registerShipHooks } from './galaxy/ships.js';
import { galaxyEntry, registerStoreHooks } from './galaxy/store.js';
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
  registerDatapadHooks();

  // The galaxy layer: drawn only on the galaxy scene.
  CONFIG.Canvas.layers.swffgGalaxy = { layerClass: GalaxyLayer, group: 'interface' };
  Hooks.on('getSceneControlButtons', (controls) => {
    if (isGalaxyScene(canvas?.scene)) controls.push(GalaxyLayer.controls());
  });

  game.modules.get(MODULE).api = {
    openEditor,
    engine,
    openManager,
    openRevealDialog,
    openSystemWindow,
    openMarkerDialog,
    openRouteEditor,
    openDatapadEditor,
    loadDatapad,
    showReference,
    systemDefinition,
  };
});

// A galaxy imported before routes existed gets the major routes, once (the active GM only).
Hooks.once('ready', () => {
  if (game.user !== game.users.activeGM || !galaxyEntry() || routesShipped()) return;
  addShippedRoutes().catch((err) => console.warn(`${MODULE} | major routes not added`, err));
});
