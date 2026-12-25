// Headless check of the asset editor page (UKi Asset Editor.html): pack tree, a new pack, a new skirt from its kind,
// a rectangle drawn with the mouse and moved, saved into the pack and drawn by the engine; a base hairstyle shown
// solid over the faded character; pack and unpack.
//   node asset_drive.js <browser.exe> <UKi Asset Editor.html> <outdir>
const { spawn } = require("child_process");
const path = require("path");
const fs = require("fs");

const [browser, html, outdir] = process.argv.slice(2);
fs.mkdirSync(outdir, { recursive: true });
const page = "file:///" + path.resolve(html).split(path.sep).join("/").replace(/ /g, "%20");
const proc = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=9335", "--user-data-dir=" + path.resolve(outdir, "profile"),
  "--window-size=1700,950", "--force-device-scale-factor=1", page], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = false;
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) failed = true; };

(async () => {
  let ws;
  for (let i = 0; i < 50 && !ws; i++) {
    try {
      const t = (await (await fetch("http://127.0.0.1:9335/json")).json()).find((t) => t.type === "page");
      if (t) ws = new WebSocket(t.webSocketDebuggerUrl);
    } catch (e) { await sleep(300); }
  }
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const pending = {};
  ws.addEventListener("message", (m) => {
    const d = JSON.parse(m.data);
    if (pending[d.id]) { pending[d.id](d); delete pending[d.id]; }
    if (d.method === "Runtime.exceptionThrown") { failed = true; console.log("EXC", JSON.stringify(d.params.exceptionDetails).slice(0, 900)); }
  });
  const send = (method, params) => new Promise((r) => { const i = ++id; pending[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const js = async (e) => { const r = await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.result && r.result.exceptionDetails) { failed = true; console.log("JS ERROR", JSON.stringify(r.result.exceptionDetails).slice(0, 700)); } return r.result && r.result.result ? r.result.result.value : undefined; };
  const shot = async (n) => { const r = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(outdir, n + ".png"), Buffer.from(r.result.data, "base64")); console.log("shot", n); };
  const mouse = (type, x, y) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const idle = async () => { for (let i = 0; i < 200; i++) { if (await js("!busy && !working && !detailsBusy && !(edit && edit.dirty)")) break; await sleep(150); } await sleep(500); };
  await send("Runtime.enable", {});
  for (let i = 0; i < 240; i++) { if (await js("typeof info !== 'undefined' && !!info && document.getElementById('tree').children.length > 0")) break; await sleep(250); }
  await idle();
  await js("ask = async (t, v) => v; choose = async () => 0;");   // dialogs take their first answer
  await shot("b0_start");
  // the stage really shows the character (the graphics card path draws in the worker: a blank picture passed before)
  const stagePx = () => js("(() => { const c = document.getElementById('pic'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 3; i < d.length; i += 4) if (d[i] > 0) n++; return n; })()");
  check(await stagePx() > 5000, "the stage shows the character: " + await stagePx() + " px, graphics card " + await js("gpu"));
  await js("(async () => { addons.push(newPackObj('me.test')); await restack(); })()");
  await js("newItem(addons[0], 'Skirt')");
  await idle();
  check(await js("sel && sel.ref === 'me.test:item1'"), "new skirt selected");
  check(await stagePx() > 5000, "the stage shows the character with an item chosen: " + await stagePx() + " px");
  check(await js("slots.length >= 2"), "skirt parts listed: " + await js("slots.map(s => s.path.split('/').pop() + 'x' + s.frames).join(' ')"));
  // the rectangle tool, dragged on the stage at the part's origin
  await js("tool = 'rect'; showDetails()");
  await idle();
  const at = await js("(() => { const m = edit.art.getScreenCTM(); const r = guide.getBBox(); const a = new DOMPoint(r.x, r.y).matrixTransform(m), b = new DOMPoint(r.x + r.width, r.y + r.height).matrixTransform(m); return [a.x, a.y, b.x, b.y]; })()");
  await mouse("mousePressed", at[0], at[1]);
  for (let k = 1; k <= 5; k++) await mouse("mouseMoved", at[0] + (at[2] - at[0]) * k / 5, at[1] + (at[3] - at[1]) * k / 5);
  await mouse("mouseReleased", at[2], at[3]);
  await idle();
  check(await js("pieces().length === 1"), "rectangle drawn: " + await js("pieces().length + ' ' + pieces().map(p => p.id || p.getAttribute('data-name')).join(',')"));
  check(await js("(() => { const t = editTarget(false); return !!(t && Object.keys(t.e.slots || {}).length); })()"), "frame saved into the item");
  check(await js("(async () => { const p = await itemPicture(); let n = 0; for (let i = 3; i < p.item.length; i += 4) if (p.item[i] > 200) n++; return n > 500; })()"), "engine draws the new art");
  // an Inkscape file: layer groups, every path with its own id; roles from labels, English ids and groups
  const ink = await js(`(() => {
    const keep = [...edit.art.childNodes]; for (const n of keep) n.remove();
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 40 40">' +
      '<g inkscape:groupmode="layer" id="layer1" inkscape:label="Layer 1" transform="translate(5 0)" style="fill:#00ff00">' +
      '<g id="g7" inkscape:label="fill2"><path id="path1" d="M0 0 L10 0 L10 10 Z"/><path id="path2" d="M0 5 L10 5 L5 10 Z"/></g>' +
      '<path id="path3" inkscape:label="line" d="M0 0 L20 20" stroke="#000" fill="none"/>' +
      '<path id="shade1-a" d="M0 0 L5 0 L0 5 Z" fill="#880000"/><path id="path4" d="M1 1 L4 1 L1 4 Z"/></g>' +
      '<path id="path9" d="M2 2 L6 2 L2 6 Z" fill="#0000ff"/></svg>';
    importSvgPieces(new DOMParser().parseFromString(svg, "image/svg+xml").documentElement);
    const ids = pieces().map((p) => p.id + ":" + p.children.length);
    const fill = pieces()[3] && pieces()[3].firstElementChild.getAttribute("fill");
    const tr = pieces()[0] && pieces()[0].getAttribute("transform");
    const eng = toEnglishIds(serialize()).match(/id="[^"]*"/g);
    const loose = pieces()[4] && pieces()[4].getAttribute("transform");
    // a file the editor wrote (data-uki) keeps its own coordinates: no centring on the page
    edit.art.innerHTML = "";
    importSvgPieces(new DOMParser().parseFromString(toEnglishIds('<svg xmlns="http://www.w3.org/2000/svg" viewBox="100 100 10 10"><g id="color0_0"><path d="M0 0 L5 0 L5 5 Z"/></g></svg>'), "image/svg+xml").documentElement);
    const own = pieces()[0] && (pieces()[0].id + " " + pieces()[0].getAttribute("transform"));
    edit.art.innerHTML = ""; edit.art.append(...keep);
    return { ids, fill, tr, eng, loose, own };
  })()`);
  check(JSON.stringify(ink.ids) === JSON.stringify(["color1_0:2", "sen_0:1", "kage0_0:1", "piece_0:1", "piece_1:1"]), "Inkscape file: roles from label, group and English id: " + JSON.stringify(ink));
  check(/matrix\(1 0 0 1 0 0\)/.test(ink.loose || "") && ink.own === "color0_0 matrix(1 0 0 1 0 0)", "Inkscape file: a loose shape after a moved layer stays in place; the editor's own file is not re-centred: " + ink.loose + " / " + ink.own);
  check(ink.fill === "rgb(0, 255, 0)" && /matrix\(1 0 0 1 5 0\)/.test(ink.tr || ""), "Inkscape file: layer style and transform kept");
  check((ink.eng || []).filter((x) => !/path/.test(x)).join() === 'id="fill2-0",id="line-0",id="shade1-0",id="piece_0",id="piece_1"', "download uses English names: " + (ink.eng || []).join());
  // move it with the select tool
  await js("tool = 'select'; showDetails()");
  await idle();
  const c = await js("(() => { const r = edit.selPiece ? edit.selPiece.getBoundingClientRect() : pieces()[0].getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()");
  const before = await js("pieces()[0].getAttribute('transform')");
  await mouse("mousePressed", c[0], c[1]);
  for (let k = 1; k <= 4; k++) await mouse("mouseMoved", c[0] + 8 * k, c[1]);
  await mouse("mouseReleased", c[0] + 32, c[1]);
  await idle();
  check(await js("pieces()[0].getAttribute('transform')") !== before, "piece moved: " + await js("pieces()[0].getAttribute('transform')"));
  // Ctrl+Z with a slider focused (as a person would after touching one), then Ctrl+Y
  await js("document.getElementById('restAlpha').focus()");
  const key = async (k, code) => { await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: code === "KeyZ" ? 90 : 89, modifiers: 2 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, modifiers: 2 }); };
  await key("z", "KeyZ"); await idle();
  check(await js("pieces()[0].getAttribute('transform')") === before, "Ctrl+Z undoes (slider focused)");
  await key("y", "KeyY"); await idle();
  check(await js("pieces()[0].getAttribute('transform')") !== before, "Ctrl+Y redoes");
  // several pieces move together: a second piece, all selected, one dragged
  await js("(() => { snapshot(); newPiece('M -5 -5 L 5 -5 L 5 5 Z'); setSelection(pieces()); tool = 'select'; drawOverlay(); })()");
  check(await js("document.querySelectorAll('#handles *').length") > 4, "several selected: one box with handles around them");
  const tr0 = await js("pieces().map((g) => { const m = pieceMatrix(g); return [m.e, m.f]; })");
  const c2 = await js("(() => { const r = pieces()[0].getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()");
  await mouse("mousePressed", c2[0], c2[1]);
  for (let k = 1; k <= 5; k++) await mouse("mouseMoved", c2[0] + 6 * k, c2[1] + 4 * k);
  await mouse("mouseReleased", c2[0] + 30, c2[1] + 20);
  await idle();
  const tr1 = await js("pieces().map((g) => { const m = pieceMatrix(g); return [m.e, m.f]; })");
  const d = tr0.map((a, i) => [tr1[i][0] - a[0], tr1[i][1] - a[1]]);
  check(d.length === 2 && d.every((x) => Math.abs(x[0] - d[0][0]) < 0.01 && Math.abs(x[1] - d[0][1]) < 0.01) && Math.abs(d[0][0]) > 1, "all selected pieces move together: " + JSON.stringify(d));
  // a drag over empty space selects what it touches
  await js("(() => { clearSel(); drawOverlay(); })()");
  const ovr = await js("(() => { const b = pieces().map((g) => g.getBoundingClientRect()); return [Math.min(...b.map((r) => r.left)) - 12, Math.min(...b.map((r) => r.top)) - 12, Math.max(...b.map((r) => r.right)) + 12, Math.max(...b.map((r) => r.bottom)) + 12]; })()");
  await mouse("mousePressed", ovr[0], ovr[1]);
  for (let k = 1; k <= 5; k++) await mouse("mouseMoved", ovr[0] + (ovr[2] - ovr[0]) * k / 5, ovr[1] + (ovr[3] - ovr[1]) * k / 5);
  await mouse("mouseReleased", ovr[2], ovr[3]);
  check(await js("selPieces().length") === 2, "a drag over empty space selects the pieces it touches: " + await js("selPieces().length"));
  await js("(async () => { await restoreSnap(undoStack, redoStack); await restoreSnap(undoStack, redoStack); await commitNow(); })()");
  await idle();
  check(await js("pieces().length") === 1, "undo takes the extra piece back: " + await js("pieces().length"));

  await shot("b1_drawn");
  // a base hairstyle: the item solid, the rest faded
  await js("selectItem('base', 'Hair', packItems('base', 'Hair')[3])");
  await idle();
  check(await js("(async () => { const p = await itemPicture(); let n = 0; for (let i = 3; i < p.item.length; i += 4) if (p.item[i] > 200) n++; return n > 1000; })()"), "hair drawn as the item");
  check(await js("slots.length <= 4 && slots.some(s => s.path === 'chara/head/hair')"), "hair is one part (+ its outline and the pieces beside its highlight clips): " + await js("slots.map(s => s.path.split('/').pop()).join(' ')"));
  check(await js("(() => { const r = $('pic').getBoundingClientRect(), s = $('stage').getBoundingClientRect(); const p = lastPic; let n = 0; return r.right > s.left && r.left < s.right && zoom <= 4; })()"), "zoomed to the item, at most 4x (" + await js("zoom") + ")");
  await shot("b2_hair");
  // click on the hair on the stage: a piece gets selected and shows handles
  // a screen point inside a hair piece (where a person would click: on the hair)
  const hp = await js(`(() => { const r = edit.art.getBoundingClientRect(); for (let y = r.y + 4; y < r.bottom; y += 6) for (let x = r.x + 4; x < r.right; x += 6) if (pickAt(x, y)) return [x, y]; return null; })()`);
  check(!!hp, "a point inside a hair piece: " + JSON.stringify(hp));
  await mouse("mousePressed", hp[0], hp[1]); await mouse("mouseReleased", hp[0], hp[1]);
  await idle();
  check(await js("!!edit.selPiece"), "clicking the hair selects a piece: " + await js("edit.selPiece && edit.selPiece.id"));
  check(await js("document.querySelectorAll('#handles *').length") > 4, "the selected piece shows its box and handles");
  check(await js("!edit.dirty && !addons.some(a => a.changesOf && a.items.override.some(o => o.item === sel.ref))"), "a click alone changes nothing");
  await shot("b2b_hair_clicked");
  await js("tool = 'points'; showDetails()"); await idle();
  check(await js("document.querySelectorAll('#handles rect').length") > 4, "edit points shows the piece's points: " + await js("document.querySelectorAll('#handles rect').length"));
  await shot("b2c_hair_points");
  // choosing a frame poses the character: base skirt 5, its back half, a frame other than the one shown
  await js("selectItem('base', 'Skirt', packItems('base', 'Skirt')[5])");
  await idle();
  const t0 = Date.now();
  const table = await js("framePoses(slots[slotIdx]).then(t => Object.keys(t).map(Number))");
  console.log("frames with a pose:", table && table.join(","), (Date.now() - t0) + " ms");
  const want = table && table.find((f) => f !== 2);
  await js(`(async () => { const s = slots[slotIdx]; const t = await framePoses(s); ch = t[${want}]; frameOf[s.path] = ${want}; showPage(page); await render(); })()`);
  await idle();
  check(await js(`asset({ op: 'shown', character: ch, paths: [slots[slotIdx].path] }).then(r => r[0])`) === want, "frame " + want + " shows after choosing it");
  await shot("b3_frame");
  // all frames side by side: one picture per frame, clicking one goes to it
  await js("allFramesOpen = true; showDetails()"); await idle();
  const nfr = await js("slots[slotIdx].frames");
  for (let i = 0; i < 60 && (await js("document.querySelectorAll('#details .frames .fr img').length")) < nfr; i++) await sleep(250);
  check(await js("document.querySelectorAll('#details .frames .fr img').length") === nfr, "all " + nfr + " frames shown side by side");
  check(await js("document.querySelector('#details .frames .fr.on span').textContent") === String(want), "the frame shown is marked");
  const other = table.find((f) => f !== want) || 1;
  await js(`document.querySelectorAll('#details .frames .fr')[${other - 1}].click()`); await idle();
  check(await js("frameOf[slots[slotIdx].path]") === other, "clicking frame " + other + " goes to it");
  await shot("b3b_all_frames");
  // All poses of an item: every drawing of its parts some pose shows (right shoe 1: foot, lower leg and the leg piece
  // over clothes, each with its own art in a leg pose), by part; clicking one picks the part and poses the character
  await js("selectItem('base', 'RightShoe', packItems('base', 'RightShoe')[0])"); await idle();
  await js("allPosesOpen = true; showDetails()"); await idle();
  for (let i = 0; i < 80 && !(await js("!!document.querySelector('#details .frames')")); i++) await sleep(250);
  await sleep(1500);
  const groups = await js("[...document.querySelectorAll('#details .box b')].map(b => b.textContent).filter(x => /drawings?$/.test(x) || x.includes('·')).join(' | ')");
  const ncell = await js("document.querySelectorAll('#details .frames .fr').length");
  for (let i = 0; i < 60 && (await js("document.querySelectorAll('#details .frames .fr img').length")) < ncell; i++) await sleep(250);
  check(ncell >= 6 && await js("document.querySelectorAll('#details .frames .fr img').length") === ncell, "right shoe 1: " + ncell + " drawings shown by part: " + groups);
  // the foot part's pose drawing (its second)
  const fi = await js("slots.findIndex(s => s.path.endsWith('foot/actual/foot/Kutu'))");
  await js(`[...document.querySelectorAll('#details .frames')][${fi}].querySelectorAll('.fr')[1].click()`); await idle();
  check(await js(`slotIdx === ${fi} && keyOf(slots[slotIdx]).includes('@') && [...document.querySelectorAll('#details .frames')][${fi}].querySelectorAll('.fr')[1].classList.contains('on')`), "clicking the foot's pose drawing picks the part and poses the character: " + await js("keyOf(slots[slotIdx])"));
  await shot("b3c_all_poses");
  await js("allPosesOpen = false");
  await js("allFramesOpen = false");
  // an undershirt under a shirt, a sweater and a jacket: what covers it comes off in the view, not on the character
  await js("ch = { options: { Undershirt: 3, Sweater: 2, Jacket: 2, Shirt: 1 }, worn: { Undershirt: true, Sweater: true, Jacket: true, Shirt: true } }; showPage(page)");
  await js("selectItem('base', 'Undershirt', packItems('base', 'Undershirt')[3])");
  await idle();
  const st = await js("strip.join(',')");
  check(["Jacket", "Sweater", "Shirt"].every((t) => st.split(",").includes(t)), "covering clothes taken off in the view: " + st);
  check(await js("ch.worn.Jacket === true && vch().worn.Jacket === false"), "the character keeps them on");
  check(await js("(async () => { const p = await itemPicture(); let n = 0; for (let i = 3; i < p.item.length; i += 4) if (p.item[i] > 200) n++; return n > 3000; })()"), "undershirt drawn whole");
  check(await js("!!document.querySelector('#details .slotBtn') && !!document.querySelector('#details .tools')"), "details complete (parts, tools)");
  check(await js("[...document.querySelectorAll('#details .slotBtn')].some(b => b.textContent.startsWith('Chest, right'))"), "readable part names: " + await js("[...document.querySelectorAll('#details .slotBtn')].map(b => b.textContent.split('  ')[0]).join(' | ')"));
  await js("[...document.querySelectorAll('#details .slotBtn')].find(b => b.textContent.startsWith('Chest, right: main')).click()");
  for (let i = 0; i < 60 && !(await js("!!edit && edit.slot === slots[slotIdx].path")); i++) await sleep(500);   // the part's check and frame load
  await idle();
  check(await js("[...document.querySelectorAll('#details .piece select')].some(x => x.value !== 'fixed')"), "chest pieces keep their colour roles");
  await shot("b5_undershirt");
  // a body item under clothes: the chest
  await js("ch = { options: { Undershirt: 3, Sweater: 2, Jacket: 2, Shirt: 1 }, worn: { Undershirt: true, Sweater: true, Jacket: true, Shirt: true } }; showPage(page)");
  await js("selectItem('base', 'Breasts', packItems('base', 'Breasts')[0])");
  await idle();
  const bs = await js("strip.join(',')");
  check(["Jacket", "Sweater", "Shirt", "Undershirt"].every((t) => bs.split(",").includes(t)), "editing the chest takes the tops off: " + bs);
  // a part hidden now: choosing it sets up what shows it
  const hid = await js("shownNow.findIndex(v => !v)");
  if (hid >= 0) {
    const nm = await js(`slots[${hid}].label`);
    await js(`document.querySelectorAll('#details .slotBtn')[${hid}].click()`);
    await idle(); await sleep(1500); await idle();
    check(await js(`asset({ op: 'shown', character: vch(), paths: [slots[${hid}].path] }).then(r => r[0] > 0)`), "hidden part shown after choosing it: " + nm + " (kept on: " + await js("kept.join(',')") + ")");
  }
  await shot("b6_chest");
  // a part another setting shows: the undershirt's chest decoration (its pocket setting)
  await js("ch = { options: { Undershirt: 3 }, worn: { Undershirt: true } }; showPage(page)");
  await js("selectItem('base', 'Undershirt', packItems('base', 'Undershirt')[3])");
  await idle();
  const dec = await js("slots.findIndex((s, i) => !shownNow[i] && /decoration/.test(s.label))");
  if (dec >= 0) {
    await js(`document.querySelectorAll('#details .slotBtn')[${dec}].click()`);
    for (let i = 0; i < 60 && !(await js(`asset({ op: 'shown', character: vch(), paths: [slots[${dec}].path] }).then(r => r[0] > 0)`)); i++) await sleep(250);
    check(await js(`asset({ op: 'shown', character: vch(), paths: [slots[${dec}].path] }).then(r => r[0] > 0)`), "part shown by a setting the search finds (pocket: " + await js("JSON.stringify(ch.options)") + ")");
  } else check(false, "an undershirt part hidden now");
  // a sock part (drawn per leg pose) is editable; in another leg pose its art is saved for that pose's own symbol
  await js("ch = { options: { RightSock: 1 }, worn: { RightSock: true } }; showPage(page)");
  await js("selectItem('base', 'RightSock', packItems('base', 'RightSock')[1])");
  await idle();
  let foot = -1;
  for (let i = 0; i < 80 && foot < 0; i++) { foot = await js("sel && sel.ref === 'kk:RightSock/1' ? slots.findIndex((s) => s.path.endsWith('foot/Socks')) : -1"); if (foot < 0) await sleep(250); }
  const pickFoot = async () => {
    // the part buttons are redrawn while the item loads: wait for them
    for (let i = 0; i < 120 && !(await js(`slotIdx === ${foot} && !!document.querySelector('#details .tools')`)); i++) {
      await js(`(() => { const b = document.querySelectorAll('#details .slotBtn')[${foot}]; if (b && slotIdx !== ${foot}) b.click(); })()`);
      await sleep(250);
    }
  };
  await pickFoot();
  check(await js(`slotIdx === ${foot} && !!document.querySelector('#details .tools')`), "pose-drawn parts are editable");
  await js("ch.options.LeftLegPose = 21; ch.options.RightLegPose = 21; showDetails()");
  await idle();
  await pickFoot();
  check(await js(`keyOf(slots[${foot}]).includes('@')`), "a posed sock saves per pose: " + await js(`keyOf(slots[${foot}])`));
  // "Use in every pose": the drawing saved for each pose's own symbol of the part
  const every = await js("[...document.querySelectorAll('#details button')].findIndex((b) => b.textContent === 'Use in every pose')");
  check(every >= 0, "a pose part offers Use in every pose");
  if (every >= 0) {
    await js(`document.querySelectorAll('#details button')[${every}].click()`);
    // (the engine's pose search takes over 30 s on a busy computer)
    for (let i = 0; i < 480 && !(await js("document.getElementById('status').textContent")).startsWith("Used in"); i++) await sleep(250);
    const keys = await js(`JSON.stringify(Object.keys((editTarget(false) || { e: {} }).e.slots || {}).filter((k) => k.includes('foot/Socks')))`);
    // (the pose shown now keeps its own art until it is drawn on: the other poses get the copy)
    const here = await js(`keyOf(slots[${foot}])`);
    check(JSON.parse(keys).some((k) => k !== here), "saved for the other poses of the foot sock: " + keys + " / " + await js("document.getElementById('status').textContent"));
  }
  // a copy of a horn with two sides (right and left horn, both ".../Horn"): each side redrawn and moved its own way
  // keeps its own art; reopening one shows that art where it was left (2026-12-18: both saved to one file, and
  // reopening showed the source's pieces)
  await idle(); await sleep(800);
  await js("duplicate('base', 'Horns', packItems('base', 'Horns')[1])"); await idle();
  const side = async (i, dx) => {
    await js(`(async () => { await commitNow(); slotIdx = ${i}; edit = null; await showPart(${i}); await showDetails(); })()`); await idle();
    await js(`(async () => { snapshot(); edit.art.innerHTML = ""; newPiece("M -10 -40 L 10 -40 L 10 0 Z"); setSelection(pieces()); eachSelected()(new DOMMatrix().translate(${dx}, 0)); markDirty(false); await commitNow(); })()`); await idle();
    return js("(() => { const b = pieces()[0].getBoundingClientRect(); const m = pieceMatrix(pieces()[0]); return pieces().length + ' ' + (m.e).toFixed(1); })()");
  };
  const s0 = await side(0, 12), s1 = await side(1, -12);
  await js("(async () => { await commitNow(); slotIdx = 0; edit = null; await showPart(0); await showDetails(); })()"); await idle();
  const back0 = await js("(() => { const p = pieces(); if (p.length !== 1) return p.length + ' pieces'; const b = p[0].getBBox(), m = pieceMatrix(p[0]); return p.length + ' ' + (new DOMPoint(b.x, b.y).matrixTransform(m).x).toFixed(1); })()");
  const files = await js("JSON.stringify(Object.values(editTarget(false).e.slots).map((f) => f[1]))");
  check(JSON.parse(files).length === 2 && JSON.parse(files)[0] !== JSON.parse(files)[1], "the two horn sides save to their own files: " + files);
  check(back0 === "1 2.0", "the right horn reopens with its own drawing, moved as it was: " + back0 + " (edited: " + s0 + ", left: " + s1 + ")");
  // the overlay sits on the second horn, not where the first one was (2026-12-18: choosing a part without a new
  // picture kept the first part's place, so the second horn was drawn and moved over the first)
  await js("(async () => { await commitNow(); slotIdx = 0; edit = null; await showPart(0); await showDetails(); })()"); await idle();
  await js("(() => { snapshot(); edit.art.innerHTML = ''; newPiece('M -10 -40 L 10 -40 L 10 0 Z'); markDirty(false); })()");
  await js("[...document.querySelectorAll('#details .slotBtn')][1].click()"); await idle(); await sleep(1500);
  const placed = await js("(async () => { const m = await asset({ op: 'place', character: vch(), options: renderOptions(), paths: [edit.slot] }); return JSON.stringify([edit.slot === slots[1].path, place.map((v) => v.toFixed(2)).join(' ') === m[0].map((v) => v.toFixed(2)).join(' ')]); })()");
  check(placed === "[true,true]", "the overlay is placed on the part chosen (the left horn): " + placed);
  // copy to the other side (2026-12-18): a new right shoe drawn, copied to the left shoe: same drawings on the left
  // foot's parts, the two paired, and the Link switch puts the left one on when the right one is chosen
  await idle(); await sleep(800);
  await js("newItem(addons[0], 'RightShoe')"); await idle();
  const rref = await js("sel.ref");
  await side(1, 4);
  await js(`copyToOtherSide(addons[0], 'RightShoe', packItems(addons[0], 'RightShoe').find((x) => x.ref === '${rref}'))`); await idle();
  const lefts = await js("JSON.stringify(packItems(addons[0], 'LeftShoe').map((x) => [x.ref, x.option, Object.keys(x.entry.slots || {})]))");
  const L = JSON.parse(lefts);
  check(L.length === 1 && L[0][2].length > 0 && L[0][2].every((k) => k.includes('ashi1')), "the copy is a left shoe drawn on the left foot's parts: " + lefts);
  check(await js(`named['${rref}'].pair === '${L[0] && L[0][0]}' && named['${L[0] && L[0][0]}'].pair === '${rref}'`), "the pack reports the two as a pair");
  // the left foot in this pose saves under the key the copy used (the pose's own shoe symbol is the same one)
  // the left foot in this pose saves under the key the copy used (the pose's own shoe symbol is the same one): the
  // left shoe opened, its foot part chosen, as a user would
  const rkey = await js("Object.keys(editTarget(false).e.slots)[0]");
  await js(`selectItem(addons[0], 'LeftShoe', packItems(addons[0], 'LeftShoe')[0])`); await idle();
  const lslot = await js(`slots.findIndex((s) => s.path === sideTabCache.RightShoe.map['${rkey.split('@')[0]}'])`);
  await js(`(async () => { await commitNow(); slotIdx = ${lslot}; edit = null; await showPart(${lslot}); await showDetails(); })()`); await idle();
  const lkey = await js(`keyOf(slots[${lslot}])`);
  const sameArt = L[0][2].includes(lkey.replace(/\+item$/, "")) && await js("pieces().length") > 0;
  check(sameArt, "the left foot opens on the copied drawing: " + lkey + " " + await js("pieces().length") + " pieces");
  check(await js(`packItems(addons[0], 'LeftShoe')[0].label`) === "New left shoe", "the copy's name says left: " + await js(`packItems(addons[0], 'LeftShoe')[0].label`));

  const linked = await js(`(() => { linkOn.LinkKutu = true; ch.options.RightShoe = named['${rref}'].option; mirror('RightShoe'); const ok = ch.options.LeftShoe === named['${L[0] && L[0][0]}'].option; ch.options.RightShoe = 3; mirror('RightShoe'); return ok && ch.options.LeftShoe === 3; })()`);
  check(linked, "Link: the right shoe chosen puts its pair on the left foot (and KKL's own shoes by number)");
  await js(`copyToOtherSide(addons[0], 'RightShoe', packItems(addons[0], 'RightShoe').find((x) => x.ref === '${rref}'))`); await idle();
  check(await js("packItems(addons[0], 'LeftShoe').length") === 1, "copying again updates the pair, no second left shoe");
  check(await js("(async () => !!(await otherSideTab('RightGlove')) && !!(await otherSideTab('LeftEarring')) && !(await otherSideTab('Bra')))()"), "gloves and earrings have another side, the bra does not (its link is a matching set)");
  // pack details (after the part panel has settled: its checks finish in the background)
  await idle(); await sleep(1500);
  await js("document.querySelector('#tree > details:nth-of-type(2) > summary').click()");
  await idle();
  check(await js("[...document.querySelectorAll('#details input')].some(i => i.value === 'me.test')"), "pack details show the pack's name");
  check(!(await js("document.getElementById('status').textContent")).includes("failed"), "picture without an item: " + await js("document.getElementById('status').textContent"));
  await shot("b4_pack");
  const packed = await js("(async () => { const a = await asset({ op: 'pack', ...bundle(addons[0]) }); const u = await asset({ op: 'unpack', packed: a.packed }); return Object.keys(u.files).join(','); })()");
  check(packed && packed.includes("items.json"), "pack and unpack: " + packed);
  ws.close(); proc.kill();
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); proc.kill(); process.exit(1); });
