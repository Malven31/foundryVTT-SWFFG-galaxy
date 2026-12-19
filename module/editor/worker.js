// A render worker: runs the WebAssembly generator off the main thread.
//
// Messages: {type: 'init', module} once, then {id, op, args}; answers
// {id, ok, result} or {id, ok: false, error}. Images come back as
// ImageBitmaps (transferred), export sprites as Float32Arrays.

import init, * as core from '../wasm/spacegen.js';

let ready = null;
let composer = null;

async function bitmap(img) {
  const width = img.width;
  const height = img.height;
  const px = img.take();
  img.free();
  const data = new ImageData(new Uint8ClampedArray(px.buffer, px.byteOffset, px.length), width, height);
  const bmp = await createImageBitmap(data);
  return [{ bitmap: bmp, width, height }, [bmp]];
}

async function handle(op, a) {
  switch (op) {
    case 'body':
      return bitmap(core.render_body(a.look, a.lighting, a.adjust, a.radius, a.supersample));
    case 'backdrop':
      return bitmap(core.render_backdrop(a.config, a.width, a.height));
    case 'belt':
      return bitmap(core.render_belt_library(a.belt, a.lighting, a.libPx));
    case 'job': {
      const f = core.render_job(a.config, a.index);
      const width = f.width;
      const height = f.height;
      const data = f.take();
      f.free();
      return [{ width, height, data }, [data.buffer]];
    }
    case 'compose-begin':
      composer?.free();
      composer = new core.Composer(a.config);
      return [null, []];
    case 'compose-add':
      composer.add(a.index, a.width, a.height, a.data);
      return [null, []];
    case 'compose-finish': {
      // Raw pixels: the page draws text over them with its own fonts, then encodes.
      const img = composer.finish(a.font ? new Uint8Array(a.font) : undefined);
      const warnings = JSON.parse(composer.warnings());
      composer.free();
      composer = null;
      const width = img.width;
      const height = img.height;
      const data = img.take();
      img.free();
      return [{ data, width, height, warnings }, [data.buffer]];
    }
    default:
      throw new Error(`unknown worker op '${op}'`);
  }
}

self.onmessage = async ({ data: msg }) => {
  if (msg.type === 'init') {
    ready = init({ module_or_path: msg.module }).then(() => self.postMessage({ type: 'ready' }));
    return;
  }
  try {
    await ready;
    const [result, transfer] = await handle(msg.op, msg.args);
    self.postMessage({ id: msg.id, ok: true, result }, transfer);
  } catch (e) {
    self.postMessage({ id: msg.id, ok: false, error: String(e?.message ?? e) });
  }
};
