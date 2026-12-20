// SWFFG Galaxy Map: entry point.

import { MODULE } from './constants.js';
import { engine, openEditor, registerEditorEntryPoints, registerEditorSettings } from './editor-window.js';
import { GalaxyLayer } from './canvas/galaxy-layer.js';
import { openManager, registerManagerEntryPoints } from './apps/galaxy-manager.js';
import { openBulkReveal } from './apps/bulk-reveal.js';
import { openCommonEditor, openDatapadEditor } from './apps/knowledge-editor.js';
import { openMarkerDialog } from './apps/marker-dialog.js';
import { openRevealDialog } from './apps/reveal-dialog.js';
import { openRouteEditor } from './apps/route-editor.js';
import { openSystemWindow } from './apps/system-window.js';
import { exportGalaxy, importGalaxy } from './galaxy/backup.js';
import { loadDatapad, registerDatapadHooks } from './galaxy/datapads.js';
import { registerKnowledgeHooks } from './galaxy/knowledge.js';
import { addShippedRoutes, routesShipped } from './galaxy/routes.js';
import { isGalaxyScene, migrateGalaxyScene, registerReferenceHooks, registerReferenceSettings, showReference } from './galaxy/scene.js';
import { registerShipHooks } from './galaxy/ships.js';
import { galaxyEntry, registerStoreHooks } from './galaxy/store.js';
import { createSystemScene, registerSystemHooks, systemDefinition } from './galaxy/systems.js';
import { setViewAs, viewAs } from './galaxy/view-as.js';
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
  registerKnowledgeHooks();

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
    openCommonEditor,
    openBulkReveal,
    loadDatapad,
    showReference,
    systemDefinition,
    createSystemScene,
    exportGalaxy,
    importGalaxy,
    viewAs,
    setViewAs,
  };
});

Hooks.once('ready', () => {
  // Galaxy scenes made with a square grid become gridless (the active GM only).
  migrateGalaxyScene().catch((err) => console.warn(`${MODULE} | galaxy scene not migrated`, err));
  // A galaxy imported before routes existed gets the major routes, once (the active GM only).
  if (game.user !== game.users.activeGM || !galaxyEntry() || routesShipped()) return;
  addShippedRoutes().catch((err) => console.warn(`${MODULE} | major routes not added`, err));
});
