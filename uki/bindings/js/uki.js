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

    /** wasm: the uki.wasm bytes; pack: the .ukpack bytes (plain or gzipped). The built-in add-ons (UKiAddons:
     * preset patterns) are stacked on unless options.builtinAddons is false. */
    static async create(wasm, pack, options = {}) {
      const { instance } = await WebAssembly.instantiate(bytes(wasm), {});
      const x = instance.exports;
      const p = await gunzipIfNeeded(bytes(pack));
      const ptr = x.uki_alloc(p.length);
      new Uint8Array(x.memory.buffer, ptr, p.length).set(p);
      const h = (options.builtinAddons === false ? x.uki_load_bare : x.uki_load)(ptr, p.length);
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

    /** The picture as SVG text (vector paths, sharp at any zoom). Options, size and anchor as renderPng;
     * also layers (true or a list: one group per layer) and seam_fix (no lines in browsers where clothes meet: on when
     * left out, off with layers, where its patches would show when you fade a layer yourself). */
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

    /** The picture as drawing commands for a graphics card (WebGL / WebGPU): { width, height, origin, cmds: [...] };
     * each command fills or strokes a pack path ([shape, path]) with a transform to output pixels and a final colour,
     * or opens / closes a clip or a blend layer. Turn each path into triangles once with pathMesh. Options as
     * renderPng. Format: uki-ffi drawlist.rs. */
    drawList(character, options) {
      const x = this._x, enc = new TextEncoder();
      const opts = typeof options === "number" ? { scale: options } : (options || {});
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {})), op = enc.encode(JSON.stringify(opts));
      const jp = put(js), oq = put(op);
      const out = this._call((len) => x.uki_draw_list(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!out) throw new Error("UKi: draw list failed: " + this._error());
      return JSON.parse(new TextDecoder().decode(out));
    }

    /** The picture's layers as draw lists: { width, height, origin, layers: [{ owner, under, blend, cmds }] } (owners
     * as renderLayers, commands as drawList, one frame). Options as renderLayers. */
    layerDrawLists(character, options) {
      const x = this._x, enc = new TextEncoder();
      const opts = typeof options === "number" ? { scale: options } : (options || {});
      const put = (b) => { const p = x.uki_alloc(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return p; };
      const js = enc.encode(JSON.stringify(character || {})), op = enc.encode(JSON.stringify(opts));
      const jp = put(js), oq = put(op);
      const out = this._call((len) => x.uki_layer_draw_lists(this._h, jp, js.length, oq, op.length, len));
      x.uki_free_bytes(jp, js.length);
      x.uki_free_bytes(oq, op.length);
      if (!out) throw new Error("UKi: layer draw lists failed: " + this._error());
      return JSON.parse(new TextDecoder().decode(out));
    }

    /** One pack path as triangles in path space: { vertices: [x, y, ...], indices: [...] }; its fill (even-odd) when
     * strokeWidth is 0, else its stroke of that width in path units. tolerance 0 = 0.05. */
    pathMesh(shape, path, strokeWidth = 0, round = true, tolerance = 0) {
      const out = this._call((len) => this._x.uki_path_mesh(this._h, shape, path, strokeWidth, round ? 1 : 0, tolerance, len));
      if (!out) throw new Error("UKi: path mesh failed: " + this._error());
      return JSON.parse(new TextDecoder().decode(out));
    }

    /** uki_webgl.js only: an outline's triangles, made from the path stretched by [k, angle] (a slanted transform's
     * stretch, so the line keeps one width). */
    _strokeMesh(shape, path, width, round, tolerance, stretch) {
      const out = this._call((len) => this._x.uki_stroke_mesh(this._h, shape, path, width, round ? 1 : 0, tolerance, stretch[0], stretch[1], len));
      if (!out) throw new Error("UKi: path mesh failed: " + this._error());
      return JSON.parse(new TextDecoder().decode(out));
    }

    /** A pack bitmap a draw list's image paint names: { width, height, rgba } (straight RGBA8, rows top to bottom). */
    bitmap(shape, image) {
      const out = this._call((len) => this._x.uki_bitmap(this._h, shape, image, len));
      if (!out) throw new Error("UKi: bitmap failed: " + this._error());
      const dv = new DataView(out.buffer, out.byteOffset, 8);
      return { width: dv.getUint32(0, true), height: dv.getUint32(4, true), rgba: new Uint8ClampedArray(out.buffer, out.byteOffset + 8) };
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

    /** Add custom items (items.json + SVG art; see ITEM_FORMAT.md) to the loaded pack: `bundle` is
     * {items: <items.json object>, files: {"<art>": "<svg text>" or "data:image/png;base64,..."}}. Each becomes a new option of its tab. Returns
     * [{id, label, tab, option}]; this.info is updated. */
    addItems(bundle) {
      const out = this._text(this._x.uki_add_items, typeof bundle === "string" ? bundle : JSON.stringify(bundle));
      if (out == null) throw new Error("UKi: cannot add the items: " + this._error());
      this.info = JSON.parse(new TextDecoder().decode(this._call((len) => this._x.uki_info(this._h, len))));
      return JSON.parse(out);
    }

    /** Stack add-on packs onto the loaded pack (see PACKS.md): packs = [{pack: <pack.json object>, files:
     * {"<name>": "<text or data URL>"}} or {packed: "<base64 of a packed add-on>"}, ...]; order = pack ids (as
     * load-order.txt). Returns the report {loaded, skipped, conflicts, errors, items}; this.info is updated. A
     * character's option may then be an item's name ("pack.id:item"). */
    addPacks(packs, order) {
      const out = this._text(this._x.uki_add_packs, JSON.stringify({ packs, order: order || null }));
      if (out == null) throw new Error("UKi: cannot add the packs: " + this._error());
      this.info = JSON.parse(new TextDecoder().decode(this._call((len) => this._x.uki_info(this._h, len))));
      return JSON.parse(out);
    }

    /** Stack these add-ons in place of the ones the last restack stacked (as addPacks on a fresh engine, much
     * faster: only what stacking changed is put back). The first call takes the pack as it is now as the base: call
     * it on an engine with no add-ons of the user's yet, and use restack, not addPacks, from then on. For editors
     * that stack again after every change. Same report as addPacks. */
    restack(packs, order) {
      const out = this._text(this._x.uki_restack, JSON.stringify({ packs, order: order || null }));
      if (out == null) throw new Error("UKi: cannot stack the packs: " + this._error());
      this.info = JSON.parse(new TextDecoder().decode(this._call((len) => this._x.uki_info(this._h, len))));
      return JSON.parse(out);
    }

    /** A pattern tile from an SVG or PNG, no add-on pack needed: file = a name saying which ("dots.svg",
     * "tile.png"), data = SVG text, PNG bytes (Uint8Array) or a data URL. Characters then use it: patterns:
     * [{tab: "Skirt", slot: 0, pattern: id, scale: 1, angle: 0, x: 0, y: 0}]. Shapes named fill1 / fill2 / fill3...
     * take the item's colours (ITEM_FORMAT.md). width / height (the repeat cell) default to the file's own size. Returns
     * {id, width, height}; this.info is updated. */
    addPattern(id, file, data, width = 0, height = 0, label = "") {
      if (data instanceof Uint8Array) {
        let s = "";
        for (let i = 0; i < data.length; i += 0x8000) s += String.fromCharCode.apply(null, data.subarray(i, i + 0x8000));
        data = file.toLowerCase().endsWith(".png") ? "data:image/png;base64," + btoa(s) : new TextDecoder().decode(data);
      }
      const out = this._text(this._x.uki_add_pattern, JSON.stringify({ id, file, data, width, height, label }));
      if (out == null) throw new Error("UKi: cannot add the pattern: " + this._error());
      this.info = JSON.parse(new TextDecoder().decode(this._call((len) => this._x.uki_info(this._h, len))));
      return JSON.parse(out);
    }

    /** Asset-editor requests (see uki_asset in the C ABI): {op: "template" | "item_slots" | "frame_svg" | "pack" |
     * "unpack", ...}. Returns the parsed JSON answer. */
    asset(request) {
      const out = this._text(this._x.uki_asset, JSON.stringify(request));
      if (out == null) throw new Error("UKi: " + this._error());
      return JSON.parse(out);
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

    // calls an engine function with several buffers (objects as JSON text); null -> an Error
    _with(fn, what, buffers, ...rest) {
      const x = this._x, args = [], sizes = [];
      for (const b of buffers) {
        const d = b instanceof Uint8Array ? b : new TextEncoder().encode(typeof b === "string" ? b : JSON.stringify(b || {}));
        const p = x.uki_alloc(d.length);
        new Uint8Array(x.memory.buffer, p, d.length).set(d);
        args.push(p, d.length); sizes.push([p, d.length]);
      }
      const out = this._call((len) => fn(this._h, ...args, ...rest, len));
      for (const [p, n] of sizes) x.uki_free_bytes(p, n);
      if (!out) throw new Error(`UKi: ${what}: ` + this._error());
      return out;
    }

    /** The outfit of a character: clothes, accessories, ears, horns, tail, wings, held items and their patterns, as an object of the
     * same shape with kind: "outfit". README "Saving characters and outfits". */
    outfit(character) {
      return JSON.parse(new TextDecoder().decode(this._with(this._x.uki_outfit, "no outfit", [character])));
    }

    /** The character in an outfit (or in another character's), as a new object. add false: its clothes come off first, it
     * wears exactly the outfit; true: the outfit's items go on in place of the same items, the rest stays. */
    wear(character, outfit, add = false) {
      return JSON.parse(new TextDecoder().decode(this._with(this._x.uki_wear, "cannot put the outfit on", [character, outfit], add ? 1 : 0)));
    }

    /** A character or outfit as file bytes (Uint8Array): a PNG picture with the data inside (an outfit on a gray
     * mannequin; options as renderPng), or { format: "json" }. open() reads both. */
    save(data, options) {
      return this._with(this._x.uki_save, "cannot save", [data, typeof options === "number" ? { scale: options } : options]);
    }

    /** Your own PNG bytes with a character or outfit put inside, for open(). */
    tagPng(png, data) {
      return this._with(this._x.uki_tag_png, "cannot save", [bytes(png), data]);
    }

    /** A saved file's bytes: { kind: "character" | "outfit", data, missing: { packs: [{ id, label }], items: [name] } }.
     * `missing`: what the loaded packs do not have; the data works without them, those items are not drawn. Throws for
     * any other file, an ordinary picture too. */
    open(file) {
      return JSON.parse(new TextDecoder().decode(this._with(this._x.uki_open, "cannot open the file", [bytes(file)])));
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
