// Character controls shared by the editor and the asset editor (build.py puts this file into both pages).
// Needs from the page: ch, info, render(), composite(), isClothing(name), alphaOf, $(), fitZoom(); the page's
// #header, #title and #page elements.
// ---------------------------------------------------------------- links
// A link (KKL's link switch, listed in the pack's menu) joins pairs: while it is on, the second of each pair follows
// the first and its controls are dimmed. On load a link starts on when its pairs already match (as KKL does).
let links = {}, linkOn = {}, leaderOf = {}, controls = {};
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
// settings shown with a slider but kept under a name of their own (a body part shown or hidden)
function ownedSettings(n) { return [...new Set((info.slider_settings || []).filter((s) => s.slider === n && s.owner !== n).map((s) => s.owner))]; }
function sideState(n) {
  if (sliders[n]) return { s: (ch.sliders || {})[n], st: (ch.settings || {})[n], more: ownedSettings(n).map((o) => (ch.settings || {})[o]) };
  return { o: (ch.options || {})[n], w: (ch.worn || {})[n], c: (ch.colors || {})[n], st: (ch.settings || {})[n] };
}
// Add-on items for one side: "tab:option" -> the same item for the other side ({tab, option}) when the pack pairs
// them (report items' "pair": a left shoe copied from a right one), else null (an add-on item with no other side).
// The page fills it from a stack report (setPairs); KKL's own items pair by number.
let sidePair = {};
function setPairs(items) {
  sidePair = {};
  const byId = {}; for (const it of items || []) byId[it.id] = it;
  for (const it of items || []) { const o = it.pair && byId[it.pair]; sidePair[it.tab + ":" + it.option] = o ? { tab: o.tab, option: o.option } : null; }
}
// a's option as b's: its pair's, the same number for the pack's own items, undefined when b has no such item
function otherSide(a, b, o) {
  if (o === undefined || !((a + ":" + o) in sidePair)) return o;
  const p = sidePair[a + ":" + o];
  return p && p.tab === b ? p.option : undefined;
}
// b's state as it should be when it follows a
function followState(a, b) {
  const st = sideState(a);
  if (st.o !== undefined) { const o = otherSide(a, b, st.o); if (o === undefined) return null; st.o = o; }
  return st;
}
function setLinks() {
  // (another character on the page: its chest is looked at anew, and a playback for the one before stops)
  if (inputPlay) { clearInterval(inputPlay); inputPlay = null; }
  releaseOpen = null; checkRelease();
  linkOn = {};
  for (const l of Object.values(links)) linkOn[l.name] = l.pairs.every(([a, b]) => same(followState(a, b), sideState(b)));
}
function follower(n) { const f = leaderOf[n]; return f && linkOn[f.link] ? f : null; }
// copy a leader's state to its followers whose link is on; returns the names that changed
function mirror(n) {
  const out = [];
  for (const l of Object.values(links)) {
    if (!linkOn[l.name]) continue;
    for (const [a, b] of l.pairs) {
      if (a !== n) continue;
      if (sliders[a]) { const v = (ch.sliders || {})[a]; if (v === undefined) delete (ch.sliders || {})[b]; else (ch.sliders ||= {})[b] = v;
        const st = (ch.settings || {})[a]; if (st === undefined) delete (ch.settings || {})[b]; else (ch.settings ||= {})[b] = { ...st };
        const theirs = ownedSettings(b);
        ownedSettings(a).forEach((o, i) => { const v = (ch.settings || {})[o];
          if (!theirs[i]) return;
          if (v === undefined) delete (ch.settings || {})[theirs[i]]; else (ch.settings ||= {})[theirs[i]] = { ...v }; }); }
      else {
        // an add-on item with no other side: the other side keeps what it has
        if ((ch.options || {})[a] !== undefined && otherSide(a, b, ch.options[a]) === undefined) continue;
        for (const k of ["options", "worn", "colors", "settings"]) {
          let v = (ch[k] || {})[a];
          if (k === "options" && v !== undefined) v = otherSide(a, b, v);
          if (v === undefined) { if (ch[k]) delete ch[k][b]; } else (ch[k] ||= {})[b] = JSON.parse(JSON.stringify(v));
        }
        if (a in alphaOf) alphaOf[b] = alphaOf[a];
      }
      out.push(b);
    }
  }
  return out;
}
// after a change to `n`: followers copy it, their controls are redrawn
function changed(n, redraw) {
  for (const b of mirror(n)) refresh(b);
  updateSections();
  (redraw || render)();
  checkRelease();
}
function refresh(n) {
  const old = controls[n];
  if (old && old.isConnected) old.replaceWith(control(n));
}

function linkControl(l) {
  const d = el("div", "item link"), lab = el("label", "name"), cb = el("input");
  cb.type = "checkbox"; cb.checked = !!linkOn[l.name];
  cb.title = "Link: " + l.pairs.map(([a, b]) => `${label(b, b)} follows ${label(a, a)}`).join(", ");
  cb.onchange = () => {
    linkOn[l.name] = cb.checked;
    if (cb.checked) l.pairs.forEach(([a]) => mirror(a));
    l.pairs.forEach(([a, b]) => { refresh(a); refresh(b); });
    updateSections(); render();
  };
  lab.append(cb, el("span", "", "⇄ " + (l.label || "Link")));
  d.append(lab);
  return d;
}

// ---------------------------------------------------------------- pack data
let flagSets = {}, tabs = {}, sliders = {}, families = {}, familyOfSlider = {}, labels = {}, page = null;
// custom items' names by tab and option (Load items…)
const itemLabels = {};
const label = (n, fb) => labels[n] || fb;
const selected = {};
// ---------------------------------------------------------------- opening packs
// The pages hold no pack. One button opens any .ukpack files, several at once and in any order: a base pack (the art and
// rules; "UKIPACK...", usually gzipped) starts the engine, add-ons ("UKIADD...") go on top of it.
// Needs from the page: openAddons([{pack, files}]) -> true when they went on without problems.
let baseWait = null, addonsWaiting = [];   // add-on files opened before any base pack: on as soon as there is one
function noPack(why) {
  // (nothing else on the bar works without a pack)
  $("bar").querySelectorAll("button, input:not([type=file]), select").forEach((b) => b.disabled = b.id !== "openPack");
  if ($("addPack")) $("addPack").disabled = true;
  const b = document.createElement("button"); b.textContent = "Open packs (.ukpack)…"; b.onclick = () => $("packFile").click();
  $("status").textContent = (why || "No pack open. Open the base pack, alone or together with add-on packs.") + " ";
  $("status").append(b);
}
function baseOpened() {
  $("bar").querySelectorAll("button, input, select").forEach((b) => b.disabled = false);
  if ($("addPack")) $("addPack").disabled = false;
  if (baseWait) baseWait(null);
}
function baseFailed(error) { noPack(error); if (baseWait) baseWait(error); }
async function packKind(bytes) {
  let head = bytes.subarray(0, 8);
  if (head[0] === 0x1f && head[1] === 0x8b) {
    try { const r = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip")).getReader(); head = (await r.read()).value || head; r.cancel().catch(() => {}); } catch (e) { return null; }
  }
  const s = String.fromCharCode(...head.subarray(0, 8));
  return s.startsWith("UKIPACK") ? "base" : s.startsWith("UKIADD") ? "addon" : null;
}
async function openPackFiles(files) {
  const bases = [], notes = [];
  for (const f of files) {
    const bytes = new Uint8Array(await f.arrayBuffer()), kind = await packKind(bytes);
    if (kind === "base") bases.push({ name: f.name, bytes });
    else if (kind === "addon") addonsWaiting.push({ name: f.name, bytes });
    else notes.push(`${f.name} is not a UKi pack`);
  }
  if (bases.length && !info) {
    const b = bases.shift();
    $("status").textContent = "Opening " + b.name + "…";
    const error = await new Promise((res) => { baseWait = res; worker.postMessage({ type: "init", wasm: b64(UKI_WASM_B64), pack: b.bytes }); });
    baseWait = null;
    if (error) { noPack(`${b.name}: ${error}`); return; }
  }
  for (const b of bases) notes.push(`${b.name} not opened: a base pack is open already (reload the page to use another one)`);
  if (!info) {
    if (addonsWaiting.length) notes.push(`${addonsWaiting.map((a) => a.name).join(", ")}: add-on, waiting for the base pack. Open the base pack too`);
    noPack(notes.join(". ") + "."); return;
  }
  const list = [];
  for (const a of addonsWaiting.splice(0)) {
    let s = ""; for (let i = 0; i < a.bytes.length; i += 0x8000) s += String.fromCharCode(...a.bytes.subarray(i, i + 0x8000));
    const u = await call({ type: "asset", request: { op: "unpack", packed: btoa(s) } });
    // art that uses shapes the base pack does not have: not opened, saving it again would lose that art
    const lost = u.error ? [] : u.answer.errors || [];
    if (u.error) notes.push(`${a.name}: ${u.error}`);
    else if (lost.length) notes.push(`${a.name} not opened, it needs another base pack (${lost.length} drawings do not fit this one: ${lost[0]})`);
    else list.push(u.answer);
  }
  const ok = !list.length || await openAddons(list);
  // (a stacking problem stays on the status line, with these after it)
  if (notes.length) $("status").textContent = (ok ? "" : $("status").textContent + ". ") + notes.join(". ");
}
$("openPack").onclick = () => $("packFile").click();
$("packFile").onchange = () => { const files = [...$("packFile").files]; $("packFile").value = ""; if (files.length) return openPackFiles(files); };

function boot() {
  info.tabs.forEach((t) => tabs[t.name] = t);
  familyTabs();
  info.sliders.forEach((s) => sliders[s.name] = s);
  (info.flags || []).forEach((f) => flagSets[f.name] = f);
  info.accessories.forEach((f) => { families[f.name] = f; f.sliders.forEach((s) => familyOfSlider[s.name] = f.name); });
  (info.menu || []).forEach((p) => (p.rows || []).forEach((r, i) => r.forEach((n, k) => { const l = ((p.labels || [])[i] || [])[k]; if (l) labels[n] = l; })));
  (info.menu || []).forEach((p) => (p.links || []).forEach((l) => { links[l.name] = l; l.pairs.forEach(([a, b]) => leaderOf[b] = { link: l.name, leader: a }); }));
  // named items already in the pack: their names and other sides
  for (const it of info.items || []) if (it.label) (itemLabels[it.tab] ||= {})[it.option] = it.label;
  setPairs(info.items);
  setLinks();
  buildHeader();
  $("status").textContent = `${info.tabs.length} items, ${info.sliders.length} sliders`;
  fitZoom();
}

function menu() {
  if (info.menu && info.menu.length) return info.menu;
  // a pack without a menu: one page per category
  const cats = [...new Set([...info.tabs, ...info.sliders].map((x) => x.category))];
  return cats.map((c) => ({ name: c, label: c, color: "666666", row: 1, rows: [[...info.tabs, ...info.sliders].filter((x) => x.category === c).map((x) => x.name)] }));
}

function buildHeader() {
  const h = $("header"); h.innerHTML = "";
  const pages = menu();
  for (const r of [...new Set(pages.map((p) => p.row))].sort()) {
    const row = el("div", "hrow");
    for (const p of pages.filter((p) => p.row === r)) {
      const b = el("button", "", p.label); b.style.background = "#" + p.color;
      b.onclick = () => { clearSearch(); showPage(p); }; p._btn = b; row.append(b);
    }
    h.append(row);
  }
  // Patterns: a page of its own after the pack's (pattern layers on any item)
  const lastRow = h.lastElementChild;
  if (lastRow) { const b = el("button", "", PATTERN_PAGE.label); b.style.background = "#" + PATTERN_PAGE.color; b.onclick = () => { clearSearch(); showPage(PATTERN_PAGE); }; PATTERN_PAGE._btn = b; lastRow.append(b); }
  h.append(searchBox());
  showPage(pages[0]);
}

function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }

// controls that only feed KKL's animations (the automatic expression cycle, breathing) and never change a single
// picture: left off the pages (a character may still carry their values)
const NO_PICTURE = new Set(["MouthOutline",
  // (in KKL it only moves the area that takes clicks)
  "AnimalEars.overHat",
  "ExpressionSituation", "Breath", "Arousal", "TearAmount",
  // where the whole character stands: the game's own business, UKi draws her in place
  "X", "BodyY", "Jump"]);

function showPage(p) {
  if (!p) return;
  if (p !== page) clearSearch();
  if (page && page._btn) page._btn.classList.remove("on");
  page = p;
  shownSections = [];
  const box = $("page"); box.innerHTML = "";
  if (searchFor) { $("title").textContent = "Search"; $("title").style.color = ""; box.append(searchResults()); return; }
  p._btn && p._btn.classList.add("on");
  $("title").textContent = p.label; $("title").style.color = "#" + p.color;
  if (p.special === "patterns") { box.append(patternsPage()); return; }
  const list = pageSections(p), names = [...new Set(list.map((s) => s.tab).filter(Boolean))];
  if (names.length > 1) {
    if (!names.includes(p._tab)) p._tab = names[0];
    const bar = el("div", "subtabs");
    for (const n of names) {
      const b = el("button", n === p._tab ? "on" : "", n);
      b.onclick = () => { p._tab = n; showPage(p); box.scrollTop = 0; };
      bar.append(b);
    }
    box.append(bar);
  }
  // (every tab's sections are on the page, the other tabs' only hidden)
  for (const s of list) { const d = sectionBox(s); if (!d) continue; d.hidden = names.length > 1 && !!s.tab && s.tab !== p._tab; box.append(d); }
}

// ---------------------------------------------------------------- sections, and the search over them
// A page is a list of titled sections (the pack's menu: one per row), some pages with tabs of their own. The section of
// an item that is not worn is folded; a click on its title opens it all the same, until the item goes on or off again.
let shownSections = [], searchFor = "";
const foldedBy = new Map();   // section -> { open, worn }: folded or opened by hand while the item was (not) worn
(function sectionStyle() {
  const st = document.createElement("style");
  st.textContent = `#header .search { width: 100%; background: #0c0c0c; color: var(--text); border: 1px solid #555; border-radius: 4px; padding: 6px 10px; font: inherit; }
  .subtabs { display: flex; flex-wrap: wrap; gap: 2px; border-bottom: 2px solid #555; margin-bottom: 10px; }
  .subtabs button { border: 1px solid #444; border-bottom: 0; border-radius: 6px 6px 0 0; padding: 6px 14px; background: #1b1b1b; color: var(--dim); }
  .subtabs button.on { background: #555; color: #fff; font-weight: 600; }
  .sec { border: 1px solid #444; border-left: 4px solid var(--sec, #666); border-radius: 5px; margin-bottom: 14px; background: var(--panel); }
  .sec[hidden], .sec > .body[hidden] { display: none; }
  .sec > .head { display: flex; align-items: center; gap: 8px; padding: 6px 10px; background: #2b2b2b; border-radius: 0 4px 4px 0; cursor: pointer; user-select: none; }
  .sec > .head:hover { background: #363636; }
  .sec > .head .fold { width: 12px; color: var(--dim); }
  .sec > .head .ttl { font-weight: 700; font-size: 15px; }
  .sec > .head .state { margin-left: auto; }
  .sec > .body { display: flex; flex-wrap: wrap; gap: 10px 18px; padding: 10px; }
  .sec > .body > .item > .box { border-top: 1px solid var(--line); padding-top: 6px; }
  .crumb { background: none; border: 0; padding: 2px 0; color: var(--dim); cursor: pointer; text-decoration: underline; }`;
  document.head.append(st);
})();

function pageSections(p) {
  const out = [];
  (p.rows || []).forEach((names, i) => {
    const s = (p.sections || [])[i] || {};
    const first = names.find((n) => !links[n] && !NO_PICTURE.has(n)) || names[0];
    out.push({ page: p, names, title: s.title || label(first, readable(first)), tab: s.tab || "", item: s.item || "" });
    // the skin's own lists, a section each
    if (info.skin_tab && names.includes(info.skin_tab)) {
      const more = (title, make, words) => out.push({ page: p, names: [], title, tab: s.tab || "", item: "", make, words });
      if ((info.body_parts || []).length) more("Body part colours", partColorsControl, "skin colour arm leg hand head");
      more("Paint", paintControl, "skin paint gradient colour");
      more("Overlay", overlayControl, "overlay colour whole character silhouette night");
    }
  });
  return out;
}
// the items a section is about: folded while none of them is worn ([] = never folded by itself)
const sectionItems = (s) => (s.item ? [s.item] : s.names).filter((n) => tabs[n] && !tabs[n].family && tabs[n].switch);
const sectionWorn = (s) => { const l = sectionItems(s); return !l.length || l.some((n) => worn(tabs[n])); };
const sectionKey = (s) => s.page.name + "/" + s.tab + "/" + s.title;
function sectionOpen(s) {
  const w = sectionWorn(s), k = sectionKey(s), by = foldedBy.get(k);
  if (by && by.worn !== w) foldedBy.delete(k);
  return by && by.worn === w ? by.open : w;
}

// a section as an element (null: nothing to show); only: the controls to show, for search results, which are always open
function sectionBox(s, only) {
  const body = el("div", "body");
  if (s.make) body.append(s.make());
  for (const n of only || s.names) {
    if (n === EFFECTS) { if ((info.effects || []).length) body.append(effectsControl()); }
    else if (families[n]) body.append(copiesControl(n));
    else if (links[n]) body.append(linkControl(links[n]));
    else if (NO_PICTURE.has(n)) continue;
    else if (flagSets[n]) body.append(flagControl(flagSets[n]));
    else if (tabs[n] || sliders[n]) body.append(control(n));
    else {
      const [f, sl] = n.includes(":") ? n.split(":") : [familyOfSlider[n], n];
      const c = families[f] ? copySlider(f, sl, n) : null; if (c) body.append(c);
    }
  }
  if (!body.children.length) return null;
  const d = el("div", "sec"), head = el("div", "head"), fold = el("span", "fold"), state = el("span", "dim state");
  d.style.setProperty("--sec", "#" + s.page.color); d.dataset.title = s.title;
  head.append(fold, el("span", "ttl", s.title));
  // the section's own items go on and off here too, without opening it (a follower goes with its leader)
  const own = s.item ? [] : sectionItems(s), wear = own.length ? el("input") : null;
  if (wear) {
    wear.type = "checkbox"; wear.className = "wear"; wear.title = "Worn";
    wear.onclick = (e) => e.stopPropagation();
    wear.onchange = () => {
      for (const n of own.filter((n) => !follower(n))) { (ch.worn ||= {})[n] = wear.checked; changed(n); refresh(n); }
    };
    head.append(wear);
  }
  head.append(state);
  const show = () => {
    const w = sectionWorn(s), open = !!only || sectionOpen(s);
    body.hidden = !open; fold.textContent = open ? "▾" : "▸"; head.title = open ? "Click to fold" : "Click to open";
    if (wear) { wear.checked = w; wear.disabled = own.every((n) => follower(n)); }
    state.textContent = w ? "" : s.item ? label(s.item, s.item) + " not worn" : "not worn";
  };
  if (!only) head.onclick = () => { foldedBy.set(sectionKey(s), { open: body.hidden, worn: sectionWorn(s) }); show(); };
  d.append(head, body); show();
  shownSections.push(show);
  return d;
}
function updateSections() { shownSections.forEach((f) => f()); }

// Search: every word typed must be in a control's name, its choices' names, or its section, tab or page
function searchBox() {
  const i = el("input", "search"); i.type = "search"; i.id = "search"; i.value = searchFor; i.autocomplete = "off";
  i.placeholder = "Search the controls: head rotation, sleeve, iris…";
  i.oninput = () => { searchFor = i.value.trim().toLowerCase(); showPage(page); $("page").scrollTop = 0; };
  i.onkeydown = (e) => { if (e.key === "Escape") { e.preventDefault(); clearSearch(); showPage(page); } };
  return i;
}
function clearSearch() { searchFor = ""; if ($("search")) $("search").value = ""; }
function controlWords(n) {
  const l = [label(n, readable(n.split(":").pop())), n];
  if (links[n]) l.push("link");
  for (const x of info.slider_settings || []) if (x.slider === n) l.push(x.label);
  for (const x of (tabs[n] || {}).settings || []) if (x.values.length > 1 && !NO_PICTURE.has(n + "." + x.field)) l.push(settingLabel(x.field));
  if (n === info.tan_tab) l.push("tan lines");
  return l.join(" ").toLowerCase();
}
const SEARCH_MOST = 25;   // sections shown at once
function searchResults() {
  const words = searchFor.split(/\s+/), found = [], box = el("div");
  const has = (text, l) => l.every((w) => text.includes(w));
  for (const p of [...menu(), PATTERN_PAGE]) {
    for (const s of p.special ? [{ page: p, names: [], title: p.label, tab: "", item: "", make: patternsPage, words: "pattern tile layer texture" }] : pageSections(p)) {
      const title = s.title.toLowerCase(), place = `${p.label} ${s.tab} ${s.title}`.toLowerCase();
      const names = s.names.filter((n) => !NO_PICTURE.has(n));
      const hits = names.map((n) => [n, controlWords(n)]).filter(([, t]) => words.some((w) => t.includes(w)) && has(t + " " + place, words));
      // the best first: controls named by every word, then sections, then the rest
      if (hits.some(([, t]) => has(t, words))) found.push([has(title, words) ? 0 : 1, s, has(title, words) ? names : hits.map((h) => h[0])]);
      else if (has(title + " " + (s.words || ""), words)) found.push([2, s, names]);
      else if (hits.length) found.push([3, s, hits.map((h) => h[0])]);
      else if (has(place, words)) found.push([4, s, names]);
    }
  }
  found.sort((a, b) => a[0] - b[0]);
  let n = 0;
  for (const [, s, names] of found) {
    if (n >= SEARCH_MOST) break;
    const d = sectionBox(s, names); if (!d) continue;
    const c = el("button", "crumb", [s.page.label, s.tab].filter(Boolean).join(" › ") + " ›"); c.title = "Go to this page";
    c.onclick = () => { if (s.tab) s.page._tab = s.tab; foldedBy.set(sectionKey(s), { open: true, worn: sectionWorn(s) }); clearSearch(); showPage(s.page);
      const at = [...$("page").querySelectorAll(".sec")].find((x) => x.dataset.title === s.title); if (at) at.scrollIntoView({ block: "start" }); };
    box.append(c, d); n++;
  }
  if (!n) box.append(el("div", "dim", "Nothing found. An accessory's sliders are there only while one is worn."));
  else if (found.length > SEARCH_MOST) box.append(el("div", "dim", `The first ${SEARCH_MOST} sections of ${found.length}: type more to narrow it down.`));
  return box;
}

// ---------------------------------------------------------------- an item
// the control of a tab or pack slider (kept by name, so a link can redraw a follower's)
function control(n) {
  let c;
  if (tabs[n]) c = tabControl(tabs[n]);
  else { const s = sliders[n]; c = sliderControl(n, s.range, s.default, () => (ch.sliders || {})[n] ?? s.default, (v) => { (ch.sliders ||= {})[n] = v; }, () => changed(n)); sliderSettings(n, c); }
  if (follower(n)) { c.classList.add("follows"); c.title = `Follows ${label(follower(n).leader, follower(n).leader)} (link on)`; }
  controls[n] = c;
  return c;
}

function worn(t) {
  if (ch.worn && t.name in ch.worn) return ch.worn[t.name];
  const o = (ch.options || {})[t.name] ?? t.default;
  return o !== t.default || t.worn;
}

function tabControl(t) {
  const d = el("div", "item");
  const name = el("div", "name"); name.append(el("span", "", label(t.name, t.label || t.name)));
  let on = null;
  if (t.switch) {
    const cb = on = el("input"); cb.type = "checkbox"; cb.checked = worn(t); cb.title = "Worn";
    cb.onchange = () => { (ch.worn ||= {})[t.name] = cb.checked; changed(t.name); };
    name.append(cb);
  }
  d.append(name);
  if (t.count > 1) {
    // shown from 1 (option 0 = "1 of N")
    const line = el("div", "line"), n = el("input"); n.type = "number"; n.min = 1; n.max = lastOf(t.name, t.count);
    n.value = ((ch.options || {})[t.name] ?? t.default) + 1;
    // a custom item's name next to its number (follows the number)
    const nameOf = el("span", "");
    const showName = () => { nameOf.textContent = (itemLabels[t.name] || {})[(ch.options || {})[t.name] ?? t.default] || ""; };
    showName();
    n.oninput = () => {
      const from = (ch.options || {})[t.name] ?? t.default, v = choosable(t.name, parseInt(n.value || "1", 10) - 1, from, t.count);
      if (n.value && v !== parseInt(n.value, 10) - 1 && alternatesOf(t.name).length) n.value = v + 1;
      (ch.options ||= {})[t.name] = v;
      if (t.switch && !(ch.worn && t.name in ch.worn)) (ch.worn ||= {})[t.name] = true; // choosing an item puts it on
      if (on) on.checked = worn(t);
      showName();
      keepOpen(t.part_of || t.name);
      changed(t.name);
      d.querySelectorAll(".colors").forEach((l) => l.refill && l.refill());
      d.querySelectorAll(".swatch").forEach((b) => b.refresh && b.refresh());
    };
    const pick = el("button", "pickbtn", "▦"); pick.title = "Show every item of this tab as pictures";
    pick.onclick = (e) => { e.stopPropagation(); openPicker(t, pick, (o) => { n.value = o + 1; n.oninput(); }); };
    line.append(n, el("span", "dim", "of " + lastOf(t.name, t.count)), pick, nameOf);
    d.append(line);
  }
  {
    // a swatch per colour of the item worn (add-on items can have more than the tab's own): made again when another
    // item has another number of them, or names for them
    const line = el("div", "line"), option = () => (ch.options || {})[t.name] ?? t.default; line.style.flexWrap = "wrap";
    let made = null;
    const fill = () => {
      const n = colorCount(t, option()), names = colorNames(t.name, option()), key = n + "|" + names.join("|"); if (key === made) return;
      made = key; line.replaceChildren(); line.hidden = !n;
      for (let i = 0; i < n; i++) line.append(colorControl(() => (ch.colors || {})[t.name], (a) => { (ch.colors ||= {})[t.name] = a; }, i, () => changed(t.name), () => ((t.default_colors || [])[option()] || [])[i], names[i]));
      if (t.name === "Hair" && n) line.append(...hairMatchButtons());
    };
    line.refill = fill; line.className += " colors"; fill(); d.append(line);
  }
  for (const s of t.settings) {
    if (NO_PICTURE.has(t.name + "." + s.field)) continue;
    if (s.values.length < 2) continue;
    if ((info.slider_settings || []).some((x) => x.owner === t.name && x.field === s.field)) continue; // listed with names (sliderSettings)
    const op = (OPENNESS[t.name] || {})[s.field];
    if (op === null) continue; // a click state KKL never draws
    if (op) {
      // how far the item is opened: KKL's click steps (each click opens it one step more)
      const get = () => ((ch.settings || {})[t.name] || {})[s.field] ?? s.default;
      const line = el("div", "line opens"); line.style.display = "block";
      line.refill = () => {
        const most = op[1](t.name);
        line.replaceChildren(); line.hidden = !most;
        if (most) line.append(sliderControl(op[0], most, s.default, () => Math.min(get(), most), (v) => { ((ch.settings ||= {})[t.name] ||= {})[s.field] = v; }, () => changed(t.name)));
      };
      line.refill(); d.append(line);
      continue;
    }
    const line = el("div", "line"), cur = () => ((ch.settings || {})[t.name] || {})[s.field] ?? s.default;
    const put = (v) => { ((ch.settings ||= {})[t.name] ||= {})[s.field] = v; changed(t.name); };
    const name = settingLabel(s.field).replace(/^./, (x) => x.toUpperCase());
    if (s.values.length === 2) {
      // an on / off setting: a checkbox. A flip is on when the item is turned the other way from its usual side
      // (KKL's numbers differ per item); others are on at the higher value
      const [lo, hi] = [...s.values].sort((a, b) => a - b), flip = /flip|reversal/i.test(s.field);
      const on = flip ? s.values.find((v) => v !== s.default) : hi, off = flip ? s.default : lo;
      const cb = el("input"); cb.type = "checkbox"; cb.checked = cur() === on;
      cb.onchange = () => put(cb.checked ? on : off);
      const lab = el("label", "check"); lab.append(cb, " " + name); line.append(lab); d.append(line);
      continue;
    }
    const sel = el("select"), layer = /layer|depth/i.test(s.field);
    s.values.forEach((v, k) => {
      const end = layer && k === 0 ? " (back)" : layer && k === s.values.length - 1 ? " (front)" : "";
      const o = el("option", "", String(k + 1) + end); o.value = v; sel.append(o);
    });
    sel.value = cur();
    sel.onchange = () => put(parseInt(sel.value, 10));
    line.append(el("span", "dim", name), sel);
    // the skirt's layer is what puts tops over it or it over them (KKL Huku_YsyatuIn: Skirt _depth)
    if (t.name === "Skirt" && layer) line.append(el("span", "dim", "lower: tops go over the skirt; higher: the skirt goes over them"));
    d.append(line);
  }
  sliderSettings(t.name, d);
  if (t.name === info.tan_tab) d.append(tanLinesControl());
  if (isClothing(t.name)) {
    // this item's layer: opacity only re-blends the layers, no new picture
    // opacity is the item's own even when a link makes it follow another (the slider stays usable)
    const op = sliderControl("Opacity", 100, 100, () => alphaOf[t.name] ?? 100, (v) => { alphaOf[t.name] = v; }, () => changed(t.name, composite));
    op.classList.add("own");
    d.append(op);
  }
  return d;
}

// an option that is a set of switches (tears, emotion marks): a box per switch; a switch that plays (a tear running,
// a breath puff) gets a slider for the frame shown
function flagControl(f) {
  const box = el("div", "box");
  const val = () => (ch.options || {})[f.name] ?? 0;
  box.append(el("div", "dim", label(f.name, readable(f.name))));
  const grid = el("div", "line"); grid.style.flexWrap = "wrap"; grid.style.gap = "4px 14px";
  f.bits.forEach((bit, i) => {
    const on = (val() >> i) & 1;
    const l = el("label", "line"), cb = el("input"); cb.type = "checkbox"; cb.checked = !!on;
    cb.onchange = () => { (ch.options ||= {})[f.name] = cb.checked ? val() | (1 << i) : val() & ~(1 << i); box.replaceWith(flagControl(f)); render(); };
    l.append(cb, el("span", "", bit.label)); grid.append(l);
  });
  box.append(grid);
  if (f.flip) {
    // the whole set mirrored (the marks on the other side of the face)
    const l = el("label", "line"), cb = el("input"); cb.type = "checkbox";
    cb.checked = !!(((ch.settings || {})[f.name] || {}).flip);
    cb.onchange = () => { ((ch.settings ||= {})[f.name] ||= {}).flip = cb.checked ? 1 : 0; render(); };
    l.append(cb, el("span", "", "Mirrored")); box.append(l);
  }
  f.bits.forEach((bit, i) => {
    if (!((val() >> i) & 1) || !bit.frame) return;
    const s = bit.frame;
    box.append(sliderControl(bit.label + " frame", s.range, s.default, () => (ch.sliders || {})[s.slider] ?? s.default, (v) => { (ch.sliders ||= {})[s.slider] = v; }));
  });
  return box;
}

// a colour over the whole character (ch.overlay: {mode, color, amount})
const OVERLAY_MODES = [["", "None"], ["mix", "Colour over her"], ["dim", "Coloured and dimmed"], ["light", "Light added"], ["invert", "Inverted"]];
function overlayControl() {
  const box = el("div", "box"), line = el("div", "line"), sel = el("select"), o = ch.overlay;
  box.append(el("div", "dim", "Overlay: one colour over the whole character, clothes and outlines too (a silhouette, night, a flash)"));
  for (const [v, l] of OVERLAY_MODES) { const x = el("option", "", l); x.value = v; sel.append(x); }
  sel.value = o ? o.mode || "mix" : "";
  sel.onchange = () => { if (sel.value) ch.overlay = { color: "203080", amount: 50, ...ch.overlay, mode: sel.value }; else delete ch.overlay; box.replaceWith(overlayControl()); render(); };
  line.append(sel); box.append(line);
  if (!o) return box;
  const c = el("input"); c.type = "color"; c.value = "#" + (o.color || "203080").slice(0, 6);
  c.oninput = () => { o.color = c.value.slice(1).toUpperCase(); render(); };
  line.append(colorPicker(c), hexField(c));
  box.append(sliderControl("Amount", 100, 100, () => o.amount ?? 100, (v) => { o.amount = v; }, () => render()));
  return box;
}

// ---------------------------------------------------------------- effects (tears, sparkles, emotion marks, a pack's own)
// a list like the accessories': added from a dropdown, any number at once; each has its place, frame and size.
// ch.effects: [{effect, place, sides, x, y, scale, angle, frame, opacity, behind, colors}], what is left out = its default
const EFFECTS = "Effects";
let effectSel = 0, effectPlay = null;
const effectDef = (id) => (info.effects || []).find((e) => e.id === id);
const effectName = (id) => (effectDef(id) || { label: `${id} (pack not open)` }).label;
// a character saved with the older switches: they become entries of the list
function oldEffects(c) {
  const used = (info.effects || []).filter((e) => e.old), add = [];
  for (const e of used) {
    const o = e.old, f = (c.sliders || {})[o.slider];
    if (!(((c.options || {})[o.option] || 0) >> o.bit & 1)) continue;
    const u = { effect: e.id };
    if (f != null) u.frame = f + 1;
    if (o.flip && ((c.settings || {})[o.flip[0]] || {})[o.flip[1]] === 1) u.sides = 2;
    add.push(u);
  }
  for (const { old: o } of used) {
    if (c.options) delete c.options[o.option];
    if (c.sliders) delete c.sliders[o.slider];
    if (o.flip && (c.settings || {})[o.flip[0]]) delete c.settings[o.flip[0]][o.flip[1]];
  }
  if (add.length) c.effects = [...add, ...(c.effects || [])];
}
// every effect in a dropdown, by pack
function effectPicker(first) {
  const s = el("select"), groups = {};
  if (first) { const o = el("option", "", first); o.value = ""; s.append(o); }
  for (const e of info.effects || []) {
    const pack = e.id.split(":")[0];
    if (!groups[pack]) { groups[pack] = el("optgroup"); groups[pack].label = pack; s.append(groups[pack]); }
    const o = el("option", "", e.label); o.value = e.id; groups[pack].append(o);
  }
  return s;
}
function stopEffect() { if (effectPlay) { clearInterval(effectPlay); effectPlay = null; } }
// a slider that keeps fractions (scale) and leaves a value at its default out of the character
function effectSlider(u, key, name, min, max, step, def, after) {
  const d = el("div", "slider"), top = el("div", "top"), val = el("input"), r = el("input");
  val.type = "number"; val.step = step; val.style.width = "4.5em"; r.type = "range"; r.min = min; r.max = max; r.step = step;
  if (key === "frame") { val.min = min; val.max = max; }
  const show = () => { val.value = r.value = u[key] ?? def; };
  const set = (v) => { if (isNaN(v)) return; if (v === def) delete u[key]; else u[key] = v; (after || render)(); };
  r.oninput = () => { set(parseFloat(r.value)); val.value = r.value; };
  val.oninput = () => { let v = parseFloat(val.value); if (key === "frame") v = Math.max(min, Math.min(max, Math.round(v))); set(v); r.value = val.value; };
  r.ondblclick = () => { delete u[key]; show(); (after || render)(); };
  r.title = `${name} (double-click: default ${def})`;
  show(); d.show = show;
  top.append(el("span", "", name), val); d.append(top, r);
  return d;
}
function effectsControl() {
  stopEffect();
  const list = () => ch.effects || [], box = el("div", "item"), head = el("div", "line");
  box.id = "effects";
  const redo = () => { const b = $("effects"); if (b) b.replaceWith(effectsControl()); render(); };
  effectSel = Math.max(0, Math.min(effectSel, list().length - 1));
  head.append(el("b", "", "Effects"));
  const add = effectPicker("Add an effect…"); add.id = "effectAdd"; add.title = "Any number at once, the same one more than once too";
  add.onchange = () => { if (!add.value) return; (ch.effects ||= []).push({ effect: add.value }); effectSel = list().length - 1; redo(); };
  head.append(add);
  const u = list()[effectSel];
  if (u) {
    const pick = el("select"), del = el("button", "", "Remove"), up = el("button", "", "▲"), dn = el("button", "", "▼"); pick.id = "effectPick";
    list().forEach((x, i) => { const o = el("option", "", `#${i + 1}: ${effectName(x.effect)}`); o.value = i; pick.append(o); });
    pick.value = effectSel; pick.onchange = () => { effectSel = +pick.value; redo(); };
    del.onclick = () => { list().splice(effectSel, 1); if (!list().length) delete ch.effects; redo(); };
    const move = (by) => () => { const l = list(), to = effectSel + by; if (to < 0 || to >= l.length) return; [l[effectSel], l[to]] = [l[to], l[effectSel]]; effectSel = to; redo(); };
    up.title = "Earlier in the list (under the others at the same place)"; dn.title = "Later in the list (over the others at the same place)";
    up.onclick = move(-1); dn.onclick = move(1);
    head.append(pick, del, up, dn);
  }
  box.append(head);
  if (!u) { box.append(el("span", "dim", "None shown. Add one.")); return box; }
  const def = effectDef(u.effect);
  if (!def) { box.append(el("div", "dim", "This effect's pack is not open: open it and the effect appears.")); return box; }
  const line = el("div", "line"), at = el("select"), sd = el("select"), places = info.effect_places || [];
  line.style.flexWrap = "wrap";
  // (a pack's own effect always has a place: the one it was made for)
  const dp = places.find((p) => p.name === def.place);
  { const o = el("option", "", dp ? `Its own (${dp.label})` : "Where it belongs"); o.value = ""; at.append(o); }
  for (const p of places) { const o = el("option", "", p.label); o.value = p.name; at.append(o); }
  at.id = "effectPlace"; at.value = u.place || ""; at.title = "The body part it sits on and moves with";
  at.onchange = () => { if (at.value) u.place = at.value; else delete u.place; delete u.sides; if (!at.value && !dp) delete u.behind; redo(); };
  const p = places.find((x) => x.name === u.place) || dp, pair = p ? p.pair : def.pair;
  for (const [v, t] of pair ? [[1, "Right side"], [2, "Left side"], [0, "Both sides"]] : [[1, "As drawn"], [2, "Mirrored"], [0, "Mirrored pair"]]) { const o = el("option", "", t); o.value = v; sd.append(o); }
  const own = !p && def.pair ? 0 : 1;
  sd.value = u.sides ?? own; sd.title = "Her right or left side, or both"; sd.onchange = () => { if (+sd.value === own) delete u.sides; else u.sides = +sd.value; render(); };
  line.append(el("span", "dim", "Place"), at, sd);
  if (p) {
    const l = el("label", "line"), cb = el("input"); cb.type = "checkbox"; cb.checked = !!u.behind; l.title = "Under the body part it sits on instead of over it";
    cb.onchange = () => { if (cb.checked) u.behind = true; else delete u.behind; render(); };
    l.append(cb, el("span", "", "Behind")); line.append(l);
  }
  box.append(line);
  const row = el("div", "row");
  if (def.frames > 1) {
    const fr = effectSlider(u, "frame", `Frame (of ${def.frames})`, 1, def.frames, 1, def.frame), play = el("button", "", "▶ Play");
    fr.id = "effectFrame"; play.id = "effectPlay"; play.title = "Runs through the frames (12 a second). A game picks the frame it wants each time it draws her";
    play.onclick = () => {
      if (effectPlay) { stopEffect(); play.textContent = "▶ Play"; return; }
      play.textContent = "■ Stop";
      effectPlay = setInterval(() => { if (!box.isConnected) { stopEffect(); return; } if (busy) return; u.frame = (u.frame ?? def.frame) % def.frames + 1; fr.show(); render(); }, 83);
    };
    row.append(fr, play);
  }
  row.append(effectSlider(u, "x", "Move X", -100, 100, 1, 0), effectSlider(u, "y", "Move Y", -100, 100, 1, 0), effectSlider(u, "scale", "Size", 0.1, 4, 0.05, 1), effectSlider(u, "angle", "Turn", -180, 180, 1, 0), effectSlider(u, "opacity", "Opacity", 0, 1, 0.05, 1));
  box.append(row);
  if (def.colors.length) {
    const cl = el("div", "line colors"); cl.style.flexWrap = "wrap"; cl.append(el("span", "dim", "Colours"));
    def.colors.forEach((c, i) => { if (c) cl.append(colorControl(() => u.colors, (a) => { u.colors = a; }, i, undefined, () => c, def.color_names[i])); });
    box.append(cl);
  }
  return box;
}

const settingLabel = (f) => ({ g0: "Style", g1: "Style 2", reversal: "Flip", reversal2: "Flip 2", depth: "Depth", sen: "Outline", turn: "Turn" })[f] || f;
// openable items: click states shown as an "open" slider (name, last step); null = not drawn, left out
const OPENNESS = {
  Jacket: { open: ["Open", () => 1] },
  Shirt: { bottom: ["Open (body)", (t) => opensTo(t)[0]], top: ["Open (chest)", (t) => opensTo(t)[1]], style: null },
  Undershirt: { bottom: ["Open (body)", (t) => opensTo(t)[0]], top: ["Open (chest)", (t) => opensTo(t)[1]] },
  Sweater: { bottom: ["Open (body)", (t) => opensTo(t)[0]], top: ["Open (chest)", (t) => opensTo(t)[1]] },
};
// the last step each design opens to (KKL HukuClickGimmick; designs not listed do not open, past the last step the
// picture is wrong): body, and chest per option of the chest tab
const OPENS = {
  Shirt: { body: { 0: 3, 1: 3, 2: 3, 7: 3, 17: 2, 24: 3 }, chest: [0, 3, 2, 1, 1] },
  Undershirt: { body: { 11: 2, 13: 2, 14: 1, 15: 1, 21: 3 }, chest: [0, 1, 1] },
  Sweater: { body: { 5: 2, 8: 2, 9: 1, 10: 1, 16: 3 }, chest: [0, 1, 1] },
};
function opensTo(tab) {
  const o = OPENS[tab], opt = (n) => (ch.options || {})[n] ?? (tabs[n] || {}).default ?? 0;
  // (an add-on item opens as the design it is shaped on)
  const at = opt(tab), like = ((info.items || []).find((x) => x.tab === tab && x.option === at) || {}).like ?? at, body = o.body[like];
  if (!body) return [0, 0];
  // the body opens at these lengths; at the others only the two wrap tops do, one step less
  const long = opt(tab + "Length"), wrap = tab !== "Shirt" && body === 3;
  return [!long ? 0 : [1, 2, 3, 32, 33, 34].includes(long) ? body : wrap ? 2 : 0, o.chest[opt(tab + "Chest")] || 0];
}
// another design or chest cut worn: a top opened further than it goes is set to its last step
function keepOpen(tab) {
  if (!OPENS[tab]) return;
  const at = (ch.settings || {})[tab], most = opensTo(tab);
  if (at) ["bottom", "top"].forEach((f, k) => { if (at[f] > most[k]) at[f] = most[k]; });
  if (controls[tab]) controls[tab].querySelectorAll(".opens").forEach((l) => l.refill());
}

// a colour swatch with an opacity slider under it: "RRGGBB", or "RRGGBBAA" when see-through. An item's default colour
// (when the pack lists one) can be made see-through as it is; with no known colour the slider waits for a chosen one
// how many colours an option of a tab (or accessory family) has: the tab's own number (up to 3), more when an add-on item does
const colorCount = (t, option) => Math.max(Math.min(3, t.family ? 3 : t.slots || 0), ((t.family ? families[t.name] : t).default_colors || [])[option]?.length || 0);
// the names an add-on item gives its colours ("" = none)
const colorNames = (tab, option) => ((info.items || []).find((x) => x.tab === tab && x.option === option) || {}).color_names || [];
function colorControl(get, set, slot, after, def, name) {
  const box = el("div", "swatch"), c = el("input"), al = el("input");
  c.type = "color"; al.type = "range"; al.min = 0; al.max = 255; al.step = 1;
  const cur = (get() || [])[slot];
  // not set: the item's own colour (shown, not stored)
  // shown value: the set colour, else the item's own (re-read when the item changes: box.refresh)
  const show = () => { const v = (get() || [])[slot]; const own = def && def(); c.value = "#" + (v ? v.slice(0, 6) : own ? own.slice(0, 6) : "808080"); if (hx) hx.refresh(); if (sw) sw.refresh(); };
  let hx = null, sw = null;
  show();
  al.value = cur && cur.length === 8 ? parseInt(cur.slice(6), 16) : 255;
  const usable = () => !!((get() || [])[slot] || (def && def()));
  al.disabled = !usable();
  const tip = () => {
    const v = (get() || [])[slot];
    c.title = (name ? name + ": " : "") + (v ? `#${v.slice(0, 6)}` : `Colour ${slot + 1}: the item's own`); box.title = name || "";
    al.title = usable() ? `Opacity ${Math.round(al.value / 2.55)}%` : "Pick a colour first";
  };
  const put = () => {
    const a = (get() || [null, null, null]).slice(); while (a.length < 3) a.push(null);
    const al8 = parseInt(al.value, 10);
    a[slot] = c.value.slice(1).toUpperCase() + (al8 < 255 ? al8.toString(16).padStart(2, "0").toUpperCase() : "");
    set(a); al.disabled = false; tip(); (after || render)();
  };
  c.oninput = put; al.oninput = put;
  tip();
  box.refresh = () => { show(); al.disabled = !usable(); tip(); };
  hx = hexField(c);
  // the swatch opens the picker, opacity inside it (c and al stay as the values it edits, not shown)
  sw = colorPicker(c, al);
  if (name) box.append(el("span", "dim", name));
  box.append(sw, hx);
  return box;
}

// ---- colour picker: a swatch that opens a picker (colour square, hue, opacity, code) for colour input c (the value,
// not shown) and optional range al (opacity 0-255). Changes fire c's "input" (al's value set first); closing fires
// "change" (the asset editor's undo step).
let colorPop = null;
(function pickerStyle() {
  const st = document.createElement("style");
  st.textContent = `.cswatch { width: 34px; height: 20px; padding: 0; border: 1px solid #555; border-radius: 3px; cursor: pointer; position: relative;
    background: repeating-conic-gradient(#bbb 0 25%, #eee 0 50%) 0 0 / 8px 8px; }
  .cswatch i { position: absolute; inset: 0; border-radius: 2px; }
  .cpop { position: fixed; z-index: 1001; background: #222; color: #ddd; border: 1px solid #555; border-radius: 6px; padding: 8px; box-shadow: 0 6px 24px rgba(0,0,0,.5); width: 216px; }
  .cpop canvas { display: block; width: 200px; height: 130px; cursor: crosshair; border-radius: 3px; }
  .cpop input[type=range] { width: 200px; margin: 6px 0 0; -webkit-appearance: none; height: 12px; border-radius: 6px; }
  .cpop input[type=range]::-webkit-slider-thumb { -webkit-appearance: none; width: 12px; height: 14px; border-radius: 3px; background: #fff; border: 1px solid #333; }
  .cpop .row { display: flex; gap: 6px; align-items: center; margin-top: 6px; font-size: 11px; }
  .cpop .row input { width: 7.5em; font-family: monospace; background: #2a2a2a; color: inherit; border: 1px solid #444; border-radius: 3px; padding: 2px 4px; }`;
  document.head.append(st);
})();
const hexRgb = (h) => [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
const rgbHex = (r) => r.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("").toUpperCase();
function rgbHsv([r, g, b]) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
  let h = 0;
  if (d) h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [(h * 60 + 360) % 360, mx ? d / mx : 0, mx];
}
function hsvRgb(h, s, v) {
  const f = (n) => { const k = (n + h / 60) % 6; return 255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1))); };
  return [f(5), f(3), f(1)];
}
function closeColorPop() { if (colorPop) { const p = colorPop; colorPop = null; p.box.remove(); p.done(); } }
document.addEventListener("mousedown", (e) => { if (colorPop && !colorPop.box.contains(e.target) && e.target !== colorPop.anchor && !colorPop.anchor.contains(e.target)) closeColorPop(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeColorPop(); });
function colorPicker(c, al) {
  const b = el("button", "cswatch"), fill = el("i");
  b.append(fill);
  b.refresh = () => { const [r, g, bl] = hexRgb(c.value.slice(1)); fill.style.background = `rgba(${r},${g},${bl},${al ? al.value / 255 : 1})`; };
  b.refresh();
  c.addEventListener("input", b.refresh);
  b.onclick = (e) => {
    e.preventDefault(); e.stopPropagation();
    if (colorPop && colorPop.anchor === b) { closeColorPop(); return; }
    closeColorPop();
    let [h, sv, v] = rgbHsv(hexRgb(c.value.slice(1)));
    let a = al ? parseInt(al.value, 10) : 255;
    const box = el("div", "cpop"), cv = el("canvas"), hue = el("input"), op = el("input"), row = el("div", "row"), code = el("input");
    cv.width = 200; cv.height = 130;
    hue.type = "range"; hue.min = 0; hue.max = 359; hue.value = Math.round(h);
    hue.style.background = "linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)";
    op.type = "range"; op.min = 0; op.max = 255; op.value = a;
    code.spellcheck = false; code.title = "RRGGBB, or RRGGBBAA with opacity; # optional";
    row.append("Code", code);
    box.append(cv, hue);
    if (al) box.append(op);
    box.append(row);
    const g = cv.getContext("2d");
    const paint = () => {
      const base = hsvRgb(h, 1, 1);
      g.fillStyle = `rgb(${base.join(",")})`; g.fillRect(0, 0, 200, 130);
      const w = g.createLinearGradient(0, 0, 200, 0); w.addColorStop(0, "#fff"); w.addColorStop(1, "rgba(255,255,255,0)"); g.fillStyle = w; g.fillRect(0, 0, 200, 130);
      const k = g.createLinearGradient(0, 0, 0, 130); k.addColorStop(0, "rgba(0,0,0,0)"); k.addColorStop(1, "#000"); g.fillStyle = k; g.fillRect(0, 0, 200, 130);
      const x = sv * 200, y = (1 - v) * 130;
      g.strokeStyle = v > 0.5 ? "#000" : "#fff"; g.lineWidth = 2; g.beginPath(); g.arc(x, y, 5, 0, 7); g.stroke();
      const rgb = hsvRgb(h, sv, v).map(Math.round);
      op.style.background = `linear-gradient(to right, rgba(${rgb.join(",")},0), rgb(${rgb.join(",")})), repeating-conic-gradient(#bbb 0 25%, #eee 0 50%) 0 0 / 8px 8px`;
      if (document.activeElement !== code) code.value = rgbHex(rgb) + (al && a < 255 ? a.toString(16).padStart(2, "0").toUpperCase() : "");
    };
    const emit = () => {
      if (al) al.value = a;
      c.value = "#" + rgbHex(hsvRgb(h, sv, v)).toLowerCase();
      c.dispatchEvent(new Event("input"));
      if (al) al.dispatchEvent(new Event("input"));
      paint();
    };
    const pick = (ev) => {
      const r = cv.getBoundingClientRect();
      sv = Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width)); v = 1 - Math.max(0, Math.min(1, (ev.clientY - r.top) / r.height));
      emit();
    };
    cv.onpointerdown = (ev) => { cv.setPointerCapture(ev.pointerId); pick(ev); cv.onpointermove = pick; };
    cv.onpointerup = () => { cv.onpointermove = null; };
    hue.oninput = () => { h = +hue.value; emit(); };
    op.oninput = () => { a = +op.value; emit(); };
    code.onchange = () => {
      let t = code.value.trim().replace(/^#/, "");
      if (/^[0-9a-f]{3}$/i.test(t)) t = t.replace(/./g, (x) => x + x);
      if (!/^[0-9a-f]{6}([0-9a-f]{2})?$/i.test(t)) { code.style.outline = "1px solid #e44"; return; }
      code.style.outline = "";
      [h, sv, v] = rgbHsv(hexRgb(t)); hue.value = Math.round(h);
      if (al && t.length === 8) { a = parseInt(t.slice(6), 16); op.value = a; }
      emit(); code.blur();
    };
    code.onkeydown = (ev) => { if (ev.key === "Enter") code.onchange(); };
    code.onpaste = () => setTimeout(() => code.onchange(), 0);
    document.body.append(box);
    const r = b.getBoundingClientRect(), bh = box.offsetHeight, bw = box.offsetWidth;
    box.style.left = Math.max(4, Math.min(r.left, innerWidth - bw - 4)) + "px";
    box.style.top = (r.bottom + bh + 4 < innerHeight ? r.bottom + 4 : Math.max(4, r.top - bh - 4)) + "px";
    paint();
    colorPop = { box, anchor: b, done: () => c.dispatchEvent(new Event("change")) };
  };
  return b;
}

// a text box for a colour input: takes RRGGBB, #RRGGBB or RGB (pasted codes need no #); shows the colour without #
function hexField(c) {
  const h = el("input", "hex"); h.type = "text"; h.maxLength = 7; h.spellcheck = false; h.title = "Colour code (RRGGBB, # optional)";
  h.style.cssText = "width: 4.6em; font-family: monospace; font-size: 11px; padding: 2px 3px; background: #2a2a2a; color: inherit; border: 1px solid #444; border-radius: 3px;";
  h.refresh = () => { if (document.activeElement !== h) h.value = c.value.slice(1).toUpperCase(); };
  h.refresh();
  const take = () => {
    let v = h.value.trim().replace(/^#/, "");
    if (/^[0-9a-f]{3}$/i.test(v)) v = v.replace(/./g, (x) => x + x);
    if (!/^[0-9a-f]{6}$/i.test(v)) { h.style.outline = "1px solid #e44"; return; }
    h.style.outline = "";
    c.value = "#" + v.toLowerCase();
    c.dispatchEvent(new Event("input"));
    c.dispatchEvent(new Event("change"));
    h.value = v.toUpperCase();
  };
  h.onchange = take;
  h.onkeydown = (e) => { if (e.key === "Enter") { take(); h.blur(); } };
  h.onpaste = () => setTimeout(take, 0);
  c.addEventListener("input", () => { if (document.activeElement !== h) h.value = c.value.slice(1).toUpperCase(); });
  return h;
}

// ---- colour matching (hair parts, hairpieces, eyebrows). KKL's slots: 2 = colour, line; 3 = colour, second colour,
// line. Copied by role; a second colour the source lacks is its colour.
const roleSlots = (n) => (n === 2 ? { main: 0, line: 1 } : { main: 0, second: 1, line: 2 });
const HAIR_TABS = ["Hair", "Bangs", "BackHair", "RightSidelock", "LeftSidelock"];
// the colours a tab shows now: set ones, else its option's own
function shownColors(tab) {
  const t = tabs[tab]; if (!t) return null;
  const o = (ch.options || {})[tab] ?? t.default, set = (ch.colors || {})[tab] || [], own = (t.default_colors || [])[o] || [];
  const out = [0, 1, 2].map((i) => set[i] || own[i] || null);
  // KKL's eyebrows and hair parts take the hair's colour by default (Dress_data "_color0": [..., "Hair"]): one with no
  // colour of its own was recorded in the hair's own colour
  if (!out[0] && tab !== "Hair" && tabs.Hair) { const h = tabs.Hair, ho = (h.default_colors || [])[(ch.options || {}).Hair ?? h.default] || []; out[0] = ho[0] || null; }
  return out;
}
// the main hair's colours as another part (n colour slots) takes them: slot by role
function hairColorsFor(n) {
  const c = shownColors("Hair"), r = roleSlots(tabs.Hair.slots), w = roleSlots(n), a = [null, null, null];
  for (const [role, i] of Object.entries(w)) a[i] = c[r[role] ?? r.main] || null;
  return a;
}
// on the main hair: set its colour once, then the rest of the hair (bangs, back hair, side locks, every hairpiece)
// or the eyebrows take it
function hairMatchButtons() {
  const mk = (text, title, fn) => { const b = el("button", "match", text); b.title = title; b.style.cssText = "padding: 1px 6px; font-size: 11px;"; b.onclick = fn; return b; };
  const rest = mk("Match rest", "Bangs, back hair, side locks and every hairpiece take the main hair's colours", () => {
    for (const t of HAIR_TABS.slice(1)) if (tabs[t] && tabs[t].slots > 0) (ch.colors ||= {})[t] = hairColorsFor(tabs[t].slots);
    for (const c of copies()) if (c.family === "Hairpiece") c.colors = hairColorsFor(3);
    for (const t of HAIR_TABS.slice(1)) changed(t);
    render(); showPage(page);
  });
  const brows = mk("Match eyebrows", "The eyebrows take the main hair's colours", () => {
    if (!tabs.Eyebrows) return;
    (ch.colors ||= {}).Eyebrows = hairColorsFor(tabs.Eyebrows.slots);
    changed("Eyebrows"); showPage(page);
  });
  return [rest, brows];
}

// ---------------------------------------------------------------- a slider
function readable(n) {
  const s = n.includes("_") ? n.slice(n.lastIndexOf("_") + 1) : n;
  return s.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/^./, (c) => c.toUpperCase());
}

// a choice that goes with a slider (the arm's layer, with the elbow)
function sliderSettings(n, box) {
  for (const s of (info.slider_settings || []).filter((s) => s.slider === n)) {
    if (s.range) {
      // a number: a slider; until it is set it shows the value another setting gives it (`from`)
      const get = () => { const o = (ch.settings || {})[s.owner] || {}; return o[s.field] ?? (s.from ? s.from.values[o[s.from.field] ?? s.from.default] : undefined) ?? s.default; };
      box.append(sliderControl(s.label, s.range, s.default, get, (v) => { ((ch.settings ||= {})[s.owner] ||= {})[s.field] = v; }, () => changed(n)));
      continue;
    }
    const line = el("div", "line"), sel = el("select");
    s.values.forEach(([v, t]) => { const o = el("option", "", t); o.value = v; sel.append(o); });
    sel.value = ((ch.settings || {})[s.owner] || {})[s.field] ?? s.default;
    sel.onchange = () => {
      ((ch.settings ||= {})[s.owner] ||= {})[s.field] = parseInt(sel.value, 10); changed(n);
      const p = PLAY_ON_SWITCH[s.owner + "." + s.field];
      if (p && parseInt(sel.value, 10) === p.value) playInput(p);
    };
    line.append(el("span", "dim", s.label), sel); box.append(line);
  }
}
// KKL plays an animation when some switches are set: the editor runs that input's steps once (KKL's 24 frames a
// second) and leaves it on the last; a game does the same with the input. Auto chest pose: the sway (EnterFrameClass
// yokoYure), input BreastSway.
const PLAY_ON_SWITCH = { "BreastManualAuto.check": { value: 1, input: "BreastSway", from: 0, to: 9, fps: 24 } };
let inputPlay = null;
// KKL also plays the auto chest sway when the chest comes uncovered (EnterFrameClass: covered = "buraSet", then "stop" ->
// yokoYure). Whether it is uncovered is the pack's answer: in the auto pose at sway step 0 an uncovered chest shows
// yokoYure's first frame (3), a covered one frame 1. Checked after each change; covered -> uncovered plays the sway.
const RELEASE = { owner: "BreastManualAuto", field: "check", auto: 1, path: "chara/mune/mune0/mune", frame: 3, play: PLAY_ON_SWITCH["BreastManualAuto.check"] };
let releaseOpen = null, releaseSeq = 0;
let releaseTimer = null;
function checkRelease() { clearTimeout(releaseTimer); releaseTimer = setTimeout(checkReleaseNow, 120); }
async function checkReleaseNow() {
  const r = RELEASE, seq = ++releaseSeq;
  if ((((ch.settings || {})[r.owner] || {})[r.field] ?? r.auto) !== r.auto) { releaseOpen = null; return; }
  const c = JSON.parse(JSON.stringify(ch));
  (c.sliders ||= {})[r.play.input] = r.play.from;
  const m = await call({ type: "asset", request: { op: "shown", character: c, paths: [r.path] } });
  if (seq !== releaseSeq || !m.answer || m.answer.error) return;
  const open = m.answer[0] === r.frame;
  if (releaseOpen === false && open && !inputPlay) playInput(r.play);
  releaseOpen = open;
}
function playInput(p) {
  if (inputPlay) clearInterval(inputPlay);
  let step = p.from;
  const show = () => { (ch.sliders ||= {})[p.input] = step; render(); };
  show();
  inputPlay = setInterval(() => {
    if (busy) return;
    if (step >= p.to) { clearInterval(inputPlay); inputPlay = null; refresh(p.input); return; }
    step++; show();
  }, 1000 / p.fps);
}
function sliderControl(name, range, def, get, set, redraw) {
  const d = el("div", "slider"), top = el("div", "top"), val = el("span", "dim", String(get()));
  top.append(el("span", "", label(name, readable(name))), val);
  const r = el("input"); r.type = "range"; [r.min, r.max] = Array.isArray(range) ? range : [0, range]; r.step = 1; r.value = get();
  r.title = `${name} (double-click: default ${def})`;
  r.oninput = () => { set(parseInt(r.value, 10)); val.textContent = r.value; (redraw || render)(); };
  r.ondblclick = () => { r.value = def; r.oninput(); };
  d.append(top, r);
  return d;
}

// ---------------------------------------------------------------- accessories (copies)
// families as items too (the asset editor lists and edits their items like a tab's): an entry in `tabs` for each
// (no switch, no slots: the tab-only lists leave them out); the menu shows a family's copies, not a tab control
function familyTabs() {
  info.accessories.forEach((f) => { families[f.name] = f; tabs[f.name] = { name: f.name, label: f.label || f.name, count: f.count, alternates: f.alternates, default: 0, family: true }; });
}
// Custom items in a saved character go by name ("uki.addons:godette_shorts": their number depends on which packs are
// loaded); the controls work with numbers. byNumber: names -> numbers, returns the names no loaded pack has (their tabs
// go to the default item); byName: a copy with names, for saving.
let waitingIn = {};   // {copies / tan_lines / paint: [{at, entry}]}: the same for accessories, tan lines and paint
const NAMED_LISTS = { copies: "family", tan_lines: "tab", paint: "tab" };
let waiting = {};   // {tab: name}: items of packs not open yet; they go on when their pack is opened, and are saved with her
let waitingWorn = {};   // {tab: its worn switch in the file}: such an item is off meanwhile (else the tab's first item would show)
function putWaiting(c) {
  for (const [tab, v] of Object.entries(waiting)) {
    if (tab in (c.options || {})) continue;
    if (tab in waitingWorn) {
      if ((c.worn || {})[tab] !== false) continue;   // switched on by hand since: that one stays
      if (waitingWorn[tab] === undefined) delete c.worn[tab]; else c.worn[tab] = waitingWorn[tab];
    }
    (c.options ||= {})[tab] = v;
  }
}
function byNumber(c) {
  oldEffects(c);
  putWaiting(c); waiting = {}; waitingWorn = {};
  const missing = [], opts = c.options || {};
  for (const [tab, v] of Object.entries(opts)) {
    if (typeof v !== "string") continue;
    const it = (info.items || []).find((x) => x.id === v);
    delete opts[tab];
    if (it) { opts[it.tab] = it.option; continue; }
    missing.push(v); waiting[tab] = v;
    if (tabs[tab] && tabs[tab].switch) { waitingWorn[tab] = (c.worn || {})[tab]; (c.worn ||= {})[tab] = false; }
  }
  putBack(c, waitingIn); waitingIn = {};
  for (const [list, key] of Object.entries(NAMED_LISTS)) {
    if (!Array.isArray(c[list])) continue;
    c[list] = c[list].filter((e, at) => {
      if (typeof e.option !== "string") return true;
      const it = (info.items || []).find((x) => x.id === e.option && x.tab === e[key]);
      if (it) { e.option = it.option; return true; }
      missing.push(e.option); (waitingIn[list] ||= []).push({ at, entry: e }); return false;
    });
  }
  return missing;
}
// entries that wait for their pack, back at their places in the character's lists
function putBack(c, lists) {
  for (const [list, l] of Object.entries(lists)) for (const { at, entry } of l) (c[list] ||= []).splice(at, 0, JSON.parse(JSON.stringify(entry)));
}
function byName(c) {
  const out = JSON.parse(JSON.stringify(c));
  for (const it of info.items || []) if ((out.options || {})[it.tab] === it.option) out.options[it.tab] = it.id;
  putWaiting(out);
  for (const [list, key] of Object.entries(NAMED_LISTS)) for (const e of out[list] || []) {
    const it = (info.items || []).find((x) => x.tab === e[key] && x.option === e.option);
    if (it) e.option = it.id;
  }
  putBack(out, waitingIn);
  return out;
}
// a saved character put on the page; returns the custom items no loaded pack has
function readCharacter(text) {
  const c = JSON.parse(text);
  if (!c || typeof c !== "object" || Array.isArray(c) || !["options", "worn", "colors", "sliders"].some((k) => k in c)) throw new Error("not a character file");
  return setCharacter(c);
}
function setCharacter(c) { ch = c; waiting = {}; waitingWorn = {}; waitingIn = {}; return byNumber(ch); }
// A saved file (a character or an outfit, JSON or a PNG with one inside) put on the page. Asks how an outfit goes on, and
// says which packs are missing first. Returns the text for the status line, null when the user cancelled; throws for a
// file that is neither.
async function openSaved(name, file) {
  const m = await call({ type: "open", file: typeof file === "string" ? new TextEncoder().encode(file) : file });
  if (m.error) throw new Error(m.error.replace(/^Error: UKi: cannot open the file: /, ""));
  const { kind, data, missing } = m.opened, outfit = kind === "outfit";
  let how = "open";
  if (outfit || missing.items.length || missing.packs.length) how = await askOpen(name, outfit, missing);
  if (!how) return null;
  let gone;
  if (outfit) {
    const w = await call({ type: "wear", character: byName(ch), outfit: data, add: how === "add" });
    if (w.error) throw new Error(w.error);
    gone = setCharacter(w.character);
    return how === "add" ? `Added the outfit ${name}` : `Put on the outfit ${name}`;
  }
  gone = setCharacter(data);
  return openedText(name, gone);
}
function askOpen(name, outfit, missing) {
  const d = el("dialog"), p = (t) => { const x = el("p", "", t); x.style.whiteSpace = "pre-wrap"; d.append(x); };
  d.id = "openDlg";
  if (missing.packs.length) p(`"${name}" needs packs that are not open:\n${missing.packs.map((x) => "    " + (x.label ? `${x.label} (${x.id})` : x.id)).join("\n")}`);
  if (missing.items.length) p(`${missing.packs.length ? "Left out without them" : `Left out, no open pack has it`}: ${missing.items.join(", ")}`);
  if (outfit) p(`"${name}" is an outfit.\nReplace: the character wears exactly this outfit, everything else comes off.\nAdd: its items go on over what the character wears; only the same kind of item is swapped.`);
  return new Promise((res) => {
    const bar = el("p"); bar.style.textAlign = "right"; let how = null;
    for (const [v, t] of [...(outfit ? [["replace", "Replace the outfit"], ["add", "Add to the outfit"]] : [["open", "Open anyway"]]), [null, "Cancel"]]) {
      const b = el("button", "", t); b.style.marginLeft = "6px"; b.onclick = () => { how = v; d.close(); }; bar.append(b);
    }
    d.append(bar); d.onclose = () => { d.remove(); res(how); };
    document.body.append(d); d.showModal();
  });
}
const openedText = (name, missing) => "Opened " + name + (missing.length ? `. She wears items of a pack that is not open: open it and they appear (${missing.join(", ")})` : "");
function saveFile(blob, name) { const a = el("a"); a.href = URL.createObjectURL(blob); a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 2000); }
async function saveCharacter(name) {
  const m = await call({ type: "save", data: byName(ch), options: { format: "json" } });
  if (m.error) throw new Error(m.error);
  saveFile(new Blob([m.file], { type: "application/json" }), name);
}
// an item worn on character c: a tab's option, or a family's (its first copy, added when there is none)
// (k: which of the copies of an accessory family; a new one when the character wears none)
function wearItem(c, tab, option, k = 0) {
  const f = families[tab];
  if (!f) {
    (c.options ||= {})[tab] = option; if (tabs[tab] && tabs[tab].switch) (c.worn ||= {})[tab] = true;
    // a part of another item (a trouser leg, a sleeve) shows only while that item is on
    const of = tabs[tab] && tabs[tabs[tab].part_of]; if (of && of.switch) (c.worn ||= {})[of.name] = true;
    return;
  }
  if (!c.copies) c.copies = JSON.parse(JSON.stringify(info.default_copies));
  let cp = c.copies.filter((x) => x.family === tab)[k] || c.copies.find((x) => x.family === tab);
  if (!cp) {
    const sl = {}; f.sliders.forEach((s) => sl[s.name] = s.default);
    cp = { family: tab, option: 0, attach: f.default_attach, depth: f.default_depth, sides: 1, turn: false, colors: [null, null, null], sliders: sl };
    c.copies.push(cp);
  }
  cp.option = option;
}
// the option of the item character c wears (a family: its first copy's)
function wornOption(c, tab) {
  if (!families[tab]) return (c.options || {})[tab];
  const cp = (c.copies || info.default_copies).find((x) => x.family === tab);
  return cp ? cp.option : undefined;
}
// the name isolate and layers use for it: a family's first copy is "<family>:0"
const isolateName = (tab, k = 0) => (families[tab] ? tab + ":" + k : tab);
function copies() { if (!ch.copies) ch.copies = JSON.parse(JSON.stringify(info.default_copies)); return ch.copies; }
const copiesOf = (f) => copies().filter((c) => c.family === f);
function selectedCopy(f) { const l = copiesOf(f); if (!l.length) return null; return l[Math.max(0, Math.min(l.length - 1, selected[f] || 0))]; }

function copiesControl(fam) {
  const f = families[fam], d = el("div", "item"), head = el("div", "line");
  head.append(el("b", "", label(fam, fam)));
  const list = copiesOf(fam), pick = el("select");
  list.forEach((c, i) => { const o = el("option", "", `#${i + 1}: ${c.option + 1}`); o.value = i; pick.append(o); });
  pick.value = Math.min(selected[fam] || 0, Math.max(0, list.length - 1));
  pick.onchange = () => { selected[fam] = parseInt(pick.value, 10); showPage(page); };
  const add = el("button", "", "Add"), del = el("button", "", "Remove");
  add.onclick = () => {
    const sl = {}; f.sliders.forEach((s) => sl[s.name] = s.default);
    copies().push({ family: fam, option: 0, attach: f.default_attach, depth: f.default_depth, sides: 1, turn: false, colors: [null, null, null], sliders: sl });
    selected[fam] = copiesOf(fam).length - 1; showPage(page); render();
  };
  del.onclick = () => {
    const c = selectedCopy(fam); if (!c) return;
    const k = copiesOf(fam).indexOf(c), n = copiesOf(fam).length;
    for (let i = k; i < n; i++) { const nx = alphaOf[fam + ":" + (i + 1)]; if (nx === undefined) delete alphaOf[fam + ":" + i]; else alphaOf[fam + ":" + i] = nx; }
    copies().splice(copies().indexOf(c), 1); selected[fam] = Math.max(0, (selected[fam] || 0) - 1); showPage(page); render(); };
  head.append(pick, add, del); d.append(head);
  const sel = selectedCopy(fam);
  if (!sel) { d.append(el("span", "dim", "None worn. Add one.")); return d; }
  const line = el("div", "line"), n = el("input"); n.type = "number"; n.min = 1; n.max = lastOf(fam, f.count); n.value = sel.option + 1;
  n.oninput = () => { sel.option = choosable(fam, parseInt(n.value || "1", 10) - 1, sel.option, f.count); if (alternatesOf(fam).length) n.value = sel.option + 1; render(); d.querySelectorAll(".colors").forEach((l) => l.refill && l.refill()); d.querySelectorAll(".swatch").forEach((b) => b.refresh && b.refresh()); };
  const k = copiesOf(fam).indexOf(sel);
  const make = (o) => { const c = JSON.parse(JSON.stringify(ch)); c.copies.filter((x) => x.family === fam)[k].option = o; return { character: c, item: fam + ":" + k }; };
  line.append(el("span", "dim", "Item"), n, el("span", "dim", "of " + lastOf(fam, f.count)), pickButton(() => ({ name: fam, count: f.count, current: sel.option, make }), n));
  if (f.attach.length > 1) {
    const at = el("select"), names = placeNames(f);
    f.attach.forEach((a, k) => { const o = el("option", "", names[k]); o.value = a; at.append(o); });
    at.title = "The body part this copy is attached to (it moves with that part); Depth puts it in front of or behind it";
    at.value = sel.attach; at.onchange = () => { sel.attach = parseInt(at.value, 10); render(); };
    line.append(el("span", "dim", "Place"), at);
  }
  // KKL's sides switch: 1 = one copy, 0 = a mirrored pair, 2 = one copy on the other side
  const sd = el("select"); [[1, "One"], [0, "Mirrored pair"], [2, "One, other side"]].forEach(([v, t]) => { const o = el("option", "", t); o.value = v; sd.append(o); });
  sd.value = sel.sides ?? 1; sd.title = "Draw one copy, or a left and right pair mirrored about the middle";
  sd.onchange = () => { sel.sides = parseInt(sd.value, 10); render(); };
  line.append(el("span", "dim", "Sides"), sd);
  const dp = el("input"); dp.type = "number"; dp.min = 0; dp.max = 3; dp.value = sel.depth ?? 0;
  dp.oninput = () => { sel.depth = parseInt(dp.value || "0", 10); render(); };
  line.append(el("span", "dim", "Depth"), dp);
  d.append(line);
  const cl = el("div", "line colors"); cl.style.flexWrap = "wrap";
  let made = null;
  cl.refill = () => {
    const names = colorNames(fam, sel.option), cn = colorCount(tabs[fam], sel.option), key = cn + "|" + names.join("|"); if (key === made) return;
    made = key; cl.replaceChildren(el("span", "dim", "Colours"));
    for (let i = 0; i < cn; i++) cl.append(colorControl(() => sel.colors, (a) => { sel.colors = a; }, i, undefined, () => ((f.default_colors || [])[sel.option] || [])[i], names[i]));
  };
  cl.refill();
  d.append(cl);
  if (isClothing(fam)) {
    const o = copyOwner(fam, sel);
    d.append(sliderControl("Opacity", 100, 100, () => alphaOf[o] ?? 100, (v) => { alphaOf[o] = v; }, composite));
  }
  return d;
}

// shown: the menu's name for it ("Hairpiece:ScaleX", labelled by the menu)
// a family's attach points by the part each hangs the copy on (the pack's mount parents); the same part twice gets
// a number (KKL has two head-side places on the back hair, two on the whole figure)
const PART_NAMES = [[/\/mune$/, "Chest"], [/\/dou$/, "Torso"], [/Bangs$/, "Bangs"], [/hairBack$/i, "Back hair"], [/SideBurn/i, "Side lock"], [/HairEx\d+_\d$/, "On a hairpiece"], [/Ribon\d+_\d$/, "On a ribbon"], [/\/head$/, "Head"],
  [/handm0_0\/hand$/, "Right hand"], [/handm1_0\/hand$/, "Left hand"], [/arm0$/, "Arm"], [/arm1$/, "Upper arm"], [/thigh$/, "Thigh"], [/leg$/, "Lower leg"], [/foot$/, "Foot"], [/^chara$/, "Whole figure"]];
function placeNames(f) {
  const parts = f.attach_parts || [];
  const nameOf = (p) => { const m = PART_NAMES.find(([r]) => r.test(p)); return m ? m[1] : p ? p.split("/").pop() : null; };
  // "<parent>~<part>": follows that part but layers with the parent (the head among the body's layers)
  const base = f.attach.map((a, k) => { const [p, fl] = (parts[k] || "").split("~"); return fl && p === "chara" ? `${nameOf("/" + fl) || fl} (body layers)` : nameOf(p) || String(a); });
  const seen = {};
  return base.map((b) => { seen[b] = (seen[b] || 0) + 1; const n = base.filter((x) => x === b).length; return n > 1 ? `${b} ${seen[b]}` : b; });
}

function copySlider(fam, name, shown) {
  const sel = selectedCopy(fam); if (!sel) return null;
  const def = families[fam].sliders.find((s) => s.name === name); if (!def) return null;
  sel.sliders ||= {};
  return sliderControl(shown || name, def.range, def.default, () => sel.sliders[name] ?? def.default, (v) => { sel.sliders[name] = v; });
}


// ---------------------------------------------------------------- item picker
// The ▦ button next to an item number: every option of the tab as a picture (the item solid over the current
// character drawn faint, cropped to the item), filled in one at a time; a click picks it. Pictures are kept while the
// rest of the character stays the same.
const pickerCache = new Map();
let pickerGpu = !new URLSearchParams(location.search).has("cpu");
let pickerOpen = null;
(function pickerStyle() {
  const st = document.createElement("style");
  st.textContent = `.pickbtn { padding: 0 6px; line-height: 18px; cursor: pointer; }
  .picker { position: fixed; z-index: 1000; background: var(--bg, #fff); color: inherit; border: 1px solid var(--line, #888); border-radius: 6px;
    box-shadow: 0 6px 24px rgba(0,0,0,.35); padding: 8px; width: 584px; max-width: 95vw; max-height: 70vh; overflow: auto; }
  .picker .ph { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; gap: 8px; }
  .picker .grid { display: grid; grid-template-columns: repeat(auto-fill, 104px); gap: 6px; }
  .picker .cell { border: 1px solid var(--line, #888); border-radius: 4px; padding: 2px; cursor: pointer; text-align: center; font-size: 11px; background: #fff; color: #222; }
  .picker .cell:hover { outline: 2px solid #4a8; }
  .picker .cell.on { outline: 2px solid #e83; }
  .picker canvas { width: 96px; height: 96px; display: block; margin: 0 auto; }
  .picker .cap { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }`;
  document.head.append(st);
})();
// a ▦ button that opens the picker for number box n (item numbers from 1); t may carry current / make
function pickButton(t, n) {
  const b = el("button", "pickbtn", "▦"); b.title = "Show every item as pictures";
  b.onclick = (e) => { e.stopPropagation(); const tt = typeof t === "function" ? t() : t; if (tt) openPicker(tt, b, (o) => { n.value = o + 1; n.oninput(); }); };
  return b;
}
function closePicker() { if (pickerOpen) { pickerOpen.cancel = true; pickerOpen.box.remove(); pickerOpen = null; } }
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closePicker(); });
document.addEventListener("mousedown", (e) => { if (pickerOpen && !pickerOpen.box.contains(e.target)) closePicker(); });
function b64bytes(s) { const b = atob(s), a = new Uint8ClampedArray(b.length); for (let i = 0; i < b.length; i++) a[i] = b.charCodeAt(i); return a; }
// one option's picture: the isolate request (item and whole character), item box + margin, square, into 96 px
// t.make(o) (optional): { character, item } in place of "the tab's option o, worn" (an accessory copy: item
// "<family>:<n>", that copy's option set to o)
// tabs that own no pieces but pose a body part: [part shown, switch owner, field, value, items taken off]
const CHEST_POSE = ["Breasts", "BreastManualAuto", "check", 0, ["Jacket", "Sweater", "Shirt", "Undershirt", "Bra", "Bondage"]];
const POSE_OF = { RightBreastPosition: CHEST_POSE, LeftBreastPosition: CHEST_POSE, RightNipplePosition: CHEST_POSE, LeftNipplePosition: CHEST_POSE };
async function pickerPicture(t, o, cv) {
  let c, item = t.name;
  if (t.make) ({ character: c, item } = t.make(o));
  else if (POSE_OF[t.name]) {
    // a pose of a body part (the chest pose): that part, in the pose, with its switch on manual and nothing over it
    const [part, owner, field, value, uncover] = POSE_OF[t.name];
    c = JSON.parse(JSON.stringify(ch));
    (c.options ||= {})[t.name] = o;
    ((c.settings ||= {})[owner] ||= {})[field] = value;
    uncover.forEach((x) => (c.worn ||= {})[x] = false);
    item = part;
  } else {
    c = JSON.parse(JSON.stringify(ch));
    wearItem(c, t.name, o);
    item = isolateName(t.name);
  }
  c.draw_anyway = [t.name];   // the item itself, also where nothing it needs is worn
  const key = item + ":" + o + ":" + JSON.stringify(c);
  let img = pickerCache.get(key);
  if (!img && pickerGpu) {
    // graphics card: only the item's square, drawn at the cell's size (~10 ms; the CPU way below draws the whole
    // character twice at full size and crops it here, ~280 ms)
    const m = await call({ type: "glpick", character: c, tab: item, size: cv.width });
    if (m.error) { console.warn("UKi: item picker on the CPU from now on:", m.error); pickerGpu = false; }
    else img = m.item ? { item: m.item, whole: m.whole, sx: 0, sy: 0, size: cv.width } : { empty: true };
  }
  if (!img) {
    const K = 2, W = 520 * K, H = 560 * K;
    const m = await call({ type: "asset", request: { op: "isolate", character: c, tab: item, options: { scale: K, padding: 0, canvas: { width: W, height: H, x: W / 2, y: H - 40 * K } } } });
    const a = m.answer;
    if (!a || a.error || !a.item) { img = { empty: true }; }
    else {
      const item = b64bytes(a.item), whole = b64bytes(a.whole), w = a.width, h = a.height;
      let x0 = w, y0 = h, x1 = -1, y1 = -1;
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (item[(y * w + x) * 4 + 3] > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
      if (x1 < 0) img = { empty: true };
      else {
        const size = Math.max(26 * K, x1 - x0 + 1, y1 - y0 + 1) * 1.15, cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
        const mk = (px) => { const k = document.createElement("canvas"); k.width = w; k.height = h; k.getContext("2d").putImageData(new ImageData(px, w, h), 0, 0); return k; };
        img = { item: mk(item), whole: mk(whole), sx: cx - size / 2, sy: cy - size / 2, size };
      }
    }
  }
  if (!pickerCache.has(key)) {
    if (pickerCache.size > 600) { for (const v of pickerCache.values()) { if (v.item && v.item.close) { v.item.close(); v.whole.close(); } } pickerCache.clear(); }
    pickerCache.set(key, img);
  }
  const g = cv.getContext("2d"); g.clearRect(0, 0, cv.width, cv.height);
  if (img.empty) { g.fillStyle = "#999"; g.font = "12px sans-serif"; g.textAlign = "center"; g.fillText("(nothing drawn)", cv.width / 2, cv.height / 2); return; }
  g.globalAlpha = 0.22; g.drawImage(img.whole, img.sx, img.sy, img.size, img.size, 0, 0, cv.width, cv.height);
  g.globalAlpha = 1; g.drawImage(img.item, img.sx, img.sy, img.size, img.size, 0, 0, cv.width, cv.height);
}
// entries (optional): [{ option, label }] to show in place of every option of the tab (the asset editor's tree: one
// pack's items); choose gets the entry's index then, else the option
const alternatesOf = (name) => (tabs[name] || {}).alternates || [];
// how many numbers there are to choose from: up to the last one that is
const lastOf = (name, count) => { const alt = alternatesOf(name); while (count > 1 && alt.includes(count - 1)) count--; return count; };
// a number typed or stepped to: one that is an item's other art (shown by itself while a tag is worn) is passed over
function choosable(name, v, from, count) {
  const alt = alternatesOf(name), step = v < from ? -1 : 1;
  let o = Math.max(0, Math.min(count - 1, v));
  while (alt.includes(o) && o + step >= 0 && o + step < count) o += step;
  while (alt.includes(o)) o--;
  return o;
}
function openPicker(t, anchor, choose, entries, current) {
  closePicker();
  const box = el("div", "picker"), head = el("div", "ph"), grid = el("div", "grid"), x = el("button", "", "✕");
  const state = { box, cancel: false };
  pickerOpen = state;
  x.onclick = closePicker;
  const list = entries || Array.from({ length: t.count }, (_, o) => ({ option: o, label: (itemLabels[t.name] || {})[o] })).filter((e) => !alternatesOf(t.name).includes(e.option));
  head.append(el("b", "", label(t.name, t.name) + " — " + list.length + " items"), x);
  box.append(head, grid);
  const curOpt = t.current ?? wornOption(ch, t.name) ?? t.default;
  const cur = entries ? (current ?? -1) : list.findIndex((e) => e.option === curOpt);
  const cells = [];
  list.forEach((e, k) => {
    const cell = el("div", "cell" + (k === cur ? " on" : "")), cv = el("canvas");
    cv.width = 192; cv.height = 192;
    const nr = (e.option ?? k) + 1, cap = entries ? e.label : e.label ? `${nr} ${e.label}` : String(nr);
    cell.title = entries ? e.label : e.label ? `${nr}: ${e.label}` : String(nr);
    cell.append(cv, el("div", "cap", cap));
    cell.onclick = () => { closePicker(); choose(entries ? k : e.option); };
    grid.append(cell); cells.push(cv);
  });
  document.body.append(box);
  const r = anchor.getBoundingClientRect(), bw = box.offsetWidth, bh = box.offsetHeight;
  box.style.left = Math.max(4, Math.min(r.left, innerWidth - bw - 4)) + "px";
  box.style.top = (r.bottom + bh + 4 < innerHeight ? r.bottom + 4 : Math.max(4, r.top - bh - 4)) + "px";
  // the current one first, then the ones in view (scrolling moves the queue), then the rest in order
  (async () => {
    const done = new Set();
    const inView = (o) => { const a = cells[o].getBoundingClientRect(), b = box.getBoundingClientRect(); return a.bottom > b.top && a.top < b.bottom; };
    const next = () => {
      if (cur >= 0 && cur < cells.length && !done.has(cur)) return cur;
      let first = -1;
      for (let o = 0; o < cells.length; o++) if (!done.has(o)) { if (inView(o)) return o; if (first < 0) first = o; }
      return first;
    };
    for (let o = next(); o >= 0 && !state.cancel; o = next()) {
      done.add(o);
      const opt = list[o].option;
      if (opt == null) continue;   // not in the stacked packs (yet): nothing to draw
      try { await pickerPicture(t, opt, cells[o]); } catch (e) { /* left blank */ }
    }
  })();
}
