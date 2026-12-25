//! UKi's plain C interface, shared by every wrapper: C# (P/Invoke), Python (ctypes) and JavaScript
//! (the same functions compiled to WebAssembly).
//!
//! A character travels as JSON text (the same shape the editor uses):
//! `{"options":{"Tab":n}, "worn":{"Tab":bool}, "settings":{"Tab":{"field":n}}, "colors":{"Tab":["RRGGBB" or "RRGGBBAA",null,null]},
//!   "sliders":{"Name":n}, "frames":[["<rig path>",frame],...], "copies":[{"family","option","attach","depth","sides","sliders","colors","settings","turn","line_color","patterns"}]}`
//! Missing fields keep the pack's defaults.
//!
//! Every byte buffer the library returns is freed with `uki_free_bytes(ptr, len)`.

pub mod builtin;
pub mod drawlist;
#[cfg(not(target_arch = "wasm32"))]
pub mod gpu;
pub mod saves;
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

/// A tab's or accessory family's readable name (an item's place: families hold items too).
fn public_item_tab(n: &NameMap, pack: &uki_format::Pack, tab: &str) -> String {
    if pack.accessories.iter().any(|f| f.name == tab) { n.public(NameKind::Family, tab) } else { n.public(NameKind::Tab, tab) }
}

/// Part paths as the tree has them (`real_path`), for one character.
fn real_paths(engine: &Engine, ch: &Character, paths: Vec<String>) -> Vec<String> {
    if !paths.iter().any(|p| p.starts_with('~')) {
        return paths;
    }
    let tree = engine.build(ch);
    paths.iter().map(|p| real_path(engine, ch, &tree, p)).collect()
}

/// A part path as the tree has it. An accessory item's parts sit under `~<copy_id>` (uki_items::family): that is the
/// copy of the family being edited (copy setting `edit`), else the first the character wears (its side 1 node, else side 0);
/// other paths are as given.
fn real_path(engine: &Engine, ch: &Character, tree: &uki_format::RigNode, p: &str) -> String {
    let Some(rest) = p.strip_prefix('~') else { return p.to_string() };
    let (cid, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let Some(fam) = engine.pack().accessories.iter().find(|f| f.copy_id == cid) else { return p.to_string() };
    let copies: Vec<_> = ch.copies.iter().filter(|c| &*c.family == fam.name.as_str()).collect();
    let k = copies.iter().position(|c| c.settings.get("edit").is_some_and(|&e| e != 0)).unwrap_or(0);
    let Some(c) = copies.get(k) else { return p.to_string() };
    let slot = c.settings.get("slot").map_or(k, |&s| s.max(0) as usize);
    fn find(n: &uki_format::RigNode, id: &str, path: &str) -> Option<String> {
        for c in &n.children {
            let cp = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
            if c.id == id {
                return Some(cp);
            }
            if let Some(x) = find(c, id, &cp) {
                return Some(x);
            }
        }
        None
    }
    for side in [1, 0] {
        if let Some(at) = find(tree, &format!("{cid}{slot}_{side}"), "") {
            return if tail.is_empty() { at } else { format!("{at}/{tail}") };
        }
    }
    p.to_string()
}

/// What `uki_load` hands out: the engine plus the pack's Kisekae code tables, read on first use.
pub struct Handle {
    pub engine: Engine,
    tables: std::sync::OnceLock<Option<uki_kkcode::Tables>>,
    /// for `restack`: the pack before any add-ons, and the tabs the last stacking wrote to
    restack: Option<Box<(uki_items::Pristine, std::collections::BTreeSet<usize>)>>,
    /// pose searches run in slices (asset requests "pose_search" / "pose_step"), by token
    searches: Vec<(u64, uki_engine::PoseSearch<u16>)>,
}

impl Handle {
    pub fn new(engine: Engine) -> Handle {
        Handle { engine, tables: std::sync::OnceLock::new(), restack: None, searches: Vec::new() }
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
    // options that are an item's other art while a tag is worn: not for choosing (lists leave them out)
    let alternates = |p: &uki_format::Pack, tab: &str| p.stack.links.iter().filter(|l| l.tab == tab).flat_map(|l| l.alternates.iter().map(|a| a.1)).collect::<Vec<u32>>();
    let p = engine.pack();
    let n = engine.names();
    let tabs: Vec<Value> = p.tabs.iter().map(|t| json!({
        "name": n.public(NameKind::Tab, &t.name), "category": t.category, "label": t.label, "count": t.options.len(),
        "alternates": alternates(p, &t.name),
        "default": t.default, "worn": t.worn, "switch": !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()),
        "slots": t.color_slots, "part_of": t.part_of.as_ref().map(|x| n.public_owner(x)),
        // per option, per slot: the colour shown when the character sets none (for colour pickers)
        "default_colors": (0..t.options.len() as u32).map(|o| (0..color_count(t.color_slots.min(3), t.bindings.get(o as usize))).map(|k| hex_of(&engine.default_color(&t.name, o, k))).collect::<Vec<_>>()).collect::<Vec<_>>(),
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
    // (the frame numbers of effects belong to the effects)
    for s in p.inputs.iter().filter(|s| !p.stack.effects.iter().any(|e| e.input == s.name)) {
        let name = n.public(NameKind::Slider, &s.name);
        if !sliders.iter().any(|x| x["name"] == name.as_str()) {
            sliders.push(json!({"name": name, "category": s.category, "range": s.range, "default": s.default}));
        }
    }
    let accessories: Vec<Value> = p.accessories.iter().map(|f| json!({
        "name": n.public(NameKind::Family, &f.name), "count": f.options.len(), "alternates": alternates(p, &f.name), "attach": f.attach.iter().map(|a| a.value).collect::<Vec<_>>(),
        // per attach point: the part its first mount hangs the copy on (the editor names the places by it);
        // "<parent>~<part>": hung on the parent but following that part (KKL's head place among the body's layers)
        "attach_parts": f.attach.iter().map(|a| a.mounts.first().map_or(String::new(), |m| match &m.follow { Some(fl) => format!("{}~{fl}", m.parent), None => m.parent.clone() })).collect::<Vec<_>>(),
        "default_attach": f.default_attach, "default_depth": f.default_depth,
        "default_colors": (0..f.options.len() as u32).map(|o| (0..color_count(3, f.bindings.get(o as usize))).map(|k| hex_of(&engine.default_copy_color(&f.name, o, k))).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "sliders": f.sliders.iter().map(|s| json!({"name": n.public_copy_slider(&f.name, &s.name), "range": s.range, "default": s.default})).collect::<Vec<_>>(),
    })).collect();
    let default_copies: Vec<Value> = p.default_copies.iter().map(|d| json!({"family": n.public(NameKind::Family, &d.family), "option": d.option, "attach": d.attach, "depth": d.depth, "sides": d.sides,
        "sliders": d.sliders.iter().map(|(k, v)| (n.public_copy_slider(&d.family, k), *v)).collect::<HashMap<_, _>>(), "turn": d.turn, "colors": [null, null, null]})).collect();
    // a family's own slider (the hairpieces' X, ScaleX...) is "<family>:<slider>" in readable names: families share
    // slider names, and the page shows it for the family's selected copy
    let control = |x: &String| match p.accessories.iter().find(|f| f.sliders.iter().any(|s| &s.name == x)) {
        Some(f) => format!("{}:{}", n.public(NameKind::Family, &f.name), n.public_copy_slider(&f.name, x)),
        None => item_name(n, x),
    };
    let menu: Vec<Value> = p.menu.iter().map(|m| json!({"name": m.name, "label": m.label, "color": m.color, "row": m.row,
        "rows": m.rows.iter().map(|r| r.iter().map(control).collect::<Vec<_>>()).collect::<Vec<_>>(), "labels": m.labels,
        "sections": m.sections.iter().map(|s| json!({"title": s.title, "tab": s.tab, "item": if s.item.is_empty() { String::new() } else { control(&s.item) }})).collect::<Vec<_>>(),
        "links": m.links.iter().map(|l| json!({"name": l.name, "label": l.label,
            "pairs": l.pairs.iter().map(|(a, b)| (control(a), control(b))).collect::<Vec<_>>()})).collect::<Vec<_>>()})).collect();
    let layer_items: Vec<String> = p.layer_items.iter().map(control).collect();
    json!({"tabs": tabs, "sliders": sliders, "accessories": accessories, "default_copies": default_copies, "menu": menu, "layer_items": layer_items,
        // choices that go with a slider (an arm's layer): settings[slider][field]
        "slider_settings": p.stack.slider_settings.iter().map(|s| json!({ "slider": n.public_owner(&s.slider), "owner": n.public_owner(if s.owner.is_empty() { &s.slider } else { &s.owner }), "field": n.public_setting(if s.owner.is_empty() { &s.slider } else { &s.owner }, &s.field), "label": s.label,
            "values": s.values, "default": s.default.or(s.values.first().map(|v| v.0)).unwrap_or(0), "range": s.range,
            "from": s.from.as_ref().map(|f| json!({ "field": n.public_setting(if s.owner.is_empty() { &s.slider } else { &s.owner }, &f.field), "default": f.default, "values": f.values })), "front": s.front, "under": s.under, "bare": s.bare.iter().map(|(t, o)| (n.public_owner(t), *o)).collect::<HashMap<_, _>>() })).collect::<Vec<_>>(), "stack_id": p.stack_id(),
        "tan_tab": engine.tan_tabs().map(|(t, _)| n.public_owner(&t)),
        "skin_tab": engine.tan_tabs().map(|(_, s)| n.public_owner(&s)),
        // body parts a character can colour apart from the skin (character `part_colors`)
        "body_parts": p.stack.body_parts.iter().map(|b| json!({ "name": b.name, "label": b.label })).collect::<Vec<_>>(),
        "patterns": p.stack.patterns.iter().map(|x| json!({ "id": x.id, "label": x.label })).collect::<Vec<_>>(),
        "effects": effects_json(engine),
        // `pair`: a part on each side (else one on the middle)
        "effect_places": p.stack.effect_places.iter().map(|x| json!({ "name": x.name, "label": x.label, "pair": x.other.is_some() })).collect::<Vec<_>>(),
        // add-on items (the built-in ones too): name, place and the other side's item, as in a stack report
        "items": p.stack.items.iter().map(|i| { let mut v = json!({ "id": i.id, "label": i.label, "tab": public_item_tab(&n, p, &i.tab), "option": i.option });
            if let Some(q) = i.pair.clone().or_else(|| p.stack.items.iter().find(|x| x.pair.as_deref() == Some(i.id.as_str())).map(|x| x.id.clone())) { v["pair"] = json!(q); }
            // the design it is shaped on (it follows that one's rules)
            if let Some(r) = p.stack.rule_as.iter().rev().find(|r| r.0 == i.tab && r.1 == i.option) { v["like"] = json!(r.2); }
            if !i.color_names.is_empty() { v["color_names"] = json!(i.color_names); } v }).collect::<Vec<_>>(),
        // options that are sets of switches: the option's value adds 2^i for each bit i that is on
        "flags": p.stack.flags.iter().filter(|f| !engine.switch_tabs().contains(&f.name)).map(|f| json!({ "name": n.public(NameKind::Tab, &f.name), "flip": f.flip,
            "bits": f.bits.iter().map(|b| json!({ "label": b.label, "frame": b.frame.as_ref().map(|(s, r, d)| json!({ "slider": n.public(NameKind::Slider, s), "range": r, "default": d })) })).collect::<Vec<_>>() })).collect::<Vec<_>>()})
}

/// A tab, slider or accessory family (menu controls, layer owners; "<family>:<n>" for one copy), readable.
pub fn item_name(n: &NameMap, x: &str) -> String {
    if let Some((f, i)) = x.split_once(':') {
        return format!("{}:{i}", n.public(NameKind::Family, f));
    }
    let fam = n.public(NameKind::Family, x);
    if fam != x { fam } else { n.public_owner(x) }
}

/// The pack's name of a readable tab, slider or accessory family ("<family>:<n>" too); None = a renamed old name.
pub fn item_internal(n: &NameMap, x: &str) -> Option<String> {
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

/// Colours per slot, as many as given (at least the game's three; null = not set).
fn colors(v: &Value) -> uki_format::Colors {
    let mut c: uki_format::Colors = v.as_array().into_iter().flatten().take(255).map(hex).collect();
    c.resize(c.len().max(3), None);
    c
}

/// How many colours an option has: `base`, or as many as its own pieces take.
fn color_count(base: u8, bindings: Option<&Vec<uki_format::ColorBinding>>) -> u8 {
    bindings.into_iter().flatten().filter(|b| b.source.is_none() && b.slot >= 3).map(|b| b.slot + 1).max().unwrap_or(0).max(base)
}

fn hex_of(c: &Option<Rgba>) -> Value {
    c.map(|c| Value::String(if c.3 < 255 { format!("{:02X}{:02X}{:02X}{:02X}", c.0, c.1, c.2, c.3) } else { format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2) })).unwrap_or(Value::Null)
}

/// A character as JSON (the shape `character` reads). "copies" is always written, so the character wears
/// exactly these copies and not the pack's defaults.
pub fn character_json(engine: &Engine, ch: &Character) -> Value {
    let n = engine.names();
    let layer = |p: &uki_engine::PatternUse| json!({ "slot": p.slot, "pattern": p.pattern, "scale": p.scale, "angle": p.angle, "x": p.x, "y": p.y, "color": hex_of(&p.color), "curve": p.curve, "mirror_x": p.mirror_x, "mirror_y": p.mirror_y });
    let copies: Vec<Value> = ch.copies.iter().map(|c| { let mut v = json!({
        "family": n.public(NameKind::Family, &c.family), "option": c.option, "attach": c.attach, "depth": c.depth, "sides": c.sides,
        "sliders": c.sliders.iter().map(|(k, v)| (n.public_copy_slider(&c.family, k), *v)).collect::<HashMap<_, _>>(),
        "colors": c.colors.iter().map(hex_of).collect::<Vec<_>>(),
        "settings": c.settings.iter().map(|(k, v)| (n.public(NameKind::CopySetting, k), *v)).collect::<HashMap<_, _>>(),
        "turn": c.turn, "line_color": hex_of(&c.line_color),
    });
    if !c.patterns.is_empty() { v["patterns"] = json!(c.patterns.iter().map(layer).collect::<Vec<_>>()); }
    v }).collect();
    let colors: serde_json::Map<String, Value> = ch.colors.iter()
        .map(|(t, c)| (n.public_owner(t), Value::Array(c.iter().map(hex_of).collect()))).collect();
    let settings: HashMap<String, HashMap<String, i32>> = ch.settings.iter()
        .map(|(t, f)| (n.public_owner(t), f.iter().map(|(k, v)| (n.public_setting(t, k), *v)).collect())).collect();
    let mut v = json!({
        "options": ch.options.iter().map(|(k, v)| (n.public_owner(k), engine.item_name(k, *v).map_or(json!(*v), |x| json!(x)))).collect::<HashMap<_, _>>(),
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
    if !ch.effects.is_empty() {
        // (what is left at its default is left out)
        v["effects"] = json!(ch.effects.iter().map(|u| {
            let d = uki_engine::EffectUse::default();
            let mut e = json!({ "effect": u.effect });
            if let Some(p) = &u.place { e["place"] = json!(p); }
            if let Some(s) = u.sides { e["sides"] = json!(s); }
            if let Some(f) = u.frame { e["frame"] = json!(f); }
            for (k, x, y) in [("x", u.x, d.x), ("y", u.y, d.y), ("scale", u.scale, d.scale), ("angle", u.angle, d.angle), ("opacity", u.opacity, d.opacity)] {
                if x != y { e[k] = json!(x); }
            }
            if u.behind { e["behind"] = json!(true); }
            if u.colors.iter().any(|c| c.is_some()) { e["colors"] = json!(u.colors.iter().map(hex_of).collect::<Vec<_>>()); }
            e
        }).collect::<Vec<_>>());
    }
    if !ch.patterns.is_empty() {
        v["patterns"] = json!(ch.patterns.iter().map(|p| {
            let mut x = layer(p);
            x["tab"] = json!(n.public_owner(&p.tab));
            x
        }).collect::<Vec<_>>());
    }
    if !ch.draw_anyway.is_empty() {
        v["draw_anyway"] = json!(ch.draw_anyway.iter().map(|t| n.public_owner(t)).collect::<Vec<_>>());
    }
    if !ch.part_colors.is_empty() {
        v["part_colors"] = json!(ch.part_colors.iter().map(|(p, c)| json!({ "part": p, "color": hex_of(&Some(*c)) })).collect::<Vec<_>>());
    }
    if !ch.paint.is_empty() {
        v["paint"] = json!(ch.paint.iter().map(|p| json!({ "tab": n.public_owner(&p.tab), "option": p.option, "color": hex_of(&Some(p.color)), "amount": (p.amount * 100.0).round() })).collect::<Vec<_>>());
    }
    if let Some(o) = &ch.overlay {
        v["overlay"] = json!({ "mode": o.mode.name(), "color": hex_of(&Some(o.color)), "amount": (o.amount * 100.0).round() as i64 });
    }
    if !ch.tan_lines.is_empty() {
        v["tan_lines"] = json!(ch.tan_lines.iter().map(|(t, o, a)| json!({ "tab": n.public_owner(t), "option": o, "amount": (a * 100.0).round() })).collect::<Vec<_>>());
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
    // items of packs that are not loaded are left out: not worn (a tab without a switch keeps its default)
    let mut absent: Vec<String> = Vec::new();
    // readable names -> the pack's (a name the pack renamed is not read under its old name)
    for (t, o) in map("options") {
        // a number, or an item's stable name
        if let Some(name) = o.as_str() {
            match engine.item_by_name(name) {
                Some((t, o)) => { ch.options.insert(t, o); }
                None => absent.extend(n.internal_owner(&t)),
            }
        } else if let (Some(o), Some(t)) = (o.as_u64(), n.internal_owner(&t)) { ch.options.insert(t, o as u32); }
    }
    for (t, w) in map("worn") {
        if let (Some(w), Some(t)) = (w.as_bool(), n.internal_owner(&t)) { ch.worn.insert(t, w); }
    }
    for t in absent {
        if engine.pack().tabs.iter().any(|x| x.name == t && saves::can_switch(x)) { ch.worn.insert(t, false); }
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
    // an option given as a number (in its tab) or as an item's stable name (None: its pack is not loaded)
    let item = |tab: Option<String>, o: &Value| -> Option<(String, u32)> {
        match o.as_str() {
            Some(name) => engine.item_by_name(name),
            None => Some((tab?, o.as_u64()? as u32)),
        }
    };
    // tan lines: [{"tab": "Bra", "option": 14, "amount": 0-100}]: tan in that item's shape (worn or not)
    for t in v["tan_lines"].as_array().into_iter().flatten() {
        if let Some((tab, o)) = item(t["tab"].as_str().and_then(|x| n.internal_owner(x)), &t["option"]) {
            ch.tan_lines.push((tab, o, (t["amount"].as_f64().unwrap_or(100.0) / 100.0) as f32));
        }
    }
    // paint: skin in an item's shape towards a colour, in order (later on top): [{"tab": "RightGlove", "option": 3,
    // "color": "RRGGBB", "amount": 0-100}] (the item's own fading art fades it)
    for t in v["paint"].as_array().into_iter().flatten() {
        if let (Some((tab, option)), Some(color)) = (item(t["tab"].as_str().and_then(|x| n.internal_owner(x)), &t["option"]), hex(&t["color"])) {
            ch.paint.push(uki_engine::Paint { tab, option, color, amount: (t["amount"].as_f64().unwrap_or(100.0) / 100.0) as f32 });
        }
    }
    // a colour over the whole character: {"mode": "mix" | "dim" | "light" | "invert", "color": "RRGGBB", "amount": 0-100}
    if let Some(color) = hex(&v["overlay"]["color"]) {
        let mode = v["overlay"]["mode"].as_str().and_then(uki_engine::OverlayMode::from_name).unwrap_or(uki_engine::OverlayMode::Mix);
        ch.overlay = Some(uki_engine::Overlay { mode, color, amount: (v["overlay"]["amount"].as_f64().unwrap_or(100.0) / 100.0) as f32 });
    }
    // for editors: these tabs' and families' items as if their needs were met and nothing worn had a tag
    ch.draw_anyway = v["draw_anyway"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(|t| n.internal_owner(t).unwrap_or_else(|| t.to_string())).collect();
    // body parts in their own skin colour, in order (later wins): [{"part": "RightArm", "color": "RRGGBB"}]
    for c in v["part_colors"].as_array().into_iter().flatten() {
        if let (Some(part), Some(col)) = (c["part"].as_str(), hex(&c["color"])) {
            ch.part_colors.push((part.to_string(), col));
        }
    }
    // pattern layers, in order: [{"tab": "Skirt", "slot": 0, "pattern": "me:dots", "color": "RRGGBB[AA]", "scale": 1,
    // "angle": 0, "x": 0, "y": 0, "curve": false, "mirror_x": false, "mirror_y": false}]
    let pattern = |p: &Value, tab: String| -> Option<uki_engine::PatternUse> {
        let f = |k: &str, d: f64| p[k].as_f64().unwrap_or(d) as f32;
        Some(uki_engine::PatternUse { tab, slot: p["slot"].as_u64().unwrap_or(0).min(255) as u8, pattern: p["pattern"].as_str()?.to_string(), scale: f("scale", 1.0), angle: f("angle", 0.0), x: f("x", 0.0), y: f("y", 0.0), color: hex(&p["color"]), curve: p["curve"].as_bool().unwrap_or(false),
            mirror_x: p["mirror_x"].as_bool().unwrap_or(false), mirror_y: p["mirror_y"].as_bool().unwrap_or(false) })
    };
    for p in v["patterns"].as_array().into_iter().flatten() {
        ch.patterns.extend(p["tab"].as_str().and_then(|x| n.internal_owner(x)).and_then(|tab| pattern(p, tab)));
    }
    // effects, in order: [{"effect": "kk:tears", "frame": 4, "place": "Eye", "sides": 0, "x": 0, "y": 0, "scale": 1,
    // "angle": 0, "opacity": 1, "behind": false, "colors": ["RRGGBB"]}]; the game's switches of older characters too
    engine.effects_from_switches(&mut ch);
    for u in v["effects"].as_array().into_iter().flatten() {
        let Some(id) = u["effect"].as_str() else { continue };
        let f = |k: &str, d: f64| u[k].as_f64().unwrap_or(d) as f32;
        ch.effects.push(uki_engine::EffectUse { effect: id.to_string(), place: u["place"].as_str().filter(|p| !p.is_empty()).map(|p| p.to_string()), sides: u["sides"].as_u64().map(|s| s.min(2) as u8),
            x: f("x", 0.0), y: f("y", 0.0), scale: f("scale", 1.0), angle: f("angle", 0.0), frame: u["frame"].as_u64().map(|n| n.min(65535) as u16), opacity: f("opacity", 1.0),
            behind: u["behind"].as_bool().unwrap_or(false), colors: colors(&u["colors"]) });
    }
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
        // (a named item whose pack is not loaded, or of another family: no copy)
        let option = match c["option"].as_str() {
            Some(name) => match engine.item_by_name(name) { Some((t, o)) if t == family => o, _ => continue },
            None => c["option"].as_u64().unwrap_or(0) as u32,
        };
        ch.copies.push(AccessoryCopy {
            sliders: ints(&c["sliders"]).into_iter().filter_map(|(k, x)| Some((n.internal_copy_slider(&family, &k)?, x))).collect(),
            settings: ints(&c["settings"]).into_iter().filter_map(|(k, x)| Some((n.internal(NameKind::CopySetting, &k)?, x))).collect(),
            family,
            option,
            attach: c["attach"].as_i64().map(|x| x as i32),
            depth: c["depth"].as_i64().map(|x| x as i32),
            sides: c["sides"].as_u64().unwrap_or(0) as u8,
            colors: colors(&c["colors"]),
            line_color: hex(&c["line_color"]),
            turn: c["turn"].as_bool().unwrap_or(false),
            patterns: c["patterns"].as_array().into_iter().flatten().filter_map(|p| pattern(p, String::new())).collect(),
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
    Ok(picture_image_bytes(&picture(engine, &ch, &opt, &o)))
}

/// A picture as `render_rgba` gives it: width, height (u32 little-endian), straight RGBA8 rows.
pub fn picture_image_bytes(img: &uki_engine::Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + img.rgba.len());
    out.extend_from_slice(&img.width.to_le_bytes());
    out.extend_from_slice(&img.height.to_le_bytes());
    out.extend_from_slice(&img.rgba);
    out
}

/// The picture as SVG text: vector paths, sharp at any size. Same options, size and anchor as `render_png_with`;
/// groups carry `data-node="<rig path>"`. `"layers"` (true or a list, as `render_layers_json`): one group per layer,
/// `<g data-layer="z" data-owner="<tab>" data-under="<tabs>">`, in the layers' frame; `data-under` groups are hidden.
/// `"seam_fix"`: no lines in browsers where clothes meet; omitted = on, with `layers` off.
pub fn render_svg(engine: &Engine, character_json: &str, options_json: &str) -> Result<String, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    let fix = o["seam_fix"].as_bool();
    Ok(match &o["layers"] {
        Value::Bool(true) => engine.render_svg_layers(&ch, &opt, engine.layer_items(), fix.unwrap_or(false)).text,
        Value::Array(l) => engine.render_svg_layers(&ch, &opt, &l.iter().filter_map(|t| item_internal(engine.names(), t.as_str()?)).collect::<Vec<_>>(), fix.unwrap_or(false)).text,
        _ => return Ok(engine.render_svg(&ch, &opt, fix.unwrap_or(true)).text),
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

/// The picture's layers as draw lists (UTF-8 JSON): `{"width", "height", "origin", "layers": [{"owner", "under",
/// "blend", "cmds"}]}`; owners, `under` and the `layers` option as `render_layers_json`, commands as
/// `drawlist::draw_list_json`, all in the one frame. A see-through picture is the weighted sum of pictures, each the
/// layers whose owner is shown and whose `under` items are not all shown (`Engine::layer_draw_lists`, `DrawLayers::mix`).
pub fn layer_draw_lists_json(engine: &Engine, character_json: &str, options_json: &str) -> Result<String, String> {
    let (ch, opt, o) = prepare(engine, character_json, options_json)?;
    let n = engine.names();
    let tabs: Vec<String> = match o["layers"].as_array() {
        Some(l) => l.iter().filter_map(|t| item_internal(n, t.as_str()?)).collect(),
        None => engine.layer_items().to_vec(),
    };
    let l = engine.layer_draw_lists(&ch, &opt, &tabs);
    let layers: Vec<Value> = l.layers.iter().map(|x| json!({
        "owner": x.owner.as_ref().map(|o| item_name(n, o)),
        "under": if x.under.is_empty() { Value::Null } else { json!(x.under.iter().map(|u| item_name(n, u)).collect::<Vec<_>>()) },
        "blend": if x.blend == uki_format::Blend::Normal { Value::Null } else { Value::String(format!("{:?}", x.blend).to_lowercase()) },
        "cmds": drawlist::cmds_json(&x.cmds),
    })).collect();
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
pub fn picture(engine: &Engine, ch: &Character, opt: &RenderOptions, o: &Value) -> uki_engine::Image {
    let items: Vec<(String, f32)> = o["see_through"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((item_internal(engine.names(), k)?, v.as_f64()? as f32))).collect();
    if items.is_empty() { engine.render(ch, opt) } else { engine.render_see_through(ch, opt, &items) }
}

/// The character and render options of a render call (`hide`, `hide_nodes`, `alpha` already applied to it).
pub fn prepare(engine: &Engine, character_json: &str, options_json: &str) -> Result<(Character, RenderOptions, Value), String> {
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

pub(crate) fn give(bytes: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    let mut b = bytes.into_boxed_slice();
    unsafe { *out_len = b.len() };
    let p = b.as_mut_ptr();
    std::mem::forget(b);
    p
}

pub(crate) unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

thread_local! {
    static LAST_ERROR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub(crate) fn set_error(e: String) {
    LAST_ERROR.with(|l| *l.borrow_mut() = e);
}

/// Load a pack (.ukpack bytes) with the built-in add-ons (UKiAddons: preset patterns) stacked on. Returns null on
/// failure (see `uki_last_error`).
#[no_mangle]
pub unsafe extern "C" fn uki_load(pack: *const u8, len: usize) -> *mut Handle {
    match builtin::engine_with_builtins(std::slice::from_raw_parts(pack, len)) {
        Ok(e) => Box::into_raw(Box::new(Handle::new(e))),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

/// `uki_load` without the built-in add-ons: only the pack itself.
#[no_mangle]
pub unsafe extern "C" fn uki_load_bare(pack: *const u8, len: usize) -> *mut Handle {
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

/// Add custom items (`uki/docs/ITEM_FORMAT.md` section 2) to a loaded pack. `bundle`: UTF-8 JSON
/// `{"items": <items.json>, "files": {"<art file>": "<svg text>"}}`. Returns JSON `[{"id", "label", "tab", "option"}]`
/// (`tab` in the readable names characters use), or null on failure (see `uki_last_error`; the pack is unchanged).
#[no_mangle]
pub unsafe extern "C" fn uki_add_items(engine: *mut Handle, bundle: *const u8, bundle_len: usize, out_len: *mut usize) -> *mut u8 {
    match add_items(&mut *engine, text(bundle, bundle_len)) {
        Ok(v) => give(v.into_bytes(), out_len),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

/// See `uki_add_items`.
pub fn add_items(h: &mut Handle, bundle: &str) -> Result<String, String> {
    let mut pack = h.engine.pack().clone();
    let added = uki_items::add_bundle(&mut pack, bundle)?;
    *h = Handle::new(Engine::new(pack));
    let n = h.engine.names();
    let list: Vec<serde_json::Value> = added
        .iter()
        .map(|a| serde_json::json!({ "id": a.id, "label": a.label, "tab": n.public(NameKind::Tab, &a.tab), "option": a.option }))
        .collect();
    Ok(serde_json::Value::Array(list).to_string())
}

/// Add a pattern tile straight from a file, for games (no add-on pack, no editor): UTF-8 JSON `{"id": "game:dots",
/// "label", "file": "dots.svg", "data": "<svg text>" | "data:image/png;base64,...", "width", "height"}`, or `"path":
/// "<file on disk>"` instead of `file` + `data` (not in the web build). `width` / `height` (the repeat cell) default
/// to the file's own size. A character then uses it as `"patterns": [{"tab", "slot", "pattern": "<id>", ...}]`.
/// Returns `{"id", "width", "height"}`, or null on failure (see `uki_last_error`; the pack is unchanged).
#[no_mangle]
pub unsafe extern "C" fn uki_add_pattern(engine: *mut Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(add_pattern(&mut *engine, text(json, json_len)), out_len)
}

/// See `uki_add_pattern`.
pub fn add_pattern(h: &mut Handle, json: &str) -> Result<String, String> {
    let v = parse_json(json)?;
    let id = v["id"].as_str().unwrap_or("");
    let (file, data): (String, Vec<u8>) = match (v["path"].as_str(), v["data"].as_str()) {
        (Some(p), _) => (p.to_string(), std::fs::read(p).map_err(|e| format!("{p}: {e}"))?),
        (None, Some(d)) => {
            let file = v["file"].as_str().unwrap_or(if d.starts_with("data:image/png") { "tile.png" } else { "tile.svg" }).to_string();
            let bytes = match d.strip_prefix("data:").and_then(|r| r.split_once(";base64,")) {
                Some((_, b64)) => decode_base64(b64).ok_or("pattern data: bad base64")?,
                None => d.as_bytes().to_vec(),
            };
            (file, bytes)
        }
        _ => return Err("a pattern needs \"path\" or \"data\"".into()),
    };
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
    // in place (no copy of the pack); a `restack` point stays valid: tiles live in the stack data it puts back
    let keep = h.restack.take();
    let searches = std::mem::take(&mut h.searches);
    let (mut pack, shapes) = take_engine(h).into_parts();
    let n = pack.shapes.len();
    let r = uki_items::add_pattern(&mut pack, id, v["label"].as_str().unwrap_or(""), &file, &data, f("width"), f("height"));
    *h = Handle::new(Engine::with_shapes_kept(pack, shapes, n));
    h.restack = keep;
    h.searches = searches;
    let (w, hh) = r?;
    Ok(json!({ "id": id, "width": w, "height": hh }).to_string())
}

/// Stack add-on packs onto the engine's pack (`docs/PACKS.md`): UTF-8 JSON `{"packs": [<bundle>, ...], "order":
/// ["<pack id>", ...]}`, a bundle being `{"pack": <pack.json>, "files": {"<name>": "<text or data URL>"}}` or
/// `{"packed": "<base64 of a packed add-on>"}`. Returns the report as JSON (see `add_packs`); null if the JSON is bad.
#[no_mangle]
pub unsafe extern "C" fn uki_add_packs(engine: *mut Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(add_packs(&mut *engine, text(json, json_len)), out_len)
}

/// Stack every add-on of a packs folder (packed add-ons, folders with a `pack.json`, its `load-order.txt`). Same
/// report as `uki_add_packs`. Not in the web build.
#[no_mangle]
pub unsafe extern "C" fn uki_add_packs_folder(engine: *mut Handle, path: *const u8, path_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(add_packs_folder(&mut *engine, text(path, path_len)), out_len)
}

/// See `uki_add_packs`. The report: `{"loaded": [ids in load order], "skipped": [{"id", "reason"}], "conflicts":
/// [{"item", "packs"}], "errors": [...], "items": [{"id", "label", "tab", "option", "pair"?}]}` (`items`: every named item
/// now in the pack, `tab` in the readable names characters use; `pair`: the id of the same item for the other side,
/// a left shoe made from a right one, when the pack says so).
pub fn add_packs(h: &mut Handle, json: &str) -> Result<String, String> {
    let v = parse_json(json)?;
    let mut packs = Vec::new();
    let mut bad = Vec::new();
    for b in v["packs"].as_array().into_iter().flatten() {
        match uki_items::AddOn::from_bundle(b) {
            Ok(a) => packs.push(a),
            Err(e) => bad.push((b["pack"]["id"].as_str().unwrap_or("?").to_string(), e)),
        }
    }
    let order: Option<Vec<String>> = v["order"].as_array().map(|o| o.iter().filter_map(|x| x.as_str().map(String::from)).collect());
    Ok(stack_onto(h, packs, order, bad))
}

/// See `uki_add_packs_folder`.
pub fn add_packs_folder(h: &mut Handle, path: &str) -> Result<String, String> {
    let (packs, order, bad) = uki_items::read_folder(std::path::Path::new(path))?;
    Ok(stack_onto(h, packs, order, bad))
}

fn stack_onto(h: &mut Handle, packs: Vec<uki_items::AddOn>, order: Option<Vec<String>>, bad: Vec<(String, String)>) -> String {
    let (pack, mut report) = uki_items::load_stack(h.engine.pack().clone(), packs, order.as_deref());
    report.skipped.extend(bad);
    *h = Handle::new(Engine::new(pack));
    stack_report(h, &report)
}

/// Stack these add-ons in place of the ones stacked by the last `restack` (the first call takes the engine's pack
/// as it is now as the base: call it on an engine with no add-ons of the user's yet). The same pack as a fresh
/// engine with `add_packs`, without decoding or copying the pack: only what stacking wrote is put back (the tabs
/// it wrote to, the base rig, the stack data, shapes and sprites after the base's), and shapes keep their drawing
/// preparation. For editors that stack again after every change. Same JSON and report as `add_packs`.
pub fn restack(h: &mut Handle, json: &str) -> Result<String, String> {
    let v = parse_json(json)?;
    let mut packs = Vec::new();
    let mut bad = Vec::new();
    for b in v["packs"].as_array().into_iter().flatten() {
        match uki_items::AddOn::from_bundle(b) {
            Ok(a) => packs.push(a),
            Err(e) => bad.push((b["pack"]["id"].as_str().unwrap_or("?").to_string(), e)),
        }
    }
    let order: Option<Vec<String>> = v["order"].as_array().map(|o| o.iter().filter_map(|x| x.as_str().map(String::from)).collect());
    let (pristine, touched) = match h.restack.take() {
        Some(b) => *b,
        None => (uki_items::Pristine::of(h.engine.pack()), Default::default()),
    };
    let searches = std::mem::take(&mut h.searches);
    let (mut pack, shapes) = take_engine(h).into_parts();
    pristine.restore(&mut pack, &touched);
    let (pack, mut report) = uki_items::load_stack(pack, packs, order.as_deref());
    report.skipped.extend(bad);
    let keep = pristine.shapes();
    *h = Handle::new(Engine::with_shapes_kept(pack, shapes, keep));
    let out = stack_report(h, &report);
    h.restack = Some(Box::new((pristine, report.tabs)));
    // (pose searches go on: which frames a pose shows does not depend on the add-ons' art)
    h.searches = searches;
    Ok(out)
}

/// The handle's engine, an empty one left in its place (to rebuild the pack in place, without copying it).
fn take_engine(h: &mut Handle) -> Engine {
    std::mem::replace(&mut h.engine, Engine::new(uki_format::Pack::default()))
}

/// See `restack`. Returns the report as JSON; null if the JSON is bad.
#[no_mangle]
pub unsafe extern "C" fn uki_restack(engine: *mut Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(restack(&mut *engine, text(json, json_len)), out_len)
}

/// The effects a character can show. `place`: where it goes without one ("" = the game's own spot); `pair`: one for each
/// side there; `colors`: the ones it is drawn in, for those it can take; `old`: the switch it was in older characters.
fn effects_json(engine: &Engine) -> Value {
    let n = engine.names();
    json!(engine.pack().stack.effects.iter().map(|e| {
        let place = if e.nodes.is_empty() && e.place.is_empty() { engine.pack().stack.effect_places.first().map_or(String::new(), |p| p.name.clone()) } else { e.place.clone() };
        let old = (!e.option.is_empty()).then(|| json!({ "option": n.public(NameKind::Tab, &e.option), "bit": e.bit, "slider": n.public(NameKind::Slider, &e.input), "flip": e.flip.as_ref().map(|(t, f)| (n.public_owner(t), n.public_setting(t, f))) }));
        json!({ "id": e.id, "label": e.label, "frames": e.frames.max(1), "frame": if e.frame == 0 { e.frames.max(1) } else { e.frame },
            "place": place, "pair": e.nodes.len() > 1, "color_names": e.color_names, "colors": e.colors.iter().map(hex_of).collect::<Vec<_>>(), "old": old })
    }).collect::<Vec<_>>())
}

fn stack_report(h: &Handle, report: &uki_items::Report) -> String {
    let n = h.engine.names();
    // `pair`: the same item for the other side (either item of a pair names the other). Kept on the pack's named
    // items, so items stacked earlier (the built-in add-ons, at load) keep theirs in later reports
    let items = &h.engine.pack().stack.items;
    let pair = |id: &str| items.iter().find_map(|i| match &i.pair {
        Some(p) if i.id == id => Some(p.clone()),
        Some(p) if p == id => Some(i.id.clone()),
        _ => None,
    }).or_else(|| report.pairs.iter().find_map(|(a, b)| if a == id { Some(b.clone()) } else if b == id { Some(a.clone()) } else { None }));
    let items: Vec<Value> = h.engine.pack().stack.items.iter()
        .map(|i| {
            let mut v = json!({ "id": i.id, "label": i.label, "tab": public_item_tab(&n, h.engine.pack(), &i.tab), "option": i.option });
            if let Some(p) = pair(&i.id) { v["pair"] = json!(p); }
            if !i.color_names.is_empty() { v["color_names"] = json!(i.color_names); }
            v
        }).collect();
    json!({
        "loaded": report.loaded,
        "skipped": report.skipped.iter().map(|(id, r)| json!({ "id": id, "reason": r })).collect::<Vec<_>>(),
        "conflicts": report.conflicts.iter().map(|(i, p)| json!({ "item": i, "packs": p })).collect::<Vec<_>>(),
        "errors": report.errors, "items": items, "effects": effects_json(&h.engine),
    }).to_string()
}

/// Asset-editor requests (UTF-8 JSON in, JSON out; see `asset`). Null on failure (see `uki_last_error`).
#[no_mangle]
pub unsafe extern "C" fn uki_asset(engine: *mut Handle, json: *const u8, json_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(asset(&mut *engine, text(json, json_len)), out_len)
}

/// Asset-editor requests, by `"op"` (tabs in readable or pack names; frames numbered from 1):
/// - `{"op": "template", "tab"}` -> `{"tab", "color_slots", "kinds": [{"items", "source", "slots": [{"path",
///   "frames", "frame", "pieces"}]}]}`: the kinds of item the tab has (`docs/PACKS.md`, "Item templates");
/// - `{"op": "item_slots", "tab", "option"}` -> the item's slots (same fields; "skin": true = a part of another tab the
///   item can draw, a glove's hand: one frame per option of that tab, pieces named `skin` / `skin-shade` follow the skin; "rests": n = frame 1 is
///   saved and read as the frame it rests on, n, and n as the clip's real first frame, read with "first": true);
/// - `{"op": "frame_svg", "tab", "option", "slot", "frame"}` -> `{"svg"}`: one frame's art, pieces named by role,
///   in the slot's own units (what an add-on's slot art is read in);
/// - `{"op": "links", "tab", "option"}` -> what the item says about others (`tags`, `needs`, `when`, `borrows`, `points`,
///   `attach`, `alternates`: [[when entries that hold], option]; what it lacks is left out), and every tag and point
///   name in the loaded packs (`known_tags`, `known_points`);
/// - `{"op": "effect_svg", "effect", "frame"}` -> `{"svg"}`: one frame of an effect, its middle at 0, 0;
/// - `{"op": "isolate", "character", "options", "tab"}` -> `{"width", "height", "item", "whole"}`: the tab's item alone
///   and the whole character as two RGBA pictures (base64, straight alpha) in the options' canvas; shown as
///   `a * whole + (1 - a) * item` (premultiplied) the rest is see-through at `a`, without seams;
/// - `{"op": "pattern_areas", "character"}` -> `{"tabs": [[tab, slot]], "copies": [[index, slot]]}`: the colour areas of
///   worn items and accessory copies that have something drawn, for a pattern to go on;
/// - `{"op": "place", "character", "options", "paths": [...]}` -> per path `[a, b, c, d, e, f]` (node units -> canvas
///   pixels, as SVG's `matrix(...)`), or null;
/// - `{"op": "frame_poses", "character", "paths", "inputs": [names tried after the rules' own], "skip", "budget"}`
///   -> per path `{"<frame>": <character showing it>}` (one input changed, then random pairs; frames no pose shows are
///   missing);
/// - `{"op": "pose_symbols", "character", "tab", "option", "slot", "inputs", "skip", "budget"}` -> `[{"key", "frame",
///   "character", "svg"}]`: each symbol of a pose part the poses show (a sock drawn per leg pose): where its art is
///   saved, the frame the item shows in it, a character showing it and that frame's art (the editor's "use in every
///   pose"); with `"slots": [...]` instead of `"slot"`, one search for all of them and each entry carries its
///   `"slot"` (the editor's "All poses" of an item);
/// - `{"op": "covering", "character", "tab", "candidates"?}` -> worn items over that tab's item (or an accessory copy, `<family>:<n>`) or hiding parts of it
///   (candidates: tab names; default the pack's layer items);
/// - `{"op": "zones", "tab", "option"}` -> `[{"path", "label", "on"}]`: a rule-only tab's pieces (empty: not one);
/// - `{"op": "part_check", "character", "tab", "option", "slot"}` -> `{"ok", "off", "why", "key"}` (`key`: where the
///   editor saves this part's art on this character: the slot, or `slot@sprite` for a pose's own symbol); whether the part can be
///   edited safely (its shown frame through SVG and back draws the same; "pose": its art comes from the limb's pose);
/// - `{"op": "shown", "character", "paths": [...]}` -> the frame each slot path shows on that character (0: none);
/// - `{"op": "pack", "pack": <pack.json>, "files": {...}}` -> `{"packed": "<base64>", "needs": [...]}`: an add-on
///   bundle as one packed file (`needs` filled from what it references);
/// - `{"op": "unpack", "packed": "<base64>"}` -> `{"pack", "files"}` (SVG and JSON files as text, others as data URLs).
pub fn asset(h: &mut Handle, json: &str) -> Result<String, String> {
    let v = parse_json(json)?;
    if v["op"] == "part_check" {
        return part_check(h, &v);
    }
    if v["op"] == "pose_search" || v["op"] == "pose_step" {
        return pose_search(h, &v);
    }
    let h: &Handle = h;
    let pack = h.engine.pack();
    let names = h.engine.names();
    let tab_of = |v: &Value| -> Result<usize, String> {
        let t = v["tab"].as_str().ok_or("no \"tab\"")?;
        let own = names.internal_owner(t).unwrap_or_else(|| t.to_string());
        pack.tabs.iter().position(|x| x.name == own).or_else(|| uki_items::family::family_tab(pack, t)).ok_or_else(|| format!("no tab {t}"))
    };
    // a part's readable name: the pack's, else its last path segment
    // ("skin": another tab's part this item draws, whose skin pieces follow the body's skin colour)
    let slot_json = |s: &uki_items::Slot, label: String| json!({ "path": s.path, "skin": pack.stack.shared_parts.iter().any(|p| p.path == s.path),
        "note": pack.stack.shared_parts.iter().find(|p| p.path == s.path).map_or("", |p| p.note.as_str()), "frames": s.frames, "frame": s.frame, "pieces": s.pieces,
        "label": label });
    // the same name twice in one item: numbered
    let slots_json = |list: &[uki_items::Slot]| -> Vec<Value> {
        let plain: Vec<String> = list.iter().map(|s| pack.stack.part_names.get(&s.path).cloned().unwrap_or_else(|| s.path.rsplit('/').next().unwrap_or("").to_string())).collect();
        list.iter().zip(&plain).enumerate().map(|(i, (s, l))| {
            let same = plain.iter().filter(|x| *x == l).count();
            let label = if same > 1 { format!("{l} {}", plain[..=i].iter().filter(|x| *x == l).count()) } else { l.clone() };
            slot_json(s, label)
        }).collect()
    };
    let out = match v["op"].as_str().unwrap_or("") {
        "template" => {
            let t = uki_items::template(pack, tab_of(&v)?);
            json!({ "tab": public_item_tab(names, pack, &t.tab), "color_slots": t.color_slots,
                "kinds": t.kinds.iter().map(|k| json!({ "items": k.items, "source": k.source, "slots": slots_json(&k.slots) })).collect::<Vec<_>>() })
        }
        "zones" => {
            // a rule-only tab (Tan): every piece its items can switch on (readable names) and those this item does
            let ti = tab_of(&v)?;
            let o = v["option"].as_u64().ok_or("no \"option\"")? as u32;
            let on = uki_items::item_zones(pack, ti, o);
            Value::Array(uki_items::zone_paths(pack, ti).iter().map(|p| json!({ "path": p, "on": on.contains(p),
                "label": pack.stack.part_names.get(p).cloned().unwrap_or_else(|| p.trim_start_matches("chara/").to_string()) })).collect())
        }
        "item_slots" => {
            let o = v["option"].as_u64().ok_or("no \"option\"")? as u32;
            let ti = tab_of(&v)?;
            let list = uki_items::item_slots(pack, ti, o);
            Value::Array(list.iter().zip(slots_json(&list)).map(|(s, mut j)| {
                if let Some(f) = uki_items::resting_frame(pack, ti, o, &s.path) { j["rests"] = json!(f); }
                j
            }).collect())
        }
        "links" => {
            let t = v["tab"].as_str().ok_or("no \"tab\"")?;
            let (own, o) = (names.internal_owner(t).unwrap_or_else(|| t.to_string()), v["option"].as_u64().ok_or("no \"option\"")? as u32);
            let all = &pack.stack.links;
            let mut j = all.iter().find(|l| l.tab == own && (l.option == o || l.alternates.iter().any(|a| a.1 == o))).map_or(json!({}), |l| json!(l));
            j["tab"] = json!(t);
            j["known_tags"] = json!(all.iter().flat_map(|l| &l.tags).collect::<std::collections::BTreeSet<_>>());
            j["known_points"] = json!(pack.stack.points.keys().chain(all.iter().flat_map(|l| l.points.keys())).collect::<std::collections::BTreeSet<_>>());
            j
        }
        "effect_svg" => {
            let id = v["effect"].as_str().ok_or("no \"effect\"")?;
            let p = h.engine.effect_pieces(id, v["frame"].as_u64().unwrap_or(1) as u16).ok_or("no such effect")?;
            json!({ "svg": h.engine.pieces_svg(&p) })
        }
        "frame_svg" => {
            let o = v["option"].as_u64().ok_or("no \"option\"")? as u32;
            let slot = v["slot"].as_str().ok_or("no \"slot\"")?;
            // with "character": the colours it shows (the frame it shows); else the recorded ones
            let chr = v.get("character").map(|c| character(&h.engine, c));
            let ti = tab_of(&v)?;
            if let Some(part) = uki_items::shared_part(pack, ti, slot) {
                let pieces = shared_art(&h.engine, chr, ti, o, part, v["frame"].as_u64().unwrap_or(1) as u16)?;
                return Ok(json!({ "svg": h.engine.pieces_svg(&pieces) }).to_string());
            }
            let tree = chr.as_ref().map(|c| h.engine.build(c));
            let real = match (&chr, &tree) { (Some(c), Some(t)) => real_path(&h.engine, c, t, slot), _ => slot.to_string() };
            let pieces = uki_items::frame_pieces_shown(pack, ti, o, slot, if v["first"] == true { uki_items::FIRST_FRAME } else { v["frame"].as_u64().unwrap_or(1) as u16 }, tree.as_ref().and_then(|t| t.find(&real)))?;
            json!({ "svg": h.engine.pieces_svg(&pieces) })
        }
        "isolate" => {
            // one item apart from the rest (same render options; a "canvas" is required)
            let (ch, opt, _) = prepare(&h.engine, &v["character"].to_string(), &v["options"].to_string())?;
            let tab = v["tab"].as_str().ok_or("no \"tab\"")?;
            let tab = item_internal(names, tab).unwrap_or_else(|| tab.to_string());
            let (item, whole) = h.engine.render_isolated(&ch, &opt, &tab).ok_or("isolate needs a \"canvas\" option")?;
            json!({ "width": item.width, "height": item.height, "item": base64(&item.rgba), "whole": base64(&whole.rgba) })
        }
        "isolate_lists" => {
            // as "isolate", as draw lists for a graphics card (drawlist.rs format) plus the item's box in pixels
            let (ch, opt, _) = prepare(&h.engine, &v["character"].to_string(), &v["options"].to_string())?;
            let tab = v["tab"].as_str().ok_or("no \"tab\"")?;
            let tab = item_internal(names, tab).unwrap_or_else(|| tab.to_string());
            let (item, whole, bx) = h.engine.isolated_draw_lists(&ch, &opt, &tab);
            let list = |l: &uki_engine::DrawList| json!({ "width": l.width, "height": l.height, "origin": [l.origin.0, l.origin.1], "cmds": drawlist::cmds_json(&l.cmds) });
            json!({ "item": list(&item), "whole": list(&whole), "box": bx })
        }
        "pattern_areas" => {
            // what a pattern can go on: the colour areas that have something drawn
            let (ch, _, _) = prepare(&h.engine, &v["character"].to_string(), "{}")?;
            let (tabs, copies) = h.engine.pattern_areas(&ch);
            json!({ "tabs": tabs.iter().map(|(t, s)| json!([names.public_owner(t), s])).collect::<Vec<_>>(), "copies": copies })
        }
        "place" => {
            // node units -> canvas pixels for each path (null: not in the picture)
            let (ch, opt, _) = prepare(&h.engine, &v["character"].to_string(), &v["options"].to_string())?;
            let paths = v["paths"].as_array().cloned().unwrap_or_default();
            let tree = paths.iter().any(|p| p.as_str().is_some_and(|p| p.starts_with('~'))).then(|| h.engine.build(&ch));
            // ("effect:<k>": the character's k-th effect)
            let effect = |p: &str| p.strip_prefix("effect:").and_then(|k| h.engine.effect_path(&ch, k.parse().ok()?));
            let real = |p: &str| if let Some(e) = effect(p) { e } else { tree.as_ref().map_or_else(|| p.to_string(), |t| real_path(&h.engine, &ch, t, p)) };
            Value::Array(paths.iter().map(|p| p.as_str().and_then(|p| h.engine.node_matrix(&ch, &opt, &real(p))).map_or(Value::Null, |m| json!(m.0))).collect())
        }
        "frame_poses" => {
            // per part path: {frame: character showing it}
            let ch = character(&h.engine, &v["character"]);
            let strs = |k: &str| -> Vec<String> { v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| names.internal_owner(x).unwrap_or_else(|| x.to_string())).collect() };
            let paths: Vec<String> = v["paths"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let paths = real_paths(&h.engine, &ch, paths);
            // "frames": per path its frame count, when known (the search stops once all are found)
            let frames: Vec<Option<u16>> = (0..paths.len()).map(|k| v["frames"][k].as_u64().map(|n| n as u16)).collect();
            let tables = h.engine.frame_poses(&ch, &paths, &strs("inputs"), &strs("skip"), v["budget"].as_u64().unwrap_or(2500) as usize, &frames);
            Value::Array(tables.iter().zip(&paths).map(|(t, p)| shared_poses(&h.engine, &ch, p).unwrap_or_else(|| Value::Object(t.iter().map(|(f, c)| (f.to_string(), character_json(&h.engine, c))).collect()))).collect())
        }
        "pose_symbols" => {
            let ch = character(&h.engine, &v["character"]);
            let ti = tab_of(&v)?;
            let o = v["option"].as_u64().ok_or("no \"option\"")? as u32;
            let many = v["slots"].as_array().is_some();
            let slots: Vec<String> = match v["slots"].as_array() {
                Some(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                None => vec![v["slot"].as_str().ok_or("no \"slot\"")?.to_string()],
            };
            let strs = |k: &str| -> Vec<String> { v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| names.internal_owner(x).unwrap_or_else(|| x.to_string())).collect() };
            let found = h.engine.symbol_poses(&ch, &slots, &strs("inputs"), &strs("skip"), v["budget"].as_u64().unwrap_or(1500) as usize);
            let mut out = Vec::new();
            for (slot, table) in slots.iter().zip(found) {
                let mut seen = std::collections::HashSet::new();
                for c in table.into_values() {
                    let tree = h.engine.build(&c);
                    let key = uki_items::slot_key(pack, ti, o, slot, tree.find(slot));
                    let Some(f) = uki_engine::shown_frame(&tree, slot) else { continue };
                    if !seen.insert(key.clone()) {
                        continue;
                    }
                    let Ok(pieces) = uki_items::frame_pieces_shown(pack, ti, o, slot, f, tree.find(slot)) else { continue };
                    let mut e = json!({ "key": key, "frame": f, "character": character_json(&h.engine, &c), "svg": h.engine.pieces_svg(&pieces) });
                    if many {
                        e["slot"] = json!(slot);
                    }
                    out.push(e);
                }
            }
            Value::Array(out)
        }
        "covering" => {
            // worn items over the tab's item (or hiding parts of it): candidates default to the pack's layer items
            let ch = character(&h.engine, &v["character"]);
            let tab = v["tab"].as_str().ok_or("no \"tab\"")?;
            // (an accessory: one worn copy, `<family>:<n>`)
            let tab = item_internal(names, tab).unwrap_or_else(|| tab.to_string());
            let cands: Vec<String> = match v["candidates"].as_array() {
                Some(a) => a.iter().filter_map(|x| x.as_str()).filter_map(|x| names.internal_owner(x)).collect(),
                None => pack.layer_items.clone(),
            };
            Value::Array(h.engine.covering(&ch, &tab, &cands).iter().map(|t| json!(names.public(NameKind::Tab, t))).collect())
        }
        "shown" => {
            // the frame each slot shows on this character now (0 = not in the picture)
            let ch = character(&h.engine, &v["character"]);
            let tree = h.engine.build(&ch);
            let paths = v["paths"].as_array().cloned().unwrap_or_default();
            Value::Array(paths.iter().map(|p| json!(p.as_str().and_then(|p| {
                let f = uki_engine::shown_frame(&tree, &real_path(&h.engine, &ch, &tree, p))?;
                Some(shared_at(pack, &ch, &tree, p).unwrap_or(f))
            }).unwrap_or(0))).collect())
        }
        "pack" => {
            let mut a = uki_items::AddOn::from_bundle(&v)?;
            let have = a.header.needs.clone();
            let id_of = |n: &str| n.split(">=").next().unwrap_or("").trim().to_string();
            a.header.needs = a.referenced()?.into_iter().map(|r| have.iter().find(|n| id_of(n) == r).cloned().unwrap_or(r)).collect();
            // the base pack's own outlines go in as references. Which shapes are the base's is known before any add-on
            // is on, and to `restack`
            let base = h.restack.as_ref().map(|r| r.0.shapes()).or_else(|| pack.stack.loaded.is_empty().then_some(pack.shapes.len()));
            if let Some(n) = base {
                a.take_refs(pack, n);
            }
            json!({ "packed": base64(&a.to_bytes()), "needs": a.header.needs })
        }
        "unpack" => {
            let b = v["packed"].as_str().ok_or("no \"packed\"")?;
            let bytes = decode_base64(b).ok_or("packed: bad base64")?;
            let mut a = uki_items::AddOn::from_bytes(&bytes)?;
            let errors = a.fill_refs(pack);
            let files: serde_json::Map<String, Value> = a.files.iter().map(|(k, d)| {
                let text = k.ends_with(".svg") || k.ends_with(".json") || k.ends_with(".txt");
                (k.clone(), Value::String(match (text, std::str::from_utf8(d)) {
                    (true, Ok(t)) => t.to_string(),
                    _ => format!("data:{};base64,{}", if k.ends_with(".png") { "image/png" } else { "application/octet-stream" }, base64(d)),
                }))
            }).collect();
            json!({ "pack": a.header, "files": files, "errors": errors })
        }
        x => return Err(format!("unknown op {x:?}")),
    };
    Ok(out.to_string())
}

/// The frame of a part another tab draws (`Stack::shared_parts`) that this character shows; None: not such a part.
fn shared_at(pack: &uki_format::Pack, ch: &Character, tree: &uki_format::RigNode, path: &str) -> Option<u16> {
    let part = pack.stack.shared_parts.iter().find(|p| p.path == path)?;
    if let Some(f) = tree.find(path).map(|n| n.props.frame).filter(|f| *f > 0) {
        return Some(f);
    }
    Some(uki_items::shared_frame(pack, part, ch.options.get(&part.by).copied()))
}

/// The character with whatever picks the part's drawing itself taken off (an item in the hand brings its own hand
/// shape), so the part shows the option chosen.
fn shared_free(engine: &Engine, ch: &Character, part: &uki_format::SharedPart) -> Character {
    let pack = engine.pack();
    let free = |c: &Character| [0u32, 1].iter().all(|o| {
        let mut c = c.clone();
        c.options.insert(part.by.clone(), *o);
        shared_at(pack, &c, &engine.build(&c), &part.path) == Some(*o as u16 + 1)
    });
    if free(ch) {
        return ch.clone();
    }
    pack.tabs.iter().filter(|t| t.name != part.tab && t.name != part.by && ch.worn.get(&t.name).copied().unwrap_or(false)).find_map(|t| {
        let mut c = ch.clone();
        c.worn.insert(t.name.clone(), false);
        free(&c).then_some(c)
    }).unwrap_or_else(|| ch.clone())
}

/// Per frame of such a part, the character showing it: that option of the other tab.
fn shared_poses(engine: &Engine, ch: &Character, path: &str) -> Option<Value> {
    let part = engine.pack().stack.shared_parts.iter().find(|p| p.path == path)?;
    let by = engine.pack().tabs.iter().find(|t| t.name == part.by)?;
    let ch = &shared_free(engine, ch, part);
    Some(Value::Object((0..by.options.len() as u32).map(|o| {
        let mut c = ch.clone();
        c.options.insert(part.by.clone(), o);
        ((o + 1).to_string(), character_json(engine, &c))
    }).collect()))
}

/// The art of such a part while the item is worn, at one frame, in the character's colours.
fn shared_art(engine: &Engine, ch: Option<Character>, ti: usize, option: u32, part: &uki_format::SharedPart, frame: u16) -> Result<Vec<(String, u32, uki_format::Affine, Option<uki_format::Tint>)>, String> {
    let mut ch = ch.unwrap_or_else(|| engine.default_character());
    ch.options.insert(part.tab.clone(), option);
    ch.worn.insert(part.tab.clone(), true);
    ch.options.insert(part.by.clone(), frame.max(1) as u32 - 1);
    let mut tree = engine.build(&ch);
    if shared_at(engine.pack(), &ch, &tree, &part.path) != Some(frame.max(1)) {
        ch = shared_free(engine, &ch, part);
        tree = engine.build(&ch);
    }
    let n = tree.find(&part.path).ok_or_else(|| format!("{}: not in the picture", part.path))?;
    Ok(uki_items::shared_pieces(engine.pack(), ti, option, part, frame, n))
}

/// Asset requests "pose_search" (as "frame_poses", plus "slice") and "pose_step" ({"token", "slice"}): the search in
/// slices of about `slice` builds, so other requests get answered between them. Both answer {"token", "done"} and,
/// once done, "tables" as "frame_poses" does. A token the engine no longer has (it was rebuilt) is an error: start
/// again.
fn pose_search(h: &mut Handle, v: &Value) -> Result<String, String> {
    let slice = v["slice"].as_u64().unwrap_or(40) as usize;
    let token = if v["op"] == "pose_search" {
        let names = h.engine.names();
        let ch = character(&h.engine, &v["character"]);
        let strs = |k: &str| -> Vec<String> { v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(|x| names.internal_owner(x).unwrap_or_else(|| x.to_string())).collect() };
        let paths: Vec<String> = v["paths"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        let paths = real_paths(&h.engine, &ch, paths);
        // a part another tab draws: its frames are that tab's options, nothing to search
        if let Some(t) = paths.iter().map(|p| shared_poses(&h.engine, &ch, p)).collect::<Option<Vec<Value>>>().filter(|t| !t.is_empty()) {
            return Ok(json!({ "token": 0, "done": true, "tables": t }).to_string());
        }
        let frames: Vec<Option<u16>> = (0..paths.len()).map(|k| v["frames"][k].as_u64().map(|n| n as u16)).collect();
        let s = h.engine.frame_search(&ch, &paths, &strs("inputs"), &strs("skip"), v["budget"].as_u64().unwrap_or(2500) as usize, &frames);
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let t = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        h.searches.push((t, s));
        // a few at most: the oldest goes
        if h.searches.len() > 4 {
            h.searches.remove(0);
        }
        t
    } else {
        v["token"].as_u64().ok_or("no \"token\"")?
    };
    let i = h.searches.iter().position(|(t, _)| *t == token).ok_or("gone")?;
    let done = h.searches[i].1.step(&h.engine, slice);
    if !done {
        return Ok(json!({ "token": token, "done": false }).to_string());
    }
    let (_, s) = h.searches.remove(i);
    let tables: Vec<Value> = s.out.iter().map(|t| Value::Object(t.iter().map(|(f, c)| (f.to_string(), character_json(&h.engine, c))).collect())).collect();
    Ok(json!({ "token": token, "done": true, "tables": tables }).to_string())
}

/// Asset request "part_check": can this part be edited safely: its frame exported and read back unchanged must draw
/// the same picture. Tried in the engine's own pack and taken back (no copy of the pack).
fn part_check(h: &mut Handle, v: &Value) -> Result<String, String> {
    let names = h.engine.names();
    let t = v["tab"].as_str().ok_or("no \"tab\"")?;
    let own = names.internal_owner(t).unwrap_or_else(|| t.to_string());
    let ti = h.engine.pack().tabs.iter().position(|x| x.name == own).or_else(|| uki_items::family::family_tab(h.engine.pack(), t)).ok_or_else(|| format!("no tab {t}"))?;
    let ch = character(&h.engine, &v["character"]);
    let o = v["option"].as_u64().ok_or("no \"option\"")? as u32;
    let slot = v["slot"].as_str().ok_or("no \"slot\"")?;
    let tree = h.engine.build(&ch);
    // where the art is saved: the slot, or `slot@sprite` for a pose's own symbol of the part (socks, shoes)
    let real = real_path(&h.engine, &ch, &tree, slot);
    let key = uki_items::slot_key(h.engine.pack(), ti, o, slot, tree.find(&real));
    let f = shared_at(h.engine.pack(), &ch, &tree, slot).or_else(|| uki_engine::shown_frame(&tree, &real)).unwrap_or(v["frame"].as_u64().unwrap_or(1) as u16);
    let pieces = match uki_items::shared_part(h.engine.pack(), ti, slot) {
        // (the tab's first item: drawn by other means, only a new item can hold this part)
        Some(_) if h.engine.pack().tabs[ti].default == o => return Ok(json!({ "ok": true, "off": 0, "why": "", "key": slot }).to_string()),
        Some(part) => shared_art(&h.engine, Some(ch.clone()), ti, o, part, f)?,
        // a part of its source the item left empty: nothing to write back, it can be drawn
        None if !uki_items::draws_slot(h.engine.pack(), ti, o, slot) => return Ok(json!({ "ok": true, "off": 0, "why": "", "key": key }).to_string()),
        None => uki_items::frame_pieces_shown(h.engine.pack(), ti, o, slot, f, tree.find(&real))?,
    };
    // through SVG, as the editor saves
    let svg = h.engine.pieces_svg(&pieces);
    let opt = RenderOptions { scale: 0.5, padding: 0, threads: threads(), focus: None, canvas: Some(uki_engine::CanvasSpec { width: 300, height: 240, x: 150.0, y: 220.0 }) };
    uki_engine::with_supersample(1, || {
        let a = h.engine.render(&ch, &opt);
        let keep = h.restack.take();
        let searches = std::mem::take(&mut h.searches);
        let (mut pack, shapes) = take_engine(h).into_parts();
        let n = pack.shapes.len();
        let undo = uki_items::Undo::of(&pack, &[ti]);
        let tried = uki_items::import_slot_art(&mut pack, "check.svg", svg.as_bytes()).and_then(|back| {
            let mut art = uki_items::SlotArtMap::new();
            art.insert(key.clone(), std::iter::once((f, back)).collect());
            uki_items::put_slots_item(&mut pack, ti, o, &art, false, Some(o)).map(|_| ())
        });
        let e2 = Engine::with_shapes_kept(pack, shapes, n);
        let b = tried.as_ref().ok().map(|_| e2.render(&ch, &opt));
        let (mut pack, shapes) = e2.into_parts();
        undo.restore(&mut pack);
        *h = Handle::new(Engine::with_shapes_kept(pack, shapes, n));
        h.restack = keep;
        h.searches = searches;
        tried?;
        let b = b.ok_or("no picture")?;
        let off = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
        Ok(json!({ "ok": off <= 40, "off": off, "why": if off <= 40 { "" } else { "changes" }, "key": key }).to_string())
    })
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => continue,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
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

/// The picture as drawing commands for a game's own graphics card (UTF-8 JSON, see `drawlist::draw_list_json`).
/// Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_draw_list(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    let e = &(*engine).engine;
    text_result(prepare(e, text(json, json_len), text(options, options_len)).map(|(ch, opt, _)| drawlist::draw_list_json(e, &ch, &opt)), out_len)
}

/// The picture's layers as draw lists (UTF-8 JSON, see `layer_draw_lists_json`). Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_layer_draw_lists(engine: *const Handle, json: *const u8, json_len: usize, options: *const u8, options_len: usize, out_len: *mut usize) -> *mut u8 {
    text_result(layer_draw_lists_json(&(*engine).engine, text(json, json_len), text(options, options_len)), out_len)
}

/// One pack path as triangles (UTF-8 JSON, see `drawlist::path_mesh_json`): its fill when `stroke_width` <= 0, else
/// its stroke. Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_path_mesh(engine: *const Handle, shape: u32, path: u32, stroke_width: f32, round: bool, tolerance: f32, out_len: *mut usize) -> *mut u8 {
    text_result(drawlist::path_mesh_json(&(*engine).engine, shape, path, stroke_width, round, tolerance, (0, 0)), out_len)
}

/// As `uki_path_mesh` for an outline under a slanted transform: the path is stretched first by `stretch`, `angle`
/// (`Affine::stretch_steps`), so the line keeps one width. For the WebGL renderer.
#[no_mangle]
pub unsafe extern "C" fn uki_stroke_mesh(engine: *const Handle, shape: u32, path: u32, width: f32, round: bool, tolerance: f32, stretch: i32, angle: i32, out_len: *mut usize) -> *mut u8 {
    text_result(drawlist::path_mesh_json(&(*engine).engine, shape, path, width, round, tolerance, (stretch, angle)), out_len)
}

/// A pack bitmap an image paint names: width, height (u32 LE) and straight RGBA8. Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn uki_bitmap(engine: *const Handle, shape: u32, image: u32, out_len: *mut usize) -> *mut u8 {
    match drawlist::bitmap(&(*engine).engine, shape, image) {
        Ok(b) => give(b, out_len),
        Err(e) => {
            set_error(e);
            *out_len = 0;
            std::ptr::null_mut()
        }
    }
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
