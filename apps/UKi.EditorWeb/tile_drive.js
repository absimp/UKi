// Headless check of the asset editor's pattern tiles: built-in tiles listed under the base, a new tile in a new pack,
// its SVG edited, a built-in duplicated, the tile tried on the character (the picture changes), pack and unpack.
//   node tile_drive.js <browser.exe> <UKi Asset Editor.html> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).split(path.sep).join("/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9336", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1700,950", "--force-device-scale-factor=1", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9336/json")).json()).find((t) => t.type === "page");
      if (t) ws = new WebSocket(t.webSocketDebuggerUrl);
    } catch (e) { await sleep(300); }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const pending = {};
  ws.addEventListener("message", (m) => {
    const d = JSON.parse(m.data);
    if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; }
    if (d.method === "Runtime.exceptionThrown") { failed = true; console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 900)); }
  });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result && r.result.exceptionDetails) { failed = true; console.log("JS ERROR", JSON.stringify(r.result.exceptionDetails).slice(0, 700)); } return r.result && r.result.result ? r.result.result.value : undefined; };
  const shot = async (n) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); console.log("shot", n); };
  const mouse = (type, x, y) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const idle = async () => { for (let i = 0; i < 200; i++) { if (await js("!busy && !working && !(edit && edit.dirty)")) break; await sleep(150); } await sleep(500); };
  await send("Runtime.enable", {});
  for (let i = 0; i < 240; i++) { if (await js("typeof info !== 'undefined' && !!info && document.getElementById('tree').children.length > 0")) break; await sleep(250); }
  await idle();
  await js("ask = async (t, v) => v; choose = async () => 0;");   // dialogs take their first answer
  const pic = () => js("(() => { const c = document.getElementById('pic'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let h = 0; for (let i = 0; i < d.length; i += 7) h = (h * 31 + d[i]) | 0; return h; })()");
  check(await js("tilesOf('base').length") === 0, "the base pack has no tiles");
  await js("(async () => { addons.push(newPackObj('me.test')); await restack(); })()");
  await idle();
  const B = require("./addon_bundle.js")(), I = B.files["items.json"]; delete B.files["items.json"];
  await js(`openPack(${JSON.stringify(B.pack)}, ${I}, ${JSON.stringify(B.files)})`); await idle();
  check(await js("tilesOf(addons[1]).length") === 12, "the add-on pack's tiles under it");
  await js("newTile(addons[0])");
  await idle();
  check(await js("addons[0].items.patterns.length === 1 && info.patterns.some(x => x.id === 'me.test:new-tile')"), "new tile in the pack and loaded: " + await js("JSON.stringify(info.patterns.map(x => x.id).slice(-2))"));
  check(await js("selTile && selTile.id === 'me.test:new-tile' && !!document.querySelector('#details textarea')"), "tile details with its SVG");
  await sleep(500);
  const tinted = await js("(() => { const cv = document.getElementById('pic'); const d = cv.getContext('2d').getImageData(0, 0, cv.width, cv.height).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i + 1] < 150) n++; return n; })()");
  check(tinted > 2000, "stage shows the tiles in the layer colour: " + tinted + " px");
  await shot("t1_tile");
  // drawing on the stage: the tile is the drawing (tile units), a rectangle dragged in the cell goes into its file
  check(await js("!!tileEdit && !!edit && !!place && pieces().length === 1"), "tile open on the stage with its piece: " + await js("JSON.stringify([!!tileEdit, !!edit, place, edit && pieces().length])"));
  const cellPx = await js("(() => { const m = edit.art.getScreenCTM(); const a = new DOMPoint(2, 2).matrixTransform(m), b = new DOMPoint(18, 7).matrixTransform(m); return [a.x, a.y, b.x, b.y]; })()");
  const stageBefore = await pic();
  await js("tool = 'rect'; showDetails()"); await idle();
  await mouse("mousePressed", cellPx[0], cellPx[1]);
  for (let k = 1; k <= 5; k++) await mouse("mouseMoved", cellPx[0] + (cellPx[2] - cellPx[0]) * k / 5, cellPx[1] + (cellPx[3] - cellPx[1]) * k / 5);
  await mouse("mouseReleased", cellPx[2], cellPx[3]);
  await sleep(1200); await idle();
  check(await js("pieces().length === 2 && (addons[0].files['patterns/new-tile.svg'].match(/<path/g) || []).length === 2"), "rectangle drawn into the tile file: " + await js("addons[0].files['patterns/new-tile.svg'].replace(/\\s+/g, ' ').slice(0, 400)"));
  check(await js("/viewBox=\"0 0 20 20\"/.test(addons[0].files['patterns/new-tile.svg'])"), "tile keeps its own box");
  check((await pic()) !== stageBefore, "stage shows the new drawing repeated");
  await shot("t1b_drawn");
  await js("$('undo').onclick()"); await sleep(1200); await idle();
  check(await js("pieces().length === 1 && (addons[0].files['patterns/new-tile.svg'].match(/<path/g) || []).length === 1"), "undo takes it out of the file again");
  // edit the SVG text: a stripe instead of a dot
  await js("(() => { const ta = document.querySelector('#details textarea'); ta.value = '<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"10\" height=\"4\" fill=\"#fff\"/></svg>'; ta.oninput(); })()");
  await sleep(1500); await idle();
  check(await js("addons[0].files['patterns/new-tile.svg'].includes('rect') && !working"), "SVG edit kept and restacked");
  check(await js("JSON.stringify(info.patterns.find(x => x.id === 'me.test:new-tile'))") != null, "edited tile still loads");
  check(await js("pieces().length === 1 && tileEdit.vb.join() === '0,0,10,10'"), "the stage drawing follows the source text: " + await js("JSON.stringify(tileEdit.vb)"));
  // a tile of another pack copied into this one
  await js("clip = { tile: { ...tileCopy(addons[1], tilesOf(addons[1]).find((t) => t.id.endsWith(':hearts'))), label: 'Hearts copy' } }; pasteTile(addons[0])");
  await idle();
  check(await js("addons[0].items.patterns.length === 2 && addons[0].files['patterns/hearts-copy.svg'] != null"), "a tile copied from the other pack: " + await js("JSON.stringify(addons[0].items.patterns)"));
  // tried on the character
  await js("showTile(addons[0], tilesOf(addons[0])[0])"); await idle();
  const before = await pic();
  await js("[...document.querySelectorAll('#details button')].find(b => b.textContent.startsWith('Try on')).click()");
  await sleep(500); await idle();
  check(await js("(ch.patterns || []).length === 1 && ch.patterns[0].pattern === 'me.test:new-tile'"), "pattern layer added: " + await js("JSON.stringify(ch.patterns)"));
  check((await pic()) !== before, "picture changed with the tile on");
  await shot("t2_tried");
  // pack and unpack: the tiles travel with the pack
  const rt = await js("(async () => { const a = await asset({ op: 'pack', ...bundle(addons[0]) }); const u = await asset({ op: 'unpack', packed: a.packed }); return JSON.parse(u.files['items.json']).patterns.length + ' ' + Object.keys(u.files).filter(f => f.startsWith('patterns/')).length; })()");
  check(rt === "2 2", "pack + unpack keep tiles and files: " + rt);
  // delete: the layer using it goes too
  await js("deleteTile(addons[0], tilesOf(addons[0])[0])"); await idle();
  check(await js("addons[0].items.patterns.length === 1 && !addons[0].files['patterns/new-tile.svg'] && (ch.patterns || []).length === 0"), "deleted with its file and layer");
  console.log(failed ? "FAILED" : "ALL OK");
  ws.close(); proc.kill(); process.exit(failed ? 1 : 0);
})().catch((e) => { console.log("ERROR", e); proc.kill(); process.exit(1); });
