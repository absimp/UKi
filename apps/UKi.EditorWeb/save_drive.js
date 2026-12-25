// Export and Open in both editors: a character and an outfit as PNG and JSON through the export dialog, read back; an outfit
// replaced and added; an ordinary picture refused; packs that are not open (warned, left out, on again with the pack);
// mirrored patterns.
//   node save_drive.js <browser.exe> <folder of the pages with a pack inside> <outdir> <"UKi Editor" folder>
const { spawn } = require("child_process"), path = require("path"), fs = require("fs");
const [browser, dir, outdir, user] = process.argv.slice(2); fs.mkdirSync(outdir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); let failed = false, count = 0;
const check = (ok, what) => { count++; console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };
async function page(name, port, run) {
  const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "p" + port), "--window-size=1600,900", "file:///" + path.resolve(dir, name).replace(/\\/g, "/").replace(/ /g, "%20")], { stdio: "ignore" });
  try {
    let ws; for (let i = 0; i < 60 && !ws; i++) try { ws = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page").webSocketDebuggerUrl); } catch (e) { await sleep(300); }
    await new Promise((r) => ws.addEventListener("open", r)); let id = 0; const w = {}; ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (w[d.id]) w[d.id](d.result || {}); });
    const send = (method, params) => new Promise((r) => { w[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
    const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) { failed = true; console.log("JSERR", e.slice(0, 120), JSON.stringify(r.exceptionDetails).slice(0, 400)); } return r.result && r.result.value; };
    const until = async (e, n = 100) => { for (let i = 0; i < n; i++) { if (await js(e)) return true; await sleep(100); } return false; };
    const give = async (sel, f) => { const root = (await send("DOM.getDocument")).root.nodeId, n = (await send("DOM.querySelector", { nodeId: root, selector: sel })).nodeId; await send("DOM.setFileInputFiles", { files: [path.resolve(f)], nodeId: n }); };
    const shot = async (n) => fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64"));
    await send("Runtime.enable", {}); check(await until("typeof info !== 'undefined' && !!info && Object.keys(tabs).length > 0", 600), name + ": started"); await sleep(800);
    await js("window.saved = []; saveFile = (b, n) => saved.push([n, b]); 0");
    // the last saved file, onto the disk under its own name
    const file = async () => { const n = await js("saved[saved.length - 1][0]"), b = await js("saved[saved.length - 1][1].arrayBuffer().then((a) => { let s = ''; for (const x of new Uint8Array(a)) s += String.fromCharCode(x); return btoa(s); })"); const f = path.join(outdir, n); fs.writeFileSync(f, Buffer.from(b, "base64")); return f; };
    await run({ js, until, give, shot, file });
  } finally { proc.kill(); }
}
const status = "document.getElementById('status').textContent", q = JSON.stringify;
async function character({ js, until, give, shot, file }) {
  // export through the dialog's own controls
  const save = async (name, what, as) => {
    const n = await js("saved.length");
    await js(`$('save').click(); document.querySelector('input[name=saveWhat][value=${what}]').click(); document.querySelector('input[name=saveAs][value=${as}]').click(); $('imgSize').value = 1; ${name == null ? "" : `$('saveName').value = ${q(name)};`} 0`);
    if (name === "a: b?") await shot("export dialog");
    await js("$('imgSave').click(); 0"); check(await until(`saved.length === ${n + 1}`), `export ${what} as ${as}: ` + await js(status)); return file();
  };
  const answer = async (f, button) => {
    await js("$('status').textContent = ''; 0"); await give("#file", f);
    if (button) { check(await until("!!document.getElementById('openDlg')"), `${path.basename(f)}: asks`); await shot("ask " + path.basename(f)); await js(`[...document.querySelectorAll('#openDlg button')].find((b) => b.textContent === ${q(button)}).click(); 0`); }
    if (button === "Cancel") await sleep(200); else check(await until(`/^(Opened|Added|Put on|Cannot)/.test(${status})`), path.basename(f) + ": done");
    return js(status);
  };
  await js(`ch = { options: { Hair: 5, Shirt: 3, Skirt: 4, Hat: 2, RightProp: 5 }, worn: { RightProp: true, Shirt: true, Skirt: true, Jacket: false, Hat: true }, colors: { Skirt: ["AA2244", null, null], Skin: ["CC9977"] }, sliders: { BodyHeight: 30 },
    copies: [{ family: "Belt", option: 3, sides: 1, colors: ["112233", null, null], sliders: {} }], patterns: [] }; setLinks(); showPage(page); render(); 0`);
  check(await js("$('save').textContent === 'Export…' && !$('saveImage')"), "one Export button");
  await js("$('save').click(); 0"); check(await js("$('saveName').value === 'character'"), "the name starts as character");
  await js("document.querySelector('input[name=saveWhat][value=outfit]').click(); 0"); check(await js("$('saveName').value === 'outfit' && $('imgSvg').disabled"), "and is outfit for one"); await js("$('imgCancel').click(); 0");
  const files = {}, before = await js("JSON.stringify(ch)");
  files.badName = await save("a: b?", "character", "png"); check(path.basename(files.badName) === "a- b-.png", "a name with signs files cannot have: " + path.basename(files.badName));
  for (const [what, as] of [["character", "png"], ["character", "json"], ["outfit", "png"], ["outfit", "json"]]) files[what + as] = await save("my " + what, what, as);
  check(await js("JSON.stringify(ch)") === before, "exporting changes nothing");
  check(await js("(async () => { const s = []; for (const [n, b] of saved.filter((x) => /my .*png/.test(x[0]))) { const i = await createImageBitmap(b); s.push(i.width > 60 && i.height > 250); } return s.length === 2 && s.every(Boolean); })()"), "both pictures are pictures");
  // back in, over something else
  const other = `ch = { options: { Hair: 9, Pants: 2, Shirt: 7 }, worn: { Pants: true, Shirt: true, Skirt: false, Jacket: false, Tie: false }, colors: { Skin: ["445566"] }, sliders: { BodyHeight: 70 }, copies: [{ family: "Ribbon", option: 2, sides: 1, colors: [null, null, null], sliders: {} }, { family: "Hairpiece", option: 1, sides: 1, colors: [null, null, null], sliders: {} }] }; setLinks(); showPage(page); render(); 0`;
  for (const f of ["characterpng", "characterjson"]) {
    await js(other); const said = await answer(files[f]);
    check(/^Opened/.test(said) && await js("ch.options.Hair === 5 && ch.options.RightProp === 5 && ch.worn.RightProp && ch.options.Skirt === 4 && ch.sliders.BodyHeight === 30 && ch.copies.length === 1 && ch.copies[0].family === 'Belt'"), f + ": the character is back: " + said);
    check(await js("$('saveName').value === 'my character'"), "its name is offered for the next export");
  }
  for (const f of ["outfitpng", "outfitjson"]) {
    await js(other); let said = await answer(files[f], "Replace the outfit");
    check(await js("ch.options.Hair === 9 && ch.colors.Skin[0] === '445566' && ch.sliders.BodyHeight === 70 && ch.options.Shirt === 3 && ch.options.RightProp === 5 && ch.worn.RightProp && ch.options.Skirt === 4 && ch.worn.Skirt && !ch.worn.Pants && ch.copies.map((c) => c.family).join() === 'Hairpiece,Belt'"), f + " replaced: only the clothes changed: " + said);
    await js("$('undo').click(); 0"); check(await js("ch.worn.Pants && ch.options.Shirt === 7"), "undo takes it back");
    await js(other); said = await answer(files[f], "Add to the outfit");
    check(await js("ch.options.Hair === 9 && ch.options.Shirt === 3 && ch.options.Skirt === 4 && ch.worn.Pants && ch.options.Pants === 2 && ch.copies.map((c) => c.family).join() === 'Ribbon,Hairpiece,Belt'"), f + " added: the pants and the ribbon stay on: " + said);
    await js(other); await answer(files[f], "Cancel"); check(await js("ch.options.Shirt === 7 && !document.getElementById('openDlg')"), "cancelled: nothing changed");
  }
  // an ordinary picture
  await js(other); const plain = path.join(outdir, "export dialog.png"); await answer(plain);
  check(/ordinary PNG/.test(await js(status)) && await js("$('dlg').open && ch.options.Shirt === 7"), "an ordinary PNG: " + await js(status)); await js("$('dlgOk').click(); 0");
  // a character whose pack is not open: warned, drawn without, kept in the file, on with the pack
  const godette = path.join(user, "Demo characters", "Godette.png");
  await answer(godette, "Cancel"); check(await js("ch.options.Shirt === 7"), "missing pack, cancelled: nothing changed");
  const said = await answer(godette, "Open anyway"); check(await js("waiting.Pants === 'uki.addons:godette_shorts' && ch.worn.Pants === false && !('Pants' in ch.options)"), "missing pack: the item is off and waits: " + said);
  const kept = await save("waiting", "character", "png"), keptOutfit = await save("waiting outfit", "outfit", "json");
  check(JSON.parse(fs.readFileSync(keptOutfit)).options.Pants === "uki.addons:godette_shorts" && JSON.parse(fs.readFileSync(keptOutfit)).worn.Pants === true, "exported without the pack: the item stays in the file");
  await give("#packFile", path.join(user, "UKiAddons.ukpack")); check(await until("(info.items || []).length > 0 && ch.worn.Pants === true && typeof ch.options.Pants === 'number'", 200), "the pack opened: the item is on"); await sleep(500);
  check(/^Opened/.test(await answer(kept)) && await js("typeof ch.options.Pants === 'number' && ch.worn.Pants === true"), "with the pack open nothing is asked");
  // the outfit's own picture, for a look; mirrored patterns
  await save("Godette outfit", "outfit", "png");
  await js(`ch = { options: { Skirt: 4 }, worn: { Skirt: true, Jacket: false } }; ch.patterns = [{ tab: "Skirt", slot: 0, pattern: "uki.addons:diagonal", color: "FF0000", scale: 1, angle: 0, x: 0, y: 0, curve: false }]; showPage(PATTERN_PAGE.name); render(); 0`);
  const pix = async () => js(`(async () => { const m = await call({ type: "render", character: ch, options: { scale: 1 } }); let h = 0; for (const x of m.rgba) h = (h * 31 + x) | 0; return h; })()`);
  await sleep(300); const box = (t) => `[...document.querySelectorAll('#page label')].find((l) => l.textContent === ${q(t)}).querySelector('input').click()`;
  if (!await js(`!!document.querySelector('#page .row')`)) await js("showPage(PATTERN_PAGE); 0");
  const a = await pix(); await js(box("Mirror H") + "; 0"); const b = await pix(); await js(box("Mirror V") + "; 0"); const c = await pix();
  check(await js("ch.patterns[0].mirror_x && ch.patterns[0].mirror_y") && a !== b && b !== c, "a pattern mirrors both ways"); await sleep(500); await shot("patterns");
}
async function assets({ js, until, give, shot, file }) {
  await js(`ch = { options: { Hair: 5, Shirt: 3 }, worn: { Shirt: true, Jacket: false }, copies: [] }; 0`);
  const o = await js(`(async () => { const o = await call({ type: "outfit", character: ch }), f = await call({ type: "save", data: o.outfit, options: { scale: 1 } }); saveFile(new Blob([f.file]), "stage outfit.png"); return !f.error; })()`); check(o, "asset editor: an outfit file"); const f = await file();
  await js("$('saveChar').click(); 0"); await until("saved.length === 2"); const c = await file();
  await js("ch = { options: { Hair: 8 }, copies: [] }; 0"); await give("#charFile", f);
  check(await until("!!document.getElementById('openDlg')"), "asset editor: an outfit asks how"); await js("document.querySelector('#openDlg button').click(); 0");
  check(await until("ch.options.Shirt === 3 && ch.options.Hair === 8"), "asset editor: the outfit is on");
  await sleep(300); await give("#charFile", c); check(await until("ch.options.Hair === 5"), "asset editor: its saved character opens"); await sleep(800); await shot("asset editor");
}
Promise.all([page("UKi Editor.html", 9365, character), page("UKi Asset Editor.html", 9366, assets)]).then(() => { console.log(`${count} checks`); process.exit(failed ? 1 : 0); }).catch((e) => { console.error(e); process.exit(2); });
