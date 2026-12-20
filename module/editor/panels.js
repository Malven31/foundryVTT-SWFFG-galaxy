// Side panels: the list of bodies (left) and the inspector (right).

import { h, icon, iconButton, button, openMenu, kindLabel } from './dom.js';
import { Form, section, rollButton } from './fields.js';
import { ADJUST, BACKGROUND, BELT, LIGHT, MAP_SIZES, NEBULA, ORBITS, STAR, SYSTEM, TEXT } from './schema.js';
import { kelvinToAu, pathOf, sameSelection, zoneOf } from './edit.js';
import { newSeed } from './engine.js';

const fmt = (v, d = 2) => (Math.abs(v) >= 100 ? Math.round(v) : Number(v.toFixed(d)));
/** A luminosity, dim ones with their first significant digits (0.0012). */
const luminosity = (v) => (v > 0 && v < 0.1 ? Number(v.toPrecision(2)) : fmt(v));

/** The kinds of star (rust/src/sun.rs, StarKind). */
const STAR_KINDS = { main: 'Star', giant: 'Red giant', white_dwarf: 'White dwarf', neutron: 'Neutron star (pulsar)', black_hole: 'Black hole' };

/** Draws a body sprite into a small canvas, the disk filling `fill` of it. */
export function drawThumb(canvas, img, fill = 0.42) {
  const dpr = window.devicePixelRatio || 1;
  const css = canvas.clientWidth || Number(canvas.dataset.size) || 36;
  const px = Math.round(css * dpr);
  if (canvas.width !== px) {
    canvas.width = px;
    canvas.height = px;
  }
  const ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, px, px);
  if (!img) return false;
  const k = (px * fill) / img.size;
  const w = img.width * k;
  const hh = img.height * k;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(img.bitmap, (px - w) / 2, (px - hh) / 2, w, hh);
  return true;
}

/**
 * How far a planet or moon is destroyed: intact, a blast scar, broken into
 * chunks, then fragments, a field of rocks, and at last spread out (`spread`:
 * a belt along the orbit for a planet, a ring around its planet for a moon).
 */
function ruinField(spread, kind) {
  // Comets and what is built in orbit are not destroyed in stages (PlanetKind::has_surface).
  if (UNBREAKABLE.has(kind)) return [];
  return [{
    t: 'select', p: 'ruin', l: 'Destruction', rand: false,
    options: [
      ['intact', 'Intact'],
      ['scarred', 'Scarred (struck, still whole)'],
      ['shattered', 'Shattered into chunks'],
      ['fragments', 'Broken into fragments'],
      ['field', 'Asteroid field'],
      ['spread', spread],
    ],
    value: (b) => b.ruin ?? 'intact',
  }];
}

const UNBREAKABLE = new Set(['comet', 'station', 'shipyard', 'wreck']);

function describe(app, b, i) {
  const sb = app.scene.bodies[i];
  const parts = [];
  parts.push(b.type === 'belt' ? 'Asteroid belt' : app.engine.label(b.kind));
  if (sb) parts.push(`${Math.round(sb.kelvin)} K`);
  if (b.distance > 0 && app.config.orbit.spacing !== 'even') parts.push(`${fmt(b.distance)} AU`);
  return parts.join(' · ');
}

/**
 * Pointer-driven reordering of `rows` inside `list`: drag a row, drop it
 * between two others. `onMove(from, to)` gets list indices.
 */
function sortable(list, rows, onMove) {
  rows.forEach((row, from) => {
    row.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || e.target.closest('button, input')) return;
      const startY = e.clientY;
      let dragging = false;
      let to = from;
      const marker = h('div.drop-line');
      const move = (ev) => {
        if (!dragging && Math.abs(ev.clientY - startY) < 5) return;
        if (!dragging) {
          dragging = true;
          row.classList.add('dragging');
          row.setPointerCapture(e.pointerId);
          list.append(marker);
        }
        row.style.transform = `translateY(${ev.clientY - startY}px)`;
        to = rows.length;
        for (let i = 0; i < rows.length; i++) {
          const r = rows[i].getBoundingClientRect();
          if (ev.clientY < r.top + r.height / 2) {
            to = i;
            break;
          }
        }
        const ref = rows[to] ?? null;
        const lr = list.getBoundingClientRect();
        const y = ref ? ref.getBoundingClientRect().top : rows[rows.length - 1].getBoundingClientRect().bottom;
        marker.style.top = `${y - lr.top + list.scrollTop - 1}px`;
      };
      const up = () => {
        row.removeEventListener('pointermove', move);
        row.removeEventListener('pointerup', up);
        row.removeEventListener('pointercancel', up);
        marker.remove();
        row.classList.remove('dragging');
        row.style.transform = '';
        if (dragging) {
          row.addEventListener('click', (c) => c.stopPropagation(), { capture: true, once: true });
          const target = to > from ? to - 1 : to;
          if (target !== from) onMove(from, target);
        }
      };
      row.addEventListener('pointermove', move);
      row.addEventListener('pointerup', up);
      row.addEventListener('pointercancel', up);
    });
  });
}

// ---- bodies ------------------------------------------------------------------

export class BodiesPanel {
  constructor(app) {
    this.app = app;
    this.list = h('div.body-list', { role: 'listbox', 'aria-label': 'Bodies' });
    this.el = h(
      'aside.panel.bodies-panel',
      h('div.panel-head', h('span.panel-title', 'Bodies'), h('span.grow'),
        iconButton('plus', 'Add a planet', (e) => this.addMenu(e.currentTarget))),
      this.list,
      h('div.panel-foot',
        button('planet', 'Planet', () => app.addPlanet()),
        button('belt', 'Belt', () => app.addBelt()),
        button('moon', 'Moon', () => app.addMoon(), 'moon-add')),
    );
    this.key = '';
    this.thumbs = [];
  }

  addMenu(anchor) {
    // Grouped by family, famous worlds first, each with its model.
    const kinds = this.app.engine.kinds.flatMap((k, i, all) => [
      ...(i > 0 && all[i - 1].group !== k.group ? ['-'] : []),
      { label: kindLabel(k.name), hint: k.famous ?? (all[i - 1]?.group !== k.group ? k.group : undefined), onclick: () => this.app.addPlanet(k.name) },
    ]);
    openMenu(this.app.root, anchor, [
      { label: 'Planet that fits the orbit', icon: 'dice', onclick: () => this.app.addPlanet() },
      { label: 'Asteroid belt', icon: 'belt', onclick: () => this.app.addBelt() },
      '-',
      ...kinds,
    ]);
  }

  structure() {
    const c = this.app.config;
    return JSON.stringify([
      c.bodies.map((b) => [b.type, b.name, b.kind, b.locked, (b.moons ?? []).map((m) => [m.name, m.kind]), b.distance]),
      c.orbit.spacing,
      c.sun.color,
    ]);
  }

  refresh() {
    const key = this.structure();
    if (key !== this.key) {
      this.key = key;
      this.render();
    }
    const sel = this.app.selection;
    for (const row of this.list.querySelectorAll('.row')) {
      const s = JSON.parse(row.dataset.sel);
      row.classList.toggle('selected', sameSelection(s, sel));
      row.setAttribute('aria-selected', sameSelection(s, sel));
    }
    this.list.querySelectorAll('.row .sub').forEach((el) => {
      const i = Number(el.dataset.index);
      const b = this.app.config.bodies[i];
      if (b) el.textContent = describe(this.app, b, i);
    });
    this.el.querySelector('.moon-add').disabled = this.app.selectedPlanetIndex() == null;
    this.drawThumbs();
  }

  drawThumbs() {
    for (const { canvas, sel } of this.thumbs) drawThumb(canvas, this.app.view.thumbnail(sel));
  }

  render() {
    const app = this.app;
    const c = app.config;
    this.thumbs = [];
    this.list.replaceChildren();
    const sun = h(
      'div.row.star-row',
      { dataset: { sel: JSON.stringify({ type: 'sun' }) }, onclick: () => app.select({ type: 'sun' }) },
      h('span.thumb.star-dot', { style: { '--c': c.sun.color } }),
      h('div.names', h('div.name', c.name ? `${c.name}` : 'Star'), h('div.sub', `${STAR_KINDS[c.sun.kind ?? 'main'] ?? 'Star'} · ${luminosity(c.sun.luminosity ?? 1)} L☉`)),
    );
    this.list.append(sun);
    const rows = [];
    c.bodies.forEach((b, i) => {
      const sel = { type: 'body', index: i };
      const thumb = b.type === 'belt' ? h('span.thumb.belt-dot', icon('belt', 18)) : h('canvas.thumb', { dataset: { size: 36 } });
      if (b.type !== 'belt') this.thumbs.push({ canvas: thumb, sel });
      const lock = h('button.icon-btn.lock', {
        type: 'button',
        title: b.locked ? 'Locked: re-rolling the system keeps it' : 'Lock (re-rolling the system keeps it)',
        'aria-pressed': !!b.locked,
        onclick: (e) => {
          e.stopPropagation();
          app.toggleLock(i);
        },
      }, icon(b.locked ? 'lock' : 'unlock', 14));
      const more = h('button.icon-btn.more', {
        type: 'button',
        title: 'More',
        onclick: (e) => {
          e.stopPropagation();
          app.select(sel);
          app.bodyMenu(e.currentTarget, sel);
        },
      }, icon('grip', 14));
      const row = h(
        `div.row.body-row${b.locked ? '.locked' : ''}`,
        {
          role: 'option',
          dataset: { sel: JSON.stringify(sel) },
          onclick: () => app.select(sel),
          ondblclick: () => b.type === 'planet' && app.editBody(sel),
        },
        thumb,
        h('div.names', h('div.name', b.name || (b.type === 'belt' ? 'Belt' : 'Unnamed')), h('div.sub', { dataset: { index: i } }, describe(app, b, i))),
        lock,
        more,
      );
      rows.push(row);
      const group = h('div.group', row);
      if (b.type === 'planet' && b.moons?.length) {
        const moons = h('div.moons');
        const moonRows = b.moons.map((m, k) => {
          const msel = { type: 'moon', index: i, moon: k };
          const mt = h('canvas.thumb.small', { dataset: { size: 24 } });
          this.thumbs.push({ canvas: mt, sel: msel });
          return h(
            'div.row.moon-row',
            {
              role: 'option',
              dataset: { sel: JSON.stringify(msel) },
              onclick: () => app.select(msel),
              ondblclick: () => app.editBody(msel),
            },
            mt,
            h('div.names', h('div.name', m.name || `Moon ${k + 1}`), h('div.sub', kindLabel(m.kind))),
          );
        });
        moons.append(...moonRows);
        sortable(moons, moonRows, (from, to) => app.reorderMoon(i, from, to));
        group.append(moons);
      }
      this.list.append(group);
    });
    if (!c.bodies.length) this.list.append(h('div.empty', 'No bodies yet. Add a planet or a belt, or roll a system.'));
    // Reorder whole groups (a planet and its moons) by their planet row.
    const groups = [...this.list.querySelectorAll(':scope > .group')];
    sortable(this.list, groups.map((g) => g.firstElementChild), (from, to) => app.reorderBody(from, to));
  }
}

// ---- inspector ------------------------------------------------------------------

const SYSTEM_TABS = [
  ['system', 'System'],
  ['star', 'Star'],
  ['background', 'Sky'],
  ['orbits', 'Orbits'],
  ['light', 'Light'],
  ['adjust', 'Adjust'],
  ['text', 'Text'],
];

export class Inspector {
  constructor(app) {
    this.app = app;
    this.body = h('div.panel-body');
    this.tabs = h('div.tabs', { role: 'tablist' });
    this.el = h('aside.panel.inspector', this.tabs, this.body);
    this.tab = 'system';
    this.forms = [];
    this.key = '';
    this.thumb = null;
  }

  structure() {
    const { app } = this;
    const sel = app.selection;
    const c = app.config;
    const parts = [sel?.type ?? 'system', sel?.index, sel?.moon, this.tab, c.orbit.spacing];
    if (!sel || sel.type === 'system' || sel.type === 'sun') parts.push(c.background.nebulas.length);
    const b = sel ? c.bodies[sel.index] : null;
    if (b?.type === 'planet') parts.push(b.kind, b.moons?.length ?? 0, sel.type === 'moon' ? b.moons[sel.moon]?.kind : '');
    return JSON.stringify(parts);
  }

  refresh() {
    const key = this.structure();
    if (key !== this.key) {
      this.key = key;
      this.render();
    } else {
      for (const f of this.forms) f.refresh();
      const title = this.body.querySelector('.card-title');
      const entry = this.app.entryOf(this.app.selection);
      if (title && entry) title.textContent = entry.name || (entry.type === 'belt' ? 'Belt' : 'Unnamed');
    }
    if (this.thumb) drawThumb(this.thumb.canvas, this.app.view.thumbnail(this.thumb.sel), 0.36);
  }

  form(opts) {
    const f = new Form({ set: (p, v, o) => this.app.set(p, v, o), setMany: (pairs) => this.app.setMany(pairs), ...opts });
    this.forms.push(f);
    return f;
  }

  render() {
    const { app } = this;
    const sel = app.selection;
    this.forms = [];
    this.thumb = null;
    this.body.replaceChildren();
    const system = !sel || sel.type === 'system' || sel.type === 'sun';
    this.tabs.hidden = !system;
    this.el.dataset.mode = system ? 'system' : sel.type === 'moon' ? 'moon' : app.config.bodies[sel.index]?.type;
    if (system) {
      if (sel?.type === 'sun') this.tab = 'star';
      this.renderTabs();
      this.body.append(...this.systemTab(this.tab));
    } else {
      const b = app.config.bodies[sel.index];
      if (!b) return;
      if (sel.type === 'moon') this.body.append(...this.moonCard(sel));
      else if (b.type === 'belt') this.body.append(...this.beltCard(sel));
      else this.body.append(...this.planetCard(sel));
    }
    this.body.scrollTop = 0;
  }

  renderTabs() {
    this.tabs.replaceChildren(
      ...SYSTEM_TABS.map(([id, label]) =>
        h('button.tab', {
          type: 'button',
          role: 'tab',
          'aria-selected': id === this.tab,
          onclick: () => {
            this.tab = id;
            if (id === 'star') this.app.select({ type: 'sun' });
            else if (this.app.selection?.type === 'sun') this.app.select(null);
            else this.refresh();
          },
        }, label),
      ),
    );
  }

  systemTab(tab) {
    const { app } = this;
    const get = () => app.config;
    const defaults = () => app.engine.defaults.system;
    const f = this.form({ get, defaults });
    const dice = (what, specs) => rollButton(`Randomize every ${what} setting`, () => f.rollAll(specs));
    switch (tab) {
      case 'system': {
        const sizes = MAP_SIZES.map(([v, l]) => [v, l]);
        return [
          section('Identity', f.build([
            { t: 'text', p: 'name', l: 'System', roll: () => app.engine.randomName(newSeed()) },
            { t: 'text', p: 'sector', l: 'Sector', roll: () => app.engine.randomName(newSeed()) },
            { t: 'seed', p: 'seed', l: 'Seed' },
          ])),
          section('Image', [
            ...f.build([
              {
                t: 'select', p: 'width', l: 'Preset', rand: false,
                options: [['', 'Custom'], ...sizes],
                value: (c) => (sizes.some(([v]) => v === `${c.width}x${c.height}`) ? `${c.width}x${c.height}` : ''),
                onChange: (v) => {
                  if (!v) return;
                  const [w, hh] = v.split('x').map(Number);
                  app.update((c) => {
                    c.width = w;
                    c.height = hh;
                  }, 'map size');
                },
              },
            ]),
            ...f.build(SYSTEM),
          ]),
          this.summary(),
        ];
      }
      case 'star':
        return [
          section('Star', [
            h('div.actions', button('dice', 'Random star', () => app.randomizeStar())),
            ...f.build([{
              t: 'select', p: 'sun.kind', l: 'Kind', rand: false,
              options: Object.entries(STAR_KINDS),
              value: (c) => c.sun.kind ?? 'main',
              onChange: (k) => app.changeStarKind(k),
              help: 'Choosing a kind reshapes the star: size, place, color, light and luminosity',
            }]),
            ...f.build(STAR),
          ], { actions: dice('star', STAR) }),
        ];
      case 'background':
        return [
          section('Sky', [
            h('p.hint', 'Every map shares the same starry sky. Random nebulas leave it as it is.'),
            h('div.actions', button('dice', 'Random nebulas', () => app.randomizeBackground())),
            ...f.build(BACKGROUND),
          ], { actions: dice('sky', BACKGROUND) }),
          ...this.nebulas(),
        ];
      case 'orbits':
        return [section('Orbits', f.build(ORBITS), { actions: dice('orbit', ORBITS) })];
      case 'light':
        return [section('Light on bodies', f.build(LIGHT), { actions: dice('light', LIGHT) })];
      case 'adjust':
        return [
          section('Adjust every body', [
            h('p.hint', 'Applied on top of each planet and moon. Bodies keep their own settings: reset to go back to the defaults (planets ×1.25, moons ×1.55, relief ×0.33).'),
            ...f.build(ADJUST),
            h('div.actions',
              button('reset', 'Reset', () => app.update((c) => (c.adjust = structuredClone(app.engine.defaults.system.adjust)), 'reset adjustments')),
              button('check', 'Bake into bodies', () => app.bakeAdjust())),
          ], { actions: dice('adjustment', ADJUST) }),
        ];
      case 'text':
        return [section('Text', [h('p.hint', 'Nothing is written on the map unless set here, or a planet has a label.'), ...f.build(TEXT)])];
      default:
        return [];
    }
  }

  summary() {
    const c = this.app.config;
    const planets = c.bodies.filter((b) => b.type === 'planet');
    const moons = planets.reduce((n, p) => n + (p.moons?.length ?? 0), 0);
    const belts = c.bodies.length - planets.length;
    const warnings = this.app.scene?.warnings ?? [];
    return section('Summary', [
      h('div.stats',
        h('div', h('b', planets.length), ' planets'),
        h('div', h('b', moons), ' moons'),
        h('div', h('b', belts), ' belts')),
      ...warnings.map((w) => h('p.warning', w)),
    ]);
  }

  nebulas() {
    const { app } = this;
    const list = app.config.background.nebulas;
    const out = list.map((_, i) => {
      const f = this.form({
        get: () => app.config.background.nebulas[i],
        defaults: () => app.engine.defaults.nebula,
        prefix: `background.nebulas[${i}]`,
      });
      return section(`Nebula ${i + 1}`, f.build(NEBULA), {
        open: list.length === 1,
        actions: [
          rollButton('Randomize every setting of this nebula', () => f.rollAll(NEBULA)),
          iconButton('trash', 'Remove nebula', () => app.update((c) => c.background.nebulas.splice(i, 1), 'remove nebula')),
        ],
      });
    });
    out.push(
      h('div.actions', button('plus', 'Add nebula', () =>
        app.update((c) => {
          const n = structuredClone(app.engine.defaults.nebula);
          n.seed = newSeed();
          c.background.nebulas.push(n);
        }, 'add nebula'))),
    );
    return out;
  }

  /** Header with a live thumbnail, name and quick actions. */
  card(sel, entry, subtitle, actions) {
    const canvas = h('canvas.card-thumb', { dataset: { size: 96 } });
    this.thumb = { canvas, sel };
    const f = this.form({ get: () => this.app.entryOf(sel), prefix: pathOf(sel) });
    const name = f.build([{ t: 'text', p: 'name', l: 'Name', roll: () => this.app.engine.randomName(newSeed()) }]);
    return h('div.card',
      h('div.card-top', canvas, h('div.card-names', h('div.card-title', entry.name || 'Unnamed'), h('div.card-sub', subtitle))),
      ...name,
      h('div.actions', actions));
  }

  planetCard(sel) {
    const { app } = this;
    const b = app.config.bodies[sel.index];
    const sb = app.scene.bodies[sel.index];
    const kinds = app.engine.kinds.map((k) => [k.name, app.engine.label(k.name)]);
    const f = this.form({ get: () => app.entryOf(sel), prefix: pathOf(sel), defaults: { radius: 30 } });
    const even = app.config.orbit.spacing === 'even';
    const lum = app.config.sun.luminosity ?? 1;
    const out = [
      this.card(sel, b, `${app.engine.label(b.kind)} · ${Math.round(sb.kelvin)} K · ${zoneOf(sb.kelvin)}`, [
        button('edit', 'Edit planet', () => app.editBody(sel), 'primary'),
        iconButton('dice', 'New look (R)', () => app.rerollSelected()),
        iconButton('wand', 'New world for this orbit', () => app.newWorldSelected()),
        iconButton('copy', 'Duplicate (Ctrl+D)', () => app.duplicateSelected()),
        iconButton('trash', 'Delete (Del)', () => app.deleteSelected()),
      ]),
      section('Planet', f.build([
        { t: 'select', p: 'kind', l: 'Kind', options: kinds, onChange: (k) => app.changeKind(sel, k) },
        { t: 'slider', p: 'radius', l: 'Radius', min: 3, max: 160, step: 0.5, log: true, hardMin: 0.5, rand: [14, 70] },
        ...ruinField('Spread into a belt', b.kind),
        { t: 'toggle', p: 'label', l: 'Name on map', rand: false },
        { t: 'toggle', p: 'highlight', l: 'Highlight', rand: false },
        { t: 'seed', p: 'seed', l: 'Seed' },
      ])),
      section('Orbit', [
        ...f.build([
          ...(even
            ? []
            : [{ t: 'optional', p: 'distance', l: 'Distance', min: 0.02, max: 200, step: 0.001, log: true, unit: 'AU', help: 'Orbital distance: sets the gaps and the temperature', auto: () => Number(kelvinToAu(sb.kelvin, lum).toFixed(3)) }]),
          { t: 'optional', p: 'x', l: 'Pinned at', min: 0, max: app.scene.width, step: 1, rand: false, help: 'Fixed position on the map (units), bypassing the spacing', auto: () => Math.round(sb.x) },
        ]),
        h('p.hint', even ? 'Even spacing: drag bodies on the map or in the list to reorder them.' : `Drag on the map to move; hold Alt to pin. Temperature here: ${Math.round(sb.kelvin)} K.`),
      ]),
      this.moonList(sel),
    ];
    return out;
  }

  moonList(sel) {
    const { app } = this;
    const b = app.config.bodies[sel.index];
    const rows = (b.moons ?? []).map((m, k) => {
      const msel = { type: 'moon', index: sel.index, moon: k };
      return h('div.mini-row', { onclick: () => app.select(msel), ondblclick: () => app.editBody(msel) },
        h('span.name', m.name || `Moon ${k + 1}`), h('span.sub', app.engine.label(m.kind)),
        iconButton('trash', 'Remove moon', (e) => {
          e.stopPropagation();
          app.removeMoon(sel.index, k);
        }));
    });
    return section(`Moons (${rows.length})`, [
      ...rows,
      h('div.actions', button('plus', 'Add moon', () => app.addMoon(sel.index))),
    ]);
  }

  moonCard(sel) {
    const { app } = this;
    const p = app.config.bodies[sel.index];
    const m = p.moons[sel.moon];
    const sm = app.scene.bodies[sel.index].moons[sel.moon];
    const kinds = app.engine.kinds.filter((k) => !k.giant).map((k) => [k.name, app.engine.label(k.name)]);
    const f = this.form({ get: () => app.entryOf(sel), prefix: pathOf(sel), defaults: { radius: 8 } });
    return [
      this.card(sel, m, `Moon of ${p.name || 'a planet'} · ${app.engine.label(m.kind)}`, [
        button('edit', 'Edit moon', () => app.editBody(sel), 'primary'),
        iconButton('dice', 'New look (R)', () => app.rerollSelected()),
        iconButton('wand', 'New moon', () => app.newWorldSelected()),
        iconButton('copy', 'Duplicate (Ctrl+D)', () => app.duplicateSelected()),
        iconButton('trash', 'Delete (Del)', () => app.deleteSelected()),
      ]),
      section('Moon', f.build([
        { t: 'select', p: 'kind', l: 'Kind', options: kinds, onChange: (k) => app.changeKind(sel, k) },
        { t: 'slider', p: 'radius', l: 'Radius', min: 1, max: 60, step: 0.25, log: true, hardMin: 0.5, rand: [6, 30] },
        ...ruinField('Spread into a ring around its planet', m.kind),
        { t: 'segmented', p: 'side', l: 'Side', options: [['above', 'Above'], ['below', 'Below']] },
        { t: 'optional', p: 'distance', l: 'Distance', min: 5, max: 600, step: 1, rand: [30, 200], help: 'From the planet along its orbital arc (units)', auto: () => Math.round(Math.abs(sm?.arc ?? 60)) },
        { t: 'toggle', p: 'label', l: 'Name on map', rand: false },
        { t: 'seed', p: 'seed', l: 'Seed' },
      ])),
      h('div.actions', button('planet', `Back to ${p.name || 'planet'}`, () => app.select({ type: 'body', index: sel.index }))),
    ];
  }

  beltCard(sel) {
    const { app } = this;
    const b = app.config.bodies[sel.index];
    const sb = app.scene.bodies[sel.index];
    const f = this.form({ get: () => app.entryOf(sel), prefix: pathOf(sel), defaults: () => app.engine.defaults.belt });
    const even = app.config.orbit.spacing === 'even';
    const lum = app.config.sun.luminosity ?? 1;
    return [
      h('div.card',
        h('div.card-top', h('span.card-thumb.belt-dot', icon('belt', 40)), h('div.card-names', h('div.card-title', b.name || 'Belt'), h('div.card-sub', `Asteroid belt · ${Math.round(sb.kelvin)} K`))),
        ...f.build([{ t: 'text', p: 'name', l: 'Name' }]),
        h('div.actions',
          button('dice', 'New belt', () => app.rerollSelected()),
          iconButton('copy', 'Duplicate', () => app.duplicateSelected()),
          iconButton('trash', 'Delete', () => app.deleteSelected()))),
      section('Orbit', f.build([
        ...(even ? [] : [{ t: 'optional', p: 'distance', l: 'Distance', min: 0.02, max: 200, step: 0.001, log: true, unit: 'AU', auto: () => Number(kelvinToAu(sb.kelvin, lum).toFixed(3)) }]),
        { t: 'optional', p: 'x', l: 'Pinned at', min: 0, max: app.scene.width, step: 1, rand: false, auto: () => Math.round(sb.x) },
      ])),
      section('Belt', f.build(BELT), { actions: rollButton('Randomize every belt setting', () => f.rollAll(BELT)) }),
    ];
  }
}
