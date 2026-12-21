// Settings of the galaxy map shown in the module settings: label size, zoom
// speed, how strong the background is, the published routes' colors, and a
// button that lists the map's mouse shortcuts (galaxy-layer.js handles them:
// keep both in step).

import { openSystemSearch } from './apps/system-search.js';
import { MODULE } from './constants.js';
import { setRouteColors } from './galaxy/routes.js';
import { isGalaxyScene } from './galaxy/scene.js';

const t = (key) => game.i18n.localize(`SWFFG_GALAXY.${key}`);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export function registerGalaxySettings() {
  game.settings.registerMenu(MODULE, 'shortcuts', {
    name: 'SWFFG_GALAXY.Shortcuts.Name',
    label: 'SWFFG_GALAXY.Shortcuts.Label',
    hint: 'SWFFG_GALAXY.Shortcuts.Hint',
    icon: 'fas fa-computer-mouse',
    type: ShortcutsHelp,
    restricted: false,
  });
  game.settings.register(MODULE, 'labelSize', {
    name: 'SWFFG_GALAXY.Settings.LabelSize.Name',
    hint: 'SWFFG_GALAXY.Settings.LabelSize.Hint',
    scope: 'client',
    config: true,
    type: Number,
    range: { min: 10, max: 30, step: 1 },
    default: 17,
    onChange: () => canvas?.swffgGalaxy?.view?.refresh(),
  });
  game.settings.register(MODULE, 'zoomSpeed', {
    name: 'SWFFG_GALAXY.Settings.ZoomSpeed.Name',
    hint: 'SWFFG_GALAXY.Settings.ZoomSpeed.Hint',
    scope: 'client',
    config: true,
    type: Number,
    range: { min: 25, max: 300, step: 25 },
    default: 100,
  });
  game.settings.register(MODULE, 'backgroundIntensity', {
    name: 'SWFFG_GALAXY.Settings.BackgroundIntensity.Name',
    hint: 'SWFFG_GALAXY.Settings.BackgroundIntensity.Hint',
    scope: 'client',
    config: true,
    type: Number,
    range: { min: 20, max: 100, step: 5 },
    default: 60,
    onChange: () => applyBackgroundLook(),
  });
  game.settings.register(MODULE, 'backgroundBlur', {
    name: 'SWFFG_GALAXY.Settings.BackgroundBlur.Name',
    hint: 'SWFFG_GALAXY.Settings.BackgroundBlur.Hint',
    scope: 'client',
    config: true,
    type: Number,
    range: { min: 0, max: 8, step: 1 },
    default: 2,
    onChange: () => applyBackgroundLook(),
  });
  Hooks.on('canvasReady', () => applyBackgroundLook());
  // The colors of the published routes, for everyone (the GM's own routes keep theirs).
  for (const [key, initial] of [['routeColorMajor', '#ffa62b'], ['routeColorLane', '#c9995e']]) {
    const name = key[0].toUpperCase() + key.slice(1);
    game.settings.register(MODULE, key, {
      name: `SWFFG_GALAXY.Settings.${name}.Name`,
      hint: `SWFFG_GALAXY.Settings.${name}.Hint`,
      scope: 'world',
      config: true,
      type: new foundry.data.fields.ColorField({ nullable: false, initial }),
      default: initial,
      onChange: () => {
        applyRouteColors();
        canvas?.swffgGalaxy?.view?.build();
      },
    });
  }
  Hooks.once('setup', () => applyRouteColors());
  // Shown or hidden with the galaxy controls' switches (for this user only).
  for (const key of ['showRoutes', 'showSectors', 'showRegions']) {
    game.settings.register(MODULE, key, {
      scope: 'client',
      config: false,
      type: Boolean,
      default: true,
      onChange: () => canvas?.swffgGalaxy?.view?.build(),
    });
  }

  // Ctrl + F (Cmd + F on Mac) searches the galaxy map; elsewhere the key is
  // left to the browser.
  game.keybindings.register(MODULE, 'searchSystem', {
    name: 'SWFFG_GALAXY.Keybindings.Search.Name',
    hint: 'SWFFG_GALAXY.Keybindings.Search.Hint',
    editable: [{ key: 'KeyF', modifiers: [KeyboardManager.MODIFIER_KEYS.CONTROL] }],
    onDown: () => !!openSystemSearch(),
    restricted: false,
  });
}

/**
 * Tones down the galaxy scene's background so the systems stand out: lower
 * brightness and saturation together, and a blur in screen pixels.
 */
function applyBackgroundLook() {
  const bg = canvas?.primary?.background;
  if (!bg || !isGalaxyScene(canvas.scene)) return;
  const intensity = game.settings.get(MODULE, 'backgroundIntensity') / 100;
  const blur = game.settings.get(MODULE, 'backgroundBlur');
  const filters = [];
  if (blur > 0) filters.push(new PIXI.BlurFilter(blur, 3));
  if (intensity < 1) {
    const color = new PIXI.ColorMatrixFilter();
    color.brightness(intensity, false);
    color.saturate(-(1 - intensity) * 0.8, true);
    filters.push(color);
  }
  for (const f of bg.filters ?? []) f.destroy();
  bg.filters = filters.length ? filters : null;
}

/** The published routes' colors, from the world's settings. */
function applyRouteColors() {
  const color = (key) => Number(foundry.utils.Color.from(game.settings.get(MODULE, key)));
  setRouteColors({ major: color('routeColorMajor'), lane: color('routeColorLane') });
}

/** The galaxy map's shortcuts: [keys, action, GM only]. */
const SHORTCUTS = [
  ['CtrlF', 'Search', false],
  ['Wheel', 'Zoom', false],
  ['RightDrag', 'Pan', false],
  ['Hover', 'Card', false],
  ['LeftClick', 'Open', false],
  ['MarkerClick', 'OpenMarker', false],
  ['CtrlRightClick', 'Reveal', true],
  ['MoveDrag', 'Move', true],
  ['MarkerTool', 'PlaceMarker', true],
  ['MarkerDrag', 'MoveMarker', true],
  ['RouteTool', 'DrawRoute', true],
  ['ShipDrop', 'Arrive', true],
  ['ShipOrbit', 'Orbit', true],
  ['BulkTool', 'BulkReveal', true],
  ['ViewAsTool', 'ViewAs', true],
  ['PlayersMapTool', 'PlayersMap', true],
];

class ShortcutsHelp extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    id: 'swffg-galaxy-shortcuts',
    classes: ['swffg-galaxy-shortcuts'],
    window: { title: 'SWFFG_GALAXY.Shortcuts.Name', icon: 'fas fa-computer-mouse' },
    position: { width: 500, height: 'auto' },
  };

  async _renderHTML() {
    const rows = SHORTCUTS.filter(([, , gm]) => !gm || game.user.isGM).map(
      ([keys, action, gm]) =>
        `<tr><th>${esc(t(`Shortcuts.Keys.${keys}`))}</th><td>${esc(t(`Shortcuts.Actions.${action}`))}${gm ? ` <em>(${esc(t('Shortcuts.GmOnly'))})</em>` : ''}</td></tr>`,
    );
    return `<table>${rows.join('')}</table>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }
}
