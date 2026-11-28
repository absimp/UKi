/* UKi editor worker (bundled after uki.js by build.py). Every reply carries the request's id.
 * In:  {type:"init", wasm, pack}  {type:"render", id, character, options}  {type:"layers", id, character, options}  {type:"import", id, code}  {type:"export", id, character}
 * Out: {type:"ready", info | error}  {id, width, height, rgba | layers | character | code | error} */
let engine = null;
onmessage = async (e) => {
  const m = e.data;
  if (m.type === "init") {
    try {
      engine = await UKI.Engine.create(m.wasm, m.pack);
      postMessage({ type: "ready", info: engine.info });
    } catch (err) {
      postMessage({ type: "ready", error: String(err) });
    }
    return;
  }
  try {
    if (m.type === "render") {
      const r = engine.renderRgba(m.character, m.options);
      postMessage({ id: m.id, width: r.width, height: r.height, rgba: r.rgba }, [r.rgba.buffer]);
    } else if (m.type === "layers") {
      const layers = engine.renderLayers(m.character, m.options);
      postMessage({ id: m.id, layers }, layers.layers.map((l) => (l.rgba || l.png).buffer));
    } else if (m.type === "import") {
      postMessage({ id: m.id, character: engine.importCode(m.code) });
    } else if (m.type === "export") {
      postMessage({ id: m.id, code: engine.exportCode(m.character) });
    }
  } catch (err) {
    postMessage({ id: m.id, error: String(err) });
  }
};
