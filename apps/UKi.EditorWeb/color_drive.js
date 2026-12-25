// Headless check of items with more than three colours, in both editors: a skirt with five colours, two of them named, is
// made in the asset editor and packed; the character editor opens the pack, shows five swatches with the names, and each
// colour changes the picture.
//   node color_drive.js <browser.exe> <folder of the pages with the base pack inside> <outdir>
const { spawn } = require("child_process"), path = require("path"), fs = require("fs");
const [browser, dir, outdir] = process.argv.slice(2); fs.mkdirSync(outdir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };
async function page(name, port, run) {
  const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "p" + port), "--window-size=1700,950", "file:///" + path.resolve(dir, name).split(path.sep).join("/").replace(/ /g, "%20")], { stdio: "ignore" });
  try {
    let ws; for (let i = 0; i < 80 && !ws; i++) { try { const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); if (t) ws = new WebSocket(t.webSocketDebuggerUrl); } catch (e) { } if (!ws) await sleep(250); }
    await new Promise((r) => ws.addEventListener("open", r));
    let id = 0; const pending = {};
    ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; } if (d.method === "Runtime.exceptionThrown") check(false, "exception: " + JSON.stringify(d.params.exceptionDetails).slice(0, 700)); });
    const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
    const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result && r.result.exceptionDetails) check(false, "script error: " + JSON.stringify(r.result.exceptionDetails).slice(0, 700)); return r.result && r.result.result ? r.result.result.value : undefined; };
    const until = async (e, what) => { for (let i = 0; i < 160; i++) { if (await js(e)) return true; await sleep(250); } check(false, "timed out: " + what); return false; };
    const shot = async (n) => fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));
    await send("Runtime.enable", {});
    if (!await until("typeof info !== 'undefined' && !!info", name + " starts")) return;
    await run({ js, until, shot });
  } finally { proc.kill(); }
}
const ART = '<svg xmlns="http://www.w3.org/2000/svg">' + ["fill1", "fill2", "fill4", "laces-front", "laces-shade"].map((n, k) => `<path id="${n}" fill="#${["aa0000", "00aa00", "0000aa", "aaaa00", "00aaaa"][k]}" d="M-60 ${k * 25} L60 ${k * 25} L60 ${k * 25 + 20} L-60 ${k * 25 + 20} Z"/>`).join("") + "</svg>";
(async () => {
  let pack = null;
  await page("UKi Asset Editor.html", 9361, async ({ js, until, shot }) => {
    const idle = async () => { await until("!busy && !working && !(edit && edit.dirty)", "idle"); await sleep(400); };
    await until("document.getElementById('tree').children.length > 0", "tree"); await idle();
    await js("ask = async (t, v) => v; choose = async () => 0;");
    await js("(async () => { addons.push(newPackObj('me.colors')); await restack(); await newItem(addons[0], 'Skirt'); })()"); await idle();
    check(await js("rolesNow().some(([k, n]) => k === 'color3u' && n === 'New colour (4)')"), "the role list offers a 4th colour");
    // names first (typed in the details panel), so the art can use one
    for (const [k, n] of [[0, "Cloth"], [4, "Laces"]]) {
      if (k > 2) await js("(async () => { editTarget(false).e.color_names = ['Cloth', '', '', '', 'x']; await restack(); await showDetails(); })()");
      await js(`(() => { const f = document.querySelectorAll('#colorNames input')[${k}]; f.value = '${n}'; return f.onchange(); })()`); await idle();
    }
    check(await js("JSON.stringify(itemColorNames())") === '["Cloth","","","","Laces"]', "colour names kept: " + await js("JSON.stringify(itemColorNames())"));
    const ids = await js(`['fill4', 'shade4', 'laces-front', 'laces-shade', 'Cloth', 'fill1-x', 'lace'].map((n) => englishRole(n)).join()`);
    check(ids === "color3u,kage3u,color4u,kage4u,color0,color0,", "names read as roles: " + ids);
    await js(`(async () => { const t = editTarget(true); const f = await saveFrameFile(t, slots[slotIdx], 1, ${JSON.stringify(ART)}); ((t.e.slots ||= {})[keyOf(slots[slotIdx])] ||= {})[1] = f; await restack(); await showDetails(); })()`); await idle();
    check(await js("(info.items.find((i) => i.color_names) || {}).color_names?.length") === 5, "the engine lists the names");
    check(await js("itemColors()") === 5, "the item has 5 colours: " + await js("itemColors()"));
    await js("newTile(addons[0])"); await idle();
    await shot("asset");
    pack = await js("(async () => (await asset({ op: 'pack', ...bundle(addons[0]) })).packed)()");
    check(!!pack, "packed");
  });
  if (pack) await page("UKi Editor.html", 9362, async ({ js, until, shot }) => {
    await js(`openPackFiles([new File([Uint8Array.from(atob("${pack}"), (c) => c.charCodeAt(0))], "colors.ukpack")])`);
    await until("(info.items || []).some((i) => i.color_names)", "the pack opens");
    const r = JSON.parse(await js("(() => { const i = info.items.find((x) => x.color_names); return JSON.stringify({ tab: i.tab, option: i.option, n: colorCount(tabs[i.tab], i.option), names: colorNames(i.tab, i.option), own: tabs[i.tab].default_colors[i.option] }); })()"));
    check(r.n === 5, "5 colours in the character editor: " + JSON.stringify(r));
    await js(`(() => { (ch.options ||= {})["${r.tab}"] = ${r.option}; changed("${r.tab}"); })()`); await sleep(1200);
    const px = () => js("(() => { const c = document.getElementById(gl ? 'gpu' : 'preview'); const x = document.createElement('canvas'); x.width = c.width; x.height = c.height; x.getContext('2d').drawImage(c, 0, 0); const d = x.getContext('2d').getImageData(0, 0, x.width, x.height).data; let h = 0; for (let i = 0; i < d.length; i += 4) h = (h * 31 + d[i] + d[i + 1] * 7 + d[i + 2] * 13) % 1000000007; return h; })()");
    for (const k of [0, 1, 3, 4]) {
      const a = await px();
      await js(`(() => { const l = ((ch.colors ||= {})["${r.tab}"] ||= []); while (l.length < 5) l.push(null); l[${k}] = "FF00FF"; changed("${r.tab}"); })()`); await sleep(900);
      check(a !== await px(), "colour " + (k + 1) + " changes the picture");
    }
    // a pattern layer of the character's on the fifth colour
    const bare = await px();
    await js(`(() => { ch.patterns = [{ tab: "${r.tab}", slot: 4, pattern: info.patterns.find((p) => p.id.startsWith("me.colors:")).id, color: "00FF00", scale: 0.5, angle: 0, x: 0, y: 0, curve: false }]; showPage(PATTERN_PAGE); render(); })()`); await sleep(900);
    check(bare !== await px(), "a pattern on the fifth colour");
    check(await js("[...document.querySelectorAll('#page .tick')].some((s) => s.textContent === 'Laces' && s.querySelector('input').checked)"), "the Patterns page names the colour");
    await shot("character");
  });
  console.log(failed ? "FAILED" : "all ok"); process.exit(failed ? 1 : 0);
})();
