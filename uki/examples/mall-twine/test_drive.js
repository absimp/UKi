// Drives mall.html in headless Edge/Chrome and saves screenshots (a smoke test of the example).
//   node test_drive.js <browser.exe> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, outdir] = process.argv.slice(2);
const page = "file:///" + path.resolve(__dirname, "mall.html").replace(/\\/g, "/").replace(/ /g, "%20");
const prof = path.resolve(outdir, "profile");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9333", "--user-data-dir=" + prof,
  "--allow-file-access-from-files", "--window-size=1280,800", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const tabs = await (await fetch("http://127.0.0.1:9333/json")).json();
      const t = tabs.find((t) => t.type === "page");
      if (t) ws = new WebSocket(t.webSocketDebuggerUrl);
    } catch (e) { await sleep(300); }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const pending = {};
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; } });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }); return r.result && (r.result.result ? r.result.result.value : r.result); };
  const shot = async (name) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, name + ".png"), Buffer.from(r.result.data, "base64")); console.log("shot", name); };
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data);
    if (d.method === "Runtime.exceptionThrown") console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 600));
    if (d.method === "Runtime.consoleAPICalled" && d.params.type !== "log") console.log("CONSOLE", d.params.type, JSON.stringify(d.params.args).slice(0, 400)); });
  await send("Runtime.enable", {});
  // wait for the engine and the first passage
  const t0 = Date.now();
  for (let i = 0; i < 160; i++) { if (await js("!!(window.SugarCube && SugarCube.setup.mall) && $('#girl-img').attr('src')")) break; await sleep(250); }
  console.log("ready after ms", Date.now() - t0);
  await sleep(800);
  await shot("0_home");
  const click = async (sel) => { await js(`$(${JSON.stringify(sel)}).first().click()`); await sleep(500); };
  await click("a.link-internal:contains('Head to the mall')");
  await click("a.link-internal:contains('Snip')");
  await sleep(2500);
  await click(".shop .photo:eq(5)"); await click(".shop .racks button:contains('Dye')"); await click(".shop .swatch:eq(5)");
  await sleep(1500);
  await shot("1_salon");
  await click("a.link-internal:contains('Back to the mall')");
  // a see-through blazer: the shirt and vest under it show
  await click("a.link-internal:contains('Stitch')");
  await click(".shop .swatch:eq(0)"); await js(`$(".shop input.alpha").first().val(64).trigger("change")`); await sleep(500);
  await click(".shop button.pick"); await js(`$(".shop .picker:visible input").eq(0).val(200).trigger("input")`);
  await sleep(1500);
  await shot("1b_boutique");
  await click("a.link-internal:contains('Back to the mall')");
  await click("a.link-internal:contains('Snap')");
  await sleep(1500);
  await click(".shop .moves button:contains('Wave')");
  await sleep(8000); // the loop plays once fully rendered
  const srcs = new Set();
  for (let k = 0; k < 12; k++) { srcs.add(await js("$('#girl-img').attr('src')")); await sleep(150); }
  console.log("distinct sidebar frames in 1.8 s after Wave:", srcs.size);
  await shot("2_booth");
  ws.close();
  proc.kill();
  process.exit(0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
