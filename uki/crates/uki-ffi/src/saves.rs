//! Characters and outfits as files, and outfits on characters. An outfit is the part of a character the pack says is
//! one (`Stack::outfit`: everything the controls of some menu pages set), in the character's own JSON shape with
//! `"kind": "outfit"`. A file is that JSON, or a PNG picture with the JSON inside (an iTXt chunk named `UKi`).
//!
//! Everything here works on JSON, not on `Character`: items of packs that are not loaded keep their names, so nothing
//! is lost by opening and saving a character without all its packs.
use crate::{character_json, give, parse_json, render_png_with, set_error, text, text_result, Handle};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uki_engine::Engine;
use uki_format::NameKind;

/// The character's maps an outfit takes its share of, by tab / slider name.
const MAPS: [&str; 5] = ["options", "worn", "settings", "colors", "sliders"];

/// What the pack counts as an outfit (readable names).
struct Parts {
    /// tab, slider or settings owner -> the items (switchable tabs) it goes with
    of: HashMap<String, BTreeSet<String>>,
    /// the switchable tabs themselves
    items: BTreeSet<String>,
    families: BTreeSet<String>,
}

impl Parts {
    fn new(engine: &Engine) -> Result<Parts, String> {
        let (pack, n) = (engine.pack(), engine.names());
        let def = pack.stack.outfit.as_ref().ok_or("this pack does not say what an outfit is: make it again with the Pack Maker")?;
        let tab = |x: &str| pack.tabs.iter().find(|t| t.name == x);
        let mut p = Parts { of: HashMap::new(), items: BTreeSet::new(), families: BTreeSet::new() };
        // rows of controls, each with the item its section is about
        let rows = pack.menu.iter().filter(|m| def.pages.contains(&m.name))
            .flat_map(|page| page.rows.iter().enumerate().map(|(i, row)| (row.as_slice(), page.sections.get(i).map_or("", |s| s.item.as_str()))))
            .chain(def.controls.iter().map(|c| (std::slice::from_ref(c), "")));
        for (row, about) in rows {
            // whose section it is: the item it names, else the switchable items in it
            let items: BTreeSet<String> = if about.is_empty() { row.iter().filter(|c| tab(c).is_some_and(can_switch)).cloned().collect() } else { [about.to_string()].into() };
            for c in row {
                if pack.accessories.iter().any(|f| &f.name == c) {
                    p.families.insert(n.public(NameKind::Family, c));
                    continue;
                }
                let own = match tab(c) {
                    Some(t) if can_switch(t) => {
                        p.items.insert(n.public_owner(c));
                        [c.clone()].into()
                    }
                    Some(t) => t.part_of.clone().map_or(items.clone(), |x| [x].into()),
                    None if pack.sliders.iter().any(|s| &s.name == c) || pack.inputs.iter().any(|s| &s.name == c) => items.clone(),
                    // (a link switch, an accessory's own slider)
                    None => continue,
                };
                let own: BTreeSet<String> = own.iter().map(|x| n.public_owner(x)).collect();
                for s in pack.stack.slider_settings.iter().filter(|s| &s.slider == c && !s.owner.is_empty()) {
                    p.of.entry(n.public_owner(&s.owner)).or_default().extend(own.clone());
                }
                p.of.entry(n.public_owner(c)).or_default().extend(own);
            }
        }
        Ok(p)
    }
}

/// Whether character `v` wears the item of tab `name`, or the one that tab is a part of (the engine's own rule; true for
/// a tab without a switch).
fn worn(engine: &Engine, v: &Value, name: &str) -> bool {
    let tab = |x: &str| engine.pack().tabs.iter().find(|t| t.name == x);
    let Some(mut t) = engine.names().internal_owner(name).and_then(|x| tab(&x)) else { return true };
    while let Some(whole) = t.part_of.as_deref().filter(|_| !can_switch(t)).and_then(tab) { t = whole; }
    let name = engine.names().public_owner(&t.name);
    !can_switch(t) || v["worn"][&name].as_bool().unwrap_or_else(|| {
        let o = &v["options"][&name];
        t.worn || o.as_u64().is_some_and(|o| o != t.default as u64) || o.as_str().is_some_and(|x| engine.item_by_name(x).is_none_or(|x| x.1 != t.default))
    })
}

/// A tab with an on / off switch.
pub(crate) fn can_switch(t: &uki_format::Tab) -> bool {
    !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty())
}

fn object(v: Value) -> Result<Value, String> {
    if v.is_object() { Ok(v) } else { Err("not a character or outfit".into()) }
}

/// Add-on items by their stable names instead of numbers (which depend on the packs loaded), and the accessories
/// written out when the character left them to the pack.
fn by_name(engine: &Engine, v: &mut Value) {
    let n = engine.names();
    if v.get("copies").is_none() && v["kind"] != "outfit" {
        v["copies"] = character_json(engine, &engine.default_character())["copies"].clone();
    }
    let name = |tab: Option<String>, o: &Value| tab.zip(o.as_u64()).and_then(|(t, o)| engine.item_name(&t, o as u32)).map(|x| json!(x));
    for (t, o) in v["options"].as_object_mut().into_iter().flatten() {
        if let Some(x) = name(n.internal_owner(t), o) { *o = x; }
    }
    for (list, key) in [("copies", "family"), ("tan_lines", "tab"), ("paint", "tab")] {
        for e in v[list].as_array_mut().into_iter().flatten() {
            let tab = e[key].as_str().and_then(|x| if key == "family" { n.internal(NameKind::Family, x) } else { n.internal_owner(x) });
            if let Some(x) = name(tab, &e["option"]) { e["option"] = x; }
        }
    }
    // (indexing a missing field for writing leaves a null there)
    if let Some(o) = v.as_object_mut() { o.retain(|_, x| !x.is_null()); }
}

/// The names of what a character has on, with whether the loaded packs have them.
fn uses(engine: &Engine, v: &Value) -> Vec<(String, bool)> {
    let stack = &engine.pack().stack;
    let mut out = Vec::new();
    let mut item = |o: &Value| if let Some(x) = o.as_str() { out.push((x.to_string(), engine.item_by_name(x).is_some())) };
    v["options"].as_object().into_iter().flatten().filter(|(t, _)| worn(engine, v, t)).for_each(|(_, o)| item(o));
    for list in ["copies", "tan_lines", "paint"] {
        v[list].as_array().into_iter().flatten().for_each(|e| item(&e["option"]));
    }
    let layers = v["patterns"].as_array().into_iter().flatten().filter(|p| worn(engine, v, p["tab"].as_str().unwrap_or(""))).chain(v["copies"].as_array().into_iter().flatten().flat_map(|c| c["patterns"].as_array().into_iter().flatten()));
    out.extend(layers.filter_map(|p| p["pattern"].as_str()).map(|x| (x.to_string(), stack.patterns.iter().any(|p| p.id == x))));
    out.extend(v["effects"].as_array().into_iter().flatten().filter_map(|p| p["effect"].as_str()).map(|x| (x.to_string(), stack.effects.iter().any(|p| p.id == x))));
    out
}

/// The loaded packs: id -> label.
fn loaded(engine: &Engine) -> BTreeMap<String, String> {
    let s = &engine.pack().stack;
    let mut m: BTreeMap<String, String> = s.loaded.iter().chain(&s.header).map(|h| (h.id.clone(), h.label.clone())).collect();
    m.entry(engine.pack().stack_id().to_string()).or_default();
    m
}

fn pack_of(id: &str) -> &str {
    id.split_once(':').map_or("", |x| x.0)
}

/// The packs a file says it needs: id -> label (None: it does not say, a file from before).
fn listed(v: &Value) -> Option<BTreeMap<String, String>> {
    Some(v["packs"].as_array()?.iter().filter_map(|p| Some((p["id"].as_str()?.to_string(), p["label"].as_str().unwrap_or("").to_string()))).collect())
}

fn packs_json(packs: BTreeMap<String, String>) -> Value {
    packs.into_iter().map(|(id, label)| json!({ "id": id, "label": label })).collect()
}

/// `v` ready to be written: items by name, and `"packs"`: the packs it needs (the base pack always).
fn portable(engine: &Engine, mut v: Value) -> Value {
    by_name(engine, &mut v);
    let (have, before) = (loaded(engine), listed(&v));
    let base = engine.pack().stack_id();
    let mut packs: BTreeMap<String, String> = [(base.to_string(), have[base].clone())].into();
    for (id, _) in uses(engine, &v) {
        let p = pack_of(&id);
        // (a pack that is not loaded: as the file it came from had it. A tile added by hand has no pack)
        let known = have.get(p).cloned().or_else(|| match &before {
            Some(b) => b.get(p).cloned(),
            None => (!p.is_empty() && !engine.pack().stack.patterns.iter().any(|x| x.id == id)).then(String::new),
        });
        if let Some(label) = known { packs.insert(p.to_string(), label); }
    }
    v["packs"] = packs_json(packs);
    v
}

/// What a character or outfit needs and the loaded packs do not have: `{"packs": [{"id", "label"}], "items": [name]}`.
/// It can be used all the same: those items are left out.
pub fn missing(engine: &Engine, v: &Value) -> Value {
    let have = loaded(engine);
    let items: BTreeSet<String> = uses(engine, v).into_iter().filter(|x| !x.1).map(|x| x.0).collect();
    let mut packs = listed(v).unwrap_or_else(|| items.iter().map(|i| (pack_of(i).to_string(), String::new())).filter(|p| !p.0.is_empty()).collect());
    packs.retain(|id, _| !have.contains_key(id));
    json!({ "packs": packs_json(packs), "items": items })
}

/// The outfit of a character (or an outfit again): `{"kind": "outfit", options, worn, settings, colors, sliders, copies,
/// patterns}`; `worn` lists every item an outfit can have. Items that are off keep their entries: some of the game's
/// rules read them (a skirt's tucking in), so only with them does the outfit look the same on someone else.
pub fn outfit(engine: &Engine, v: &Value) -> Result<Value, String> {
    let parts = Parts::new(engine)?;
    let mut v = object(v.clone())?;
    by_name(engine, &mut v);
    let goes = |k: &str| parts.of.contains_key(k);
    let mut out = json!({ "kind": "outfit" });
    for m in MAPS {
        out[m] = v[m].as_object().into_iter().flatten().filter(|(k, _)| goes(k)).map(|(k, x)| (k.clone(), x.clone())).collect::<Map<_, _>>().into();
    }
    out["worn"] = parts.items.iter().map(|t| (t.clone(), json!(worn(engine, &v, t)))).collect::<Map<_, _>>().into();
    let list = |k: &str, keep: &dyn Fn(&Value) -> bool| Value::Array(v[k].as_array().into_iter().flatten().filter(|e| keep(e)).cloned().collect());
    out["copies"] = list("copies", &|c| c["family"].as_str().is_some_and(|f| parts.families.contains(f)));
    out["patterns"] = list("patterns", &|p| p["tab"].as_str().is_some_and(goes));
    if let Some(p) = v.get("packs") { out["packs"] = p.clone(); }
    Ok(out)
}

/// Character `v` in `outfit` (an outfit, or another character: its outfit). `add` false: its clothes come off first, so
/// it wears exactly the outfit; true: only what the outfit has on goes on, in place of the same item, and the
/// rest stays (items no loaded pack has are left out).
pub fn wear(engine: &Engine, v: &Value, new: &Value, add: bool) -> Result<Value, String> {
    let parts = Parts::new(engine)?;
    let mut v = object(v.clone())?;
    by_name(engine, &mut v);
    let new = outfit(engine, new)?;
    let there = |o: &Value| o.as_str().is_none_or(|x| engine.item_by_name(x).is_some());
    // the items that change, and with them everything that goes with one of them
    let change: BTreeSet<&String> = parts.items.iter().filter(|t| !add || (new["worn"][t.as_str()] == true && there(&new["options"][t.as_str()]))).collect();
    let goes = |k: &str| parts.of.get(k).is_some_and(|i| i.iter().any(|x| change.contains(x)));
    for m in MAPS {
        let mut to = v[m].as_object().cloned().unwrap_or_default();
        to.retain(|k, _| !goes(k));
        to.extend(new[m].as_object().into_iter().flatten().filter(|(k, _)| goes(k)).map(|(k, x)| (k.clone(), x.clone())));
        v[m] = to.into();
    }
    let mut patterns = v["patterns"].as_array().cloned().unwrap_or_default();
    patterns.retain(|p| !p["tab"].as_str().is_some_and(goes));
    patterns.extend(new["patterns"].as_array().into_iter().flatten().filter(|p| p["tab"].as_str().is_some_and(goes)).cloned());
    v["patterns"] = patterns.into();
    let mut copies = v["copies"].as_array().cloned().unwrap_or_default();
    if !add {
        copies.retain(|c| !c["family"].as_str().is_some_and(|f| parts.families.contains(f)));
    }
    let before = copies.clone();
    for c in new["copies"].as_array().into_iter().flatten() {
        // (the same outfit added twice: its ribbons once)
        if add && (!there(&c["option"]) || before.iter().any(|b| same_copy(b, c))) { continue; }
        let mut c = c.clone();
        if add { free_slot(&copies, &mut c); }
        copies.push(c);
    }
    v["copies"] = copies.into();
    if let Some(p) = listed(&new) {
        let mut all = listed(&v).unwrap_or_default();
        all.extend(p);
        v["packs"] = packs_json(all);
    }
    Ok(v)
}

fn same_copy(a: &Value, b: &Value) -> bool {
    let plain = |c: &Value| {
        let mut c = c.clone();
        if let Some(s) = c.get_mut("settings").and_then(|s| s.as_object_mut()) { s.remove("slot"); }
        if let Some(o) = c.as_object_mut() { o.retain(|_, x| !(x.is_null() || x.as_object().is_some_and(|m| m.is_empty()) || x.as_array().is_some_and(|l| l.iter().all(|y| y.is_null())))); }
        c
    };
    plain(a) == plain(b)
}

/// Copies of one family each have a slot (the setting, else their place among the family's): a free one for `c`.
fn free_slot(copies: &[Value], c: &mut Value) {
    let used: BTreeSet<u64> = copies.iter().filter(|x| x["family"] == c["family"]).enumerate().map(|(i, x)| x["settings"]["slot"].as_u64().unwrap_or(i as u64)).collect();
    let at = copies.iter().filter(|x| x["family"] == c["family"]).count() as u64;
    if let Some(s) = c.get_mut("settings").and_then(|s| s.as_object_mut()) { s.remove("slot"); }
    if used.contains(&at) {
        let free = (0..).find(|s| !used.contains(s)).unwrap_or(at);
        if !c["settings"].is_object() { c["settings"] = json!({}); }
        c["settings"]["slot"] = json!(free);
    }
}

/// The pack's mannequin in an outfit, and the rig paths to leave out of its picture.
fn on_mannequin(engine: &Engine, new: &Value) -> Result<(Value, Vec<String>), String> {
    let n = engine.names();
    let m = engine.pack().stack.outfit.as_ref().map(|o| o.mannequin.clone()).unwrap_or_default();
    let v = json!({
        "options": m.options.iter().map(|(t, o)| (n.public_owner(t), json!(o))).collect::<Map<_, _>>(),
        "colors": m.colors.iter().map(|(t, c)| (n.public_owner(t), json!(c))).collect::<Map<_, _>>(),
        "worn": engine.pack().tabs.iter().filter(|t| can_switch(t)).map(|t| (n.public_owner(&t.name), json!(false))).collect::<Map<_, _>>(),
        "copies": [],
    });
    Ok((wear(engine, &v, new, false)?, m.hide))
}

/// The picture of a character, or of an outfit on the pack's mannequin (options as `render_png_with`).
fn picture_png(engine: &Engine, v: &Value, options: &Value) -> Result<Vec<u8>, String> {
    if v["kind"] != "outfit" {
        return render_png_with(engine, &v.to_string(), &options.to_string());
    }
    let (v, hide) = on_mannequin(engine, v)?;
    let mut o = if options.is_object() { options.clone() } else { json!({}) };
    let mut nodes = o["hide_nodes"].as_array().cloned().unwrap_or_default();
    nodes.extend(hide.into_iter().map(Value::from));
    o["hide_nodes"] = nodes.into();
    render_png_with(engine, &v.to_string(), &o.to_string())
}

/// A character or outfit as a file: `{"format": "json"}`, or `"png"` (default): its picture with the JSON inside, the
/// other options as `render_png_with`. An outfit is drawn on the pack's mannequin.
pub fn save(engine: &Engine, json_text: &str, options_json: &str) -> Result<Vec<u8>, String> {
    let v = portable(engine, object(parse_json(json_text)?)?);
    let o = if options_json.trim().is_empty() { json!({}) } else { parse_json(options_json)? };
    match o["format"].as_str().unwrap_or("png") {
        "json" => serde_json::to_vec_pretty(&v).map_err(|e| e.to_string()),
        "png" => put_text(&picture_png(engine, &v, &o)?, &v.to_string()),
        f => Err(format!("\"format\": \"png\" or \"json\", not \"{f}\"")),
    }
}

/// A PNG the caller made itself, with the character or outfit put inside: `open` reads it like one from `save`.
pub fn tag_png(engine: &Engine, png: &[u8], json_text: &str) -> Result<Vec<u8>, String> {
    put_text(png, &portable(engine, object(parse_json(json_text)?)?).to_string())
}

/// A saved file (JSON, or a PNG with one inside): `{"kind": "character" | "outfit", "data": {...}, "missing": {"packs",
/// "items"}}` (see `missing`). An error for anything else, an ordinary picture too.
pub fn open(engine: &Engine, file: &[u8]) -> Result<Value, String> {
    let png = file.starts_with(PNG);
    let t = if png {
        find_text(file)?.ok_or("this picture has no UKi character or outfit in it. It is an ordinary PNG, or a website or program saved it again and dropped what was inside")?
    } else {
        std::str::from_utf8(file).map_err(|_| "not a UKi character or outfit (a JSON file, or a PNG saved by UKi)")?.trim_start_matches('\u{feff}').to_string()
    };
    let v = parse_json(&t).map_err(|e| format!("not a UKi character or outfit: {e}"))?;
    if !MAPS.iter().chain(&["copies"]).any(|k| v[*k].is_object() || v[*k].is_array()) {
        return Err("not a UKi character or outfit".into());
    }
    let kind = v["kind"].as_str().unwrap_or("character").to_string();
    if kind != "character" && kind != "outfit" {
        return Err(format!("a UKi file of a kind this version does not know: \"{kind}\""));
    }
    Ok(json!({ "missing": missing(engine, &v), "kind": kind, "data": v }))
}

// ---- PNG chunks ----

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const KEY: &[u8] = b"UKi\0";

/// The chunks of a PNG: (type, data, where the chunk starts and ends).
fn chunks(png: &[u8]) -> Result<Vec<(&[u8], &[u8], usize, usize)>, String> {
    if !png.starts_with(PNG) {
        return Err("not a PNG".into());
    }
    let (mut at, mut out) = (PNG.len(), Vec::new());
    while let Some(head) = png.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let end = at + 12 + len;
        let data = png.get(at + 8..at + 8 + len).filter(|_| end <= png.len()).ok_or("the PNG is cut off")?;
        out.push((&head[4..8], data, at, end));
        at = end;
        if &head[4..8] == b"IEND" { break; }
    }
    Ok(out)
}

fn find_text(png: &[u8]) -> Result<Option<String>, String> {
    let Some(c) = chunks(png)?.into_iter().find(|c| c.0 == b"iTXt" && c.1.starts_with(KEY)) else { return Ok(None) };
    // keyword, not compressed (2 bytes), language and translated keyword (each up to a zero byte), the text
    let body = c.1.get(KEY.len() + 2..).unwrap_or_default();
    let t = body.splitn(3, |&b| b == 0).nth(2).filter(|_| c.1[KEY.len()] == 0).ok_or("the UKi data in this picture is damaged")?;
    String::from_utf8(t.to_vec()).map(Some).map_err(|_| "the UKi data in this picture is damaged".into())
}

fn put_text(png: &[u8], t: &str) -> Result<Vec<u8>, String> {
    let mut body = b"iTXt".to_vec();
    body.extend(KEY);
    body.extend([0, 0, 0, 0]);
    body.extend(t.as_bytes());
    let mut out = PNG.to_vec();
    let mut put = false;
    for (kind, data, from, to) in chunks(png)? {
        if kind == b"iTXt" && data.starts_with(KEY) { continue; }
        if kind == b"IDAT" && !std::mem::replace(&mut put, true) {
            out.extend((body.len() as u32 - 4).to_be_bytes());
            out.extend(&body);
            out.extend(crc(&body).to_be_bytes());
        }
        out.extend(&png[from..to]);
    }
    Ok(out)
}

fn crc(b: &[u8]) -> u32 {
    !b.iter().fold(!0u32, |c, &x| (0..8).fold(c ^ x as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
}

// ---- C interface ----

unsafe fn slice<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if p.is_null() { &[] } else { std::slice::from_raw_parts(p, len) }
}

fn bytes_result(r: Result<Vec<u8>, String>, out_len: *mut usize) -> *mut u8 {
    match r {
        Ok(b) => give(b, out_len),
        Err(e) => {
            set_error(e);
            unsafe { *out_len = 0 };
            std::ptr::null_mut()
        }
    }
}

/// A character's outfit (UTF-8 JSON both ways, see `outfit`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_outfit(engine: *const Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    let e = &(*engine).engine;
    text_result(parse_json(text(json, json_len)).and_then(|v| outfit(e, &v)).map(|v| v.to_string()), out_len)
}

/// A character in an outfit (UTF-8 JSON, see `wear`; `add` 0: exactly the outfit, else on top of what is worn).
/// Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_wear(engine: *const Handle, json: *const u8, json_len: usize, outfit: *const u8, outfit_len: usize, add: i32, out_len: *mut usize) -> *mut u8 {
    let e = &(*engine).engine;
    let r = parse_json(text(json, json_len)).and_then(|v| wear(e, &v, &parse_json(text(outfit, outfit_len))?, add != 0));
    text_result(r.map(|v| v.to_string()), out_len)
}

/// A character or outfit as the bytes of a PNG or JSON file (see `save`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_save(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    bytes_result(save(&(*engine).engine, text(json, json_len), text(options, options_len)), out_len)
}

/// The caller's own PNG with a character or outfit put inside (see `tag_png`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_tag_png(engine: *const Handle, png: *const u8, png_len: usize, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    bytes_result(tag_png(&(*engine).engine, slice(png, png_len), text(json, json_len)), out_len)
}

/// A saved file's bytes read (UTF-8 JSON, see `open`). Returns null on failure (an ordinary picture is one).
#[no_mangle]
pub unsafe extern "C" fn uki_open(engine: *const Handle, file: *const u8, file_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(open(&(*engine).engine, slice(file, file_len)).map(|v| v.to_string()), out_len)
}
