// Form fields bound to a path in an object.
//
// A Form reads its object through `get()` and writes with `set(path, value,
// {key, live})`. Fields never hold state: `refresh()` re-reads every value,
// so undo, re-rolls and drags elsewhere show up at once. Specs (see
// schema.js) describe fields as data:
//   {t: 'slider', p: 'surface.scale', l: 'Scale', min, max, step, unit, help, when, rand}
//
// Every field gets a dice button (or Alt+click on its label) that gives it a
// random value on its own; `rollAll` re-rolls a whole section at once.

import { getPath, setPath } from './store.js';
import { h, icon, clamp } from './dom.js';
import { newSeed } from './engine.js';

const decimals = (step) => (step >= 1 ? 0 : Math.min(4, Math.ceil(-Math.log10(step))));

export class Form {
  /** `setMany(pairs)`: writes several `[path, value]` at once (one undo step). */
  constructor({ get, set, setMany = null, defaults = null, prefix = '' }) {
    this.get = get;
    this.set = set;
    this.setMany = setMany;
    this.defaults = defaults;
    this.prefix = prefix;
    this.fields = [];
  }

  /**
   * A random value for field `s`, or undefined when it has none. `rand` may
   * be a function of the object (`obj`), for ranges that follow other fields.
   */
  rollOf(s, obj = this.get()) {
    const roll = ROLLS[s.t];
    if (!roll || s.rand === false) return undefined;
    const spec = typeof s.rand === 'function' ? { ...s, rand: s.rand(obj) } : s;
    return roll(spec, getPath(obj, s.p));
  }

  /** Gives field `s` a random value (one undo step). */
  roll(s) {
    const v = this.rollOf(s);
    if (v === undefined) return;
    if (s.onChange) s.onChange(v);
    else this.write(s.p, v, { key: null });
  }

  /** Gives every shown field of `specs` a random value, at once. */
  rollAll(specs) {
    const obj = this.get();
    // Rolled in order on a copy: a range that follows another field (the
    // star's center follows its radius) sees that field's new value.
    const work = structuredClone(obj);
    const pairs = [];
    for (const s of specs) {
      if (s.keep || s.onChange || (s.when && !s.when(obj))) continue;
      const v = this.rollOf(s, work);
      if (v === undefined) continue;
      setPath(work, s.p, v);
      pairs.push([this.full(s.p), v]);
    }
    if (!pairs.length) return;
    if (this.setMany) this.setMany(pairs);
    else for (const [p, v] of pairs) this.set(p, v, { key: null });
  }

  full(path) {
    return this.prefix ? `${this.prefix}.${path}` : path;
  }

  value(path) {
    return getPath(this.get(), path);
  }

  write(path, value, opts = {}) {
    this.set(this.full(path), value, { key: this.full(path), ...opts });
  }

  defaultOf(path) {
    const d = typeof this.defaults === 'function' ? this.defaults() : this.defaults;
    return d ? getPath(d, path) : undefined;
  }

  /** Builds the fields of `specs` (see schema.js). */
  build(specs) {
    return specs.map((s) => this.field(s)).filter(Boolean);
  }

  field(s) {
    const make = FIELDS[s.t];
    if (!make) throw new Error(`unknown field type ${s.t}`);
    const el = make(this, s);
    const entry = { el, spec: s, refresh: el._refresh };
    this.fields.push(entry);
    entry.refresh?.();
    this.applyWhen(entry);
    return el;
  }

  applyWhen(f) {
    if (f.spec.when) f.el.hidden = !f.spec.when(this.get());
  }

  refresh() {
    for (const f of this.fields) {
      if (!f.el.isConnected) continue;
      this.applyWhen(f);
      if (!f.el.hidden) f.refresh?.();
    }
  }
}

/** Whether field `s` gets a dice of its own (seeds and names have theirs). */
const rollable = (s) => !!ROLLS[s.t] && s.rand !== false && s.t !== 'seed' && s.t !== 'text';

function row(s, control, { reset = null, wide = false, form = null } = {}) {
  const label = h('label.field-label', { title: s.help ?? '' }, s.l);
  const tips = [s.help];
  if (reset) {
    tips.push('Double-click to reset');
    label.addEventListener('dblclick', reset);
  }
  let dice = null;
  if (form && rollable(s)) {
    tips.push('Alt+click for a random value');
    label.addEventListener('click', (e) => {
      if (!e.altKey) return;
      e.preventDefault();
      form.roll(s);
    });
    dice = h('button.field-dice', { type: 'button', title: `Random ${String(s.l).toLowerCase() || 'value'}`, onclick: () => form.roll(s) }, icon('die', 14));
  }
  label.title = tips.filter(Boolean).join('\n');
  const el = h(`div.field${wide ? '.wide' : ''}`, { dataset: { path: s.p } }, label, control, dice);
  if (dice) el.classList.add('has-dice');
  return el;
}

/** A dice for a section header: re-rolls the section's fields. */
export function rollButton(title, onclick) {
  return h('button.icon-btn.section-dice', {
    type: 'button',
    title,
    onclick: (e) => {
      e.stopPropagation();
      onclick();
    },
  }, icon('die', 16));
}

function slider(form, s) {
  const min = s.min ?? 0;
  const max = s.max ?? 1;
  const step = s.step ?? (max - min) / 100;
  const dec = s.dec ?? decimals(step);
  // `log`: the track maps exponentially (for sizes and scales spanning decades).
  const toT = (v) => (s.log ? Math.log(v / min) / Math.log(max / min) : (v - min) / (max - min));
  const fromT = (t) => (s.log ? min * (max / min) ** t : min + t * (max - min));
  const range = h('input.range', { type: 'range', min: 0, max: 1000, step: 1 });
  const num = h('input.num', { type: 'number', step, inputmode: 'decimal' });
  const unit = s.unit ? h('span.unit', s.unit) : null;
  const paint = (v) => {
    const t = clamp(toT(v), 0, 1);
    range.value = Math.round(t * 1000);
    range.style.setProperty('--fill', `${t * 100}%`);
  };
  const round = (v) => {
    const q = Math.round(v / step) * step;
    return Number(q.toFixed(dec));
  };
  range.addEventListener('input', () => {
    const v = round(fromT(range.value / 1000));
    num.value = v;
    range.style.setProperty('--fill', `${(range.value / 10).toFixed(1)}%`);
    form.write(s.p, v, { live: true });
  });
  range.addEventListener('change', () => form.write(s.p, round(fromT(range.value / 1000))));
  num.addEventListener('change', () => {
    const v = Number(num.value);
    if (!Number.isFinite(v)) return;
    // Typed values may leave the slider's range (the core validates).
    const out = s.int ? Math.round(v) : v;
    form.write(s.p, clamp(out, s.hardMin ?? -Infinity, s.hardMax ?? Infinity));
  });
  const el = row(s, h('div.slider', range, num, unit), {
    form,
    reset: () => {
      const d = form.defaultOf(s.p);
      if (d !== undefined) form.write(s.p, d, { key: null });
    },
  });
  el._refresh = () => {
    const v = form.value(s.p);
    if (typeof v !== 'number') return;
    if (document.activeElement !== num && el.getRootNode().activeElement !== num) num.value = Number(v.toFixed(dec));
    paint(v);
  };
  return el;
}

function color(form, s) {
  const input = h('input.color', { type: 'color' });
  const hex = h('input.hex', { type: 'text', maxlength: 7, spellcheck: false });
  input.addEventListener('input', () => {
    hex.value = input.value;
    form.write(s.p, input.value, { live: true });
  });
  input.addEventListener('change', () => form.write(s.p, input.value));
  hex.addEventListener('change', () => {
    const v = hex.value.trim();
    if (/^#?[0-9a-f]{6}$/i.test(v)) form.write(s.p, v.startsWith('#') ? v : `#${v}`);
    else el._refresh();
  });
  const el = row(s, h('div.colorpick', input, hex), {
    form,
    reset: () => {
      const d = form.defaultOf(s.p);
      if (d !== undefined) form.write(s.p, d, { key: null });
    },
  });
  el._refresh = () => {
    const v = form.value(s.p);
    if (typeof v !== 'string') return;
    input.value = v.slice(0, 7);
    if (el.getRootNode().activeElement !== hex) hex.value = v;
  };
  return el;
}

function select(form, s) {
  const opts = typeof s.options === 'function' ? s.options() : s.options;
  const sel = h(
    'select.select',
    { onchange: () => (s.onChange ? s.onChange(sel.value) : form.write(s.p, sel.value, { key: null })) },
    opts.map((o) => (Array.isArray(o) ? h('option', { value: o[0] }, o[1]) : h('option', { value: o }, o))),
  );
  const el = row(s, sel, { form });
  el._refresh = () => {
    // `value(obj)`: a value computed from the object instead of read at `p`.
    const v = s.value ? s.value(form.get()) : form.value(s.p);
    if (v != null) sel.value = v;
  };
  return el;
}

/** Segmented buttons for a few choices. */
function segmented(form, s) {
  const box = h('div.segmented', { role: 'radiogroup' });
  const buttons = s.options.map((o) => {
    const [value, label] = Array.isArray(o) ? o : [o, o];
    const b = h('button', { type: 'button', role: 'radio', onclick: () => form.write(s.p, value, { key: null }) }, label);
    b.dataset.value = value;
    box.append(b);
    return b;
  });
  const el = row(s, box, { form });
  el._refresh = () => {
    const v = String(form.value(s.p));
    for (const b of buttons) b.setAttribute('aria-checked', b.dataset.value === v);
  };
  return el;
}

function toggle(form, s) {
  const input = h('input', { type: 'checkbox', onchange: () => form.write(s.p, input.checked, { key: null }) });
  const el = row(s, h('label.switch', input, h('span.track')), { form });
  el.classList.add('inline');
  el._refresh = () => {
    input.checked = !!form.value(s.p);
  };
  return el;
}

function text(form, s) {
  const input = h('input.text', { type: 'text', placeholder: s.placeholder ?? '', spellcheck: false });
  input.addEventListener('input', () => form.write(s.p, input.value, { live: true }));
  input.addEventListener('change', () => form.write(s.p, input.value));
  const roll = s.roll ? h('button.icon-btn', { type: 'button', title: 'Random name', onclick: () => form.write(s.p, s.roll(), { key: null }) }, icon('dice')) : null;
  const el = row(s, h('div.textrow', input, roll), { wide: true });
  el._refresh = () => {
    const v = form.value(s.p) ?? '';
    if (el.getRootNode().activeElement !== input) input.value = v;
  };
  return el;
}

/** A number that may be unset ("auto"): a switch and a slider. */
function optional(form, s) {
  const on = h('input', { type: 'checkbox' });
  const inner = slider(form, { ...s, l: '' });
  const control = inner.querySelector('.slider');
  on.addEventListener('change', () => {
    const v = on.checked ? (form.value(s.p) ?? s.auto?.(form.get()) ?? s.min ?? 0) : undefined;
    form.write(s.p, v, { key: null });
  });
  const autoTag = h('span.auto-tag', 'auto');
  const el = row(s, h('div.optional', h('label.switch.small', on, h('span.track')), control, autoTag), { form });
  el._refresh = () => {
    const v = form.value(s.p);
    const set = v !== undefined && v !== null;
    on.checked = set;
    control.classList.toggle('disabled', !set);
    autoTag.hidden = set;
    control.hidden = !set;
    if (set) inner._refresh();
  };
  return el;
}

function seed(form, s) {
  const num = h('input.num.seed', { type: 'text', inputmode: 'numeric', spellcheck: false });
  num.addEventListener('change', () => {
    const v = Number(num.value.replace(/\D/g, ''));
    if (Number.isSafeInteger(v)) form.write(s.p, v, { key: null });
  });
  const roll = h('button.icon-btn', { type: 'button', title: 'New seed (same settings, new shapes)', onclick: () => form.write(s.p, newSeed(), { key: null }) }, icon('dice'));
  const el = row(s, h('div.seedrow', num, roll));
  el._refresh = () => {
    const v = form.value(s.p);
    if (el.getRootNode().activeElement !== num) num.value = v ?? '';
  };
  return el;
}

/** A section heading inside a field list. */
function heading(form, s) {
  const el = h('div.field-heading', s.l);
  el._refresh = null;
  return el;
}

// ---- gradients ---------------------------------------------------------------

const toRgb = (hex) => {
  const n = parseInt(hex.slice(1, 7), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
const toHex = (rgb) => `#${rgb.map((v) => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('')}`;

/** Color of a gradient at `t` (stops are [position, "#rrggbb"]). */
export function sampleGradient(stops, t) {
  if (!stops.length) return '#808080';
  if (t <= stops[0][0]) return stops[0][1];
  for (let i = 1; i < stops.length; i++) {
    const [p1, c1] = stops[i];
    if (t <= p1) {
      const [p0, c0] = stops[i - 1];
      const k = (t - p0) / Math.max(p1 - p0, 1e-6);
      const a = toRgb(c0);
      const b = toRgb(c1);
      return toHex(a.map((v, j) => v + (b[j] - v) * k));
    }
  }
  return stops[stops.length - 1][1];
}

export function gradientCss(stops) {
  if (!stops?.length) return '#444';
  return `linear-gradient(90deg, ${stops.map(([p, c]) => `${c} ${(p * 100).toFixed(1)}%`).join(', ')})`;
}

// ---- random values -------------------------------------------------------------

const rnd = (a, b) => a + Math.random() * (b - a);

function hexToHsl(hex) {
  const [r, g, b] = toRgb(hex).map((v) => v / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const hue = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [hue * 60, s, l];
}

function hslToHex(hue, s, l) {
  const h12 = ((((hue % 360) + 360) % 360) / 360) * 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n) => {
    const k = (n + h12) % 12;
    return (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))) * 255;
  };
  return toHex([f(0), f(8), f(4)]);
}

/** Within `rand` (or the slider's range), log-uniform on log sliders. */
function rollNumber(s) {
  const [lo, hi] = Array.isArray(s.rand) ? s.rand : [s.min ?? 0, s.max ?? 1];
  let v = s.log && lo > 0 ? lo * (hi / lo) ** Math.random() : rnd(lo, hi);
  const step = s.step ?? (hi - lo) / 100;
  v = Math.round(v / step) * step;
  if (s.int) v = Math.round(v);
  return Number(v.toFixed(decimals(step)));
}

/** A new hue, about as light and saturated: pale ice stays pale. */
function rollColor(hex) {
  const [, s, l] = hexToHsl(hex);
  const sat = s < 0.06 ? rnd(0.08, 0.35) : clamp(s * rnd(0.8, 1.25), 0, 1);
  return hslToHex(Math.random() * 360, sat, l);
}

/** The gradient turned to new hues, keeping its light-to-dark profile. */
function rollGradient(stops) {
  const turn = Math.random() * 360;
  const k = rnd(0.8, 1.3);
  return stops.map(([p, c]) => {
    const [hue, s, l] = hexToHsl(c);
    const sat = s < 0.06 ? s + rnd(0.05, 0.25) : s * k;
    return [p, hslToHex(hue + turn + rnd(-14, 14), clamp(sat, 0, 1), l)];
  });
}

/** Another option than the current one. */
function rollOption(options, current) {
  const values = options.map((o) => (Array.isArray(o) ? o[0] : o));
  const others = values.filter((v) => String(v) !== String(current));
  const pool = others.length ? others : values;
  return pool[Math.floor(Math.random() * pool.length)];
}

const ROLLS = {
  slider: (s) => rollNumber(s),
  optional: (s) => rollNumber(s),
  color: (s, v) => rollColor(typeof v === 'string' ? v : '#808080'),
  gradient: (s, v) => (Array.isArray(v) && v.length ? rollGradient(v) : undefined),
  segmented: (s, v) => rollOption(s.options, v),
  select: (s, v) => rollOption(typeof s.options === 'function' ? s.options() : s.options, v),
  toggle: (s, v) => !v,
  seed: () => newSeed(),
  text: (s) => s.roll?.(),
};

/**
 * Gradient editor: drag stops along the bar, click the bar to add one,
 * pick a stop to change its color, drag it off the bar (or Delete) to remove.
 */
function gradient(form, s) {
  const bar = h('div.grad-bar');
  const stopsBox = h('div.grad-stops');
  const colorIn = h('input.color', { type: 'color' });
  const posIn = h('input.num', { type: 'number', min: 0, max: 1, step: 0.01 });
  const del = h('button.icon-btn', { type: 'button', title: 'Remove stop' }, icon('trash'));
  const editor = h('div.grad-edit', colorIn, posIn, del);
  let selected = 0;
  const stops = () => structuredClone(form.value(s.p) ?? []);
  const write = (v, live = false) => form.write(s.p, v, { live });

  const sorted = (list) => {
    const keep = list[selected];
    list.sort((a, b) => a[0] - b[0]);
    selected = list.indexOf(keep);
    return list;
  };

  bar.addEventListener('pointerdown', (e) => {
    if (e.target !== bar) return;
    const r = bar.getBoundingClientRect();
    const t = clamp((e.clientX - r.left) / r.width, 0, 1);
    const list = stops();
    list.push([Number(t.toFixed(3)), sampleGradient(list, t)]);
    selected = list.length - 1;
    write(sorted(list));
  });
  colorIn.addEventListener('input', () => {
    const list = stops();
    if (!list[selected]) return;
    list[selected][1] = colorIn.value;
    write(list, true);
  });
  colorIn.addEventListener('change', () => {
    const list = stops();
    if (list[selected]) {
      list[selected][1] = colorIn.value;
      write(list);
    }
  });
  posIn.addEventListener('change', () => {
    const list = stops();
    if (!list[selected]) return;
    list[selected][0] = clamp(Number(posIn.value) || 0, 0, 1);
    write(sorted(list));
  });
  const remove = () => {
    const list = stops();
    if (list.length <= 1) return;
    list.splice(selected, 1);
    selected = Math.max(0, selected - 1);
    write(list);
  };
  del.addEventListener('click', remove);

  const handles = [];
  const draw = () => {
    const list = form.value(s.p) ?? [];
    bar.style.background = gradientCss(list);
    while (handles.length > list.length) handles.pop().remove();
    while (handles.length < list.length) {
      const i = handles.length;
      const handle = h('div.grad-stop', { tabindex: 0 });
      handle.addEventListener('pointerdown', (e) => dragStop(e, handles.indexOf(handle)));
      handle.addEventListener('keydown', (e) => {
        if (e.key === 'Delete' || e.key === 'Backspace') remove();
      });
      handles.push(handle);
      stopsBox.append(handle);
      void i;
    }
    selected = clamp(selected, 0, Math.max(0, list.length - 1));
    list.forEach(([p, c], i) => {
      const hd = handles[i];
      hd.style.left = `${p * 100}%`;
      hd.style.setProperty('--c', c);
      hd.classList.toggle('selected', i === selected);
    });
    if (list[selected]) {
      colorIn.value = list[selected][1].slice(0, 7);
      if (el.getRootNode().activeElement !== posIn) posIn.value = list[selected][0];
    }
    del.disabled = list.length <= 1;
  };

  const dragStop = (e, i) => {
    e.preventDefault();
    selected = i;
    draw();
    const r = bar.getBoundingClientRect();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    let removed = false;
    const move = (ev) => {
      const list = stops();
      if (!list[selected]) return;
      const off = Math.abs(ev.clientY - (r.top + r.height / 2)) > 46 && list.length > 1;
      target.classList.toggle('removing', off);
      removed = off;
      list[selected][0] = Number(clamp((ev.clientX - r.left) / r.width, 0, 1).toFixed(3));
      write(sorted(list), true);
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
      target.classList.remove('removing');
      if (removed) remove();
      else write(stops());
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
  };

  const flip = h('button.icon-btn', {
    type: 'button',
    title: 'Reverse',
    onclick: () => write(stops().map(([p, c]) => [Number((1 - p).toFixed(3)), c]).reverse()),
  }, icon('reset'));
  const el = row(s, h('div.gradient', h('div.grad-track', bar, stopsBox), h('div.grad-tools', editor, flip)), {
    wide: true,
    form,
    reset: () => {
      const d = form.defaultOf(s.p);
      if (d !== undefined) form.write(s.p, d, { key: null });
    },
  });
  el._refresh = draw;
  return el;
}

/** A free-form element from the spec: {t: 'custom', make: (form) => el}. */
function custom(form, s) {
  const el = s.make(form);
  el._refresh ??= null;
  return el;
}

const FIELDS = { slider, color, select, segmented, toggle, text, optional, seed, gradient, heading, custom };

/** A collapsible group of fields. */
export function section(title, children, { open = true, actions = null, id = null } = {}) {
  const head = h('button.section-head', { type: 'button', 'aria-expanded': open }, icon('chevron', 14), h('span', title));
  const body = h('div.section-body', children);
  const sec = h('section.section', { dataset: { section: id ?? title } }, h('div.section-top', head, actions), body);
  sec.classList.toggle('collapsed', !open);
  head.addEventListener('click', () => {
    const collapsed = sec.classList.toggle('collapsed');
    head.setAttribute('aria-expanded', !collapsed);
  });
  return sec;
}
