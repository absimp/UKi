/* UKi editor worker (bundled after uki.js by build.py). Every reply carries the request's id.
 * In:  {type:"init", wasm, pack}  {type:"render", id, character, options}  {type:"layers", id, character, options}  {type:"import", id, code}  {type:"export", id, character}  {type:"items", id, bundle}
 *      {type:"open", id, file}: a saved file's bytes  {type:"wear", id, character, outfit, add}  {type:"save", id, data,
 *      options}, {type:"tag", id, png, data}: a character's or outfit's file bytes  {type:"outfit", id, character}
 *      {type:"stack", id, packs}: these add-on packs on the base pack, in place of the last ones (asset editor)  {type:"asset", id, request}
 *      {type:"pattern", id, pattern: {id, file, data, label}}: a pattern tile from an SVG / PNG (kept across "stack")
 *      {type:"glinit", id, canvas}: draw on the graphics card into this OffscreenCanvas (WebGL2)
 *      {type:"gldraw", id, character, options, layers, alpha}: the picture there (layers: as layer draw lists, items at
 *      these opacities 0..1)  {type:"glmix", id, alpha}: the last layers again at other opacities (no rebuild)
 *      {type:"gliso", id, character, options, tab, alpha}: asset editor, on the graphics card in the worker's own canvas:
 *      a * whole + (1 - a) * item (tab null: the whole character), sent back as an ImageBitmap (no pixel copy)
 *      {type:"glisomix", id, alpha}: the last pair again at another a (no rebuild)
 *      {type:"glpick", id, character, tab, size}: item picker picture on the graphics card (its own canvas): the item's
 *      box found first, then only that square drawn at size x size; {whole, item} ImageBitmaps (both null: nothing drawn)
 * Out: {type:"ready", info | error}  {id, width, height, rgba | layers | character | code | added + info | report + info | answer | error} */
let engine = null, gl = null, glLayers = null;
// asset editor's drawer (its own OffscreenCanvas) and its last item / whole pair
let isoGl = null, isoCanvas = null, iso = null;
// item picker's drawer (kept apart from the asset editor's pair)
let pickGl = null, pickCanvas = null;
function pickDraw(m) {
  if (!pickGl) {
    if (!UKI.WebGL.supported()) throw new Error("no WebGL2");
    pickCanvas = new OffscreenCanvas(1, 1);
    pickGl = new UKI.WebGL(engine, pickCanvas);
  }
  // the box in a 520 x 560 frame at scale 1 (lists only, nothing drawn), then the square around it, 15% margin
  const W = 520, H = 560, ox = W / 2, oy = H - 40, n = m.size || 192;
  const a = engine.asset({ op: "isolate_lists", character: m.character, tab: m.tab, options: { scale: 1, padding: 0, canvas: { width: W, height: H, x: ox, y: oy } } });
  const b = a.box;
  if (!b) { postMessage({ id: m.id, whole: null, item: null }); return; }
  const size = Math.max(26, b[2] - b[0], b[3] - b[1]) * 1.25, sx = (b[0] + b[2]) / 2 - size / 2, sy = (b[1] + b[3]) / 2 - size / 2, s = n / size;
  const r = engine.asset({ op: "isolate_lists", character: m.character, tab: m.tab, options: { scale: s, padding: 0, canvas: { width: n, height: n, x: (ox - sx) * s, y: (oy - sy) * s } } });
  pickGl.draw(r.whole); const whole = pickCanvas.transferToImageBitmap();
  pickGl.draw(r.item); const item = pickCanvas.transferToImageBitmap();
  postMessage({ id: m.id, whole, item }, [whole, item]);
}
function isoDraw(m) {
  const a = Math.min(1, Math.max(0, m.alpha ?? 1));
  const lists = iso.item ? [{ list: iso.whole, weight: a }, { list: iso.item, weight: 1 - a }].filter((x) => x.weight > 0) : [{ list: iso.whole, weight: 1 }];
  const t0 = performance.now();
  isoGl.drawMix(lists);
  const bitmap = isoCanvas.transferToImageBitmap();
  // timing: making the lists (engine), drawing them (graphics card)
  const ms = [Math.round(iso.listMs || 0), Math.round(performance.now() - t0)];
  iso.listMs = 0;
  postMessage({ id: m.id, width: iso.whole.width, height: iso.whole.height, box: iso.box, bitmap, ms }, [bitmap]);
}
// tiles added with "pattern", added again after "stack" (that starts from the base pack)
const tiles = [];
onmessage = async (e) => {
  const m = e.data;
  if (m.type === "init") {
    try {
      // (only the packs the user opens: not even the add-ons compiled into the library)
      engine = await UKI.Engine.create(m.wasm, m.pack, { builtinAddons: false });
      postMessage({ type: "ready", info: engine.info });
    } catch (err) {
      postMessage({ type: "ready", error: String(err) });
    }
    return;
  }
  try {
    if (m.type === "glinit") {
      gl = new UKI.WebGL(engine, m.canvas);
      postMessage({ id: m.id, samples: gl.samples });
    } else if (m.type === "gldraw") {
      let count = 1;
      if (m.layers) {
        glLayers = engine.layerDrawLists(m.character, m.options);
        gl.drawLayers(glLayers, m.alpha || {});
        count = glLayers.layers.length;
      } else {
        glLayers = null;
        gl.draw(engine.drawList(m.character, m.options));
      }
      postMessage({ id: m.id, width: gl.size[0], height: gl.size[1], count });
    } else if (m.type === "gliso") {
      if (!isoGl) {
        // (not WebGL.supported(isoCanvas): its context would keep the default settings, antialiasing on, and the
        // drawer's picture could not be copied onto it)
        if (!UKI.WebGL.supported()) throw new Error("no WebGL2");
        isoCanvas = new OffscreenCanvas(1, 1);
        isoGl = new UKI.WebGL(engine, isoCanvas);
      }
      const t0 = performance.now();
      if (m.tab) {
        const r = engine.asset({ op: "isolate_lists", character: m.character, options: m.options, tab: m.tab });
        iso = { item: r.item, whole: r.whole, box: r.box };
      } else iso = { item: null, whole: engine.drawList(m.character, m.options), box: null };
      iso.listMs = performance.now() - t0;
      isoDraw(m);
    } else if (m.type === "glpick") {
      pickDraw(m);
    } else if (m.type === "glisomix") {
      if (!iso) throw new Error("nothing drawn yet");
      isoDraw(m);
    } else if (m.type === "glmix") {
      if (glLayers) gl.drawLayers(glLayers, m.alpha || {});
      postMessage({ id: m.id });
    } else if (m.type === "render") {
      const r = engine.renderRgba(m.character, m.options);
      postMessage({ id: m.id, width: r.width, height: r.height, rgba: r.rgba }, [r.rgba.buffer]);
    } else if (m.type === "svg") {
      postMessage({ id: m.id, svg: engine.renderSvg(m.character, m.options) });
    } else if (m.type === "layers") {
      const layers = engine.renderLayers(m.character, m.options);
      postMessage({ id: m.id, layers }, layers.layers.map((l) => (l.rgba || l.png).buffer));
    } else if (m.type === "import") {
      postMessage({ id: m.id, character: engine.importCode(m.code) });
    } else if (m.type === "pattern") {
      const t = m.pattern;
      const added = engine.addPattern(t.id, t.file, t.data, 0, 0, t.label || "");
      tiles.push(t);
      postMessage({ id: m.id, added, info: engine.info });
    } else if (m.type === "items") {
      const added = engine.addItems(m.bundle);
      postMessage({ id: m.id, added, info: engine.info });
    } else if (m.type === "stack") {
      // the add-ons again in place of the last ones (the engine puts back only what they changed), then the tiles
      // the page added (they live in what is put back)
      const report = engine.restack(m.packs);
      for (const t of tiles) engine.addPattern(t.id, t.file, t.data, 0, 0, t.label || "");
      if (gl) gl.setEngine(engine);
      if (isoGl) isoGl.setEngine(engine);
      if (pickGl) pickGl.setEngine(engine);
      postMessage({ id: m.id, report, info: engine.info });
    } else if (m.type === "stats") {
      postMessage({ id: m.id, wasmBytes: engine._x.memory.buffer.byteLength });
    } else if (m.type === "asset") {
      postMessage({ id: m.id, answer: engine.asset(m.request) });
    } else if (m.type === "open") {
      postMessage({ id: m.id, opened: engine.open(m.file) });
    } else if (m.type === "outfit") {
      postMessage({ id: m.id, outfit: engine.outfit(m.character) });
    } else if (m.type === "wear") {
      postMessage({ id: m.id, character: engine.wear(m.character, m.outfit, m.add) });
    } else if (m.type === "save" || m.type === "tag") {
      const file = m.type === "save" ? engine.save(m.data, m.options) : engine.tagPng(m.png, m.data);
      postMessage({ id: m.id, file }, [file.buffer]);
    } else if (m.type === "export") {
      postMessage({ id: m.id, code: engine.exportCode(m.character) });
    }
  } catch (err) {
    postMessage({ id: m.id, error: String(err) });
  }
};
