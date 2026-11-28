/* Mall Day: UKi in plain SugarCube. Passages are ordinary Twine passages; the shop texts, racks and pills come
 * from shared/mall.json (bundled into uki_data.js as MALL_DATA, the same file the Ren'Py and Godot versions read).
 * The girl ($girl, a plain UKi character object saved with the game) is drawn in the sidebar, over the current
 * room's photo. UKi (WebAssembly) renders in two Web Workers: one for the sidebar picture and catalogue photos,
 * one that renders animation frames ahead of playback. */
Config.history.controls = false;

const PHOTO = 112;
const perPage = () => (matchMedia("(max-width: 800px)").matches ? 9 : 8); // 3 x 3 on phones, 4 x 2 on computers
const V = () => State.variables;

/* ---- workers ---- */
class Painter {
  constructor(src, wasm, pack) {
    this.worker = new Worker(URL.createObjectURL(new Blob([src], { type: "text/javascript" })));
    this.next = 1;
    this.waiting = new Map();
    this.ready = new Promise((ok, fail) => {
      this.worker.onmessage = (e) => {
        const m = e.data;
        if (m.type === "ready") return m.error ? fail(new Error(m.error)) : ok(m.info);
        const w = this.waiting.get(m.id);
        this.waiting.delete(m.id);
        if (w) m.error ? w.fail(new Error(m.error)) : w.ok(URL.createObjectURL(new Blob([m.png], { type: m.mime || "image/png" })));
      };
    });
    this.worker.postMessage({ type: "init", wasm, pack });
  }
  render(spec, svg = false) {
    const id = this.next++;
    return new Promise((ok, fail) => {
      this.waiting.set(id, { ok, fail });
      this.worker.postMessage({ type: "render", id, character: spec.character, options: spec.options, svg });
    });
  }
}

const cache = new Map(); // key -> Promise<object URL>
function cached(key, painter, spec, svg = false) {
  if (cache.has(key)) return cache.get(key);
  const p = painter.render(spec, svg);
  cache.set(key, p);
  if (cache.size > 500) {
    const [k, old] = cache.entries().next().value;
    cache.delete(k);
    old.then((u) => URL.revokeObjectURL(u), () => {});
  }
  return p;
}

function here() { return setup.mall && setup.mall.places[V().where]; }

/* ---- the sidebar: the room's photo with the girl over it ---- */
function sidebar() {
  let s = $("#girl-side");
  if (!s.length) s = $('<div id="girl-side"><img id="girl-img" alt=""></div>').prependTo("#ui-bar-body");
  return s;
}

/* the girl: a still, or a loop of frames the animation worker renders ahead */
let still = "", stillUrl = null, loop = null;
function drawGirl() {
  if (!setup.mall) return;
  const p = here();
  sidebar().css("background-image", p ? `url("shared/bg/${p.bg}.jpg")` : "none");
  const key = "s" + JSON.stringify([V().girl, V().where, V().undressed]);
  still = key;
  cached(key, setup.ui, setup.mall.spriteSpec(V().girl, p, V().undressed), true).then((u) => {
    if (still !== key) return;
    stillUrl = u;
    if (!loop) $("#girl-img").attr("src", u);
  });
  startLoop();
}
function booth() { return setup.mall.data.places.find((p) => p.animations).animations; }
function startLoop() {
  const b = booth(), move = b.moves.find((m) => m.name === V().anim) || null, blink = V().blink ? b.blink : null;
  const key = JSON.stringify([V().girl, V().where, V().undressed, V().anim, V().fps, V().blink]);
  if (loop && loop.key === key) return;
  if (loop) loop.stop = true;
  loop = null;
  if (!move && !blink) return;
  const n = Math.max(1, Math.round(setup.mall.loopLength(move, blink) * V().fps));
  const l = { key, frames: new Array(n).fill(null), ready: 0, stop: false, fps: V().fps, t0: performance.now() };
  loop = l;
  const girl = JSON.parse(JSON.stringify(V().girl)), place = here(), und = V().undressed;
  (async () => {
    const same = new Map(); // frames with the same pose (eyes open between blinks) are rendered once
    for (let i = 0; i < n && !l.stop; i++) {
      const pose = setup.mall.poseAt(girl, move, i / l.fps, blink), k = JSON.stringify(pose);
      if (!same.has(k)) same.set(k, setup.anim.render(setup.mall.spriteSpec(pose, place, und), true));
      l.frames[i] = await same.get(k);
      l.ready = i + 1;
    }
  })();
}
function tick(now) {
  if (loop) {
    // play the loop once all of it is rendered (a part-made loop would replay its first frames too often)
    if (loop.ready === loop.frames.length && !loop.started) { loop.started = true; loop.t0 = now; }
    const u = loop.started ? loop.frames[Math.floor(((now - loop.t0) / 1000) * loop.fps) % loop.ready] : stillUrl;
    const img = document.getElementById("girl-img");
    if (u && img && img.getAttribute("src") !== u) img.setAttribute("src", u);
  }
  requestAnimationFrame(tick);
}
requestAnimationFrame(tick);

/* ---- a small HSV colour picker: hue, saturation and brightness sliders, each showing the colours it moves
 * through (and following the other two), plus a preview; onPick(hex "RRGGBB") on every change ---- */
function hsvPicker(box, hex, onPick) {
  const n = parseInt(hex, 16), r = (n >> 16) / 255, g = ((n >> 8) & 255) / 255, b = (n & 255) / 255;
  const mx = Math.max(r, g, b), d = mx - Math.min(r, g, b);
  let h = d === 0 ? 0 : mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  const hsv = { h: ((h * 60) + 360) % 360, s: mx ? d / mx : 0, v: mx };
  const css = (H, S, V) => {
    const f = (k) => { const q = (k + H / 60) % 6; return V - V * S * Math.max(0, Math.min(q, 4 - q, 1)); };
    return "#" + [f(5), f(3), f(1)].map((x) => Math.round(x * 255).toString(16).padStart(2, "0")).join("").toUpperCase();
  };
  const preview = $('<div class="preview">').appendTo(box);
  const bars = $('<div class="bars">').appendTo(box);
  const rows = {};
  for (const [k, label, max] of [["h", "Hue", 360], ["s", "Saturation", 100], ["v", "Brightness", 100]]) {
    const row = $('<label>').appendTo(bars);
    $("<span>").text(label).appendTo(row);
    rows[k] = $('<input type="range" min="0">').attr("max", max).val(k === "h" ? hsv.h : hsv[k] * 100).appendTo(row)
      .on("input", (e) => { hsv[k] = k === "h" ? +e.target.value : e.target.value / 100; paint(); onPick(css(hsv.h, hsv.s, hsv.v).slice(1)); });
  }
  function paint() {
    const steps = (fn) => "linear-gradient(to right," + Array.from({ length: 13 }, (_, i) => fn(i / 12)).join(",") + ")";
    rows.h.css("background", steps((x) => css(x * 360, 1, 1)));
    rows.s.css("background", steps((x) => css(hsv.h, x, hsv.v)));
    rows.v.css("background", steps((x) => css(hsv.h, hsv.s, x)));
    preview.css("background", css(hsv.h, hsv.s, hsv.v));
  }
  paint();
}

/* ---- macros ---- */
// <<lines "place id" | "ending">>: the scenario's lines as paragraphs
Macro.add("lines", {
  handler() {
    const id = this.args[0];
    const lines = id === "ending" ? setup.mall.data.ending : (setup.mall.places[id].say || []);
    for (const [who, what] of lines) {
      const p = $("<p>").appendTo(this.output);
      if (who) $("<b>").text(who + ": ").appendTo(p);
      $("<span>").text(what).appendTo(p);
    }
  },
});

// <<shop "place id">>: racks, catalogue photos (live UKi renders), colours, toggles
Macro.add("shop", {
  handler() {
    const place = setup.mall.places[this.args[0]], m = setup.mall;
    const box = $('<div class="shop">').appendTo(this.output);
    let r = 0, page = 0;
    function changed() { build(); drawGirl(); }
    // colour and opacity: applied once the user stops adjusting for a moment; only the girl is redrawn, so the
    // picker and slider stay as they are while being used
    const timers = {};
    const settle = (k, apply) => (e) => {
      clearTimeout(timers[k]);
      timers[k] = setTimeout(() => { apply(e); drawGirl(); }, 300);
    };
    let openPick; // the colour slot whose picker is unfolded
    function build() {
      const rack = place.racks[r], n = m.count(rack), pages = Math.ceil(n / perPage()), girl = V().girl;
      box.empty();
      const tabs = $('<div class="racks">').appendTo(box);
      place.racks.forEach((rk, k) => $("<button>").text(rk.name).toggleClass("on", k === r).appendTo(tabs).on("click", () => { r = k; page = 0; build(); }));
      if (!rack.dye) {
        const row = $('<div class="photos">').appendTo(box);
        $('<button class="arrow">').text("‹").appendTo(row).on("click", () => { page = (page + pages - 1) % pages; build(); });
        const grid = $('<div class="grid">').appendTo(row);
        const cur = m.current(girl, rack);
        for (let i = page * perPage(); i < Math.min(n, page * perPage() + perPage()); i++) {
          const b = $('<button class="photo">').toggleClass("on", i === cur).appendTo(grid).on("click", () => { m.apply(V().girl, rack, i); changed(); });
          const img = $("<img>").appendTo(b);
          const key = "p" + JSON.stringify([girl, place.id, rack.name, i, V().undressed]);
          cached(key, setup.ui, m.photoSpec(girl, place, rack, i, PHOTO, V().undressed), true).then((u) => img.attr("src", u));
        }
        $('<button class="arrow">').text("›").appendTo(row).on("click", () => { page = (page + 1) % pages; build(); });
      }
      if (!rack.fixed && !rack.dye && !rack.presets) {
        $("<button>").text(m.worn(girl, rack) ? "Take off" : "Put on").appendTo(box).on("click", () => { m.toggle(V().girl, rack); changed(); });
      }
      for (const slot of m.colorRows(rack)) {
        const row = $('<div class="swatches">').toggleClass("small", slot !== 0 && slot !== null).appendTo(box);
        for (const hex of m.palette(rack)) {
          $('<button class="swatch">').css("background", "#" + hex).appendTo(row).on("click", () => { m.paint(V().girl, rack, hex, slot); changed(); });
        }
        // any colour: "Custom" unfolds a small HSV picker under the row (the swatches are saved colours)
        const now = (m.slotColors(V().girl, rack, slot).find((x) => x) || m.palette(rack)[0]).slice(0, 6);
        const custom = $('<button class="pick">').text("Custom").css("border-color", "#" + now).appendTo(row);
        const panel = $('<div class="picker">').insertAfter(row).toggle(openPick === slot);
        custom.on("click", () => { openPick = openPick === slot ? undefined : slot; box.find(".picker").not(panel).hide(); panel.toggle(openPick === slot); });
        hsvPicker(panel, now, settle(slot, (hex) => { m.paint(V().girl, rack, hex, slot); custom.css("border-color", "#" + hex); }));
        if (!rack.dye) {
          // opacity: below 100% the item turns see-through and shows what it covers
          $('<label class="alpha">').text("Opacity").appendTo(row);
          $('<input type="range" class="alpha" min="0" max="255">').val(m.alphaOf(V().girl, rack, slot)).appendTo(row)
            .on("input change", settle("a" + slot, (e) => m.setAlpha(V().girl, rack, slot, +e.target.value)));
        }
      }
      if (place.animations) {
        const a = place.animations, row = $('<div class="moves">').appendTo(box);
        for (const mv of a.moves) {
          $("<button>").text(mv.name).toggleClass("on", V().anim === mv.name).appendTo(row).on("click", () => { V().anim = V().anim === mv.name ? null : mv.name; changed(); });
        }
        $("<button>").text("Blink").toggleClass("on", V().blink).appendTo(row).on("click", () => { V().blink = !V().blink; changed(); });
        const fr = $('<div class="moves">').appendTo(box);
        for (const f of a.fps) $("<button>").text(f + " fps").toggleClass("on", V().fps === f).appendTo(fr).on("click", () => { V().fps = f; changed(); });
      }
      if (place.undress) {
        $("<button>").text(V().undressed ? place.undress.off : place.undress.on).appendTo(box).on("click", () => { V().undressed = !V().undressed; changed(); });
      }
    }
    build();
  },
});

// <<pills "place id">>: one button per pill
Macro.add("pills", {
  handler() {
    const place = setup.mall.places[this.args[0]];
    const box = $('<div class="pills">').appendTo(this.output);
    for (const pill of place.pills) {
      $("<button>").text(pill.name).appendTo(box).on("click", () => { setup.mall.takePill(V().girl, pill); drawGirl(); });
    }
  },
});

/* ---- every passage: which room we are in ---- */
$(document).on(":passagestart", (ev) => {
  if (!setup.mall) return;
  if (!V().girl) V().girl = setup.mall.newGirl();
  const name = ev.passage.name;
  V().where = name === "end" ? "home" : (setup.mall.places[name] ? name : V().where);
  V().undressed = false;
  if (name !== "photobooth") V().anim = null;
});
$(document).on(":passagedisplay", drawGirl);

/* ---- the art pack: uki_pack.js beside the page (made by "Play Mall Day.bat" on Windows), else one this browser
 * stored earlier, else the player picks their kkl.ukpack file (any device: phones too). A picked pack is kept in
 * the browser (IndexedDB), so it is asked for once. ---- */
const PACK_DB = "uki-mall-day", PACK_STORE = "pack";
function packDb() {
  return new Promise((ok, fail) => {
    const r = indexedDB.open(PACK_DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore(PACK_STORE);
    r.onsuccess = () => ok(r.result);
    r.onerror = () => fail(r.error);
  });
}
async function storedPack(bytes) {
  try {
    const db = await packDb();
    return await new Promise((ok, fail) => {
      const t = db.transaction(PACK_STORE, bytes === undefined ? "readonly" : "readwrite"), st = t.objectStore(PACK_STORE);
      const r = bytes === undefined ? st.get("kkl") : bytes === null ? st.delete("kkl") : st.put(bytes, "kkl");
      r.onsuccess = () => ok(r.result);
      r.onerror = () => fail(r.error);
    });
  } catch (e) {
    return undefined; // private mode or storage off: the player picks the pack each time
  }
}
function pickPack(problem) {
  return new Promise((ok) => {
    const box = $('<div id="pack-pick">').appendTo(document.body);
    $("<h2>").text("Mall Day needs an art pack").appendTo(box);
    $("<p>").text("Kisekae's art is not included. Make kkl.ukpack once with the UKi Pack Maker (on a Windows PC: " +
      "double-click its make-pack.bat), copy it to this device, then choose it here. It is kept in this browser, so " +
      "this is asked once.").appendTo(box);
    if (problem) $('<p class="problem">').text(problem).appendTo(box);
    const input = $('<input type="file" accept=".ukpack,application/octet-stream">').hide().appendTo(box);
    $("<button>").text("Choose kkl.ukpack").appendTo(box).on("click", () => input.trigger("click"));
    input.on("change", async () => {
      const f = input[0].files[0];
      if (!f) return;
      const bytes = new Uint8Array(await f.arrayBuffer());
      box.remove();
      ok(bytes);
    });
  });
}
async function findPack() {
  try {
    await importScripts("uki_pack.js");
    return { bytes: Uint8Array.from(atob(window.UKI_PACK_B64), (c) => c.charCodeAt(0)), picked: false };
  } catch (e) { /* not beside the page */ }
  const kept = await storedPack();
  if (kept) return { bytes: kept, picked: true };
  return { bytes: await pickPack(), picked: true, fresh: true };
}

/* ---- start: the data, then UKi in its workers (the story waits on the loading screen). Two workers (one for the
 * sidebar and photos, one rendering animation frames ahead) on computers; one on phones and small devices, where
 * every worker holds its own copy of the unpacked pack (a few hundred MB). ---- */
const lock = LoadScreen.lock();
const small = /Android|iPhone|iPad|Mobile/i.test(navigator.userAgent) || (navigator.deviceMemory || 8) <= 4;
async function start(problem) {
  const found = problem ? { bytes: await pickPack(problem), picked: true, fresh: true } : await findPack();
  const wasm = Uint8Array.from(atob(window.UKI_WASM_B64), (c) => c.charCodeAt(0));
  setup.ui = new Painter(window.UKI_WORKER_SRC, wasm, found.bytes);
  setup.anim = small ? setup.ui : new Painter(window.UKI_WORKER_SRC, wasm, found.bytes);
  try {
    const info = await setup.ui.ready;
    if (setup.anim !== setup.ui) await setup.anim.ready;
    if (found.fresh) await storedPack(found.bytes);
    return info;
  } catch (e) {
    if (!found.picked) throw e;
    // a picked pack that will not load: forget it and ask again
    setup.ui.worker.terminate();
    if (setup.anim !== setup.ui) setup.anim.worker.terminate();
    await storedPack(null);
    return start("That file is not a UKi pack (" + e.message + "). Choose kkl.ukpack again.");
  }
}
importScripts("uki_data.js")
  .then(() => start())
  .then((info) => {
    setup.mall = new MallLogic.Mall(info, window.MALL_DATA);
    LoadScreen.unlock(lock);
  })
  .catch((e) => { LoadScreen.unlock(lock); UI.alert("UKi failed to load: " + e.message); });
