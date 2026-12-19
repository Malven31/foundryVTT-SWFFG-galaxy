// SWFFG Galaxy Map: entry point.

import { MODULE } from './constants.js';
import { engine, openEditor, registerEditorEntryPoints, registerEditorSettings } from './editor-window.js';

Hooks.once('init', () => {
  registerEditorSettings();
  registerEditorEntryPoints();
  game.modules.get(MODULE).api = { openEditor, engine };
});
