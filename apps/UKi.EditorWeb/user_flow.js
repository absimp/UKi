// The pages as a user gets them, with no pack inside: opens the base pack, a saved character BEFORE the pack her items are
// from, then that pack, all through the one "Open packs" button; in both editors. Then fresh pages: base pack and add-on
// picked together; the add-on before the base pack; files that are no packs; a second base pack.
//   node user_flow.js <browser.exe> <"UKi Editor" folder> <outdir> <base.ukpack> [part of the case names: "one by one", "fresh", "together"]
const { spawn } = require("child_process"), path = require("path"), fs = require("fs");
const [browser, dir, outdir, base, only] = process.argv.slice(2); fs.mkdirSync(outdir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };
async function page(name, port, run, fresh) {
  const file = path.join(dir, "HTML", name), text = fs.readFileSync(file, "utf8");
  check(!/"godette_|UKI_ADDON|UKI_TILES/.test(text) && /UKI_PACK_B64\s*=\s*""/.test(text), name + ": no pack inside");
  const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "p" + port), "--window-size=1600,900", "file:///" + path.resolve(file).replace(/\\/g, "/").replace(/ /g, "%20")], { stdio: "ignore" });
  try {
    let ws; for (let i = 0; i < 60 && !ws; i++) try { ws = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page").webSocketDebuggerUrl); } catch (e) { await sleep(300); }
    await new Promise((r) => ws.addEventListener("open", r)); let id = 0; const w = {}; ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (w[d.id]) w[d.id](d.result || {}); });
    const send = (method, params) => new Promise((r) => { w[++id] = r; ws.send(JSON.stringify({ id, method, params })); }), js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) { failed = true; console.log("JSERR", JSON.stringify(r.exceptionDetails).slice(0, 400)); } return r.result && r.result.value; };
    const until = async (e, n = 100) => { for (let i = 0; i < n; i++) { if (await js(e)) return true; await sleep(200); } return false; };
    const give = async (sel, f) => { const root = (await send("DOM.getDocument")).root.nodeId, n = (await send("DOM.querySelector", { nodeId: root, selector: sel })).nodeId; await send("DOM.setFileInputFiles", { files: [].concat(f).map((x) => path.resolve(x)), nodeId: n }); };
    const shot = async (n) => fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64"));
    await send("Runtime.enable", {}); await until("typeof info !== 'undefined' && document.getElementById('openPack').disabled === false");
    check(await js("info === null || !info") && /No pack/.test(await js("document.getElementById('status').textContent")), name + ": starts empty and asks for a pack");
    check(await js("(() => { let n = 0; $('packFile').addEventListener('click', (e) => { n++; e.preventDefault(); }); $('openPack').click(); document.querySelector('#status button').click(); return n === 2 && $('packFile').multiple && $('undo').disabled; })()"), name + ": both buttons open the same box, for several files; the rest of the bar waits for a pack");
    if (fresh) { await run({ js, give, until, shot }); return; }
    await give("#packFile", base); check(await until("!!info && !!Object.keys(tabs).length"), name + ": the base pack opens"); await sleep(1200);
    check(await js("!(info.items || []).length && !(info.patterns || []).length"), name + ": nothing but the base pack's own items and no patterns");
    await run({ js, give, until, shot });
  } finally { proc.kill(); }
}
(async () => {
  const godette = path.join(dir, "Demo characters", "Godette.png"), addon = path.join(dir, "UKiAddons.ukpack");
  const worn = "(() => { const it = (info.items || []).find((x) => x.id === 'uki.addons:godette_shorts'); return !!it && (ch.options || {}).Pants === it.option; })()";
  const junk = path.join(outdir, "junk.ukpack"), broken = path.join(outdir, "broken.ukpack");
  fs.writeFileSync(junk, "not a pack"); fs.writeFileSync(broken, "UKIPACK1 cut off");
  // an add-on whose drawing refers to a shape no base pack has
  const lost = path.join(outdir, "lost"), lostPack = path.join(outdir, "lost.ukpack"); fs.mkdirSync(lost, { recursive: true });
  fs.writeFileSync(path.join(lost, "pack.json"), '{"id": "test.lost", "version": "1", "needs": ["kk"]}'); fs.writeFileSync(path.join(lost, "items.json"), "{}");
  fs.writeFileSync(path.join(lost, "a.svg"), '<svg xmlns="http://www.w3.org/2000/svg"><path d="{392.0 0123456789 0-21}"/></svg>');
  require("child_process").execFileSync(path.join(__dirname, "../../uki/target/release/uki-pack.exe"), ["pack", lost, lostPack]);
  const stat = "document.getElementById('status').textContent", has = "(info && info.items || []).some((x) => x.id === 'uki.addons:godette_shorts')";
  const fresh = (name) => async ({ js, give, until, shot }) => {
    await give("#packFile", junk); check(await until(`/junk.ukpack is not a UKi pack/.test(${stat})`, 20), name + ": a file that is no pack: " + await js(stat));
    await give("#packFile", broken); check(await until(`/broken.ukpack: /.test(${stat}) && !!document.querySelector('#status button')`, 40), name + ": a broken base pack leaves the button there: " + await js(stat));
    await give("#packFile", addon); check(await until(`/waiting for the base pack/.test(${stat})`, 20), name + ": an add-on first: " + await js(stat)); await shot(name + " add-on first");
    await give("#packFile", base); check(await until(has, 60), name + ": then the base pack: both are on"); check(await js("!$('undo').disabled"), name + ": the bar works");
    await sleep(1500); await give("#packFile", base); check(await until(`/a base pack is open already/.test(${stat})`, 20), name + ": a second base pack: " + await js(stat));
    await give("#packFile", lostPack); check(await until(`/lost.ukpack not opened, it needs another base pack/.test(${stat})`, 20), name + ": an add-on for another base pack is refused: " + await js(stat));
    check(await js(has), name + ": and the open add-on stays");
  };
  const together = (name) => async ({ js, give, until, shot }) => { const t0 = Date.now(); await give("#packFile", [addon, base]); check(await until(has, 150), `${name}: both picked at once are on (${Date.now() - t0} ms): ` + await js(stat)); await sleep(1500);
    // the add-on's ribbons and belts are in the lists too (families, not only tabs), by name
    check(await js("['Ribbon', 'Belt'].every((f) => { const own = (info.items || []).filter((x) => x.tab === f); return own.length && own.every((x) => x.option < families[f].count && x.option < tabs[f].count && (typeof addons !== 'undefined' || itemLabels[f][x.option] === x.label)); })"), name + ": the pack's ribbons and belts are in the lists: " + await js("families.Ribbon.count + ' ribbons, ' + families.Belt.count + ' belts'"));
    if (/character/.test(name)) {
      await js("window.saved = []; saveFile = (b, n) => saved.push([n, b]); $('imgSize').value = 2; alphaOf.Shirt = 50; $('save').click(); $('imgSave').click(); 0"); await until("saved.length === 1", 60);
      await js("delete alphaOf.Shirt; $('imgSave').click(); 0"); await until("saved.length === 2", 60); await js("$('imgSvg').click(); 0"); await until("saved.length === 3", 60);
      const pic = await js("(async () => { const r = []; for (const [n, b] of saved.slice(0, 2)) { const i = await createImageBitmap(b), c = document.createElement('canvas'); c.width = i.width; c.height = i.height; const g = c.getContext('2d'); g.drawImage(i, 0, 0); const d = g.getImageData(0, 0, i.width, i.height).data; let on = 0, sum = 0; for (let k = 0; k < d.length; k += 4) { if (d[k + 3] > 200) on++; sum += d[k] * d[k + 3]; } r.push([n, i.width, i.height, on, sum, d[3]]); } return JSON.stringify([...r, [saved[2][0], (await saved[2][1].text()).includes('</svg>')]]); })()"), [half, whole, svg] = JSON.parse(pic);
      check(whole[2] > 600 && whole[3] > 20000 && whole[5] === 0 && half[4] !== whole[4] && half[1] === whole[1] && half[2] === whole[2] && svg[1], name + ": Export image: PNG (see-through layers too, clear background) and SVG: " + pic);
      const png = await js("saved[1][1].arrayBuffer().then((a) => btoa([...new Uint8Array(a)].map((x) => String.fromCharCode(x)).join('')))"); fs.writeFileSync(path.join(outdir, "export.png"), Buffer.from(png, "base64"));
      await js("$('save').click(); 0"); await shot("export dialog"); await js("$('imgCancel').click(); 0");
      await js("openPicker({ name: 'Ribbon', count: families.Ribbon.count, current: families.Ribbon.count - 1 }, $('openPack'), () => 0); document.querySelector('.picker').scrollTop = 1e6; document.querySelector('.picker .grid').scrollTop = 1e6; 0"); await sleep(5000);
    }
    await shot(name + " together"); };
  // (two browsers at a time: more of them starve each other)
  const cases = {
    fresh: () => [page("UKi Editor.html", 9353, fresh("character editor"), true), page("UKi Asset Editor.html", 9354, fresh("asset editor"), true)],
    together: () => [page("UKi Editor.html", 9355, together("character editor"), true), page("UKi Asset Editor.html", 9356, together("asset editor"), true)],
    "one by one": () => [page("UKi Editor.html", 9351, async ({ js, give, until, shot }) => {
      await give("#file", godette); await until("!!document.getElementById('openDlg')"); await js("document.querySelector('#openDlg button').click(); 0"); await until("/Opened/.test(document.getElementById('status').textContent)"); await sleep(300);
      check(await js("waiting.Pants === 'uki.addons:godette_shorts' && byName(ch).options.Pants === waiting.Pants"), "character editor: her items wait for their pack and stay in the file: " + String(await js("Object.keys(waiting).length")));
      await give("#packFile", addon); check(await until(worn, 40), "character editor: the pack opened, her items are on"); await sleep(1500); await shot("character_editor");
    }),
    page("UKi Asset Editor.html", 9352, async ({ js, give, until, shot }) => {
      const packs = () => js("[...document.querySelectorAll('#tree > details > summary')].map((x) => x.firstChild.textContent).join()");
      check(await packs() === "kk" && !/Patterns/.test(await js("document.getElementById('tree').textContent")), "asset editor: only the base pack in the tree, no Patterns under it");
      await give("#charFile", godette); await until("!!document.getElementById('openDlg')"); await js("document.querySelector('#openDlg button').click(); 0"); await until("Object.keys(waiting).length > 0"); await give("#packFile", addon);
      check(await until(worn, 60), "asset editor: the pack opened, her items are on"); await sleep(1500);
      check(await packs() === "kk,uki.addons" && await js("!addons[0].readOnly && tilesOf(addons[0]).length === 12"), "asset editor: the opened pack is its own, editable entry with its patterns: " + await packs()); await shot("asset_editor");
    }),
    ],
  };
  for (const [name, run] of Object.entries(cases)) if (!only || name === only) await Promise.all(run());
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
