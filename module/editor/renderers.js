// Renderers: where pixels come from.
//
// Both renderers share one interface:
//   body({look, lighting, adjust, radius, supersample}, opts) -> {bitmap, width, height}
//   backdrop({config, width, height}, opts)                   -> {bitmap, width, height}
//   beltLibrary({belt, lighting, libPx}, opts)                -> {bitmap, width, height}
//   exportImage(config, {format, quality, font, onProgress})  -> {blob, width, height, warnings}
// opts: {priority (lower runs first), group (a newer job of the same group
// replaces a queued one), preempt (it also cancels a running one)}.
//
// WorkerRenderer runs the WebAssembly build in a pool of workers (Foundry,
// any static server). NativeRenderer asks the `spacegen ui` server, which
// renders natively on every core.

import * as core from '../wasm/spacegen.js';

/** Rejection of a job replaced by a newer one. */
export class Cancelled extends Error {
  constructor() {
    super('cancelled');
    this.name = 'Cancelled';
  }
}

const str = (v) => JSON.stringify(v);

/** Jobs by priority over a fixed set of slots (workers or connections). */
class Scheduler {
  constructor({ start, abort }) {
    this.slots = [];
    this.queue = [];
    this.seq = 0;
    this.start = start;
    this.abort = abort;
  }

  submit(job, { priority = 5, group = null, preempt = false } = {}) {
    return new Promise((resolve, reject) => {
      if (group != null) {
        this.queue = this.queue.filter((q) => {
          if (q.group !== group) return true;
          q.reject(new Cancelled());
          return false;
        });
        if (preempt) for (const slot of this.slots) if (slot.entry?.group === group) this.cancel(slot);
      }
      this.queue.push({ job, priority, group, seq: this.seq++, resolve, reject });
      this.queue.sort((a, b) => a.priority - b.priority || a.seq - b.seq);
      this.pump();
    });
  }

  cancel(slot) {
    const entry = slot.entry;
    slot.entry = null;
    entry?.reject(new Cancelled());
    this.abort(slot);
  }

  pump() {
    for (const slot of this.slots) {
      if (slot.entry || !slot.ready) continue;
      const entry = this.queue.shift();
      if (!entry) return;
      slot.entry = entry;
      const settle = (fn) => (v) => {
        if (slot.entry !== entry) return; // cancelled meanwhile
        slot.entry = null;
        fn(v);
        this.pump();
      };
      this.start(slot, entry.job).then(settle(entry.resolve), settle(entry.reject));
    }
  }

  get busy() {
    return this.queue.length + this.slots.filter((s) => s.entry).length;
  }
}

/** One WebAssembly worker. Calls are answered in order. */
class WorkerSlot {
  constructor(module, onReady) {
    this.module = module;
    this.onReady = onReady;
    this.spawn();
  }

  spawn() {
    this.ready = false;
    this.pending = new Map();
    this.ids = 0;
    this.worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    this.worker.onmessage = (e) => this.message(e.data);
    this.worker.onerror = (e) => {
      e.preventDefault?.();
      const err = new Error(e.message || 'render worker failed');
      for (const p of this.pending.values()) p.reject(err);
      this.pending.clear();
    };
    this.worker.postMessage({ type: 'init', module: this.module });
  }

  message(msg) {
    if (msg.type === 'ready') {
      this.ready = true;
      this.onReady();
      return;
    }
    const p = this.pending.get(msg.id);
    if (!p) return;
    this.pending.delete(msg.id);
    if (msg.ok) p.resolve(msg.result);
    else p.reject(new Error(msg.error));
  }

  call(op, args, transfer = []) {
    return new Promise((resolve, reject) => {
      const id = ++this.ids;
      this.pending.set(id, { resolve, reject });
      this.worker.postMessage({ id, op, args }, transfer);
    });
  }

  /** Stops whatever runs and starts a fresh worker. */
  restart() {
    this.terminate();
    this.spawn();
  }

  terminate() {
    this.worker.terminate();
    for (const p of this.pending.values()) p.reject(new Cancelled());
    this.pending.clear();
  }
}

export class WorkerRenderer {
  constructor(module) {
    this.kind = 'workers';
    this.module = module;
    this.threads = Math.max(2, Math.min(8, (navigator.hardwareConcurrency || 4) - 1));
    this.scheduler = new Scheduler({
      start: (slot, job) => slot.call(job.op, job.args, job.transfer ?? []),
      abort: (slot) => slot.restart(),
    });
    for (let i = 0; i < this.threads; i++) {
      this.scheduler.slots.push(new WorkerSlot(module, () => this.scheduler.pump()));
    }
  }

  run(op, args, opts) {
    return this.scheduler.submit({ op, args }, opts);
  }

  body(p, opts) {
    return this.run(
      'body',
      {
        look: str(p.look),
        lighting: str(p.lighting),
        adjust: p.adjust ? str(p.adjust) : '',
        radius: p.radius,
        supersample: p.supersample ?? 1,
      },
      opts,
    );
  }

  backdrop(p, opts) {
    return this.run('backdrop', { config: str(p.config), width: p.width, height: p.height }, opts);
  }

  beltLibrary(p, opts) {
    return this.run('belt', { belt: str(p.belt), lighting: str(p.lighting), libPx: p.libPx }, opts);
  }

  /**
   * Full-size image: bodies spread over the pool, composed in a dedicated
   * worker. `overlay(ctx, width, height)` draws over it before encoding.
   * `priority`: of its jobs in the pool (lower runs first).
   */
  async exportImage(config, { format = 'image/webp', quality = 0.92, font = null, overlay = null, onProgress = () => {}, priority = -1 } = {}) {
    const json = str(config);
    const count = core.job_count(json);
    const composer = new WorkerSlot(this.module, () => {});
    let done = 0;
    const total = count + 2;
    const tick = () => onProgress(++done / total);
    try {
      const begin = composer.call('compose-begin', { config: json }).then(tick);
      const adds = [];
      const jobs = Array.from({ length: count }, (_, index) =>
        this.run('job', { config: json, index }, { priority }).then((s) => {
          tick();
          adds.push(composer.call('compose-add', { index, ...s }, [s.data.buffer]));
        }),
      );
      await Promise.all([begin, ...jobs]);
      await Promise.all(adds);
      const { data, width, height, warnings } = await composer.call('compose-finish', { font });
      composer.terminate();
      const blob = await encodeImage(data, width, height, format, quality, overlay);
      tick();
      return { blob, width, height, warnings };
    } finally {
      composer.terminate();
    }
  }
}

/** Splits a `spacegen ui` answer: u32 length, JSON metadata, payload. */
function envelope(buffer) {
  const n = new DataView(buffer).getUint32(0, true);
  const meta = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, n)));
  return { meta, payload: new Uint8Array(buffer, 4 + n) };
}

/** Encodes RGBA pixels to an image file (PNG, WebP...), after `overlay(ctx, w, h)`. */
export async function encodeImage(rgba, width, height, format = 'image/png', quality = 0.92, overlay = null) {
  const data = new ImageData(new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.length), width, height);
  const offscreen = typeof OffscreenCanvas !== 'undefined';
  const c = offscreen ? new OffscreenCanvas(width, height) : Object.assign(document.createElement('canvas'), { width, height });
  const ctx = c.getContext('2d');
  ctx.putImageData(data, 0, 0);
  if (overlay) await overlay(ctx, width, height);
  if (offscreen) return c.convertToBlob({ type: format, quality });
  return new Promise((resolve) => c.toBlob(resolve, format, quality));
}

export class NativeRenderer {
  /** The native renderer if the page is served by `spacegen ui`. */
  static async probe() {
    try {
      const r = await fetch('/api/version', { cache: 'no-store' });
      if (!r.ok) return null;
      const { meta } = envelope(await r.arrayBuffer());
      return meta?.native ? new NativeRenderer(meta) : null;
    } catch {
      return null;
    }
  }

  constructor(info) {
    this.kind = 'native';
    this.info = info;
    this.threads = info.threads;
    this.scheduler = new Scheduler({
      start: (slot, job) => this.post(slot, job.path, job.body),
      abort: (slot) => slot.controller?.abort(),
    });
    // Browsers open at most six connections per host.
    for (let i = 0; i < 6; i++) this.scheduler.slots.push({ ready: true, entry: null, controller: null });
  }

  async post(slot, path, body) {
    slot.controller = new AbortController();
    const r = await fetch(`/api/${path}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Spacegen': '1' },
      body: str(body),
      signal: slot.controller.signal,
    });
    if (!r.ok) throw new Error(await r.text());
    return envelope(await r.arrayBuffer());
  }

  async image(path, body, opts) {
    const { meta, payload } = await this.scheduler.submit({ path, body }, opts);
    const data = new ImageData(new Uint8ClampedArray(payload.buffer, payload.byteOffset, payload.length), meta.width, meta.height);
    const bitmap = await createImageBitmap(data);
    return { bitmap, width: meta.width, height: meta.height };
  }

  body(p, opts) {
    const body = {
      look: p.look,
      lighting: p.lighting,
      adjust: p.adjust ?? null,
      radius: p.radius,
      supersample: p.supersample ?? 1,
    };
    return this.image('body', body, opts);
  }

  backdrop(p, opts) {
    return this.image('backdrop', { config: p.config, width: p.width, height: p.height }, opts);
  }

  beltLibrary(p, opts) {
    return this.image('belt-library', { belt: p.belt, lighting: p.lighting, lib_px: p.libPx }, opts);
  }

  /** The server draws text with the system's fonts: `overlay` is not used. */
  async exportImage(config, { format = 'image/webp', quality = 0.92, onProgress = () => {}, priority = -1 } = {}) {
    onProgress(0.1);
    if (format === 'image/webp') {
      const body = { config, quality: Math.round(quality * 100) };
      const { meta, payload } = await this.scheduler.submit({ path: 'export', body }, { priority });
      onProgress(1);
      return { blob: new Blob([payload], { type: 'image/webp' }), width: meta.width, height: meta.height, warnings: meta.warnings };
    }
    const { meta, payload } = await this.scheduler.submit({ path: 'render', body: { config } }, { priority });
    onProgress(0.8);
    const blob = await encodeImage(payload, meta.width, meta.height, format, quality);
    onProgress(1);
    return { blob, width: meta.width, height: meta.height, warnings: meta.warnings };
  }
}
