// Headless check of the lists of attach_ui.js: patterns on ticked places (both legs, one, shoes, a ribbon), order, saving,
// tile pictures, a tile of one's own; paint, tan lines and body part colours.
//   node pattern_drive.js <browser.exe> <editor.html> <outdir> <tile.svg>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir, tile] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=9338", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1400,900", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9338/json")).json()).find((t) => t.type === "page");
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
  for (let i = 0; i < 240; i++) { if (await js("document.getElementById('status').textContent.includes('items')")) break; await sleep(250); }
  { const B = require("./addon_bundle.js")(); await js(`(async () => { addPack(${JSON.stringify(B)}); await stackPacks(); })()`); }
  console.log("patterns in the pack:", await js("(info.patterns || []).length"));
  console.log("Patterns button:", await js("!![...document.querySelectorAll('#header button')].find(b => b.textContent === 'Patterns')"));
  await js("[...document.querySelectorAll('#header button')].find(b => b.textContent === 'Patterns').click()");
  let bad = 0; const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) bad = 1; };
  const until = async (e) => { for (let i = 0; i < 80; i++) { if (await js(e)) return true; await sleep(50); } return false; };
  // the page's own controls: a button by its text, a tick by its title (true: ticked, false: not, "some", null: not there)
  const press = (t) => js(`[...document.querySelectorAll('#page button')].find((b) => b.textContent.startsWith(${JSON.stringify(t)})).click()`);
  const find = (t) => `[...document.querySelectorAll('#page .tick input')].find((i) => i.title === ${JSON.stringify(t)})`;
  const state = (t) => js(`(() => { const i = ${find(t)}; return i ? (i.indeterminate ? "some" : i.checked) : null; })()`);
  const tick = async (t) => { await js(`${find(t)}.click()`); await until("!!document.querySelector('#page .ticks .tickline')"); };
  const ready = () => until("!!document.querySelector('#page .ticks .tickline')");
  const pix = () => js(`(async () => { const m = await call({ type: "render", character: ch, options: { scale: 1, canvas: { width: 300, height: 420, x: 150, y: 410 } } }); let h = 0; for (const x of m.rgba) h = (h * 31 + x) | 0; return h; })()`);
  const where = () => js("[...document.querySelectorAll('#page .setname .dim')].map((x) => x.textContent).join(' | ')");
  await js(`(() => { ch = { options: { Pants: 4, Shirt: 5, RightShoe: 4, LeftShoe: 4 }, worn: { Pants: true, Shirt: true, Skirt: false, Jacket: false, RightShoe: true, LeftShoe: true }, patterns: [],
    copies: [{ family: "Ribbon", option: 0, attach: families.Ribbon.default_attach, depth: families.Ribbon.default_depth, sides: 1, turn: false, colors: ["F0F0F0", null, null], sliders: {} }] }; setLinks(); showPage(PATTERN_PAGE); render(); })()`);
  const bare = await pix();
  await press("Add layer"); check(await until("ch.patterns.length > 0") && await ready(), "a layer added: on " + await where());
  check(await js("!/Skirt|Jacket/.test(document.querySelector('#page .ticks').textContent)"), "only what is worn is listed: " + await js("[...document.querySelectorAll('#page .ticks > .tickline .tickname')].map((x) => x.textContent).join(', ')"));
  await js("ch.patterns = []; showPage(PATTERN_PAGE); 0"); await press("Add layer"); await until("ch.patterns.length > 0"); await ready();
  // to the pants' legs and off the shirt: both at once, then one
  const both = "Pants (both legs): colour area 1", right = "Pants (right leg): colour area 1", left = "Pants (left leg): colour area 1";
  if (await state(both) === null) console.log("ticks:", await js("[...document.querySelectorAll('#page .tick input')].map((x) => x.title).slice(0, 16).join(' / ')"));
  check(await state(both) === false && await state(right) === false && await state(left) === false, "the legs: both, right and left");
  await js("for (const i of [...document.querySelectorAll('#page .tick input')].filter((i) => i.checked).map((i) => i.title)) [...document.querySelectorAll('#page .tick input')].find((x) => x.title === i && x.checked)?.click(); 0"); await ready();
  check(await js("ch.patterns.length === 0") && /not on anything/.test(await where()), "every place unticked: the row stays: " + await where());
  await tick(both); const two = await pix();
  check(await js("ch.patterns.map((p) => p.tab).sort().join() === 'PantsLeftLeg,PantsRightLeg' && document.querySelectorAll('#page .setrow').length === 1") && await state(both) === true && two !== bare, "both legs in one row: " + await where());
  await js("(() => { const r = [...document.querySelectorAll('#page .slider')].find((x) => x.textContent.startsWith('Scale')).querySelector('input'); r.value = 40; r.oninput(); })()");
  check(await js("ch.patterns.every((p) => p.scale === 0.4)"), "a slider moves both"); const small = await pix(); check(small !== two, "and the picture");
  await tick(left); const one = await pix(); check(await js("ch.patterns.length === 1 && ch.patterns[0].tab === 'PantsRightLeg'") && await state(both) === "some" && one !== small && one !== bare, "one leg only: " + await where());
  await tick(both); check(await pix() === small, "both again: the same picture");
  // one row on a belt, a ribbon, shoes: accessory copies hold their own
  await tick("Both shoes: colour area 1"); await tick("Ribbon 1: colour area 1");
  check(await js("ch.patterns.length === 4 && ch.copies[0].patterns.length === 1 && !('tab' in ch.copies[0].patterns[0]) && document.querySelectorAll('#page .setrow').length === 1"), "legs, shoes and a ribbon in one row: " + await where());
  // a second layer; order; undo; a saved file
  await press("Add layer"); await until("document.querySelectorAll('#page .setrow').length === 2"); await ready();
  check(await js("ch.patterns.length === 8 && ch.copies[0].patterns.length === 2 && document.querySelectorAll('#page .setbody').length === 1"), "a second row on the same places, only it is open");
  await js("(() => { const s = document.querySelector('#page .setbody select'); s.value = 'uki.addons:stripes'; s.onchange(); })()"); await ready(); const top = await pix();
  const names = () => js("[...document.querySelectorAll('#page .setname b')].map((x) => x.textContent.slice(2)).join()"), order = await names();
  await js("[...document.querySelectorAll('#page .setrow')][1].querySelector('[title^=Earlier]').click()"); await ready();
  check(await names() === order.split(",").reverse().join() && await pix() !== top && await js("ch.copies[0].patterns[0].pattern === 'uki.addons:stripes'"), "moved under the other one: " + await names());
  const kept = await js("(async () => { const w = await where(); const m = await call({ type: 'save', data: byName(ch), options: { format: 'json' } }), r = await call({ type: 'open', file: m.file }); setCharacter(r.opened.data); showPage(PATTERN_PAGE); return true; function where() {} })()");
  await ready(); check(kept && await js("document.querySelectorAll('#page .setrow').length === 2"), "saved and opened: still two rows: " + await where());
  // taken off: kept aside; a character from before (entries without groups)
  await js("ch.worn.Pants = false; showPage(PATTERN_PAGE); 0"); await until("/Not worn now/.test(document.querySelector('#page .ticks').textContent)");
  check(await js("/Not worn now/.test(document.querySelector('#page .ticks').textContent)"), "the pants taken off: listed as not worn"); await js("ch.worn.Pants = true; 0");
  await js(`ch.patterns = [{ tab: "Shirt", slot: 0, pattern: "uki.addons:dots", color: "202020" }, { tab: "Shirt", slot: 0, pattern: "uki.addons:dots", color: "202020" }]; delete ch.copies[0].patterns; showPage(PATTERN_PAGE); 0`); await ready();
  check(await js("document.querySelectorAll('#page .setrow').length === 2"), "layers from before: a row each");
  // the picture button: every tile, drawn on what is ticked
  await js("document.querySelector('#page .setbody .pickbtn').click()"); await until("!!document.querySelector('.picker .cell')"); await sleep(2500);
  const tiles = JSON.parse(await js("JSON.stringify([...document.querySelectorAll('.picker .cell')].map((c) => { const d = c.querySelector('canvas').getContext('2d').getImageData(0, 0, 192, 192).data; let h = 0, n = 0; for (let i = 0; i < d.length; i += 4) { if (d[i + 3] > 200) n++; h = (h * 31 + d[i] + d[i + 3]) | 0; } return [n, h]; }))"));
  check(tiles.length === await js("info.patterns.length") && tiles.every((t) => t[0] > 1000) && new Set(tiles.map((t) => t[1])).size === tiles.length, `${tiles.length} tile pictures, all different`);
  await js("[...document.querySelectorAll('.picker .cell')][3].click()"); check(await js("ch.patterns.some((p) => p.pattern === info.patterns[3].id)"), "a picture clicked: that tile");
  // a tile of one's own, as Import tile… sends it
  const svg = fs.readFileSync(tile);
  const r = await js(`call({ type: "pattern", pattern: { id: "my:test", file: "test.svg", data: new Uint8Array(${JSON.stringify([...svg])}), label: "test" } }).then((m) => { if (m.error) return m.error; info = m.info; showPage(PATTERN_PAGE); return "added"; })`);
  check(r === "added" && await js("[...document.querySelectorAll('#page .setbody select option')].some((o) => o.textContent === 'test')"), "a tile of one's own is in the list");
  // tan lines, paint, part colours: the same rows
  const list = async (kind, make) => { await js(`(() => { const b = document.getElementById('page'); b.replaceChildren(${make}()); })()`); };
  await js("ch.worn.RightGlove = ch.worn.LeftGlove = true; ch.options.RightGlove = ch.options.LeftGlove = 3; 0");
  await list("paint", "paintControl"); await press("Add paint");
  check(await js("JSON.stringify(ch.paint.map((p) => [p.tab, p.option])) === '[[\"RightGlove\",3],[\"LeftGlove\",3]]'"), "paint starts on both gloves, as worn: " + await where());
  await press("Left"); check(await js("ch.paint.length === 1 && ch.paint[0].tab === 'LeftGlove'"), "one glove only"); await press("Both");
  await press("Bra"); check(await js("ch.paint.length === 1 && ch.paint[0].tab === 'Bra'"), "another shape by its name");
  await press("Socks"); await js("(() => { const n = document.querySelector('#page .setbody input[type=number]'); n.value = 5; n.oninput(); n.onchange(); })()");
  check(await js("ch.paint.length === 2 && ch.paint.every((p) => p.option === 4 && /Sock$/.test(p.tab))"), "its number, both sides");
  await js("document.querySelector('#page .setrow [title=Remove]').click()"); check(await js("!ch.paint"), "removed: nothing left behind");
  await list("tan", "tanLinesControl"); const skin = await pix(); await press("Add tan line"); check(await js("ch.tan_lines.length === 1 && ch.tan_lines[0].amount === 50"), "a tan line: " + await where()); await js("document.querySelector('#page .setrow [title=Remove]').click()"); check(await pix() === skin, "and gone");
  await list("parts", "partColorsControl"); await press("Add body part colour"); await tick("Right hand and Left hand").catch(() => 0);
  check(await js("ch.part_colors.map((p) => p.part).join() === 'Head,RightHand,LeftHand' && document.querySelectorAll('#page .setrow').length === 1") && await pix() !== skin, "head and both hands in one colour: " + await where());
  await tick("Right hand"); check(await js("ch.part_colors.map((p) => p.part).join() === 'Head,LeftHand'"), "one hand only: " + await where());
  ws.close();
  proc.kill();
  console.log(bad ? "FAILED" : "all ok"); process.exit(bad);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
