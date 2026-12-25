// Checks the sections, the page tabs and the search of both editor pages in headless Edge / Chrome.
//   node section_drive.js <browser.exe> <editor or asset editor.html> <outdir>
const { spawn } = require("child_process"), path = require("path"), fs = require("fs");
const [browser, html, outdir] = process.argv.slice(2), port = /Asset/.test(html) ? 9347 : 9346;
fs.mkdirSync(outdir, { recursive: true });
const url = "file:///" + path.resolve(html).replace(/\\/g, "/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--enable-unsafe-swiftshader", "--remote-debugging-port=" + port, "--user-data-dir=" + path.resolve(outdir, "profile" + port), "--window-size=1600,1000", url], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let bad = 0, count = 0;
const check = (ok, what) => { count++; if (!ok) bad++; console.log((ok ? "ok   " : "FAIL ") + what); };
(async () => {
  let ws;
  for (let i = 0; i < 60 && !ws; i++) { try { const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page" && t.url.startsWith("file:")); if (t) ws = new WebSocket(t.webSocketDebuggerUrl); } catch (e) { await sleep(300); } }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0; const w = {};
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (w[d.id]) { w[d.id](d); delete w[d.id]; } if (d.method === "Runtime.exceptionThrown") check(false, "page error: " + JSON.stringify(d.params.exceptionDetails).slice(0, 400)); });
  const send = (method, params) => new Promise((r) => { w[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) throw new Error(e.slice(0, 120) + " -> " + JSON.stringify(r.result.exceptionDetails).slice(0, 500)); return r.result.result.value; };
  // only the controls' column (no picture of the character)
  const shot = async (n, sel = "#page") => { const b = JSON.parse(await js(`(() => { const r = document.querySelector("${sel}").parentElement.getBoundingClientRect(); return JSON.stringify([r.x, r.y, r.width, r.height]); })()`)); const r = await send("Page.captureScreenshot", { format: "png", clip: { x: b[0], y: b[1], width: b[2], height: b[3], scale: 1 } }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); };
  await send("Runtime.enable", {});
  for (let i = 0; i < 240 && !(await js("typeof info !== 'undefined' && !!info && document.getElementById('page').children.length > 0")); i++) await sleep(250);
  await js(`window.S = (t) => [...document.querySelectorAll("#page .sec")].find((x) => x.dataset.title === t);
    window.go = (l) => { showPage(menu().find((p) => p.label === l)); }; window.isOpen = (t) => !S(t).querySelector(".body").hidden;
    window.find = (q) => { const i = $("search"); i.value = q; i.oninput(); return [...document.querySelectorAll("#page .sec")].map((x) => x.dataset.title); }; 0`);
  // names
  const twice = await js(`(() => { const by = {}; for (const p of menu()) p.rows.flat().forEach((n) => { if (!links[n] && !NO_PICTURE.has(n) && n !== EFFECTS) (by[label(n, n)] ||= new Set()).add(n); }); return Object.entries(by).filter(([, s]) => s.size > 1).map(([l]) => l).join(", "); })()`);
  check(twice === "", "no two controls share a name " + twice);
  check(await js("menu().every((p) => p.sections.length === p.rows.length && p.sections.every((s) => s.title))"), "every section has a title");
  await js("go('Legs & stance')");
  const legs = await js("[...document.querySelectorAll('#page .slider .top > span:first-child')].map((x) => x.textContent).join(' | ')");
  check(/Head rotation/.test(legs) && /Body rotation/.test(legs) && /Character size/.test(legs), "Legs & stance: " + legs); await shot("legs");
  // folding by worn
  await js("ch = { worn: { Pants: false, Skirt: true } }; setLinks(); go('Skirts & pants')");
  check(await js("!isOpen('Pants') && isOpen('Skirt')"), "pants off: folded; skirt on: open"); await shot("pants");
  await js("S('Pants').querySelector('.head').click()"); check(await js("isOpen('Pants')"), "a click opens it all the same");
  await js("(() => { const c = S('Pants').querySelector('input.hex'); c.value = 'AA3355'; c.onchange(); })()");
  check(await js("isOpen('Pants') && ch.colors.Pants[0] === 'AA3355' && ch.worn.Pants === false"), "a colour set while it is off, the section stays open");
  await js("S('Pants').querySelector('.wear').click()"); check(await js("ch.worn.Pants === true && isOpen('Pants') && S('Pants').querySelector('.item input[type=checkbox]').checked"), "put on from the title");
  await js("(() => { const c = S('Pants').querySelector('.item input[type=checkbox]'); c.click(); })()"); check(await js("ch.worn.Pants === false && !isOpen('Pants')"), "taken off inside: folds");
  await js("S('Skirt').querySelector('.head').click()"); check(await js("!isOpen('Skirt') && ch.worn.Skirt === true"), "an open one folds by hand, the item stays on");
  // an item's other sections
  await js("ch = { worn: { Jacket: false } }; setLinks(); go('Tops')"); check(await js("!isOpen('Jacket sleeves') && /not worn/.test(S('Jacket sleeves').textContent)"), "the sleeves of a jacket that is off are folded");
  await js("S('Jacket').querySelector('.wear').click()"); check(await js("isOpen('Jacket sleeves')"), "and open with it"); await shot("tops");
  // both sides under a link
  await js("ch = { worn: { RightShoe: false, LeftShoe: false } }; setLinks(); go('Shoes'); S('Right shoe').querySelector('.wear').click()");
  check(await js("ch.worn.LeftShoe === true && isOpen('Left shoe') && S('Left shoe').querySelector('.wear').checked && S('Left shoe').querySelector('.wear').disabled"), "a linked left shoe goes on with the right one");
  // choosing an item puts it on, and its box says so
  const never = await js("(() => { ch = {}; setLinks(); const p = menu().find((p) => p.rows.flat().some((n) => tabs[n] && tabs[n].switch && !tabs[n].family && !worn(tabs[n]) && tabs[n].count > 3)); const n = p.rows.flat().find((n) => tabs[n] && tabs[n].switch && !tabs[n].family && !worn(tabs[n]) && tabs[n].count > 3); showPage(p); const i = controls[n].querySelector('input[type=number]'); i.value = 3; i.oninput(); return n + ' ' + controls[n].querySelector('input[type=checkbox]').checked; })()");
  check(/true$/.test(never), "choosing a number puts the item on and ticks its box: " + never);
  // page tabs
  await js("go('Skin, face & chest')"); const tabsOf = await js("[...document.querySelectorAll('.subtabs button')].map((b) => b.textContent).join()");
  check(tabsOf === "Skin,Face & head,Chest" && await js("!S('Skin').hidden && S('Nipples').hidden && !S('Paint').hidden && !S('Overlay').hidden"), "page tabs: " + tabsOf); await shot("skin");
  await js("[...document.querySelectorAll('.subtabs button')][1].click()"); check(await js("S('Skin').hidden && !S('Face shape').hidden"), "another tab shows its sections");
  await js("go('Eyes'); go('Skin, face & chest')"); check(await js("!S('Face shape').hidden"), "the page comes back on the tab it was left on");
  // search
  let f = await js("find('head rotation')"); check(f[0] === "Head" && await js("document.querySelectorAll('#page .sec')[0].querySelectorAll('.slider').length === 1"), "search 'head rotation': " + f); await shot("search");
  f = await js("find('pants')"); check(f[0] === "Pants", "search 'pants': " + f);
  f = await js("find('iris rotation')"); check(f.every((t) => /highlight/i.test(t)), "search 'iris rotation': " + (f.join() || "nothing"));
  f = await js("find('paint')"); check(f.includes("Paint"), "search 'paint': " + f);
  f = await js("find('pattern')"); check(f.includes("Patterns"), "search 'pattern': " + f);
  f = await js("find('qqq')"); check(!f.length && await js("/Nothing found/.test($('page').textContent)"), "nothing found says so");
  await js("find('neck length'); (() => { const r = document.querySelector('#page .slider input'); r.value = 33; r.oninput(); })()"); check(await js("ch.sliders.NeckLength === 33"), "a control works in the results");
  await js("showPage(page)"); check(await js("$('title').textContent === 'Search' && $('search').value === 'neck length'"), "a redraw keeps the results");
  await js("document.querySelector('.crumb').click()"); check(await js("$('search').value === '' && page.label === 'Skin, face & chest' && !S('Head and neck').hidden"), "the path over a result goes to its page and tab");
  await js("find('skirt'); $('header').querySelectorAll('button')[0].click()"); check(await js("page.label === 'Pose' && $('search').value === ''"), "a page button leaves the search");
  // the chest check: once after a drag; a new character stops a playback
  const n = await js("(async () => { let n = 0; const was = call; call = (m) => { if (m.request && m.request.op === 'shown' && m.request.paths[0] === RELEASE.path) n++; return was(m); }; for (let i = 0; i < 40; i++) changed('Skirt', () => 0); await new Promise((r) => setTimeout(r, 400)); call = was; return n; })()");
  check(n === 1, "40 steps of a drag ask for the chest once: " + n);
  check(await js("(() => { playInput(RELEASE.play); const on = inputPlay !== null; ch = {}; setLinks(); return on && inputPlay === null; })()"), "another character stops the sway");
  if (/Asset/.test(html)) {
    const tree = (q) => js(`(() => { const i = $("treeFind"); i.value = ${JSON.stringify(q)}; i.oninput(); return [...document.querySelectorAll("#tree > details > details > details > summary")].map((s) => s.firstChild.textContent).join(" | "); })()`);
    const before = await js("[...document.querySelectorAll('#tree details[open]')].map((d) => d.dataset.key).join()"), all = (await tree("")).split(" | ").length, l = await tree("sweater");
    check(l && l.split(" | ").every((x) => /sweater/i.test(x)) && l.split(" | ").length < all, "the tree's search: " + l);
    await tree(""); check(await js("[...document.querySelectorAll('#tree details[open]')].map((d) => d.dataset.key).join()") === before, "and back as it was");
    await js("selectItem('base', 'Skirt', packItems('base', 'Skirt')[2])"); for (let i = 0; i < 80 && !(await js("!!$('piecesBox')")); i++) await sleep(250);
    await shot("details", "#details .box");
    check(await js("(() => { const b = [...document.querySelectorAll('#details > .box')].find((x) => x.firstElementChild.textContent === 'Parts'); b.firstElementChild.click(); return b.classList.contains('folded'); })()"), "a block of the item panel folds");
    await js("showDetails()"); check(await js("[...document.querySelectorAll('#details > .box')].find((x) => x.firstElementChild.textContent === 'Parts').classList.contains('folded')"), "and stays folded when the panel is made again");
  }
  console.log(`${count - bad} ok of ${count}`); proc.kill(); process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(2); });
