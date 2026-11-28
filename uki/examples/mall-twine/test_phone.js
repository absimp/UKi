// Mall Day (Twine) on an emulated phone, in headless Edge/Chrome: no uki_pack.js beside the page, so the page asks
// for the pack; the test picks it, plays a little, then reloads to check the pack was kept in the browser.
//   node test_phone.js <browser.exe> <folder with mall.html> <kkl.ukpack> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, folder, packFile, outdir] = process.argv.slice(2);
const page = "file:///" + path.resolve(folder, "mall.html").replace(/\\/g, "/").replace(/ /g, "%20");
const prof = path.resolve(outdir, "profile");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9334", "--user-data-dir=" + prof,
  "--allow-file-access-from-files", "about:blank"], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const tabs = await (await fetch("http://127.0.0.1:9334/json")).json();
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
    if (d.method === "Runtime.exceptionThrown") console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 600)); });
  await send("Runtime.enable", {});
  await send("DOM.enable", {});
  await send("Page.enable", {});
  // a mid-range Android phone
  await send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
  await send("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Linux; Android 14; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36" });
  await send("Emulation.setTouchEmulationEnabled", { enabled: true });
  const ready = async (label) => {
    const t0 = Date.now();
    for (let i = 0; i < 240; i++) { if (await js("!!(window.SugarCube && SugarCube.setup.mall)")) break; await sleep(250); }
    console.log(label, "ready after ms", Date.now() - t0);
  };
  await send("Page.navigate", { url: page });
  // the picker
  for (let i = 0; i < 80; i++) { if (await js("!!document.querySelector('#pack-pick input')")) break; await sleep(250); }
  await shot("p0_picker");
  const doc = await send("DOM.getDocument", {});
  const q = await send("DOM.querySelector", { nodeId: doc.result.root.nodeId, selector: "#pack-pick input" });
  await send("DOM.setFileInputFiles", { nodeId: q.result.nodeId, files: [path.resolve(packFile)] });
  await js("$('#pack-pick input').trigger('change')");
  await ready("picked:");
  await sleep(1500);
  await shot("p1_home");
  const click = async (sel) => { await js(`$(${JSON.stringify(sel)}).first().click()`); await sleep(600); };
  await click("a.link-internal:contains('Head to the mall')");
  await click("a.link-internal:contains('Stitch')");
  await sleep(4000);
  await shot("p2_boutique");
  console.log("one worker on the phone:", await js("SugarCube.setup.ui === SugarCube.setup.anim"));
  // reload: the pack comes from the browser this time, no picker
  await send("Page.reload", {});
  await sleep(1500);
  console.log("picker after reload:", await js("!!document.querySelector('#pack-pick')"));
  await ready("reloaded:");
  ws.close();
  proc.kill();
})();
