// WebGL2 drawer check in headless Edge/Chrome: the same picture from the engine's CPU drawer (renderRgba) and from
// uki_webgl.js, plain and with items see-through; prints differing pixels and times, saves the pictures.
//   node webgl_check.js <browser.exe> <uki.wasm> <pack.ukpack> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, wasm, pack, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const here = __dirname;
const html = `<!DOCTYPE html><meta charset="utf-8"><body><script>
window.WASM = ${JSON.stringify(fs.readFileSync(wasm).toString("base64"))};
window.PACK = ${JSON.stringify(fs.readFileSync(pack).toString("base64"))};
</script><script>${fs.readFileSync(path.join(here, "uki.js"), "utf8")}</script>
<script>${fs.readFileSync(path.join(here, "uki_webgl.js"), "utf8")}</script>
<script>
const b64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
async function run() {
  const e = await UKI.Engine.create(b64(WASM), b64(PACK));
  const canvas = new OffscreenCanvas(1, 1);
  const g = new UKI.WebGL(e, canvas);
  const gl = g.gl;
  const read = (w, h) => {
    const px = new Uint8Array(w * h * 4);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
    // bottom-up premultiplied -> top-down straight
    const out = new Uint8ClampedArray(px.length);
    for (let y = 0; y < h; y++) for (let x = 0; x < w * 4; x += 4) {
      const s = (h - 1 - y) * w * 4 + x, d = y * w * 4 + x, a = px[s + 3];
      for (let k = 0; k < 3; k++) out[d + k] = a ? Math.min(255, Math.round(px[s + k] * 255 / a)) : 0;
      out[d + 3] = a;
    }
    return out;
  };
  const cmp = (a, b) => {
    let n16 = 0, n64 = 0;
    for (let i = 0; i < a.length; i += 4) {
      let d = 0;
      for (let k = 0; k < 4; k++) {
        // compare premultiplied (colour under a nearly clear pixel does not matter)
        const pa = k < 3 ? a[i + k] * a[i + 3] / 255 : a[i + 3], pb = k < 3 ? b[i + k] * b[i + 3] / 255 : b[i + 3];
        d = Math.max(d, Math.abs(pa - pb));
      }
      n16 += d > 16; n64 += d > 64;
    }
    return { n16, n64, of: a.length / 4 };
  };
  const out = { pictures: {} };
  const base = { scale: 1, padding: 4 };
  // one fixed frame for both (the draw list's frame around the character)
  const first = e.drawList({}, base);
  const opt = { ...base, canvas: { width: first.width, height: first.height, x: first.origin[0], y: first.origin[1] } };
  const cpu = e.renderRgba({}, opt);
  let t = performance.now();
  const list = e.drawList({}, opt);
  const tList = performance.now() - t;
  g.draw(list);
  const gpu = read(list.width, list.height);
  t = performance.now();
  for (let i = 0; i < 5; i++) { g.draw(e.drawList({}, opt)); gl.finish(); }
  out.plain = { ...cmp(cpu.rgba, gpu), size: [list.width, list.height], cmds: list.cmds.length, msList: Math.round(tList), msDraw: Math.round((performance.now() - t) / 5) };
  t = performance.now();
  for (let i = 0; i < 3; i++) e.renderRgba({}, opt);
  out.plain.msCpu = Math.round((performance.now() - t) / 3);
  out.pictures.plain_cpu = [cpu.width, cpu.height, Array.from(cpu.rgba)];
  out.pictures.plain_gl = [list.width, list.height, Array.from(gpu)];
  // see-through: the first worn layer owners at 0.3, 0.5, 0.7
  const layers = e.layerDrawLists({}, opt);
  const owners = [...new Set(layers.layers.map((l) => l.owner).filter((o) => o != null))].slice(0, 3);
  const alpha = {};
  owners.forEach((o, i) => (alpha[o] = 0.3 + 0.2 * i));
  const cpuS = e.renderRgba({}, { ...opt, see_through: alpha });
  g.drawLayers(layers, alpha);
  const gpuS = read(layers.width, layers.height);
  t = performance.now();
  for (let i = 0; i < 5; i++) { g.drawLayers(layers, alpha); gl.finish(); }
  const tMix = (performance.now() - t) / 5;
  t = performance.now();
  for (let i = 0; i < 3; i++) e.layerDrawLists({}, opt);
  const tLayers = (performance.now() - t) / 3;
  t = performance.now();
  for (let i = 0; i < 3; i++) e.renderRgba({}, { ...opt, see_through: alpha });
  out.see = { alpha, ...cmp(cpuS.rgba, gpuS), msMix: Math.round(tMix), msLayerLists: Math.round(tLayers), msCpu: Math.round((performance.now() - t) / 3) };
  out.pictures.see_cpu = [cpuS.width, cpuS.height, Array.from(cpuS.rgba)];
  out.pictures.see_gl = [layers.width, layers.height, Array.from(gpuS)];
  out.renderer = gl.getParameter(gl.RENDERER);
  return out;
}
window.result = run().catch((e) => ({ error: String(e && e.stack || e) }));
</script>`;
const file = path.resolve(outdir, "webgl_check.html");
fs.writeFileSync(file, html);
const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=9335", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "file:///" + file.replace(/\\/g, "/").replace(/ /g, "%20")], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function png(w, h, rgba) {
  const zlib = require("zlib");
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 4 + 1)] = 0; Buffer.from(rgba.slice(y * w * 4, (y + 1) * w * 4)).copy(raw, y * (w * 4 + 1) + 1); }
  const crcT = []; for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; crcT[n] = c >>> 0; }
  const crc = (b) => { let c = 0xffffffff; for (const x of b) c = crcT[(c ^ x) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
  const ih = Buffer.alloc(13); ih.writeUInt32BE(w, 0); ih.writeUInt32BE(h, 4); ih[8] = 8; ih[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ih), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

(async () => {
  let ws;
  for (let i = 0; i < 60 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9335/json")).json()).find((t) => t.type === "page");
      if (t) ws = new WebSocket(t.webSocketDebuggerUrl);
    } catch (e) { await sleep(300); }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const pending = {};
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; } });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  for (let i = 0; i < 200; i++) {
    const k = await send("Runtime.evaluate", { expression: "typeof window.result", returnByValue: true });
    if (k.result && k.result.result && k.result.result.value === "object") break;
    await sleep(250);
  }
  const r = await send("Runtime.evaluate", { expression: "window.result", awaitPromise: true, returnByValue: true });
  const v = r.result.result.value;
  if (!v || v.error) { console.log("FAILED", v ? v.error : JSON.stringify(r).slice(0, 500)); }
  else {
    for (const [n, [w, h, px]] of Object.entries(v.pictures)) fs.writeFileSync(path.join(outdir, n + ".png"), png(w, h, px));
    delete v.pictures;
    console.log(JSON.stringify(v, null, 1));
  }
  ws.close(); proc.kill(); process.exit(0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
