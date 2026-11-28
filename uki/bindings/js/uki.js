/* UKi for JavaScript: renders Kisekae-style characters from a .ukpack in the browser or Node.
 * The engine is uki.wasm (the same Rust library the C# and Python wrappers use).
 * Plain script: defines a global `UKI` (also module.exports under Node). No build step.
 *
 *   const engine = await UKI.Engine.create(wasmBytes, packBytes);   // ArrayBuffer / Uint8Array; pack may be gzipped
 *   const png = engine.renderPng({ options: { Hair: 3 }, colors: { Hair: ["FF8800", null, null] }, sliders: { BodyHeight: 700 } }, 0.5);
 *   img.src = UKI.pngUrl(png);
 *
 * A character is a plain object (save-game friendly): options, worn, settings, colors, sliders, copies.
 * Anything left out keeps the pack's default; leave out `copies` to wear the pack's default accessories.
 */
(function (root) {
  "use strict";

  function bytes(x) {
    if (x instanceof Uint8Array) return x;
    if (x instanceof ArrayBuffer) return new Uint8Array(x);
    if (typeof x === "string") { // base64
      const bin = atob(x);
      const out = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
      return out;
    }
    throw new Error("UKi: expected bytes, ArrayBuffer or base64 text");
  }

  async function gunzipIfNeeded(b) {
    if (b[0] !== 0x1f || b[1] !== 0x8b) return b;
    if (typeof DecompressionStream === "undefined") {
      if (typeof require === "function") return new Uint8Array(require("zlib").gunzipSync(b));
      throw new Error("UKi: this browser cannot unpack a gzipped pack");
    }
    const stream = new Blob([b]).stream().pipeThrough(new DecompressionStream("gzip"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  }

  class Engine {
    constructor(instance, handle) {
      this._x = instance.exports;
      this._h = handle;
      this.info = JSON.parse(new TextDecoder().decode(this._call((len) => this._x.uki_info(this._h, len))));
    }

    /** wasm: the uki.wasm bytes; pack: the .ukpack bytes (plain or gzipped). */
    static async create(wasm, pack) {
      const { instance } = await WebAssembly.instantiate(bytes(wasm), {});
      const x = instance.exports;
      const p = await gunzipIfNeeded(bytes(pack));
      const ptr = x.uki_alloc(p.length);
      new Uint8Array(x.memory.buffer, ptr, p.length).set(p);
      const h = x.uki_load(ptr, p.length);
      x.uki_free_bytes(ptr, p.length);
      if (!h) {
        const probe = Object.create(Engine.prototype);
        probe._x = x;
        throw new Error("UKi: cannot load pack: " + probe._error());
      }
      return new Engine(instance, h);
    }

    // calls f(outLenPtr) -> ptr, copies the returned bytes out and frees them
    _call(f) {
      const x = this._x;
      const lenPtr = x.uki_alloc(4);
      const ptr = f(lenPtr);
      const len = new Uint32Array(x.memory.buffer, lenPtr, 1)[0];
      x.uki_free_bytes(lenPtr, 4);
      if (!ptr) return null;
      const out = new Uint8Array(x.memory.buffer, ptr, len).slice();
      x.uki_free_bytes(ptr, len);
      return out;
    }

    _error() {
      return new TextDecoder().decode(this._call((len) => this._x.uki_last_error(len)));
    }

    tab(name) { return this.info.tabs.find((t) => t.name === name) || null; }
    slider(name) { return this.info.sliders.find((s) => s.name === name) || null; }

    /** PNG bytes (Uint8Array) of a character object. `options` is a scale number or
     * { scale, padding, hide: [tabs off for this picture only], hide_nodes: [rig paths left out],
     * canvas: { width, height, x, y } (fixed picture, her anchor at x, y),
     * focus: { node, size, dx, dy } (square window),
     * alpha: { "<rig path>": 0..1 } (opacity per piece for this picture only),
     * see_through: { "<tab or Family:n>": 0..1 } (whole items see-through, showing what they hide; at most 4) }. */
    renderPng(character, options) {
      const x = this._x;
      const opts = typeof options === "number" ? { scale: options } : (options || {});
      const enc = new TextEncoder();
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {}));
      const op = enc.encode(JSON.stringify(opts));
      const jp = put(js), oq = put(op);
      const png = this._call((len) => x.uki_render_png_with(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!png) throw new Error("UKi: render failed: " + this._error());
      return png;
    }

    /** Raw pixels: { width, height, rgba } (Uint8ClampedArray, straight alpha, ready for `new ImageData(rgba, width,
     * height)`). Options as renderPng; no PNG packing, so faster for per-frame redraws. */
    renderRgba(character, options) {
      const x = this._x, enc = new TextEncoder();
      const opts = typeof options === "number" ? { scale: options } : (options || {});
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {})), op = enc.encode(JSON.stringify(opts));
      const jp = put(js), oq = put(op);
      const out = this._call((len) => x.uki_render_rgba(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!out) throw new Error("UKi: render failed: " + this._error());
      const dv = new DataView(out.buffer, out.byteOffset, 8);
      return { width: dv.getUint32(0, true), height: dv.getUint32(4, true), rgba: new Uint8ClampedArray(out.buffer, out.byteOffset + 8) };
    }

    /** The picture as SVG text (vector paths, sharp at any zoom). Options, size and anchor as renderPng. */
    renderSvg(character, options) {
      const x = this._x, enc = new TextEncoder();
      const opts = typeof options === "number" ? { scale: options } : (options || {});
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {})), op = enc.encode(JSON.stringify(opts));
      const jp = put(js), oq = put(op);
      const out = this._call((len) => x.uki_render_svg(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!out) throw new Error("UKi: SVG render failed: " + this._error());
      return new TextDecoder().decode(out);
    }

    /** The picture as layers in draw order (bottom first): { width, height, origin: [x, y], layers: [{ z, owner, x, y,
     * width, height, png }] }. `owner` is the tab the layer's pieces belong to, null = body. `options` as renderPng
     * plus `layers: ["<tab>", ...]` (the tabs that get their own layers). Each png (Uint8Array) is cropped and sits at
     * (x, y) in the width x height frame; drawing them in order gives the normal picture. */
    renderLayers(character, options) {
      const x = this._x, enc = new TextEncoder();
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {})), op = enc.encode(JSON.stringify(options || {}));
      const jp = put(js), oq = put(op);
      const out = this._call((len) => x.uki_render_layers(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!out) throw new Error("UKi: layer render failed: " + this._error());
      const r = JSON.parse(new TextDecoder().decode(out));
      // options.pixels = "rgba": l.rgba (raw straight-alpha RGBA, width x height) instead of l.png (much faster)
      for (const l of r.layers) {
        if (l.png != null) l.png = bytes(l.png);
        if (l.rgba != null) l.rgba = new Uint8ClampedArray(bytes(l.rgba).buffer);
      }
      return r;
    }

    _text(fn, text) {
      const x = this._x;
      const b = new TextEncoder().encode(text);
      const p = x.uki_alloc(b.length);
      new Uint8Array(x.memory.buffer, p, b.length).set(b);
      const out = this._call((len) => fn(this._h, p, b.length, len));
      x.uki_free_bytes(p, b.length);
      return out && new TextDecoder().decode(out);
    }

    /** A Kisekae character code (KKL's latest format) as a character object. One character only: a whole-scene
     * code is read when exactly one character slot is filled (KisekaeImporter's form); the scene part is ignored. */
    importCode(code) {
      const out = this._text(this._x.uki_import_code, code);
      if (out == null) throw new Error("UKi: cannot read the code: " + this._error());
      return JSON.parse(out);
    }

    /** The character object as a Kisekae code (KKL's latest format); custom items have no code form. */
    exportCode(character) {
      const out = this._text(this._x.uki_export_code, JSON.stringify(character || {}));
      if (out == null) throw new Error("UKi: cannot write the code: " + this._error());
      return out;
    }

    dispose() {
      if (this._h) { this._x.uki_unload(this._h); this._h = 0; }
    }
  }

  let lastUrl = null;
  /** An object URL for PNG bytes; the previous one made by this helper is released. */
  function pngUrl(png) {
    if (lastUrl) URL.revokeObjectURL(lastUrl);
    lastUrl = URL.createObjectURL(new Blob([png], { type: "image/png" }));
    return lastUrl;
  }

  const UKI = { Engine, pngUrl };
  if (typeof module === "object" && module.exports) module.exports = UKI;
  root.UKI = UKI;
})(typeof globalThis !== "undefined" ? globalThis : this);
