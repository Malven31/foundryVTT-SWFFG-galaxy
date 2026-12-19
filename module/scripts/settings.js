// Settings of the galaxy map shown in the module settings: label size, and a
// button that lists the map's mouse shortcuts (galaxy-layer.js handles them:
// keep both in step).

import { MODULE } from './constants.js';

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
}

/** The galaxy map's shortcuts: [keys, action, GM only]. */
const SHORTCUTS = [
  ['Wheel', 'Zoom', false],
  ['RightDrag', 'Pan', false],
  ['Hover', 'Card', false],
  ['LeftClick', 'Select', false],
  ['CtrlRightClick', 'Reveal', true],
  ['MoveDrag', 'Move', true],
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
