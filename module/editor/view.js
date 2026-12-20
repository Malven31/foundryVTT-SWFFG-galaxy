// The map: draws a system and handles the pointer.
//
// Only bodies and the backdrop are pixels (rendered by the engine's renderer
// and cached per look and size); the cartography and belts are drawn here
// from the layout, so they stay crisp at any zoom and follow every drag.
// Everything is drawn in units (1/1000 of the image height) through the
// camera transform.

import { arcAt, lookOf, moveBody, placeMoon } from './edit.js';
import { Cancelled } from './renderers.js';
import { clamp } from './dom.js';
import { drawText } from './text.js';

const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
const now = () => performance.now();

/** A color that stands for a body while its sprite renders. */
function placeholderColor(entry) {
  const s = entry.surface ?? {};
  const g = (s.ocean_coverage ?? 0) > 0.5 && s.ocean_gradient ? s.ocean_gradient : s.gradient;
  const stops = Array.isArray(g) ? g : [];
  const stop = stops[Math.floor(stops.length * 0.4)] ?? stops[0];
  return Array.isArray(stop) ? stop[1] : typeof stop === 'string' ? stop : '#7c8290';
}

/** Rendered images of one kind of thing, by key and size. */
class ImageCache {
  constructor(onChange) {
    this.onChange = onChange;
    this.entries = new Map(); // key -> {sizes: Map(size -> image), pending: Set(size), used}
    this.last = new Map(); // slot -> last image shown (stands in while a new key renders)
    this.frame = 0;
  }

  entry(key) {
    let e = this.entries.get(key);
    if (!e) {
      e = { sizes: new Map(), pending: new Set(), used: 0 };
      this.entries.set(key, e);
    }
    e.used = this.frame;
    return e;
  }

  /** The image closest to `size` (on a log scale) for `key`. */
  closest(e, size) {
    let best = null;
    for (const img of e.sizes.values()) {
      if (!best || Math.abs(Math.log(img.size / size)) < Math.abs(Math.log(best.size / size))) best = img;
    }
    return best;
  }

  request(e, size, run, group, opts) {
    if (e.pending.has(size) || e.sizes.has(size)) return;
    e.pending.add(size);
    run(size, { ...opts, group })
      .then((r) => {
        e.sizes.set(size, { ...r, size });
        this.onChange();
      })
      .catch((err) => {
        if (!(err instanceof Cancelled)) console.warn('[spacegen] render failed:', err);
      })
      .finally(() => e.pending.delete(size));
  }

  /**
   * Best image for `key` at `size`, asking `run(size, opts)` for missing
   * sizes: a quick small one first, then the one wanted.
   */
  get(slot, key, size, run, { priority = 3, preempt = false, quick = 0, sizes = [] } = {}) {
    const e = this.entry(key);
    if (!e.sizes.has(size)) {
      if (quick && size > quick && !e.sizes.size) this.request(e, quick, run, `${slot}:q`, { priority: priority - 1 });
      for (const s of sizes) {
        if (s < size && ![...e.sizes.keys()].some((k) => k >= s)) this.request(e, s, run, `${slot}:m${s}`, { priority });
      }
      this.request(e, size, run, slot, { priority, preempt });
    }
    const img = e.sizes.get(size) ?? this.closest(e, size);
    if (img) this.last.set(slot, img);
    return { image: img ?? this.last.get(slot) ?? null, exact: e.sizes.has(size) };
  }

  /** Forgets images not used for a while. */
  sweep(keep = 900) {
    this.frame++;
    if (this.frame % 120) return;
    for (const [k, e] of this.entries) {
      // Bitmaps are left to the garbage collector: one may still stand in
      // for its slot (`last`), and a closed bitmap cannot be drawn.
      if (this.frame - e.used > keep && !e.pending.size) this.entries.delete(k);
    }
  }
}

/** Sizes on a geometric ladder, so zooming reuses renders. */
const ladder = (v, steps = 3, lo = 4, hi = 4096) => {
  const s = 2 ** (Math.ceil(Math.log2(Math.max(v, lo)) * steps) / steps);
  return clamp(Math.round(s), lo, hi);
};

export class MapView extends EventTarget {
  constructor(app, canvas) {
    super();
    this.app = app;
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.camera = { x: 700, y: 500, zoom: 1 };
    this.config = null;
    this.scene = null;
    this.items = [];
    this.sprites = new ImageCache(() => this.spriteArrived());
    this.backdrops = new ImageCache(() => this.invalidate());
    this.belts = new ImageCache(() => this.invalidate());
    this.hover = null;
    this.pointer = null;
    this.focus = null; // {sel, alpha}
    this.anim = null;
    this.fitted = false;
    // Refit on resize until the user zooms or pans.
    this.autoFit = true;
    // Screen space covered by floating panels (px), kept clear when framing.
    this.insets = { l: 0, r: 0, t: 0, b: 0 };
    this.w = 1;
    this.h = 1;
    this.dpr = 1;

    new ResizeObserver(() => this.resize()).observe(canvas.parentElement);
    canvas.addEventListener('pointerdown', (e) => this.onDown(e));
    canvas.addEventListener('pointermove', (e) => this.onMove(e));
    canvas.addEventListener('pointerup', (e) => this.onUp(e));
    canvas.addEventListener('pointercancel', (e) => this.onUp(e, true));
    canvas.addEventListener('pointerleave', () => this.setHover(null));
    canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    canvas.addEventListener('dblclick', (e) => this.onDoubleClick(e));
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  }

  // ---- scene ----------------------------------------------------------------

  setScene(config, scene) {
    this.config = config;
    this.scene = scene;
    this.buildItems();
    if (!this.fitted && this.w > 1) this.fit(false);
    this.invalidate();
  }

  buildItems() {
    const cfg = this.config;
    const scene = this.scene;
    const lightKey = JSON.stringify(cfg.lighting);
    // Size multipliers act on the layout (the scene radii), not on pixels.
    const { planet_size: _p, moon_size: _m, ...looks } = cfg.adjust ?? {};
    const adjustKey = JSON.stringify(looks);
    const items = [];
    scene.bodies.forEach((sb, i) => {
      const b = cfg.bodies[i];
      if (sb.type === 'belt') {
        let y0 = sb.y;
        let y1 = sb.y;
        let x0 = sb.x;
        let x1 = sb.x;
        for (const r of sb.rocks) {
          y0 = Math.min(y0, r.y);
          y1 = Math.max(y1, r.y);
          x0 = Math.min(x0, r.x);
          x1 = Math.max(x1, r.x);
        }
        const libKey = JSON.stringify([b.seed, b.variants, b.asteroid, b.phase]) + lightKey;
        items.push({ type: 'belt', i, sb, entry: b, libKey, box: [x0, y0, x1, y1], sel: { type: 'body', index: i } });
        return;
      }
      // A planet spread into a belt: its rocks, drawn like a belt's.
      if (sb.belt) {
        const box = sb.rocks.reduce(
          ([x0, y0, x1, y1], r) => [Math.min(x0, r.x), Math.min(y0, r.y), Math.max(x1, r.x), Math.max(y1, r.y)],
          [sb.x, sb.y, sb.x, sb.y],
        );
        const libKey = JSON.stringify([sb.belt.seed, sb.belt.variants, sb.belt.asteroid, sb.belt.phase]) + lightKey;
        items.push({ type: 'belt', i, sb, entry: sb.belt, libKey, box, sel: { type: 'body', index: i } });
      }
      // A moon spread around it shows as a debris ring, opened enough to be
      // seen (as the generator draws it).
      const own = lookOf(b);
      const tilt = own.inclination ?? 8;
      const look = sb.debris_ring
        ? { ...own, rings: sb.debris_ring, inclination: Math.abs(tilt) < 16 ? (tilt < 0 ? -16 : 16) : tilt }
        : own;
      items.push({
        type: 'planet', i, sb, entry: b, look,
        key: JSON.stringify(look) + lightKey + adjustKey,
        slot: `b${i}`,
        sel: { type: 'body', index: i },
      });
      sb.moons.forEach((sm, m) => {
        const me = b.moons[m];
        const ml = lookOf(me);
        items.push({
          type: 'moon', i, m, sb: sm, entry: me, look: ml,
          key: JSON.stringify(ml) + lightKey + adjustKey,
          slot: `b${i}m${m}`,
          sel: { type: 'moon', index: i, moon: m },
          planet: sb,
        });
      });
    });
    this.items = items;
  }

  itemFor(sel) {
    if (!sel) return null;
    return this.items.find((it) => it.sel.type === sel.type && it.sel.index === sel.index && it.sel.moon === sel.moon) ?? null;
  }

  // ---- camera ---------------------------------------------------------------

  resize() {
    const box = this.canvas.parentElement.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.w = Math.max(1, box.width);
    this.h = Math.max(1, box.height);
    this.canvas.width = Math.round(this.w * this.dpr);
    this.canvas.height = Math.round(this.h * this.dpr);
    this.canvas.style.width = `${this.w}px`;
    this.canvas.style.height = `${this.h}px`;
    if (!this.scene) return;
    if (this.focus) this.camera = this.focusCamera(this.focus.sel) ?? this.camera;
    else if (this.autoFit || !this.fitted) this.fit(false);
    this.invalidate();
  }

  /** The screen area left free by the panels: [left, top, width, height]. */
  freeArea() {
    const { l, r, t, b } = this.insets;
    return [l, t, Math.max(80, this.w - l - r), Math.max(80, this.h - t - b)];
  }

  /** A camera showing units (x, y) at the center of the free area. */
  centered(x, y, zoom) {
    const [l, t, aw, ah] = this.freeArea();
    return { x: x - (l + aw / 2 - this.w / 2) / zoom, y: y - (t + ah / 2 - this.h / 2) / zoom, zoom };
  }

  fitCamera() {
    const W = this.scene?.width ?? 1450;
    const pad = 24;
    const [, , aw, ah] = this.freeArea();
    const zoom = Math.max(Math.min((aw - pad * 2) / W, (ah - pad * 2) / 1000), 0.05);
    return this.centered(W / 2, 500, zoom);
  }

  fit(animate = true) {
    this.fitted = true;
    this.autoFit = true;
    const to = this.fitCamera();
    if (animate) this.animateCamera(to, 500);
    else {
      this.camera = to;
      this.invalidate();
    }
  }

  toScreen(x, y) {
    const c = this.camera;
    return [(x - c.x) * c.zoom + this.w / 2, (y - c.y) * c.zoom + this.h / 2];
  }

  toUnits(sx, sy) {
    const c = this.camera;
    return [(sx - this.w / 2) / c.zoom + c.x, (sy - this.h / 2) / c.zoom + c.y];
  }

  local(e) {
    const r = this.canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  animateCamera(to, duration = 700, { onStep, onDone } = {}) {
    const from = { ...this.camera };
    const t0 = now();
    // Zoom on a log scale so the motion feels even.
    const lz0 = Math.log(from.zoom);
    const lz1 = Math.log(to.zoom);
    this.anim = { to, onStep };
    const step = () => {
      if (this.anim?.to !== to) return;
      const t = clamp((now() - t0) / duration, 0, 1);
      const k = ease(t);
      const zoom = Math.exp(lz0 + (lz1 - lz0) * k);
      // Keep the path straight on screen: interpolate the point at the screen center.
      this.camera = { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k, zoom };
      onStep?.(k);
      this.draw();
      if (t < 1) requestAnimationFrame(step);
      else {
        this.anim = null;
        onDone?.();
        this.invalidate();
      }
    };
    requestAnimationFrame(step);
  }

  /** Camera that frames a body at the center, large. */
  focusCamera(sel) {
    const it = this.itemFor(sel);
    if (!it) return null;
    const ext = Math.max(it.sb.extents[0], it.sb.extents[1], 1.15);
    const reach = it.sb.radius * ext;
    const [, , aw, ah] = this.freeArea();
    const zoom = Math.min((Math.min(aw, ah) * 0.34) / reach, 440 / it.sb.radius);
    return this.centered(it.sb.x, it.sb.y, zoom);
  }

  /** Zooms onto a body and dims the rest. */
  enterFocus(sel) {
    const to = this.focusCamera(sel);
    if (!to) return;
    if (!this.focus) this.returnCamera = this.anim?.to ?? { ...this.camera };
    const from = this.focus?.alpha ?? 0;
    this.focus = { sel, alpha: from };
    this.animateCamera(to, 760, { onStep: (k) => (this.focus.alpha = from + (1 - from) * k) });
  }

  /** Back to the map. */
  exitFocus() {
    if (!this.focus) return;
    const to = this.autoFit || !this.returnCamera ? this.fitCamera() : this.returnCamera;
    const focus = this.focus;
    this.animateCamera(to, 680, {
      onStep: (k) => (focus.alpha = 1 - k),
      onDone: () => {
        if (this.focus === focus) this.focus = null;
      },
    });
  }

  // ---- rendering ------------------------------------------------------------

  invalidate() {
    if (this.raf || this.anim) return;
    this.raf = requestAnimationFrame(() => {
      this.raf = 0;
      this.draw();
    });
  }

  spriteArrived() {
    this.invalidate();
    clearTimeout(this.thumbTimer);
    this.thumbTimer = setTimeout(() => this.dispatchEvent(new Event('sprites')), 60);
  }

  /** Pixels per unit used to choose render sizes (the target while animating). */
  get requestZoom() {
    return (this.anim?.to.zoom ?? this.camera.zoom) * this.dpr;
  }

  draw() {
    const { ctx } = this;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = '#06070b';
    ctx.fillRect(0, 0, this.canvas.width, this.canvas.height);
    if (!this.scene) return;
    this.sprites.sweep();
    const { zoom } = this.camera;
    const d = this.dpr;
    ctx.setTransform(d * zoom, 0, 0, d * zoom, d * (this.w / 2 - this.camera.x * zoom), d * (this.h / 2 - this.camera.y * zoom));
    ctx.imageSmoothingQuality = 'high';
    this.drawBackdrop();
    this.drawCartography();
    this.drawBelts();
    this.drawBodies();
    drawText(ctx, this.config, this.scene);
    this.drawOverlays();
    ctx.setTransform(d, 0, 0, d, 0, 0);
    this.drawFocusVeil();
  }

  drawBackdrop() {
    const { ctx, config: cfg, scene } = this;
    const W = scene.width;
    ctx.fillStyle = cfg.background.color;
    ctx.fillRect(0, 0, W, 1000);
    const key = JSON.stringify([cfg.background, cfg.sun, cfg.orbit.y ?? null, cfg.width, cfg.height, cfg.dither]);
    const wantPx = this.focus ? 512 : Math.min(cfg.width, W * this.requestZoom);
    const width = clamp(ladder(wantPx, 2, 256, 8192), 256, Math.max(256, cfg.width));
    const run = (w, opts) =>
      this.app.engine.renderer.backdrop({ config: cfg, width: w, height: Math.round((w * cfg.height) / cfg.width) }, opts);
    const { image } = this.backdrops.get('backdrop', key, width, run, { priority: 1, quick: 384 });
    // Zoomed onto a body, the sky is magnified far past its resolution: it
    // fades back so the body stands alone.
    ctx.globalAlpha = this.focus ? 1 - 0.75 * this.focus.alpha : 1;
    if (image) ctx.drawImage(image.bitmap, 0, 0, W, 1000);
    ctx.globalAlpha = 1;
    // Image frame.
    ctx.strokeStyle = 'rgba(255,255,255,0.06)';
    ctx.lineWidth = 1 / (this.camera.zoom * this.dpr);
    ctx.strokeRect(0, 0, W, 1000);
  }

  drawCartography() {
    const { ctx, config: cfg, scene } = this;
    const o = cfg.orbit;
    const carto = scene.cartography;
    const px = 1 / (this.camera.zoom * this.dpr);
    const a = o.arcs;
    const fade = this.focus ? 1 - 0.7 * this.focus.alpha : 1;
    if (carto.dots.length) {
      ctx.fillStyle = a.color;
      const r = Math.max(a.dot / 2, 0.5 * px);
      for (const [x, y, alpha] of carto.dots) {
        ctx.globalAlpha = alpha * fade;
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = o.opacity * fade;
    ctx.strokeStyle = o.color;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    if (carto.dashes.length) {
      ctx.lineWidth = Math.max(o.width, 0.6 * px);
      ctx.beginPath();
      for (const [x0, x1] of carto.dashes) {
        ctx.moveTo(x0, scene.line_y);
        ctx.lineTo(x1, scene.line_y);
      }
      ctx.stroke();
    }
    if (carto.moon_lines.length) {
      ctx.lineWidth = Math.max(o.moon_line_width, 0.6 * px);
      ctx.beginPath();
      for (const line of carto.moon_lines) {
        line.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  drawBelts() {
    const { ctx, config: cfg } = this;
    for (const it of this.items) {
      if (it.type !== 'belt') continue;
      const b = it.entry;
      const libPx = ladder((b.size_max ?? 11) * this.requestZoom, 2, 12, 256);
      const run = (px, opts) => this.app.engine.renderer.beltLibrary({ belt: b, lighting: cfg.lighting, libPx: px }, opts);
      const { image } = this.belts.get(`belt${it.i}`, it.libKey, libPx, run, { priority: 2, quick: 16 });
      if (!image) {
        ctx.fillStyle = '#8f8a84';
        ctx.globalAlpha = 0.6;
        for (const r of it.sb.rocks) ctx.fillRect(r.x - r.size / 4, r.y - r.size / 4, r.size / 2, r.size / 2);
        ctx.globalAlpha = 1;
        continue;
      }
      const side = image.width;
      const ratio = side / image.size;
      const count = Math.max(1, Math.round(image.height / side));
      for (const r of it.sb.rocks) {
        const s = r.size * ratio;
        ctx.globalAlpha = Math.min(1, r.tint);
        ctx.drawImage(image.bitmap, 0, (r.variant % count) * side, side, side, r.x - s / 2, r.y - s / 2, s, s);
      }
      ctx.globalAlpha = 1;
    }
  }

  drawBodies() {
    const { ctx, config: cfg } = this;
    const renderer = this.app.engine.renderer;
    const ss = renderer.kind === 'native' ? 2 : 1;
    const focusItem = this.focus ? this.itemFor(this.focus.sel) : null;
    this.refining = false;
    for (const it of this.items) {
      if (it.type === 'belt') continue;
      const sb = it.sb;
      const focused = it === focusItem;
      const wantPx = sb.radius * this.requestZoom;
      let size = ladder(focused ? Math.min(wantPx, 900) : Math.min(wantPx, 600), 3, 6, 1024);
      // While a setting is being dragged, a draft size keeps up with it; the
      // full size follows once the hand rests.
      if (focused && now() - (this.app.lastEdit ?? 0) < 300) {
        size = Math.min(size, 128);
        clearTimeout(this.settleTimer);
        this.settleTimer = setTimeout(() => this.invalidate(), 320);
      }
      const onScreen = this.visible(sb.x, sb.y, sb.radius * Math.max(sb.sprite_extent, 1));
      const priority = focused ? 0 : onScreen ? (it.type === 'planet' ? 2 : 3) : 7;
      const run = (r, opts) =>
        renderer.body({ look: it.look, lighting: cfg.lighting, adjust: cfg.adjust, radius: r, supersample: r > 160 ? ss : 1 }, opts);
      const { image, exact } = this.sprites.get(it.slot, it.key, size, run, {
        priority,
        preempt: focused,
        quick: 40,
        sizes: focused || size >= 256 ? [ladder(size / 2.6, 3, 6, 1024)] : [],
      });
      if (focused && !exact) this.refining = true;
      if (image) {
        const k = sb.radius / image.size;
        const w = image.width * k;
        const h = image.height * k;
        ctx.drawImage(image.bitmap, sb.x - w / 2, sb.y - h / 2, w, h);
      } else {
        ctx.fillStyle = placeholderColor(it.entry);
        ctx.globalAlpha = 0.55;
        ctx.beginPath();
        ctx.arc(sb.x, sb.y, sb.radius, 0, Math.PI * 2);
        ctx.fill();
        ctx.globalAlpha = 1;
      }
    }
  }

  visible(x, y, r) {
    const [sx, sy] = this.toScreen(x, y);
    const R = r * this.camera.zoom;
    return sx + R > 0 && sy + R > 0 && sx - R < this.w && sy - R < this.h;
  }

  drawOverlays() {
    const { ctx } = this;
    const px = 1 / (this.camera.zoom * this.dpr);
    const ring = (it, color, dash, width) => {
      if (!it) return;
      ctx.save();
      ctx.strokeStyle = color;
      ctx.lineWidth = width * px;
      ctx.setLineDash(dash.map((v) => v * px));
      ctx.beginPath();
      if (it.type === 'belt') {
        const [x0, y0, x1, y1] = it.box;
        const m = 10 * px;
        ctx.roundRect(x0 - m, y0 - m, x1 - x0 + 2 * m, y1 - y0 + 2 * m, 12 * px);
      } else {
        const r = it.sb.radius * Math.max(it.sb.extents[0], it.sb.extents[1]) + 7 * px;
        ctx.arc(it.sb.x, it.sb.y, r, 0, Math.PI * 2);
      }
      ctx.stroke();
      ctx.restore();
    };
    if (this.focus) return;
    const sel = this.itemFor(this.app.selection);
    if (this.hover && this.hover !== sel) ring(this.hover, 'rgba(242,182,50,0.45)', [4, 4], 1.2);
    ring(sel, 'rgba(242,182,50,0.95)', [], 1.6);
    if (this.app.selection?.type === 'sun') {
      const s = this.scene.sun;
      ctx.save();
      ctx.strokeStyle = 'rgba(242,182,50,0.95)';
      ctx.lineWidth = 1.6 * px;
      ctx.beginPath();
      ctx.arc(s.x, s.y, s.radius + 8 * px, -Math.PI / 2.2, Math.PI / 2.2);
      ctx.stroke();
      ctx.restore();
    }
    if (this.pointer?.mode === 'drag-body' && this.pointer.ux != null) {
      ctx.save();
      ctx.strokeStyle = 'rgba(242,182,50,0.35)';
      ctx.lineWidth = px;
      ctx.setLineDash([3 * px, 5 * px]);
      ctx.beginPath();
      ctx.moveTo(this.pointer.ux, 0);
      ctx.lineTo(this.pointer.ux, 1000);
      ctx.stroke();
      ctx.restore();
    }
  }

  drawFocusVeil() {
    if (!this.focus || this.focus.alpha <= 0) return;
    const it = this.itemFor(this.focus.sel);
    if (!it) return;
    const { ctx } = this;
    const [sx, sy] = this.toScreen(it.sb.x, it.sb.y);
    const r = it.sb.radius * Math.max(it.sb.extents[0], it.sb.extents[1], 1) * this.camera.zoom;
    const a = this.focus.alpha;
    const g = ctx.createRadialGradient(sx, sy, r * 1.08, sx, sy, r * 1.08 + Math.max(this.w, this.h) * 0.42);
    g.addColorStop(0, 'rgba(4,5,9,0)');
    g.addColorStop(0.18, `rgba(4,5,9,${0.55 * a})`);
    g.addColorStop(1, `rgba(4,5,9,${0.9 * a})`);
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, this.w, this.h);
    if (this.refining && a > 0.9) {
      // A slow arc around the planet while the sharp render is on its way.
      const t = (now() / 900) % 1;
      ctx.save();
      ctx.strokeStyle = 'rgba(242,182,50,0.55)';
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(sx, sy, r * 1.08 + 10, t * Math.PI * 2, t * Math.PI * 2 + 0.9);
      ctx.stroke();
      ctx.restore();
      this.invalidate();
    }
  }

  /** The newest sprite of a body or moon, for thumbnails. */
  thumbnail(sel) {
    const it = this.itemFor(sel);
    if (!it || it.type === 'belt') return null;
    const e = this.sprites.entries.get(it.key);
    if (e?.sizes.size) return this.sprites.closest(e, 48);
    return this.sprites.last.get(it.slot) ?? null;
  }

  // ---- pointer --------------------------------------------------------------

  hit(sx, sy) {
    if (!this.scene) return null;
    const [x, y] = this.toUnits(sx, sy);
    const slack = 6 / this.camera.zoom;
    for (let k = this.items.length - 1; k >= 0; k--) {
      const it = this.items[k];
      if (it.type === 'belt') continue;
      const r = it.sb.radius * Math.max(1, Math.min(it.sb.extents[0], 1.3)) + slack;
      if ((x - it.sb.x) ** 2 + (y - it.sb.y) ** 2 <= r * r) return it;
    }
    for (const it of this.items) {
      if (it.type !== 'belt') continue;
      const [x0, y0, x1, y1] = it.box;
      if (x >= x0 - slack && x <= x1 + slack && y >= y0 - slack && y <= y1 + slack && Math.abs(x - it.sb.x) < it.sb.half_width + 14 / this.camera.zoom) return it;
    }
    const s = this.scene.sun;
    if ((x - s.x) ** 2 + (y - s.y) ** 2 <= s.radius * s.radius && x >= 0) return { type: 'sun', sel: { type: 'sun' } };
    return null;
  }

  setHover(it) {
    if (this.hover === it) return;
    this.hover = it;
    this.canvas.style.cursor = it && !this.focus ? 'grab' : this.pointer?.mode === 'pan' ? 'grabbing' : 'default';
    this.invalidate();
  }

  onDown(e) {
    if (this.pointer) return;
    const [sx, sy] = this.local(e);
    const it = e.button === 0 ? this.hit(sx, sy) : null;
    this.canvas.setPointerCapture(e.pointerId);
    this.pointer = { id: e.pointerId, sx, sy, target: it, mode: 'pending', cam: { ...this.camera } };
    if (e.button === 1 || e.button === 2 || !it || this.focus) this.pointer.mode = 'pan-pending';
  }

  onMove(e) {
    const [sx, sy] = this.local(e);
    const p = this.pointer;
    if (!p) {
      if (!this.focus) this.setHover(this.hit(sx, sy));
      return;
    }
    const moved = Math.hypot(sx - p.sx, sy - p.sy) > 4;
    if (p.mode === 'pan-pending' && moved) {
      p.mode = 'pan';
      this.canvas.style.cursor = 'grabbing';
    }
    if (p.mode === 'pan') {
      this.anim = null;
      if (!this.focus) this.autoFit = false;
      this.camera = { ...p.cam, x: p.cam.x - (sx - p.sx) / p.cam.zoom, y: p.cam.y - (sy - p.sy) / p.cam.zoom };
      this.invalidate();
      return;
    }
    if (p.mode === 'pending' && moved) this.startDrag(p);
    if (p.mode.startsWith('drag')) this.dragTo(p, sx, sy, e.altKey);
  }

  startDrag(p) {
    const t = p.target;
    const [ux, uy] = this.toUnits(p.sx, p.sy);
    this.app.select(t.sel);
    p.base = { config: this.config, scene: this.scene };
    if (t.type === 'sun') {
      p.mode = 'drag-sun';
      p.grab = ux - this.config.sun.x;
    } else if (t.type === 'moon') {
      p.mode = 'drag-moon';
    } else {
      p.mode = 'drag-body';
      p.grab = ux - t.sb.x;
      p.index = t.i;
    }
    p.uy = uy;
    this.canvas.style.cursor = 'grabbing';
  }

  dragTo(p, sx, sy, alt) {
    const [ux, uy] = this.toUnits(sx, sy);
    const { config, scene } = p.base;
    if (p.mode === 'drag-body') {
      const x = ux - p.grab;
      p.ux = x;
      const out = moveBody(config, scene, p.index, x, { pin: alt });
      this.app.preview(out.config, { type: 'body', index: out.index });
    } else if (p.mode === 'drag-moon') {
      const t = p.target;
      const s = arcAt(scene, config, scene.bodies[t.i].x, ux, uy);
      this.app.preview(placeMoon(config, t.i, t.m, s), t.sel);
    } else if (p.mode === 'drag-sun') {
      const cfg = structuredClone(config);
      cfg.sun.x = Math.round(clamp(ux - p.grab, -cfg.sun.radius * 0.95, scene.width * 0.4));
      this.app.preview(cfg, { type: 'sun' });
    }
  }

  onUp(e, cancel = false) {
    const p = this.pointer;
    if (!p || p.id !== e.pointerId) return;
    this.pointer = null;
    this.canvas.releasePointerCapture?.(e.pointerId);
    if (p.mode.startsWith('drag')) {
      if (cancel) this.app.cancelPreview();
      else this.app.commitPreview(p.mode === 'drag-sun' ? 'move star' : p.mode === 'drag-moon' ? 'move moon' : 'move body');
    } else if (p.mode === 'pending' || p.mode === 'pan-pending') {
      if (!this.focus && e.button === 0) this.app.select(p.target?.sel ?? null);
    }
    const [sx, sy] = this.local(e);
    this.setHover(this.focus ? null : this.hit(sx, sy));
    this.invalidate();
  }

  /** Cancels a drag in progress (Escape). */
  cancelDrag() {
    if (!this.pointer?.mode.startsWith('drag')) return false;
    this.pointer = null;
    this.app.cancelPreview();
    return true;
  }

  onWheel(e) {
    e.preventDefault();
    if (!this.scene) return;
    const [sx, sy] = this.local(e);
    const [ux, uy] = this.toUnits(sx, sy);
    const base = this.anim?.to ?? this.camera;
    this.anim = null;
    if (!this.focus) this.autoFit = false;
    const fitZoom = this.fitCamera().zoom;
    const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
    const zoom = clamp(base.zoom * Math.exp(-dy * 0.0016), fitZoom * 0.5, fitZoom * 40);
    this.camera = { zoom, x: ux - (sx - this.w / 2) / zoom, y: uy - (sy - this.h / 2) / zoom };
    this.invalidate();
  }

  onDoubleClick(e) {
    if (this.focus) return;
    const [sx, sy] = this.local(e);
    const it = this.hit(sx, sy);
    if (it && (it.type === 'planet' || it.type === 'moon')) this.app.editBody(it.sel);
    else if (!it) this.fit();
  }
}
