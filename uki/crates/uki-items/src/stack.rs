//! Packs that stack (`docs/PACKS.md`, "Stacking design"): add-on packs on top of a base pack.
//!
//! An add-on pack is a loose folder or one packed file; both hold the same files:
//! - `pack.json`: the header (`PackHeader`: id, version, needs, label, author);
//! - `items.json`: `{"add": [...], "change": [...], "override": [...]}` (an older `{"items": [...]}` means add);
//! - the art files the items name (SVG or PNG).
//!
//! `add` entries are items as in `add_folder`. `change` entries edit named fields of another pack's item:
//! `{"item": "kk:Hat/12", "label": "...", "colors": ["FF0000", ...]}`. `override` entries replace another pack's item:
//! `{"item": "<ref>", "part", "art", "origin", "place", "shade"}` (as an added item, without `tab`).
//! An item reference is `<pack id>:<item id>`; the base pack's own options are `<base id>:<Tab>/<option number>`.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::Deserialize;
use uki_format::{NamedItem, Pack, PackHeader, Rgba};

use crate::family::{family_of, family_tab, option_count, tab_name};
use crate::{put_item, tab_index, ItemDef};

/// A tab, or an accessory family's stand-in tab (`family`), by pack or readable name.
fn item_tab(pack: &Pack, name: &str) -> Option<usize> {
    tab_index(pack, name).or_else(|| family_tab(pack, name))
}


const MAGIC: &[u8; 8] = b"UKIADD00";

/// One add-on pack: its header and its files (`items.json`, art), the same in both forms.
#[derive(Clone, Debug, PartialEq)]
pub struct AddOn {
    pub header: PackHeader,
    /// every file but `pack.json`, by its path inside the pack (`/` separated)
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Deserialize, Default)]
struct Items {
    #[serde(default)]
    add: Vec<ItemDef>,
    /// the older form of `add`
    #[serde(default)]
    items: Vec<ItemDef>,
    #[serde(default)]
    change: Vec<Change>,
    #[serde(rename = "override", default)]
    overrides: Vec<Override>,
    /// patterns: `{"id", "label", "art": "dots.svg", "width", "height"}` (one tile, a mask the layer's colour
    /// multiplies; width / height of the repeat cell default to the file's size)
    #[serde(default)]
    patterns: Vec<PatternFile>,
    /// effects: `{"id", "label", "frames": ["puff1.svg", "puff2.svg"], "frame", "place", "color_names"}`
    #[serde(default)]
    effects: Vec<EffectFile>,
}

#[derive(Deserialize)]
struct EffectFile {
    id: String,
    #[serde(default)]
    label: String,
    /// one file a frame, in order (a file may come more than once; "" = nothing shown)
    frames: Vec<String>,
    /// the frame shown when a character picks none (1 and up; 0 = the last)
    #[serde(default)]
    frame: u16,
    /// where it goes when a character gives no place (left out: the first of the base pack's places)
    #[serde(default)]
    place: String,
    #[serde(default)]
    color_names: Vec<String>,
}

#[derive(Deserialize)]
struct PatternFile {
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    width: f32,
    #[serde(default)]
    height: f32,
    art: String,
}

#[derive(Deserialize)]
struct Change {
    item: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    colors: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Override {
    item: String,
    #[serde(flatten)]
    def: ItemDef,
}

impl AddOn {
    /// A loose folder: `pack.json` plus every other file under it.
    pub fn from_folder(dir: &Path) -> Result<AddOn, String> {
        let head = std::fs::read(dir.join("pack.json")).map_err(|e| format!("{}: {e}", dir.join("pack.json").display()))?;
        let header: PackHeader = serde_json::from_slice(&head).map_err(|e| format!("{}: pack.json: {e}", dir.display()))?;
        let mut files = BTreeMap::new();
        fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
            let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = format!("{prefix}{}", e.file_name().to_string_lossy());
                let path = e.path();
                if path.is_dir() {
                    walk(&path, &format!("{name}/"), out)?;
                } else if name != "pack.json" {
                    out.insert(name, std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?);
                }
            }
            Ok(())
        }
        walk(dir, "", &mut files)?;
        Ok(AddOn { header, files })
    }

    /// Write the loose form into `dir` (created if missing).
    pub fn to_folder(&self, dir: &Path) -> Result<(), String> {
        let head = serde_json::to_string_pretty(&self.header).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        std::fs::write(dir.join("pack.json"), head + "\n").map_err(|e| e.to_string())?;
        for (name, data) in &self.files {
            let p = dir.join(name);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        Ok(())
    }

    /// The packed form: `UKIADD00`, then the header and files (postcard), gzipped.
    pub fn to_bytes(&self) -> Vec<u8> {
        use std::io::Write;
        let head = serde_json::to_vec(&self.header).expect("header");
        let body = postcard::to_stdvec(&(head, &self.files)).expect("add-on");
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&body).expect("gzip");
        let mut out = MAGIC.to_vec();
        out.extend(z.finish().expect("gzip"));
        out
    }

    pub fn from_bytes(b: &[u8]) -> Result<AddOn, String> {
        use std::io::Read;
        let z = b.strip_prefix(MAGIC.as_slice()).ok_or("not a UKi add-on pack")?;
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(z).read_to_end(&mut plain).map_err(|e| format!("add-on pack: {e}"))?;
        let (head, files): (Vec<u8>, BTreeMap<String, Vec<u8>>) = postcard::from_bytes(&plain).map_err(|e| format!("add-on pack: {e}"))?;
        let header = serde_json::from_slice(&head).map_err(|e| format!("add-on pack header: {e}"))?;
        Ok(AddOn { header, files })
    }

    /// From memory (games without files, the web): `{"pack": <pack.json>, "files": {"<name>": "<text or data URL>"}}`,
    /// or `{"packed": "<base64 of a packed add-on>"}`.
    pub fn from_bundle(v: &serde_json::Value) -> Result<AddOn, String> {
        if let Some(b) = v.get("packed").and_then(|b| b.as_str()) {
            return AddOn::from_bytes(&crate::base64(b).ok_or("packed: bad base64")?);
        }
        let header: PackHeader = serde_json::from_value(v.get("pack").cloned().ok_or("pack bundle: no \"pack\"")?).map_err(|e| format!("pack bundle: pack: {e}"))?;
        let mut files = BTreeMap::new();
        for (name, t) in v.get("files").and_then(|f| f.as_object()).into_iter().flatten() {
            let t = t.as_str().ok_or_else(|| format!("{}: {name}: not text", header.id))?;
            let data = match t.strip_prefix("data:").and_then(|r| r.split_once(";base64,")) {
                Some((_, b64)) => crate::base64(b64).ok_or_else(|| format!("{}: {name}: bad base64", header.id))?,
                None => t.as_bytes().to_vec(),
            };
            files.insert(name.clone(), data);
        }
        Ok(AddOn { header, files })
    }

    /// Whether these bytes are a packed add-on (and not a base pack).
    pub fn is_packed(b: &[u8]) -> bool {
        b.starts_with(MAGIC)
    }

    fn items(&self) -> Result<Items, String> {
        match self.files.get("items.json") {
            Some(t) => serde_json::from_slice(t).map_err(|e| format!("{}: items.json: {e}", self.header.id)),
            None => Ok(Items::default()),
        }
    }

    /// The pack ids this add-on references (change and override targets), sorted: what `needs` should hold.
    pub fn referenced(&self) -> Result<Vec<String>, String> {
        let items = self.items()?;
        let mut out = BTreeSet::new();
        let based = items.add.iter().chain(&items.items).chain(items.overrides.iter().map(|o| &o.def)).filter_map(|d| d.based_on.as_ref());
        for r in items.change.iter().map(|c| &c.item).chain(items.overrides.iter().map(|o| &o.item)).chain(based) {
            if let Some((p, _)) = r.split_once(':') {
                if p != self.header.id {
                    out.insert(p.to_string());
                }
            }
        }
        Ok(out.into_iter().collect())
    }
}

/// What loading a stack did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// add-on ids in the order they were applied
    pub loaded: Vec<String>,
    /// add-ons not loaded, with the reason
    pub skipped: Vec<(String, String)>,
    /// items changed by more than one add-on: (item, add-ons in load order; the last one wins)
    pub conflicts: Vec<(String, Vec<String>)>,
    /// faults inside loaded add-ons (an item that failed; the rest of the add-on still loads)
    pub errors: Vec<String>,
    /// tabs the add-ons wrote to (by index): with the base rig, the stack data and the shapes and sprites added
    /// after the base's, the only parts of the pack stacking changes (`restore` puts them back)
    pub tabs: std::collections::BTreeSet<usize>,
    /// items that are the same item for the other side (`"pair"` in items.json): (item, its pair), full ids, both
    /// loaded
    pub pairs: Vec<(String, String)>,
}

/// A few tabs of a pack plus what item writing may change besides (base rig, stack data, shape and sprite counts),
/// to try an item edit in place and take it back (`restore`), without copying the whole pack.
#[derive(Clone, Debug)]
pub struct Undo {
    tabs: Vec<(usize, uki_format::Tab)>,
    families: Vec<(usize, uki_format::Accessory)>,
    base: uki_format::RigNode,
    stack: uki_format::Stack,
    shapes: usize,
    sprites: usize,
}

impl Undo {
    pub fn of(pack: &Pack, tabs: &[usize]) -> Undo {
        let families = tabs.iter().filter_map(|&t| { let f = family_of(t)?; Some((f, pack.accessories.get(f)?.clone())) }).collect();
        Undo { tabs: tabs.iter().filter_map(|&t| Some((t, pack.tabs.get(t)?.clone()))).collect(), families, base: pack.base.clone(), stack: pack.stack.clone(), shapes: pack.shapes.len(), sprites: pack.sprites.len() }
    }
    pub fn restore(self, pack: &mut Pack) {
        for (t, tab) in self.tabs {
            pack.tabs[t] = tab;
        }
        for (f, fam) in self.families {
            pack.accessories[f] = fam;
        }
        pack.base = self.base;
        pack.stack = self.stack;
        pack.shapes.truncate(self.shapes);
        pack.sprites.truncate(self.sprites);
    }
}

/// The parts of a pack stacking writes to, as they were before: put back with `restore` to stack again without
/// decoding or copying the whole pack. Every tab is kept (stacking may write to any), the rest is small.
#[derive(Clone, Debug)]
pub struct Pristine {
    tabs: Vec<uki_format::Tab>,
    families: Vec<uki_format::Accessory>,
    base: uki_format::RigNode,
    stack: uki_format::Stack,
    shapes: usize,
    sprites: usize,
}

impl Pristine {
    /// What `pack` holds now (a pack with no add-ons on it yet).
    pub fn of(pack: &Pack) -> Pristine {
        Pristine { tabs: pack.tabs.clone(), families: pack.accessories.clone(), base: pack.base.clone(), stack: pack.stack.clone(), shapes: pack.shapes.len(), sprites: pack.sprites.len() }
    }
    /// `pack` as it was when this was taken, given the tabs the stacking since wrote to (`Report::tabs`). Shapes and
    /// sprites stay numbered as before (stacking only adds them, or edits its own).
    pub fn restore(&self, pack: &mut Pack, tabs: &std::collections::BTreeSet<usize>) {
        for &ti in tabs {
            if let Some(fi) = family_of(ti) {
                if let (Some(t), Some(o)) = (pack.accessories.get_mut(fi), self.families.get(fi)) {
                    *t = o.clone();
                }
            } else if let (Some(t), Some(o)) = (pack.tabs.get_mut(ti), self.tabs.get(ti)) {
                *t = o.clone();
            }
        }
        pack.tabs.truncate(self.tabs.len());
        pack.base = self.base.clone();
        pack.stack = self.stack.clone();
        pack.shapes.truncate(self.shapes);
        pack.sprites.truncate(self.sprites);
    }
    /// How many shapes the pack had: shapes below this number are the same art after `restore`.
    pub fn shapes(&self) -> usize {
        self.shapes
    }
}

/// `"kk>=0.1"` -> ("kk", Some("0.1"))
fn need(s: &str) -> (&str, Option<&str>) {
    match s.split_once(">=") {
        Some((id, v)) => (id.trim(), Some(v.trim())),
        None => (s.trim(), None),
    }
}

/// Dotted versions compared number by number (`0.10` > `0.9`); a part that is not a number compares as 0.
fn version_at_least(have: &str, want: &str) -> bool {
    let nums = |v: &str| v.split('.').map(|x| x.trim().parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut a, mut b) = (nums(have), nums(want));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a >= b
}

/// Find an item by reference in the stack so far: (tab index, option).
fn resolve(pack: &Pack, r: &str) -> Result<(usize, u32), String> {
    if let Some(n) = pack.stack.items.iter().find(|n| n.id == r) {
        let ti = pack.tabs.iter().position(|t| t.name == n.tab).or_else(|| family_tab(pack, &n.tab)).ok_or_else(|| format!("{r}: tab {} is gone", n.tab))?;
        return Ok((ti, n.option));
    }
    let (p, rest) = r.split_once(':').ok_or_else(|| format!("{r}: not <pack>:<item>"))?;
    if p == pack.stack_id() {
        if let Some((tab, o)) = rest.rsplit_once('/') {
            let ti = item_tab(pack, tab).ok_or_else(|| format!("{r}: no tab {tab}"))?;
            let o: u32 = o.parse().map_err(|_| format!("{r}: option is not a number"))?;
            if (o as usize) < option_count(pack, ti) {
                return Ok((ti, o));
            }
        }
    }
    Err(format!("{r}: no such item"))
}

fn hex(s: &str) -> Option<Rgba> {
    let s = s.trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    match s.len() {
        6 => Some(Rgba(b(0)?, b(2)?, b(4)?, 255)),
        8 => Some(Rgba(b(0)?, b(2)?, b(4)?, b(6)?)),
        _ => None,
    }
}

/// Stack `addons` onto `base`. Order: each add-on after the ones it needs; otherwise by `order` (ids, e.g. from
/// `load-order.txt`; ids not in it come after, alphabetically), or alphabetically by id. An add-on whose needs are
/// missing (or too old), or whose id repeats, is skipped with the reason.
pub fn load_stack(mut base: Pack, addons: Vec<AddOn>, order: Option<&[String]>) -> (Pack, Report) {
    let mut report = Report::default();
    if base.stack.header.is_none() {
        base.stack.header = Some(PackHeader { id: base.id.clone(), version: base.version.clone(), ..Default::default() });
    }
    // sort: listed order first, then alphabetical
    let rank = |id: &str| order.and_then(|o| o.iter().position(|x| x == id)).unwrap_or(usize::MAX);
    let mut pending: Vec<AddOn> = Vec::new();
    for a in addons {
        if a.header.id.is_empty() || a.header.id.contains(':') {
            report.skipped.push((a.header.id.clone(), "the id is empty or has a ':'".into()));
        } else if a.header.id == base.stack_id() || pending.iter().any(|p| p.header.id == a.header.id) {
            report.skipped.push((a.header.id.clone(), "another pack has the same id".into()));
        } else {
            pending.push(a);
        }
    }
    pending.sort_by(|a, b| (rank(&a.header.id), &a.header.id).cmp(&(rank(&b.header.id), &b.header.id)));
    let mut versions: HashMap<String, String> = HashMap::new();
    let h = base.stack.header.clone().unwrap_or_default();
    versions.insert(h.id, h.version);
    for l in &base.stack.loaded {
        versions.insert(l.id.clone(), l.version.clone());
    }
    let mut changed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // repeatedly take the first add-on whose needs are all loaded
    while !pending.is_empty() {
        let Some(i) = pending.iter().position(|a| a.header.needs.iter().all(|n| versions.contains_key(need(n).0))) else {
            // what is left waits on packs that are missing (or on each other)
            for a in pending.drain(..) {
                let ids: BTreeSet<&str> = a.header.needs.iter().map(|n| need(n).0).filter(|n| !versions.contains_key(*n)).collect();
                report.skipped.push((a.header.id.clone(), format!("needs {}", ids.into_iter().collect::<Vec<_>>().join(", "))));
            }
            break;
        };
        let mut a = pending.remove(i);
        let old = a.header.needs.iter().find(|n| matches!(need(n), (id, Some(v)) if !version_at_least(&versions[id], v)));
        if let Some(n) = old {
            let (id, _) = need(n);
            report.skipped.push((a.header.id.clone(), format!("needs {n}, have {}", versions[id])));
            // packs needing this one now wait on a pack that is not there
            continue;
        }
        report.errors.extend(a.fill_refs(&base));
        apply(&mut base, &a, &mut report, &mut changed);
        versions.insert(a.header.id.clone(), a.header.version.clone());
        report.loaded.push(a.header.id.clone());
        base.stack.loaded.retain(|l| l.id != a.header.id);
        base.stack.loaded.push(a.header);
    }
    report.skipped.sort();
    // a pair whose other item did not load is dropped
    let ids: BTreeSet<String> = base.stack.items.iter().map(|n| n.id.clone()).collect();
    report.pairs.retain(|(a, b)| ids.contains(a) && ids.contains(b));
    report.conflicts = changed.into_iter().filter(|(_, v)| v.len() > 1).collect();
    (base, report)
}

fn apply(pack: &mut Pack, a: &AddOn, report: &mut Report, changed: &mut BTreeMap<String, Vec<String>>) {
    let id = &a.header.id;
    let items = match a.items() {
        Ok(i) => i,
        Err(e) => return report.errors.push(e),
    };
    let read = |name: &str| a.files.get(name).cloned().ok_or_else(|| format!("{id}: {name}: not in the pack"));
    // every tab an entry resolves to, noted before it is written (see `Report::tabs`)
    let mut touched = std::collections::BTreeSet::new();
    let again = pack.stack.loaded.iter().any(|l| l.id == *id);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for def in items.add.iter().chain(&items.items) {
        let full = format!("{id}:{}", def.id);
        // a newer copy of a pack already stacked (a built-in pack opened for editing): its items go in place of the
        // ones there, under the same numbers
        let at = pack.stack.items.iter().position(|n| n.id == full);
        if def.id.is_empty() || (at.is_some() && (!again || seen.contains(&full))) {
            report.errors.push(format!("{full}: the item id is empty or repeats"));
            continue;
        }
        seen.insert(full.clone());
        let old = at.map(|i| (pack.stack.items[i].tab.clone(), pack.stack.items[i].option));
        // (only in its own tab; an item that moved to another tab is a new one)
        let place = |pack: &Pack, ti: usize| old.as_ref().filter(|(t, _)| *t == tab_name(pack, ti)).map(|x| x.1);
        let r = if let (Some(z), Some(b)) = (&def.zones, &def.based_on) {
            resolve(pack, b).and_then(|(ti, src)| {
                touched.insert(ti);
                let to = place(pack, ti);
                let o = crate::put_zones_item(pack, ti, src, z, to)?;
                Ok((tab_name(pack, ti), o))
            })
        } else if def.slots.is_empty() && def.based_on.is_none() {
            read(&def.art).and_then(|data| {
                let ti = tab_index(pack, &def.tab).ok_or_else(|| format!("no tab {}", def.tab))?;
                touched.insert(ti);
                let to = place(pack, ti);
                put_item(pack, def, &data, ti, to).map(|a| (a.tab, a.option))
            })
        } else {
            let ti = match &def.based_on {
                Some(b) => resolve(pack, b).map(|(ti, _)| ti),
                None => item_tab(pack, &def.tab).ok_or_else(|| format!("no tab {}", def.tab)),
            };
            ti.and_then(|ti| {
                touched.insert(ti);
                let to = place(pack, ti);
                template_item(pack, def, ti, to, &read)
            }).map(|(ti, o)| (tab_name(pack, ti), o))
        };
        let label = if def.label.is_empty() { def.id.clone() } else { def.label.clone() };
        let r = r.and_then(|(tab, option)| {
            let ti = tab_index(pack, &tab).or_else(|| family_tab(pack, &tab)).ok_or("its tab is gone")?;
            put_links(pack, def, ti, option, false, &read)?;
            Ok((tab, option))
        });
        match r {
            Ok((tab, option)) => {
                let pair = def.pair.as_deref().filter(|p| !p.is_empty()).map(|p| format!("{id}:{p}"));
                if let Some(p) = &pair {
                    report.pairs.push((full.clone(), p.clone()));
                }
                // (an item made from a named one keeps its colour names unless it has its own)
                let color_names = if def.color_names.is_empty() {
                    def.based_on.as_ref().and_then(|b| pack.stack.items.iter().find(|n| n.id == *b)).map(|n| n.color_names.clone()).unwrap_or_default()
                } else {
                    def.color_names.clone()
                };
                let item = NamedItem { id: full, tab, option, label, pair, color_names };
                match at {
                    Some(i) => pack.stack.items[i] = item,
                    None => pack.stack.items.push(item),
                }
            }
            Err(e) => report.errors.push(format!("{full}: {e}")),
        }
    }
    for p in &items.patterns {
        let full = format!("{id}:{}", p.id);
        let label = if p.label.is_empty() { p.id.clone() } else { p.label.clone() };
        if let Err(e) = read(&p.art).and_then(|data| crate::add_pattern(pack, &full, &label, &p.art, &data, p.width, p.height)) {
            report.errors.push(format!("{full}: {e}"));
        }
    }
    for f in &items.effects {
        let full = format!("{id}:{}", f.id);
        let label = if f.label.is_empty() { f.id.clone() } else { f.label.clone() };
        let def = uki_format::EffectDef { id: full.clone(), label, frame: f.frame, place: f.place.clone(), color_names: f.color_names.clone(), ..Default::default() };
        if let Err(e) = crate::add_effect(pack, def, &f.frames, &read) {
            report.errors.push(format!("{full}: {e}"));
        }
    }
    for o in &items.overrides {
        let r = resolve(pack, &o.item).and_then(|(ti, opt)| {
            touched.insert(ti);
            override_item(pack, &o.def, ti, opt, &read)?;
            put_links(pack, &o.def, ti, opt, true, &read)
        });
        match r {
            Ok(_) => changed.entry(o.item.clone()).or_default().push(id.clone()),
            Err(e) => report.errors.push(format!("{id}: override {e}")),
        }
    }
    for c in &items.change {
        let r = resolve(pack, &c.item).map(|(ti, opt)| {
            touched.insert(ti);
            if let Some(cols) = &c.colors {
                let cols: Vec<Rgba> = cols.iter().filter_map(|h| hex(h)).collect();
                let mut slots: uki_format::Colors = cols.iter().map(|c| Some(*c)).collect();
                slots.resize(slots.len().max(3), None);
                let tab = tab_name(pack, ti);
                if let Some(fi) = family_of(ti) {
                    let f = &mut pack.accessories[fi];
                    while f.default_colors.len() <= opt as usize {
                        f.default_colors.push(vec![None; 3]);
                    }
                    f.default_colors[opt as usize] = slots.clone();
                } else {
                    let t = &mut pack.tabs[ti];
                    while t.default_colors.len() <= opt as usize {
                        t.default_colors.push(Vec::new());
                    }
                    t.default_colors[opt as usize] = cols.clone();
                }
                pack.stack.colors.retain(|(t, o, _)| !(*t == tab && *o == opt));
                pack.stack.colors.push((tab, opt, slots));
            }
            if let Some(l) = &c.label {
                match pack.stack.items.iter_mut().find(|n| n.id == c.item) {
                    Some(n) => n.label = l.clone(),
                    None => pack.stack.items.push(NamedItem { id: c.item.clone(), tab: tab_name(pack, ti), option: opt, label: l.clone(), pair: None, color_names: Vec::new() }),
                }
            }
        });
        match r {
            Ok(()) => changed.entry(c.item.clone()).or_default().push(id.clone()),
            Err(e) => report.errors.push(format!("{id}: change {e}")),
        }
    }
    report.tabs.extend(touched);
}

/// Another pack's item redrawn in place: option `opt` of tab `ti` from `def`.
fn override_item(pack: &mut Pack, def: &ItemDef, ti: usize, opt: u32, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(), String> {
    if let Some(z) = &def.zones {
        let src = match &def.based_on { Some(b) => resolve(pack, b)?.1, None => opt };
        return crate::put_zones_item(pack, ti, src, z, Some(opt)).map(|_| ());
    }
    if !def.slots.is_empty() || def.based_on.is_some() {
        return template_item(pack, def, ti, Some(opt), read).map(|_| ());
    }
    if family_of(ti).is_some() {
        return Err("an accessory item is made from parts (slots), not one picture".into());
    }
    let data = read(&def.art)?;
    pack.tabs[ti].variants.iter_mut().for_each(|v| {
        v.options.retain(|(n, _)| *n != opt);
        v.bindings.retain(|(n, _)| *n != opt);
    });
    let tab = pack.tabs[ti].name.clone();
    pack.stack.colors.retain(|(t, n, _)| !(*t == tab && *n == opt));
    put_item(pack, def, &data, ti, Some(opt)).map(|_| ())
}

/// At most this many `when` entries of one item may bring art of their own: every mix of them is stored.
const MAX_WHEN_ART: usize = 6;

/// What the item says about itself and others (`Stack::links`), for option `option` of tab `ti` (just written). Its
/// other art (`when` with `slots`) goes in as options of their own. `over`: an override: the tags the item had stay
/// unless this one gives tags or is based on another item.
pub(crate) fn put_links(pack: &mut Pack, def: &ItemDef, ti: usize, option: u32, over: bool, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(), String> {
    let tab = tab_name(pack, ti);
    let at = pack.stack.links.iter().position(|l| l.tab == tab && l.option == option);
    let old = at.map(|i| pack.stack.links.remove(i));
    let tags = match (&def.tags, &def.based_on) {
        (Some(t), _) => t.clone(),
        (None, Some(b)) => {
            let (_, src) = resolve(pack, b)?;
            if src == option {
                old.as_ref().map(|l| l.tags.clone())
            } else {
                pack.stack.links.iter().find(|l| l.tab == tab && (l.option == src || l.alternates.iter().any(|a| a.1 == src))).map(|l| l.tags.clone())
            }.unwrap_or_default()
        }
        (None, None) => old.as_ref().filter(|_| over).map(|l| l.tags.clone()).unwrap_or_default(),
    };
    for p in def.points.values() {
        if !matches!(p.depth.as_str(), "" | "over" | "under") {
            return Err(format!("depth {}: not over or under", p.depth));
        }
    }
    if !def.attach.is_empty() && family_of(ti).is_none() {
        return Err("attach: only accessories sit on places".into());
    }
    let art: Vec<usize> = (0..def.when.len()).filter(|&i| !def.when[i].slots.is_empty()).collect();
    if art.len() > MAX_WHEN_ART {
        return Err(format!("when: at most {MAX_WHEN_ART} entries can have art of their own"));
    }
    let mut free: Vec<u32> = old.map(|l| l.alternates.into_iter().map(|a| a.1).collect()).unwrap_or_default();
    let mut alternates = Vec::new();
    for mix in 1usize..1 << art.len() {
        let hold: Vec<usize> = art.iter().enumerate().filter(|(k, _)| mix >> k & 1 == 1).map(|(_, i)| *i).collect();
        let to = free.pop();
        // later entries win where they draw the same frame of a part
        let mut slots = crate::SlotFiles::new();
        for i in &hold {
            for (part, frames) in &def.when[*i].slots {
                slots.entry(part.clone()).or_default().extend(frames.clone());
            }
        }
        let o = if def.zones.is_some() {
            return Err("when: an item that only colours body parts has no art to change".into());
        } else if def.slots.is_empty() && def.based_on.is_none() {
            let art = read_slots(pack, &slots, &def.color_names, read)?;
            crate::put_plain_item(pack, ti, Some(option), &art, to)?
        } else {
            let mut d = def.clone();
            for (part, frames) in slots {
                d.slots.entry(part).or_default().extend(frames);
            }
            // (an override based on itself: on the option as it is now)
            template_item(pack, &d, ti, to, read)?.1
        };
        alternates.push((hold.iter().map(|i| *i as u16).collect(), o));
    }
    let when = def.when.iter().map(|w| uki_format::WhenTag { tag: w.tag.clone(), hide: w.hide.clone() }).collect();
    let links = uki_format::ItemLinks { tab, option, tags, needs: def.needs.clone(), when, borrows: def.borrows.clone(), points: def.points.clone(), attach: def.attach.clone(), alternates };
    if links != (uki_format::ItemLinks { tab: links.tab.clone(), option, ..Default::default() }) {
        pack.stack.links.push(links);
    }
    Ok(())
}

/// The files of `slots` as pieces in the pack.
fn read_slots(pack: &mut Pack, slots: &crate::SlotFiles, names: &[String], read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<crate::SlotArtMap, String> {
    let mut art = crate::SlotArtMap::new();
    for (slot, frames) in slots {
        for (f, file) in frames {
            let f: u16 = f.parse().map_err(|_| format!("{slot}: frame {f} is not a number"))?;
            let pieces = crate::import_item_art(pack, file, &read(file)?, names)?;
            art.entry(slot.clone()).or_default().insert(f, pieces);
        }
    }
    Ok(art)
}

/// The tab's item a new one drawn from scratch is shaped on: the first of its most common kind, or of the first kind with
/// all the parts it draws. None: nothing like it (items made part by part are no shape for others).
fn shape_source(pack: &Pack, def: &ItemDef, ti: usize) -> Option<u32> {
    let tab = tab_name(pack, ti);
    let base = format!("{}:", pack.stack_id());
    let own = |o: u32| pack.stack.items.iter().any(|n| n.tab == tab && n.option == o && !n.id.starts_with(&base)) && !pack.stack.rule_as.iter().any(|(t, x, _)| *t == tab && *x == o);
    let kinds: Vec<crate::Kind> = crate::template(pack, ti).kinds.into_iter().filter(|k| !own(k.source)).collect();
    let draws = |k: &&crate::Kind| def.slots.keys().all(|p| k.slots.iter().any(|s| s.path == p.split_once('@').map_or(p.as_str(), |x| x.0)));
    kinds.iter().find(draws).map(|k| k.source)
}

/// A template item (`slots` / `based_on`) into tab `ti`: new, or in place of option `replace`.
fn template_item(pack: &mut Pack, def: &ItemDef, ti: usize, replace: Option<u32>, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(usize, u32), String> {
    let names = if def.color_names.is_empty() {
        def.based_on.as_ref().and_then(|b| pack.stack.items.iter().find(|n| n.id == *b)).map(|n| n.color_names.clone()).unwrap_or_default()
    } else {
        def.color_names.clone()
    };
    let (source, scratch) = match &def.based_on {
        Some(b) => {
            let (bt, o) = resolve(pack, b)?;
            if bt != ti {
                return Err(format!("{b} is not in tab {}", tab_name(pack, ti)));
            }
            (o, def.scratch)
        }
        None => match shape_source(pack, def, ti) {
            Some(o) => (o, true),
            None => {
                let art = read_slots(pack, &def.slots, &names, read)?;
                return Ok((ti, crate::put_plain_item(pack, ti, None, &art, replace)?));
            }
        },
    };
    let art = read_slots(pack, &def.slots, &names, read)?;
    let o = crate::put_slots_item(pack, ti, source, &art, scratch, replace)?;
    Ok((ti, o))
}

/// Every add-on in a packs folder: packed add-ons (`*.ukpack` starting `UKIADD00`) and sub-folders holding a
/// `pack.json`; plus the folder's `load-order.txt` (one id per line, `#` comments), if any. Base packs found there are
/// left out (the base is given separately); a file that cannot be read goes in the second list with the reason.
pub fn read_folder(dir: &Path) -> Result<(Vec<AddOn>, Option<Vec<String>>, Vec<(String, String)>), String> {
    let mut out = Vec::new();
    let mut bad = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if p.join("pack.json").is_file() {
                match AddOn::from_folder(&p) {
                    Ok(a) => out.push(a),
                    Err(err) => bad.push((name, err)),
                }
            }
        } else if name.to_ascii_lowercase().ends_with(".ukpack") {
            match std::fs::read(&p) {
                Ok(b) if AddOn::is_packed(&b) => match AddOn::from_bytes(&b) {
                    Ok(a) => out.push(a),
                    Err(err) => bad.push((name, err)),
                },
                Ok(_) => {}
                Err(err) => bad.push((name, err.to_string())),
            }
        }
    }
    let order = std::fs::read_to_string(dir.join("load-order.txt")).ok().map(|t| {
        t.lines().map(|l| l.split('#').next().unwrap_or("").trim().to_string()).filter(|l| !l.is_empty()).collect()
    });
    Ok((out, order, bad))
}
