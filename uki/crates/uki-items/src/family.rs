//! Accessory families (hairpieces, ribbons, belts, marks: items a character wears as many placed copies) as items.
//!
//! The item code (templates, slots, frames, writing art back) works on tabs. A family is shown to it as a stand-in
//! tab: "tab index" `FAMILY + family index`; each option is one edit, `Replace` at `~<copy_id>` (a path no tree
//! has: the engine side resolves it to the copy the character wears), holding the option's drawing for the side a
//! single copy shows. Reads build that edit on the fly; writes push the stand-in tab, run the tab code on it, and put
//! what changed back into the family: the shown side as written, the other side from it the way the source option's
//! two sides differ (mirrored where the source mirrors).
use uki_format::art::Affine;
use uki_format::{Accessory, ColorBinding, ColorToggle, Op, Pack, RigNode, Tab};

/// Stand-in tab indices of families start here (far past any real tab count).
pub const FAMILY: usize = 1 << 20;

/// The side a single copy shows (KKL: a copy on one side is drawn from side 1).
pub const SHOWN_SIDE: usize = 1;

/// The family behind a stand-in tab index.
pub fn family_of(ti: usize) -> Option<usize> {
    ti.checked_sub(FAMILY)
}

/// A family by its pack name or readable name: its stand-in tab index.
pub fn family_tab(pack: &Pack, name: &str) -> Option<usize> {
    let own = pack.names.families.iter().find(|(_, r)| *r == name).map(|(k, _)| k.as_str()).unwrap_or(name);
    pack.accessories.iter().position(|f| f.name == own).map(|i| FAMILY + i)
}

/// The tab's name (a family's pack name for a stand-in).
pub fn tab_name(pack: &Pack, ti: usize) -> String {
    match family_of(ti) {
        Some(fi) => pack.accessories.get(fi).map_or_else(String::new, |f| f.name.clone()),
        None => pack.tabs.get(ti).map_or_else(String::new, |t| t.name.clone()),
    }
}

/// How many options the tab (or family) has.
pub fn option_count(pack: &Pack, ti: usize) -> usize {
    match family_of(ti) {
        Some(fi) => pack.accessories.get(fi).map_or(0, |f| f.options.len()),
        None => pack.tabs.get(ti).map_or(0, |t| t.options.len()),
    }
}

/// The stand-in path of a family's copy: `~<copy_id>`.
pub fn root(f: &Accessory) -> String {
    format!("~{}", f.copy_id)
}

fn under(root: &str, p: &str) -> String {
    if p.is_empty() { root.to_string() } else { format!("{root}/{p}") }
}

/// One option of a family as the stand-in tab's edits.
pub fn family_ops(f: &Accessory, option: u32) -> Option<Vec<Op>> {
    let mut node = f.options.get(option as usize)?[SHOWN_SIDE].clone();
    let r = root(f);
    node.id = r.clone();
    Some(vec![Op::Replace { path: r, node }])
}

/// The whole family as a tab (for writing items into it).
pub fn shadow_tab(f: &Accessory) -> Tab {
    let r = root(f);
    let n = f.options.len();
    Tab {
        name: f.name.clone(),
        category: f.category.clone(),
        label: f.label.clone(),
        // no option is the base's own (nothing is written into the base rig)
        default: u32::MAX,
        options: (0..n).map(|o| family_ops(f, o as u32).unwrap_or_default()).collect(),
        color_slots: 3,
        bindings: (0..n).map(|o| f.bindings.get(o).into_iter().flatten().map(|b| ColorBinding { path: under(&r, &b.path), ..b.clone() }).collect()).collect(),
        toggles: (0..n).map(|o| f.toggles.get(o).into_iter().flatten().map(|t| ColorToggle { path: under(&r, &t.path), ..t.clone() }).collect()).collect(),
        default_colors: (0..n).map(|o| f.default_colors.get(o).map_or_else(Vec::new, |c| if c.iter().all(|x| x.is_some()) { c.iter().flatten().copied().collect() } else { Vec::new() })).collect(),
        variants: Vec::new(),
        worn: true,
        show: Vec::new(),
        hide: Vec::new(),
        slot_offset: Vec::new(),
        slot_count: Vec::new(),
        settings: Vec::new(),
        part_of: None,
    }
}

/// Run `f` on the tab `ti`; a family runs on its stand-in tab (pushed for the call), and the options `f` wrote go
/// back into the family. `source(pack, option)` names the option a written one was made from (its sides' relation).
pub fn with_tab<R>(pack: &mut Pack, ti: usize, f: impl FnOnce(&mut Pack, usize) -> R) -> R {
    let Some(fi) = family_of(ti) else { return f(pack, ti) };
    let tab = shadow_tab(&pack.accessories[fi]);
    let before = tab.clone();
    pack.tabs.push(tab);
    let k = pack.tabs.len() - 1;
    let r = f(pack, k);
    let tab = pack.tabs.pop().expect("stand-in tab");
    write_back(pack, fi, &before, &tab);
    r
}

fn strip<'a>(root: &str, p: &'a str) -> &'a str {
    p.strip_prefix(root).map(|x| x.trim_start_matches('/')).unwrap_or(p)
}

/// The stand-in tab's changed and new options into the family.
fn write_back(pack: &mut Pack, fi: usize, before: &Tab, after: &Tab) {
    let name = pack.accessories[fi].name.clone();
    // a written option's source: the rules it reads as (`rule_as`), else itself (an option written in place)
    let source_of = |o: u32| pack.stack.rule_as.iter().rev().find(|(t, x, _)| *t == name && *x == o).map_or(o, |x| x.2);
    let changed: Vec<(usize, u32)> = (0..after.options.len()).filter(|&o| before.options.get(o) != after.options.get(o) || before.bindings.get(o) != after.bindings.get(o) || before.default_colors.get(o) != after.default_colors.get(o)).map(|o| (o, source_of(o as u32))).collect();
    let f = &mut pack.accessories[fi];
    let r = root(f);
    for (o, src) in changed {
        let Some(Op::Replace { node, .. }) = after.options[o].iter().find(|op| matches!(op, Op::Replace { path, .. } if *path == r)) else { continue };
        let mut shown = node.clone();
        shown.id = String::new();
        let other = match f.options.get(src as usize) {
            Some(s) => other_side(&shown, &s[SHOWN_SIDE], &s[1 - SHOWN_SIDE]),
            None => shown.clone(),
        };
        let mut pair: [RigNode; 2] = [shown.clone(), shown];
        pair[1 - SHOWN_SIDE] = other;
        if o >= f.options.len() {
            f.options.resize(o + 1, pair.clone());
        }
        f.options[o] = pair;
        let src = src as usize;
        let binds: Vec<ColorBinding> = after.bindings.get(o).into_iter().flatten().map(|b| ColorBinding { path: strip(&r, &b.path).to_string(), ..b.clone() }).collect();
        put(&mut f.bindings, src, o, Some(binds));
        let togs: Option<Vec<ColorToggle>> = after.toggles.get(o).map(|t| t.iter().map(|t| ColorToggle { path: strip(&r, &t.path).to_string(), ..t.clone() }).collect());
        put(&mut f.toggles, src, o, togs);
        let cols = after.default_colors.get(o).filter(|c| !c.is_empty()).map(|c| {
            let mut a: uki_format::Colors = c.iter().map(|x| Some(*x)).collect();
            a.resize(a.len().max(3), None);
            a
        });
        put(&mut f.default_colors, src, o, cols);
        if f.uncolored.contains(&(src as u32)) && !f.uncolored.contains(&(o as u32)) {
            f.uncolored.push(o as u32);
        }
    }
}

/// Entry `n` of a per-option list = `v`, else the source's entry (a list the pack left empty stays so).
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

/// The other side of a written drawing: each node whose matrix differs between the source's two sides gets the same
/// change (the source's shown -> other relation, in the parent's space); the rest is the same as the shown side.
pub fn other_side(shown: &RigNode, src_shown: &RigNode, src_other: &RigNode) -> RigNode {
    let mut out = shown.clone();
    fn walk(n: &mut RigNode, a: Option<&RigNode>, b: Option<&RigNode>) {
        if let (Some(a), Some(b)) = (a, b) {
            if a.props.transform != b.props.transform {
                let m: Affine = a.props.transform.inverse().then(&b.props.transform);
                n.props.transform = n.props.transform.then(&m);
            }
        }
        for c in &mut n.children {
            let ca = a.and_then(|a| a.children.iter().find(|x| x.id == c.id));
            let cb = b.and_then(|b| b.children.iter().find(|x| x.id == c.id));
            walk(c, ca, cb);
        }
    }
    walk(&mut out, Some(src_shown), Some(src_other));
    out
}
