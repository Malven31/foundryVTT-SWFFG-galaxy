// Tiny DOM helpers.

/**
 * Creates an element: h('div.card.wide', {title: 'x', onclick}, child, ...).
 * Attributes starting with `on` become listeners; `style` may be an object;
 * `dataset` sets data attributes; children may be strings, nodes or arrays.
 */
export function h(tag, attrs = {}, ...children) {
  const [name, ...classes] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (classes.length) el.className = classes.join(' ');
  if (attrs != null && (typeof attrs !== 'object' || attrs instanceof Node || Array.isArray(attrs))) {
    children.unshift(attrs);
    attrs = {};
  }
  for (const [k, v] of Object.entries(attrs ?? {})) {
    if (k.startsWith('aria-')) {
      if (v != null) el.setAttribute(k, String(v));
      continue;
    }
    if (k === 'spellcheck') {
      el.spellcheck = !!v;
      continue;
    }
    if (v == null || v === false) continue;
    if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
    else if (k === 'style' && typeof v === 'object') {
      for (const [p, s] of Object.entries(v)) {
        if (p.startsWith('--')) el.style.setProperty(p, s);
        else el.style[p] = s;
      }
    }
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k === 'class') el.className += ` ${v}`;
    else if (k in el && typeof v !== 'string') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  append(el, children);
  return el;
}

function append(el, children) {
  for (const c of children) {
    if (c == null || c === false) continue;
    if (Array.isArray(c)) append(el, c);
    else el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
}

/** Line icons (24px grid, stroke). */
const ICONS = {
  dice: 'M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M8.5 8.5h.01 M15.5 8.5h.01 M12 12h.01 M8.5 15.5h.01 M15.5 15.5h.01',
  // A die for small sizes: three bold pips.
  die: 'M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z M8 8m-1 0a1 1 0 1 0 2 0a1 1 0 1 0-2 0 M12 12m-1 0a1 1 0 1 0 2 0a1 1 0 1 0-2 0 M16 16m-1 0a1 1 0 1 0 2 0a1 1 0 1 0-2 0',
  undo: 'M9 14 4 9l5-5 M4 9h10.5a5.5 5.5 0 0 1 0 11H11',
  redo: 'm15 14 5-5-5-5 M20 9H9.5a5.5 5.5 0 0 0 0 11H13',
  plus: 'M12 5v14 M5 12h14',
  trash: 'M3 6h18 M8 6V4h8v2 M19 6l-1 14H6L5 6',
  copy: 'M9 9h11v11H9z M5 15H4V4h11v1',
  lock: 'M5 11h14v10H5z M8 11V7a4 4 0 0 1 8 0v4',
  unlock: 'M5 11h14v10H5z M8 11V7a4 4 0 0 1 7.5-2',
  edit: 'M12 20h9 M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z',
  check: 'M20 6 9 17l-5-5',
  close: 'M18 6 6 18 M6 6l12 12',
  folder: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
  save: 'M5 3h11l3 3v13a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M7 3v5h8V3 M7 21v-7h10v7',
  image: 'M3 5h18v14H3z M3 16l5-5 4 4 3-3 6 6 M15.5 9h.01',
  file: 'M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z M14 3v6h6',
  sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M12 2v2 M12 20v2 M4.9 4.9l1.4 1.4 M17.7 17.7l1.4 1.4 M2 12h2 M20 12h2 M4.9 19.1l1.4-1.4 M17.7 6.3l1.4-1.4',
  fit: 'M4 9V4h5 M20 9V4h-5 M4 15v5h5 M20 15v5h-5',
  grip: 'M9 6h.01 M15 6h.01 M9 12h.01 M15 12h.01 M9 18h.01 M15 18h.01',
  chevron: 'm6 9 6 6 6-6',
  reset: 'M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5',
  shrink: 'M4 14h6v6 M20 10h-6V4 M14 10l7-7 M3 21l7-7',
  planet: 'M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z M3.5 15.5c-1.5 2 .5 3 4 2.2 3-.7 7-2.6 10-5 3.2-2.5 4.6-4.8 3.2-5.6-.9-.5-2.4-.3-4.2.4',
  belt: 'M4 18c4-1 7-6 8-12 M8 20c3-2 6-8 6-15 M11 13h.01 M6 15h.01 M13 8h.01 M9 18h.01 M15 14h.01',
  moon: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z',
  export: 'M12 3v12 M7 8l5-5 5 5 M5 21h14',
  scene: 'M3 4h18v16H3z M3 9h18 M9 20V9',
  wand: 'm15 4 5 5 M3 21l12-12 M17 2v3 M21 6h-3 M19 9v2',
  eye: 'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
};

export function icon(name, size = 16) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', size);
  svg.setAttribute('height', size);
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', ICONS[name] ?? ICONS.plus);
  svg.append(path);
  return svg;
}

/** An icon button. */
export function iconButton(name, title, onclick, cls = '') {
  return h(`button.icon-btn${cls ? `.${cls}` : ''}`, { type: 'button', title, 'aria-label': title, onclick }, icon(name));
}

/** A button with an icon and a label. */
export function button(name, label, onclick, cls = '') {
  return h(`button.btn${cls ? `.${cls}` : ''}`, { type: 'button', onclick }, name ? icon(name) : null, h('span', label));
}

/**
 * A dropdown menu anchored to `anchor`. Items: {label, icon?, onclick, hint?,
 * disabled?} or '-' for a separator.
 */
export function openMenu(root, anchor, items) {
  closeMenus(root);
  const menu = h('div.menu', { role: 'menu' });
  for (const it of items) {
    if (it === '-') {
      menu.append(h('div.menu-sep'));
      continue;
    }
    menu.append(
      h(
        'button.menu-item',
        {
          type: 'button',
          disabled: !!it.disabled,
          onclick: () => {
            closeMenus(root);
            it.onclick?.();
          },
        },
        it.icon ? icon(it.icon) : h('span.icon-space'),
        h('span.menu-label', it.label),
        it.hint ? h('span.menu-hint', it.hint) : null,
      ),
    );
  }
  const host = root.querySelector('.ssg') ?? root;
  host.append(menu);
  const a = anchor.getBoundingClientRect();
  const r = host.getBoundingClientRect();
  menu.style.left = `${Math.min(a.left - r.left, r.width - menu.offsetWidth - 8)}px`;
  menu.style.top = `${a.bottom - r.top + 4}px`;
  // Long menus scroll inside the window.
  menu.style.maxHeight = `${Math.max(160, r.bottom - a.bottom - 12)}px`;
  const away = (e) => {
    if (!e.composedPath().includes(menu) && !e.composedPath().includes(anchor)) closeMenus(root);
  };
  setTimeout(() => root.addEventListener('pointerdown', away), 0);
  menu._away = away;
  return menu;
}

export function closeMenus(root) {
  for (const m of root.querySelectorAll('.menu')) {
    root.removeEventListener('pointerdown', m._away);
    m.remove();
  }
}

export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
export const lerp = (a, b, t) => a + (b - a) * t;

/** Display name for a planet kind (`gas_giant` -> `Gas giant`). */
export const kindLabel = (k) => (k ? k[0].toUpperCase() + k.slice(1).replace(/_/g, ' ') : '');

export function roman(n) {
  const table = [
    [1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'],
    [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I'],
  ];
  let out = '';
  for (const [v, s] of table) {
    while (n >= v) {
      out += s;
      n -= v;
    }
  }
  return out;
}
