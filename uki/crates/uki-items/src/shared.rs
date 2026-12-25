//! Shared parts: a part another tab draws, one drawing per option, that an item can draw instead (a glove's hand: the
//! rig's hand shapes are options of a tab of their own, a glove only colours them). Which tab may draw which part is
//! pack data (`Stack::shared_parts`). To an item it is a slot whose frame `n` is the other tab's option `n - 1`; its
//! art is stored as the item's edits while that option shows (`Tab::variants`). Options without art keep the other
//! tab's drawing.
//!
//! Piece names: the item's colours as everywhere (`fill1`, `shade1`, `line`); `skin` and `skin-shade` (any suffix after)
//! follow the body's skin colour. Other names keep the colour they are drawn in. Pieces with the word `front` in their
//! name (`fill1-front`, `line-front`, `skin-front`) go over what the hand holds (pack rule `lift`).
use crate::template::{mask_name, Slot, SlotArtMap};
use std::collections::BTreeMap;
use uki_format::{Affine, ChildRef, ColorBinding, NodeKind, Op, Pack, Props, RigNode, SharedPart, Tint, Variant};

/// A part's drawing: (piece name, shape, placement).
type Pieces = Vec<(String, u32, Affine)>;

/// The shared part at `path` that tab `ti`'s items can draw.
pub fn shared_part<'a>(pack: &'a Pack, ti: usize, path: &str) -> Option<&'a SharedPart> {
    let tab = &pack.tabs.get(ti)?.name;
    pack.stack.shared_parts.iter().find(|p| p.tab == *tab && p.path == path)
}

/// The slots of tab `ti`'s shared parts.
pub(crate) fn slots(pack: &Pack, ti: usize) -> Vec<Slot> {
    let Some(tab) = pack.tabs.get(ti) else { return Vec::new() };
    pack.stack.shared_parts.iter().filter(|p| p.tab == tab.name).filter_map(|p| {
        let by = pack.tabs.iter().find(|t| t.name == p.by)?;
        let pieces = pack.base.find(&p.path)?.children.iter().map(|c| c.id.clone()).filter(|n| !mask_name(n)).collect();
        Some(Slot { path: p.path.clone(), frames: by.options.len(), frame: by.default as u16 + 1, pieces })
    }).collect()
}

/// The art of shared parts, taken out of an item's art.
pub(crate) fn split(pack: &Pack, ti: usize, art: &SlotArtMap) -> (SlotArtMap, SlotArtMap) {
    art.iter().map(|(k, v)| (k.clone(), v.clone())).partition(|(k, _)| shared_part(pack, ti, k).is_none())
}

/// `skin...` pieces: Some(true) for a shade.
fn skin_piece(name: &str) -> Option<bool> {
    let r = name.to_ascii_lowercase();
    let r = r.strip_prefix("skin")?;
    Some(r.trim_start_matches(['-', '_', '.', ' ']).starts_with("shade"))
}

/// The tab that gives the part its colour on the bare body, and its bindings there.
fn body<'a>(pack: &'a Pack, part: &SharedPart) -> Option<(&'a str, Vec<&'a ColorBinding>)> {
    let under = format!("{}/", part.path);
    pack.tabs.iter().filter(|t| t.worn && t.name != part.tab && t.name != part.by).find_map(|t| {
        let b: Vec<_> = t.bindings.get(t.default as usize)?.iter().filter(|b| b.path.starts_with(&under)).collect();
        (!b.is_empty()).then_some((t.name.as_str(), b))
    })
}

/// The colour bindings of an option while option `by` of the part's own tab shows.
fn bindings_of<'a>(tab: &'a uki_format::Tab, option: u32, part: &SharedPart, by: u32) -> &'a [ColorBinding] {
    tab.variants.iter().filter(|v| v.when_tab == part.by && v.when_option == by)
        .find_map(|v| v.bindings.iter().find(|(o, _)| *o == option)).map(|(_, b)| b.as_slice())
        .or_else(|| tab.bindings.get(option as usize).map(|b| b.as_slice())).unwrap_or(&[])
}

/// What a shared part shows, as pieces of the item: `built` is the part's node in a built character wearing the item, with
/// option `frame - 1` of the part's own tab.
pub fn shared_pieces(pack: &Pack, ti: usize, option: u32, part: &SharedPart, frame: u16, built: &RigNode) -> Vec<(String, u32, Affine, Option<Tint>)> {
    let mine = bindings_of(&pack.tabs[ti], option, part, frame.max(1) as u32 - 1);
    let skin = body(pack, part).map(|b| b.1).unwrap_or_default();
    // the name by what colours the piece: the item's slot, else the skin, else its own
    struct Walk<'a> {
        mine: &'a [ColorBinding],
        skin: Vec<&'a ColorBinding>,
        /// the word of the pieces a rule draws elsewhere, hidden here (field `lift`)
        lifted: Option<&'a str>,
        roles: &'a uki_format::PieceRoles,
        out: Vec<(String, u32, Affine, Option<Tint>)>,
    }
    impl Walk<'_> {
        fn go(&mut self, n: &RigNode, path: &str, m: &Affine, tint: Option<Tint>, name: Option<String>) {
            if !(n.props.visible || self.lifted.is_some_and(|w| uki_format::has_word(&n.id, w))) || n.props.is_mask || n.props.clip_depth > 0 || mask_name(&n.id) {
                return;
            }
            let m = n.props.transform.then(m);
            let tint = match (n.props.tint, tint) { (Some(a), Some(b)) => Some(a.then(&b)), (a, b) => a.or(b) };
            let name = name.or_else(|| {
                let tail = |id: &str| id.trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches(['_', '-']).to_string();
                if let Some(b) = self.mine.iter().find(|b| b.path == path) {
                    if b.source.is_some() {
                        return Some(n.id.clone());
                    }
                    let fits = self.roles.item_slot(&n.id) == Some((b.slot, b.shade.is_some()));
                    return Some(if fits { n.id.clone() } else { format!("{}{}{}_{}", if b.shade.is_some() { "kage" } else { "color" }, b.slot, if b.slot >= 3 { "u" } else { "" }, tail(&n.id)) });
                }
                if let Some(b) = self.skin.iter().find(|b| b.path == path) {
                    return Some(format!("skin{}-{}", if b.shade.is_some() { "-shade" } else { "" }, tail(&n.id)));
                }
                self.roles.is_line(&n.id).then(|| n.id.clone())
            });
            if let NodeKind::Shape(s) = n.kind {
                self.out.push((name.clone().unwrap_or_else(|| n.id.clone()), s, m, tint));
            }
            for c in &n.children {
                self.go(c, &format!("{path}/{}", c.id), &m, tint, name.clone());
            }
        }
    }
    let lifted = pack.option_sets.iter().find(|r| r.field == "lift" && r.names.first() == Some(&part.path)).and_then(|r| r.names.get(1)).map(|w| w.as_str());
    let mut w = Walk { mine, skin, lifted, roles: &pack.piece_roles, out: Vec::new() };
    for c in &built.children {
        w.go(c, &format!("{}/{}", part.path, c.id), &Affine::IDENTITY, None, None);
    }
    w.out
}

/// Write an option's shared parts: `art` over what the option holds of them already (copied from its source; `fresh`:
/// not). Call it after the option's own edits and bindings are stored: each drawing is those edits plus its own.
pub(crate) fn put(pack: &mut Pack, ti: usize, option: u32, art: &SlotArtMap, fresh: bool) -> Result<(), String> {
    let name = pack.tabs[ti].name.clone();
    let parts: Vec<SharedPart> = pack.stack.shared_parts.iter().filter(|p| p.tab == name).cloned().collect();
    // per other tab's option: the drawings of its parts (a part's node list and bindings)
    let mut all: BTreeMap<(String, u32), Vec<(String, Vec<ChildRef>, Vec<ColorBinding>)>> = BTreeMap::new();
    for part in &parts {
        let under = format!("{}/", part.path);
        for v in pack.tabs[ti].variants.iter_mut().filter(|v| v.when_tab == part.by) {
            let Some(i) = v.options.iter().position(|(o, _)| *o == option) else { continue };
            let Some(list) = v.options[i].1.iter().find_map(|op| match op { Op::Children { path, list } if *path == part.path => Some(list.clone()), _ => None }) else { continue };
            let binds = v.bindings.iter().find(|(o, _)| *o == option).map(|(_, b)| b.iter().filter(|b| b.path.starts_with(&under)).cloned().collect()).unwrap_or_default();
            if !fresh {
                all.entry((part.by.clone(), v.when_option)).or_default().push((part.path.clone(), list, binds));
            }
        }
        let Some(frames) = art.get(&part.path) else { continue };
        let by = pack.tabs.iter().find(|t| t.name == part.by).ok_or_else(|| format!("{}: no tab {}", part.path, part.by))?;
        let shown = pack.base.find(&part.path).ok_or_else(|| format!("{}: not in the rig", part.path))?;
        for (f, pieces) in frames {
            let o = f.max(&1) - 1;
            let ops = by.options.get(o as usize).ok_or_else(|| format!("{}: no frame {f}", part.path))?;
            // the part's masks stay (a sleeve or an item over the hand cuts it)
            let mut masks: Vec<String> = Vec::new();
            for op in ops {
                if let Op::Children { path, list } = op {
                    if *path == part.path {
                        masks.extend(list.iter().map(|c| match c { ChildRef::Keep(id) => id.clone(), ChildRef::New(n) => n.id.clone() }));
                    }
                }
            }
            masks.extend(shown.children.iter().map(|c| c.id.clone()));
            masks.retain(|m| mask_name(m));
            masks.sort();
            masks.dedup();
            let (list, binds) = drawing(pack, part, pieces);
            let list = list.into_iter().map(ChildRef::New).chain(masks.into_iter().map(ChildRef::Keep)).collect();
            let at = all.entry((part.by.clone(), o as u32)).or_default();
            at.retain(|(p, _, _)| *p != part.path);
            at.push((part.path.clone(), list, binds));
        }
    }
    let tab = &mut pack.tabs[ti];
    for part in &parts {
        for v in tab.variants.iter_mut().filter(|v| v.when_tab == part.by) {
            v.options.retain(|(o, ops)| *o != option || !ops.iter().any(|op| matches!(op, Op::Children { path, .. } if *path == part.path)));
            let left = v.options.iter().any(|(o, _)| *o == option);
            v.bindings.retain(|(o, _)| *o != option || left);
        }
    }
    let own = tab.options.get(option as usize).cloned().unwrap_or_default();
    let own_binds = tab.bindings.get(option as usize).cloned().unwrap_or_default();
    for ((when_tab, when_option), drawn) in all {
        let (mut ops, mut binds) = (own.clone(), own_binds.clone());
        for (path, list, b) in drawn {
            let under = format!("{path}/");
            ops.retain(|op| !matches!(op, Op::Set { path: p, .. } | Op::Children { path: p, .. } | Op::Replace { path: p, .. } if p.starts_with(&under)));
            binds.retain(|b| !b.path.starts_with(&under));
            ops.push(Op::Children { path, list });
            binds.extend(b);
        }
        let i = match tab.variants.iter().position(|v| v.when_tab == when_tab && v.when_option == when_option) {
            Some(i) => i,
            None => { tab.variants.push(Variant { when_tab, when_option, options: Vec::new(), bindings: Vec::new() }); tab.variants.len() - 1 }
        };
        let v = &mut tab.variants[i];
        v.options.retain(|(o, _)| *o != option);
        v.bindings.retain(|(o, _)| *o != option);
        v.options.push((option, ops));
        v.bindings.push((option, binds));
    }
    Ok(())
}

/// One drawing as rig pieces and their colours.
fn drawing(pack: &Pack, part: &SharedPart, pieces: &Pieces) -> (Vec<RigNode>, Vec<ColorBinding>) {
    let skin = body(pack, part);
    let shade_of = |slot: u8| pack.tabs.iter().find(|t| t.name == part.tab).and_then(|t| {
        let mut all = t.bindings.iter().flatten().filter(|b| b.source.is_none());
        all.clone().find(|b| b.shade.is_some() && b.slot == slot).or_else(|| all.find(|b| b.shade.is_some())).and_then(|b| b.shade)
    });
    let (mut nodes, mut binds) = (Vec::new(), Vec::new());
    for (i, (name, shape, m)) in pieces.iter().enumerate() {
        let id = if nodes.iter().any(|n: &RigNode| n.id == *name) { format!("{name}_{i}") } else { name.clone() };
        let path = format!("{}/{id}", part.path);
        let mut n = RigNode { id, kind: NodeKind::Shape(*shape), depth: i as i32 + 1, props: Props { transform: *m, ..Props::default() }, children: Vec::new(), sprite: None };
        if let (Some(shade), Some((tab, on))) = (skin_piece(name), &skin) {
            if let Some(b) = on.iter().find(|b| b.shade.is_some() == shade) {
                // (the rig's own skin colour until the character sets one)
                n.props.tint = pack.base.find(&b.path).and_then(|x| x.props.tint);
                binds.push(ColorBinding { path, slot: b.slot, slot_expr: None, shade: b.shade, source: Some(tab.to_string()), shifted: false });
            }
        } else if let Some((slot, shade)) = pack.piece_roles.item_slot(name) {
            let table = if shade { shade_of(slot) } else { None };
            if !shade || table.is_some() {
                binds.push(ColorBinding { path, slot, slot_expr: None, shade: table, source: None, shifted: false });
            }
        }
        nodes.push(n);
    }
    (nodes, binds)
}

/// The frame of a shared part a character shows: `chosen` is its option of the part's own tab (none: the default).
pub fn shared_frame(pack: &Pack, part: &SharedPart, chosen: Option<u32>) -> u16 {
    let default = pack.tabs.iter().find(|t| t.name == part.by).map_or(0, |t| t.default);
    chosen.unwrap_or(default) as u16 + 1
}

