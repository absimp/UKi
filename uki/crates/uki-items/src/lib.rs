//! Custom items: a loose folder that adds items on top of a pack (`docs/ITEM_FORMAT.md`, "Custom items").
//!
//! The folder holds `items.json` and the items' SVG art:
//!
//! ```json
//! { "id": "my-items", "items": [
//!   { "id": "star-hat", "tab": "Hat", "label": "Star hat", "part": "chara/head/Hat", "art": "star_hat.svg",
//!     "origin": [50, 90], "place": { "x": 0, "y": -40, "scale": 1 } }
//! ] }
//! ```
//!
//! Each item becomes a new option of an existing tab (`tab`): choosing it replaces the part `part` with the item's art.
//! The SVG's `origin` (in SVG units) lands on the part's own origin, moved by `place`; the part keeps the place the
//! pack's rules give it (a hat follows the head as the source's hats do). Every drawn SVG element is one
//! piece; its id (or the nearest named group's) says what it is, by the pack's own conventions (`conventions.json`):
//! `color<slot>_<n>` takes that colour slot of the item, `sen...` is a line, anything else keeps its art colour. The art
//! colour of a slot's pieces is the item's default colour for that slot.
use std::path::Path;

pub mod family;
mod refs;
pub use refs::Taken;
mod stack;
pub use stack::*;
mod template;
pub use template::*;
mod shared;
pub use shared::{shared_frame, shared_part, shared_pieces};

use serde::Deserialize;
use uki_format::art::{Affine, Art, Group, Node, Paint, Path as ArtPath, Rgba, Stroke};
use uki_format::{ColorBinding, NodeKind, Op, Pack, Props, RigNode};

#[derive(Deserialize)]
struct Folder {
    #[serde(default)]
    id: String,
    items: Vec<ItemDef>,
}

#[derive(Clone, Deserialize)]
pub(crate) struct ItemDef {
    #[serde(default)]
    id: String,
    /// the tab it goes in (an override takes its target's)
    #[serde(default)]
    tab: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    part: String,
    #[serde(default)]
    art: String,
    #[serde(default)]
    origin: [f32; 2],
    #[serde(default)]
    place: Place,
    /// the shade table (index into the pack's shades) for `kage` pieces; default: the one the tab's own options use
    #[serde(default)]
    shade: Option<u8>,
    /// an item made from the tab's template (`template.rs`): the item it starts from (`kk:Skirt/5`); none = from
    /// scratch, shaped like the tab's most common kind
    #[serde(default)]
    pub(crate) based_on: Option<String>,
    /// with `based_on`: take only its shape (kind), every frame the new art (frames not drawn take the nearest drawn)
    #[serde(default)]
    pub(crate) scratch: bool,
    /// per slot path, per frame number (1-based): the art file. Non-empty = a template item (`part` and `art` unused)
    #[serde(default)]
    pub(crate) slots: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// a rule-only item (Tan): the rig pieces it switches on (see `zone_paths`); with `based_on` (the rest is copied)
    #[serde(default)]
    pub(crate) zones: Option<Vec<String>>,
    /// the same item for the other side (a left shoe made from a right one): another item's id in this pack. Only
    /// reported (`Report::pairs`), so editors can put the pair on both sides (KKL's left / right links)
    #[serde(default)]
    pub(crate) pair: Option<String>,
    /// names of the item's colours, in order (["Cloth", "Trim", "Lining", "Laces"]): shown by editors, and pieces named
    /// after one take it (`laces-front`; `laces-shade` its shade)
    #[serde(default)]
    pub(crate) color_names: Vec<String>,
    /// what it is, in words other items can ask for (`Stack::links`); left out: those of the item it is based on
    #[serde(default)]
    pub(crate) tags: Option<Vec<String>>,
    /// drawn only while other worn items have all these tags
    #[serde(default)]
    pub(crate) needs: Vec<String>,
    /// what changes while another worn item has a tag
    #[serde(default)]
    pub(crate) when: Vec<WhenDef>,
    #[serde(default)]
    pub(crate) borrows: Vec<uki_format::Borrow>,
    /// places it offers to accessories
    #[serde(default)]
    pub(crate) points: std::collections::BTreeMap<String, uki_format::AttachPlace>,
    /// (accessories) the place it sits on
    #[serde(default)]
    pub(crate) attach: String,
}

/// `when` of an item: hide parts, and / or show other art (as `slots`).
#[derive(Clone, Deserialize)]
pub(crate) struct WhenDef {
    pub(crate) tag: String,
    #[serde(default)]
    pub(crate) hide: Vec<String>,
    #[serde(default)]
    pub(crate) slots: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}

#[derive(Clone, Deserialize)]
struct Place {
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default = "one")]
    scale: f32,
}

impl Default for Place {
    fn default() -> Self {
        Place { x: 0.0, y: 0.0, scale: 1.0 }
    }
}

fn one() -> f32 {
    1.0
}

/// One item added to the pack: the tab it went into and its option number there.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub id: String,
    pub label: String,
    pub tab: String,
    pub option: u32,
    /// pieces made from the SVG, and how many of them take a colour slot
    pub pieces: usize,
    pub colored: usize,
}

/// Add every item of the loose folder `dir` to `pack`. Build the engine from the pack afterwards.
pub fn add_folder(pack: &mut Pack, dir: &Path) -> Result<Vec<Added>, String> {
    let text = std::fs::read_to_string(dir.join("items.json")).map_err(|e| format!("{}: {e}", dir.join("items.json").display()))?;
    add_with(pack, &text, |name| std::fs::read(dir.join(name)).map_err(|e| e.to_string()))
}

/// The same from memory (games without files, the web): `{"items": <items.json>, "files": {"<name>": "<svg text>"}}`.
pub fn add_bundle(pack: &mut Pack, bundle: &str) -> Result<Vec<Added>, String> {
    let v: serde_json::Value = serde_json::from_str(bundle).map_err(|e| format!("items bundle: {e}"))?;
    let items = v.get("items").ok_or("items bundle: no \"items\"")?.to_string();
    let files = v.get("files").and_then(|f| f.as_object()).cloned().unwrap_or_default();
    // SVG as text; a PNG as a data URL (`data:image/png;base64,...`)
    add_with(pack, &items, |name| {
        let t = files.get(name).and_then(|t| t.as_str()).ok_or_else(|| "not in the bundle's files".to_string())?;
        match t.strip_prefix("data:").and_then(|r| r.split_once(";base64,")) {
            Some((_, b64)) => base64(b64).ok_or_else(|| "bad base64".to_string()),
            None => Ok(t.as_bytes().to_vec()),
        }
    })
}

fn add_with(pack: &mut Pack, items_json: &str, read: impl Fn(&str) -> Result<Vec<u8>, String>) -> Result<Vec<Added>, String> {
    let folder: Folder = serde_json::from_str(items_json).map_err(|e| format!("items.json: {e}"))?;
    let mut out = Vec::new();
    for item in &folder.items {
        let svg = read(&item.art).map_err(|e| format!("{}: {}: {e}", item.id, item.art))?;
        let a = add_item(pack, item, &svg).map_err(|e| format!("{}{}{}: {e}", folder.id, if folder.id.is_empty() { "" } else { "/" }, item.id))?;
        if let Some(ti) = tab_index(pack, &item.tab) {
            put_links(pack, item, ti, a.option, false, &|n| read(n)).map_err(|e| format!("{}: {e}", item.id))?;
        }
        out.push(a);
    }
    Ok(out)
}

/// The index of a tab by the pack's own name or the readable one games use (`Pack::names`).
pub(crate) fn tab_index(pack: &Pack, tab: &str) -> Option<usize> {
    let own = pack.names.tabs.iter().find(|(_, r)| *r == tab).map(|(k, _)| k.as_str()).unwrap_or(tab);
    pack.tabs.iter().position(|t| t.name == own)
}

fn add_item(pack: &mut Pack, item: &ItemDef, data: &[u8]) -> Result<Added, String> {
    let ti = tab_index(pack, &item.tab).ok_or_else(|| format!("no tab {}", item.tab))?;
    put_item(pack, item, data, ti, None)
}

/// Build the item's option in tab `ti`: a new option at the end, or in place of option `replace` (an override).
pub(crate) fn put_item(pack: &mut Pack, item: &ItemDef, data: &[u8], ti: usize, replace: Option<u32>) -> Result<Added, String> {
    let part_id = item.part.rsplit('/').next().unwrap_or(&item.part).to_string();
    if pack.base.find(&item.part).is_none() {
        return Err(format!("no part {}", item.part));
    }
    // the pieces, in draw order: every drawn SVG element, or one bitmap
    let mut pieces = Vec::new();
    if item.art.to_ascii_lowercase().ends_with(".png") {
        pieces.push(png_piece(data, &item.id).map_err(|e| format!("{}: {e}", item.art))?);
    } else {
        let data = &unshared_ids(data);
        let tree = usvg::Tree::from_data(data, &usvg::Options::default()).map_err(|e| format!("{}: {e}", item.art))?;
        let names = RoleNames::new(&pack.piece_roles, data, &item.color_names);
        collect(tree.root(), None, None, &names, &mut pieces);
    }
    if pieces.is_empty() {
        return Err(format!("{}: nothing drawn", item.art));
    }
    let roles = pack.piece_roles.clone();
    // shade pieces: the item's table, else the one the tab's options use most
    let shade = item.shade.or_else(|| {
        let mut count = std::collections::BTreeMap::new();
        for b in pack.tabs[ti].bindings.iter().flatten() {
            if let Some(s) = b.shade {
                *count.entry(s).or_insert(0) += 1;
            }
        }
        count.into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s)
    });
    let mut children = Vec::new();
    let mut bindings = Vec::new();
    let mut defaults: Vec<Option<Rgba>> = vec![None; 3];
    let mut used = std::collections::HashSet::new();
    for (n, p) in pieces.iter().enumerate() {
        let shape = pack.shapes.len() as u32;
        pack.shapes.push(p.art.clone());
        // a unique id among the item's pieces, keeping the role prefix
        let base = if p.name.is_empty() { format!("piece{n}") } else { p.name.clone() };
        let mut id = base.clone();
        let mut k = 1;
        while !used.insert(id.clone()) {
            id = format!("{base}_{k}");
            k += 1;
        }
        let slot = roles.item_slot(&id);
        match slot {
            Some((s, false)) => {
                bindings.push(ColorBinding { path: format!("{}/art/{id}", item.part), slot: s as u8, slot_expr: None, shade: None, source: None, shifted: false });
                if defaults.get(s as usize).copied().flatten().is_none() {
                    uki_format::set_color(&mut defaults, s as usize, p.color);
                }
            }
            // a shade piece without a table keeps its art colour
            Some((s, true)) if shade.is_some() => {
                bindings.push(ColorBinding { path: format!("{}/art/{id}", item.part), slot: s as u8, slot_expr: None, shade, source: None, shifted: false });
            }
            _ => {}
        }
        children.push(RigNode { id, kind: NodeKind::Shape(shape), depth: n as i32 + 1, props: Props::default(), children: Vec::new(), sprite: None });
    }
    let [ox, oy] = item.origin;
    let pl = &item.place;
    let transform = Affine::translate(-ox, -oy).then(&Affine::scale(pl.scale, pl.scale)).then(&Affine::translate(pl.x, pl.y));
    // the part keeps its own place (rules move it, as they move the source's items); the item's offset sits inside
    let old = pack.base.find(&item.part).expect("checked above");
    let (depth, props) = (old.depth, Props { tint: None, visible: true, frame: 0, ..old.props.clone() });
    let art = RigNode { id: "art".into(), kind: NodeKind::Group, depth: 1, props: Props { transform, ..Props::default() }, children, sprite: None };
    let node = RigNode { id: part_id, kind: NodeKind::Group, depth, props, children: vec![art], sprite: None };
    let colored = bindings.len();
    let tab = &mut pack.tabs[ti];
    let option = replace.unwrap_or(tab.options.len() as u32);
    // every per-option list of the tab grows by one (or has entry `option` replaced), so the option lines up in all of them
    let n = option as usize;
    grow(&mut tab.options, n, vec![Op::Replace { path: item.part.clone(), node }]);
    grow(&mut tab.bindings, n, bindings);
    grow(&mut tab.toggles, n, Vec::new());
    let slots = defaults.iter().rposition(|c| c.is_some()).map_or(0, |i| i + 1);
    grow(&mut tab.default_colors, n, defaults.iter().take(slots).map(|c| c.unwrap_or(Rgba(255, 255, 255, 255))).collect());
    grow(&mut tab.hide, n, Vec::new());
    if !tab.slot_offset.is_empty() {
        grow(&mut tab.slot_offset, n, 0);
    }
    if !tab.slot_count.is_empty() {
        grow(&mut tab.slot_count, n, slots as u8);
    }
    for s in &mut tab.settings {
        for v in &mut s.values {
            grow(&mut v.options, n, Vec::new());
            grow(&mut v.bindings, n, Vec::new());
        }
    }
    Ok(Added { id: item.id.clone(), label: if item.label.is_empty() { item.id.clone() } else { item.label.clone() }, tab: tab.name.clone(), option, pieces: pieces.len(), colored })
}

/// Pad a per-option list to `n` entries (default values), then put `v` at `n` (replacing what was there).
fn grow<T: Default>(list: &mut Vec<T>, n: usize, v: T) {
    if n < list.len() {
        list[n] = v;
        return;
    }
    while list.len() < n {
        list.push(T::default());
    }
    list.truncate(n);
    list.push(v);
}

/// An SVG (or PNG) as named pieces added to `pack.shapes`, in draw order: (piece name, shape index). Names are
/// made unique; an unnamed piece is `piece<n>`.
pub fn import_art(pack: &mut Pack, file: &str, data: &[u8], colors: &[String]) -> Result<Vec<(String, u32)>, String> {
    Ok(import_colored(pack, file, data, colors)?.into_iter().map(|(n, s, _)| (n, s)).collect())
}

/// `import_art` with each piece's own fill colour.
pub(crate) fn import_colored(pack: &mut Pack, file: &str, data: &[u8], colors: &[String]) -> Result<Vec<(String, u32, Option<Rgba>)>, String> {
    let mut pieces = Vec::new();
    if file.to_ascii_lowercase().ends_with(".png") {
        pieces.push(png_piece(data, file)?);
    } else {
        let data = &unshared_ids(data);
        let tree = usvg::Tree::from_data(data, &usvg::Options::default()).map_err(|e| format!("{file}: {e}"))?;
        let names = RoleNames::new(&pack.piece_roles, data, colors);
        collect(tree.root(), None, None, &names, &mut pieces);
    }
    let mut used = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (n, p) in pieces.into_iter().enumerate() {
        let base = if p.name.is_empty() { format!("piece{n}") } else { p.name.clone() };
        let mut id = base.clone();
        let mut k = 1;
        while !used.insert(id.clone()) {
            id = format!("{base}_{k}");
            k += 1;
        }
        out.push((id, pack.shapes.len() as u32, p.color));
        pack.shapes.push(p.art);
    }
    Ok(out)
}

/// The mapping usvg applies from an SVG's `viewBox` to its width and height (default `preserveAspectRatio`:
/// uniform scale, centred). Its inverse puts art back in the SVG's own user units.
pub(crate) fn viewbox_map(svg: &[u8]) -> Affine {
    let text = String::from_utf8_lossy(svg);
    let Some(start) = text.find("<svg") else { return Affine::IDENTITY };
    let tag = &text[start..text[start..].find('>').map_or(text.len(), |e| start + e)];
    let attr = |name: &str| -> Option<String> {
        let i = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(tag[i..i + tag[i..].find('"')?].to_string())
    };
    let Some(vb) = attr("viewBox") else { return Affine::IDENTITY };
    let v: Vec<f32> = vb.split(|c: char| c == ' ' || c == ',').filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
    if v.len() != 4 || v[2] <= 0.0 || v[3] <= 0.0 {
        return Affine::IDENTITY;
    }
    let len = |n: &str, d: f32| attr(n).and_then(|x| x.trim_end_matches("px").parse::<f32>().ok()).unwrap_or(d);
    let (w, h) = (len("width", v[2]), len("height", v[3]));
    let s = (w / v[2]).min(h / v[3]);
    let (tx, ty) = ((w - v[2] * s) / 2.0 - v[0] * s, (h - v[3] * s) / 2.0 - v[1] * s);
    Affine::scale(s, s).then(&Affine::translate(tx, ty))
}

/// Art for one frame of a template slot: named pieces with their placement in the slot's own units (the SVG's user
/// units: what `Engine::pieces_svg` writes). A PNG sits with its top left at 0, 0.
pub fn import_slot_art(pack: &mut Pack, file: &str, data: &[u8]) -> Result<Vec<(String, u32, Affine)>, String> {
    import_item_art(pack, file, data, &[])
}

/// `import_slot_art` for an item whose colours have names (`named_role`).
pub fn import_item_art(pack: &mut Pack, file: &str, data: &[u8], colors: &[String]) -> Result<Vec<(String, u32, Affine)>, String> {
    let back = if file.to_ascii_lowercase().ends_with(".png") { Affine::IDENTITY } else { viewbox_map(data).inverse() };
    Ok(import_art(pack, file, data, colors)?.into_iter().map(|(n, s)| (n, s, back)).collect())
}

/// A pattern tile straight from a file (SVG or PNG), for games: no add-on pack, no editor. `width` / `height` = the
/// repeat cell in the tile's own units; 0 = the file's own size (SVG width/height or viewBox, PNG pixels). Pieces
/// named `fill1` / `fill2` / `fill3` take the item's colours (see [`english_role`]); anything else keeps its own. Replaces a
/// pattern with the same id. Returns (width, height) used.
pub fn add_pattern(pack: &mut Pack, id: &str, label: &str, file: &str, data: &[u8], width: f32, height: f32) -> Result<(f32, f32), String> {
    if id.is_empty() {
        return Err("a pattern needs an id".into());
    }
    let (w, h) = if width > 0.0 && height > 0.0 { (width, height) } else { tile_size(file, data)? };
    if w <= 0.0 || h <= 0.0 {
        return Err(format!("{file}: cannot tell the tile size: give width and height"));
    }
    let pieces = import_slot_art(pack, file, data)?;
    if pieces.is_empty() {
        return Err(format!("{file}: nothing drawn in the tile"));
    }
    pack.stack.patterns.retain(|x| x.id != id);
    let label = if label.is_empty() { id.to_string() } else { label.to_string() };
    pack.stack.patterns.push(uki_format::PatternDef { id: id.to_string(), label, width: w, height: h, pieces });
    Ok((w, h))
}

/// An effect from its frames' files (SVG or PNG; "" = nothing shown in that frame): each frame's middle (the middle of
/// the SVG's viewBox or of the picture) sits on the effect's place. Pieces named `fill1`, `shade1`... take the effect's
/// colours. Replaces an effect with the same id.
pub(crate) fn add_effect(pack: &mut Pack, mut def: uki_format::EffectDef, frames: &[String], read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(), String> {
    if frames.is_empty() {
        return Err("an effect needs at least one frame".into());
    }
    if !def.place.is_empty() && !pack.stack.effect_places.iter().any(|p| p.name == def.place) {
        let all: Vec<&str> = pack.stack.effect_places.iter().map(|p| p.name.as_str()).collect();
        return Err(format!("no place {} (places: {})", def.place, all.join(", ")));
    }
    let mut done: std::collections::HashMap<&str, Vec<(String, u32, Affine)>> = Default::default();
    for (i, file) in frames.iter().enumerate() {
        if !file.is_empty() && !done.contains_key(file.as_str()) {
            let data = read(file)?;
            let png = file.to_ascii_lowercase().ends_with(".png");
            let (w, h) = tile_size(file, &data)?;
            let (x, y) = if png { (0.0, 0.0) } else { view_corner(&data) };
            let back = if png { Affine::IDENTITY } else { viewbox_map(&data).inverse() }.then(&Affine::translate(-x - w / 2.0, -y - h / 2.0));
            let pieces = import_colored(pack, file, &data, &def.color_names)?;
            for (n, _, c) in &pieces {
                if let (Some((s, false)), Some(c)) = (pack.piece_roles.item_slot(n), c) {
                    if def.colors.get(s as usize).copied().flatten().is_none() {
                        uki_format::set_color(&mut def.colors, s as usize, Some(*c));
                    }
                }
            }
            done.insert(file, pieces.into_iter().map(|(n, s, _)| (n, s, back)).collect());
        }
        def.art.push((i as u16 + 1, done.get(file.as_str()).cloned().unwrap_or_default()));
    }
    def.frames = frames.len() as u16;
    def.frame = def.frame.min(def.frames);
    match pack.stack.effects.iter().position(|e| e.id == def.id) {
        Some(i) => pack.stack.effects[i] = def,
        None => pack.stack.effects.push(def),
    }
    Ok(())
}

/// The top left corner of an SVG's viewBox.
fn view_corner(svg: &[u8]) -> (f32, f32) {
    let text = String::from_utf8_lossy(svg);
    let tag = text.find("<svg").map_or("", |s| &text[s..text[s..].find('>').map_or(text.len(), |e| s + e)]);
    let vb = tag.split_once(" viewBox=\"").and_then(|(_, r)| r.split_once('"')).map_or("", |x| x.0);
    let v: Vec<f32> = vb.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|x| x.parse().ok()).collect();
    if v.len() == 4 { (v[0], v[1]) } else { (0.0, 0.0) }
}

/// A tile file's own size: PNG pixels, or the SVG's user units (viewBox size, else width / height).
fn tile_size(file: &str, data: &[u8]) -> Result<(f32, f32), String> {
    if file.to_ascii_lowercase().ends_with(".png") {
        if data.len() < 24 || &data[1..4] != b"PNG" {
            return Err(format!("{file}: not a PNG"));
        }
        let be = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as f32;
        return Ok((be(16), be(20)));
    }
    let text = String::from_utf8_lossy(data);
    let start = text.find("<svg").ok_or_else(|| format!("{file}: not an SVG"))?;
    let tag = &text[start..text[start..].find('>').map_or(text.len(), |e| start + e)];
    let attr = |name: &str| -> Option<String> {
        let i = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(tag[i..i + tag[i..].find('"')?].to_string())
    };
    if let Some(vb) = attr("viewBox") {
        let v: Vec<f32> = vb.split(|c: char| c == ' ' || c == ',').filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
        if v.len() == 4 {
            return Ok((v[2], v[3]));
        }
    }
    let len = |n: &str| attr(n).and_then(|x| x.trim_end_matches("px").parse::<f32>().ok()).unwrap_or(0.0);
    Ok((len("width"), len("height")))
}

struct Piece {
    name: String,
    art: Art,
    /// the piece's own fill colour (a slot's default)
    color: Option<Rgba>,
}

/// A filled path in the group (the outline beside it is then the piece's line).
fn has_fill(g: &usvg::Group) -> bool {
    g.children().iter().any(|n| match n {
        usvg::Node::Path(p) => p.fill().is_some(),
        usvg::Node::Group(c) => has_fill(c),
        _ => false,
    })
}

/// The pack's role name of a colour slot: `color0_<tail>`, `kage0_<tail>`; a slot past the game's three is marked
/// (`color3u_<tail>`: see `PieceRoles::slot`).
fn slot_name(slot: u8, shade: bool, tail: &str) -> String {
    format!("{}{slot}{}_{}", if shade { "kage" } else { "color" }, if slot >= 3 { "u" } else { "" }, if tail.is_empty() { "1" } else { tail })
}

/// The role of a piece named after one of the item's colours (`color_names`): `laces`, `laces-front` = that colour,
/// `laces-shade`, `laces-shade-2` = its shade. Case, and space or `-` or `_` between words, do not matter.
pub fn named_role(name: &str, colors: &[String]) -> Option<String> {
    let plain = |s: &str| s.trim().to_lowercase().replace([' ', '_', '.'], "-");
    let n = plain(name);
    // the longest name first: "lace trim" before "lace"
    let mut list: Vec<(usize, String)> = colors.iter().map(|c| plain(c)).enumerate().filter(|(i, c)| !c.is_empty() && *i < 255).collect();
    list.sort_by_key(|(_, c)| std::cmp::Reverse(c.len()));
    let (slot, rest) = list.iter().find_map(|(i, c)| Some((*i as u8, n.strip_prefix(c.as_str()).filter(|r| r.is_empty() || r.starts_with('-'))?)))?;
    let rest = rest.trim_start_matches('-');
    Some(match rest.strip_prefix("shade").filter(|r| r.is_empty() || r.starts_with('-')) {
        Some(r) => slot_name(slot, true, r.trim_start_matches('-')),
        None => slot_name(slot, false, rest),
    })
}

/// The art's colour role of an English piece name, as the pack's own role name: `fill1`, `fill2`... = item colour 1, 2...
/// (`color0_`..), `shade1`... = its shade (`kage0_`..), `line` = an outline (`sen`). Any suffix after the name
/// after `-`, `_`, `.` or a space (`fill1-sleeve`, `fill1_2`; `line3` too) keeps shapes apart; case does not matter. Other names: None.
pub fn english_role(name: &str) -> Option<String> {
    let l = name.to_ascii_lowercase();
    let tail = |r: &str| match r.chars().next() {
        None => Some(String::new()),
        Some('_' | '-' | '.' | ' ') => Some(r[1..].to_string()),
        _ => None,
    };
    for (pre, shade) in [("fill", false), ("shade", true)] {
        if let Some(r) = l.strip_prefix(pre) {
            let n = r.bytes().take_while(|b| b.is_ascii_digit()).count();
            let d = r[..n].parse::<u8>().ok().filter(|d| *d >= 1)?;
            return Some(slot_name(d - 1, shade, &tail(&r[n..])?));
        }
    }
    let r = l.strip_prefix("line")?;
    let t = if r.starts_with(|c: char| c.is_ascii_digit()) { r.to_string() } else { tail(r)? };
    Some(if t.is_empty() { "sen".into() } else { format!("sen_{t}") })
}

/// An SVG whose gradients (patterns, clips, masks, filters) share an id with something else, with those renamed:
/// `url(#fade)` would find the piece named `fade` instead of the gradient, and the piece it paints was dropped.
fn unshared_ids(data: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    const SERVERS: [&str; 6] = ["linearGradient", "radialGradient", "pattern", "clipPath", "mask", "filter"];
    let Ok(text) = std::str::from_utf8(data) else { return data.into() };
    let Ok(doc) = usvg::roxmltree::Document::parse(text) else { return data.into() };
    let server = |n: &usvg::roxmltree::Node| SERVERS.contains(&n.tag_name().name());
    let mut all: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut plain: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        if let Some(id) = n.attribute("id") {
            all.insert(id);
            if !server(&n) {
                plain.insert(id);
            }
        }
    }
    let mut renamed: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    for id in doc.descendants().filter(server).filter_map(|n| n.attribute("id")).filter(|id| plain.contains(id)) {
        let mut new = format!("{id}-paint");
        while all.contains(new.as_str()) {
            new.push('_');
        }
        renamed.insert(id, new);
    }
    if renamed.is_empty() {
        return data.into();
    }
    // the ids themselves and what points at them: `url(#id)` anywhere, a gradient's href to another gradient
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        for a in n.attributes() {
            let r = a.range_value();
            let raw = &text[r.clone()];
            let new = if a.name() == "id" && server(&n) {
                renamed.get(raw).cloned()
            } else if a.name() == "href" && server(&n) {
                raw.strip_prefix('#').and_then(|x| renamed.get(x)).map(|x| format!("#{x}"))
            } else if raw.contains("url(") {
                Some(point_at(raw, &renamed))
            } else {
                None
            };
            if let Some(new) = new {
                edits.push((r, new));
            }
        }
        if n.tag_name().name() == "style" {
            for t in n.children().filter(|c| c.is_text()) {
                edits.push((t.range(), point_at(&text[t.range()], &renamed)));
            }
        }
    }
    edits.sort_by_key(|e| e.0.start);
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (r, new) in edits {
        out.push_str(&text[at..r.start]);
        out.push_str(&new);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out.into_bytes().into()
}

/// `url(#id)` references (quoted or not) to renamed ids.
fn point_at(s: &str, renamed: &std::collections::HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("url(") {
        let (head, tail) = rest.split_at(i + 4);
        out.push_str(head);
        let end = tail.find(')').unwrap_or(tail.len());
        let inner = &tail[..end];
        let id = inner.trim().trim_start_matches("&quot;").trim_end_matches("&quot;").trim_matches(|c| c == '"' || c == '\'').strip_prefix('#');
        match id.and_then(|x| renamed.get(x)) {
            Some(n) => out.push_str(&format!("#{n}")),
            None => out.push_str(inner),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// How an imported SVG's element names read: English role names become the pack's own, an element whose Inkscape
/// label (Layers and Objects panel) is a role name takes it (labels need not be unique, ids must).
struct RoleNames<'a> {
    roles: &'a uki_format::PieceRoles,
    labels: std::collections::HashMap<String, String>,
    /// the item's own colour names (`named_role`)
    colors: &'a [String],
}

impl<'a> RoleNames<'a> {
    fn new(roles: &'a uki_format::PieceRoles, data: &[u8], colors: &'a [String]) -> Self {
        const INKSCAPE: &str = "http://www.inkscape.org/namespaces/inkscape";
        let mut labels = std::collections::HashMap::new();
        if let Some(doc) = std::str::from_utf8(data).ok().and_then(|t| usvg::roxmltree::Document::parse(t).ok()) {
            for n in doc.descendants().filter(|n| n.is_element()) {
                if let (Some(id), Some(l)) = (n.attribute("id"), n.attribute((INKSCAPE, "label"))) {
                    if let Some(r) = english_role(l.trim()).or_else(|| named_role(l, colors)) {
                        labels.insert(id.to_string(), r);
                    }
                }
            }
        }
        RoleNames { roles, labels, colors }
    }
    /// The piece name of an element id: its label's role, its English role, else the id itself.
    fn name(&self, id: &str) -> String {
        if let Some(r) = self.labels.get(id) {
            return r.clone();
        }
        english_role(id).or_else(|| named_role(id, self.colors)).unwrap_or_else(|| id.to_string())
    }
    fn is_role(&self, name: &str) -> bool {
        self.roles.slot_of(name).is_some() || self.roles.is_line(name)
    }
}

/// Every drawn path, depth first; a path without an id takes the nearest named group's, and a path whose own name
/// has no colour role takes the nearest group's role (editors such as Inkscape name every path).
fn collect(g: &usvg::Group, name: Option<&str>, role: Option<&str>, names: &RoleNames, out: &mut Vec<Piece>) {
    let gname = (!g.id().is_empty()).then(|| names.name(g.id()));
    let role = gname.as_deref().filter(|n| names.is_role(n)).or(role);
    let name = gname.as_deref().or(name);
    for n in g.children() {
        match n {
            usvg::Node::Group(c) => collect(c, name, role, names, out),
            usvg::Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let pname = names.name(p.id());
                let own = if p.id().is_empty() { name.unwrap_or("") } else if !names.is_role(&pname) && role.is_some() { role.unwrap() } else { pname.as_str() };
                let path = convert(p.data(), p.abs_transform());
                let mut art = Art { paths: vec![path], root: Group { alpha: 1.0, ..Group::default() }, images: Vec::new() };
                let mut color = None;
                if let Some(f) = p.fill() {
                    if let Some(c) = solid(f.paint(), f.opacity().get()) {
                        color = Some(c);
                        let paint = gradient(f.paint(), f.opacity().get(), p.abs_transform()).unwrap_or(Paint::Solid(c));
                        art.root.children.push(Node::Shape { path: 0, paint, stroke: None });
                    }
                }
                if let Some(s) = p.stroke() {
                    if let Some(c) = solid(s.paint(), s.opacity().get()) {
                        let t = p.abs_transform();
                        let k = ((t.sx * t.sx + t.ky * t.ky + t.kx * t.kx + t.sy * t.sy) / 2.0).sqrt();
                        let round = s.linecap() == usvg::LineCap::Round || s.linejoin() == usvg::LineJoin::Round;
                        color = color.or(Some(c));
                        art.root.children.push(Node::Shape { path: 0, paint: Paint::Solid(c), stroke: Some(Stroke { width: s.width().get() * k, round }) });
                    }
                }
                if !art.root.children.is_empty() {
                    // an outline drawn inside a coloured piece (Kisekae's pieces hold their fill and its outline): the
                    // fill takes the colour slot, the outline keeps its own colour, as a line piece
                    let outline_only = p.fill().is_none() && p.stroke().is_some() && p.id().is_empty() && has_fill(g);
                    let name = if outline_only && !own.is_empty() && !own.starts_with("sen") && !own.starts_with('#') { "sen".to_string() } else { own.to_string() };
                    out.push(Piece { name, art, color });
                }
            }
            // text is converted to paths by usvg only with fonts loaded; images: not yet
            _ => {}
        }
    }
}

fn affine(t: usvg::Transform) -> Affine {
    Affine([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty])
}

/// A gradient paint in the art's (absolute) space: the renderer's unit gradient (linear -1..1 on x, radial the unit
/// circle with the focal point on x) mapped onto the SVG's.
fn gradient(p: &usvg::Paint, opacity: f32, abs: usvg::Transform) -> Option<Paint> {
    use uki_format::art::Spread;
    let stops = |b: &usvg::BaseGradient| -> Vec<(f32, Rgba)> {
        b.stops().iter().map(|s| (s.offset().get(), { let c = s.color(); Rgba(c.red, c.green, c.blue, (s.opacity().get() * opacity * 255.0).round() as u8) })).collect()
    };
    let spread = |b: &usvg::BaseGradient| match b.spread_method() {
        usvg::SpreadMethod::Pad => Spread::Pad,
        usvg::SpreadMethod::Reflect => Spread::Reflect,
        usvg::SpreadMethod::Repeat => Spread::Repeat,
    };
    match p {
        usvg::Paint::LinearGradient(g) => {
            let (x1, y1, x2, y2) = (g.x1(), g.y1(), g.x2(), g.y2());
            let (a, b) = ((x2 - x1) / 2.0, (y2 - y1) / 2.0);
            let unit = Affine([a, b, -b, a, (x1 + x2) / 2.0, (y1 + y2) / 2.0]);
            Some(Paint::Linear { transform: unit.then(&affine(g.transform())).then(&affine(abs)), stops: stops(g), spread: spread(g) })
        }
        usvg::Paint::RadialGradient(g) => {
            let (cx, cy, r) = (g.cx(), g.cy(), g.r().get());
            let (dx, dy) = (g.fx() - cx, g.fy() - cy);
            let d = (dx * dx + dy * dy).sqrt();
            // turned so the focal point lies on the x axis
            let (c, s) = if d > 1e-6 { (dx / d, dy / d) } else { (1.0, 0.0) };
            let unit = Affine([r * c, r * s, -r * s, r * c, cx, cy]);
            Some(Paint::Radial { transform: unit.then(&affine(g.transform())).then(&affine(abs)), focal: (d / r).min(0.99), stops: stops(g), spread: spread(g) })
        }
        _ => None,
    }
}

/// One bitmap piece: the PNG at its own size, top left at (0, 0). Its id is `item` (no colour slot).
fn png_piece(data: &[u8], item: &str) -> Result<Piece, String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("PNG too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG not expanded".into()),
    };
    let mut path = ArtPath::default();
    let (wf, hf) = (w as f32, h as f32);
    path.move_to(0.0, 0.0);
    path.line_to(wf, 0.0);
    path.line_to(wf, hf);
    path.line_to(0.0, hf);
    path.close();
    let paint = Paint::Image { image: 0, transform: Affine::IDENTITY, repeat: false, smooth: true };
    let art = Art { paths: vec![path], root: Group { alpha: 1.0, children: vec![Node::Shape { path: 0, paint, stroke: None }], ..Group::default() }, images: vec![uki_format::art::Image::from_straight(w, h, rgba)] };
    Ok(Piece { name: item.to_string(), art, color: None })
}

/// Standard base64 (padding optional, whitespace skipped).
pub(crate) fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// A solid colour for the paint: a gradient's first stop (the slot's default colour, the paint when the slot is set).
fn solid(p: &usvg::Paint, opacity: f32) -> Option<Rgba> {
    let (c, a) = match p {
        usvg::Paint::Color(c) => (*c, 1.0),
        usvg::Paint::LinearGradient(g) => g.stops().first().map(|s| (s.color(), s.opacity().get()))?,
        usvg::Paint::RadialGradient(g) => g.stops().first().map(|s| (s.color(), s.opacity().get()))?,
        usvg::Paint::Pattern(_) => return None,
    };
    Some(Rgba(c.red, c.green, c.blue, (a * opacity * 255.0).round().clamp(0.0, 255.0) as u8))
}

/// The SVG path in absolute coordinates; cubic curves become two quadratic ones each (the art format has quadratics only).
fn convert(d: &usvg::tiny_skia_path::Path, t: usvg::Transform) -> ArtPath {
    use usvg::tiny_skia_path::{PathSegment, Point};
    let tp = |p: Point| {
        let mut q = [p];
        t.map_points(&mut q);
        (q[0].x, q[0].y)
    };
    let mut out = ArtPath::default();
    let mut last = (0.0, 0.0);
    for seg in d.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                last = tp(p);
                out.move_to(last.0, last.1);
            }
            PathSegment::LineTo(p) => {
                last = tp(p);
                out.line_to(last.0, last.1);
            }
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (tp(c), tp(p));
                out.quad_to(c.0, c.1, p.0, p.1);
                last = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (p0, c1, c2, p3) = (last, tp(c1), tp(c2), tp(p));
                // split at t = 0.5, each half approximated by one quadratic (control = (3(c1 + c2) - p0 - p3) / 4 per half)
                let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let (ab, bc, cd) = (mid(p0, c1), mid(c1, c2), mid(c2, p3));
                let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
                let m = mid(abc, bcd);
                for (s0, s1, s2, s3) in [(p0, ab, abc, m), (m, bcd, cd, p3)] {
                    let q = ((3.0 * (s1.0 + s2.0) - s0.0 - s3.0) / 4.0, (3.0 * (s1.1 + s2.1) - s0.1 - s3.1) / 4.0);
                    out.quad_to(q.0, q.1, s3.0, s3.1);
                }
                last = p3;
            }
            PathSegment::Close => out.close(),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_becomes_quads() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><path id="color0_1" d="M0 0 C 0 10 10 10 10 0 Z" fill="#ff0000"/></svg>"##;
        let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).unwrap();
        let mut pieces = Vec::new();
        let roles = uki_format::PieceRoles { fill: vec!["color".into()], shade: vec!["kage".into()], line: vec!["sen".into()], ..Default::default() };
        collect(tree.root(), None, None, &RoleNames::new(&roles, svg, &[]), &mut pieces);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].name, "color0_1");
        assert_eq!(pieces[0].color, Some(Rgba(255, 0, 0, 255)));
        let b = pieces[0].art.bounds().unwrap();
        assert!((b[3] - 7.5).abs() < 0.6, "curve bottom near 7.5: {b:?}");
    }

    #[test]
    fn gradient_named_as_its_piece() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10"><defs>
            <linearGradient id="stops"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient>
            <linearGradient id="fade" xlink:href="#stops"/><linearGradient id="fill1" xlink:href="#fade"/></defs>
            <path id="fade" d="M0 0 L5 0 L5 5 Z" fill="url(#fade)"/><path id="fill1" d="M0 0 L5 0 L5 5 Z" style="fill:url('#fill1')"/></svg>"##;
        let fixed = unshared_ids(svg);
        let tree = usvg::Tree::from_data(&fixed, &usvg::Options::default()).unwrap();
        let roles = uki_format::PieceRoles { fill: vec!["color".into()], shade: vec!["kage".into()], line: vec!["sen".into()], ..Default::default() };
        let mut pieces = Vec::new();
        collect(tree.root(), None, None, &RoleNames::new(&roles, &fixed, &[]), &mut pieces);
        let n: Vec<&str> = pieces.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(n, ["fade", "color0_1"]);
        for p in &pieces {
            assert!(matches!(&p.art.root.children[0], Node::Shape { paint: Paint::Linear { stops, .. }, .. } if stops.len() == 2), "{} keeps its gradient", p.name);
        }
        // nothing shared: left as it is
        assert!(matches!(unshared_ids(b"<svg xmlns=\"http://www.w3.org/2000/svg\"><path id=\"a\"/></svg>"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn english_role_names() {
        assert_eq!(english_role("fill1").as_deref(), Some("color0_1"));
        assert_eq!(english_role("Fill3-sleeve").as_deref(), Some("color2_sleeve"));
        assert_eq!(english_role("shade2_4").as_deref(), Some("kage1_4"));
        assert_eq!(english_role("line").as_deref(), Some("sen"));
        assert_eq!(english_role("line2").as_deref(), Some("sen_2"));
        assert_eq!(english_role("fill4").as_deref(), Some("color3u_1"));
        assert_eq!(english_role("shade12-hem").as_deref(), Some("kage11u_hem"));
        assert_eq!(english_role("fill0"), None);
        let own = ["Cloth".to_string(), String::new(), "Lace".into(), "Lace trim".into()];
        assert_eq!(named_role("laces", &own), None);
        assert_eq!(named_role("lace-front", &own).as_deref(), Some("color2_front"));
        assert_eq!(named_role("Lace_trim-back", &own).as_deref(), Some("color3u_back"));
        assert_eq!(named_role("lace trim shade", &own).as_deref(), Some("kage3u_1"));
        assert_eq!(named_role("path12", &own), None);
        let r = uki_format::PieceRoles { fill: vec!["color".into()], shade: vec!["kage".into()], ..Default::default() };
        assert_eq!((r.item_slot("color3u_back"), r.item_slot("kage11u_hem"), r.item_slot("color2_0")), (Some((3, false)), Some((11, true)), Some((2, false))));
        assert_eq!(r.item_slot("color3_0"), None);
        assert_eq!(english_role("fill"), None);
        assert_eq!(english_role("path12"), None);
        assert_eq!(english_role("linen"), None);
        assert_eq!(english_role("fill1a"), None);
        // Inkscape: every path has an id, roles come from labels or from the group around them
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="10" height="10">
            <g id="g1" inkscape:label="fill2"><path id="path1" d="M0 0 L5 0 L5 5 Z" fill="#ff0000"/></g>
            <path id="path2" inkscape:label="line" d="M0 0 L5 5" stroke="#000000" fill="none"/>
            <path id="shade1" d="M0 0 L5 0 L0 5 Z" fill="#880000"/>
            <path id="path3" d="M1 1 L4 1 L1 4 Z" fill="#00ff00"/></svg>"##;
        let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).unwrap();
        let roles = uki_format::PieceRoles { fill: vec!["color".into()], shade: vec!["kage".into()], line: vec!["sen".into()], ..Default::default() };
        let mut pieces = Vec::new();
        collect(tree.root(), None, None, &RoleNames::new(&roles, svg, &[]), &mut pieces);
        let n: Vec<&str> = pieces.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(n, ["color1_1", "sen", "kage0_1", "path3"]);
    }
}
