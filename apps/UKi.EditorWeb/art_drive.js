// Headless check of the asset editor's "Export all art" / "Import all art": exports items, reads the .zip back, imports
// it unchanged (nothing to do), with one drawing changed as Inkscape would leave it, and a frame split off, undoes it,
// and makes a new item from a base one.
//   node art_drive.js <browser.exe> <UKi Asset Editor.html> <outdir> <addon.ukpack> [case]
// Without a case all of them run, each in its own browser, POOL (4) at a time; <outdir>/<case>.log has each one's output.
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");
const [browser, html, outRoot, packFile, only] = process.argv.slice(2);
// (the longest first)
const CASES = ["PantsRightLeg", "Shirt", "RightSock", "files", "glove", "arm", "character"];
if (only && !CASES.includes(only)) { console.error("no case " + only + ": " + CASES.join(", ")); process.exit(2); }
const outdir = only ? path.join(outRoot, only) : outRoot;
fs.mkdirSync(outdir, { recursive: true });
if (!only) {
  const queue = [...CASES]; let bad = 0;
  const work = async () => { for (let c; (c = queue.shift());) await new Promise((done) => {
    const t = Date.now(), p = spawn(process.execPath, [__filename, browser, html, outRoot, packFile, c]); let text = "";
    p.stdout.on("data", (d) => text += d); p.stderr.on("data", (d) => text += d);
    p.on("close", (code) => { fs.writeFileSync(path.join(outRoot, c + ".log"), text); if (code) bad++; console.log(`== ${c}: ${code ? "FAILED (" + code + ")" : "ok"}, ${Math.round((Date.now() - t) / 1000)} s\n${text}`); done(); });
  }); };
  Promise.all(Array.from({ length: +process.env.POOL || 4 }, work)).then(() => { console.log(bad ? bad + " cases FAILED" : "all ok"); process.exit(bad ? 1 : 0); });
} else {
const port = 9370 + CASES.indexOf(only);
const page = "file:///" + path.resolve(html).split(path.sep).join("/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "profile"), "--window-size=1700,950", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };
(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) { try { const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); if (t) ws = new WebSocket(t.webSocketDebuggerUrl); } catch (e) { await sleep(300); } }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0; const pending = {};
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; } if (d.method === "Runtime.exceptionThrown") { failed = true; console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 700)); } });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) { failed = true; console.log("JSERR", e.slice(0, 120), JSON.stringify(r.result.exceptionDetails).slice(0, 500)); } return r.result.result && r.result.result.value; };
  const idle = async () => { for (let i = 0; i < 200; i++) { if (await js("!busy && !working && !(edit && edit.dirty)")) break; await sleep(100); } await sleep(300); };
  const shot = async (n) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); };
  await send("Runtime.enable", {});
  for (let i = 0; i < 240; i++) { if (await js("typeof info !== 'undefined' && !!info && document.getElementById('tree').children.length > 0")) break; await sleep(250); }
  await idle();
  // the add-on pack, as Open pack does
  await js(`(async () => { const a = await asset({ op: "unpack", packed: "${fs.readFileSync(packFile).toString("base64")}" }); const items = JSON.parse(a.files["items.json"]), files = { ...a.files }; delete files["items.json"]; await openPack(a.pack, items, files); })()`);
  const pick = (tab, label) => js(`(async () => { const it = packItems(addons[0], '${tab}').find((x) => x.label.includes('${label}')); await selectItem(addons[0], '${tab}', it); return sel.ref; })()`);
  // every drawing of an item as the engine reads it, to compare before / after
  const state = () => js("(async () => JSON.stringify((await itemDrawings()).map((d) => [d.key, d.frames, d.svg])))()");
  if (only === "Shirt") {
  // the part list: chest decorations off by default, the drawn parts on
  await pick("Shirt", "Godette shirt"); await idle();
  const ticks = await js(`(async () => { const p = chooseParts(); while (!$("dlg").open) await new Promise((r) => setTimeout(r, 50)); const l = [...$("dlgBody").querySelectorAll("label")].map((x) => [x.textContent, x.querySelector("input").checked]); $("dlgOk").onclick(); const got = await p; return JSON.stringify([l, got.length]); })()`);
  console.log("parts:", ticks);
  }
  const jobs = [["Shirt", "Godette shirt"], ["RightSock", "thigh-high"], ["PantsRightLeg", "leg, right"]];
  for (const [tab, name] of jobs.filter((j) => j[0] === only)) {
    await pick(tab, name); await idle();
    const n = await js("(async () => { window.out = await exportItemArt(slots); window.back = await readZip(await out.blob.arrayBuffer()); return JSON.stringify([Object.keys(out.files).length, Object.keys(back).length, Object.keys(out.files).every((k) => new TextDecoder().decode(back[k]) === out.files[k])]); })()");
    const [a, b, same] = JSON.parse(n);
    check(a === b && same && a > (tab === "PantsRightLeg" ? 8 : 2), `${name}: exported ${a - 2} drawings, the .zip reads back the same`);
    fs.writeFileSync(path.join(outdir, tab + ".zip"), Buffer.from(await js("(async () => { const b = new Uint8Array(await out.blob.arrayBuffer()); let s = ''; for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode.apply(null, b.subarray(i, i + 32768)); return btoa(s); })()"), "base64"));
    const r0 = JSON.parse(await js("(async () => JSON.stringify(await applyArtFiles(back)))()"));
    check(r0.used === 0 && r0.same === a - 2 && !r0.bad.length, `${name}: unchanged files import nothing`);
    // all of them taken as changed: the item must draw the same as before
    const before = await state();
    const pix = () => js("(async () => { const m = await call({ type: 'asset', request: { op: 'isolate', character: vch(), tab: sel.tab, options: { scale: 1, padding: 0, canvas: { width: 600, height: 760, x: 300, y: 700 } } } }); return m.answer.whole; })()");
    const p0 = Buffer.from(await pix(), "base64");
    const r1 = JSON.parse(await js("(async () => { const f = { ...back }; const k = Object.keys(f).find((n) => n.endsWith('art.json')); const m = JSON.parse(new TextDecoder().decode(f[k])); for (const x of Object.values(m.files)) x.crc = 0; f[k] = new TextEncoder().encode(JSON.stringify(m)); return JSON.stringify(await applyArtFiles(f)); })()")); await idle();
    const p1 = Buffer.from(await pix(), "base64"); let off = 0;
    for (let i = 0; i < p0.length; i += 4) if ([0, 1, 2, 3].some((c) => Math.abs(p0[i + c] - p1[i + c]) > 24)) off++;
    check(r1.used === a - 2 && !r1.bad.length && off < 30, `${name}: every file imported draws the same picture (${off} pixels off) ${r1.bad.join("; ")}`);
    const names = (t) => JSON.stringify(JSON.parse(t).flatMap(([k, f, v]) => f.map((n) => k + n + " " + [...v.matchAll(/^<g id="([^"]*)"/gm)].map((m) => m[1].replace(/(#\d+|sen|color\d_\d+|kage\d_\d+)_\d+$/, "$1")).filter((x, i, a) => a.indexOf(x) === i).join())).sort());
    const na = names(before), nb = names(await state());
    if (na !== nb) { const x = JSON.parse(na), y = JSON.parse(nb); const i = x.findIndex((v, j) => v !== y[j]); console.log("  ", x[i], "\n  ", y[i]); }
    if (off >= 30) {   // which part
      const box = [1e9, 1e9, 0, 0]; for (let i = 0; i < p0.length; i += 4) if ([0, 1, 2, 3].some((c) => Math.abs(p0[i + c] - p1[i + c]) > 24)) { const x = i / 4 % 600, y = Math.floor(i / 4 / 600); box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y); }
      console.log("   off in", box.join());
      for (const part of JSON.parse(await js("JSON.stringify(slots.map((s) => s.path))"))) {
        await js("undoImport()"); await idle();
        await js(`(async () => { const f = {}, k = Object.keys(back).find((n) => n.endsWith('art.json')), m = JSON.parse(new TextDecoder().decode(back[k])), root = k.slice(0, -8); f[k] = back[k]; for (const [n, x] of Object.entries(m.files)) if (x.part.split("@")[0] === ${JSON.stringify(part)}) { f[root + n] = back[root + n]; x.crc = 0; } f[k] = new TextEncoder().encode(JSON.stringify(m)); await applyArtFiles(f); })()`); await idle();
        const p2 = Buffer.from(await pix(), "base64"); let o2 = 0; for (let i = 0; i < p0.length; i += 4) if ([0, 1, 2, 3].some((c) => Math.abs(p0[i + c] - p2[i + c]) > 24)) o2++;
        if (o2) console.log("  ", part, o2);
      }
    }
    check(na === nb, `${name}: the pieces keep their names`);
    await js("undoImport()"); await idle();
    check(await state() === before, `${name}: undo puts the art back`);
  }
  await js("window.choose = async () => 0; choose = window.choose");
  if (only === "files") {
  // one drawing changed the way Inkscape saves it (page resized, its own attributes, a labelled piece), one frame split off
  await pick("Shirt", "Godette shirt"); await idle();
  const r2 = JSON.parse(await js(`(async () => {
    window.out = await exportItemArt(slots.filter((s) => /main/.test(s.label))); const enc = new TextEncoder(), dec = new TextDecoder(), f = {};
    for (const [k, v] of Object.entries(out.files)) f[k] = enc.encode(v);
    const name = Object.keys(f).find((k) => /right/i.test(k) && /frame/.test(k)), text = dec.decode(f[name]);
    f[name] = enc.encode(text.replace(/width="[^"]*" height="[^"]*" viewBox="[^"]*"/, 'width="210mm" height="297mm" viewBox="0 0 210 297"').replace("</svg>", '<g xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" inkscape:label="fill2-star" id="g99"><path d="M-30 10L-20 10L-25 20Z" fill="#00ff00"/></g></svg>'));
    const m = JSON.parse(dec.decode(f[Object.keys(f).find((k) => k.endsWith("art.json"))]));
    const rel = name.split("/").slice(1).join("/"), one = m.files[rel].frames[0], other = Object.entries(m.files).find(([k, v]) => v.part === m.files[rel].part && k !== rel)[1].frames[0];
    f[name.replace(/[^/]*$/, "frame " + other + ".svg")] = enc.encode(text.replace(/data-uki-[a-z]+="[^"]*"/g, ""));
    const r = await applyArtFiles(f); const s = m.files[rel].part;
    r.star = (await asset({ op: "frame_svg", tab: sel.tab, option: sel.option, slot: s, frame: one })).svg.includes("star") || (await asset({ op: "frame_svg", tab: sel.tab, option: sel.option, slot: s, frame: one })).svg.includes("color1_");
    r.place = /M-30 10L-20 10L-25 20/.test((await asset({ op: "frame_svg", tab: sel.tab, option: sel.option, slot: s, frame: one })).svg);
    r.files = [rel, one, other]; const doc = new DOMParser().parseFromString((await asset({ op: "frame_svg", tab: sel.tab, option: sel.option, slot: s, frame: one })).svg, "image/svg+xml"); r.piece = [...doc.querySelectorAll("[id^=color1_]")].map((n) => n.id + " " + (n.querySelector("path") || n).getAttribute("d").slice(0, 60)); r.sent = artFileSvg(dec.decode(f[name])).slice(-420); r.map = editTarget(false).e.slots[s]; return JSON.stringify(r); })()`)); await idle();
  if (!r2.place) { fs.writeFileSync(path.join(outdir, "star.svg"), await js(`editTarget(false).pack.files[${JSON.stringify(r2.map[1])}]`)); console.log("report:", await js("(async () => { const m = await call({ type: 'stack', packs: addons.map(bundle) }); return JSON.stringify([m.error, m.report.errors, m.report.skipped, sel.option, named[sel.ref]]); })()")); }
  check(r2.used >= 1 && !r2.bad.length && r2.star && r2.place, "a file saved by Inkscape: its new piece is in the item, in place, page size ignored: " + JSON.stringify(r2));
  await shot("imported");
  await js("undoImport()"); await idle();
  // a base item: a new item in the user's pack
  const base = JSON.parse(await js(`(async () => { const n = addons[0].items.add.length; await selectItem("base", "Shirt", packItems("base", "Shirt")[2]); const o = await exportItemArt(slots.filter((s) => /main/.test(s.label))); const enc = new TextEncoder(), f = {}; for (const [k, v] of Object.entries(o.files)) f[k] = enc.encode(v); const k = Object.keys(f).find((k) => k.endsWith(".svg")); f[k] = enc.encode(o.files[k].replace("</svg>", '<path id="fill1-new" d="M0 0L5 0L5 5Z" fill="#fff"/></svg>')); const r = await applyArtFiles(f); return JSON.stringify([addons[0].items.add.length - n, sel.ref, r]); })()`)); await idle();
  check(base[0] === 1 && base[2].used === 1, "a base item's edited art makes a new item: " + JSON.stringify(base));
  // (window.out holds a shirt's files)
  const wrong = await js(`(async () => { await selectItem("base", "Pants", packItems("base", "Pants")[4]); const enc = new TextEncoder(), f = {}; for (const [k, v] of Object.entries(out.files)) f[k] = enc.encode(v); const r = await applyArtFiles(f); return r === null && document.getElementById("status").textContent; })()`);
  check(!!wrong, "files of another kind of item are refused: " + wrong);
  }
  if (only === "glove") {
  // a glove's hand: a part drawn per hand shape. Shape 3's drawing changed (skin fingers), the item made from a base glove
  const glove = JSON.parse(await js(`(async () => {
    const dec = new TextDecoder(), enc = new TextEncoder(); (ch.options ||= {}).RightHandShape = 2;
    await selectItem("base", "RightGlove", packItems("base", "RightGlove")[7]);
    const hand = slots.find((s) => s.skin); if (!hand) return JSON.stringify({ none: slots });
    const o = await exportItemArt(slots), f = {}; for (const [k, v] of Object.entries(o.files)) f[k] = enc.encode(v);
    const k = Object.keys(f).find((k) => /Hand/.test(k) && / 3[,. -]|frame 3.svg/.test(k)) || Object.keys(f).find((k) => /Hand/.test(k));
    f[k] = enc.encode(o.files[k].replace('id="fill1', 'id="skin').replace('id="shade1', 'id="skin-shade'));
    const r = await applyArtFiles(f); await idle_();
    const svg = async (fr) => (await asset({ op: "frame_svg", tab: "RightGlove", option: sel.option, slot: hand.path, frame: fr, character: vch() })).svg;
    const col = (t, n) => (new RegExp('id="' + n + '[^]*?fill="(#[0-9a-f]+)"').exec(t) || [])[1];
    ch.colors = { ...(ch.colors || {}), Skin: ["8A5A3C", null, null], RightGlove: ["D03030", null, null] };
    const s3 = await svg(3), s2 = await svg(2);
    return JSON.stringify({ frames: hand.frames, files: Object.keys(o.files).length - 2, used: r.used, file: k, skin: col(s3, "skin"), other: col(s2, "color0"), entry: Object.keys(sel.entry.slots) }); })()`.replace("await idle_()", "0"))); await idle();
  check(glove.frames === 60 && glove.used === 1 && glove.skin === "#8a5a3c" && glove.other === "#d03030", "a glove's hand from files: skin fingers in shape 3, the glove's colour in the others: " + JSON.stringify(glove));
  // holding an item: the item picks the hand shape; its art and colours are that shape's, and exports are not disturbed
  const hold = JSON.parse(await js(`(async () => {
    const hand = slots.find((s) => s.skin), c = JSON.parse(JSON.stringify(vch())), q = (chr, fr) => asset({ op: "frame_svg", tab: "RightGlove", option: sel.option, slot: hand.path, frame: fr, character: chr });
    const plain = [(await q(c, 2)).svg, (await q(c, 43)).svg]; c.options.RightProp = 3; (c.worn ||= {}).RightProp = true;
    return JSON.stringify({ shown: (await asset({ op: "shown", character: c, paths: [hand.path] }))[0], same: (await q(c, 2)).svg === plain[0] && (await q(c, 43)).svg === plain[1], colour: /#d03030/.test(plain[1]) && !/#8a5a3c/.test(plain[1]),
      pose: (await asset({ op: "frame_poses", character: c, paths: [hand.path] }))[0]["2"].worn.RightProp, note: hand.note.slice(0, 40), readme: /Shapes 43/.test(Object.entries((await exportItemArt([hand])).files).find(([k]) => /READ ME/.test(k))[1]) }); })()`)); await idle();
  check([43, 44, 46, 47].includes(hold.shown) && hold.same && hold.colour && hold.pose === false && hold.readme, "an item in the hand: its own hand shape, in the glove's colours: " + JSON.stringify(hold));
  await js("(async () => { slotIdx = slots.findIndex((s) => s.skin); edit = null; await showDetails(); })()"); await idle(); await shot("glove");
  check(await js("[...document.querySelectorAll('#details select')].some((s) => [...s.options].some((o) => o.value === 'skin'))"), "the hand's pieces can be set to Skin");
  // "Over held item": the piece's name gets the word, a colour change keeps it, the saved item has it, off again takes it away
  const over = JSON.parse(await js(`(async () => {
    const box = () => document.querySelector("#pieceList .over input"), top = () => pieces().slice(-1)[0].id, flip = async () => { box().checked = !box().checked; box().onchange(); await commitNow(); }, out = [top()];
    await flip(); out.push(top()); const slot = edit.slot, fr = edit.frame;
    out.push((await asset({ op: "frame_svg", tab: "RightGlove", option: sel.option, slot, frame: fr })).svg.includes("front"));
    const s = document.querySelector("#pieceList .piece select"); s.value = "skin"; s.onchange(); await commitNow(); out.push(top());
    await flip(); out.push(top()); return JSON.stringify(out); })()`)); await idle();
  check(!/front/.test(over[0]) && /_front$/.test(over[1]) && over[2] && /^skin.*_front$/.test(over[3]) && /^skin/.test(over[4]) && !/front/.test(over[4]), "a hand piece set to go over a held item: " + JSON.stringify(over));
  await js("document.getElementById('piecesBox').scrollIntoView()"); await shot("over");
  const left = JSON.parse(await js(`(async () => { const had = new Set(addons[0].items.add.map((e) => e.id)); await copyToOtherSide(addons[0], "RightGlove", { entry: sel.entry, ref: sel.ref }); const l = addons[0].items.add.filter((e) => !had.has(e.id) && /LeftGlove/.test(e.based_on || "")); return JSON.stringify(l.map((e) => Object.keys(e.slots || {}))); })()`)); await idle();
  check(left.length === 1 && left[0].some((k) => k.includes("handm1_1/hand/arm0/hand")), "copied to the left glove, hand included: " + JSON.stringify(left));
  }
  if (only === "arm") {
  // an item on an arm: the arm in front in the view, nothing taken off for it, the character itself unchanged
  const arm = JSON.parse(await js(`(async () => { const was = ch; ch = { options: { Shirt: 0, ShirtRightSleeve: 26, Pants: 4 }, worn: { Shirt: true, Jacket: false, Sweater: false, Skirt: false, Pants: true } }; const before = JSON.stringify(ch.settings || null), out = {};
    await selectItem("base", "RightGlove", packItems("base", "RightGlove")[7]);
    out.glove = [strip, front.map((s) => s.slider), vch().settings.RightElbow.layer, JSON.stringify(ch.settings || null) === before];
    ch.worn.Jacket = true; await selectItem("base", "RightBracelet", packItems("base", "RightBracelet")[3]); out.bracelet = [strip, front.length];
    ch.worn.Jacket = false; ch.options.ShirtRightSleeve = 7; await selectItem("base", "RightArmband", packItems("base", "RightArmband")[3]); out.armband = [strip, front.length, bared];
    await selectItem("base", "Hat", packItems("base", "Hat")[3]); out.hat = front.length; ch = was; return JSON.stringify(out); })()`)); await idle();
  check(!arm.glove[0].length && arm.glove[1][0] === "RightElbow" && arm.glove[2] === 4 && arm.glove[3] && arm.bracelet[1] === 1 && !arm.bracelet[0].length && !arm.armband[0].includes("Shirt") && arm.hat === 0, "arm items show with the arm in front and the clothes on: " + JSON.stringify(arm));
  }
  if (only === "character") {
  // a saved character opened: her clothes, the edited item kept on, saved again by name, numbers follow the packs
  const png = fs.readFileSync(path.join(path.dirname(packFile), "Demo characters", "Godette.png")), tag = png.indexOf("iTXtUKi\0");
  const godette = png.toString("utf8", tag + 12, tag + 4 + png.readUInt32BE(tag - 4)); // (the character saved in the picture)
  const full = JSON.parse(await js(`(async () => { await selectItem("base", "RightBracelet", packItems("base", "RightBracelet")[3]); const ok = await openCharacter("Godette.json", ${JSON.stringify(godette)}); const it = info.items.find((x) => x.id === "uki.addons:godette_shorts");
    const r = { ok, shorts: ch.options.Pants === it.option, bracelet: ch.options.RightBracelet === 3 && ch.worn.RightBracelet, status: document.getElementById("status").textContent, saved: byName(ch).options.Pants, hair: ch.colors.Hair[0] };
    const n = addons[0].items.add.findIndex((e) => e.id === "godette_shorts"); const [e0] = addons[0].items.add.splice(n, 1); addons[0].items.add.push(e0); await restack(); r.follows = ch.options.Pants === info.items.find((x) => x.id === "uki.addons:godette_shorts").option;
    r.bad = await openCharacter("x.json", "[1]"); r.kept = !!ch.options.Pants; return JSON.stringify(r); })()`)); await idle(); await shot("character");
  check(full.ok && full.shorts && full.bracelet && full.saved === "uki.addons:godette_shorts" && full.hair === "468CBF" && full.follows && full.bad === false && full.kept, "a character opens in the asset editor: " + JSON.stringify(full));
  }
  ws.close(); proc.kill(); process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
}
