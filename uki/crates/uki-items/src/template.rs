//! Item templates (`docs/PACKS.md`, "Item templates"): what an item of a tab is made of, read from the tab itself,
//! and items built from it. A template is a list of slots: places in the tree that hold art with a fixed number of
//! frames (a sprite), or a group of single pieces (one frame). Rules pick frames by number, so an item with the same
//! slots and frame counts works with the tab's rules; such an item reads the rules as its source item (`rule_as`).
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uki_format::art::Affine;
use uki_format::{ChildRef, ColorBinding, FrameSlot, NodeKind, Op, Pack, Props, RigNode, SlotArt, Tint};

/// One slot of a template.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// the slot's rig path (as the source item places it)
    pub path: String,
    /// frames (1-based, as rules and Kisekae number them); 1 for a group of single pieces
    pub frames: usize,
    /// the frame the source item shows by default
    pub frame: u16,
    /// piece names seen in the slot's frames (their roles: `color<slot>_<n>`, `kage<slot>_<n>`, `sen...`)
    pub pieces: Vec<String>,
}

/// A tab's template: the kinds of item it has. Items of one kind share slots and frame counts (a tab's long skirts
/// have 22 frames per half, its short ones 4), so a new item takes one kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub tab: String,
    pub color_slots: u8,
    /// most items first
    pub kinds: Vec<Kind>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    /// the items of this kind (option numbers)
    pub items: Vec<u32>,
    /// the item a new one of this kind is shaped like (and reads the rules as): the kind's first item
    pub source: u32,
    pub slots: Vec<Slot>,
}

/// A nested sprite that is art of its part (exported and replaced with it): named by a colour or line role and with
/// one frame. A nested sprite with frames of its own (a sock's length, chosen by rules) is a part of its own.
/// Its art must also be plain: no clip layer or mask inside it (a colour clipped to a shape keeps its clip).
fn art_sprite(pack: &Pack, id: &str, sprite: u32) -> bool {
    fn plain(pack: &Pack, sprite: u32, depth: u8) -> bool {
        let Some(d) = pack.sprites.get(sprite as usize) else { return false };
        depth < 8 && d.frames.iter().flatten().all(|f| f.clip_depth == 0 && !mask_name(&f.id) && match f.art {
            SlotArt::Sprite(i) => plain(pack, i, depth + 1),
            _ => true,
        })
    }
    let r = &pack.piece_roles;
    (r.slot_of(id).is_some() || r.is_line(id)) && pack.sprites.get(sprite as usize).is_some_and(|d| d.frames.len() <= 1) && plain(pack, sprite, 0)
}

/// An unnamed clip (`#3`) of one frame holding plain shapes only: art of the part it sits in.
fn anon_art(pack: &Pack, id: &str, sprite: u32) -> bool {
    id.starts_with('#') && id[1..].chars().all(|c| c.is_ascii_digit()) && pack.sprites.get(sprite as usize)
        .is_some_and(|d| d.frames.len() <= 1 && d.frames.iter().flatten().all(|f| f.clip_depth == 0 && !mask_name(&f.id) && matches!(f.art, SlotArt::Shape(_))))
}

/// The frame a part's recorded node shows. KKL leaves some parts at frame 0 (never sent to a frame: the toy's
/// holder), whose children are those of a frame other than 1: the first frame holding every recorded child by name.
fn frame_of(pack: &Pack, n: &RigNode) -> u16 {
    if n.props.frame >= 1 {
        return n.props.frame;
    }
    let Some(d) = n.sprite.and_then(|i| pack.sprites.get(i as usize)) else { return 1 };
    let ids: Vec<&str> = n.children.iter().filter(|c| c.depth < 16384).map(|c| c.id.as_str()).collect();
    d.frames.iter().position(|fr| !fr.is_empty() && ids.iter().all(|id| fr.iter().any(|x| x.id == *id))).map_or(1, |k| k as u16 + 1)
}

/// A piece the engine treats as a mask shape, never drawn (as the pose pieces' rule: a name holding "mask").
pub(crate) fn mask_name(id: &str) -> bool {
    id.to_ascii_lowercase().contains("mask")
}

/// Whether a part is a mask or inside one. A pose piece is drawn, whatever its name (KKL's `Glove_mask`: a glove's cloth
/// on the arm).
fn in_mask(pack: &Pack, path: &str) -> bool {
    let ends = path.match_indices('/').map(|(i, _)| i).chain([path.len()]);
    let mut from = 0;
    for end in ends {
        if mask_name(&path[from..end]) && !pack.pose_pieces.iter().any(|p| *p == path[..end]) {
            return true;
        }
        from = end + 1;
    }
    false
}

/// Whether a node holds a sprite (frames) anywhere inside: such subtrees are slots of their own.
fn has_sprite(n: &RigNode) -> bool {
    n.sprite.is_some() || n.children.iter().any(has_sprite)
}

/// The single pieces under a node (not inside sprites, not masks), flattened: (name, shape, placement relative to the
/// node, tint). A piece inside an unnamed or role-less group keeps its own name; inside a group with a role name it
/// takes the group's (colour roles and bindings name the group).
fn flat_pieces(n: &RigNode, m: &Affine, tint: Option<Tint>, name: Option<&str>, out: &mut Vec<(String, u32, Affine, Option<Tint>)>, roles: &uki_format::PieceRoles) {
    for c in &n.children {
        if c.props.is_mask || c.props.clip_depth > 0 || mask_name(&c.id) || has_sprite(c) || !c.props.visible {
            continue;
        }
        let cm = c.props.transform.then(m);
        let ct = match (c.props.tint, tint) {
            (Some(a), Some(b)) => Some(a.then(&b)),
            (a, b) => a.or(b),
        };
        // a piece's own role or line name wins (a line inside a coloured group stays a line), and so does a group
        // drawn with a blend mode (a lens multiplied over the eye: write-back gives the mode back by this name);
        // else the group's
        let own = roles.slot_of(&c.id).is_some() || roles.is_line(&c.id) || c.props.blend != uki_format::Blend::Normal;
        let nm = if own { Some(c.id.as_str()) } else { name };
        match c.kind {
            NodeKind::Shape(s) => out.push((nm.unwrap_or(&c.id).to_string(), s, cm, ct)),
            NodeKind::Group => flat_pieces(c, &cm, ct, nm, out, roles),
            NodeKind::Empty => {}
        }
    }
}

/// The symbols the tabs' options (leg poses, arm poses) bring for a pose piece, besides the base's.
fn pose_symbols(pack: &Pack, path: &str) -> std::collections::BTreeSet<u32> {
    symbols_in(pack, pack.tabs.iter().flat_map(|t| t.options.iter().flatten()), path)
}

/// The symbols these edits can show at a path, over every frame of the clips above it.
fn symbols_in<'a>(pack: &Pack, ops: impl Iterator<Item = &'a Op>, path: &str) -> std::collections::BTreeSet<u32> {
    fn down(pack: &Pack, n: &RigNode, segs: &[&str], out: &mut std::collections::BTreeSet<u32>) {
        let Some((first, rest)) = segs.split_first() else {
            out.extend(n.sprite);
            return;
        };
        if let Some(c) = n.children.iter().find(|c| c.id == *first) {
            down(pack, c, rest, out);
        }
        if let Some(d) = n.sprite.and_then(|i| pack.sprites.get(i as usize)) {
            frames(pack, d, segs, out);
        }
    }
    fn frames(pack: &Pack, d: &uki_format::SpriteDef, segs: &[&str], out: &mut std::collections::BTreeSet<u32>) {
        let mut seen = std::collections::BTreeSet::new();
        for f in d.frames.iter().flatten().filter(|f| f.id == segs[0]) {
            if let SlotArt::Sprite(i) = f.art {
                if !seen.insert(i) {
                    continue;
                }
                if segs.len() == 1 {
                    out.insert(i);
                } else if let Some(d) = pack.sprites.get(i as usize) {
                    frames(pack, d, &segs[1..], out);
                }
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    for op in ops {
        let (Op::Replace { path: p, .. } | Op::Children { path: p, .. }) = op else { continue };
        let Some(rest) = path.strip_prefix(p.as_str()).filter(|r| r.is_empty() || r.starts_with('/')) else { continue };
        let segs: Vec<&str> = rest.split('/').filter(|x| !x.is_empty()).collect();
        match op {
            Op::Replace { node, .. } => down(pack, node, &segs, &mut out),
            Op::Children { list, .. } if !segs.is_empty() => {
                for c in list {
                    if let ChildRef::New(n) = c {
                        if n.id == segs[0] {
                            down(pack, n, &segs[1..], &mut out);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The slots an option's edits bring in, with their rig paths: every sprite (frames), and per edit root one part
/// holding all its single pieces (a hairstyle is one part, however Kisekae grouped its pieces).
fn slots_of(pack: &Pack, ops: &[Op]) -> Vec<Slot> {
    fn sprites(pack: &Pack, n: &RigNode, path: &str, out: &mut Vec<Slot>) {
        if let Some(s) = n.sprite.and_then(|s| pack.sprites.get(s as usize)) {
            let mut pieces: Vec<String> = s.frames.iter().flatten().filter(|f| match f.art { SlotArt::Shape(_) => true, SlotArt::Sprite(i) => art_sprite(pack, &f.id, i), SlotArt::Empty => false }).map(|f| f.id.clone()).collect();
            pieces.sort();
            pieces.dedup();
            // a mask sprite (`maskMc`, `senMask`) clips the art: not a part to draw
            if !pieces.is_empty() && !in_mask(pack, path) {
                out.push(Slot { path: path.to_string(), frames: s.frames.len(), frame: frame_of(pack, n), pieces });
            }
            // nested sprites named by a role are art of this part, not parts of their own
            let roles = &pack.piece_roles;
            let _ = roles;
            // an item's own clip comes without children (the timeline puts them in when drawn): its nested clips
            // from its frames, each once (a horn: a clip per head turn, holding the horn's drawing)
            let mut kids: Vec<RigNode> = Vec::new();
            // (or only with recorded copies of its drawing, no clips: the clips are what draws)
            let from_frames = !n.children.iter().any(has_sprite);
            if from_frames {
                for slot in s.frames.iter().flatten() {
                    if let SlotArt::Sprite(i) = slot.art {
                        if !kids.iter().any(|k| k.id == slot.id) {
                            kids.push(RigNode { id: slot.id.clone(), kind: NodeKind::Group, depth: slot.depth, props: Default::default(), children: Vec::new(), sprite: Some(i) });
                        }
                    }
                }
            }
            let list: &[RigNode] = if from_frames { &kids } else { &n.children };
            for c in list.iter().filter(|c| has_sprite(c) && !c.sprite.is_some_and(|i| art_sprite(pack, &c.id, i))) {
                sprites(pack, c, &format!("{path}/{}", c.id), out);
            }
            return;
        }
        // a group holding plain pieces beside its nested clips (a hairstyle's colour pieces next to its highlight
        // clips): its pieces are a part of their own
        if n.children.iter().any(has_sprite) {
            let mut v = Vec::new();
            flat_pieces(n, &Affine::IDENTITY, None, None, &mut v, &pack.piece_roles);
            let mut names: Vec<String> = v.into_iter().map(|x| x.0).collect();
            names.dedup();
            let last = path.rsplit('/').next().unwrap_or(path);
            if !names.is_empty() && !mask_name(last) && !out.iter().any(|s| s.path == path) {
                out.push(Slot { path: path.to_string(), frames: 1, frame: 0, pieces: names });
            }
        }
        for c in n.children.iter().filter(|c| has_sprite(c)) {
            sprites(pack, c, &format!("{path}/{}", c.id), out);
        }
    }
    let piece_names = |root: &RigNode| {
        let mut v = Vec::new();
        flat_pieces(root, &Affine::IDENTITY, None, None, &mut v, &pack.piece_roles);
        let mut names: Vec<String> = v.into_iter().map(|x| x.0).collect();
        names.dedup();
        names
    };
    // a node made of placed groups only (two wings, each moved by its own rules; a wing of two halves): each group
    // that holds pieces is a part of its own, so writing art back keeps the groups the rules move
    let group_slots = |node: &RigNode, path: &str, out: &mut Vec<Slot>| {
        fn walk(pack: &Pack, n: &RigNode, path: &str, out: &mut Vec<Slot>, names: &dyn Fn(&RigNode) -> Vec<String>) {
            let roles = &pack.piece_roles;
            let groups = !n.children.is_empty() && n.children.iter().all(|c| {
                c.kind == NodeKind::Group && !has_sprite(c) && roles.slot_of(&c.id).is_none() && !roles.is_line(&c.id) && !mask_name(&c.id) && !c.children.is_empty()
            });
            if groups {
                for c in &n.children {
                    walk(pack, c, &format!("{path}/{}", c.id), out, names);
                }
                return;
            }
            let v = names(n);
            if !v.is_empty() {
                out.push(Slot { path: path.to_string(), frames: 1, frame: 0, pieces: v });
            }
        }
        walk(pack, node, path, out, &piece_names);
    };
    let mut out = Vec::new();
    for op in ops {
        match op {
            Op::Replace { path, node } => {
                if node.sprite.is_none() {
                    group_slots(node, path, &mut out);
                }
                sprites(pack, node, path, &mut out);
            }
            // an item that only picks a frame of the base's clip (a shoe top: a frame of the leg's boot clip): that
            // frame is the item's part
            Op::Set { path, props, keep } if keep & uki_format::Keep::FRAME == 0 && props.frame >= 1 => {
                let other = ops.iter().any(|o| matches!(o, Op::Children { path: p, .. } | Op::Replace { path: p, .. } if p == path || path.starts_with(&format!("{p}/"))));
                let def = pack.base.find(path).and_then(|n| n.sprite).and_then(|i| pack.sprites.get(i as usize));
                if let (false, Some(d)) = (other, def) {
                    let drawn = |d: &uki_format::SpriteDef| -> Vec<String> {
                        d.frames.get(props.frame as usize - 1).into_iter().flatten()
                            .filter(|f| f.clip_depth == 0 && !mask_name(&f.id) && match f.art { SlotArt::Shape(_) => true, SlotArt::Sprite(i) => art_sprite(pack, &f.id, i), SlotArt::Empty => false })
                            .map(|f| f.id.clone()).collect()
                    };
                    let mut pieces = drawn(d);
                    // blank in the base's symbol, drawn in a pose's own one (a shoe's under part in one leg pose)
                    if pieces.is_empty() && pack.pose_pieces.iter().any(|pp| pp == path) {
                        pieces = pose_symbols(pack, path).into_iter().filter_map(|i| pack.sprites.get(i as usize)).flat_map(drawn).collect();
                    }
                    pieces.sort();
                    pieces.dedup();
                    if !pieces.is_empty() && !out.iter().any(|s: &Slot| s.path == *path) {
                        out.push(Slot { path: path.clone(), frames: 1, frame: props.frame, pieces });
                    }
                }
            }
            Op::Children { path, list } => {
                let kids: Vec<RigNode> = list.iter().filter_map(|c| match c {
                    ChildRef::New(n) => Some(n.clone()),
                    _ => None,
                }).collect();
                let holder = RigNode { id: String::new(), kind: NodeKind::Group, depth: 0, props: Props::default(), children: kids, sprite: None };
                group_slots(&holder, path, &mut out);
                for c in holder.children.iter().filter(|c| has_sprite(c)) {
                    sprites(pack, c, &format!("{path}/{}", c.id), &mut out);
                }
            }
            _ => {}
        }
    }
    // a mask (or anything inside one) clips the art: not a part to draw
    out.retain(|s| !in_mask(pack, &s.path));
    out
}

/// The template of tab `ti`: its items grouped by slots and frame counts. Options without art are left out.
pub fn template(pack: &Pack, ti: usize) -> Template {
    let mut kinds: Vec<Kind> = Vec::new();
    for o in 0..crate::family::option_count(pack, ti) {
        let slots = option_ops(pack, ti, o as u32).map(|ops| slots_of(pack, &ops)).unwrap_or_default();
        if slots.is_empty() {
            continue;
        }
        let key = |s: &[Slot]| s.iter().map(|x| (x.path.clone(), x.frames)).collect::<Vec<_>>();
        match kinds.iter_mut().find(|k| key(&k.slots) == key(&slots)) {
            Some(k) => k.items.push(o as u32),
            None => kinds.push(Kind { items: vec![o as u32], source: o as u32, slots }),
        }
    }
    kinds.sort_by_key(|k| std::cmp::Reverse(k.items.len()));
    let shared = crate::shared::slots(pack, ti);
    kinds.iter_mut().for_each(|k| k.slots.extend(shared.iter().cloned()));
    let tab = crate::family::tab_name(pack, ti);
    kinds.iter_mut().for_each(|k| add_item_clips(pack, &tab, &mut k.slots));
    let color_slots = pack.tabs.get(ti).map_or(3, |t| t.color_slots);
    Template { tab, color_slots, kinds }
}

/// The slots of one option.
/// An item made from a template has its source's slots (its own frames may all be empty yet).
/// An option's edits. One that keeps the base character's own art (KKL's first mouth, plain brows: no edits of
/// their own) gets that art as edits, at the places the tab's other options draw, so it is edited like the rest
/// (written back, the item carries a copy; drawn, it is the same picture).
pub fn option_ops(pack: &Pack, ti: usize, option: u32) -> Option<Vec<Op>> {
    if let Some(fi) = crate::family::family_of(ti) {
        return crate::family::family_ops(pack.accessories.get(fi)?, option);
    }
    let tab = &pack.tabs[ti];
    let ops = tab.options.get(option as usize)?;
    // a tab not worn by default draws its default option worn from `show` (the engine never reads that option's
    // own edits then): a skirt's, bra's or eyelashes' first item
    let ops = if shows_default(tab, option) { &tab.show } else { ops };
    if !slots_of(pack, ops).is_empty() {
        return Some(ops.clone());
    }
    let mut base: Vec<Op> = Vec::new();
    // parts the option holds itself (a new item with nothing drawn yet: its empty copies) keep their own art
    let mut own = ops.clone();
    for o in &tab.options {
        for op in o {
            let path = match op {
                Op::Children { path, .. } | Op::Replace { path, .. } => path,
                _ => continue,
            };
            if base.iter().any(|b| matches!(b, Op::Children { path: p, .. } | Op::Replace { path: p, .. } if p == path)) {
                continue;
            }
            if slots_of(pack, std::slice::from_ref(op)).is_empty() || own.iter().any(|b| matches!(b, Op::Children { path: p, .. } | Op::Replace { path: p, .. } if p == path)) || node_in(&mut own, path).is_some() {
                continue;
            }
            let Some(n) = pack.base.find(path) else { continue };
            base.push(match op {
                Op::Children { .. } => Op::Children { path: path.clone(), list: n.children.iter().cloned().map(ChildRef::New).collect() },
                _ => Op::Replace { path: path.clone(), node: n.clone() },
            });
        }
    }
    // a rule that shows a frame of a base clip by this tab's option (a shoe top: `shown` on the leg's boot clip)
    if base.is_empty() {
        let mut picks: Vec<Op> = Vec::new();
        for r in pack.option_sets.iter().filter(|r| r.tab == tab.name && r.field == "shown" && r.setting.is_none() && r.col_var.is_none() && r.expr.is_none()) {
            let Some(v) = r.table.get(option as usize).map(|v| v * r.scale + r.base) else { continue };
            if v >= 1.0 && pack.base.find(&r.path).is_some_and(|n| n.sprite.is_some()) {
                picks.push(Op::Set { path: r.path.clone(), props: Props { frame: v as u16, ..Default::default() }, keep: uki_format::Keep::ALL & !uki_format::Keep::FRAME });
            }
        }
        if !picks.is_empty() && !slots_of(pack, &picks).is_empty() {
            let mut out = ops.clone();
            out.extend(picks);
            return Some(out);
        }
    }
    if base.is_empty() || slots_of(pack, &base).is_empty() {
        return Some(ops.clone());
    }
    base.extend(ops.iter().cloned());
    Some(base)
}

/// The default option of a tab not worn by default: drawn worn from the tab's `show` edits.
fn shows_default(tab: &uki_format::Tab, option: u32) -> bool {
    option == tab.default && !tab.worn && !tab.show.is_empty()
}

/// Whether the option's own drawing holds the slot (an item made from another lists its source's slots, also those it
/// does not draw).
pub fn draws_slot(pack: &Pack, ti: usize, option: u32, slot: &str) -> bool {
    option_ops(pack, ti, option).is_some_and(|ops| slots_of(pack, &ops).iter().any(|s| s.path == slot))
}

pub fn item_slots(pack: &Pack, ti: usize, option: u32) -> Vec<Slot> {
    let name = &crate::family::tab_name(pack, ti);
    // (the tab's first item is drawn by other means: it cannot hold a part of another tab)
    let first = pack.tabs.get(ti).is_some_and(|t| t.default == option);
    let option = pack.stack.rule_as.iter().find(|(t, o, _)| t == name && *o == option).map_or(option, |x| x.2);
    let mut slots = option_ops(pack, ti, option).map(|ops| slots_of(pack, &ops)).unwrap_or_default();
    // parts of another tab this item can draw (a glove's hand)
    if !slots.is_empty() && !first {
        slots.extend(crate::shared::slots(pack, ti));
    }
    add_item_clips(pack, name, &mut slots);
    slots
}

/// Clips the rules drive by frame, whose drawings belong to the tab's item (`Stack::item_clips`: the penis and the
/// balls, where one clip holds every shape and foreskin drawing and the rules work out the frame). The clip's own
/// frames are the part's, in place of the one frame the recording happened to catch.
pub(crate) fn add_item_clips(pack: &Pack, tab: &str, slots: &mut Vec<Slot>) {
    // nothing nested in an item clip is a part of anyone's: the clip's own frames are the drawings, and the
    // recording caught the nested clip of one frame only (the foreskin tab's `peni`, one of 51 drawings)
    for c in &pack.stack.item_clips {
        let under = format!("{}/", c.path);
        slots.retain(|s| !s.path.starts_with(&under));
    }
    for clip in pack.stack.item_clips.iter().filter(|c| c.tab == tab) {
        let Some(node) = pack.base.find(&clip.path) else { continue };
        let Some(def) = node.sprite.and_then(|i| pack.sprites.get(i as usize)) else { continue };
        // the piece names the whole clip draws, frame by frame, as the editor gets them (`frame_pieces_shown`)
        let mut pieces: Vec<String> = Vec::new();
        for fr in &def.frames {
            let mut out = Vec::new();
            flat(pack, fr, &Affine::IDENTITY, None, None, &mut out, 0);
            pieces.extend(out.into_iter().map(|x| x.0));
        }
        pieces.sort();
        pieces.dedup();
        if pieces.is_empty() {
            continue;
        }
        slots.retain(|s| s.path != clip.path);
        slots.push(Slot { path: clip.path.clone(), frames: def.frames.len(), frame: frame_of(pack, node), pieces });
    }
}

/// Whether the path is one of the tab's `Stack::item_clips`: a clip the rules drive whose every frame is a drawing
/// of this tab's item (the item owns the whole clip, nested clips included).
pub(crate) fn is_item_clip(pack: &Pack, tab: &str, slot: &str) -> bool {
    pack.stack.item_clips.iter().any(|c| c.tab == tab && c.path == slot)
}

/// New art for an item made from a template: per slot path, per frame (1-based), the pieces (shapes already in
/// `pack.shapes`, with their names and placement in the slot).
pub type SlotArtMap = BTreeMap<String, BTreeMap<u16, Vec<(String, u32, Affine)>>>;

/// The art files of an item's parts, as `items.json` lists them: part -> frame number -> file.
pub(crate) type SlotFiles = BTreeMap<String, BTreeMap<String, String>>;

/// Find a node in a list of edits by its rig path.
fn node_in<'a>(ops: &'a mut [Op], path: &str) -> Option<&'a mut RigNode> {
    for op in ops.iter_mut() {
        match op {
            Op::Replace { path: p, node } => {
                if path == p {
                    return Some(node);
                }
                if let Some(rest) = path.strip_prefix(&format!("{p}/")) {
                    if let Some(n) = node.find_mut(rest) {
                        return Some(n);
                    }
                }
            }
            Op::Children { path: p, list } => {
                if let Some(rest) = path.strip_prefix(&format!("{p}/")) {
                    let (first, more) = rest.split_once('/').map_or((rest, None), |(a, b)| (a, Some(b)));
                    for c in list.iter_mut() {
                        if let ChildRef::New(n) = c {
                            if n.id == first {
                                return match more {
                                    None => Some(n),
                                    Some(m) => n.find_mut(m),
                                };
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// A part inside an item's clip that only the clip's frames place (no recorded node: a pocket's trim, a brow's
/// crease): the nearest recorded node above it that holds a clip, and the clips from there down to it.
fn frame_chain(pack: &Pack, ops: &mut [Op], path: &str) -> Option<(String, Vec<u32>)> {
    let segs: Vec<&str> = path.split('/').collect();
    for k in (1..segs.len()).rev() {
        let anc = segs[..k].join("/");
        let Some(mut sp) = node_in(ops, &anc).and_then(|n| n.sprite) else { continue };
        let mut chain = Vec::new();
        for seg in &segs[k..] {
            let d = pack.sprites.get(sp as usize)?;
            sp = d.frames.iter().flatten().find_map(|f| match f.art {
                SlotArt::Sprite(i) if f.id == *seg => Some(i),
                _ => None,
            })?;
            chain.push(sp);
        }
        return Some((anc, chain));
    }
    None
}

/// A part an item saved through copies of the clips above it (the nearest recorded one holds an item copy,
/// `…+item`): read from those copies, which hold the saved art. Its recorded node, if any, still holds the source's
/// pieces (the engine builds the part from the clips). None for any other part.
fn saved_chain(pack: &Pack, ops: &mut [Op], path: &str) -> Option<RigNode> {
    if node_in(ops, path).is_some_and(|n| n.sprite.is_some()) {
        return None;
    }
    let (anc, chain) = frame_chain(pack, ops, path)?;
    let top = node_in(ops, &anc)?.sprite?;
    pack.sprites.get(top as usize).filter(|d| d.name.ends_with("+item"))?;
    let mut n = chain_node(path, &chain);
    // the frame the recorded node shows, if there is one (else the first)
    if let Some(r) = node_in(ops, path) {
        let r = r.clone();
        let mut probe = r.clone();
        probe.sprite = chain.last().copied();
        n.props.frame = if r.props.frame >= 1 { r.props.frame } else { frame_of(pack, &probe) };
    }
    Some(n)
}

/// Such a part as a node of its own (its clip, at its first frame), for reading its art.
fn chain_node(path: &str, chain: &[u32]) -> RigNode {
    let id = path.rsplit('/').next().unwrap_or(path).to_string();
    RigNode { id, kind: NodeKind::Group, depth: 0, props: Props { frame: 1, ..Default::default() }, children: Vec::new(), sprite: chain.last().copied() }
}

/// A clip copied for an item (`si` -> `ni`): the clips above `path` that place it name the copy.
/// Returns true when a sprite above the part that the item's edits do not hold places `si` in its frames (a collar
/// piece the shirt-option clip picks by the tab's rule): the engine rebuilds the part from that clip, so only a
/// sprite swap shows the copy.
fn retarget_up(pack: &mut Pack, ops: &mut [Op], own: &mut Vec<u32>, path: &str, si: u32, ni: u32) -> bool {
    let mut up = path.to_string();
    while let Some((parent, _)) = up.rsplit_once('/') {
        up = parent.to_string();
        let Some(pn) = node_in(ops, &up) else {
            return pack.base.find(&up).and_then(|n| n.sprite).and_then(|ps| pack.sprites.get(ps as usize))
                .is_some_and(|d| d.frames.iter().flatten().any(|fr| fr.art == SlotArt::Sprite(si)));
        };
        let Some(ps) = pn.sprite else { continue };
        let mut pd = pack.sprites[ps as usize].clone();
        let mut hit = false;
        for fr in pd.frames.iter_mut().flatten() {
            if fr.art == SlotArt::Sprite(si) {
                fr.art = SlotArt::Sprite(ni);
                hit = true;
            }
        }
        if hit {
            if own.contains(&ps) {
                pack.sprites[ps as usize] = pd;
            } else {
                pd.name = format!("{}+item", pd.name);
                let pi = pack.sprites.len() as u32;
                pack.sprites.push(pd);
                own.push(pi);
                pn.sprite = Some(pi);
            }
            let zero = pn.props.frame == 0;
            let pf = frame_of(pack, pn);
            relayout(pn, pf, pack);
            if zero {
                pn.props.frame = 0;
            }
        }
    }
    false
}

/// Lay a sprite node's children out from `frame` after its art changed: art pieces (plain shapes and role-named
/// sprites) come fresh from the frame; every other child (masks, nested parts) is kept as it was, by name (its own
/// recorded children included), so nested parts stay where later edits find them.
fn relayout(node: &mut RigNode, frame: u16, pack: &Pack) {
    let Some(def) = node.sprite.and_then(|i| pack.sprites.get(i as usize)) else { return };
    let Some(slots) = def.frames.get(frame.max(1) as usize - 1) else { return };
    let art = |f: &FrameSlot| f.clip_depth == 0 && !mask_name(&f.id) && match f.art {
        SlotArt::Shape(_) => true,
        SlotArt::Sprite(i) => art_sprite(pack, &f.id, i),
        SlotArt::Empty => false,
    };
    let mut old = std::mem::take(&mut node.children);
    let mut kids = Vec::new();
    for f in slots {
        let keep = if art(f) { None } else { old.iter().position(|c| c.id == f.id) };
        match keep {
            Some(j) => {
                let mut c = old.remove(j);
                c.props.transform = f.transform;
                c.props.clip_depth = f.clip_depth;
                c.depth = f.depth;
                // a child recorded as plain pieces stays so (marking its sprite would list it as a part of its own)
                if let (SlotArt::Sprite(i), true) = (&f.art, c.sprite.is_some()) {
                    c.sprite = Some(*i);
                }
                kids.push(c);
            }
            None => kids.push(uki_format::instantiate(f, &pack.sprites)),
        }
    }
    kids.extend(old.into_iter().filter(|c| c.depth >= 16384));
    node.children = kids;
    node.props.frame = frame.max(1);
}

/// The parent's `Children` list holding single pieces for a slot path (hairstyles).
fn pieces_list<'a>(ops: &'a mut [Op], path: &str) -> Option<&'a mut Vec<ChildRef>> {
    ops.iter_mut().find_map(|op| match op {
        Op::Children { path: p, list } if p == path => Some(list),
        _ => None,
    })
}

fn piece_node(id: &str, shape: u32, m: Affine, depth: i32) -> RigNode {
    RigNode { id: id.to_string(), kind: NodeKind::Shape(shape), depth, props: Props { transform: m, ..Props::default() }, children: Vec::new(), sprite: None }
}

/// Build an item in tab `ti` from option `source` (copied whole: edits, colours, settings, variants), with the
/// slots in `art` drawn anew. `scratch`: every frame of every template slot is the new art (frames not drawn take the
/// nearest drawn frame; a slot with no art at all is left empty); otherwise frames not drawn stay the source's.
/// Goes in as a new option, or in place of option `replace`. Returns the option.
pub fn put_slots_item(pack: &mut Pack, ti: usize, source: u32, art: &SlotArtMap, scratch: bool, replace: Option<u32>) -> Result<u32, String> {
    let art = &own_lines(pack, ti, source, art);
    if let Some(fi) = crate::family::family_of(ti) {
        // a family's default colours can have gaps (that slot keeps the art's own colours), a tab's cannot: an item
        // made from another keeps its source's as they are
        let colors = pack.accessories.get(fi).and_then(|f| f.default_colors.get(source as usize)).cloned();
        let option = crate::family::with_tab(pack, ti, |pack, ti| put_slots_item_tab(pack, ti, source, art, scratch, replace))?;
        if !scratch {
            let list = &mut pack.accessories[fi].default_colors;
            if list.len() > option as usize || colors.is_some() {
                list.resize(list.len().max(option as usize + 1), vec![None; 3]);
                // (colours past the source's are the art's own)
                let mut new = colors.unwrap_or_default();
                new.resize(new.len().max(3), None);
                new.extend(list[option as usize].iter().skip(new.len()).copied().collect::<Vec<_>>());
                list[option as usize] = new;
            }
        }
        return Ok(option);
    }
    if pack.stack.shared_parts.is_empty() {
        let art = &if scratch { stand_ins(pack, ti, source, art) } else { art.clone() };
        let option = put_slots_item_tab(pack, ti, source, art, scratch, replace)?;
        count_colors(pack, ti, source, option, art);
        return Ok(option);
    }
    // parts of another tab the item draws (a glove's hand) are stored per option of that tab, after the item itself
    let (own, shared) = crate::shared::split(pack, ti, art);
    if !shared.is_empty() && pack.tabs.get(ti).is_some_and(|t| replace == Some(t.default)) {
        return Err("this tab's first item cannot draw this part: make a new item from it".into());
    }
    let own = if scratch { stand_ins(pack, ti, source, &own) } else { own };
    let option = put_slots_item_tab(pack, ti, source, &own, scratch, replace)?;
    if pack.tabs.get(ti).is_some_and(|t| pack.stack.shared_parts.iter().any(|p| p.tab == t.name)) {
        crate::shared::put(pack, ti, option, &shared, scratch)?;
    }
    count_colors(pack, ti, source, option, art);
    Ok(option)
}

/// A scratch item's art with stand-ins for the drawings it lacks: a part KKL draws with a symbol of its own per pose or
/// length (a shirt's torso) shows, at a symbol the item has no art for, the item's drawing that needs the least
/// stretching, fitted from the source's drawing there to the source's drawing here. Art the item has is never touched; a part
/// it does not draw at all is blank at every symbol.
fn stand_ins(pack: &Pack, ti: usize, source: u32, art: &SlotArtMap) -> SlotArtMap {
    type Pieces = Vec<(String, u32, Affine)>;
    let mut out = art.clone();
    let Some(mut ops) = option_ops(pack, ti, source) else { return out };
    let mut by_name: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    for (i, d) in pack.sprites.iter().enumerate() {
        by_name.entry(d.name.as_str()).or_insert(i as u32);
    }
    for slot in slots_of(pack, &ops) {
        let path = &slot.path;
        let own = own_symbol(pack, &mut ops, path);
        let mut symbols = symbols_in(pack, ops.iter(), path);
        if pack.pose_pieces.iter().any(|p| p == path) {
            symbols.extend(pose_symbols(pack, path));
        }
        // (keys name a symbol by its name: the first of that name; copies made for other items are not the game's)
        symbols.retain(|&i| Some(i) != own && pack.sprites.get(i as usize).is_some_and(|d| !d.name.ends_with("+item") && by_name.get(d.name.as_str()) == Some(&i)));
        // the box of the source's drawing: of its own symbol (None) or another, at a frame
        let source_box = |symbol: Option<u32>, frame: u16| -> Option<[f32; 4]> {
            let pieces = match symbol {
                None => frame_pieces(pack, ti, source, path, frame).ok()?,
                Some(i) => {
                    let mine: Vec<FrameSlot> = pack.sprites[i as usize].frames.get(frame.max(1) as usize - 1)?.iter()
                        .filter(|x| match x.art { SlotArt::Sprite(i) => art_sprite(pack, &x.id, i), _ => true }).cloned().collect();
                    let mut v = Vec::new();
                    flat(pack, &mine, &Affine::IDENTITY, None, None, &mut v, 0);
                    v
                }
            };
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for (_, shape, m, _) in pieces {
                let Some([x0, y0, x1, y1]) = pack.shapes.get(shape as usize).and_then(|a| a.bounds()) else { continue };
                for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                    let (x, y) = m.apply(x, y);
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            }
            (b[0] <= b[2]).then_some(b)
        };
        // a part with one drawing, saved under frame 1 although the source shows it at another frame (1 is blank there:
        // KKL's "off"): it is meant for the frame shown
        let mut art = std::borrow::Cow::Borrowed(art);
        if slot.frames == 1 && slot.frame > 1 {
            let keys: Vec<String> = art.iter().filter(|(k, f)| (*k == path || k.strip_prefix(path.as_str()).is_some_and(|r| r.starts_with('@'))) && f.len() == 1 && f.contains_key(&1)).map(|x| x.0.clone()).collect();
            for k in keys {
                let symbol = k.split_once('@').and_then(|x| by_name.get(x.1).copied());
                if (k.contains('@') && symbol.is_none()) || source_box(symbol, 1).is_some() {
                    continue;
                }
                if let Some(a) = art.to_mut().get_mut(&k).and_then(|f| f.remove(&1)) {
                    art.to_mut().entry(k.clone()).or_default().insert(slot.frame, a.clone());
                    out.insert(k, [(slot.frame, a)].into_iter().collect());
                }
            }
        }
        let art = &*art;
        // the item's drawings of this part, each with the box of the source's drawing it replaces
        let mut have: Vec<([f32; 4], &Pieces)> = Vec::new();
        for (key, frames) in art {
            let symbol = match key.strip_prefix(path.as_str()) {
                Some("") => None,
                Some(rest) => match rest.strip_prefix('@').and_then(|n| by_name.get(n)) {
                    Some(i) => Some(*i),
                    None => continue,
                },
                None => continue,
            };
            have.extend(frames.iter().filter_map(|(f, a)| Some((source_box(symbol, *f)?, a))));
        }
        let drawn = art.keys().any(|k| k == path || k.strip_prefix(path.as_str()).is_some_and(|r| r.starts_with('@')));
        if drawn && have.is_empty() {
            continue;
        }
        let stand_in = |symbol: Option<u32>, frame: u16| -> Pieces {
            let Some(to) = source_box(symbol, frame) else { return Vec::new() };
            let ratio = |a: f32, b: f32| if a > 0.01 && b > 0.01 { b / a } else { 1.0 };
            let fit = |from: &[f32; 4]| (ratio(from[2] - from[0], to[2] - to[0]), ratio(from[3] - from[1], to[3] - to[1]));
            let cost = |from: &[f32; 4]| { let (x, y) = fit(from); x.ln().abs() + y.ln().abs() };
            let Some((from, a)) = have.iter().min_by(|a, b| cost(&a.0).total_cmp(&cost(&b.0))) else { return Vec::new() };
            let (sx, sy) = fit(from);
            let m = Affine([sx, 0.0, 0.0, sy, to[0] - from[0] * sx, to[1] - from[1] * sy]);
            a.iter().map(|(id, shape, t)| (id.clone(), *shape, t.then(&m))).collect()
        };
        if drawn && !art.contains_key(path) {
            out.insert(path.clone(), (1..=slot.frames.max(1) as u16).map(|f| (f, stand_in(None, f))).collect());
        }
        for i in symbols {
            let def = &pack.sprites[i as usize];
            let mine = out.entry(format!("{path}@{}", def.name)).or_default();
            for f in 1..=def.frames.len() as u16 {
                if !mine.contains_key(&f) {
                    mine.insert(f, stand_in(Some(i), f));
                }
            }
        }
    }
    out
}

/// The art with its line pieces named so that no rule meant for the source's own line takes them. The pack's rules name
/// pieces by path (KKL cuts the hips' `sen`, an outline only its second frame has, to the thigh): a line of that name
/// in a frame where the source has none is another line, and vanished.
fn own_lines(pack: &Pack, ti: usize, source: u32, art: &SlotArtMap) -> SlotArtMap {
    let mut out = art.clone();
    for (slot, frames) in &mut out {
        let path = slot.split_once('@').map_or(slot.as_str(), |x| x.0).to_string();
        for (f, pieces) in frames.iter_mut() {
            for i in 0..pieces.len() {
                let id = pieces[i].0.clone();
                if !pack.piece_roles.is_line(&id) || !pack.option_sets.iter().any(|r| r.path == format!("{path}/{id}")) {
                    continue;
                }
                if frame_pieces(pack, ti, source, &path, *f).is_ok_and(|p| p.iter().any(|x| x.0 == id)) {
                    continue;
                }
                let free = (1..).map(|k| format!("{id}_{k}")).find(|n| !pieces.iter().any(|p| p.0 == *n) && !pack.option_sets.iter().any(|r| r.path == format!("{path}/{n}")));
                pieces[i].0 = free.expect("a free name");
            }
        }
    }
    out
}

/// The colour the art itself is drawn in for a colour slot: its first piece of that slot (a gradient's first stop).
fn art_color(pack: &Pack, art: &SlotArtMap, slot: usize) -> Option<uki_format::art::Rgba> {
    use uki_format::art::{Node, Paint};
    art.values().flat_map(|f| f.values()).flatten()
        .filter(|(name, ..)| pack.piece_roles.item_slot(name) == Some((slot as u8, false)))
        .find_map(|(_, shape, _)| match pack.shapes.get(*shape as usize)?.root.children.first()? {
            Node::Shape { paint: Paint::Solid(c), .. } => Some(*c),
            Node::Shape { paint: Paint::Linear { stops, .. } | Paint::Radial { stops, .. }, .. } => stops.first().map(|s| s.1),
            _ => None,
        })
        .map(|c| uki_format::art::Rgba(c.0, c.1, c.2, 255))
}

/// An item drawn in a colour its source does not have (`fill3` on a two-colour glove) has that colour. A slot past the
/// source's count that the source's own pieces name stays as it is: KKL leaves those in their art colour.
fn count_colors(pack: &mut Pack, ti: usize, source: u32, option: u32, art: &SlotArtMap) {
    let Some(tab) = pack.tabs.get(ti) else { return };
    let Some(&have) = tab.slot_count.get(option as usize) else { return };
    let uncoloured: Vec<u8> = tab.bindings.get(source as usize).into_iter().flatten().filter(|b| b.source.is_none() && b.slot >= have).map(|b| b.slot).collect();
    let drawn = art.values().flat_map(|f| f.values()).flatten()
        .filter_map(|(name, ..)| pack.piece_roles.item_slot(name))
        .map(|d| d.0).filter(|d| !uncoloured.contains(d)).max();
    if let Some(n) = drawn.map(|d| d + 1).filter(|n| *n > have) {
        pack.tabs[ti].slot_count[option as usize] = n;
    }
}

fn put_slots_item_tab(pack: &mut Pack, ti: usize, source: u32, art: &SlotArtMap, scratch: bool, replace: Option<u32>) -> Result<u32, String> {
    let tab = &pack.tabs[ti];
    let src = source as usize;
    let tab_name = crate::family::tab_name(pack, ti);
    let mut ops = option_ops(pack, ti, source).ok_or_else(|| format!("no option {source} in {}", tab.name))?;
    let mut slots = slots_of(pack, &ops);
    add_item_clips(pack, &tab_name, &mut slots);
    for name in art.keys() {
        // `path@sprite`: the art of a pose's own symbol of the part (named by its sprite)
        let name = &name.split_once('@').map_or(name.clone(), |(p, _)| p.to_string());
        if !slots.iter().any(|s| &s.path == name) {
            return Err(format!("{name}: not a slot of {} option {source}", tab.name));
        }
    }
    let mut bindings = tab.bindings.get(src).cloned().unwrap_or_default();
    // the source's default colours: stored ones, else the tints its recording left on its bound pieces (KKL items
    // keep their colours that way; new art has no recorded tints)
    let mut defaults: Vec<uki_format::art::Rgba> = tab.default_colors.get(src).cloned().unwrap_or_default();
    let drawn = art.values().flat_map(|f| f.values()).flatten().filter_map(|(name, ..)| pack.piece_roles.item_slot(name)).map(|s| s.0 as usize + 1);
    let count = drawn.chain(bindings.iter().filter(|b| b.source.is_none()).map(|b| b.slot as usize + 1)).max().unwrap_or(0).max(3);
    let mut found: uki_format::Colors = vec![None; count];
    {
        let mut probe = ops.clone();
        for b in bindings.iter().filter(|b| b.shade.is_none() && b.source.is_none()) {
            if found[b.slot as usize].is_some() {
                continue;
            }
            if let Some(t) = node_in(&mut probe, &b.path).and_then(|n| n.props.tint).filter(|t| t.mult[..3].iter().all(|m| *m == 0.0)) {
                let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                found[b.slot as usize] = Some(uki_format::art::Rgba(c(t.add[0]), c(t.add[1]), c(t.add[2]), 255));
            }
        }
        for (i, f) in found.iter().enumerate() {
            if let Some(f) = f {
                if defaults.len() <= i {
                    defaults.resize(i + 1, *f);
                }
                if tab.default_colors.get(src).and_then(|d| d.get(i)).is_none() {
                    defaults[i] = *f;
                }
            }
        }
    }
    // an item drawn from scratch starts in the colours it is drawn in, not in its source's; so does a colour the
    // source does not have
    {
        let had = |i: usize| i < 3 || bindings.iter().any(|b| b.source.is_none() && b.slot as usize == i);
        for (i, f) in found.iter_mut().enumerate().filter(|(i, _)| scratch || !had(*i)) {
            if let Some(c) = art_color(pack, art, i) {
                *f = Some(c);
                if defaults.len() <= i {
                    defaults.resize(i + 1, c);
                }
                defaults[i] = c;
            }
        }
    }
    let roles = pack.piece_roles.clone();
    let shade = bindings.iter().find_map(|b| b.shade);
    // new colour pieces carry the tint a recording would leave (the item's colour; a shading piece its shade): the
    // engine reads an item's shown colour from such tints, for all its pieces of that colour (the other skirt half)
    // per colour slot: the shade table its shading pieces use (copied: the pack changes below)
    let slot_shades: Vec<Option<uki_format::Shade>> = (0..count).map(|k| {
        let si = bindings.iter().find(|b| b.slot as usize == k && b.shade.is_some()).and_then(|b| b.shade).or(shade)?;
        pack.shades.get(si as usize).cloned()
    }).collect();
    // colour-named pieces the source item leaves uncoloured (no binding on them or inside them: a shirt's chest
    // decoration keeps its art colours): written back, they stay so (no tint, no binding)
    let uncoloured: std::collections::HashSet<String> = {
        let mut probe = ops.clone();
        let mut out = std::collections::HashSet::new();
        for slot in &slots {
            let ids: Vec<String> = match node_in(&mut probe, &slot.path).and_then(|n| n.sprite).and_then(|i| pack.sprites.get(i as usize)) {
                Some(d) => d.frames.iter().flatten().map(|f| f.id.clone()).collect(),
                None => slot.pieces.clone(),
            };
            for id in ids.into_iter().filter(|id| roles.slot_of(id).is_some()) {
                let path = format!("{}/{id}", slot.path);
                if !bindings.iter().any(|b| b.path == path || b.path.starts_with(&format!("{path}/"))) {
                    out.insert(path);
                }
            }
        }
        out
    };
    let bound: Vec<ColorBinding> = bindings.clone();
    // pieces the source frames already hold keep their frame art's tint; the tints the recording left on the node's
    // pieces go back on them after the rebuild where the engine keeps them (see `survives`). Only new pieces get the
    // guessed tint.
    let mut recorded_tints: std::collections::HashMap<String, Vec<(String, Tint)>> = std::collections::HashMap::new();
    let existing: std::collections::HashMap<(String, u16), Option<Tint>> = {
        let mut probe = ops.clone();
        let mut out = std::collections::HashMap::new();
        for slot in &slots {
            let Some(n) = node_in(&mut probe, &slot.path) else { continue };
            if let Some(d) = n.sprite.and_then(|i| pack.sprites.get(i as usize)) {
                // a recorded piece keeps its tint in the engine unless a goto rule rebuilds the part from its timeline:
                // goto keeps only pieces that match the frame's own (same name, kind and symbol; Shirt 3's sailor
                // collar does not, so its recorded white never shows)
                // (a family's frame rules do the same on its copies: a belt's band by its `extra` setting)
                let goto = pack.option_sets.iter().any(|r| r.path == slot.path && r.field == "goto")
                    || pack.accessories.iter().any(|f| f.frame_rules.iter().filter(|r| !r.hide_only && (r.options.is_empty() || r.options.contains(&source))).any(|r| {
                        let root = crate::family::root(f);
                        r.paths.iter().any(|p| slot.path.strip_prefix(root.as_str()).and_then(|x| x.strip_prefix('/')) == Some(p.as_str()))
                    }));
                let frame_slots = d.frames.get(n.props.frame.max(1) as usize - 1);
                let survives = |c: &RigNode| !goto || frame_slots.and_then(|fs| fs.iter().find(|x| x.id == c.id)).is_some_and(|x| {
                    let fresh = uki_format::instantiate(x, &pack.sprites);
                    fresh.kind == c.kind && fresh.sprite == c.sprite
                });
                recorded_tints.insert(slot.path.clone(), n.children.iter().filter(|c| survives(c)).filter_map(|c| Some((c.id.clone(), c.props.tint?))).collect());
                for (k, fr) in d.frames.iter().enumerate() {
                    for f in fr {
                        out.insert((format!("{}/{}", slot.path, f.id), k as u16 + 1), f.tint);
                    }
                }
            }
        }
        out
    };
    let role_tint = |path: &str, id: &str, frame: u16| -> Option<Tint> {
        let full = format!("{path}/{id}");
        if uncoloured.contains(&full) {
            return None;
        }
        if let Some(t) = existing.get(&(full.clone(), frame.max(1))) {
            return *t;
        }
        // one of several the source's piece became on its way through a file (`color1_0` -> `color1_0`, `color1_0_1`...)
        if let Some((one, n)) = full.rsplit_once('_') {
            if n.bytes().all(|c| c.is_ascii_digit()) {
                if let Some(t) = existing.get(&(one.to_string(), frame.max(1))) {
                    return *t;
                }
            }
        }
        let (own, is_shade) = roles.item_slot(id)?;
        // a piece the source binds: the tint of its binding's slot; none when the colour comes from elsewhere (another
        // tab's slot, a formula)
        let k = match bound.iter().find(|b| b.path == full) {
            Some(b) if b.source.is_some() || b.slot_expr.is_some() => return None,
            Some(b) => b.slot as usize,
            None => own as usize,
        };
        let c = (*found.get(k)?)?;
        let rgb = if is_shade {
            slot_shades.get(k)?.as_ref()?.apply(c)
        } else {
            [c.0, c.1, c.2]
        };
        Some(Tint { mult: [0.0, 0.0, 0.0, 1.0], add: [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, 0.0] })
    };
    let mut own: Vec<u32> = Vec::new();
    // pose symbols redrawn: (the pose's sprite, the item's copy)
    let mut swaps: Vec<(u32, u32)> = Vec::new();
    let mut swap_paths: Vec<(u32, String)> = Vec::new();
    let mut posed_defs: Vec<(u32, uki_format::SpriteDef)> = Vec::new();
    // per art key of such a symbol: its colour-named pieces that keep their art's colours
    let mut posed_plain: std::collections::HashMap<String, std::collections::HashSet<String>> = std::collections::HashMap::new();
    // picked frames whose part is a clip inside them: (the base clip, its copy, frame, the inner clip's id, its copy)
    let mut nested_picks: Vec<(u32, uki_format::SpriteDef, u16, String, uki_format::SpriteDef)> = Vec::new();
    for slot in &slots {
        let given = art.get(&slot.path);
        let posed: Vec<(&str, &BTreeMap<u16, Vec<(String, u32, Affine)>>)> = art.iter()
            .filter_map(|(k, v)| Some((k.strip_prefix(&format!("{}@", slot.path))?, v))).collect();
        if given.is_none() && !scratch && posed.is_empty() {
            continue;
        }
        let rewrite = given.is_some() || scratch;
        let empty = BTreeMap::new();
        let given = given.unwrap_or(&empty);
        // the art of frame f: its own, or (scratch) the nearest drawn frame's
        let frame_art = |f: u16| -> Option<&Vec<(String, u32, Affine)>> {
            if let Some(a) = given.get(&f) {
                return Some(a);
            }
            if !scratch {
                return None;
            }
            given.iter().min_by_key(|(k, _)| (**k as i32 - f as i32).abs()).map(|(_, a)| a)
        };
        // every drawn clip in a frame of an item clip is that frame's own art, not a part of its own
        let whole_clip = is_item_clip(pack, &tab_name, &slot.path);
        // a frame's new art replaces only its plain shapes: masks (clip layers) and nested parts (sprites) stay where
        // they are; the new pieces go where the first shape was, at the shapes' depths (so the same masks clip them)
        let to_slots_in = |old: &[FrameSlot], pieces: &Vec<(String, u32, Affine)>, frame: u16, posed: bool| -> Vec<FrameSlot> {
            // (in a pose's or setting's own symbol, a piece it already has keeps the tint it has there, or none)
            let ids: std::collections::HashSet<String> = old.iter().filter(|_| posed).map(|f| f.id.clone()).collect();
            let tint_of = |id: &str| match old.iter().find(|f| posed && f.id == piece_base(id, &ids)) {
                Some(f) => f.tint,
                None => role_tint(&slot.path, id, frame),
            };
            let plain = |f: &FrameSlot| f.clip_depth == 0 && !mask_name(&f.id) && match f.art {
                SlotArt::Shape(_) => true,
                // a nested sprite named by a role holds art of this part (exported with it); so does an unnamed
                // one-frame shape clip (`#0`: a trouser leg's cuff line), which the part's art is exported with too
                // (in an item clip every drawn clip of the frame is that frame's art: the penis shaft's own clip)
                SlotArt::Sprite(i) => (whole_clip && f.visible) || art_sprite(pack, &f.id, i) || (anon_art(pack, &f.id, i) && !slots.iter().any(|x| x.path == format!("{}/{}", slot.path, f.id))),
                SlotArt::Empty => false,
            };
            let depths: Vec<i32> = old.iter().filter(|f| plain(f)).map(|f| f.depth).collect();
            // a piece named as an old one (`#0`, `color0_1`) takes its depth, so clip layers still cover it; others
            // follow the old pieces in order (never above the last one's depth before them)
            let mut last = None;
            let fresh: Vec<FrameSlot> = pieces.iter().enumerate().map(|(i, (id, s, m))| FrameSlot {
                id: id.clone(),
                depth: {
                    let d = old.iter().find(|f| plain(f) && f.id == *id).map(|f| f.depth)
                        .or(last).or(depths.get(i).copied()).or(depths.last().copied()).unwrap_or(i as i32 + 1);
                    last = Some(d);
                    d
                },
                // a piece named as an old one with a blend mode keeps it
                clip_depth: 0, transform: *m, tint: tint_of(id), visible: true, blend: old.iter().find(|f| f.id == *id).map(|f| f.blend).unwrap_or_default(), art: SlotArt::Shape(*s),
            }).collect();
            let mut out = Vec::new();
            let mut placed = false;
            for f in old {
                if plain(f) {
                    if !placed {
                        out.extend(fresh.iter().cloned());
                        placed = true;
                    }
                } else {
                    out.push(f.clone());
                }
            }
            if !placed {
                out.extend(fresh);
            }
            // drawn in depth order (clip layers cover the depths after them)
            out.sort_by_key(|f| f.depth);
            out
        };
        let to_slots = |old: &[FrameSlot], pieces: &Vec<(String, u32, Affine)>, frame: u16| to_slots_in(old, pieces, frame, false);
        // an item clip: its frames redrawn in a copy of the clip, shown in place of the base's while the item is worn
        // (the engine's `sprite_swaps`). The item's edits never hold such a clip -- a rule picks its frame -- so the
        // copy goes in by the swap alone
        if whole_clip {
            let base_i = pack.base.find(&slot.path).and_then(|n| n.sprite).ok_or_else(|| format!("{}: not a clip of the base", slot.path))?;
            // its own copy if this item redrew it before (an edit of one frame keeps the others)
            let mine = pack.stack.sprite_swaps.iter().find(|(t, o, a, _)| *t == tab_name && *o == source && *a == base_i).map_or(base_i, |x| x.3);
            let mut def = pack.sprites[mine as usize].clone();
            if !def.name.ends_with("+item") {
                def.name = format!("{}+item", def.name);
            }
            for f in 1..=def.frames.len() as u16 {
                let old = def.frames[f as usize - 1].clone();
                match frame_art(f) {
                    Some(a) => def.frames[f as usize - 1] = to_slots(&old, a, f),
                    None if scratch => def.frames[f as usize - 1] = to_slots(&old, &Vec::new(), f),
                    None => {}
                }
            }
            def.labels.resize(def.frames.len(), String::new());
            let ni = pack.sprites.len() as u32;
            pack.sprites.push(def);
            own.push(ni);
            // no `swap_paths` entry: the rig holds a second copy of these clips (the genitals hang under the body
            // and under their own root), and the item's drawings belong at both
            swaps.retain(|(a, _)| *a != base_i);
            swaps.push((base_i, ni));
            continue;
        }
        for (name, frames) in &posed {
            let from = pack.sprites.iter().position(|d| d.name == *name).ok_or_else(|| format!("{}: no sprite named {name}", slot.path))?;
            let mut def = pack.sprites[from].clone();
            def.name = format!("{}+item", def.name);
            // colour-named pieces of this symbol the source leaves uncoloured (a button at some shirt lengths)
            let ids: std::collections::HashSet<String> = def.frames.iter().flatten().map(|f| f.id.clone()).filter(|id| roles.slot_of(id).is_some()).filter(|id| {
                let path = format!("{}/{id}", slot.path);
                !bound.iter().any(|b| b.path == path || b.path.starts_with(&format!("{path}/")))
            }).collect();
            for (f, a) in frames.iter() {
                let Some(old) = def.frames.get((*f).max(1) as usize - 1).cloned() else { return Err(format!("{}@{name}: no frame {f}", slot.path)) };
                def.frames[(*f).max(1) as usize - 1] = to_slots_in(&old, a, *f, true);
            }
            posed_defs.push((from as u32, def));
            posed_plain.insert(format!("{}@{name}", slot.path), ids);
            // (a part that is no pose piece: only there, other clothes can show the same symbol)
            if !pack.pose_pieces.iter().any(|pp| slot.path == *pp) {
                swap_paths.push((from as u32, slot.path.clone()));
            }
        }
        if !rewrite {
            continue;
        }
        // a part only the frames of a clip above it place: copies of the clips down to it, the copy of the nearest
        // recorded one set on its node
        let chain = if node_in(&mut ops, &slot.path).map_or(true, |n| n.sprite.is_none()) { frame_chain(pack, &mut ops, &slot.path) } else { None };
        if let Some((anc, chain)) = chain {
            let c_old = *chain.last().ok_or_else(|| format!("{}: slot not found", slot.path))?;
            let mut def = pack.sprites[c_old as usize].clone();
            def.name = format!("{}+item", def.name);
            for f in 1..=def.frames.len() as u16 {
                let old = def.frames[f as usize - 1].clone();
                match frame_art(f) {
                    Some(a) => def.frames[f as usize - 1] = to_slots(&old, a, f),
                    None if scratch => def.frames[f as usize - 1] = to_slots(&old, &Vec::new(), f),
                    None => {}
                }
            }
            def.labels.resize(def.frames.len(), String::new());
            let mut prev = (c_old, pack.sprites.len() as u32);
            let leaf = prev.1;
            pack.sprites.push(def);
            own.push(prev.1);
            // (by the part's own name: another part showing the same symbol, a strand on the other side, keeps its art)
            let segs: Vec<&str> = slot.path[anc.len() + 1..].split('/').collect();
            // the same symbol under another clip above it (a shirt's body at another shirt length): swapped in there
            if !swaps.iter().any(|(x, _)| *x == c_old) {
                swaps.push((c_old, leaf));
                swap_paths.push((c_old, slot.path.clone()));
            }
            let swap = |d: &mut uki_format::SpriteDef, (o, n): (u32, u32), id: &str| {
                for fr in d.frames.iter_mut().flatten() {
                    if fr.id == id && fr.art == SlotArt::Sprite(o) {
                        fr.art = SlotArt::Sprite(n);
                    }
                }
            };
            for (k, &b) in chain[..chain.len() - 1].iter().enumerate().rev() {
                let mut d = pack.sprites[b as usize].clone();
                swap(&mut d, prev, segs[k + 1]);
                d.name = format!("{}+item", d.name);
                prev = (b, pack.sprites.len() as u32);
                pack.sprites.push(d);
                own.push(prev.1);
            }
            let a = node_in(&mut ops, &anc).ok_or_else(|| format!("{anc}: slot not found"))?;
            let ao = a.sprite.ok_or_else(|| format!("{anc}: not a sprite"))?;
            let mut d = pack.sprites[ao as usize].clone();
            swap(&mut d, prev, segs[0]);
            let an = if own.contains(&ao) {
                pack.sprites[ao as usize] = d;
                ao
            } else {
                d.name = format!("{}+item", d.name);
                let n = pack.sprites.len() as u32;
                pack.sprites.push(d);
                own.push(n);
                a.sprite = Some(n);
                n
            };
            let zero = a.props.frame == 0;
            let af = frame_of(pack, a);
            // the tints the recording left on the ancestor's pieces go back on them after the rebuild, as for a
            // part's own node (JacketPocket 129: its trim's colour pieces came back untinted when the pocket's
            // `hada` was saved); not under a goto rule, which rebuilds the node from its timeline
            let goto = pack.option_sets.iter().any(|r| r.path == anc && r.field == "goto");
            let kept: Vec<(String, Tint)> = if goto { Vec::new() } else { a.children.iter().filter_map(|c| Some((c.id.clone(), c.props.tint?))).collect() };
            relayout(a, af, pack);
            for c in a.children.iter_mut().filter(|c| c.props.tint.is_none()) {
                if let Some((_, t)) = kept.iter().find(|(id, _)| *id == c.id) {
                    c.props.tint = Some(*t);
                }
            }
            if zero {
                a.props.frame = 0;
            }
            // the part's own recorded node, kept as plain pieces above, gets the new art too (no rule rebuilds it:
            // a bangs strand showed its old lines)
            if let Some(n) = node_in(&mut ops, &slot.path).filter(|n| n.sprite.is_none()) {
                let (f, tints) = (n.props.frame, n.children.iter().filter_map(|c| Some((c.id.clone(), c.props.tint?))).collect::<Vec<(String, Tint)>>());
                n.sprite = Some(leaf);
                relayout(n, f, pack);
                n.sprite = None;
                n.props.frame = f;
                for c in n.children.iter_mut().filter(|c| c.props.tint.is_none()) {
                    if let Some((_, t)) = tints.iter().find(|(id, _)| *id == c.id) {
                        c.props.tint = Some(*t);
                    }
                }
            }
            // the copy is also swapped in at that node while the item is worn: a rule or a clip above that the
            // edits do not hold rebuilds the node from the base clip (a shirt's body piece); a node the edits
            // already point at the copy is left alone by the swap
            if an != ao {
                retarget_up(pack, &mut ops, &mut own, &anc, ao, an);
                if !swaps.iter().any(|(x, _)| *x == ao) {
                    swaps.push((ao, an));
                }
                swap_paths.push((ao, anc.clone()));
            }
            continue;
        }
        if slot.frames > 1 || node_in(&mut ops, &slot.path).is_some_and(|n| n.sprite.is_some()) {
            let node = node_in(&mut ops, &slot.path).ok_or_else(|| format!("{}: slot not found", slot.path))?;
            let si = node.sprite.ok_or_else(|| format!("{}: not a sprite", slot.path))? as usize;
            // a frame-0 node: its frame 1 is the frame it shows
            let zero = node.props.frame == 0;
            let shown_at = frame_of(pack, node);
            // (key 1 is the frame it shows; the real frame 1 then takes that frame's key, if given: a trouser hips
            // piece recorded at frame 0 that a rule sends to frame 1)
            let frame_art = |f: u16| if zero && f == shown_at { frame_art(1).or_else(|| frame_art(f)) } else if zero && f == 1 { given.get(&shown_at) } else { frame_art(f) };
            let mut def = pack.sprites[si].clone();
            def.name = format!("{}+item", def.name);
            for f in 1..=def.frames.len() as u16 {
                let old = def.frames[f as usize - 1].clone();
                match frame_art(f) {
                    Some(a) => def.frames[f as usize - 1] = to_slots(&old, a, f),
                    None if scratch => def.frames[f as usize - 1] = to_slots(&old, &Vec::new(), f),
                    None => {}
                }
            }
            def.labels.resize(def.frames.len(), String::new());
            let ni = pack.sprites.len() as u32;
            pack.sprites.push(def);
            node.sprite = Some(ni);
            // a pose piece: a pose that brings this same symbol shows the item's copy (stack sprite_swaps)
            // only there: other items' pieces can show the same symbol (the forearm symbol of the undershirt,
            // shirt, vest and jacket sleeves)
            if pack.pose_pieces.iter().any(|pp| slot.path == *pp) {
                swaps.push((si as u32, ni));
                swap_paths.push((si as u32, slot.path.clone()));
            }
            let f = shown_at;
            relayout(node, f, pack);
            if zero {
                node.props.frame = 0;
            }
            // the recorded tints back on the pieces of the same name the source frame held
            let had: std::collections::HashSet<String> = pack.sprites[si].frames.get(f as usize - 1).map(|fr| fr.iter().map(|x| x.id.clone()).collect()).unwrap_or_default();
            if let Some(rt) = recorded_tints.get(&slot.path) {
                for c in node.children.iter_mut().filter(|c| had.contains(&c.id) && c.props.tint.is_none()) {
                    if let Some((_, t)) = rt.iter().find(|(id, _)| *id == c.id) {
                        c.props.tint = Some(*t);
                    }
                }
            }
            // the sprites above it rebuild it from their frames on every frame change: they must name the new one
            // (a clip above that the edits do not hold: the engine swaps the copy in while the item is worn)
            // (two parts showing one symbol, as a collar's two sides: the first part's copy shows at both)
            if retarget_up(pack, &mut ops, &mut own, &slot.path, si as u32, ni) {
                if !swaps.iter().any(|(a, _)| *a == si as u32) {
                    swaps.push((si as u32, ni));
                }
                swap_paths.push((si as u32, slot.path.clone()));
            }
            own.push(ni);
        } else {
            // plain pieces have one layout: the art given for it, under whichever frame the caller saw it at (a part
            // the engine shows at frame 13 of a sprite the rules put it in)
            let a = frame_art(1).or_else(|| given.values().next()).cloned().unwrap_or_default();
            // a pose piece whose item only picks a frame of the base's symbol: that frame redrawn in a copy of the
            // symbol, shown while the item is worn (the engine rebuilds the piece from its symbol)
            // or a part whose item picks a frame of the base's clip (a brow shape: a frame of the brow clip): that
            // frame redrawn in a copy of the clip, shown while the item is worn
            let picked = ops.iter().find_map(|op| match op {
                Op::Set { path, props, keep } if *path == slot.path && keep & uki_format::Keep::FRAME == 0 && props.frame >= 1 => Some(props.frame),
                _ => None,
            });
            // the picked frame on the clip just above: the part is a clip of that frame (a brow's `hada0`)
            if picked.is_none() {
                if let Some((up, id)) = slot.path.rsplit_once('/') {
                    let pf = ops.iter().find_map(|op| match op {
                        Op::Set { path, props, keep } if path == up && keep & uki_format::Keep::FRAME == 0 && props.frame >= 1 => Some(props.frame),
                        _ => None,
                    });
                    let bs = pack.base.find(up).and_then(|n| n.sprite);
                    if let (Some(f), Some(bs)) = (pf, bs) {
                        let mut def = pack.sprites[bs as usize].clone();
                        let inner = def.frames.get(f as usize - 1).and_then(|fr| fr.iter().find_map(|x| match x.art {
                            SlotArt::Sprite(i) if x.id == id => Some(i),
                            _ => None,
                        }));
                        if let Some(i) = inner {
                            let mut d = pack.sprites[i as usize].clone();
                            d.name = format!("{}+item", d.name);
                            for k in 0..d.frames.len() {
                                let old = d.frames[k].clone();
                                d.frames[k] = to_slots(&old, &a, k as u16 + 1);
                            }
                            def.name = format!("{}+item", def.name);
                            nested_picks.push((bs, def, f, id.to_string(), d));
                        }
                    }
                }
            }
            // a part the item recorded as plain pieces while the base shows it as a clip a rule above goes to (a
            // shirt's body piece): the engine rebuilds it from that clip, so the redraw goes in a copy of the clip
            // swapped in while the item is worn, as for a pose piece
            let rebuilt = picked.is_none() && !pack.pose_pieces.iter().any(|pp| slot.path == *pp)
                && pack.base.find(&slot.path).and_then(|n| n.sprite).is_some_and(|i| pack.sprites.get(i as usize).is_some_and(|d| !d.frames.is_empty()))
                && node_in(&mut ops, &slot.path).is_some_and(|n| n.sprite.is_none());
            let pose = rebuilt || pack.pose_pieces.iter().any(|pp| slot.path == *pp);
            // a pure pick (no recorded copy of the part in the item): the clip copy is all there is to write
            let pick_only = picked.is_some() && pieces_list(&mut ops, &slot.path).is_none() && node_in(&mut ops, &slot.path).is_none();
            if pose || picked.is_some() {
                // a pose piece: each frame given (a thigh piece the leg pose shows at frame 3 too); a pick: its frame
                let frames: Vec<(u16, &Vec<(String, u32, Affine)>)> = if pose {
                    let all: Vec<(u16, &Vec<(String, u32, Affine)>)> = given.iter().map(|(f, x)| (*f, x)).collect();
                    match all.len() { 0 | 1 => all.first().map(|(f, _)| vec![(*f, &a)]).unwrap_or_default(), _ => all }
                } else {
                    picked.map(|f| vec![(f, &a)]).unwrap_or_default()
                };
                if let Some(bs) = pack.base.find(&slot.path).and_then(|n| n.sprite) {
                    let mut def = pack.sprites[bs as usize].clone();
                    let mut hit = false;
                    for (f, art) in frames {
                        if let Some(old) = def.frames.get(f.max(1) as usize - 1).cloned() {
                            def.frames[f.max(1) as usize - 1] = to_slots(&old, art, f);
                            hit = true;
                        }
                    }
                    if hit {
                        def.name = format!("{}+item", def.name);
                        posed_defs.push((bs, def));
                    }
                }
            }
            let keep = |n: &RigNode| n.props.is_mask || n.props.clip_depth > 0 || mask_name(&n.id) || has_sprite(n) || !n.props.visible;
            // the tints the recording left on the old pieces, for pieces of the same name this item binds no colour to
            let old_tints: std::collections::HashMap<String, Tint> = {
                let olds: Vec<RigNode> = match pieces_list(&mut ops, &slot.path) {
                    Some(list) => list.iter().filter_map(|c| match c { ChildRef::New(n) => Some(n.clone()), _ => None }).collect(),
                    None => node_in(&mut ops, &slot.path).map(|n| n.children.clone()).unwrap_or_default(),
                };
                olds.into_iter().filter(|c| { let p = format!("{}/{}", slot.path, c.id); !bindings.iter().any(|b| b.path == p || b.path.starts_with(&format!("{p}/"))) })
                    .filter_map(|c| Some((c.id.clone(), c.props.tint?))).collect()
            };
            // blend modes by name (a lens multiplied over the eye): every piece under a blended group, by its own
            // name (lines inside the lens keep theirs)
            // (and the blended group each name came from: its pieces are blended together again, as one group)
            let (old_blends, blend_group): (std::collections::HashMap<String, uki_format::Blend>, std::collections::HashMap<String, (String, uki_format::Blend, Option<Tint>)>) = {
                type G = std::collections::HashMap<String, (String, uki_format::Blend, Option<Tint>)>;
                fn walk(n: &RigNode, inherited: uki_format::Blend, group: Option<(String, uki_format::Blend, Option<Tint>)>, out: &mut std::collections::HashMap<String, uki_format::Blend>, groups: &mut G) {
                    let own = n.props.blend != uki_format::Blend::Normal && n.kind == NodeKind::Group;
                    let b = if n.props.blend != uki_format::Blend::Normal { n.props.blend } else { inherited };
                    let g = if own { Some((n.id.clone(), n.props.blend, n.props.tint)) } else { group };
                    if b != uki_format::Blend::Normal {
                        out.entry(n.id.clone()).or_insert(b);
                    }
                    if let Some(g) = &g {
                        groups.entry(n.id.clone()).or_insert(g.clone());
                    }
                    for c in &n.children {
                        walk(c, b, g.clone(), out, groups);
                    }
                }
                let (mut out, mut groups) = (std::collections::HashMap::new(), G::new());
                match pieces_list(&mut ops, &slot.path) {
                    Some(list) => list.iter().for_each(|c| if let ChildRef::New(n) = c { walk(n, uki_format::Blend::Normal, None, &mut out, &mut groups) }),
                    None => if let Some(n) = node_in(&mut ops, &slot.path) { n.children.iter().for_each(|c| walk(c, uki_format::Blend::Normal, None, &mut out, &mut groups)) },
                }
                // a top-level piece outside any blended group keeps no group, even when a piece inside one has its
                // name (Kisekae names pieces `#0` in every group)
                let tops: Vec<RigNode> = match pieces_list(&mut ops, &slot.path) {
                    Some(list) => list.iter().filter_map(|c| match c { ChildRef::New(n) => Some(n.clone()), _ => None }).collect(),
                    None => node_in(&mut ops, &slot.path).map(|n| n.children.clone()).unwrap_or_default(),
                };
                for t in &tops {
                    if t.props.blend == uki_format::Blend::Normal {
                        groups.remove(&t.id);
                        out.remove(&t.id);
                    }
                }
                (out, groups)
            };
            // a name the importer made unique (`blend_color0_0_1`) is the old piece's name
            let base_name = |id: &str| -> String {
                match id.rsplit_once('_') {
                    Some((head, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) && old_blends.contains_key(head) => head.to_string(),
                    _ => id.to_string(),
                }
            };
            // a part with a clip layer (a choker's band clipping its stripes): the clip covers a range of depths, so
            // pieces take the depth of the old piece of their name (or the one before them) and the part is drawn
            // in depth order
            let olds_top: Vec<RigNode> = match pieces_list(&mut ops, &slot.path) {
                Some(list) => list.iter().filter_map(|c| match c { ChildRef::New(n) => Some(n.clone()), _ => None }).collect(),
                None => node_in(&mut ops, &slot.path).map(|n| n.children.clone()).unwrap_or_default(),
            };
            let clipped = olds_top.iter().any(|c| c.props.clip_depth > 0);
            let old_depth: std::collections::HashMap<String, i32> = olds_top.iter().filter(|c| !keep(c)).map(|c| (c.id.clone(), c.depth)).collect();
            let base_of = |id: &str| -> String {
                match id.rsplit_once('_') {
                    Some((head, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) && old_depth.contains_key(head) => head.to_string(),
                    _ => id.to_string(),
                }
            };
            // the export lists pieces top-level piece by piece (flattened in order): piece i came from the old
            // top-level piece at that place, whose depth it takes; past the end (pieces added), a name match or the
            // depth before
            let order_depths: Vec<i32> = olds_top.iter().filter(|c| !keep(c)).flat_map(|c| {
                let holder = RigNode { id: String::new(), kind: NodeKind::Group, depth: 0, props: Props::default(), children: vec![c.clone()], sprite: None };
                let mut v = Vec::new();
                flat_pieces(&holder, &Affine::IDENTITY, None, None, &mut v, &pack.piece_roles);
                std::iter::repeat(c.depth).take(v.len())
            }).collect();
            let same_count = order_depths.len() == a.len();
            let mut last_depth = order_depths.first().copied().unwrap_or(0);
            let fresh: Vec<RigNode> = a.iter().enumerate().map(|(i, (id, s, m))| {
                let mut n = piece_node(id, *s, *m, i as i32 + 1);
                n.props.tint = role_tint(&slot.path, id, 1).or_else(|| old_tints.get(id).copied());
                n.props.blend = old_blends.get(id).or_else(|| old_blends.get(&base_name(id))).copied().unwrap_or_default();
                if clipped {
                    n.depth = if same_count { order_depths[i] } else { old_depth.get(id).or_else(|| old_depth.get(&base_of(id))).copied().unwrap_or(last_depth) };
                    last_depth = n.depth;
                }
                n
            }).collect();
            // pieces from one blended group (a lens multiplied over the eye as a whole) go back into such a group
            let fresh: Vec<RigNode> = {
                let mut out: Vec<RigNode> = Vec::new();
                let mut open: Option<String> = None;
                for mut p in fresh {
                    let g = blend_group.get(&p.id).or_else(|| blend_group.get(&base_name(&p.id))).cloned();
                    match g {
                        Some((gid, blend, tint)) => {
                            p.props.blend = uki_format::Blend::Normal;
                            if open.as_deref() == Some(gid.as_str()) {
                                if let Some(last) = out.last_mut() {
                                    p.depth = last.children.len() as i32 + 1;
                                    last.children.push(p);
                                    continue;
                                }
                            }
                            let mut grp = RigNode { id: gid.clone(), kind: NodeKind::Group, depth: p.depth, props: Props::default(), children: Vec::new(), sprite: None };
                            grp.props.blend = blend;
                            grp.props.tint = tint;
                            p.depth = 1;
                            grp.children.push(p);
                            out.push(grp);
                            open = Some(gid);
                        }
                        None => {
                            open = None;
                            out.push(p);
                        }
                    }
                }
                out
            };
            let fresh = fresh.into_iter();
            // the new pieces go where the old ones were (parts drawn over them, an outline, stay over them)
            if let Some(list) = pieces_list(&mut ops, &slot.path) {
                let at = list.iter().position(|c| matches!(c, ChildRef::New(n) if !keep(n))).unwrap_or(list.len());
                let before = list[..at].iter().filter(|c| !matches!(c, ChildRef::New(n) if !keep(n))).count();
                list.retain(|c| !matches!(c, ChildRef::New(n) if !keep(n)));
                let tail = list.split_off(before);
                list.extend(fresh.map(ChildRef::New));
                list.extend(tail);
                if clipped && list.iter().all(|c| matches!(c, ChildRef::New(_))) {
                    list.sort_by_key(|c| match c { ChildRef::New(n) => n.depth, _ => 0 });
                }
            } else if let Some(n) = node_in(&mut ops, &slot.path) {
                let at = n.children.iter().position(|c| !keep(c)).unwrap_or(n.children.len());
                n.children.retain(|c| keep(c));
                let tail = n.children.split_off(at.min(n.children.len()));
                n.children.extend(fresh);
                n.children.extend(tail);
                if clipped {
                    n.children.sort_by_key(|c| c.depth);
                }
            } else if !pick_only {
                return Err(format!("{}: slot not found", slot.path));
            }
        }
    }
    // new pieces whose names give a colour role and that the source does not bind yet (in a pose's own symbol too)
    for slot in &slots {
        let prefix = format!("{}@", slot.path);
        for (key, (id, _, _)) in art.iter().filter(|(k, _)| **k == slot.path || k.starts_with(&prefix)).flat_map(|(k, f)| f.values().flatten().map(move |p| (k, p))) {
            let path = format!("{}/{id}", slot.path);
            if posed_plain.get(key).is_some_and(|ids| ids.contains(piece_base(id, ids))) {
                continue;
            }
            if bindings.iter().any(|b| b.path == path) || uncoloured.contains(&path) {
                continue;
            }
            if let Some((s, is_shade)) = roles.item_slot(id) {
                if !is_shade || shade.is_some() {
                    bindings.push(ColorBinding { path, slot: s, slot_expr: None, shade: if is_shade { shade } else { None }, source: None, shifted: false });
                }
            }
        }
    }
    for (bs, mut def, f, id, inner) in nested_picks {
        let ni = pack.sprites.len() as u32;
        pack.sprites.push(inner);
        for x in def.frames[f as usize - 1].iter_mut().filter(|x| x.id == id) {
            x.art = SlotArt::Sprite(ni);
        }
        posed_defs.push((bs, def));
    }
    for (from, def) in posed_defs {
        pack.sprites.push(def);
        swaps.push((from, pack.sprites.len() as u32 - 1));
    }
    // the default option is the base's own art (the engine draws the base for it, not the option's edits): its
    // redrawn parts go into the base too (the first mouth, the plain nose)
    // (a tab not worn by default draws it from `show`: the item's edits replace those; the base stays unworn)
    if replace.is_some_and(|r| shows_default(&pack.tabs[ti], r)) {
        pack.tabs[ti].show = ops.clone();
    } else if replace.is_some_and(|r| r == pack.tabs[ti].default) {
        for op in ops.iter().filter(|op| matches!(op, Op::Children { .. } | Op::Replace { .. })) {
            uki_format::apply_op_in(&mut pack.base, op, &pack.sprites);
        }
    }
    let option = store_option(pack, ti, source, replace, ops, bindings, defaults);
    // pose symbols: the new ones, and the source's others (an item based on another keeps its redraws)
    let name = pack.tabs[ti].name.clone();
    let inherited: Vec<(u32, u32)> = pack.stack.sprite_swaps.iter().filter(|(t, o, a, _)| *t == name && *o == source && !swaps.iter().any(|(x, _)| x == a)).map(|(_, _, a, b)| (*a, *b)).collect();
    let inherited_at: Vec<(u32, String)> = pack.stack.swap_paths.iter().filter(|(t, o, a, _)| *t == name && *o == source && inherited.iter().any(|(x, _)| x == a)).map(|(_, _, a, p)| (*a, p.clone())).collect();
    pack.stack.sprite_swaps.retain(|(t, o, _, _)| !(*t == name && *o == option));
    pack.stack.swap_paths.retain(|(t, o, _, _)| !(*t == name && *o == option));
    for (a, b) in swaps.into_iter().chain(inherited) {
        pack.stack.sprite_swaps.push((name.clone(), option, a, b));
    }
    for (a, p) in swap_paths.into_iter().chain(inherited_at) {
        pack.stack.swap_paths.push((name.clone(), option, a, p));
    }
    Ok(option)
}

/// A piece's name among `ids`: its own, or the one it had before the importer made it unique (`color1_0_1` ->
/// `color1_0`).
fn piece_base<'a>(id: &'a str, ids: &std::collections::HashSet<String>) -> &'a str {
    match id.rsplit_once('_') {
        Some((head, n)) if !ids.contains(id) && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) && ids.contains(head) => head,
        _ => id,
    }
}

/// Put an item's edits, colour bindings and default colours in tab `ti` as a new option (or in place of `replace`);
/// every other per-option list (toggles, hides, settings, variants, the rules it reads as) copies `source`'s.
fn store_option(pack: &mut Pack, ti: usize, source: u32, replace: Option<u32>, ops: Vec<Op>, bindings: Vec<ColorBinding>, defaults: Vec<uki_format::art::Rgba>) -> u32 {
    let src = source as usize;
    let tab = &mut pack.tabs[ti];
    let option = replace.unwrap_or(tab.options.len() as u32);
    let n = option as usize;
    /// Entry `n` of a per-option list = `v`, else the source's entry. A list left empty by the pack (nothing for any
    /// option) stays empty when there is nothing to put.
    fn put<T: Clone + Default + PartialEq>(list: &mut Vec<T>, src: usize, n: usize, v: Option<T>) {
        let v = v.unwrap_or_else(|| list.get(src).cloned().unwrap_or_default());
        if list.is_empty() && v == T::default() {
            return;
        }
        if list.len() <= n {
            list.resize(n + 1, T::default());
        }
        list[n] = v;
    }
    put(&mut tab.options, src, n, Some(ops));
    put(&mut tab.bindings, src, n, Some(bindings));
    put(&mut tab.toggles, src, n, None);
    put(&mut tab.default_colors, src, n, Some(defaults));
    put(&mut tab.hide, src, n, None);
    put(&mut tab.slot_offset, src, n, None);
    put(&mut tab.slot_count, src, n, None);
    for s in &mut tab.settings {
        for v in &mut s.values {
            put(&mut v.options, src, n, None);
            put(&mut v.bindings, src, n, None);
        }
    }
    for v in &mut tab.variants {
        v.options.retain(|(o, _)| *o != option);
        v.bindings.retain(|(o, _)| *o != option);
        if let Some(ops) = v.options.iter().find(|(o, _)| *o == source).map(|(_, x)| x.clone()) {
            v.options.push((option, ops));
        }
        if let Some(b) = v.bindings.iter().find(|(o, _)| *o == source).map(|(_, x)| x.clone()) {
            v.bindings.push((option, b));
        }
    }
    let name = tab.name.clone();
    pack.stack.rule_as.retain(|(t, o, _)| !(*t == name && *o == option));
    // a source that itself reads rules as another item passes that on
    let as_src = pack.stack.rule_as.iter().find(|(t, o, _)| *t == name && *o == source).map_or(source, |x| x.2);
    pack.stack.rule_as.push((name, option, as_src));
    option
}

/// An item drawn part by part where the tab has nothing to shape it on (a base pack without items of its own, or parts
/// its items do not draw): each path in `art` is a part of the rig (`~<copy id>`, or a part inside it, in an accessory
/// family) that shows the new art, one drawing or numbered frames (a frame not drawn takes the nearest drawn). With `from`, that option's
/// other parts stay as they are.
pub fn put_plain_item(pack: &mut Pack, ti: usize, from: Option<u32>, art: &SlotArtMap, replace: Option<u32>) -> Result<u32, String> {
    if crate::family::family_of(ti).is_some() {
        return crate::family::with_tab(pack, ti, |pack, ti| put_plain_item(pack, ti, from, art, replace));
    }
    let roles = pack.piece_roles.clone();
    let tab = &pack.tabs[ti];
    let (mut ops, mut bindings, mut defaults) = match from {
        Some(o) => (tab.options.get(o as usize).cloned().unwrap_or_default(), tab.bindings.get(o as usize).cloned().unwrap_or_default(), tab.default_colors.get(o as usize).cloned().unwrap_or_default()),
        None => Default::default(),
    };
    // shading: the table the tab's items use most, else the pack's first
    let mut count = BTreeMap::new();
    tab.bindings.iter().flatten().filter_map(|b| b.shade).for_each(|s| *count.entry(s).or_insert(0) += 1);
    let shade = count.into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s).or((!pack.shades.is_empty()).then_some(0));
    for (path, frames) in art {
        let old = pack.base.find(path);
        if old.is_none() && !path.starts_with('~') {
            return Err(format!("no part {path}"));
        }
        let Some((&last, _)) = frames.iter().next_back() else { continue };
        let id = path.rsplit('/').next().unwrap_or(path).to_string();
        let mut node = RigNode { id, kind: NodeKind::Group, depth: old.map_or(1, |n| n.depth), props: old.map_or_else(Props::default, |n| Props { tint: None, visible: true, frame: 0, ..n.props.clone() }), children: Vec::new(), sprite: None };
        let pieces = |f: u16| frames.iter().min_by_key(|(k, _)| k.abs_diff(f)).map(|(_, p)| p.as_slice()).unwrap_or_default();
        if last <= 1 {
            node.children = pieces(1).iter().enumerate().map(|(i, (id, s, m))| piece_node(id, *s, *m, i as i32 + 1)).collect();
        } else {
            let slot = |(i, (id, s, m)): (usize, &(String, u32, Affine))| FrameSlot { id: id.clone(), depth: i as i32 + 1, clip_depth: 0, transform: *m, tint: None, visible: true, blend: Default::default(), art: SlotArt::Shape(*s) };
            let def = uki_format::SpriteDef { name: format!("item:{path}"), frames: (1..=last).map(|f| pieces(f).iter().enumerate().map(slot).collect()).collect(), hits: Vec::new(), labels: Vec::new() };
            pack.sprites.push(def);
            node.sprite = Some(pack.sprites.len() as u32 - 1);
            let show = old.map_or(1, |n| n.props.frame).max(1);
            uki_format::goto(&mut node, show, &pack.sprites);
        }
        let inside = format!("{path}/");
        bindings.retain(|b| b.path != *path && !b.path.starts_with(&inside));
        for (id, ..) in frames.values().flatten() {
            let Some((slot, shaded)) = roles.item_slot(id) else { continue };
            let b = ColorBinding { path: format!("{path}/{id}"), slot, slot_expr: None, shade: if shaded { shade } else { None }, source: None, shifted: false };
            // a shading piece without a table keeps its art colour
            if (!shaded || shade.is_some()) && !bindings.contains(&b) {
                bindings.push(b);
            }
        }
        // (a part inside a copy: in the copy's own node, made empty when it is not there yet)
        if let Some(root) = path.split_once('/').map(|x| x.0).filter(|r| r.starts_with('~')) {
            if !ops.iter().any(|o| matches!(o, Op::Replace { path, .. } if path == root)) {
                ops.push(Op::Replace { path: root.to_string(), node: RigNode { id: root.to_string(), ..Default::default() } });
            }
        }
        if let Some(n) = node_in(&mut ops, path) {
            *n = node;
        } else if let Some(p) = path.rsplit_once('/').and_then(|(up, _)| node_in(&mut ops, up)) {
            p.children.push(node);
        } else {
            ops.push(Op::Replace { path: path.clone(), node });
        }
    }
    let slots = bindings.iter().filter(|b| b.source.is_none()).map(|b| b.slot as usize + 1).max().unwrap_or(0);
    for i in defaults.len()..slots {
        defaults.push(art_color(pack, art, i).unwrap_or(uki_format::art::Rgba(255, 255, 255, 255)));
    }
    let tab = &pack.tabs[ti];
    let source = from.or(replace).unwrap_or(tab.options.len() as u32);
    let own = pack.stack.rule_as.iter().any(|(t, o, _)| *t == tab.name && *o == source);
    let option = store_option(pack, ti, source, replace, ops, bindings, defaults);
    // (rules read it as itself, unless what it came from is read as another item)
    if !own && from.is_none() {
        let name = pack.tabs[ti].name.clone();
        pack.stack.rule_as.retain(|(t, o, _)| !(*t == name && *o == option));
    }
    if let Some(n) = pack.tabs[ti].slot_count.get_mut(option as usize) {
        *n = (*n).max(slots as u8);
    }
    Ok(option)
}

/// The pieces a rule-only tab (Tan: its options only colour body pieces, no art of their own) can colour: every
/// path any option sets or binds to a colour, in first-seen order. Empty for a tab with art of its own.
pub fn zone_paths(pack: &Pack, ti: usize) -> Vec<String> {
    if crate::family::family_of(ti).is_some() {
        return Vec::new();
    }
    let t = &pack.tabs[ti];
    let mut out: Vec<String> = Vec::new();
    // Tan's shape: every edit only recolours a piece (all but its tint and frame kept), some edit exists, and options bind colours
    let free = uki_format::Keep::TINT | uki_format::Keep::FRAME;
    let tint_only = |op: &Op| matches!(op, Op::Set { keep, .. } if *keep | free == uki_format::Keep::ALL);
    if !t.options.iter().flatten().all(tint_only) || !t.options.iter().flatten().any(tint_only) || t.bindings.iter().all(|b| b.is_empty()) {
        return out;
    }
    for o in 0..t.options.len() {
        for p in item_zones(pack, ti, o as u32) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// The zones an option colours: the pieces it binds to a colour, and those it sets (see [`zone_paths`]).
pub fn item_zones(pack: &Pack, ti: usize, option: u32) -> Vec<String> {
    if crate::family::family_of(ti).is_some() {
        return Vec::new();
    }
    let t = &pack.tabs[ti];
    let mut out: Vec<String> = Vec::new();
    let sets = t.options.get(option as usize).into_iter().flatten().filter_map(|o| match o { Op::Set { path, .. } => Some(path), _ => None });
    let binds = t.bindings.get(option as usize).into_iter().flatten().map(|b| &b.path);
    for p in binds.chain(sets) {
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

/// A rule-only item (Tan) switching on exactly `zones`: each zone's edit and colour binding taken from `source` if it
/// has it, else from the first option that does; the rest as `source`. New option, or in place of `replace`.
pub fn put_zones_item(pack: &mut Pack, ti: usize, source: u32, zones: &[String], replace: Option<u32>) -> Result<u32, String> {
    if crate::family::family_of(ti).is_some() {
        return Err("an accessory family has no zones".into());
    }
    let all = zone_paths(pack, ti);
    if all.is_empty() {
        return Err(format!("{}: not a tab of zones", pack.tabs[ti].name));
    }
    let t = &pack.tabs[ti];
    let src = source as usize;
    if src >= t.options.len() {
        return Err(format!("no option {source} in {}", t.name));
    }
    let order: Vec<usize> = std::iter::once(src).chain((0..t.options.len()).filter(|&o| o != src)).collect();
    let mut ops = Vec::new();
    let mut bindings = Vec::new();
    for z in zones {
        if !all.contains(z) {
            return Err(format!("{z}: not a zone of {}", t.name));
        }
        if let Some(op) = order.iter().find_map(|&o| t.options[o].iter().find(|x| matches!(x, Op::Set { path, .. } if path == z))) {
            ops.push(op.clone());
        }
        // colour bindings on the zone or inside it
        let inside = |p: &str| p == z;
        if let Some(bs) = order.iter().map(|&o| t.bindings.get(o).map(|b| b.iter().filter(|b| inside(&b.path)).cloned().collect::<Vec<_>>()).unwrap_or_default()).find(|b| !b.is_empty()) {
            bindings.extend(bs);
        }
    }
    let defaults = t.default_colors.get(src).cloned().unwrap_or_default();
    let o = store_option(pack, ti, source, replace, ops, bindings, defaults);
    // variants (body shapes) carry per-option edits too: keep only the zones' ones
    let keep: Vec<String> = zones.to_vec();
    for v in &mut pack.tabs[ti].variants {
        for (n, vops) in v.options.iter_mut() {
            if *n == o {
                vops.retain(|x| match x { Op::Set { path, .. } => keep.iter().any(|z| path == z || path.starts_with(&format!("{z}/"))), _ => true });
            }
        }
    }
    Ok(o)
}

/// The symbol a part's plain key stands for.
fn own_symbol(pack: &Pack, ops: &mut [Op], slot: &str) -> Option<u32> {
    node_in(ops, slot).and_then(|n| n.sprite)
        .or_else(|| pack.base.find(slot).and_then(|n| n.sprite))
        .or_else(|| frame_chain(pack, ops, slot).and_then(|(_, c)| c.last().copied()))
}

/// The pieces one frame of a slot shows (name, shape, placement in the slot), for export to the editor
/// (`Engine::pieces_svg`). `frame` is 1-based; a slot of single pieces has only frame 1. Pieces inside a nested
/// sprite come in at that sprite's first frame, placed through it.
/// The key an editor saves a part's art under: its path, or `path@sprite` when the character shows a symbol of it
/// other than the item's own (a pose's own symbol of a sock or shoe: `built` is the part's node in the built
/// character).
pub fn slot_key(pack: &Pack, ti: usize, option: u32, slot: &str, built: Option<&RigNode>) -> String {
    let mut ops = option_ops(pack, ti, option).unwrap_or_default();
    // the item's own symbol, else the base's (an item that only picks a frame of the base's piece: socks, shoes), else
    // the one the clips above it place (a shirt's body, drawn separately for each shirt length)
    let own = own_symbol(pack, &mut ops, slot);
    // an item already redrawing a symbol shows its copy: the key names the source's own
    let tab = &crate::family::tab_name(pack, ti);
    let source = |s: u32| pack.stack.sprite_swaps.iter().find(|(t, o, _, b)| t == tab && *o == option && *b == s).map_or(s, |x| x.2);
    let shown = built.and_then(|b| b.sprite).map(source);
    let own = own.map(source);
    match shown {
        Some(s) if own.is_some() && Some(s) != own => match pack.sprites.get(s as usize) {
            Some(d) => format!("{slot}@{}", d.name),
            None => slot.to_string(),
        },
        _ => slot.to_string(),
    }
}

/// pieces inside a nested sprite with a role name (`color0_0`) take that name: it is the one colour roles and
/// rules name; inside other sprites they keep their own
fn flat(pack: &Pack, slots: &[FrameSlot], m: &Affine, tint: Option<Tint>, name: Option<&str>, out: &mut Vec<(String, u32, Affine, Option<Tint>)>, depth: u8) {
    let roles = &pack.piece_roles;
    for f in slots.iter().filter(|f| f.visible) {
        let fm = f.transform.then(m);
        let ft = match (f.tint, tint) {
            (Some(a), Some(b)) => Some(a.then(&b)),
            (a, b) => a.or(b),
        };
        if f.clip_depth > 0 || mask_name(&f.id) {
            continue;
        }
        // a colour group's name (`color0_1`) wins over a plain inner one (`color`); a line keeps its own
        let role = roles.is_line(&f.id) || f.blend != uki_format::Blend::Normal || (roles.slot_of(&f.id).is_some() && name.map_or(true, |n| roles.slot_of(n).is_none()));
        let id = if role { f.id.as_str() } else { name.unwrap_or(&f.id) };
        let pass = if role { Some(f.id.as_str()) } else { name };
        match f.art {
            SlotArt::Shape(s) => out.push((id.to_string(), s, fm, ft)),
            SlotArt::Sprite(i) if depth < 8 => {
                if let Some(first) = pack.sprites.get(i as usize).and_then(|d| d.frames.first()) {
                    flat(pack, first, &fm, ft, pass, out, depth + 1);
                }
            }
            _ => {}
        }
    }
}

pub fn frame_pieces(pack: &Pack, ti: usize, option: u32, slot: &str, frame: u16) -> Result<Vec<(String, u32, Affine, Option<Tint>)>, String> {
    frame_pieces_shown(pack, ti, option, slot, frame, None)
}

/// `frame` for `frame_pieces_shown`: the clip's real first frame, for a part with a `resting_frame`.
pub const FIRST_FRAME: u16 = u16::MAX;

/// A part recorded at frame 0 of its clip (a trouser's hips, a collar flap) shows a frame of the clip's own choosing: for
/// it frame 1 means that one, in item files too, and that frame's own number means the clip's real first frame. Returns
/// the frame it rests on when that is not the first.
pub fn resting_frame(pack: &Pack, ti: usize, option: u32, slot: &str) -> Option<u16> {
    let mut ops = option_ops(pack, ti, option)?;
    let n = node_in(&mut ops, slot).filter(|n| n.sprite.is_some() && n.props.frame == 0)?;
    Some(frame_of(pack, n)).filter(|f| *f > 1)
}

/// As `frame_pieces`, with the colours the character shows: `built` is the slot's node in a built character showing
/// this frame (its pieces carry the tints the item's colours give); without it, the tints its recording left.
pub fn frame_pieces_shown(pack: &Pack, ti: usize, option: u32, slot: &str, frame: u16, built: Option<&RigNode>) -> Result<Vec<(String, u32, Affine, Option<Tint>)>, String> {
    let mut ops = option_ops(pack, ti, option).ok_or("no such option")?;
    let mut out = Vec::new();
    // a clip the rules drive whose frames are this item's drawings (`Stack::item_clips`): the frame asked for, out of
    // the item's own copy of the clip if it has redrawn it, else the base's. The whole clip is the item's, so a clip
    // nested in a frame is that frame's art, not a part of its own
    if is_item_clip(pack, &crate::family::tab_name(pack, ti), slot) {
        let base_i = pack.base.find(slot).and_then(|n| n.sprite).ok_or_else(|| format!("{slot}: not a clip of the base"))?;
        let tabn = crate::family::tab_name(pack, ti);
        let mine = pack.stack.sprite_swaps.iter().find(|(t, o, a, _)| *t == tabn && *o == option && *a == base_i).map_or(base_i, |x| x.3);
        let def = pack.sprites.get(mine as usize).ok_or_else(|| format!("{slot}: no sprite"))?;
        let f = if frame == FIRST_FRAME { 1 } else { frame.max(1) };
        let fr = def.frames.get(f as usize - 1).ok_or_else(|| format!("{slot}: no frame {f}"))?;
        flat(pack, fr, &Affine::IDENTITY, None, None, &mut out, 0);
        return Ok(out);
    }
    // a pose part the character shows with another symbol than the base's (a pose's own symbol of a sock): that
    // symbol's frame, as the engine builds it
    let base_sprite = pack.base.find(slot).and_then(|n| n.sprite);
    // (or a setting's own symbol of a part only the clips above it place: a shirt's body at another shirt length)
    let placed_only = base_sprite.is_none() && node_in(&mut ops, slot).map_or(true, |n| n.sprite.is_none());
    let own = own_symbol(pack, &mut ops, slot);
    let posed = built.filter(|b| (pack.pose_pieces.iter().any(|pp| pp == slot) || (placed_only && own.is_some() && b.sprite != own)) && b.sprite.is_some() && b.sprite != base_sprite && b.props.frame >= 1);
    if let Some(b) = posed {
        let def = &pack.sprites[b.sprite.unwrap() as usize];
        let f = def.frames.get(b.props.frame as usize - 1).ok_or_else(|| format!("{slot}: no frame {}", b.props.frame))?;
        let recorded: std::collections::HashMap<&str, Tint> = b.children.iter().filter_map(|c| Some((c.id.as_str(), c.props.tint?))).collect();
        let mine: Vec<FrameSlot> = f.iter().filter(|x| match x.art { SlotArt::Sprite(i) => art_sprite(pack, &x.id, i), _ => true })
            .map(|x| { let mut x = x.clone(); if x.tint.is_none() { x.tint = recorded.get(x.id.as_str()).copied(); } x }).collect();
        flat(pack, &mine, &Affine::IDENTITY, None, None, &mut out, 0);
    } else if let Some(list) = pieces_list(&mut ops, slot) {
        let kids: Vec<RigNode> = list.iter().filter_map(|c| match c {
            ChildRef::New(n) => Some(n.clone()),
            _ => None,
        }).collect();
        let holder = RigNode { id: String::new(), kind: NodeKind::Group, depth: 0, props: Props::default(), children: kids, sprite: None };
        flat_pieces(&holder, &Affine::IDENTITY, None, None, &mut out, &pack.piece_roles);
    } else if let Some(n) = saved_chain(pack, &mut ops, slot).or_else(|| node_in(&mut ops, slot).cloned()).or_else(|| frame_chain(pack, &mut ops, slot).map(|(_, c)| chain_node(slot, &c))).or_else(|| {
        // a frame the item picks of the base's clip
        let f = ops.iter().find_map(|op| match op {
            Op::Set { path, props, keep } if path == slot && keep & uki_format::Keep::FRAME == 0 && props.frame >= 1 => Some(props.frame),
            _ => None,
        })?;
        let mut n = pack.base.find(slot)?.clone();
        n.sprite?;
        n.props.frame = f;
        n.children.clear();
        Some(n)
    }).as_ref() {
        // the symbol the character shows (a pose brings its own symbol of a sock or shoe), else the recorded one
        let shown = built.and_then(|b| b.sprite).filter(|_| n.sprite.is_some()).or(n.sprite);
        if let Some(def) = shown.and_then(|s| pack.sprites.get(s as usize)) {
            let frame = if frame == FIRST_FRAME { 1 } else if n.props.frame == 0 && frame <= 1 { frame_of(pack, n) } else { frame };
            let f = def.frames.get(frame.max(1) as usize - 1).ok_or_else(|| format!("{slot}: no frame {frame}"))?;
            // a nested sprite with a role name (`color0_0` holding the shapes) is art; other nested sprites are parts
            // of their own (listed as slots)
            let roles = &pack.piece_roles;
            let _ = roles;
            // the item's colours are tints its recording left on the pieces (by name), not in the frames: the art
            // exported carries them
            let src = built.filter(|b| frame_of(pack, b) == frame.max(1)).unwrap_or(n);
            let recorded: std::collections::HashMap<&str, Tint> = src.children.iter().filter_map(|c| Some((c.id.as_str(), c.props.tint?))).collect();
            let mine: Vec<FrameSlot> = f.iter().filter(|x| match x.art { SlotArt::Sprite(i) => art_sprite(pack, &x.id, i), _ => true })
                .map(|x| { let mut x = x.clone(); if x.tint.is_none() { x.tint = recorded.get(x.id.as_str()).copied(); } x }).collect();
            flat(pack, &mine, &Affine::IDENTITY, None, None, &mut out, 0);
        } else {
            flat_pieces(n, &Affine::IDENTITY, None, None, &mut out, &pack.piece_roles);
        }
    } else {
        return Err(format!("{slot}: not a slot of this item"));
    }
    Ok(out)
}
