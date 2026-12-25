// Sweep of the character editor's controls (the asset editor shares them): every control on every page is operated in the
// real page, noting which value of the character it writes and whether the picture changes. Reports:
//   MISSING  values the pack has (options, switches, colours, settings, sliders, accessory fields) that no control writes
//   DEAD     controls that change nothing in the picture, on a character wearing the page's items, a default one, a bare one
//   STUCK    sliders that show the same picture at both ends and between
//   SIDE     controls naming one side whose picture changes on the other
//   UNOFFERED  values of a Kisekae code the engine obeys although no control or list offers them (needs data)
//   KKL      values of a Kisekae code that change nothing in UKi: not drawn, or not supported
//   node control_sweep.js <browser.exe> <UKi Editor.html> <outdir> [data]
// Known and accepted findings go in control_sweep_known.json ({"MISSING": {"name": "why"}, ...}): listed apart, exit code 0.
const { spawn } = require("child_process"), path = require("path"), fs = require("fs");
const [browser, html, outdir, data] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9339", "--user-data-dir=" + path.resolve(outdir, "profile"), "--window-size=1500,900",
  "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20")], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// runs in the page
// a random outfit and pose (seeded), for controls that matter only with others: `on` = tabs that must be on
const RANDOM = `const rnd = (seed) => { let x = seed * 2654435761 >>> 0 || 1; return () => (x = (Math.imul(x, 48271) >>> 0) % 2147483647) / 2147483647; };
  const outfit = (seed, on) => { const q = rnd(seed + 7), c = { options: {}, worn: {}, colors: {}, sliders: {}, settings: {} };
    for (const t of Object.values(tabs)) { if (t.family) continue; if (t.count > 1) c.options[t.name] = Math.floor(q() * t.count); if (t.switch) c.worn[t.name] = q() < 0.35; }
    for (const n of on) { const t = tabs[n]; if (!t || t.family) continue; if (t.switch) c.worn[n] = true; const of = tabs[t.part_of]; if (of && of.switch) c.worn[of.name] = true; }
    if (on.includes("EmotionIcons")) c.options.EmotionIcons = 1023;
    if (seed % 2) return c;
    // every other one: sliders, poses and switches too (hair gravity needs a tilted head, the manual sliders their
    // automatic mode off)
    const some = (l) => l[Math.floor(q() * l.length)], put = (o, f, v) => { (c.settings[o] ||= {})[f] = v; };
    for (const s of Object.values(sliders)) if (!/^(X|BodyY|Jump)$/.test(s.name) && q() < 0.3) c.sliders[s.name] = Math.round(q() * s.range);
    for (const t of Object.values(tabs)) if (!t.family) for (const s of t.settings || []) if (s.values.length > 1 && q() < 0.3) put(t.name, s.field, some(s.values));
    // (never a hidden body part: it would hide what the other controls change)
    for (const s of info.slider_settings || []) if (s.field !== "visible" && s.values && s.values.length > 1 && q() < 0.5) { const v = some(s.values); put(s.owner, s.field, Array.isArray(v) ? v[0] : v); }
    return c; };`;
const inPage = async function (part, parts, RANDOM, skip) {
  const outfit = new Function("tabs", "sliders", "info", RANDOM + "return outfit;")(tabs, sliders, info);
  render = () => {}; if (typeof composite === "function") try { composite = () => {}; } catch (e) { }
  // still pictures only: no animation the page plays by itself (the auto chest sway changes the character on a timer)
  if (typeof playInput === "function") try { playInput = () => {}; } catch (e) { }
  const asset = async (request) => { const m = await call({ type: "asset", request }); if (m.error) throw new Error(m.error); return m.answer; };
  const cache = new Map(), W = 460, H = 480, opt = { scale: 1, padding: 0, canvas: { width: W, height: H, x: W / 2, y: 440 } };
  const shot = async (c) => { const k = JSON.stringify(c); if (!cache.has(k)) { cache.set(k, (await asset({ op: "isolate", character: c, tab: "Shirt", options: opt })).whole); if (cache.size > 40) cache.delete(cache.keys().next().value); } return cache.get(k); };
  const copy = (x) => JSON.parse(JSON.stringify(x));
  const flat = (o, p = "", out = {}) => { if (o && typeof o === "object" && !(Array.isArray(o) && o.every((x) => x === null || typeof x !== "object"))) for (const k in o) flat(o[k], p ? p + "." + k : k, out); else out[p] = JSON.stringify(o); return out; };
  const diff = (a, b) => { const x = flat(a), y = flat(b), s = new Set(); for (const k of new Set([...Object.keys(x), ...Object.keys(y)])) if (x[k] !== y[k]) s.add(k.replace(/^copies\.\d+/, "copies")); return [...s]; };
  const all = Object.values(tabs).filter((t) => !t.family);
  const bare = () => { const w = {}; all.filter((t) => t.switch).forEach((t) => w[t.name] = false); return { options: { Breasts: 6 }, worn: w, colors: {}, sliders: {}, settings: {}, copies: [] }; };
  // the page's items on (with the item each is a part of), over nothing else
  const dressed = (p, pick) => {
    const c = bare(), names = p.rows.flat();
    for (const n of names) { const t = tabs[n]; if (!t || t.family) continue; if (t.count > 1) c.options[n] = Math.min(pick, t.count - 1); if (t.switch) c.worn[n] = true; const of = tabs[t.part_of]; if (of && of.switch) c.worn[of.name] = true; }
    for (const n of names) if (families[n]) { const f = families[n], sl = {}; f.sliders.forEach((s) => sl[s.name] = s.default); c.copies.push({ family: n, option: Math.min(pick, f.count - 1), attach: f.default_attach, depth: f.default_depth, sides: 1, turn: false, colors: [null, null, null], sliders: sl }); }
    return c;
  };
  // only the item a control belongs to (nothing over it), as option `pick`
  const solo = (keys, pick) => {
    const c = bare(); c.options.RightNipplePasty = 0;
    for (const k of keys) { const n = k.split(".")[1], t = tabs[n]; if (!t || t.family) continue; if (t.count > 1) c.options[n] = Math.min(pick, t.count - 1); if (t.switch) c.worn[n] = true; const of = tabs[t.part_of]; if (of && of.switch) { c.worn[of.name] = true; if (of.count > 1) c.options[of.name] = Math.min(3, of.count - 1); } }
    return c;
  };
  const pages = menu().filter((p) => !p.special), controls = [], ev = (e, t) => e.dispatchEvent(new Event(t, { bubbles: true }));
  const list = () => [...$("page").querySelectorAll("input,select")].filter((e) => e.type !== "file" && !e.closest(".opens"));
  const nameOf = (e) => { const b = e.closest(".slider,.item,.line,label"), t = e.closest(".item"); const own = b ? (b.querySelector("span,.name") || b).textContent.trim() : ""; const it = t && t.querySelector(".name") ? t.querySelector(".name").textContent.trim() : ""; return (it && it !== own ? it + " > " : "") + own.slice(0, 40); };
  for (const [pi, p] of pages.entries()) {
    if (pi % parts !== part) continue;
    // the accessory pages show a copy's controls only once it is chosen: the page opens with the first
    const bases = [dressed(p, 2), dressed(p, 5), {}, bare()];
    ch = copy(bases[0]); Object.values(links).forEach((l) => linkOn[l.name] = false); showPage(p);
    // the "Open" sliders are there only for the designs that open, so they are found by name, on such a design worn alone
    const opening = [];
    for (const tab of Object.keys(OPENS)) if (p.rows.flat().includes(tab)) for (const body of Object.keys(OPENS[tab].body)) {
      const b = bare(); (b.options ||= {})[tab] = +body; b.options[tab + "Chest"] = 1; (b.worn ||= {})[tab] = true;
      ch = copy(b); showPage(p);
      for (const e of $("page").querySelectorAll(".opens input")) { const key = nameOf(e) + "|" + e.type; if (!opening.some((o) => o.key === key && o.tab === tab)) opening.push({ key, tab, b }); }
    }
    ch = copy(bases[0]); showPage(p);
    const n = list().length, at = (i) => i < n ? list()[i] : [...$("page").querySelectorAll(".opens input")].find((e) => nameOf(e) + "|" + e.type === opening[i - n].key);
    const pageBases = bases;
    for (let i = 0; i < n + opening.length; i++) {
      const bases = i < n ? pageBases : [opening[i - n].b];
      const rec = { page: p.label, keys: [], alive: false, left: 0, right: 0 };
      for (let bi = 0; bi < bases.length + 6 + 24; bi++) {
        if (rec.alive && bi > 0) break;
        if (bi >= bases.length && !rec.keys.length) break;
        const b = bi < bases.length ? bases[bi] : bi < bases.length + 6 ? solo(rec.keys, [2, 1, 4, 7, 11, 0][bi - bases.length]) : outfit(bi, rec.keys.map((k) => k.split(".")[1]).concat(bi % 3 ? [] : p.rows.flat().filter((n) => tabs[n])));
        if (bi % 3 === 0 && bi >= bases.length + 6) for (const o of all) if (o.switch && !p.rows.flat().includes(o.name) && !rec.keys.some((k) => k.endsWith("." + o.name))) b.worn[o.name] = false;
        // (and the page's sliders in their other mode: "by the slider", not automatic)
        if (bi % 3 === 0 && bi >= bases.length + 6) for (const s of info.slider_settings || []) if (p.rows.flat().includes(s.slider)) if (s.field !== "visible" && s.values.length) (b.settings[s.owner] ||= {})[s.field] = s.values[s.values.length - 1][0];
        // (a colour slot many items leave unused: the tab's other slots tell; random outfits only for what is left)
        if (bi >= bases.length + 6 && skip.includes(rec.keys[0])) break;
        if (bi >= bases.length + 6 && (rec.keys[0] || "").startsWith("colors.") && controls.some((o) => o.alive && o.keys.includes(rec.keys[0]))) break;
        ch = copy(b); Object.values(links).forEach((l) => linkOn[l.name] = false); showPage(p);
        let e = at(i); if (!e) break;
        rec.name ||= nameOf(e); rec.type ||= e.tagName === "SELECT" ? "select" : e.type;
        const start = copy(ch), tries = e.tagName === "SELECT" ? [...e.options].map((o) => o.value).slice(0, 8) : e.type === "checkbox" ? [!e.checked] : e.type === "range" ? [e.max, e.min, Math.round(+e.max / 4)] : e.type === "number" ? [+e.min + 3, +e.min + 1, +e.max] : e.type === "color" ? ["#d03070"] : ["D03070"];
        for (const v of tries) {
          ch = copy(b); showPage(p); e = at(i); if (!e) break;
          if (e.type === "checkbox") e.checked = v; else e.value = v;
          ev(e, "input"); ev(e, "change");
          const d = diff(start, ch); d.forEach((k) => { if (!rec.keys.includes(k)) rec.keys.push(k); });
          if (!d.length || rec.alive) continue;
          const x = await shot(start), y = await shot(ch);
          if (x !== y) {
            rec.alive = true; rec.random = bi >= bases.length + 6;
            // a slider whose ends (and a point between) all look alike moves nothing: it only leaves its default
            if (e.type === "range") { const im = []; for (const v2 of [e.max, e.min, Math.round(+e.max * 0.7)]) { ch = copy(b); showPage(p); const e2 = at(i); e2.value = v2; ev(e2, "input"); im.push(await shot(ch)); } rec.stuck = im[0] === im[1] && im[1] === im[2]; }
            const A = atob(x), B = atob(y); for (let q = 0; q < A.length; q += 4) if (A.charCodeAt(q) !== B.charCodeAt(q) || A.charCodeAt(q + 1) !== B.charCodeAt(q + 1) || A.charCodeAt(q + 2) !== B.charCodeAt(q + 2) || A.charCodeAt(q + 3) !== B.charCodeAt(q + 3)) { const xx = q / 4 % W; if (xx < W / 2 - 3) rec.right++; else if (xx > W / 2 + 3) rec.left++; }
          }
        }
      }
      controls.push(rec);
    }
  }
  return JSON.stringify(controls);
};
// (in the page) each value set directly on a character wearing the item: the value that changes the picture
const obeys = async function (list, RANDOM) {
  const outfit = new Function("tabs", "sliders", "info", RANDOM + "return outfit;")(tabs, sliders, info);
  const out = {}, opt = { scale: 1, padding: 0, canvas: { width: 460, height: 480, x: 230, y: 440 } };
  const shot = async (c) => (await call({ type: "asset", request: { op: "isolate", character: c, tab: "Shirt", options: opt } })).answer.whole;
  let tried = 50;
  for (const k of list) {
    const t = tabs[k.tab];
    for (const pick of [2, 5, 1, "r", "r", "r", "r", "r", "r", "r", "r"]) {
      const b = pick === "r" ? outfit(tried++, [k.tab]) : { options: {}, worn: {}, settings: {}, sliders: {} }; if (pick !== "r" && t && !t.family) { if (t.count > 1) b.options[k.tab] = Math.min(pick, t.count - 1); if (t.switch) b.worn[k.tab] = true; const of = tabs[t.part_of]; if (of && of.switch) b.worn[of.name] = true; }
      const a = await shot(b);
      for (const v of [0, 1, 2, 3, 4]) { if (out[k.kk] !== undefined) break; const c = JSON.parse(JSON.stringify(b)); c.settings[k.tab] = { [k.field]: v }; if (await shot(c) !== a) out[k.kk] = v; }
      if (out[k.kk] !== undefined) break;
    }
  }
  return JSON.stringify(out);
};
const universe = function () {
  const u = [];
  for (const t of Object.values(tabs)) { if (t.family) continue; if (t.count > 1) u.push(`options.${t.name}`); if (t.switch) u.push(`worn.${t.name}`); if (t.slots > 0) u.push(`colors.${t.name}`); for (const s of t.settings || []) if (s.values.length > 1) u.push(`settings.${t.name}.${s.field}`); }
  for (const s of Object.values(sliders)) u.push(`sliders.${s.name}`);
  for (const s of info.slider_settings || []) u.push(`settings.${s.owner}.${s.field}`);
  for (const f of Object.values(families)) { for (const k of ["option", "attach", "depth", "sides", "colors"]) u.push(`copies.${k}`); for (const s of f.sliders) u.push(`copies.sliders.${s.name} (${f.name})`); for (const s of f.settings || []) u.push(`copies.settings.${s.field || s.name || s} (${f.name})`); }
  return JSON.stringify({ all: [...new Set(u)], hidden: [...NO_PICTURE], tabs: Object.values(tabs).map((t) => t.name), sliders: Object.keys(sliders) });
};

(async () => {
  const url = "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20"), TABS = 5;
  for (let i = 0; i < 60; i++) { try { await fetch("http://127.0.0.1:9339/json"); break; } catch (e) { await sleep(300); } }
  for (let i = 1; i < TABS; i++) await fetch("http://127.0.0.1:9339/json/new?" + encodeURI(url), { method: "PUT" });
  const targets = (await (await fetch("http://127.0.0.1:9339/json")).json()).filter((t) => t.type === "page" && t.url.startsWith("file:")).slice(0, TABS);
  const open = async (t) => {
    const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => ws.addEventListener("open", r));
    let id = 0; const w = {}; ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (w[d.id]) { w[d.id](d); delete w[d.id]; } });
    const js = async (e) => { const r = await new Promise((s) => { w[++id] = s; ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression: e, awaitPromise: true, returnByValue: true } })); }); if (r.result.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails).slice(0, 600)); return r.result.result.value; };
    for (let i = 0; i < 240; i++) { if (await js("typeof info !== 'undefined' && !!info && !!document.getElementById('page').children.length")) break; await sleep(250); }
    await sleep(800); return js;
  };
  const pagesJs = await Promise.all(targets.map(open)), js = pagesJs[0], split = async (f) => (await Promise.all(pagesJs.map(f)));
  const kf = path.join(__dirname, "control_sweep_known.json"), known = fs.existsSync(kf) ? JSON.parse(fs.readFileSync(kf)) : {};
  const kkl = [];
  if (data) {
    const ie = JSON.parse(fs.readFileSync(path.join(data, "code_tables.json"))).ie, nm = JSON.parse(fs.readFileSync(path.join(data, "names.json"))), pub = { ...nm.sliders, ...nm.tabs }, seen = new Set();
    // the character's own values: no scene, texts, sound, loaded pictures, nor the colours and copies that have controls
    const SCENE = /^(Free|CharaLoad|Chara[A-Z]|Speech|Background|World|Camera|Stage|Hukidashi|Load[A-Z]|txtField|Sound|Zoom|Bg|Mob|Mosaic|SourceVersion|Shadow)/;
    for (const rows of Object.values(ie)) for (const [t, f] of rows) {
      if (SCENE.test(t) || /\d\d$|^(Mark|HairEx|Ribon|Belt|Hairpin)\w*\d$/.test(t) || /^_color/.test(f) || seen.has(t + f)) continue;
      seen.add(t + f); const n = pub[t] || t, own = nm.settings[t] || {}, any = nm.settings["*"] || {};
      kkl.push({ kk: t + f, tab: n, raw: f.slice(1), field: own[f.slice(1)] || any[f.slice(1)] || f.slice(1), kind: f === "_menu" ? "options" : f === "_meter" ? "sliders" : "settings" });
    }
  }
  // (each browser tab takes the next menu page as soon as it is done with one)
  const t0 = Date.now(), count = await js("menu().filter((p) => !p.special).length"), done = []; let next = 0;
  await split(async (j) => { while (next < count) { const k = next++, t = Date.now(); done[k] = JSON.parse(await j(`(${inPage})(${k}, ${count}, ${JSON.stringify(RANDOM)}, ${JSON.stringify(Object.keys(known.DEAD || {}))})`)); if (process.env.TIMES) console.log(`page ${k + 1}/${count} ${done[k][0] ? done[k][0].page : ""}: ${Math.round((Date.now() - t) / 1000)} s`); } });
  const controls = done.flat(), u = JSON.parse(await js(`(${universe})()`));
  // values without a control: does the engine obey them all the same?
  const list = kkl.filter((k) => !(k.kk in (known.KKL || {})) && !u.all.includes(`settings.${k.tab}.${k.field}`) && k.kind === "settings");
  const obeyed = Object.assign({}, ...(await split((j, k) => j(`(${obeys})(${JSON.stringify(list.filter((x, i) => i % pagesJs.length === k))}, ${JSON.stringify(RANDOM)})`))).map((x) => JSON.parse(x))); for (const k of kkl) if (obeyed[k.kk] !== undefined) k.obeyed = obeyed[k.kk];
  proc.kill();
  const wrote = new Set(controls.flatMap((c) => c.keys)), has = (k) => { const b = k.replace(/ \(.*\)$/, ""); return wrote.has(b) || [...wrote].some((x) => x === b || x.startsWith(b + ".")); };
  const found = { UNOFFERED: [], MISSING: [], DEAD: [], STUCK: [], SIDE: [], KKL: [] };
  for (const k of u.all) if (!has(k)) found.MISSING.push([k, ""]);
  for (const c of controls) {
    const key = `${c.page} | ${c.name}`;
    if (c.keys.length && !c.alive && !controls.some((o) => o.alive && o.keys.some((k) => c.keys.includes(k)))) if (!found.DEAD.some((x) => x[0] === c.keys[0])) found.DEAD.push([c.keys[0], key]);
    if (c.stuck) found.STUCK.push([c.keys[0], key]);
    const s = /\b(Left|Right)\b/.exec(c.name), own = c.left + c.right;
    // (a randomly posed character may face the other way)
    if (s && !c.random && own > 20 && c.keys.length && (s[1] === "Left" ? c.right : c.left) / own > 0.9) found.SIDE.push([c.keys[0], key]);
  }
  for (const k of kkl) {
    const listed = k.kind === "options" ? u.tabs.includes(k.tab) : k.kind === "sliders" ? u.sliders.includes(k.tab) : k.raw === "visible" ? u.tabs.includes(k.tab) || u.all.includes(`settings.${k.tab}.visible`) : u.all.includes(`settings.${k.tab}.${k.field}`);
    if (listed) continue;
    (k.obeyed ? found.UNOFFERED : found.KKL).push([k.kk, k.obeyed ? `settings.${k.tab}.${k.field} = ${k.obeyed}` : k.tab]);
  }
  let bad = 0; const lines = [`${controls.length} controls, ${u.all.length} values, ${Math.round((Date.now() - t0) / 1000)} s`];
  for (const [kind, l] of Object.entries(found)) {
    const k = known[kind] || {}, fresh = l.filter(([a]) => !(a in k)); bad += fresh.length;
    const bugs = l.filter(([a]) => /^BUG/.test(k[a] || "")).length;
    lines.push(`${kind}: ${fresh.length} new, ${l.length - fresh.length} known${bugs ? ` (${bugs} of them open bugs)` : ""}`); for (const [a, b] of fresh) lines.push(`  ${a}${b ? "   " + b : ""}`);
  }
  fs.writeFileSync(path.join(outdir, "sweep.txt"), lines.join("\n") + "\n"); fs.writeFileSync(path.join(outdir, "sweep.json"), JSON.stringify({ controls, found }, null, 1));
  console.log(lines.join("\n")); process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(2); });
