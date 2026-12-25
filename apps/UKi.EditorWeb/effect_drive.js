// Headless check of effects in both editors: the character editor's list (add from the dropdown, place, sides, frame,
// play, two at once, an older character's switches), and the asset editor's Effects entry (the game's shown and copied,
// a new one, drawn on, frames added / moved / removed, colours, on the character, pack and unpack, closed pack).
//   node effect_drive.js <browser.exe> <UKi Editor.html> <outdir>      (the asset editor's page beside it is used too)
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");
const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;

async function open(file, port, name) {
  const page = "file:///" + path.resolve(file).split(path.sep).join("/").replace(/ /g, "%20");
  const proc = spawn(browser, ["--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "profile_" + name), "--window-size=1700,950", "--force-device-scale-factor=1", page], { stdio: "ignore" });
  let ws;
  for (let i = 0; i < 60 && !ws; i++) {
    try { const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); if (t) ws = new WebSocket(t.webSocketDebuggerUrl); } catch (e) { await sleep(300); }
  }
  if (!ws) { proc.kill(); throw new Error(name + ": the browser did not start"); }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0; const pending = {};
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; } if (d.method === "Runtime.exceptionThrown") { failed = true; console.log("EXC", name, JSON.stringify(d.params.exceptionDetails).slice(0, 700)); } });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result && r.result.exceptionDetails) { failed = true; console.log("JS ERROR", name, e.slice(0, 80), JSON.stringify(r.result.exceptionDetails).slice(0, 600)); } return r.result && r.result.result ? r.result.result.value : undefined; };
  const shot = async (n) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); };
  const mouse = (type, x, y) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  await send("Runtime.enable", {});
  let ready = false;
  for (let i = 0; i < 240 && !ready; i++) { ready = await js("typeof info !== 'undefined' && !!info && !!page"); if (!ready) await sleep(250); }
  if (!ready) { proc.kill(); throw new Error(name + ": the page did not start"); }
  const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + name + ": " + what); if (!ok) failed = true; };
  // the character as the engine draws her (not the canvas): a hash
  const pic = (c) => js(`(async () => { const m = await call({ type: "render", character: ${c || "ch"}, options: { scale: 1, padding: 0, canvas: { width: 400, height: 800, x: 200, y: 770 } } }); if (m.error) throw new Error(m.error); let h = 0; for (let i = 0; i < m.rgba.length; i++) h = (h * 31 + m.rgba[i]) | 0; return h; })()`);
  return { js, shot, mouse, check, pic, close: () => proc.kill() };
}

async function characterEditor() {
  const p = await open(html, 9341, "character"), { js, check, pic } = p;
  try {
    const idle = async () => { await sleep(120); for (let i = 0; i < 100 && await js("busy"); i++) await sleep(60); };
    await js("showPage(menu().find((x) => (x.rows || []).some((r) => r.includes('Effects'))))");
    check(await js("page.label === 'Effects' && !!$('effectAdd') && !document.querySelector('#page input[type=checkbox]')"), "the Effects page: a list, no old switches");
    check(await js("info.effects.length") >= 16 && await js("!info.sliders.some((s) => /Option\\dFrame/.test(s.name)) && !(info.flags || []).length"), "effects listed, the old switches and frame sliders gone");
    const plain = await pic();
    const add = (label) => js(`(() => { const a = $('effectAdd'); a.value = info.effects.find((e) => e.label === '${label}').id; a.onchange(); })()`);
    const set = (id, v) => js(`(() => { const a = $('${id}'); a.value = '${v}'; a.onchange(); })()`);
    await add("Tears"); await idle();
    const tears = await pic();
    check(tears !== plain && await js("ch.effects.length === 1"), "tears added from the dropdown");
    check(tears === await pic("{ options: { Tears: 2 } }"), "the same picture as the old switch");
    const frame = (n) => js(`(() => { const i = $('effectFrame').querySelector('input[type=range]'); i.value = ${n}; i.oninput(); })()`);
    await frame(3); await idle();
    check(await js("ch.effects[0].frame === 3") && await pic() !== tears, "its frame slider");
    await add("Anger mark"); await idle();
    const two = await pic();
    await set("effectPlace", "Hand"); await idle();
    const hand = await pic();
    check(hand !== two && await js("ch.effects.length === 2 && ch.effects[1].place === 'Hand'"), "a second one, moved to the hand");
    await js("(() => { const s = $('effectPlace').nextElementSibling; s.value = 0; s.onchange(); })()"); await idle();
    check(await pic() !== hand, "on both hands");
    await p.shot("character_effects");
    await js("$('effectPlay').onclick()"); const f0 = await js("ch.effects[1].frame"); await sleep(700);
    check(await js("ch.effects[1].frame") !== f0, "Play runs through the frames"); await js("$('effectPlay').onclick()");
    await js("$('effectPick').value = 0; $('effectPick').onchange()"); await idle();
    await js("[...document.querySelectorAll('#effects button')].find((b) => b.textContent === 'Remove').onclick()"); await idle();
    check(await js("ch.effects.length === 1 && ch.effects[0].effect === 'kk:anger-mark'"), "the first removed");
    // an older character: switches become entries, the picture stays
    const old = "{ options: { Tears: 18, EmotionIcons: 257 }, sliders: { EyeOption1Frame: 4 }, settings: { EmotionIcons: { flip: 1 } } }";
    const was = await pic(old);
    await js(`readCharacter(JSON.stringify(${old})); showPage(page); render();`); await idle();
    check(await js("ch.effects.length === 4 && !('Tears' in ch.options) && !('EmotionIcons' in ch.options)") && await pic() === was, "an older character's switches as entries, the same picture: " + await js("JSON.stringify(ch.effects)"));
  } finally { p.close(); }
}

async function assetEditor() {
  const p = await open(path.join(path.dirname(html), path.basename(html).replace("UKi Editor", "UKi Asset Editor")), 9342, "asset"), { js, check, pic, mouse } = p;
  try {
    const idle = async () => { await sleep(150); for (let i = 0; i < 150; i++) { if (await js("!busy && !working && !(edit && edit.dirty)")) break; await sleep(100); } await sleep(150); };
    await js("ask = async (t, v) => v; choose = async () => 0;");
    check(await js("effectsOf('base').length") === 16, "the base pack lists the game's 16");
    await js("showEffect('base', effectsOf('base').find((t) => t.label === 'Sparkles'))"); await idle();
    check(await js("document.querySelectorAll('#fxFrames button').length > 5 && !edit && !!document.querySelector('#details .hint')"), "the game's effect opens read-only with its frames");
    await p.shot("asset_base");
    await js("(async () => { addons.push(newPackObj('me.fx')); await restack(); })()"); await idle();
    // a copy of the game's: the same frames, drawn alike
    const n = await js("(async () => { const t = effectsOf('base').find((t) => t.label === 'Anger mark'); await addEffect(addons[0], { ...(await effectCopy('base', t)), label: 'My anger' }); return addons[0].items.effects[0].frames.length; })()"); await idle();
    check(n === await js("effectDef('kk:anger-mark').frames") && await js("effectDef('me.fx:my-anger').frames") === n, "a copy of the game's: " + n + " frames");
    const box = (id, f) => js(`(async () => { const r = async (c) => (await call({ type: "render", character: c, options: { scale: 2, padding: 0, canvas: { width: 800, height: 1600, x: 400, y: 1540 } } })).rgba; const a = await r({}), b = await r({ effects: [{ effect: "${id}", place: "AboveHead", frame: ${f} }] }); let n = 0; for (let i = 0; i < a.length; i += 4) if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 3] !== b[i + 3]) n++; return n; })()`);
    const [x, y] = [await box("kk:anger-mark", n), await box("me.fx:my-anger", n)];
    check(x > 200 && Math.abs(x - y) < x * 0.03, `the copy draws like it: ${y} of ${x} pixels`);
    // a new one, drawn on
    await js("newEffect(addons[0])"); await idle();
    check(await js("fxOpen() && !!edit && !!place && pieces().length === 1 && tileEdit.frame === 1"), "a new effect open on the stage with its star");
    check(await js("roleOf(pieces()[0].id) === 'color0' && zoom > 2"), "its star takes colour 1; the stage zoomed to it");
    const at = await js("(() => { const m = edit.art.getScreenCTM(); const a = new DOMPoint(-12, 16).matrixTransform(m), b = new DOMPoint(12, 24).matrixTransform(m); return [a.x, a.y, b.x, b.y]; })()");
    const before = await pic("fxCharacter()");
    await js("tool = 'rect'; showDetails()"); await idle();
    await mouse("mousePressed", at[0], at[1]);
    for (let k = 1; k <= 5; k++) await mouse("mouseMoved", at[0] + (at[2] - at[0]) * k / 5, at[1] + (at[3] - at[1]) * k / 5);
    await mouse("mouseReleased", at[2], at[3]); await sleep(1000); await idle();
    check(await js("pieces().length === 2 && /viewBox=\"-50 -50 100 100\"/.test(addons[0].files['effects/new-effect_1.svg'])") && await pic("fxCharacter()") !== before, "a rectangle drawn into its frame, shown on her");
    await p.shot("asset_new");
    // where the drawing tools put the art = where the engine draws it
    const gap = await js(`(async () => { const o = { scale: 2, padding: 0, canvas: { width: 1200, height: 1800, x: 600, y: 1700 } }, c = fxCharacter(); const m = (await asset({ op: "place", character: c, options: o, paths: ["effect:" + (c.effects.length - 1)] }))[0];
      const r = async (c) => (await call({ type: "render", character: c, options: o })).rgba; const a = await r(ch), b = await r(c); let x0 = 9999, x1 = -1, y0 = 9999, y1 = -1;
      for (let y = 0; y < 1800; y++) for (let x = 0; x < 1200; x++) { const i = (y * 1200 + x) * 4; if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 3] !== b[i + 3]) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); } }
      const g = edit.art.getBBox(); return [m[0] * g.x + m[4] - x0, m[0] * (g.x + g.width) + m[4] - x1 - 1, m[3] * g.y + m[5] - y0, m[3] * (g.y + g.height) + m[5] - y1 - 1].map((v) => Math.round(v * 10) / 10); })()`);
    check(gap.every((v) => Math.abs(v) <= 1.5), "the tools sit on the drawing: " + JSON.stringify(gap));
    const btn = (t) => js(`[...document.querySelectorAll('#details .box button')].find((b) => b.textContent === '${t}').onclick()`);
    await btn("Add copy"); await idle(); await btn("Add empty"); await idle();
    check(await js("JSON.stringify(addons[0].items.effects[1].frames) === JSON.stringify(['effects/new-effect_1.svg', 'effects/new-effect_2.svg', '']) && tileEdit.frame === 3 && pieces().length === 0"), "a copied frame and an empty one: " + await js("JSON.stringify(addons[0].items.effects[1].frames)"));
    await btn("◀"); await idle();
    check(await js("addons[0].items.effects[1].frames[1] === '' && tileEdit.frame === 2"), "the empty one moved earlier");
    await btn("Remove"); await idle();
    check(await js("addons[0].items.effects[1].frames.length === 2 && effectDef('me.fx:new-effect').frames === 2"), "and taken out");
    await js("$('fxPlace').value = 'Chest'; $('fxPlace').onchange()"); await idle();
    check(await js("effectDef('me.fx:new-effect').place === 'Chest'"), "its place");
    // another editor's file (its corner at 0, 0): its middle on the place, edited where it is drawn
    await js("addEffect(addons[0], { label: 'Far', place: 'Head', frames: ['<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60\" height=\"60\" viewBox=\"0 0 30 30\"><g transform=\"translate(10 10)\"><rect id=\"fill2-a\" width=\"10\" height=\"10\" fill=\"#00ff00\"/></g></svg>'] })"); await idle();
    const far = await pic("fxCharacter()"); await js("markDirty(false); commitNow()"); await idle();
    check(await js("roleOf(pieces()[0].id) === 'color1'") && await pic("fxCharacter()") === far, "another editor's file keeps its place when edited");
    await js("deleteEffect(addons[0], effectsOf(addons[0])[2])"); await idle(); await js("showEffect(addons[0], effectsOf(addons[0])[1])"); await idle();
    // on the character, its colour changed
    await js("[...document.querySelectorAll('#details button')].find((b) => b.textContent === 'Put it on the character').onclick()"); await idle();
    check(await js("page.label === 'Effects' && ch.effects.length === 1 && !tileEdit && !!document.querySelector('#effects .colors .swatch')"), "put on the character, with its colour to set");
    const yellow = await pic(); await js("ch.effects[0].colors = ['FF0000']"); check(await pic() !== yellow, "the colour changes it");
    // saved and opened again: the same picture
    const now = await pic();
    await js("(async () => { const a = await asset({ op: 'pack', ...bundle(addons[0]) }), u = await asset({ op: 'unpack', packed: a.packed }); addons.splice(0, 1); await restack(); window.savedFx = u; })()"); await idle();
    check(await pic() !== now && await js("$('effects').textContent.includes('not open')"), "pack closed: the effect waits in her list");
    await js("openAddons([savedFx])"); await idle();
    check(await pic() === now && await js("addons[0].items.effects.length === 2"), "opened again: back as it was");
    // deleted: off the character too
    await js("deleteEffect(addons[0], effectsOf(addons[0])[1])"); await idle();
    check(await js("!ch.effects && !Object.keys(addons[0].files).some((f) => f.includes('new-effect'))"), "deleted with its files: " + await js("JSON.stringify([ch.effects, Object.keys(addons[0].files), addons[0].items.effects])"));
  } finally { p.close(); }
}

Promise.allSettled([characterEditor(), assetEditor()]).then((r) => {
  for (const x of r) if (x.status === "rejected") { failed = true; console.log("FAIL", x.reason && x.reason.message); }
  console.log(failed ? "FAILED" : "all ok"); process.exit(failed ? 1 : 0);
});
