//! Small helpers on the part tree shared by the rule modules.
use super::*;

/// Crop to the non-transparent pixels plus `pad`; returns the new canvas and the crop's top-left.
/// A frame change gives new instances of named pieces; KKL's item code dresses them again. So they keep what the items
/// set on them (shown or not, colour, mask, inner frame), in the place the new frame gives.
/// Pieces a frame switch rebuilt empty (nested clips the recording kept as plain pieces) take the recorded
/// content of the piece of the same name.
pub(crate) fn graft_recorded(new: &mut RigNode, old: &RigNode) {
    for c in &mut new.children {
        let Some(o) = old.children.iter().find(|x| x.id == c.id) else { continue };
        if c.children.is_empty() && !o.children.is_empty() {
            c.children = o.children.clone();
        } else {
            graft_recorded(c, o);
        }
    }
}

pub(crate) fn carry_dress(new: &mut RigNode, old: &RigNode) {
    for c in &mut new.children {
        if c.id.starts_with('#') {
            continue;
        }
        let Some(o) = old.children.iter().find(|o| o.id == c.id) else { continue };
        let (t, d, cd, sprite) = (c.props.transform, c.depth, c.props.clip_depth, c.sprite);
        if sprite == o.sprite {
            *c = o.clone();
            c.props.transform = t;
            c.depth = d;
            c.props.clip_depth = cd;
        } else {
            c.props.visible = o.props.visible;
            c.props.tint = o.props.tint.or(c.props.tint);
            c.props.is_mask = o.props.is_mask;
            c.props.mask = o.props.mask.clone().or(c.props.mask.clone());
            carry_dress(c, o);
            // pieces KKL's code added to an empty holder (addChild) stay with it
            if c.children.is_empty() {
                c.children = o.children.clone();
            }
        }
    }
}


/// Flash's scaleX setter on a piece that stands on a whole quarter degree (or is turned afterwards by the rotation
/// setter): the x axis keeps its direction (rotation, mirror), its length becomes `v`.
pub(crate) fn set_scale_x(t: &mut [f32; 6], v: f32) {
    let len = t[0].hypot(t[1]);
    if len == 0.0 {
        t[0] = v;
    } else {
        t[0] = t[0] / len * v;
        t[1] = t[1] / len * v;
    }
}

/// Flash's scaleY setter: the y axis keeps its direction, its length becomes `v`.
pub(crate) fn set_scale_y(t: &mut [f32; 6], v: f32) {
    let len = t[2].hypot(t[3]);
    if len == 0.0 {
        t[3] = v;
    } else {
        t[2] = t[2] / len * v;
        t[3] = t[3] / len * v;
    }
}

/// Flash's scaleX setter on a piece left turned as it is: Flash rebuilds BOTH columns from the two axes' angles with
/// its own sine and cosine (`flash_matrix`), so a piece off a quarter degree moves by up to 0.19 degrees (KKL: a
/// mirrored held item, timeline -96.19 degrees, drawn at -96.04).
pub(crate) fn flash_scale_x(t: &mut [f32; 6], v: f32) {
    if t[0] == 0.0 && t[1] == 0.0 {
        t[0] = v;
        return;
    }
    let sy = t[2].hypot(t[3]);
    let rotation = (t[1] as f64).atan2(t[0] as f64).to_degrees();
    let y_axis = if sy == 0.0 { rotation } else { (-t[2] as f64).atan2(t[3] as f64).to_degrees() };
    let [a, b, c, d] = flash_matrix(v, sy, rotation, y_axis - rotation);
    (t[0], t[1], t[2], t[3]) = (a, b, c, d);
}

/// The tint of every `color<slot>_<n>` piece under `n`, by slot (the first found).
pub(crate) fn slot_tints(n: &RigNode, out: &mut HashMap<u8, Tint>) {
    if let (Some(t), Some(d)) = (n.props.tint, n.id.strip_prefix("color").and_then(|r| r.chars().next()).and_then(|c| c.to_digit(10))) {
        out.entry(d as u8).or_insert(t);
    }
    for c in &n.children {
        slot_tints(c, out);
    }
}

/// Pieces a new frame brought (no tint yet) take their slot's colour: `color<slot>_<n>` the colour itself,
/// `kage<slot>_<n>` through the shade table.
pub(crate) fn paint_new(n: &mut RigNode, refs: &HashMap<u8, Tint>, custom: &[Option<uki_format::Rgba>; 3], shade: Option<&uki_format::Shade>) {
    if n.props.tint.is_none() {
        // (KKL Chara_ColorClass also colours the breast-shaped copies `m_color<j>_<k>` / `m_kage<j>_<k>`, the collar
        // pieces `c_color<j>_<k>` and the sleeve tops `sodeColor<j>` by the same slots: SeihukuMuneColor and kin)
        let id = n.id.strip_prefix("m_").or_else(|| n.id.strip_prefix("c_")).unwrap_or(&n.id);
        let slot = id.strip_prefix("color").or_else(|| id.strip_prefix("sodeColor")).map(|r| (r, false)).or_else(|| id.strip_prefix("kage").map(|r| (r, true)));
        if let Some((d, kage)) = slot.and_then(|(r, k)| Some((r.chars().next()?.to_digit(10)? as u8, k))) {
            let base = refs.get(&d).copied();
            let col = custom.get(d as usize).copied().flatten().map(|c| [c.0, c.1, c.2]).or_else(|| base.map(|t| [t.add[0].round().clamp(0.0, 255.0) as u8, t.add[1].round().clamp(0.0, 255.0) as u8, t.add[2].round().clamp(0.0, 255.0) as u8]));
            // a shadow piece needs its shade table: without one it keeps its art rather than a guessed colour
            if let Some(mut c) = col.filter(|_| !kage || shade.is_some()) {
                if kage {
                    if let Some(sh) = shade {
                        c = sh.apply(uki_format::Rgba(c[0], c[1], c[2], 255));
                    }
                }
                // (the slot's other pieces carry the colour's alpha already; with none yet, take it here)
                let mut t = base.unwrap_or(Tint::IDENTITY);
                for i in 0..3 {
                    t.mult[i] = 0.0;
                    t.add[i] = c[i] as f32;
                }
                if base.is_none() {
                    if let Some(Some(cc)) = custom.get(d as usize) {
                        see_through(&mut t, cc.3);
                    }
                }
                n.props.tint = Some(t);
            }
        }
    }
    for c in n.children.iter_mut() {
        paint_new(c, refs, custom, shade);
    }
}

/// The node's matrix to the character's own space (the tree root's placement left out).
pub(crate) fn world_of(tree: &RigNode, path: &str) -> Affine {
    let mut w = Affine::IDENTITY;
    let mut n = tree;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        let Some(c) = n.children.iter().find(|c| c.id == seg) else { break };
        w = c.props.transform.then(&w);
        n = c;
    }
    w
}

/// The node at a path (`a/b/c`, from the root's children), if any.
pub(crate) fn find_node<'a>(tree: &'a RigNode, path: &str) -> Option<&'a RigNode> {
    let mut n = tree;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        n = n.children.iter().find(|c| c.id == seg)?;
    }
    Some(n)
}

/// Whether the node and all its parents show.
pub(crate) fn path_visible(tree: &RigNode, path: &str) -> bool {
    let mut n = tree;
    if !n.props.visible {
        return false;
    }
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        let Some(c) = n.children.iter().find(|c| c.id == seg) else { return false };
        if !c.props.visible {
            return false;
        }
        n = c;
    }
    true
}

/// A hit box's axis-aligned bounds in the tree's space (`w`: its node's matrix to the tree).
pub(crate) fn box_in(h: &uki_format::HitBox, w: &Affine) -> [f32; 4] {
    let m = Affine(h.m).then(w);
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in [(h.rect[0], h.rect[1]), (h.rect[2], h.rect[1]), (h.rect[0], h.rect[3]), (h.rect[2], h.rect[3])] {
        let (x, y) = m.apply(x, y);
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    b
}

/// Pack order, except that a tab with variants moves after the tabs its variants depend on.
pub(crate) fn apply_order(pack: &Pack) -> Vec<usize> {
    let index: HashMap<&str, usize> = pack.tabs.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();
    let mut order = Vec::with_capacity(pack.tabs.len());
    let mut placed = vec![false; pack.tabs.len()];
    fn place(i: usize, pack: &Pack, index: &HashMap<&str, usize>, placed: &mut Vec<bool>, order: &mut Vec<usize>, depth: usize) {
        if placed[i] || depth > pack.tabs.len() {
            return;
        }
        for after in pack.tabs[i].variants.iter().map(|v| v.when_tab.as_str()).chain(pack.tabs[i].part_of.as_deref()) {
            if let Some(&j) = index.get(after) {
                place(j, pack, index, placed, order, depth + 1);
            }
        }
        if !placed[i] {
            placed[i] = true;
            order.push(i);
        }
    }
    // the legs' poses first: they replace the leg clips, so what the leg items put on them must come after
    for name in pack.leg_rule.iter().flat_map(|r| r.tabs.iter()) {
        if let Some(&i) = index.get(name.as_str()) {
            place(i, pack, &index, &mut placed, &mut order, 0);
        }
    }
    for i in 0..pack.tabs.len() {
        place(i, pack, &index, &mut placed, &mut order, 0);
    }
    order
}

/// A custom colour's alpha (255 = opaque, the usual case) makes its pieces see-through, like KKL's per-part alpha.
pub(crate) fn see_through(t: &mut Tint, alpha: u8) {
    if alpha < 255 {
        t.mult[3] *= alpha as f32 / 255.0;
    }
}

pub(crate) fn join(path: &str, id: &str) -> String {
    if path.is_empty() {
        id.to_string()
    } else {
        format!("{path}/{id}")
    }
}

pub(crate) fn world_matrices(n: &RigNode, path: &str, parent: &Affine, out: &mut HashMap<String, Affine>) {
    let m = n.props.transform.then(parent);
    out.insert(path.to_string(), m);
    for c in &n.children {
        world_matrices(c, &join(path, &c.id), &m, out);
    }
}

/// The path of the first node (depth first) whose id is `id`.
pub(crate) fn path_of_id(n: &RigNode, id: &str, at: &str) -> Option<String> {
    for c in &n.children {
        let p = if at.is_empty() { c.id.clone() } else { format!("{at}/{}", c.id) };
        if c.id == id {
            return Some(p);
        }
        if let Some(r) = path_of_id(c, id, &p) {
            return Some(r);
        }
    }
    None
}

/// Flash's x/y setter on a rule value: whole twips, cut toward zero, with a thousandth of a twip of slack for f32 values.
pub(crate) type Rgb3 = [u8; 3];

pub(crate) fn twip_cut(v: f32) -> f32 {
    let tw = v as f64 * 20.0;
    ((tw + 1e-3 * tw.signum()).trunc() / 20.0) as f32
}

/// Paths of pieces the game cannot reach by name: of two timeline objects with one name (the second numbered: color2_0,
/// color2_01) the game's name lookups reach one, the one a recording bound, else the last placed (taken as the last in
/// depth order). Colour-by-name and per-piece alpha leave the others as their art draws them.
pub(crate) fn unreached_by_name(x: &RigNode, bound: &std::collections::HashSet<String>, path: &str) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    let ids: Vec<&str> = x.children.iter().map(|c| c.id.as_str()).collect();
    let full = |id: &str| if path.is_empty() { id.to_string() } else { format!("{path}/{id}") };
    let key = |id: &str| -> String {
        ids.iter()
            .filter(|o| o.contains('_') && (**o == id || o.len() < id.len() && id.starts_with(**o) && id[o.len()..].bytes().all(|b| b.is_ascii_digit())))
            .min_by_key(|o| o.len())
            .map_or_else(|| id.to_string(), |o| o.to_string())
    };
    let keys: Vec<String> = ids.iter().map(|id| key(id)).collect();
    for k in keys.iter().collect::<std::collections::HashSet<_>>() {
        let group: Vec<&str> = ids.iter().zip(&keys).filter(|(_, kk)| *kk == k).map(|(id, _)| *id).collect();
        if group.len() < 2 {
            continue;
        }
        let owner = group.iter().find(|o| bound.contains(&full(o))).or(group.last()).copied();
        for id in group {
            if Some(id) != owner {
                out.insert(full(id));
            }
        }
    }
    for c in &x.children {
        out.extend(unreached_by_name(c, bound, &full(&c.id)));
    }
    out
}

/// Flash Player's sine of an angle in degrees, as its `rotation`, `scaleX` and `scaleY` setters compute it: a table
/// of sines every quarter degree, and between two entries the fraction of a DEGREE (not of the quarter-degree step)
/// as the weight, so the value creeps a quarter of the way to the next entry and jumps at each entry. Angles on an
/// entry are exact. Measured in KKL (`tools/kkl_flashtrig.py`, 54,001 angles: every value within one 16.16 step).
pub(crate) fn flash_sin(deg: f64) -> f64 {
    // Flash holds the angle as 16.16 fixed point, cut toward zero before it wraps: KKL's tilt -4.999999999999972
    // (MeterPersent's double) lands one step below -5 degrees and reads the table between 4.75 and 5 (sin 0.0839)
    let fixed = ((deg * 65536.0).trunc() as i64).rem_euclid(360 << 16);
    let first = |x: i64| -> f64 {
        // x: 0..=90 degrees in 16.16; an entry every 0x4000
        let (k, f) = (x >> 14, (x & 0x3fff) as f64 / 65536.0);
        let entry = |k: i64| (k as f64 * 0.25).to_radians().sin();
        if f == 0.0 { entry(k) } else { entry(k) + f * (entry(k + 1) - entry(k)) }
    };
    const D90: i64 = 90 << 16;
    match fixed {
        x if x <= D90 => first(x),
        x if x <= 2 * D90 => first(2 * D90 - x),
        x if x <= 3 * D90 => -first(x - 2 * D90),
        x => -first(4 * D90 - x),
    }
}

/// Flash Player's cosine: its sine of 90 degrees minus the angle (so it is off the other way, and a vector built
/// from both is up to 0.17% short and up to 0.19 degrees off).
pub(crate) fn flash_cos(deg: f64) -> f64 {
    flash_sin(90.0 - deg)
}

/// The a, b, c, d of a piece after Flash's `rotation` / `scaleX` / `scaleY` setters: Flash keeps the rotation, the
/// skew between the axes and both scales, and rebuilds each column from them with its own sine and cosine.
/// `rotation` and `skew` in degrees (the y axis stands at rotation + skew); measured on 6,180 cases in KKL.
pub(crate) fn flash_matrix(sx: f32, sy: f32, rotation: f64, skew: f64) -> [f32; 4] {
    let (sx, sy, y) = (sx as f64, sy as f64, rotation + skew);
    [(sx * flash_cos(rotation)) as f32, (sx * flash_sin(rotation)) as f32, (-sy * flash_sin(y)) as f32, (sy * flash_cos(y)) as f32]
}

#[cfg(test)]
mod flash_tests {
    use super::*;

    #[test]
    fn flash_trig_matches_kkl() {
        // rotation alone on a fresh sprite, read back from KKL (a, b of the matrix; 16.16 values)
        for (deg, a, b) in [
            (0.01, 1.0, 0.0000457763671875),
            (0.1, 0.9999847412109375, 0.000442504882812),
            (30.0, 0.86602783203125, 0.5),
            (45.0, 0.7071075439453125, 0.7071075439453125),
            (45.01, 0.704757690429688, 0.707138061523438),
            (45.03, 0.704696655273438, 0.707199096679688),
        ] {
            assert!((flash_cos(deg) - a).abs() < 2e-5, "cos {deg}: {} vs {a}", flash_cos(deg));
            assert!((flash_sin(deg) - b).abs() < 2e-5, "sin {deg}: {} vs {b}", flash_sin(deg));
        }
        // symmetric by quadrant, exact on quarter degrees
        assert!((flash_sin(253.5) - 253.5f64.to_radians().sin()).abs() < 1e-12);
        assert!((flash_sin(-30.01) + flash_sin(30.01)).abs() < 1e-12);
        assert!((flash_cos(180.0) + 1.0).abs() < 1e-12);
    }
}

/// An angle a rule worked out in f32 (a slider fraction times a range), as the degrees KKL's own double arithmetic
/// gives: sliders step by whole numbers over ranges like 360 / 3600, so the angle is a multiple of 0.0001 degrees.
pub(crate) fn degrees(v: f32) -> f64 {
    (v as f64 * 10000.0).round() / 10000.0
}

/// Every path in the tree a pattern names: `*` in a segment stands for one or more digits (`mark*_*` = any copy).
pub(crate) fn glob_paths(tree: &RigNode, pattern: &str) -> Vec<String> {
    fn seg(id: &str, pat: &str) -> bool {
        match pat.split_once('*') {
            None => id == pat,
            Some((pre, rest)) => id.strip_prefix(pre).is_some_and(|r| {
                let digits = r.bytes().take_while(u8::is_ascii_digit).count();
                (1..=digits).any(|k| seg(&r[k..], rest))
            }),
        }
    }
    fn walk(n: &RigNode, pattern: &str, at: &mut String, out: &mut Vec<String>) {
        let (head, rest) = pattern.split_once('/').unwrap_or((pattern, ""));
        for c in n.children.iter().filter(|c| seg(&c.id, head)) {
            let len = at.len();
            if len > 0 {
                at.push('/');
            }
            at.push_str(&c.id);
            if rest.is_empty() {
                out.push(at.clone());
            } else {
                walk(c, rest, at, out);
            }
            at.truncate(len);
        }
    }
    let mut out = Vec::new();
    walk(tree, pattern, &mut String::new(), &mut out);
    out
}

