// Smoke test of the one-file editor in headless Edge/Chrome: waits for the engine, opens a few pages, changes an
// item, imports and exports a code, and saves screenshots.   node test_drive.js <browser.exe> <editor.html> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9334", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1280,800", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9334/json")).json()).find((t) => t.type === "page");
      if (t) ws = new WebSocket(t.webSocketDebuggerUrl);
    } catch (e) { await sleep(300); }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const pending = {};
  ws.addEventListener("message", (m) => {
    const d = JSON.parse(m.data);
    if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; }
    if (d.method === "Runtime.exceptionThrown") console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 600));
  });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); return r.result && r.result.result ? r.result.result.value : r.result; };
  const shot = async (n) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); console.log("shot", n); };
  await send("Runtime.enable", {});
  const t0 = Date.now();
  for (let i = 0; i < 240; i++) { if (await js("document.getElementById('status').textContent.includes('items')")) break; await sleep(250); }
  console.log("first picture after ms", Date.now() - t0, "status:", await js("document.getElementById('status').textContent"));
  await sleep(500);
  await shot("0_start");
  // the Hair page, then a different hairstyle
  await js("[...document.querySelectorAll('#header button')].find(b => b.textContent === 'Shirts & vests').click()");
  await js("(() => { const n = document.querySelector('#page input[type=number]'); n.value = 3; n.oninput(); })()");
  await sleep(2500);
  await shot("1_hair");
  await js("[...document.querySelectorAll('#header button')].find(b => b.textContent === 'Ribbons').click()");
  await sleep(500);
  await shot("2_ribbons");
  const code = await js("new Promise(r => { const id = ++renderId; waiters[id] = m => r(m.code || m.error); worker.postMessage({ type: 'export', id, character: ch }); })");
  console.log("exported code:", String(code).slice(0, 80));
  const back = await js(`new Promise(r => { const id = ++renderId; waiters[id] = m => r(m.error || Object.keys(m.character.options || {}).length); worker.postMessage({ type: 'import', id, code: ${JSON.stringify(code)} }); })`);
  console.log("imported back, options set:", back);
  ws.close();
  proc.kill();
  process.exit(0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
