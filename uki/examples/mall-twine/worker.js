/* UKi render worker (bundled after uki.js into uki_data.js's UKI_WORKER_SRC by setup_examples.py).
 * Messages in:  {type:"init", wasm, pack}  {type:"render", id, character, options, svg?}
 * Messages out: {type:"ready", info}  {type:"png", id, png | error, mime?} (png = SVG text bytes when svg) */
let engine = null;
/* the items (tabs and "<family>:<n>" copies) wearing a see-through colour */
function seeThrough(ch) {
  const clear = (cs) => (cs || []).some((h) => h && h.length === 8 && !/FF$/i.test(h));
  const s = new Set();
  for (const [t, cs] of Object.entries(ch.colors || {})) if (clear(cs)) s.add(t);
  const n = {};
  for (const c of ch.copies || []) {
    const k = (n[c.family] = (n[c.family] ?? -1) + 1);
    if (clear(c.colors)) s.add(c.family + ":" + k);
  }
  return s;
}
onmessage = async (e) => {
  const m = e.data;
  if (m.type === "init") {
    try {
      engine = await UKI.Engine.create(m.wasm, m.pack);
      postMessage({ type: "ready", info: engine.info });
    } catch (err) {
      postMessage({ type: "ready", error: String(err) });
    }
  } else if (m.type === "render") {
    try {
      if (m.svg) {
        // vector picture, by layers: sharp at any size, and see-through colours (RRGGBBAA) show what their item
        // hides: the layers marked data-under="<items>" are drawn when one of those items is see-through
        const svg = engine.renderSvg(m.character, Object.assign({ layers: true }, m.options));
        const clear = seeThrough(m.character);
        const out = clear.size ? svg.replace(/ data-under="([^"]*)" display="none"/g, (all, items) =>
          items.split(" ").some((i) => clear.has(i)) ? ` data-under="${items}"` : all) : svg;
        const png = new TextEncoder().encode(out);
        postMessage({ type: "png", id: m.id, png, mime: "image/svg+xml" }, [png.buffer]);
      } else {
        const png = engine.renderPng(m.character, m.options);
        postMessage({ type: "png", id: m.id, png }, [png.buffer]);
      }
    } catch (err) {
      postMessage({ type: "png", id: m.id, error: String(err) });
    }
  }
};
