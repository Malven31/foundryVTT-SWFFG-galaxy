// The planet editor: opens beside the zoomed-in body. Everything done here
// is one undo step: Validate keeps it, Cancel (Esc) puts the body back.

import { h, icon, iconButton, button, kindLabel } from './dom.js';
import { Form, section, sampleGradient, rollButton } from './fields.js';
import { LOOK_SECTIONS, RINGS } from './schema.js';
import { pathOf, sameSelection, zoneOf } from './edit.js';
import { newSeed } from './engine.js';

/**
 * A color that stands for a look: the bands of a giant, its seas if mostly
 * water (or glowing lava), its glowing veins, else its land.
 */
export function swatch(look) {
  const s = look.surface ?? {};
  if (s.style === 'banded') return sampleGradient(s.gradient ?? [], 0.5);
  const sea = s.ocean_coverage ?? 0;
  if (sea > 0.5 || (sea > 0.2 && (s.emission ?? 0) > 0.5)) return sampleGradient(s.ocean_gradient ?? [], 0.7);
  if ((s.cracks ?? 0) > 0.5 && (s.crack_glow ?? 0) > 0.5 && s.crack_color) return s.crack_color;
  return sampleGradient(s.gradient ?? [], 0.35);
}

export class PlanetEditor {
  constructor(app) {
    this.app = app;
    this.targets = h('div.targets');
    this.body = h('div.panel-body');
    this.el = h(
      'aside.panel.editor',
      { 'aria-label': 'Planet editor' },
      h('div.editor-head', this.targets),
      this.body,
      h('div.editor-foot',
        h('span.hint', 'Ctrl+Z undoes · Esc cancels · Ctrl+Enter validates'),
        h('span.grow'),
        button('close', 'Cancel', () => app.cancelEdit(), 'ghost'),
        button('check', 'Validate', () => app.validateEdit(), 'primary')),
    );
    this.sel = null;
    this.forms = [];
    this.key = '';
  }

  open(sel) {
    this.sel = sel;
    this.key = '';
    this.refresh();
  }

  close() {
    this.sel = null;
  }

  /** Switches between the planet and its moons without leaving the editor. */
  retarget(sel) {
    if (sameSelection(sel, this.sel)) return;
    this.sel = sel;
    this.app.select(sel);
    this.app.view.enterFocus(sel);
    this.refresh();
  }

  entry() {
    return this.app.entryOf(this.sel);
  }

  structure() {
    const e = this.entry();
    const p = this.app.config.bodies[this.sel.index];
    return JSON.stringify([this.sel, e?.kind, !!e?.rings, p.moons?.length ?? 0, this.app.userPresets().map((u) => u.name)]);
  }

  refresh() {
    if (!this.sel || !this.entry()) return;
    const key = this.structure();
    if (key !== this.key) {
      this.key = key;
      this.render();
    } else {
      for (const f of this.forms) f.refresh();
      this.renderTargets();
      const e = this.entry();
      const name = this.body.querySelector('.big-name');
      if (name) name.textContent = e.name || (this.sel.type === 'moon' ? 'Unnamed moon' : 'Unnamed world');
    }
  }

  form(opts) {
    const f = new Form({ set: (p, v, o) => this.app.set(p, v, o), setMany: (pairs) => this.app.setMany(pairs), ...opts });
    this.forms.push(f);
    return f;
  }

  renderTargets() {
    const { app } = this;
    const p = app.config.bodies[this.sel.index];
    const chip = (sel, label, kind) =>
      h('button.target', {
        type: 'button',
        'aria-pressed': sameSelection(sel, this.sel),
        onclick: () => this.retarget(sel),
      }, h('span.dot', { style: { background: swatch(app.entryOf(sel)) } }), h('span', label || kindLabel(kind)));
    this.targets.replaceChildren(
      chip({ type: 'body', index: this.sel.index }, p.name || 'Planet', p.kind),
      ...(p.moons ?? []).map((m, k) => chip({ type: 'moon', index: this.sel.index, moon: k }, m.name || `Moon ${k + 1}`, m.kind)),
      iconButton('plus', 'Add a moon', () => {
        const moon = app.addMoon(this.sel.index, { select: false });
        if (moon != null) this.retarget({ type: 'moon', index: this.sel.index, moon });
      }),
    );
  }

  render() {
    const { app } = this;
    const sel = this.sel;
    const e = this.entry();
    const isMoon = sel.type === 'moon';
    const sb = app.scene.bodies[sel.index];
    this.forms = [];
    this.renderTargets();
    const path = pathOf(sel);
    const f = this.form({ get: () => this.entry(), prefix: path, defaults: () => app.engine.preset(this.entry().kind) });

    const kinds = app.engine.kinds.filter((k) => !isMoon || !k.giant);
    const fits = (k) => sb.kelvin >= k.min_kelvin && sb.kelvin <= k.max_kelvin;
    const chip = (k) =>
      h('button.chip', {
        type: 'button',
        title: `${k.description}${fits(k) ? '' : `\n(usually ${Math.round(k.min_kelvin)}-${Math.round(k.max_kelvin)} K; this orbit is ${Math.round(sb.kelvin)} K)`}`,
        'aria-pressed': e.kind === k.name,
        class: fits(k) ? 'fits' : 'off-zone',
        onclick: () => app.changeKind(sel, k.name),
      }, h('span.dot', { style: { background: swatch(app.engine.preset(k.name)) } }), kindLabel(k.name),
      k.famous ? h('span.ref', k.famous) : null);
    // Kinds come grouped by family (famous, verdant, water, arid, giants...).
    const groups = [];
    for (const k of kinds) {
      const g = k.group ?? 'kinds';
      if (groups.at(-1)?.name !== g) groups.push({ name: g, kinds: [] });
      groups.at(-1).kinds.push(k);
    }
    const presetChips = h('div.kind-groups',
      groups.map((g) => h('div.kind-group', h('span.kind-group-label', g.name), h('div.chips', g.kinds.map(chip)))));

    const user = app.userPresets();
    const userChips = h('div.chips',
      user.map((u) =>
        h('span.chip.user', {},
          h('button', { type: 'button', title: `Apply "${u.name}" (keeps size and place)`, onclick: () => app.applyUserPreset(sel, u) },
            h('span.dot', { style: { background: swatch(u.look) } }), u.name),
          h('button.x', { type: 'button', title: 'Delete this look', onclick: () => app.deleteUserPreset(u.name) }, icon('close', 12))),
      ),
      button('save', 'Save look', () => app.saveUserPreset(sel), 'small'));

    const identity = f.build([
      { t: 'text', p: 'name', l: 'Name', roll: () => app.engine.randomName(newSeed()) },
      { t: 'slider', p: 'radius', l: 'Radius', min: isMoon ? 1 : 3, max: isMoon ? 60 : 160, step: 0.25, log: true, hardMin: 0.5 },
      { t: 'seed', p: 'seed', l: 'Seed' },
    ]);

    const ringsToggle = {
      t: 'custom',
      make: (form) => {
        const input = h('input', { type: 'checkbox' });
        input.addEventListener('change', () =>
          form.write('rings', input.checked ? structuredClone(app.engine.preset(this.entry().kind).rings ?? app.engine.defaults.rings) : undefined, { key: null }));
        const el = h('div.field.inline', h('label.field-label', 'Rings'), h('label.switch', input, h('span.track')));
        el._refresh = () => (input.checked = !!form.value('rings'));
        return el;
      },
    };

    const sections = [
      h('div.editor-title',
        h('div.big-name', e.name || (isMoon ? 'Unnamed moon' : 'Unnamed world')),
        h('div.sub', `${app.engine.label(e.kind)} · ${Math.round(sb.kelvin)} K · ${zoneOf(sb.kelvin)} orbit`)),
      h('div.actions',
        button('dice', 'New look', () => app.rerollSelected(), 'primary'),
        button('wand', isMoon ? 'New moon' : 'New world', () => app.newWorldSelected()),
        iconButton('reset', 'Back to the kind preset', () => app.resetToPreset(sel))),
      section('Kind', [presetChips, h('div.subhead', 'My looks'), userChips], { id: 'kind' }),
      section('Body', [...identity, ...f.build([ringsToggle])], { id: 'body' }),
      ...LOOK_SECTIONS.map(([id, title, specs, open]) =>
        section(title, f.build(specs), {
          open: this.openSections?.[id] ?? open,
          id,
          actions: rollButton(`Randomize every ${title.toLowerCase()} setting`, () => f.rollAll(specs)),
        })),
    ];
    if (e.rings) {
      sections.push(section('Rings', f.build(RINGS), {
        open: this.openSections?.rings ?? true,
        id: 'rings',
        actions: rollButton('Randomize every ring setting', () => f.rollAll(RINGS)),
      }));
    }
    this.body.replaceChildren(...sections);
    // Remember which sections are open across bodies and sessions.
    this.body.querySelectorAll('.section').forEach((sec) => {
      sec.querySelector('.section-head').addEventListener('click', () => {
        this.openSections = { ...this.openSections, [sec.dataset.section]: !sec.classList.contains('collapsed') };
      });
    });
  }
}
