// Profile of the asset editor: wall time of common user actions and the worker requests each made.


//   node prof_drive.js <browser.exe> <UKi Asset Editor.html> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).split(path.sep).join("/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9343", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1700,950", "--force-device-scale-factor=1", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9343/json")).json()).find((t) => t.type === "page");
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
  const tBoot = Date.now();
  for (let i = 0; i < 400; i++) { if (await js("typeof info !== 'undefined' && !!info && document.getElementById('tree').children.length > 0")) break; await sleep(100); }
  const boot = Date.now() - tBoot;
  await js("ask = async (t, v) => v; choose = async () => 1;");
  const results = [];
  // one user action: wall time until the page is idle (no render, no rebuild, no pending save), and its requests
  const act = async (name, expr, settle = true) => {
    await js("profLog.length = 0");
    const t0 = Date.now();
    await js(expr);
    if (settle) await idle0();
    const ms = Date.now() - t0;
    const log = await js("profLog.map(([w, t]) => w + ' ' + t).join(', ')");
    results.push([name, ms, log]);
    console.log(`${String(ms).padStart(6)} ms  ${name}\n           ${log}`);
  };
  // ready for the user: picture and details done (a pose search may still run in the background, in slices)
  const idle0 = async () => { for (let i = 0; i < 600; i++) { if (await js("!busy && !working && !detailsBusy && !(edit && edit.dirty)")) break; await sleep(25); } };
  const searchesDone = async () => { for (let i = 0; i < 2000; i++) { if (await js("!Object.values(poseTables).includes('busy')")) break; await sleep(50); } };
  console.log(`${String(boot).padStart(6)} ms  page load to ready`);
  await act("background tab scan after load (idle wait)", "new Promise(r => setTimeout(r, 50))");
  await act("select base Skirt 5", "selectItem('base', 'Skirt', packItems('base', 'Skirt')[4])");
  await act("(background) pose search still running after that", "(async () => { while (Object.values(poseTables).includes('busy')) await new Promise(r => setTimeout(r, 50)); })()", false);
  await act("select base Skirt 5 again (cached?)", "selectItem('base', 'Skirt', packItems('base', 'Skirt')[4])");
  await act("next part", "(async () => { await commitNow(); slotIdx = 1; edit = null; await showPart(1); await showDetails(); })()");
  await searchesDone();
  await act("next frame", "(async () => { const s = slots[slotIdx]; const f = (frameOf[s.path] || 1) + 1; frameOf[s.path] = f; edit = null; const t = await framePoses(s); if (t && t[f]) { ch = fromView(t[f]); showPage(page); render(); } await showDetails(); })()");
  await act("move a piece (commit edit)", "(async () => { const g = pieces()[0]; snapshot(); setPieceMatrix(g, new DOMMatrix().translate(3, 0).multiply(pieceMatrix(g))); markDirty(false); await commitNow(); })()");
  await act("move it again", "(async () => { const g = pieces()[0]; snapshot(); setPieceMatrix(g, new DOMMatrix().translate(3, 0).multiply(pieceMatrix(g))); markDirty(false); await commitNow(); })()");
  await act("undo", "(async () => { await restoreSnap(undoStack, redoStack); await commitNow(); })()");
  await act("character change (hair 3)", "(async () => { ch.options = ch.options || {}; ch.options.Hair = 3; await render(); })()");
  await act("select base Horns 2", "(async () => { await selectItem('base', 'Horns', packItems('base', 'Horns')[1]); })()");
  await act("new pack", "(async () => { addons.push(newPackObj('me.prof')); await restack(); })()");
  await act("new item (Jacket)", "newItem(addons[addons.length - 1], 'Jacket')");
  await act("draw on new item (commit)", "(async () => { const g = pieces()[0] || newPiece('M0 0 L20 0 L20 20 Z'); snapshot(); setPieceMatrix(g, new DOMMatrix().translate(2, 0).multiply(pieceMatrix(g))); markDirty(false); await commitNow(); })()");
  await act("zoom", "(async () => { setZoom(zoom * 1.25); await render(); })()");
  fs.writeFileSync(path.join(outdir, "prof.json"), JSON.stringify({ boot, results }, null, 1));
  ws.close(); proc.kill(); process.exit(0);
})();
