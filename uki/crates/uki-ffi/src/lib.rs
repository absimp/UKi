//! UKi's plain C interface, shared by every wrapper: C# (P/Invoke), Python (ctypes) and JavaScript
//! (the same functions compiled to WebAssembly).
//!
//! A character travels as JSON text (the same shape the editor uses):
//! `{"options":{"Tab":n}, "worn":{"Tab":bool}, "settings":{"Tab":{"field":n}}, "colors":{"Tab":["RRGGBB" or "RRGGBBAA",null,null]},
//!   "sliders":{"Name":n}, "frames":[["<rig path>",frame],...], "copies":[{"family","option","attach","depth","sides","sliders","colors","settings","turn","line_color"}]}`
//! Missing fields keep the pack's defaults.
//!
//! Every byte buffer the library returns is freed with `uki_free_bytes(ptr, len)`.

use std::collections::HashMap;

// WebAssembly: allocators grow memory in small steps, and hosts copy all of memory on each growth, so loading a
// big pack took ~7 s. This one grows memory by half its size each time (a few dozen steps in all).
#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOC: talc::Talck<talc::locking::AssumeUnlockable, Doubling> = talc::Talc::new(Doubling).lock();

#[cfg(target_arch = "wasm32")]
struct Doubling;

#[cfg(target_arch = "wasm32")]
impl talc::OomHandler for Doubling {
    fn handle_oom(talc: &mut talc::Talc<Self>, layout: core::alloc::Layout) -> Result<(), ()> {
        const PAGE: usize = 65536;
        let need = (layout.size() + layout.align() + 2 * PAGE) / PAGE;
        let current = core::arch::wasm32::memory_size::<0>();
        for pages in [need.max(current / 2), need] {
            let prev = core::arch::wasm32::memory_grow::<0>(pages);
            if prev != usize::MAX {
                let span = talc::Span::from_base_size((prev * PAGE) as *mut u8, pages * PAGE);
                return unsafe { talc.claim(span).map(|_| ()) };
            }
        }
        Err(())
    }
}

use serde_json::{json, Value};
use uki_format::{NameKind, NameMap};
use uki_engine::{AccessoryCopy, CanvasSpec, Character, Engine, Focus, RenderOptions};
use uki_format::Rgba;

/// What `uki_load` hands out: the engine plus the pack's Kisekae code tables, read on first use.
pub struct Handle {
    pub engine: Engine,
    tables: std::sync::OnceLock<Option<uki_kkcode::Tables>>,
}

impl Handle {
    pub fn new(engine: Engine) -> Handle {
        Handle { engine, tables: std::sync::OnceLock::new() }
    }

    fn tables(&self) -> Result<&uki_kkcode::Tables, String> {
        self.tables
            .get_or_init(|| uki_kkcode::Tables::from_pack(self.engine.pack()))
            .as_ref()
            .ok_or_else(|| "this pack has no Kisekae code tables (rebuild it with the current extractor)".to_string())
    }
}

/// What the pack offers, as JSON: tabs (options, colour slots, settings), sliders, accessory families and the
/// default accessory copies.
pub fn pack_info(engine: &Engine) -> Value {
    let p = engine.pack();
    let n = engine.names();
    let tabs: Vec<Value> = p.tabs.iter().map(|t| json!({
        "name": n.public(NameKind::Tab, &t.name), "category": t.category, "label": t.label, "count": t.options.len(),
        "default": t.default, "worn": t.worn, "switch": !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()),
        "slots": t.color_slots, "part_of": t.part_of.as_ref().map(|x| n.public_owner(x)),
        "settings": t.settings.iter().map(|s| {
            let mut v: Vec<i32> = s.values.iter().map(|x| x.value).collect();
            if !v.contains(&s.default) { v.push(s.default); }
            v.sort();
            json!({"field": n.public_setting(&t.name, &s.field), "default": s.default, "values": v})
        }).collect::<Vec<_>>(),
    })).collect();
    // sliders rules set (arm frame) are hidden; number inputs only rules read (forearm angle) are shown as sliders
    let mut sliders: Vec<Value> = p.sliders.iter().filter(|s| !p.computed.contains(&s.name))
        .map(|s| json!({"name": n.public(NameKind::Slider, &s.name), "category": s.category, "range": s.range, "default": s.default})).collect();
    for s in &p.inputs {
        let name = n.public(NameKind::Slider, &s.name);
        if !sliders.iter().any(|x| x["name"] == name.as_str()) {
            sliders.push(json!({"name": name, "category": s.category, "range": s.range, "default": s.default}));
        }
    }
    let accessories: Vec<Value> = p.accessories.iter().map(|f| json!({
        "name": n.public(NameKind::Family, &f.name), "count": f.options.len(), "attach": f.attach.iter().map(|a| a.value).collect::<Vec<_>>(),
        "default_attach": f.default_attach, "default_depth": f.default_depth,
        "sliders": f.sliders.iter().map(|s| json!({"name": n.public_copy_slider(&f.name, &s.name), "range": s.range, "default": s.default})).collect::<Vec<_>>(),
    })).collect();
    let default_copies: Vec<Value> = p.default_copies.iter().map(|d| json!({"family": n.public(NameKind::Family, &d.family), "option": d.option, "attach": d.attach, "depth": d.depth, "sides": d.sides,
        "sliders": d.sliders.iter().map(|(k, v)| (n.public_copy_slider(&d.family, k), *v)).collect::<HashMap<_, _>>(), "turn": d.turn, "colors": [null, null, null]})).collect();
    let control = |x: &String| item_name(n, x);
    let menu: Vec<Value> = p.menu.iter().map(|m| json!({"name": m.name, "label": m.label, "color": m.color, "row": m.row,
        "rows": m.rows.iter().map(|r| r.iter().map(control).collect::<Vec<_>>()).collect::<Vec<_>>(), "labels": m.labels,
        "links": m.links.iter().map(|l| json!({"name": l.name, "label": l.label,
            "pairs": l.pairs.iter().map(|(a, b)| (control(a), control(b))).collect::<Vec<_>>()})).collect::<Vec<_>>()})).collect();
    let layer_items: Vec<String> = p.layer_items.iter().map(control).collect();
    json!({"tabs": tabs, "sliders": sliders, "accessories": accessories, "default_copies": default_copies, "menu": menu, "layer_items": layer_items})
}

/// A tab, slider or accessory family (menu controls, layer owners; "<family>:<n>" for one copy), readable.
fn item_name(n: &NameMap, x: &str) -> String {
    if let Some((f, i)) = x.split_once(':') {
        return format!("{}:{i}", n.public(NameKind::Family, f));
    }
    let fam = n.public(NameKind::Family, x);
    if fam != x { fam } else { n.public_owner(x) }
}

/// The pack's name of a readable tab, slider or accessory family ("<family>:<n>" too); None = a renamed old name.
fn item_internal(n: &NameMap, x: &str) -> Option<String> {
    if let Some((f, i)) = x.split_once(':') {
        return Some(format!("{}:{i}", n.internal(NameKind::Family, f)?));
    }
    match n.internal(NameKind::Family, x) {
        Some(f) if f != x => Some(f),
        _ => n.internal_owner(x),
    }
}

/// "RRGGBB", or "RRGGBBAA" for a see-through colour.
fn hex(v: &Value) -> Option<Rgba> {
    let s = v.as_str()?.trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        8 => Some(Rgba((n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, n as u8)),
        _ => Some(Rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255)),
    }
}

fn colors(v: &Value) -> [Option<Rgba>; 3] {
    let mut c = [None; 3];
    for (i, x) in v.as_array().into_iter().flatten().enumerate().take(3) {
        c[i] = hex(x);
    }
    c
}

fn hex_of(c: &Option<Rgba>) -> Value {
    c.map(|c| Value::String(if c.3 < 255 { format!("{:02X}{:02X}{:02X}{:02X}", c.0, c.1, c.2, c.3) } else { format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2) })).unwrap_or(Value::Null)
}

/// A character as JSON (the shape `character` reads). "copies" is always written, so the character wears
/// exactly these copies and not the pack's defaults.
pub fn character_json(engine: &Engine, ch: &Character) -> Value {
    let n = engine.names();
    let copies: Vec<Value> = ch.copies.iter().map(|c| json!({
        "family": n.public(NameKind::Family, &c.family), "option": c.option, "attach": c.attach, "depth": c.depth, "sides": c.sides,
        "sliders": c.sliders.iter().map(|(k, v)| (n.public_copy_slider(&c.family, k), *v)).collect::<HashMap<_, _>>(),
        "colors": c.colors.iter().map(hex_of).collect::<Vec<_>>(),
        "settings": c.settings.iter().map(|(k, v)| (n.public(NameKind::CopySetting, k), *v)).collect::<HashMap<_, _>>(),
        "turn": c.turn, "line_color": hex_of(&c.line_color),
    })).collect();
    let colors: serde_json::Map<String, Value> = ch.colors.iter()
        .map(|(t, c)| (n.public_owner(t), Value::Array(c.iter().map(hex_of).collect()))).collect();
    let settings: HashMap<String, HashMap<String, i32>> = ch.settings.iter()
        .map(|(t, f)| (n.public_owner(t), f.iter().map(|(k, v)| (n.public_setting(t, k), *v)).collect())).collect();
    let mut v = json!({
        "options": ch.options.iter().map(|(k, v)| (n.public_owner(k), *v)).collect::<HashMap<_, _>>(),
        "worn": ch.worn.iter().map(|(k, v)| (n.public_owner(k), *v)).collect::<HashMap<_, _>>(),
        "settings": settings, "colors": colors,
        "sliders": ch.sliders.iter().map(|(k, v)| (n.public(NameKind::Slider, k), *v)).collect::<HashMap<_, _>>(), "copies": copies,
    });
    if !ch.frames.is_empty() {
        v["frames"] = json!(ch.frames);
    }
    if !ch.alphas.is_empty() {
        v["alphas"] = json!(ch.alphas.iter().cloned().collect::<HashMap<String, f32>>());
    }
    v
}

/// Parse JSON, turning whole-valued floats (`3.0`, `7e2`) into integers: hosts such as GameMaker write every number as
/// a double, and the character fields read integers.
fn parse_json(text: &str) -> Result<Value, String> {
    fn whole(v: &mut Value) {
        match v {
            Value::Number(n) if !n.is_i64() && !n.is_u64() => {
                if let Some(f) = n.as_f64() {
                    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.0e15 {
                        *v = Value::from(f as i64);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(whole),
            Value::Object(o) => o.values_mut().for_each(whole),
            _ => {}
        }
    }
    let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    whole(&mut v);
    Ok(v)
}

/// Read a single-character Kisekae code (KKL's latest format; also the nine-slot scene form with one
/// character filled in) as a character JSON.
pub fn import_code(h: &Handle, code: &str) -> Result<String, String> {
    let ch = uki_kkcode::import_character(code, h.tables()?, &h.engine).map_err(|e| e.to_string())?;
    Ok(character_json(&h.engine, &ch).to_string())
}

/// Write a character JSON as a single-character Kisekae code (only the pack's Kisekae items have a code form).
pub fn export_code(h: &Handle, character_json: &str) -> Result<String, String> {
    let v: Value = parse_json(character_json)?;
    let ch = character(&h.engine, &v);
    Ok(uki_kkcode::export_character(&ch, h.tables()?, &h.engine))
}

fn ints(v: &Value) -> HashMap<String, i32> {
    v.as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_i64()? as i32))).collect()
}

/// A character from its JSON form. Without a "copies" list the pack's default accessory copies are worn.
pub fn character(engine: &Engine, v: &Value) -> Character {
    let n = engine.names();
    let mut ch = if v.get("copies").is_some() { Character::default() } else { engine.default_character() };
    let map = |k: &str| v[k].as_object().cloned().unwrap_or_default();
    // readable names -> the pack's (a name the pack renamed is not read under its old name)
    for (t, o) in map("options") {
        if let (Some(o), Some(t)) = (o.as_u64(), n.internal_owner(&t)) { ch.options.insert(t, o as u32); }
    }
    for (t, w) in map("worn") {
        if let (Some(w), Some(t)) = (w.as_bool(), n.internal_owner(&t)) { ch.worn.insert(t, w); }
    }
    for (t, s) in map("settings") {
        let Some(t) = n.internal_owner(&t) else { continue };
        let f: HashMap<String, i32> = ints(&s).into_iter().filter_map(|(k, x)| Some((n.internal_setting(&t, &k)?, x))).collect();
        ch.settings.insert(t, f);
    }
    for (t, c) in map("colors") {
        if let Some(t) = n.internal_owner(&t) { ch.colors.insert(t, colors(&c)); }
    }
    ch.sliders.extend(ints(&v["sliders"]).into_iter().filter_map(|(k, x)| Some((n.internal(NameKind::Slider, &k)?, x))));
    // opacity per piece: {"<rig path>": 0.5}
    for (p, a) in map("alphas") {
        if let Some(a) = a.as_f64() { ch.alphas.push((p, a as f32)); }
    }
    // frames of self-playing clips at one moment: [["<rig path>", frame], ...] (a game animating them passes its own)
    for f in v["frames"].as_array().into_iter().flatten() {
        if let (Some(p), Some(n)) = (f[0].as_str(), f[1].as_u64()) {
            ch.frames.push((p.to_string(), n as u16));
        }
    }
    for c in v["copies"].as_array().into_iter().flatten() {
        let Some(family) = n.internal(NameKind::Family, c["family"].as_str().unwrap_or("")) else { continue };
        ch.copies.push(AccessoryCopy {
            sliders: ints(&c["sliders"]).into_iter().filter_map(|(k, x)| Some((n.internal_copy_slider(&family, &k)?, x))).collect(),
            settings: ints(&c["settings"]).into_iter().filter_map(|(k, x)| Some((n.internal(NameKind::CopySetting, &k)?, x))).collect(),
            family,
            option: c["option"].as_u64().unwrap_or(0) as u32,
            attach: c["attach"].as_i64().map(|x| x as i32),
            depth: c["depth"].as_i64().map(|x| x as i32),
            sides: c["sides"].as_u64().unwrap_or(0) as u8,
            colors: colors(&c["colors"]),
            line_color: hex(&c["line_color"]),
            turn: c["turn"].as_bool().unwrap_or(false),
        });
    }
    ch
}

fn threads() -> usize {
    if cfg!(target_arch = "wasm32") { 1 } else { 0 }
}

/// Render a JSON character to PNG bytes. `scale` 1.0 = art pixels.
pub fn render_png(engine: &Engine, character_json: &str, scale: f32) -> Result<Vec<u8>, String> {
    render_png_with(engine, character_json, &json!({ "scale": scale }).to_string())
}

/// Render with options (JSON): `{"scale": 0.5, "padding": 4, "hide": ["Tab", ...], "hide_nodes": ["<rig path>", ...],
/// "focus": {"node": "<rig path>", "size": 160, "dx": 0, "dy": 0}, "alpha": {"<rig path>": 0.5}}`.
/// `"canvas": {"width", "height", "x", "y"}` draws into a fixed picture with the character's anchor at (x, y), so a
/// sprite stays put while poses change her outline.
/// `hide` takes tabs off for this picture only (the character itself is unchanged); `focus` renders a square
/// window around a rig node (portraits, close-ups).
pub fn render_png_with(engine: &Engine, character_json: &str, options_json: &str) -> Result<Vec<u8>, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    Ok(picture(engine, &ch, &opt, &o).to_png())
}

/// Render with options (as `render_png_with`) to raw pixels: 8 bytes of header (width, height: u32 little-endian),
/// then straight-alpha RGBA8 rows, top to bottom. No PNG packing: the fast path for games and per-frame redraws.
pub fn render_rgba(engine: &Engine, character_json: &str, options_json: &str) -> Result<Vec<u8>, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    let img = picture(engine, &ch, &opt, &o);
    let mut out = Vec::with_capacity(8 + img.rgba.len());
    out.extend_from_slice(&img.width.to_le_bytes());
    out.extend_from_slice(&img.height.to_le_bytes());
    out.extend_from_slice(&img.rgba);
    Ok(out)
}

/// The picture as SVG text: vector paths, sharp at any size. Same options, size and anchor as `render_png_with`;
/// groups carry `data-node="<rig path>"`. `"layers"` (true or a list, as `render_layers_json`): one group per layer,
/// `<g data-layer="z" data-owner="<tab>" data-under="<tabs>">`, in the layers' frame; `data-under` groups are hidden.
pub fn render_svg(engine: &Engine, character_json: &str, options_json: &str) -> Result<String, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    Ok(match &o["layers"] {
        Value::Bool(true) => engine.render_svg_layers(&ch, &opt, engine.layer_items()).text,
        Value::Array(l) => engine.render_svg_layers(&ch, &opt, &l.iter().filter_map(|t| item_internal(engine.names(), t.as_str()?)).collect::<Vec<_>>()).text,
        _ => return Ok(engine.render_svg(&ch, &opt).text),
    }).map(|t| svg_owners(engine.names(), &t))
}

/// Layer owners in SVG text (`data-owner`, `data-under`), readable.
fn svg_owners(n: &NameMap, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(" data-") {
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        let attr = ["owner", "under"].into_iter().find(|a| tail[6..].starts_with(&format!("{a}=\"")));
        let Some(a) = attr else {
            out.push_str(" data-");
            rest = &tail[6..];
            continue;
        };
        let start = 6 + a.len() + 2;
        let end = start + tail[start..].find('"').unwrap_or(0);
        let names: Vec<String> = tail[start..end].split(' ').map(|x| item_name(n, x)).collect();
        out.push_str(&format!(" data-{a}=\"{}\"", names.join(" ")));
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The picture as layers in draw order (bottom first), as JSON:
/// `{"width", "height", "origin": [x, y], "layers": [{"z", "owner": "<tab>" | null, "under": ["<tab>", ...] | null,
/// "blend": null | "multiply" | ..., "x", "y", "width", "height", "png": "<base64>"}]}`.
/// Options as `render_png_with` (`focus` and `canvas` too) plus `"layers"`: true or left out = the pack's list
/// (clothing and held items), or `["<tab or accessory family>", ...]` (a piece two of them need goes to the first
/// listed). Each worn accessory copy is its own item, owner `"<family>:<n>"` (n-th copy of that family, from 0).
/// Everything else is body (`owner` null). Each layer is cropped to what it
/// draws and sits at (x, y) in the width x height frame; stacking them in order (each with its `blend`, canvas
/// names) gives the normal picture. A layer with `under` set holds pieces those tabs hide while worn (a bare foot
/// under socks, a bra under a top; `owner` says whose): not part of the normal picture, show it when one of those
/// items is see-through or torn. Use
/// `canvas` for a frame that stays put between pictures.
pub fn render_layers_json(engine: &Engine, character_json: &str, options_json: &str) -> Result<String, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    // true (or left out): the pack's own list (clothing, held items); or the caller's tabs and accessory families
    let n = engine.names();
    let tabs: Vec<String> = match o["layers"].as_array() {
        Some(l) => l.iter().filter_map(|t| item_internal(n, t.as_str()?)).collect(),
        None => engine.layer_items().to_vec(),
    };
    let l = engine.render_layers(&ch, &opt, &tabs);
    // "pixels": "rgba": raw straight RGBA per layer instead of PNG (no packing: much faster per frame)
    let raw = o["pixels"].as_str() == Some("rgba");
    let layers: Vec<Value> = l.layers.iter().enumerate().map(|(z, x)| { let mut v = json!({
        "z": z, "owner": x.owner.as_ref().map(|o| item_name(n, o)),
        "under": if x.under.is_empty() { Value::Null } else { json!(x.under.iter().map(|u| item_name(n, u)).collect::<Vec<_>>()) },
        "blend": if x.blend == uki_format::Blend::Normal { Value::Null } else { Value::String(format!("{:?}", x.blend).to_lowercase()) },
        "x": x.x, "y": x.y, "width": x.image.width, "height": x.image.height,
    });
        if raw {
            v["rgba"] = Value::String(base64(&x.image.rgba));
        } else {
            v["png"] = Value::String(base64(&x.image.to_png()));
        }
        v
    }).collect();
    Ok(json!({"width": l.width, "height": l.height, "origin": [l.origin.0, l.origin.1], "layers": layers}).to_string())
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// The picture of a render call: `"see_through": {"<tab or family:n>": 0.4}` mixes the picture with and without
/// those items (at most 4), so they fade as a whole and show what they hide.
fn picture(engine: &Engine, ch: &Character, opt: &RenderOptions, o: &Value) -> uki_engine::Image {
    let items: Vec<(String, f32)> = o["see_through"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((item_internal(engine.names(), k)?, v.as_f64()? as f32))).collect();
    if items.is_empty() { engine.render(ch, opt) } else { engine.render_see_through(ch, opt, &items) }
}

/// The character and render options of a render call (`hide`, `hide_nodes`, `alpha` already applied to it).
fn prepare(engine: &Engine, character_json: &str, options_json: &str) -> Result<(Character, RenderOptions, Value), String> {
    let v: Value = parse_json(character_json)?;
    let o: Value = if options_json.trim().is_empty() { json!({}) } else { parse_json(options_json)? };
    let mut ch = character(engine, &v);
    let n = engine.names();
    for t in o["hide"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).filter_map(|t| n.internal_owner(t)) {
        ch.worn.insert(t, false);
    }
    // pieces left out of this picture by rig path (e.g. a faceless mannequin)
    for p in o["hide_nodes"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
        ch.frames.push((format!("!hide:{p}"), 0));
    }
    // opacity per piece for this picture only: {"<rig path>": 0.5} (like KKL's per-part alpha)
    for (p, a) in o["alpha"].as_object().into_iter().flatten() {
        if let Some(a) = a.as_f64() { ch.alphas.push((p.clone(), a as f32)); }
    }
    let focus = o.get("focus").filter(|f| f.is_object()).map(|f| Focus {
        node: f["node"].as_str().unwrap_or("").to_string(),
        size: f["size"].as_f64().unwrap_or(200.0) as f32,
        dx: f["dx"].as_f64().unwrap_or(0.0) as f32,
        dy: f["dy"].as_f64().unwrap_or(0.0) as f32,
    });
    let opt = RenderOptions {
        scale: o["scale"].as_f64().unwrap_or(0.5) as f32,
        padding: o["padding"].as_u64().unwrap_or(4) as u32,
        threads: threads(),
        focus,
        canvas: o.get("canvas").filter(|c| c.is_object()).map(|c| CanvasSpec {
            width: c["width"].as_u64().unwrap_or(256) as u32,
            height: c["height"].as_u64().unwrap_or(512) as u32,
            x: c["x"].as_f64().unwrap_or(128.0) as f32,
            y: c["y"].as_f64().unwrap_or(256.0) as f32,
        }),
    };
    Ok((ch, opt, o))
}

// ---- C interface ----

fn give(bytes: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    let mut b = bytes.into_boxed_slice();
    unsafe { *out_len = b.len() };
    let p = b.as_mut_ptr();
    std::mem::forget(b);
    p
}

unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

thread_local! {
    static LAST_ERROR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn set_error(e: String) {
    LAST_ERROR.with(|l| *l.borrow_mut() = e);
}

/// Load a pack (.ukpack bytes). Returns null on failure (see `uki_last_error`).
#[no_mangle]
pub unsafe extern "C" fn uki_load(pack: *const u8, len: usize) -> *mut Handle {
    match Engine::from_bytes(std::slice::from_raw_parts(pack, len)) {
        Ok(e) => Box::into_raw(Box::new(Handle::new(e))),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn uki_unload(engine: *mut Handle) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

/// The pack's contents as UTF-8 JSON (see `pack_info`).
#[no_mangle]
pub unsafe extern "C" fn uki_info(engine: *const Handle, out_len: *mut usize) -> *mut u8 {
    give(pack_info(&(*engine).engine).to_string().into_bytes(), out_len)
}

/// Render a character (UTF-8 JSON) to PNG bytes. Returns null on failure (see `uki_last_error`).
#[no_mangle]
pub unsafe extern "C" fn uki_render_png(engine: *const Handle, json: *const u8, json_len: usize, scale: f32, out_len: *mut usize) -> *mut u8 {
    match render_png(&(*engine).engine, text(json, json_len), scale) {
        Ok(png) => give(png, out_len),
        Err(e) => {
            set_error(e);
            *out_len = 0;
            std::ptr::null_mut()
        }
    }
}

/// Render with options (UTF-8 JSON, see `render_png_with`) to PNG bytes. Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_render_png_with(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    match render_png_with(&(*engine).engine, text(json, json_len), text(options, options_len)) {
        Ok(png) => give(png, out_len),
        Err(e) => {
            set_error(e);
            *out_len = 0;
            std::ptr::null_mut()
        }
    }
}

/// Render with options to raw pixels (see `render_rgba`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_render_rgba(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    match render_rgba(&(*engine).engine, text(json, json_len), text(options, options_len)) {
        Ok(b) => give(b, out_len),
        Err(e) => {
            set_error(e);
            *out_len = 0;
            std::ptr::null_mut()
        }
    }
}

/// The picture as layers (UTF-8 JSON, see `render_layers_json`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_render_layers(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(render_layers_json(&(*engine).engine, text(json, json_len), text(options, options_len)), out_len)
}

/// The picture as SVG (UTF-8 text, see `render_svg`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_render_svg(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(render_svg(&(*engine).engine, text(json, json_len), text(options, options_len)), out_len)
}

fn text_result(r: Result<String, String>, out_len: *mut usize) -> *mut u8 {
    match r {
        Ok(t) => give(t.into_bytes(), out_len),
        Err(e) => {
            set_error(e);
            unsafe { *out_len = 0 };
            std::ptr::null_mut()
        }
    }
}

/// Read a Kisekae character code (UTF-8) as a character JSON (UTF-8). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_import_code(engine: *const Handle, code: *const u8, code_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(import_code(&*engine, text(code, code_len)), out_len)
}

/// Write a character JSON (UTF-8) as a Kisekae character code (UTF-8). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_export_code(engine: *const Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(export_code(&*engine, text(json, json_len)), out_len)
}

/// The last error as UTF-8 text.
#[no_mangle]
pub unsafe extern "C" fn uki_last_error(out_len: *mut usize) -> *mut u8 {
    give(LAST_ERROR.with(|l| l.borrow().clone()).into_bytes(), out_len)
}

#[no_mangle]
pub unsafe extern "C" fn uki_free_bytes(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, len, len));
    }
}

/// Memory for the caller to write into (WebAssembly hosts pass the pack and JSON this way); free with
/// `uki_free_bytes`.
#[no_mangle]
pub extern "C" fn uki_alloc(len: usize) -> *mut u8 {
    let mut v = vec![0u8; len].into_boxed_slice();
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}
