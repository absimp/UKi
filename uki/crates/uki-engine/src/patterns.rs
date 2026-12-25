//! Patterns: layers of a tile repeated over the pieces an item colours with one slot, clipped to each piece
//! (through a hidden copy of it used as the mask), right after the piece so the item's shading and lines stay on
//! top. A tile is a mask: its colours are multiplied by the layer's colour. Layers on one piece stack in order.
//! An item can bring layers of its own (`NamedItem::patterns`): they show until the character has one on that colour.
//! With `curve`, the tiles over each of the pack's curved surfaces (`Stack::curves`: breasts) are drawn inside its
//! outline instead of the flat ones (which end there: see-through cloth shows every layer), mapped onto it as cloth on a sphere: over the top the cloth comes on from the chest,
//! at the sides and underneath it turns away and the pattern ends at the outline (the under-bust fold).
use super::*;
use crate::build::{project_art, Radial};

/// A curved surface of this build in the character's own space: its outline seen from its centre.
struct Bulge {
    /// rig path of the outline (the clip the bent tiles are drawn inside)
    outline: String,
    /// masks for everything but the outline, one per path of it (what is outside all of them is outside the outline)
    holes: Vec<String>,
    radial: Radial,
    /// the outline's box, grown a little (tiles outside it stay flat)
    bbox: [f32; 4],
    /// another surface it touches: the way there (one long), and how much the cloth runs on to it (0 apart, 1 touching)
    beside: Option<((f32, f32), f32)>,
}

impl Bulge {
    /// Where a flat point of the cloth lands on the surface, seen from the front. Around the centre the cloth lies as
    /// it is; towards the outline it turns away and presses together. Over the top (where the cloth comes on from the
    /// chest) it meets the outline unmoved; at the sides and underneath it follows a sphere, so cloth past the
    /// outline goes round behind it.
    fn map(&self, p: (f32, f32)) -> (f32, f32) {
        let c = self.radial.c;
        let (dx, dy) = (p.0 - c.0, p.1 - c.1);
        let d = (dx * dx + dy * dy).sqrt();
        let r = self.radial.at(p);
        if r <= 0.0 || d < 1e-4 {
            return p;
        }
        let t = d / r;
        let joined = if t >= 1.0 { t } else { t + BEND * ((t * std::f32::consts::FRAC_PI_2).sin() - t) };
        // a sphere turned WRAP far at the outline: cloth reaches it from a little past the flat outline (a break in
        // the pattern there, the fold), pressed together towards it but not to slivers
        let sw = WRAP.sin();
        let sphere = (t * sw).min(WRAP).sin() / sw;
        // 1 over the top (screen y points down), 0 at the sides and underneath
        let up = ((-dy / d + 0.1) / 0.6).clamp(0.0, 1.0);
        // (and towards a surface it touches, where the cloth runs on from one to the other: the cleavage)
        let to = self.beside.map_or(0.0, |((bx, by), near)| (((dx * bx + dy * by) / d - 0.35) / 0.5).clamp(0.0, 1.0) * near);
        let up = up.max(to);
        let w = up * up * (3.0 - 2.0 * up);
        let k = (w * joined + (1.0 - w) * sphere) / t;
        (c.0 + dx * k, c.1 + dy * k)
    }
}

/// How far a curved surface has turned away at its outline, at the sides and underneath (radians; a half sphere
/// would be a quarter turn, which presses the cloth at the rim into slivers).
const WRAP: f32 = 65.0 * std::f32::consts::PI / 180.0;

/// How round the top of a curved surface looks where it joins the chest (0 = flat, 1 = a full half sphere).
const BEND: f32 = 0.35;

/// A group drawn inside the mask at a path.
fn masked(id: String, depth: i32, children: Vec<RigNode>, mask: &str) -> RigNode {
    let mut g = RigNode { id, kind: NodeKind::Group, depth, props: Default::default(), children, sprite: None };
    g.props.visible = true;
    g.props.mask = Some(mask.to_string());
    g
}

/// The pieces drawn only where every one of the masks lets them (one group inside another).
fn outside<'a>(kids: Vec<RigNode>, holes: impl Iterator<Item = &'a String>) -> Vec<RigNode> {
    holes.fold(kids, |k, h| vec![masked("outside".into(), 1, k, h)])
}

/// The filled paths of a node as a mask uses them (hidden children left out), in the space `m` leads to.
fn mask_paths(e: &Engine, n: &RigNode, m: &Affine, out: &mut Vec<uki_format::Path>) {
    fn art_paths(art: &uki_format::Art, g: &uki_format::Group, parent: &Affine, out: &mut Vec<uki_format::Path>) {
        let m = g.transform.then(parent);
        for c in &g.children {
            match c {
                uki_format::Node::Group(cg) => art_paths(art, cg, &m, out),
                uki_format::Node::Shape { path, stroke: None, .. } => {
                    let Some(p) = art.paths.get(*path as usize) else { continue };
                    let mut p = p.clone();
                    for q in p.points.chunks_exact_mut(2) {
                        (q[0], q[1]) = m.apply(q[0], q[1]);
                    }
                    out.push(p);
                }
                _ => {}
            }
        }
    }
    if let NodeKind::Shape(s) = n.kind {
        if let Some(sr) = e.shape(s) {
            art_paths(sr.art(), &sr.art().root, m, out);
        }
    }
    for c in n.children.iter().filter(|c| c.props.visible && c.props.clip_depth <= 0) {
        mask_paths(e, c, &c.props.transform.then(m), out);
    }
}

impl Engine {
    pub(crate) fn patterns(&self, ch: &Character, tree: &mut RigNode) {
        // (each with the accessory copy it is on, None: a tab's item)
        let mut uses: Vec<(PatternUse, Option<usize>)> = Vec::new();
        uses.extend(ch.patterns.iter().map(|u| (u.clone(), None)));
        uses.extend(ch.copies.iter().enumerate().flat_map(|(k, c)| c.patterns.iter().map(move |u| (u.clone(), Some(k)))));
        let bulges = if uses.iter().any(|(u, _)| u.curve) { self.bulges(tree) } else { Vec::new() };
        for (k, (u, copy)) in uses.iter().enumerate() {
            let Some(def) = self.pack.stack.patterns.iter().find(|p| p.id == u.pattern) else { continue };
            if def.width <= 0.0 || def.height <= 0.0 || def.pieces.is_empty() {
                continue;
            }
            let paths = match copy {
                Some(c) => self.copy_pattern_paths(tree, ch, *c, u.slot),
                None => self.tab_pattern_paths(tree, ch, u),
            };
            // the tile times the layer's colour (white: as drawn); the colour's alpha fades the layer
            let tint = u.color.map(|c| {
                let mut t = Tint { mult: [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0], add: [0.0; 4] };
                crate::see_through(&mut t, c.3);
                t
            });
            // pattern space -> the piece's parent space: mirror and scale, turn, shift
            let (sn, cs) = u.angle.to_radians().sin_cos();
            let sc = if u.scale > 0.0 { u.scale } else { 1.0 };
            let (sx, sy) = (if u.mirror_x { -sc } else { sc }, if u.mirror_y { -sc } else { sc });
            let place = Affine([cs * sx, sn * sx, -sn * sy, cs * sy, u.x, u.y]);
            for p in paths {
                let p = self.where_drawn(tree, p);
                let Some(node) = tree.find(&p).filter(|n| n.props.visible && !n.props.is_mask) else { continue };
                // a tint on a group above the piece recolours everything inside it, tiles too: the tiles go beside
                // the outermost such group (the anchor), placed through the transforms in between
                let segs: Vec<&str> = p.split('/').collect();
                let mut a = segs.len();
                while a > 1 && tree.find(&segs[..a - 1].join("/")).is_some_and(|n| n.props.tint.is_some()) {
                    a -= 1;
                }
                // the grid's space: that of the nearest group patterns move with (`Stack::spaces`), so the pattern stays
                // put on a part however it turns, and an outfit's pieces on one part line up
                let wp = crate::util::world_of(tree, &p);
                let under = |g: &str| p.strip_prefix(g).is_some_and(|r| r.is_empty() || r.starts_with('/'));
                let space = match self.pack.stack.spaces.iter().filter(|s| under(&s.group)).max_by_key(|s| s.group.len()) {
                    None => Affine::IDENTITY,
                    Some(s) => {
                        let w = crate::util::world_of(tree, &s.group);
                        if s.rest {
                            self.rest_world(&s.group).inverse().then(&w)
                        } else if w.0[0] * w.0[3] - w.0[1] * w.0[2] < 0.0 {
                            // a mirrored group keeps the pattern's direction on screen
                            Affine::scale(-1.0, 1.0).then(&w)
                        } else {
                            w
                        }
                    }
                };
                // grid space -> the anchor's parent (where the tiles are put)
                let own = space.then(&crate::util::world_of(tree, &segs[..a - 1].join("/")).inverse());
                let back = place.inverse();
                // the piece's box in grid space
                let mut local = node.clone();
                local.props.transform = Affine::IDENTITY;
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                self.bounds(&local, &wp.then(&space.inverse()), &mut b);
                if b[0] > b[2] {
                    continue;
                }
                let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
                for (x, y) in [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])] {
                    let (px, py) = back.apply(x, y);
                    lo = [lo[0].min(px), lo[1].min(py)];
                    hi = [hi[0].max(px), hi[1].max(py)];
                }
                // the tile's own extent past its cell (pieces may stick out): one cell more each way
                let (i0, i1) = ((lo[0] / def.width).floor() as i64 - 1, (hi[0] / def.width).ceil() as i64 + 1);
                let (j0, j1) = ((lo[1] / def.height).floor() as i64 - 1, (hi[1] / def.height).ceil() as i64 + 1);
                if (i1 - i0) * (j1 - j0) > 4096 {
                    continue; // a tile far too small for the piece
                }
                let last = segs[a - 1].to_string();
                let parent = segs[..a - 1].join("/");
                // the anchor's parent in the character's own space (where the curved surfaces are)
                let parent_world = crate::util::world_of(tree, &parent);
                let mut kids = Vec::new();
                for j in j0..j1 {
                    for i in i0..i1 {
                        let cell = Affine::translate(i as f32 * def.width, j as f32 * def.height).then(&place).then(&own);
                        for (id, shape, m) in &def.pieces {
                            let mut n = RigNode { id: id.clone(), kind: NodeKind::Shape(*shape), depth: kids.len() as i32 + 1, props: Default::default(), children: Vec::new(), sprite: None };
                            n.props.transform = m.then(&cell);
                            n.props.visible = true;
                            n.props.tint = tint;
                            kids.push(n);
                        }
                    }
                }
                // the mask: the anchor cut down to the piece (the anchor's other pieces are not this slot's)
                let Some(anode) = tree.find(&segs[..a].join("/")) else { continue };
                fn keep_path(n: &mut RigNode, rest: &[&str]) {
                    let Some((first, more)) = rest.split_first() else { return };
                    if let Some(i) = n.children.iter().position(|c| c.id == *first) {
                        let mut c = n.children.swap_remove(i);
                        keep_path(&mut c, more);
                        n.children = vec![c];
                    }
                }
                let mut mask = anode.clone();
                keep_path(&mut mask, &segs[a..]);
                let par = if parent.is_empty() { Some(&mut *tree) } else { tree.find_mut(&parent) };
                let Some(par) = par else { continue };
                let Some(at) = par.children.iter().position(|c| c.id == last) else { continue };
                let depth = par.children[at].depth;
                // unique names: several pieces and layers may share one anchor
                let mut name = format!("{last}_pattern{k}");
                let mut q = 1;
                while par.children.iter().any(|c| c.id == name) {
                    name = format!("{last}_pattern{k}_{q}");
                    q += 1;
                }
                // after the anchor and the layers already put there: later layers draw on top
                let prefix = format!("{last}_pattern");
                let mut put = at + 1;
                while par.children.get(put).is_some_and(|c| c.id.starts_with(&prefix)) {
                    put += 1;
                }
                mask.id = format!("{name}_mask");
                mask.props.is_mask = true;
                let mask_path = if parent.is_empty() { mask.id.clone() } else { format!("{parent}/{}", mask.id) };
                // over each curved surface the piece overlaps: the tiles mapped onto the surface, inside its outline. What
                // lies under them there (the flat tiles, another surface's) is cut away rather than painted over: the
                // cloth may be see-through
                let mut over = Vec::new();
                if u.curve {
                    let mut wb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    self.bounds(&local, &wp, &mut wb);
                    over.extend(bulges.iter().enumerate().filter(|(_, bu)| !(wb[0] > bu.bbox[2] || wb[2] < bu.bbox[0] || wb[1] > bu.bbox[3] || wb[3] < bu.bbox[1])));
                }
                let mut bent = Vec::new();
                for (z, (q, bu)) in over.iter().enumerate() {
                    let mut tiles = kids.clone();
                    for n in &mut tiles {
                        let tw = n.props.transform.then(&parent_world);
                        self.bend(n, &tw, bu, *q);
                    }
                    let tiles = outside(tiles, over[z + 1..].iter().flat_map(|(_, o)| &o.holes));
                    let on = masked(format!("{name}_bent{q}"), 1, tiles, &mask_path);
                    bent.push(masked(format!("{name}_curve{q}"), depth, vec![on], &bu.outline));
                }
                let group = masked(name, depth, outside(kids, over.iter().flat_map(|(_, o)| &o.holes)), &mask_path);
                for (z, g) in bent.into_iter().enumerate() {
                    par.children.insert(put + z, g);
                }
                par.children.insert(put, group);
                par.children.insert(put, mask);
            }
        }
    }

    /// A piece's path, or for one drawn over another item: where it is then.
    fn where_drawn(&self, tree: &RigNode, p: String) -> String {
        let lifted = p.rsplit_once('/').filter(|_| tree.find(&p).is_some_and(|n| !n.props.visible))
            .and_then(|(part, id)| self.lifted_to(part).map(|g| format!("{g}/{id}")).find(|q| tree.find(q).is_some()));
        lifted.unwrap_or(p)
    }

    /// The colour areas of a character that have something drawn for a pattern layer to cover: (tab, slot) of the items
    /// worn, and (index in `Character::copies`, slot) of the accessory copies.
    pub fn pattern_areas(&self, ch: &Character) -> (Vec<(String, u8)>, Vec<(usize, u8)>) {
        let mut ch = ch.clone();
        ch.patterns.clear();
        ch.copies.iter_mut().for_each(|c| c.patterns.clear());
        let tree = self.build(&ch);
        let drawn = |paths: Vec<String>| {
            paths.into_iter().map(|p| self.where_drawn(&tree, p)).any(|p| {
                let mut n = &tree;
                for id in p.split('/') {
                    match n.children.iter().find(|c| c.id == id) {
                        Some(c) if c.props.visible && !c.props.is_mask => n = c,
                        _ => return false,
                    }
                }
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                self.bounds(n, &Affine::IDENTITY, &mut b);
                b[0] < b[2]
            })
        };
        let mut tabs = Vec::new();
        for t in &self.pack.tabs {
            let opt = ch.options.get(&t.name).copied().unwrap_or(t.default) as usize;
            let slots: std::collections::BTreeSet<u8> = t.bindings.iter().chain(self.shown_bindings(&tree, &ch, t, opt)).flatten().map(|b| b.slot).collect();
            for slot in slots {
                let u = PatternUse { tab: t.name.clone(), slot, ..Default::default() };
                if drawn(self.tab_pattern_paths(&tree, &ch, &u)) { tabs.push((u.tab, slot)); }
            }
        }
        // (an accessory's colours: 3, more on an add-on item)
        let copies = (0..ch.copies.len()).flat_map(|k| (0..8).map(move |s| (k, s))).filter(|&(k, s)| drawn(self.copy_pattern_paths(&tree, &ch, k, s))).collect();
        (tabs, copies)
    }

    /// The pieces a layer on a tab's worn item covers: those its slot colours, the tab's own and every other tab's piece
    /// coloured from this tab (a jacket's sleeves are tabs of their own taking the jacket's colours).
    fn tab_pattern_paths(&self, tree: &RigNode, ch: &Character, u: &PatternUse) -> Vec<String> {
        let mut paths: Vec<String> = Vec::new();
        let Some(tab) = self.tab_named(&u.tab) else { return paths };
        let opt = ch.options.get(&u.tab).copied().unwrap_or(tab.default);
        if !ch.worn.get(&u.tab).copied().unwrap_or(opt != tab.default || tab.worn) {
            return paths;
        }
        // a part (a sleeve) carries bindings for its parent's pieces too: its own pattern covers only the pieces
        // the parent does not colour itself (trousers list their hips, but in the leg's colour: those are the leg's)
        let parent_paths: std::collections::HashSet<&str> = tab.part_of.as_deref().and_then(|pn| self.tab_named(pn)).map(|pt| {
            let o = ch.options.get(&pt.name).copied().unwrap_or(pt.default) as usize;
            pt.bindings.get(o).into_iter().flatten().filter(|b| b.source.as_deref() != Some(tab.name.as_str())).map(|b| b.path.as_str()).collect()
        }).unwrap_or_default();
        for t in &self.pack.tabs {
            let o = ch.options.get(&t.name).copied().unwrap_or(t.default) as usize;
            for b in self.shown_bindings(tree, ch, t, o).into_iter().flatten() {
                let own = t.name == tab.name && (b.source.is_none() || b.source == tab.part_of);
                let from_here = own || b.source.as_deref() == Some(tab.name.as_str());
                if from_here && !parent_paths.contains(b.path.as_str()) && b.slot == u.slot && b.shade.is_none() && b.slot_expr.is_none() && !paths.contains(&b.path) {
                    paths.push(b.path.clone());
                }
            }
        }
        paths
    }

    /// The pieces a layer on an accessory copy covers, on both its sides: those the option binds to the slot, and those
    /// named after it (as the copy's colours reach them).
    fn copy_pattern_paths(&self, tree: &RigNode, ch: &Character, k: usize, slot: u8) -> Vec<String> {
        let mut out = Vec::new();
        let c = &ch.copies[k];
        let Some(fam) = self.accessory_named(&c.family) else { return out };
        let nth = ch.copies[..k].iter().filter(|x| x.family == c.family).count();
        let bindings = || fam.bindings.get(c.option as usize).into_iter().flatten();
        let bound: std::collections::HashSet<String> = bindings().map(|b| b.path.clone()).collect();
        fn named(roles: &uki_format::PieceRoles, n: &RigNode, at: &str, slot: u8, bound: &std::collections::HashSet<String>, out: &mut Vec<String>) {
            for c in &n.children {
                let p = if at.is_empty() { c.id.clone() } else { format!("{at}/{}", c.id) };
                if bound.contains(&p) {
                    continue;
                }
                if roles.item_slot(&c.id) == Some((slot, false)) {
                    out.push(p);
                } else {
                    named(roles, c, &p, slot, bound, out);
                }
            }
        }
        for id in self.copy_ids(ch, &format!("{}:{nth}", c.family)) {
            let Some(root) = crate::util::path_of_id(tree, &id, "") else { continue };
            let Some(node) = tree.find(&root) else { continue };
            let mut own: Vec<String> = bindings().filter(|b| b.slot == slot && b.shade.is_none()).map(|b| b.path.clone()).collect();
            named(&self.pack.piece_roles, node, "", slot, &bound, &mut own);
            out.extend(own.into_iter().map(|p| if p.is_empty() { root.clone() } else { format!("{root}/{p}") }));
        }
        out
    }

    /// Where the default character has a group patterns move with or a part effects sit on (worked out once).
    pub(crate) fn rest_world(&self, group: &str) -> Affine {
        let all = self.rest_worlds.get_or_init(|| {
            let tree = self.build_plain(&self.default_character());
            let places = self.pack.stack.effect_places.iter().flat_map(|p| std::iter::once(&p.parent).chain(&p.other));
            self.pack.stack.spaces.iter().filter(|s| s.rest).map(|s| &s.group).chain(places).chain(self.seat_parts()).map(|g| (g.clone(), crate::util::world_of(&tree, g))).collect()
        });
        all.get(group).copied().unwrap_or(Affine::IDENTITY)
    }

    /// Debug: a node's world bounds (its visibility aside) and whether it is visible.
    pub fn node_bounds_debug(&self, tree: &RigNode, path: &str) -> ([f32; 4], bool) {
        let Some(n) = tree.find(path) else { return ([0.0; 4], false) };
        fn shown(n: &RigNode) -> RigNode { let mut c = n.clone(); c.props.visible = true; c.props.is_mask = false; c.props.clip_depth = 0; c.children = n.children.iter().map(shown).collect(); c }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let parent = path.rsplit_once('/').map(|x| x.0).unwrap_or("");
        self.bounds(&shown(n), &crate::util::world_of(tree, parent), &mut b);
        (b, n.props.visible)
    }

    /// The pack's curved surfaces as this build shows them (hidden ones too: a breast under a top still shapes it).
    fn bulges(&self, tree: &mut RigNode) -> Vec<Bulge> {
        let mut out = Vec::new();
        // the holes' outer edge: round everything the character draws
        let mut all = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for c in &tree.children {
            self.bounds(c, &Affine::IDENTITY, &mut all);
        }
        let mut masks = Vec::new();
        for s in &self.pack.stack.curves {
            let Some(outline) = tree.find(&s.outline) else { continue };
            if tree.find(&s.centre).is_none() {
                continue;
            }
            // the outline as drawn, its visibility aside
            fn shown(n: &RigNode) -> RigNode {
                let mut c = n.clone();
                c.props.visible = true;
                c.props.is_mask = false;
                c.children = n.children.iter().map(shown).collect();
                c
            }
            let mut pts = Vec::new();
            self.outline_points(&shown(outline), &crate::util::world_of(tree, &s.outline), &mut pts);
            let c = crate::util::world_of(tree, &s.centre).apply(0.0, 0.0);
            let Some(radial) = Radial::new(&pts, Some(c)) else { continue };
            let reach = radial.r.iter().cloned().fold(0.0f32, f32::max) + 1.0;
            let mut paths = Vec::new();
            mask_paths(self, outline, &crate::util::world_of(tree, &s.outline), &mut paths);
            let holes = paths.into_iter().map(|p| {
                let id = format!("pattern_outside{}", masks.len());
                masks.push(self.hole(id.clone(), p, all));
                id
            }).collect();
            out.push(Bulge { outline: s.outline.clone(), holes, bbox: [c.0 - reach, c.1 - reach, c.0 + reach, c.1 + reach], radial, beside: None });
        }
        for i in 0..out.len() {
            let c = out[i].radial.c;
            let near = |o: &Bulge| {
                let (dx, dy) = (o.radial.c.0 - c.0, o.radial.c.1 - c.1);
                let d = (dx * dx + dy * dy).sqrt().max(1e-4);
                // both outlines' reach towards each other, as a part of the way: from 0.8 the cloth between is pulled along
                let reach = (out[i].radial.at(o.radial.c) + o.radial.at(c)) / d;
                ((dx / d, dy / d), ((reach - 0.8) / 0.15).clamp(0.0, 1.0))
            };
            let best = out.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| near(o)).max_by(|a, b| a.1.total_cmp(&b.1));
            out[i].beside = best.filter(|b| b.1 > 0.0);
        }
        tree.children.extend(masks);
        out
    }

    /// A mask that lets through everything in a box but the inside of a path: both in one even-odd fill.
    fn hole(&self, id: String, mut p: uki_format::Path, all: [f32; 4]) -> RigNode {
        use std::hash::{Hash, Hasher};
        use uki_format::Verb;
        let (x0, y0, x1, y1) = (all[0] - 5.0, all[1] - 5.0, all[2] + 5.0, all[3] + 5.0);
        p.verbs.extend([Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close]);
        p.points.extend([x0, y0, x1, y0, x1, y1, x0, y1]);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        "pattern-outside".hash(&mut h);
        p.verbs.iter().for_each(|v| std::mem::discriminant(v).hash(&mut h));
        p.points.iter().for_each(|v| v.to_bits().hash(&mut h));
        let mut art = uki_format::Art::default();
        art.root.alpha = 1.0;
        art.root.children = vec![uki_format::Node::Shape { path: 0, paint: uki_format::Paint::Solid(uki_format::Rgba(0, 0, 0, 255)), stroke: None }];
        art.paths = vec![p];
        let mut n = RigNode { id, kind: NodeKind::Shape(self.add_shape((u32::MAX, h.finish()), art)), depth: 0, props: Default::default(), children: Vec::new(), sprite: None };
        n.props.visible = true;
        n.props.is_mask = true;
        n
    }

    /// A tile piece (`world`: its transform to the character's own space) mapped onto a curved surface, as a shape
    /// made for this build; pieces away from it stay as they are (the outline clips them anyway).
    fn bend(&self, n: &mut RigNode, world: &Affine, bu: &Bulge, q: usize) {
        let NodeKind::Shape(i) = n.kind else { return };
        let Some(sr) = self.shape(i) else { return };
        let Some(sb) = sr.bounds() else { return };
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for (x, y) in [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3]), (sb[2], sb[3])] {
            let (px, py) = world.apply(x, y);
            lo = [lo[0].min(px), lo[1].min(py)];
            hi = [hi[0].max(px), hi[1].max(py)];
        }
        // cloth that wraps round reaches up to a quarter turn past the outline: tiles further out stay unseen
        let m = bu.radial.r.iter().cloned().fold(0.0f32, f32::max) * 0.6;
        if lo[0] > bu.bbox[2] + m || hi[0] < bu.bbox[0] - m || lo[1] > bu.bbox[3] + m || hi[1] < bu.bbox[1] - m {
            n.props.visible = false;
            return;
        }
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        ("pattern-bend", q).hash(&mut h);
        for v in world.0.iter().chain(bu.radial.r.iter()).chain(&[bu.radial.c.0, bu.radial.c.1]) {
            v.to_bits().hash(&mut h);
        }
        let art = project_art(sr.art(), world, &|p| bu.map(p));
        n.kind = NodeKind::Shape(self.add_shape((i, h.finish()), art));
    }
}
