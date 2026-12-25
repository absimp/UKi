// Headless check of the asset editor's "Tags and other items": tags, needs, a reaction with other art and a hidden part,
// a borrowed colour, a place put with the mouse and an accessory on it.
//   node relation_drive.js <browser.exe> <UKi Asset Editor.html> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).split(path.sep).join("/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9351", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1700,950", "--force-device-scale-factor=1", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9351/json")).json()).find((t) => t.type === "page");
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
  await js("(async () => { addons.push(newPackObj('me.rel')); await restack(); })()");
  await js("newItem(addons[0], 'Skirt')"); await idle();
  // its art: one square, so the pictures below can be told apart by colour
  const draw = async (hex) => { await js(`(async () => { const s = slots[slotIdx], b = (window.boxes ||= {}), g = (b[s.path] ||= (({ x, y, width, height }) => ({ x, y, width, height }))((guide || edit.art).getBBox())); await loadEdit('<svg xmlns="http://www.w3.org/2000/svg" viewBox="' + [g.x, g.y, g.width, g.height].join(" ") + '"><path id="fill1u" fill="#${hex}" d="M' + g.x + ' ' + g.y + 'h' + g.width + 'v' + g.height + 'h-' + g.width + 'z"/></svg>', s.path, edit.frame); pieces().forEach((p) => p.id = "art"); edit.dirty = true; await commitNow(); await showDetails(); })()`); await idle(); };
  const count = (hex, view) => js(`(async () => { const r = await call({ type: "render", character: ${view || "ch"}, options: renderOptions() }), c = [0, 2, 4].map((i) => parseInt("${hex}".slice(i, i + 2), 16)); let n = 0; for (let i = 0; i < r.rgba.length; i += 4) if (c.every((v, k) => Math.abs(r.rgba[i + k] - v) < 3)) n++; return n; })()`);
  const type = async (sel, v) => { await js(`(() => { document.getElementById("relations").open = true; const f = document.querySelector(${JSON.stringify(sel)}); f.value = ${JSON.stringify(v)}; f.dispatchEvent(new Event("change")); })()`); await sleep(300); await idle(); };
  const press = async (scope, text) => { const ok = await js(`(() => { document.getElementById("relations").open = true; const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find((b) => b.textContent === ${JSON.stringify(text)}); if (b) b.click(); return !!b; })()`); if (!ok) check(false, `button "${text}" in ${scope}`); await sleep(300); await idle(); };
  const entry = async () => JSON.parse(await js("JSON.stringify(sel.entry)"));
  await js("ch.worn = Object.assign(ch.worn || {}, { Jacket: false }); ch.copies = []; render()"); await idle();
  await draw("12ab34");
  const plain = await count("12ab34");
  check(plain > 300, "the new skirt is drawn: " + plain + " px");
  // tags: those of the item it is shaped on, then its own
  check((await js("(relNow.tags || []).join()")).includes("skirt"), "starts with the tags of its source: " + await js("(relNow.tags || []).join()"));
  check(await js("[...document.querySelectorAll('#knownTags option')].some((o) => o.value === 'long-sleeves')"), "the game's tags are offered");
  await type("#relTags input", "me-skirt, short");
  check((await entry()).tags.includes("skirt") && (await entry()).tags.includes("me-skirt") && (await entry()).tags.includes("short"), "tags added: " + (await entry()).tags.join());
  await js("[...document.querySelectorAll('#relTags .tag')].find((t) => t.firstChild.textContent === 'short').querySelector('button').click()"); await sleep(300); await idle();
  check(!(await entry()).tags.includes("short"), "a tag removed");
  // needs: gone from the character, still there to edit
  await type("#relNeeds input", "belt");
  check(await count("12ab34") === 0, "an unmet need: not on the character");
  check(await count("12ab34", "vch()") > 300, "but shown to edit it");
  await js("ch.copies = [{ family: 'Belt', option: 0, attach: families.Belt.default_attach, depth: families.Belt.default_depth, sides: 0, turn: false, colors: [null, null, null], sliders: {} }]; render()"); await idle();
  check(await count("12ab34") > 200, "with a belt it is worn");
  await js("document.querySelector('#relNeeds .tag button').click()"); await sleep(300); await idle();
  check(!("needs" in await entry()), "the need removed");
  await js("ch.copies = []; render()"); await idle();
  // a reaction: other art, then a hidden part
  await press("#relations", "Add a reaction");
  await type(".relWhen input", "jacket");
  await press(".relWhen", "Draw…");
  check(await js("sel.reaction === 0 && sel.option !== sel.main"), "the reaction's art is in the tools");
  await draw("0000dd");
  await shot("rel_reaction");
  check(await count("0000dd", "vch()") > 300, "its art is drawn while it is edited");
  check(await js("(() => { const f = fromView(vch()); return !f.draw_anyway && (f.options || {})[sel.tab] === sel.main; })()"), "the character keeps the item's own number");
  await js("document.getElementById('usualArt').click()"); await sleep(300); await idle();
  check(await js("sel.reaction === null && sel.option === sel.main"), "back to the usual art");
  check(await count("12ab34") > 300 && await count("0000dd") === 0, "no jacket: the usual art");
  await js("ch.worn.Jacket = true; render()"); await idle();
  check(await count("0000dd") > 100 && await count("12ab34") === 0, "a jacket: the other art, " + await count("0000dd") + " px");
  const files = Object.values((await entry()).when[0].slots).flatMap((f) => Object.values(f));
  check(files.length === 1 && files[0] !== Object.values(Object.values((await entry()).slots)[0])[0], "in a file of its own: " + files.join());
  // the lists leave its number out
  check(await js("(() => { const t = tabs[sel.tab]; openPicker(t, document.body, () => 0); const n = document.querySelectorAll('.picker .cell').length; closePicker(); return t.alternates.length === 1 && n === t.count - 1; })()"), "the picker leaves the other art's number out");
  await js("document.getElementById('relations').open = true; (() => { const s = [...document.querySelectorAll('.relWhen select')][0]; s.value = slots[slotIdx].path; s.onchange(); })()"); await sleep(300); await idle();
  check(await count("0000dd") === 0, "the part hidden under a jacket");
  await js("[...document.querySelectorAll('.relWhen .tag button')][0].click()"); await sleep(300); await idle();
  check(await count("0000dd") > 100, "and shown again");
  // a copy keeps the drawings
  await js("duplicate(addons[0], sel.tab, packItems(addons[0], sel.tab)[0])"); await idle();
  check(await count("0000dd") > 100, "a duplicate has the other art too");
  await js("selectItem(addons[0], sel.tab, packItems(addons[0], sel.tab)[0])"); await idle();
  await press(".relWhen", "Remove");
  check(!("slots" in (await entry()).when[0]) && await count("0000dd") === 0, "the other art removed");
  await js("ch.worn.Jacket = false; render()"); await idle();
  // a place, put with the mouse, and an accessory on it
  await press("#relations", "Add a place");
  check(await js("placing") === "place", "waiting for the click");
  const at = await js("(() => { const r = edit.art.getBoundingClientRect(); return [r.x + r.width * 0.25, r.y + r.height * 0.5]; })()");
  await mouse("mousePressed", at[0], at[1]); await mouse("mouseReleased", at[0], at[1]); await sleep(300); await idle();
  const pt = (await entry()).points.place;
  check(!(await js("placing")) && (pt.x !== 0 || pt.y !== 0), "place put: " + JSON.stringify(pt));
  const mark = await js("(() => { const c = document.querySelector('#ov .place circle'); if (!c) return null; const r = c.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()");
  check(mark && Math.hypot(mark[0] - at[0], mark[1] - at[1]) < 2, "its mark is where the click was: " + JSON.stringify([at, mark]));
  await shot("rel_place");
  const before = await js("(async () => { const r = await call({ type: 'render', character: ch, options: renderOptions() }); window.b4 = r.rgba; return true; })()");
  await js("ch.copies = []; newItem(addons[0], 'Ribbon')"); await idle();
  await draw("dd00dd");
  await type("#relAttach input", "place");
  check((await entry()).attach === "place", "the ribbon sits on the place");
  const where = await js(`(async () => { const r = await call({ type: "render", character: ch, options: renderOptions() }); let n = 0, x = 0, y = 0; for (let i = 0; i < r.rgba.length; i += 4) if (r.rgba[i] > 200 && r.rgba[i + 1] < 10 && r.rgba[i + 2] > 200) { n++; x += (i / 4) % r.width; y += Math.floor(i / 4 / r.width); } return [n, x / n, y / n]; })()`);
  check(before && where[0] > 20, "and is drawn there: " + JSON.stringify(where));
  await js("ch.worn.Skirt = false; render()"); await idle();
  check(await count("dd00dd") === 0, "without the skirt there is no place: not drawn");
  await js("ch.worn.Skirt = true; render()"); await idle();
  // a borrowed colour, on the skirt
  await js("selectItem(addons[0], 'Skirt', packItems(addons[0], 'Skirt')[0])"); await idle();
  await press("#relations", "Borrow a colour");
  await type(".relBorrow input", "jacket");
  check(JSON.stringify((await entry()).borrows) === '[{"slot":0,"from":"jacket","color":0}]', "borrows: " + JSON.stringify((await entry()).borrows));
  await shot("rel_all");
  // two ribbons worn: the item goes on the one chosen, the other keeps what it wore
  await js("(() => { const f = families.Ribbon, x = f.sliders.find((s) => /X$/.test(s.name) && !/Fine|Scale/.test(s.name)).name, cp = (option, v) => { const sl = {}; f.sliders.forEach((s) => sl[s.name] = s.default); sl[x] = v; return { family: 'Ribbon', option, attach: f.default_attach, depth: 3, sides: 1, turn: false, colors: [null, null, null], sliders: sl }; }; ch.copies = [cp(3, 400), cp(5, 800)]; })(); newItem(addons[0], 'Ribbon')"); await idle();
  const worn2 = () => js("JSON.stringify([sel.copy, sel.option === ch.copies[0].option, sel.option === ch.copies[1].option, ch.copies[0].option, ch.copies[1].option])");
  const mid = () => js("(() => { const r = (guide || edit.art).getBoundingClientRect(); return r.x + r.width / 2; })()");
  const w1 = JSON.parse(await worn2()), x1 = await mid();
  check(w1[0] === 0 && w1[1] && !w1[2] && w1[4] === 5, "worn as the first ribbon: " + JSON.stringify(w1));
  await js("(() => { const p = document.getElementById('whichCopy'); p.value = 1; p.dispatchEvent(new Event('change')); })()"); await sleep(400); await idle();
  const w2 = JSON.parse(await worn2()), x2 = await mid();
  check(w2[0] === 1 && !w2[1] && w2[2] && w2[3] === 3, "then as the second, the first has its own back: " + JSON.stringify(w2));
  check(Math.abs(x2 - x1) > 30, "and is edited where the second one sits: " + JSON.stringify([x1, x2]));
  check(await js("!JSON.stringify(ch).includes('\"edit\"')"), "the view's mark is not on the character");
  await shot("rel_two");
  await js("ch.copies = []; ch.worn.Jacket = true; newItem(addons[0], 'Belt')"); await idle();
  check(await js("strip.includes('Jacket')"), "a belt: the jacket over it is taken off: " + await js("strip.join()"));
  // saved and opened again: the same
  check(await js("(async () => { const a = await asset({ op: 'pack', ...bundle(addons[0]) }), b = await asset({ op: 'unpack', packed: a.packed }); return JSON.stringify(JSON.parse(b.files['items.json'])) === JSON.stringify(addons[0].items); })()"), "saved and read back the same");
  check(!/Problems/.test(await js("$('status').textContent")), "no problems reported: " + await js("$('status').textContent"));
  ws.close(); proc.kill();
  console.log(failed ? "FAILED" : "all ok");
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
