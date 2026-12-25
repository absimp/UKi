// Lists of things put on parts of the character: pattern layers, tan lines, paint, body part colours (build.py puts this
// file after chara_ui.js into both pages). One row on the page is a "set": the same settings on any number of places, picked
// with ticks (both legs at once, or one). In the character a set is one plain entry per place; `group` (a number,
// only read here) says which entries belong together.

// ---------------------------------------------------------------- sets
const openSet = {};               // {kind: index of the row that is open}
const looseSets = new WeakMap();  // character -> {kind: [{at, v}]}: rows with no place ticked (nothing to save yet)
const sameText = (v) => JSON.stringify(Object.keys(v).sort().map((k) => [k, v[k]]));
// lists: arrays of {e: entry, on: place} in drawing order; skip: the fields that say where. -> [{v, on: [places], raw: [entries]}]
function setsOf(kind, lists, skip) {
  const ordered = lists.every((l) => l.every((x, i) => x.e.group != null && (!i || l[i - 1].e.group <= x.e.group)));
  const all = lists.flat(); if (ordered) all.sort((a, b) => a.e.group - b.e.group);
  const out = [], by = new Map();
  for (const { e, on } of all) {
    const { group, ...v } = e; skip.forEach((k) => delete v[k]);
    const key = group + sameText(v), at = JSON.stringify(on), s = group != null && by.get(key);
    if (s && !s.on.some((o) => JSON.stringify(o) === at)) { s.on.push(on); s.raw.push(e); continue; }
    const n = { v, on: [on], raw: [e] }; out.push(n); by.set(key, n);
  }
  for (const l of (looseSets.get(ch) || {})[kind] || []) out.splice(Math.min(l.at, out.length), 0, { v: l.v, on: [], raw: [l.v] });
  return out;
}
function keepLoose(kind, sets) {
  const all = looseSets.get(ch) || {}; looseSets.set(ch, all);
  all[kind] = sets.map((s, at) => ({ at, v: s.v, on: s.on })).filter((s) => !s.on.length);
}
// a value of every entry of a set
const setAll = (s, k, v) => { s.v[k] = v; s.raw.forEach((e) => { e[k] = v; }); };
// The rows. o: {kind, sets, save(sets), redo(), name(set), where(set), head(set) (small things in the closed row too), body(set)}
function setRows(o) {
  const box = el("div"), n = o.sets.length, open = Math.min(openSet[o.kind] ?? n - 1, n - 1);
  const put = (sets, at) => { openSet[o.kind] = at; o.save(sets); o.redo(); };
  o.sets.forEach((s, i) => {
    const row = el("div", "row setrow"), head = el("div", "line"), name = el("button", "setname");
    name.append(el("b", "", (i === open ? "▾ " : "▸ ") + o.name(s)), el("span", "dim", o.where(s) || "not on anything yet: tick a place"));
    name.title = i === open ? "Close this row" : "Open this row to change it";
    name.onclick = () => { openSet[o.kind] = i === open ? -1 : i; o.redo(); };
    const up = el("button", "", "▲"), down = el("button", "", "▼"), x = el("button", "", "✕");
    up.title = "Earlier (under the others)"; down.title = "Later (over the others)"; x.title = "Remove";
    up.disabled = i === 0; down.disabled = i === n - 1;
    const move = (to) => { const l = o.sets.slice(); l.splice(to, 0, l.splice(i, 1)[0]); put(l, open === i ? to : open === to ? i : open); };
    up.onclick = () => move(i - 1); down.onclick = () => move(i + 1);
    x.onclick = () => put(o.sets.filter((y) => y !== s), open > i ? open - 1 : open === i ? -1 : open);
    head.append(name); if (o.head) head.append(...o.head(s)); head.append(up, down, x);
    row.append(head);
    if (i === open) row.append(o.body(s));
    box.append(row);
  });
  return box;
}

// ---------------------------------------------------------------- sides and names
const sideOf = (name) => (/^Right|[a-z]Right[A-Z]/.test(name) ? "right" : /^Left|[a-z]Left[A-Z]/.test(name) ? "left" : "");
const bothName = (name) => name.replace(/^(Right|Left)|([a-z])(Right|Left)(?=[A-Z])/, "$2");
const otherName = (name) => name.replace(/^(Right|Left)|([a-z])(Right|Left)(?=[A-Z])/, (m, a, b, c) => (b || "") + ((a || c) === "Right" ? "Left" : "Right"));
const capital = (t) => t.slice(0, 1).toUpperCase() + t.slice(1);
const noSide = (t) => capital(t.replace(/\b(right|left)\s+/i, "").trim());
const many = (t) => (/is$/.test(t) ? t + "es" : /s$/.test(t) ? t : /[^aeiou]y$/.test(t) ? t.slice(0, -1) + "ies" : t + "s");
const itemLabel = (n) => label(n, (tabs[n] || {}).label || n);
const SIDE = { both: "Both", right: "Right", left: "Left" };

// ---------------------------------------------------------------- ticks
// One line of places. cells: {both, right, left} or {"": ticks}; a tick: {keys: [places], text, color, title}
function tickLine(name, cells, has, set) {
  const line = el("div", "tickline"); line.append(el("span", "tickname", name));
  for (const [side, ticks] of Object.entries(cells)) {
    if (!ticks.length) continue;
    const c = el("span", "tickcell"); if (side) c.append(el("span", "dim", SIDE[side]));
    for (const t of ticks) {
      const l = el("label", "tick"), cb = el("input"), on = t.keys.filter(has).length; cb.type = "checkbox";
      cb.checked = on === t.keys.length; cb.indeterminate = on > 0 && on < t.keys.length; l.title = cb.title = t.title;
      cb.onchange = () => set(t.keys, cb.checked);
      l.append(cb);
      if (t.color !== undefined) { const w = el("span", "tickcolor"); if (t.color) w.style.background = "#" + t.color.slice(0, 6); l.append(w); }
      if (t.text) l.append(el("span", "", t.text));
      c.append(l);
    }
    line.append(c);
  }
  return line;
}
(function attachStyle() {
  const st = document.createElement("style");
  st.textContent = `.setrow > .line { width: 100%; }
  .setname { flex: 1; min-width: 0; text-align: left; background: none; border: 0; padding: 2px 0; display: flex; flex-wrap: wrap; gap: 0 8px; align-items: baseline; cursor: pointer; }
  .setbody { width: 100%; display: flex; flex-wrap: wrap; gap: 6px 16px; }
  .setbody > .line, .ticks { width: 100%; }
  .ticks { border: 1px solid var(--line); border-radius: 4px; padding: 4px 8px; }
  .ticks summary { cursor: pointer; }
  .tickline { display: flex; flex-wrap: wrap; gap: 2px 14px; align-items: center; padding: 2px 0; }
  .tickname { width: 130px; }
  .tickcell, .tick { display: inline-flex; gap: 4px; align-items: center; }
  .tickcell { gap: 6px; }
  .tick { cursor: pointer; }
  .tick input { margin: 0; }
  .tickcolor { width: 12px; height: 12px; border: 1px solid #888; border-radius: 2px; }
  .names { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; margin: 4px 0; }
  .names button { padding: 1px 8px; }
  .names button.on { outline: 2px solid #e83; }`;
  document.head.append(st);
})();

// ---------------------------------------------------------------- what is worn, for patterns
// what can have a layer now: [{key, tab, slot, copy}]. The engine says which colour areas have something drawn
let areasKnown = { at: null, list: [] };
const bare = () => JSON.stringify({ ...ch, patterns: 0, copies: copies().map((c) => ({ ...c, patterns: 0 })) });
async function patternAreas() {
  const at = bare(); if (areasKnown.at === at) return areasKnown.list;
  const m = await call({ type: "asset", request: { op: "pattern_areas", character: ch } }), a = m.answer;
  if (!a || a.error) return [];
  const nth = copyKeys();
  const list = [...a.tabs.map(([tab, slot]) => ({ key: tab, tab, slot })), ...a.copies.filter(([k]) => copies()[k]).map(([k, slot]) => ({ key: nth[k], tab: copies()[k].family, slot, copy: copies()[k] }))];
  if (bare() === at) areasKnown = { at, list };
  return list;
}
// "<family>:<n>" of each accessory copy
function copyKeys() { const n = {}; return copies().map((c) => `${c.family}:${(n[c.family] = (n[c.family] ?? -1) + 1)}`); }
// an item's whole and its part of it: PantsRightLeg -> {root: "Pants", part: "PantsLeg", side: "right"}
function placeOf(key) {
  if (key.includes(":")) return { root: key, part: key, side: "", rootLabel: `${itemLabel(key.split(":")[0])} ${+key.split(":")[1] + 1}`, partLabel: "" };
  const t = tabs[key] || {}, rootTab = t.part_of && tabs[t.part_of] ? t.part_of : key;
  const root = bothName(rootTab), side = sideOf(key), rootLabel = noSide(itemLabel(rootTab));
  let partLabel = "";
  if (bothName(key) !== root) {
    const l = noSide(itemLabel(key)); partLabel = (l.startsWith(rootLabel) ? l.slice(rootLabel.length) : l).replace(/ length$/, "").trim().toLowerCase();
  }
  return { root, part: bothName(key), side, rootLabel, partLabel, sidedRoot: !!sideOf(rootTab) };
}
// {key, slot} list in words: "Pants (both legs), Shirt"
function whereText(on) {
  const m = new Map();
  for (const o of on) {
    const p = placeOf(o.key), e = m.get(p.part) || { p, sides: new Set(), slots: new Set() }; m.set(p.part, e);
    if (p.side) e.sides.add(p.side); e.slots.add(o.slot + 1);
  }
  return [...m.values()].map(({ p, sides, slots }) => {
    const s = sides.size > 1 ? "both" : [...sides][0], w = s === "both" ? many(p.partLabel || p.rootLabel.toLowerCase()) : p.partLabel || p.rootLabel.toLowerCase();
    const name = p.partLabel && p.sidedRoot ? `${capital(s)} ${s === "both" ? many(p.rootLabel.toLowerCase()) : p.rootLabel.toLowerCase()} (${p.partLabel})` : p.partLabel ? `${p.rootLabel} (${s ? s + " " : ""}${w})` : s ? capital(`${s} ${w}`) : p.rootLabel;
    const c = [...slots].sort(); return c.length > 1 || c[0] > 1 ? `${name} colour ${c.join(", ")}` : name;
  }).join(", ");
}
const optionOf = (tab) => (ch.options || {})[tab] ?? (tabs[tab] || {}).default ?? 0;
// the lines of ticks: per item its own colours, then its parts'; clothes first
function areaLines(areas) {
  const menu = (info.menu || []).flatMap((p) => p.rows.flat()), order = (a) => { const i = menu.indexOf(a.copy ? a.tab : placeOf(a.key).root in tabs ? placeOf(a.key).root : a.tab); return i < 0 ? 999 : i; };
  const lines = new Map();
  for (const a of areas.map((a) => [order(a), a]).sort((x, y) => x[0] - y[0]).map((x) => x[1])) {
    const p = placeOf(a.key), id = p.part, l = lines.get(id) || { p, sides: {}, clothes: (info.layer_items || []).some((x) => x === a.tab || x === (tabs[a.tab] || {}).part_of) };
    lines.set(id, l); ((l.sides[p.side] ||= {})[a.slot] = a);
  }
  const out = [];
  for (const l of lines.values()) {
    const { p, sides } = l, paired = sides.right && sides.left, cells = {};
    const tick = (list) => {
      const a = list[0], opt = a.copy ? a.copy.option : optionOf(a.tab), names = colorNames(a.tab, opt), t = tabs[a.tab] || {};
      const own = (a.copy ? a.copy.colors : (ch.colors || {})[a.tab]) || [], def = ((a.copy ? families[a.tab] : t) || {}).default_colors || [];
      const color = own[a.slot] || (def[opt] || [])[a.slot] || null;
      return { keys: list.map((x) => ({ key: x.key, slot: x.slot })), color, text: names[a.slot] || String(a.slot + 1), title: `${whereText(list.map((x) => ({ key: x.key, slot: 0 })))}: ${names[a.slot] || "colour area " + (a.slot + 1)}` };
    };
    if (paired) cells.both = Object.keys(sides.right).filter((s) => sides.left[s]).map((s) => tick([sides.right[s], sides.left[s]]));
    for (const s of ["", "right", "left"]) if (sides[s]) cells[s] = Object.values(sides[s]).map((a) => tick([a]));
    const w = p.partLabel || p.rootLabel, name = paired ? many(w) : w;
    out.push({ name: p.partLabel ? `${p.rootLabel}: ${name}` : name, cells, clothes: l.clothes });
  }
  return out;
}

// ---------------------------------------------------------------- patterns (their own page)
// pattern layers: a tile (white = the layer's colour, black stays) repeated over a colour area of an item, under its
// shading and lines; layers stack in order (the same tile twice in two colours, shifted, makes two-colour checks)
const PATTERN_PAGE = { name: "__patterns", label: "Patterns", color: "8C5AC8", special: "patterns" };
const patternLabel = (id) => ((info.patterns || []).find((q) => q.id === id) || { label: id }).label;
function patternSets() {
  const nth = copyKeys(), of = (l, key) => (l || []).map((e) => ({ e, on: { key: key || e.tab, slot: e.slot || 0 } }));
  return setsOf("patterns", [of(ch.patterns), ...copies().map((c, k) => of(c.patterns, nth[k]))], ["tab", "slot"]);
}
// the sets as character c has them: a tab's in the character's list, an accessory copy's in its own
function writePatterns(c, sets) {
  c.patterns = []; const at = copyKeys(); (c.copies || []).forEach((x) => delete x.patterns);
  sets.forEach((s, i) => s.on.forEach(({ key, slot }) => {
    const e = { ...s.v, slot, group: i + 1 }, k = at.indexOf(key);
    if (k >= 0) (c.copies[k].patterns ||= []).push(e); else c.patterns.push({ ...e, tab: key });
  }));
}
function patternsPage() {
  const box = el("div"), sets = patternSets(), tiles = info.patterns || [];
  const areas = areasKnown.at === bare() ? areasKnown.list : null;
  const again = () => { if (box.isConnected) box.replaceWith(patternsPage()); };
  if (!areas) patternAreas().then(() => { if (areasKnown.at === bare()) again(); });
  const redo = () => { again(); render(); };
  const save = (l) => { writePatterns(ch, l); keepLoose("patterns", l); };
  box.append(el("div", "dim", "Layers draw in order, the last on top. White in a tile takes the layer's colour; black stays black."));
  const body = (s) => {
    const b = el("div", "setbody"), line = el("div", "line"), pat = el("select"), pk = el("button", "pickbtn", "▦");
    for (const q of tiles) { const o = el("option", "", q.label || q.id); o.value = q.id; pat.append(o); }
    pat.title = "The tile"; pat.value = s.v.pattern; pat.onchange = () => { setAll(s, "pattern", pat.value); redo(); };
    pk.title = "Show every tile as a picture, on what is ticked";
    pk.onclick = (e) => {
      e.stopPropagation();
      const on = s.on[0] || (areas && areas[0]); if (!on) return;
      const make = (k) => {
        const c = JSON.parse(JSON.stringify(ch)); c.copies = JSON.parse(JSON.stringify(copies()));
        writePatterns(c, [{ v: { ...s.v, pattern: tiles[k].id }, on: s.on.length ? s.on : [{ key: on.key, slot: on.slot }] }]);
        return { character: c, item: (tabs[on.key] || {}).part_of || on.key };
      };
      openPicker({ name: "Pattern tiles", make }, pk, (k) => { setAll(s, "pattern", tiles[k].id); redo(); }, tiles.map((q, k) => ({ option: k, label: q.label || q.id })), tiles.findIndex((q) => q.id === s.v.pattern));
    };
    line.append(pat, pk, colorControl(() => [s.v.color || "FFFFFF"], (a) => { setAll(s, "color", a[0]); }, 0, render, null, "Pattern colour"));
    b.append(line, ticks(s));
    // size 10-400 % (100 = as drawn), shift -100..100 in the item's own units, turn -180..180
    b.append(patSlider("Scale %", 10, 400, 100, () => Math.round((s.v.scale ?? 1) * 100), (v) => setAll(s, "scale", v / 100)));
    b.append(patSlider("Offset X", -100, 100, 0, () => Math.round(s.v.x ?? 0), (v) => setAll(s, "x", v)));
    b.append(patSlider("Offset Y", -100, 100, 0, () => Math.round(s.v.y ?? 0), (v) => setAll(s, "y", v)));
    b.append(patSlider("Turn °", -180, 180, 0, () => Math.round(s.v.angle ?? 0), (v) => setAll(s, "angle", v)));
    for (const [k, t, tip] of [["curve", "Curve over breasts", "Bend the tiles over the breasts"], ["mirror_x", "Mirror H", "The tile the other way round, left to right (before it is turned)"], ["mirror_y", "Mirror V", "The tile upside down (before it is turned)"]]) {
      const l = el("label", "line"), c = el("input"); c.type = "checkbox"; c.checked = !!s.v[k]; l.title = tip; l.style.width = "auto";
      c.onchange = () => { setAll(s, k, c.checked); render(); };
      l.append(c, el("span", "", t)); b.append(l);
    }
    return b;
  };
  const ticks = (s) => {
    const t = el("div", "ticks");
    if (!areas) { t.append(el("span", "dim", "Looking at what is worn…")); return t; }
    const same = (a) => (o) => o.key === a.key && o.slot === a.slot, has = (a) => s.on.some(same(a));
    const set = (keys, on) => { s.on = on ? [...s.on, ...keys.filter((k) => !has(k))] : s.on.filter((o) => !keys.some((k) => same(k)(o))); openSet.patterns = sets.indexOf(s); save(sets); redo(); };
    const lines = areaLines(areas), body = lines.filter((l) => !l.clothes);
    lines.filter((l) => l.clothes).forEach((l) => t.append(tickLine(l.name, l.cells, has, set)));
    if (body.length) {
      const d = el("details"); d.append(el("summary", "dim", "Hair and body")); body.forEach((l) => d.append(tickLine(l.name, l.cells, has, set)));
      d.open = body.some((l) => Object.values(l.cells).flat().some((x) => x.keys.some(has))); t.append(d);
    }
    // ticked, but taken off or without that colour now: kept for when it is back
    const gone = s.on.filter((o) => !areas.some(same(o)));
    if (gone.length) t.append(el("div", "dim", "Not worn now (kept for when it is on again)"), ...gone.map((o) => tickLine(whereText([o]), { "": [{ keys: [o], text: "", title: "Take the pattern off " + whereText([o]) }] }, has, set)));
    return t;
  };
  box.append(setRows({ kind: "patterns", sets, save, redo, body, name: (s) => patternLabel(s.v.pattern), where: (s) => whereText(s.on),
    head: (s) => { const w = el("span", "tickcolor"); w.style.background = "#" + (s.v.color || "FFFFFF").slice(0, 6); w.title = "Its colour"; return [w]; } }));
  const bar = el("div", "line"), add = el("button", "", "Add layer"), imp = el("button", "", "Import tile…");
  add.disabled = !tiles.length;
  add.onclick = async () => {
    // on what the open (else the last) row is on, else the first clothing worn
    const last = sets[openSet.patterns] || sets[sets.length - 1], lines = areaLines(await patternAreas()), l = lines.find((x) => x.clothes) || lines[0];
    const on = last && last.on.length ? last.on : l ? Object.values(l.cells).find((x) => x.length)[0].keys : [];
    const v = { pattern: tiles[0].id, color: "FFFFFF", scale: 1, angle: 0, x: 0, y: 0, curve: false };
    openSet.patterns = sets.length; save([...sets, { v, on, raw: [] }]); redo();
  };
  imp.title = "Your own tile: an SVG or PNG (white parts take the layer's colour)";
  imp.onclick = () => {
    const f = el("input"); f.type = "file"; f.accept = ".svg,.png";
    f.onchange = async () => {
      const file = f.files[0]; if (!file) return;
      const data = new Uint8Array(await file.arrayBuffer());
      const id = "my:" + file.name.replace(/\.[^.]*$/, "").replace(/[^A-Za-z0-9_-]+/g, "-");
      const m = await call({ type: "pattern", pattern: { id, file: file.name, data, label: file.name.replace(/\.[^.]*$/, "") } });
      if (m.error) { $("status").textContent = `${file.name}: ${m.error}`; return; }
      info = m.info;
      $("status").textContent = `Tile ${file.name} added (${m.added.width} x ${m.added.height})`;
      redo();
    };
    f.click();
  };
  bar.append(add, imp); box.append(bar);
  return box;
}

// a slider showing its real value (min..max), double-click: back to the default
function patSlider(name, min, max, def, get, set) {
  const d = el("div", "slider"), top = el("div", "top"), val = el("span", "dim", String(get()));
  top.append(el("span", "", name), val);
  const r = el("input"); r.type = "range"; r.min = min; r.max = max; r.step = 1; r.value = get();
  r.title = `double-click: ${def}`;
  r.oninput = () => { set(parseInt(r.value, 10)); val.textContent = r.value; render(); };
  r.ondblclick = () => { r.value = def; r.oninput(); };
  d.append(top, r);
  return d;
}

// ---------------------------------------------------------------- the skin in the shape of an item: tan lines, paint
// o: {kind (the character's list), about, noun, first (a tab's name to start with), v (a new row's settings), color, redraw}
function shapeSets(o) {
  const box = el("div", "box");
  const sets = setsOf(o.kind, [(ch[o.kind] || []).map((e) => ({ e, on: { key: e.tab } }))], ["tab", "option"]);
  const redo = () => { box.replaceWith(shapeSets(o)); o.redraw(); };
  const optionIn = (s) => s.raw[0].option || 0;
  // each side has the item's own number of that side (an add-on's left and right can differ); a side without one is left out
  const place = (s, tab, option, sides) => {
    const all = sides.map((side) => (!side || sideOf(tab) === side ? { key: tab, option } : { key: otherName(tab), option: otherSide(tab, otherName(tab), option) })).filter((x) => x.option !== undefined);
    s.on = all.map((x) => ({ key: x.key })); s.raw = all.map((x) => ({ option: x.option }));
  };
  const save = (l) => {
    const made = l.flatMap((s, i) => s.on.map((p, k) => ({ tab: p.key, option: s.raw[k].option || 0, ...s.v, group: i + 1 })));
    if (made.length) ch[o.kind] = made; else delete ch[o.kind];
  };
  const kinds = Object.values(tabs).filter((x) => x.switch && x.count > 1 && x.name !== info.tan_tab && !(sideOf(x.name) === "left" && tabs[otherName(x.name)]));
  const nameOf = (tab) => (sideOf(tab) ? many(noSide(itemLabel(tab))) : itemLabel(tab));
  const sidesOf = (s) => s.on.map((p) => sideOf(p.key));
  const start = (tab) => { const w = tabs[tab] && worn(tabs[tab]); return w ? optionOf(tab) : 0; };
  box.append(el("div", "dim", o.about));
  const body = (s) => {
    const b = el("div", "setbody"), tab = s.on[0].key, t = tabs[tab] || { count: 1 }, line = el("div", "line"), n = el("input"), now = sidesOf(s);
    n.type = "number"; n.min = 1; n.max = t.count; n.value = optionIn(s) + 1; n.style.width = "4em";
    const tip = () => { n.title = (itemLabels[tab] || {})[n.value - 1] || "The item's number"; }; tip();
    // (a number typed: only the entries change, the row stays under the cursor)
    n.oninput = () => {
      const v = Math.max(0, Math.min(t.count - 1, parseInt(n.value || "1", 10) - 1)), was = s.on.length; place(s, tab, v, now);
      save(sets); tip(); if (s.on.length !== was) redo(); else o.redraw();
    };
    n.onchange = redo;
    line.append(el("span", "dim", nameOf(tab)), n, pickButton(() => tabs[tab] && { ...t, current: optionIn(s) }, n));
    if (sideOf(tab) && tabs[otherName(tab)]) {
      const c = el("span", "names"), at = now.length > 1 ? "both" : now[0];
      for (const side of ["both", "right", "left"]) {
        const x = el("button", at === side ? "on" : "", SIDE[side]), want = side === "both" ? ["right", "left"] : [side];
        x.title = side === "both" ? "On both sides" : `Only on the ${side} side`; x.onclick = () => { place(s, tab, optionIn(s), want); if (s.on.length) { save(sets); redo(); } }; c.append(x);
      }
      line.append(c);
    }
    if (o.color) {
      const c = el("input"); c.type = "color"; c.value = "#" + (s.v.color || o.v.color).slice(0, 6);
      c.oninput = () => { s.v.color = c.value.slice(1).toUpperCase(); save(sets); render(); }; line.append(colorPicker(c), hexField(c));
    }
    b.append(line);
    // the shapes to choose from: what is worn first, then every item by its page
    const d = el("details", "ticks"), choose = (k) => { place(s, k.name, start(k.name), sideOf(k.name) ? ["right", "left"] : [""]); save(sets); redo(); };
    d.append(el("summary", "", "Another item's shape…"));
    const names = (title, l) => { if (!l.length) return; const r = el("div", "names"); r.append(el("span", "dim", title)); for (const k of l) { const x = el("button", bothName(k.name) === bothName(tab) ? "on" : "", nameOf(k.name)); x.onclick = () => choose(k); r.append(x); } d.append(r); };
    names("Worn now:", kinds.filter((k) => worn(k)));
    const left = new Set(kinds);
    for (const p of info.menu || []) { const l = kinds.filter((k) => left.has(k) && p.rows.flat().includes(k.name)); l.forEach((k) => left.delete(k)); names(p.label + ":", l); }
    names("Others:", [...left]);
    b.append(d, sliderControl("Amount", 100, o.v.amount, () => s.v.amount ?? 100, (v) => { s.v.amount = v; save(sets); }, o.redraw));
    return b;
  };
  box.append(setRows({ kind: o.kind, sets, save, redo, body, name: (s) => `${sidesOf(s).length > 1 ? nameOf(s.on[0].key) : itemLabel(s.on[0].key)} ${optionIn(s) + 1}`,
    where: (s) => [sidesOf(s).length > 1 ? "both sides" : "", (s.v.amount ?? 100) + "%"].filter(Boolean).join(", "),
    head: (s) => { if (!o.color) return []; const w = el("span", "tickcolor"); w.style.background = "#" + (s.v.color || o.v.color).slice(0, 6); w.title = "Its colour"; return [w]; } }));
  const add = el("button", "", "Add " + o.noun);
  add.onclick = () => {
    const k = kinds.find((x) => worn(x) && o.first.test(x.name)) || kinds.find((x) => o.first.test(x.name)) || kinds[0], s = { v: { ...o.v }, on: [], raw: [] };
    place(s, k.name, start(k.name), sideOf(k.name) ? ["right", "left"] : [""]); openSet[o.kind] = sets.length; save([...sets, s]); redo();
  };
  box.append(add);
  return box;
}
// tan lines: tan in the shape of other items (worn or not), each with its own amount; overlaps add up
const tanLinesControl = () => shapeSets({ kind: "tan_lines", about: "Tan lines: tan in the shape of an item, how much 0-100 (overlaps add up)", noun: "tan line", first: /bra|swim/i, v: { amount: 50 }, redraw: () => changed(info.tan_tab) });
// paint: the skin in the shape of an item (worn or not) towards a colour, under every item; an item drawn with a
// fading gradient fades it (gradient gloves under real gloves). After tan lines and body part colours.
const paintControl = () => shapeSets({ kind: "paint", about: "Paint: skin in the shape of an item, in a colour, under all clothes (an item that fades fades the paint)", noun: "paint", first: /glove/i, v: { color: "301010", amount: 100 }, color: true, redraw: render });

// ---------------------------------------------------------------- body part colours
// body parts in their own skin colour (an arm, a hand...), shaded like the skin; later rows win where parts overlap
function partColorsControl() {
  const box = el("div", "box"), parts = info.body_parts, kind = "part_colors";
  const sets = setsOf(kind, [(ch.part_colors || []).map((e) => ({ e, on: { key: e.part } }))], ["part"]);
  const redo = () => { box.replaceWith(partColorsControl()); render(); };
  const save = (l) => {
    const made = l.flatMap((s, i) => s.on.map((p) => ({ part: p.key, ...s.v, group: i + 1 })));
    if (made.length) ch.part_colors = made; else delete ch.part_colors; keepLoose(kind, l);
  };
  const text = (n) => (parts.find((p) => p.name === n) || {}).label || n;
  const where = (s) => { const m = new Map(); s.on.forEach((o) => { const k = bothName(o.key); m.set(k, [...(m.get(k) || []), o.key]); }); return [...m.values()].map((l) => (l.length > 1 ? "Both " + noSide(text(l[0])).toLowerCase().replace(/^\w+( \w+)*/, many) : text(l[0]))).join(", "); };
  box.append(el("div", "dim", "Body part colours: parts in their own skin colour (later rows win where parts overlap)"));
  const body = (s) => {
    const b = el("div", "setbody"), t = el("div", "ticks"), line = el("div", "line"), c = el("input"), has = (o) => s.on.some((x) => x.key === o.key);
    const set = (keys, on) => { s.on = on ? [...s.on, ...keys.filter((k) => !has(k))] : s.on.filter((x) => !keys.some((k) => k.key === x.key)); openSet[kind] = sets.indexOf(s); save(sets); redo(); };
    c.type = "color"; c.value = "#" + (s.v.color || "C08060").slice(0, 6); c.oninput = () => { setAll(s, "color", c.value.slice(1).toUpperCase()); render(); };
    line.append(colorPicker(c), hexField(c)); b.append(line);
    for (const p of parts.filter((p) => !(sideOf(p.name) === "left" && parts.some((q) => q.name === otherName(p.name))))) {
      const tick = (keys) => [{ keys: keys.map((key) => ({ key })), text: "", title: keys.map(text).join(" and ") }], o = otherName(p.name), l = noSide(p.label || p.name);
      t.append(tickLine(l, sideOf(p.name) && parts.some((q) => q.name === o) ? { both: tick([p.name, o]), right: tick([p.name]), left: tick([o]) } : { "": tick([p.name]) }, has, set));
    }
    b.append(t); return b;
  };
  box.append(setRows({ kind, sets, save, redo, body, name: () => "Colour", where, head: (s) => { const w = el("span", "tickcolor"); w.style.background = "#" + (s.v.color || "C08060").slice(0, 6); w.title = "Its colour"; return [w]; } }));
  const add = el("button", "", "Add body part colour");
  add.onclick = () => { openSet[kind] = sets.length; save([...sets, { v: { color: "5A7FD0" }, on: [{ key: parts[0].name }], raw: [] }]); redo(); };
  box.append(add);
  return box;
}
