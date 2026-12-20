// The generator, loaded as WebAssembly, plus a renderer for pixels.
//
// Layout, randomness and TOML run here on the main thread (they take well
// under a millisecond). Pixels come from a renderer: the native one when the
// page is served by `spacegen ui`, otherwise a pool of WebAssembly workers.

import init, * as core from '../wasm/spacegen.js';
import { NativeRenderer, WorkerRenderer } from './renderers.js';
import { kindLabel } from './dom.js';

const WASM_URL = new URL('../wasm/spacegen_bg.wasm', import.meta.url);
// The same generator without SIMD, for browsers without it (Safari before 16.4).
const WASM_NOSIMD_URL = new URL('../wasm/spacegen_nosimd.wasm', import.meta.url);

// A function that splats and counts bits in a v128: valid only with SIMD.
const SIMD_PROBE = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15, 253, 98, 11]);

/** A fresh seed: 52 bits, exact in a JavaScript number. */
export const newSeed = () => Math.floor(Math.random() * 2 ** 52);

async function compileFrom(url) {
  try {
    return await WebAssembly.compileStreaming(fetch(url));
  } catch (e) {
    if (e instanceof WebAssembly.CompileError) throw e;
    // Servers that send the wrong MIME type for .wasm.
    const bytes = await (await fetch(url)).arrayBuffer();
    return WebAssembly.compile(bytes);
  }
}

async function compileWasm() {
  if (WebAssembly.validate(SIMD_PROBE)) {
    try {
      return await compileFrom(WASM_URL);
    } catch (e) {
      if (!(e instanceof WebAssembly.CompileError)) throw e;
    }
  }
  return compileFrom(WASM_NOSIMD_URL);
}

/** Loads the generator. `native`: try the `spacegen ui` server first. */
export async function createEngine({ native = false } = {}) {
  const module = await compileWasm();
  await init({ module_or_path: module });
  let renderer = native ? await NativeRenderer.probe() : null;
  renderer ??= new WorkerRenderer(module);
  return new Engine(renderer);
}

const str = (v) => JSON.stringify(v);

export class Engine {
  constructor(renderer) {
    this.renderer = renderer;
    this.version = core.version();
    /** [{name, description, group, famous?, base, min_kelvin, max_kelvin, giant, habitable}] */
    this.kinds = JSON.parse(core.kinds());
    /** {system, belt, nebula, rings} */
    this.defaults = JSON.parse(core.defaults());
    this.presets = new Map();
  }

  kind(name) {
    return this.kinds.find((k) => k.name === name);
  }

  /** A kind's display name, with the planet it is modeled on for famous
   * worlds ("World city · Coruscant"). */
  label(name) {
    const ref = this.kind(name)?.famous;
    return ref ? `${kindLabel(name)} · ${ref}` : kindLabel(name);
  }

  /** The layout of a system: positions, cartography, rocks, temperatures. */
  scene(config) {
    return JSON.parse(core.scene(str(config)));
  }

  /** Checks a config and fills in every missing field. Throws on errors. */
  normalize(config) {
    return JSON.parse(core.normalize(str(config)));
  }

  parseToml(text) {
    return JSON.parse(core.parse_toml(text));
  }

  toToml(config) {
    return core.to_toml(str(config));
  }

  /** The preset look of a kind (a fresh copy). */
  preset(kind) {
    if (!this.presets.has(kind)) this.presets.set(kind, JSON.parse(core.preset(kind)));
    return structuredClone(this.presets.get(kind));
  }

  randomSystem(seed) {
    return JSON.parse(core.random_system(seed));
  }

  /** A planet entry (look, radius, moons) for an orbit at `kelvin`. */
  randomPlanet(seed, kind, kelvin) {
    return JSON.parse(core.random_planet(seed, kind ?? undefined, kelvin));
  }

  randomMoon(seed, kind, hostKind, hostRadius, kelvin) {
    return JSON.parse(core.random_moon(seed, kind ?? undefined, hostKind, hostRadius, kelvin));
  }

  randomLook(seed, kind, kelvin) {
    return JSON.parse(core.random_look(seed, kind, kelvin));
  }

  randomBelt(seed, outer = false) {
    return JSON.parse(core.random_belt(seed, outer));
  }

  randomStar(seed) {
    return JSON.parse(core.random_star(seed));
  }

  /** A star of `kind` (main, giant, white_dwarf, neutron, black_hole). */
  starOfKind(seed, kind) {
    return JSON.parse(core.star_of_kind(seed, kind));
  }

  randomBackground(seed, background) {
    return JSON.parse(core.random_background(seed, str(background)));
  }

  randomName(seed) {
    return core.random_name(seed);
  }

  /** Sizes bodies to fit the map, like random systems. */
  fit(config) {
    return JSON.parse(core.fit_system(str(config)));
  }

  /**
   * A galaxy system from what is known of it ({name, sector, region,
   * independent, route, suns, moons, slot, gravity, day, year, kind}):
   * `{config, data}`, its generator settings and game data.
   */
  galaxySystem(seed, canon) {
    return JSON.parse(core.galaxy_system(seed, str(canon)));
  }

  /**
   * The population of galaxy systems `[[seed, canon], ...]`: of each, its
   * most populated body's or moon's, in its galaxySystem data (0: nobody).
   * In the workers when there are some.
   */
  async galaxyPopulations(jobs) {
    if (this.renderer.populations) return this.renderer.populations(jobs);
    return Array.from(core.galaxy_populations(str(jobs)));
  }

  /** Other names to find systems by: `{systemName: [names]}` (Nar Shaddaa → Nal Hutta). */
  galaxyAliases() {
    return JSON.parse(core.galaxy_aliases());
  }

  /** The game data of a galaxy system's (edited) settings. */
  gameData(config, canon, seed) {
    return JSON.parse(core.game_data(str(config), str(canon), seed));
  }
}
