// Smoke test of the one-file editor in headless Edge/Chrome: waits for the engine, opens a few pages, changes an
// item, imports and exports a code, adds custom items (an items folder, optional), and saves screenshots.
//   node test_drive.js <browser.exe> <editor.html> <outdir> [items folder]
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir, itemsDir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=9334", "--user-data-dir=" + path.resolve(outdir, "profile"),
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
  // the graphics card drawer, then layers on with an item see-through
  console.log("graphics card:", await js("gl"));
  await js("(() => { const c = document.getElementById('layersOn'); c.checked = true; c.onchange(); })()");
  await sleep(3000);
  console.log("layers:", await js("document.getElementById('status').textContent"));
  await js("(() => { alphaOf['Jacket'] = 40; composite(); })()");
  await sleep(1000);
  await shot("0_layers_seethrough");
  await js("(() => { const c = document.getElementById('layersOn'); c.checked = false; c.onchange(); })()");
  await sleep(2000);
  // the Hair page, then a different hairstyle
  await js("[...document.querySelectorAll('#header button')].find(b => b.textContent === 'Shirts & vests').click()");
  await js("(() => { const n = document.querySelector('#page input[type=number]'); n.value = 3; n.oninput(); })()");
  await sleep(2500);
  await shot("1_hair");
  await js("[...document.querySelectorAll('#header button')].find(b => b.textContent === 'Ribbons').click()");
  await sleep(500);
  await shot("2_ribbons");
  // paint (2026-12-18): a long glove's shape painted dark on the skin, under the clothes; the picture changes and the
  // character keeps it through the engine (export reads it back)
  const px = () => js("(() => { const c = document.getElementById(gl ? 'gpu' : 'preview'); const x = document.createElement('canvas'); x.width = c.width; x.height = c.height; x.getContext('2d').drawImage(c, 0, 0); const d = x.getContext('2d').getImageData(0, 0, x.width, x.height).data; let h = 0; for (let i = 0; i < d.length; i += 4) h = (h * 31 + d[i] + d[i + 1] * 7 + d[i + 2] * 13) % 1000000007; return h; })()");
  await js("(() => { showPage(info.menu.find((p) => p.rows.flat().includes(info.skin_tab))); })()"); await sleep(1500);
  const p0 = await px();
  await js("[...document.querySelectorAll('#page button')].find((b) => b.textContent === 'Add paint').click()"); await sleep(1500);
  await js("(() => { ch.paint[0].option = 3; ch.paint[0].tab = 'RightGlove'; ch.worn.Jacket = false; render(); })()"); await sleep(2500);
  const p1 = await px();
  await js("(() => { delete ch.paint; render(); })()"); await sleep(2500);
  const p2 = await px();
  console.log((p1 !== p0 && p1 !== p2 ? "ok   " : "FAIL ") + "paint changes the picture: " + [p0, p1, p2].join(" "));
  await js("(() => { ch.paint = [{ tab: 'RightGlove', option: 3, color: '301010', amount: 100 }]; render(); })()"); await sleep(2000);
  await shot("1b_paint");
  await js("(() => { delete ch.paint; ch.worn.Jacket = true; render(); })()"); await sleep(1500);
  const code = await js("new Promise(r => { const id = ++renderId; waiters[id] = m => r(m.code || m.error); worker.postMessage({ type: 'export', id, character: ch }); })");
  console.log("exported code:", String(code).slice(0, 80));
  const back = await js(`new Promise(r => { const id = ++renderId; waiters[id] = m => r(m.error || Object.keys(m.character.options || {}).length); worker.postMessage({ type: 'import', id, code: ${JSON.stringify(code)} }); })`);
  console.log("imported back, options set:", back);
  // (the add-on pack opened)
  { const B = require("./addon_bundle.js")(); await js(`(async () => { addPack(${JSON.stringify(B)}); await stackPacks(); })()`); }
  // a saved character's custom items: by name in the file, by number in the controls
  const named = JSON.parse(await js(`(() => { const it = info.items.find((x) => x.id === "uki.addons:godette_shorts"); if (!it) return JSON.stringify(["no item"]);
    const c = { options: { Pants: it.id, Hair: 3, Shirt: "gone.pack:x" } }, missing = byNumber(c), back = byName(c), keep = ch;
    ch = c; showPage(Object.keys(tabs).length ? menu().find((p) => p.rows.flat().includes("Pants")) || page : page);
    const boxes = [...document.querySelectorAll("input[type=number]")], shown = boxes.some((b) => b.value === String(it.option + 1)); ch = keep; showPage(page); render();
    return JSON.stringify([c.options.Pants === it.option, back.options.Pants === it.id, back.options.Hair === 3, missing.join() === "gone.pack:x" && !("Shirt" in c.options), shown]); })()`));
  console.log((named.every((x) => x === true) ? "ok   " : "FAIL ") + "custom items open by name, show their number, save by name: " + named.join(" "));
  // the same for accessories, tan lines and paint; an accessory of a pack that is not open waits, at its place
  const lists = JSON.parse(await js(`(() => { const it = info.items.find((x) => x.id === "uki.addons:snake_front"), gl = info.items.find((x) => x.id === "uki.addons:fingerless_r"); if (!it || !gl) return JSON.stringify(["no item"]);
    const c = { copies: [{ family: "Ribbon", option: "gone.pack:bow" }, { family: "Ribbon", option: it.id }, { family: "Belt", option: 2 }], paint: [{ tab: "RightGlove", option: gl.id, color: "301010" }], tan_lines: [{ tab: "Bra", option: 14 }] };
    waiting = {}; waitingIn = {}; const missing = byNumber(c), back = byName(c); waiting = {}; waitingIn = {};
    return JSON.stringify([missing.join() === "gone.pack:bow", c.copies.length === 2 && c.copies[0].option === it.option, c.paint[0].option === gl.option, back.copies.map((x) => x.option).join() === "gone.pack:bow,uki.addons:snake_front,2", back.paint[0].option === gl.id, back.tan_lines[0].option === 14]); })()`));
  console.log((lists.every((x) => x === true) ? "ok   " : "FAIL ") + "accessories, tan lines and paint open and save by name: " + lists.join(" "));
  if (itemsDir) {
    // what Load items… sends, from the folder on disk (the page's folder picker needs a person)
    const items = JSON.parse(fs.readFileSync(path.join(itemsDir, "items.json"), "utf8"));
    const files = {};
    for (const it of items.items) {
      const p = path.join(itemsDir, it.art);
      files[it.art] = /\.png$/i.test(it.art) ? "data:image/png;base64," + fs.readFileSync(p).toString("base64") : fs.readFileSync(p, "utf8");
    }
    const r = await js(`call({ type: "items", bundle: ${JSON.stringify({ items, files })} }).then((m) => {
      if (m.error) return m.error;
      info = m.info; info.tabs.forEach((t) => tabs[t.name] = t);
      for (const a of m.added) (itemLabels[a.tab] ||= {})[a.option] = a.label;
      const a = m.added[0]; (ch.options ||= {})[a.tab] = a.option; (ch.worn ||= {})[a.tab] = true; render();
      return JSON.stringify(m.added) + " count " + tabs[a.tab].count; })`);
    console.log("items:", r);
    await sleep(2500);
    await shot("3_items");
  }
  // how far a top opens: a design's own number of steps, none for one that does not open; what is open further than the
  // next design goes is set back
  const opens = JSON.parse(await js(`(() => {
    const keep = JSON.stringify(ch), out = [];
    const tops = (tab) => [...control(tab).querySelectorAll(".opens input[type=range]")].map((r) => +r.max);
    for (const [tab, o, chest] of [["Shirt", 0, 1], ["Shirt", 0, 2], ["Shirt", 3, 1], ["Sweater", 9, 1], ["Sweater", 0, 1], ["Undershirt", 21, 1]]) {
      (ch.options ||= {})[tab] = o; ch.options[tab + "Chest"] = chest; delete ch.options[tab + "Length"]; out.push(tops(tab));
    }
    ch.options.Shirt = 0; ch.options.ShirtChest = 1; (ch.settings ||= {}).Shirt = { bottom: 3, top: 3 };
    ch.options.Shirt = 17; keepOpen("Shirt"); out.push([ch.settings.Shirt.bottom, ch.settings.Shirt.top]);
    ch.options.Shirt = 3; keepOpen("Shirt"); out.push([ch.settings.Shirt.bottom, ch.settings.Shirt.top]);
    ch = JSON.parse(keep); render(); return JSON.stringify(out);
  })()`));
  const good = JSON.stringify(opens.map((x) => [...x].sort())) === JSON.stringify([[3, 3], [2, 3], [], [1, 1], [], [1, 3], [2, 3], [0, 0]]);
  console.log((good ? "ok   " : "FAIL ") + "opening steps per design: " + JSON.stringify(opens));
  ws.close();
  proc.kill();
  process.exit(good ? 0 : 1);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
