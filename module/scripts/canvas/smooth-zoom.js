// Smooth zoom on the galaxy scene. Foundry zooms 5 % per wheel event toward
// the screen center, however fast the wheel turns. Here the wheel zooms
// toward the cursor, eased over a few frames: a little slower than Foundry
// when scrolling slowly, up to BOOST times faster per notch when scrolling
// fast. Foundry calls canvas._onMouseWheel only once it has checked the wheel
// is over the board, so replacing it keeps every other wheel use intact.

import { MODULE } from '../constants.js';

const BASE = 0.04; // zoom per wheel notch (natural log) when scrolling slowly; Foundry: ~0.05
const BOOST = 4; // at most this many times more per notch when scrolling fast
const SLOW = 4; // notches per second below which there is no boost...
const FAST = 25; // ...and from which the boost is full
const WINDOW_MS = 300; // how far back the scrolling speed is measured
const EASE_MS = 70; // time constant of the easing

export class SmoothZoom {
  #target = null; // scale being zoomed to
  #anchor = null; // {screen, world}: the canvas point held under the cursor
  #raf = null;
  #last = 0;
  #recent = []; // [time, notches] of recent wheel events
  #view = null;

  install() {
    canvas._onMouseWheel = (event) => this.#onWheel(event);
    this.#view = canvas.app.view;
    this.#view.addEventListener('pointerdown', this.#stop);
  }

  uninstall() {
    if (Object.hasOwn(canvas, '_onMouseWheel')) delete canvas._onMouseWheel;
    this.#view?.removeEventListener('pointerdown', this.#stop);
    this.#view = null;
    this.#stop();
  }

  /** A drag or another pan takes over. */
  #stop = () => {
    if (this.#raf) cancelAnimationFrame(this.#raf);
    this.#raf = null;
    this.#target = null;
  };

  #onWheel(event) {
    let dy = event.delta ?? event.deltaY;
    if (event.deltaMode === 1) dy *= 33; // lines
    else if (event.deltaMode === 2) dy *= window.innerHeight; // pages
    if (!dy) return;
    const notches = Math.abs(dy) / 100;
    const now = performance.now();
    this.#recent = this.#recent.filter(([time]) => now - time < WINDOW_MS);
    this.#recent.push([now, notches]);
    const rate = this.#recent.reduce((sum, [, n]) => sum + n, 0) / (WINDOW_MS / 1000);
    const boost = 1 + (BOOST - 1) * Math.clamp((rate - SLOW) / (FAST - SLOW), 0, 1);
    const speed = game.settings.get(MODULE, 'zoomSpeed') / 100;
    const { min, max } = scaleLimits();
    const from = this.#target ?? canvas.stage.scale.x;
    this.#target = Math.clamp(from * Math.exp(-Math.sign(dy) * notches * BASE * boost * speed), min, max);

    // As Canvas#canvasCoordinatesFromClient: the board fills the window.
    const screen = { x: event.clientX, y: event.clientY };
    this.#anchor = { screen, world: canvas.stage.worldTransform.applyInverse(screen) };
    if (!this.#raf) {
      this.#last = now;
      this.#raf = requestAnimationFrame(this.#tick);
    }
  }

  #tick = (now) => {
    this.#raf = null;
    if (!canvas.ready || this.#target === null) return;
    const dt = Math.min(64, Math.max(0, now - this.#last));
    this.#last = now;
    const scale = canvas.stage.scale.x;
    let next = scale * (this.#target / scale) ** (1 - Math.exp(-dt / EASE_MS));
    if (Math.abs(Math.log(this.#target / next)) < 0.002) next = this.#target;
    // Keep the anchor under the cursor: screen = (world - pivot) * scale + position.
    const { screen, world } = this.#anchor;
    const pos = canvas.stage.position;
    canvas.pan({ x: world.x - (screen.x - pos.x) / next, y: world.y - (screen.y - pos.y) / next, scale: next });
    if (next === this.#target) {
      this.#target = null;
      return;
    }
    this.#raf = requestAnimationFrame(this.#tick);
  };
}

/** The zoom range Foundry allows (as in Canvas#_constrainView). */
function scaleLimits() {
  const d = canvas.dimensions;
  const max = CONFIG.Canvas.maxZoom;
  const min = 1 / Math.max(d.width / window.innerWidth, d.height / window.innerHeight, max);
  return { min, max };
}
