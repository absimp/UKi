//! One item apart from the rest of the character (the asset editor's view): two pictures from one build, in one
//! fixed canvas: the item's own pieces, and the whole character. Shown as `a * whole + (1 - a) * item` (premultiplied),
//! the rest of the character is evenly see-through at `a` (one flat picture: no seams), the item solid where nothing
//! covers it, and what covers it (a face over back hair) see-through over it.
use std::collections::HashSet;

use super::*;

/// The frame a node shows (1-based) when it and every node above it are visible; None when it is not in the picture.
pub fn shown_frame(tree: &RigNode, path: &str) -> Option<u16> {
    let mut n = tree;
    if !n.props.visible {
        return None;
    }
    for seg in path.split('/') {
        n = n.children.iter().find(|c| c.id == seg)?;
        if !n.props.visible {
            return None;
        }
    }
    Some(n.props.frame.max(1))
}

impl Engine {
    /// Where the tab's items live: the rig paths any of its options edits (the default item is often the base tree's
    /// own art, with no edits of its own).
    fn item_roots(&self, tab: &str) -> Vec<String> {
        let Some(t) = self.tab_named(tab) else { return Vec::new() };
        // (and parts of another tab its items can draw: a glove's hand)
        let mut out: Vec<String> = self.pack.stack.shared_parts.iter().filter(|p| p.tab == t.name).map(|p| p.path.clone()).collect();
        for op in t.options.iter().flatten() {
            match op {
                uki_format::Op::Replace { path, .. } => out.push(path.clone()),
                uki_format::Op::Children { path, list } => {
                    for c in list {
                        match c {
                            uki_format::ChildRef::New(n) => out.push(format!("{path}/{}", n.id)),
                            uki_format::ChildRef::Keep(id) => out.push(format!("{path}/{id}")),
                        }
                    }
                }
                uki_format::Op::Set { path, .. } => out.push(path.clone()),
                _ => {}
            }
        }
        // (pieces of them drawn over another item)
        let lifted: Vec<String> = out.iter().flat_map(|p| self.lifted_to(p)).collect();
        out.extend(lifted);
        out.sort();
        out.dedup();
        out
    }

    /// (item, whole character) drawn into the canvas `opt.canvas` (required). None without a canvas.
    pub fn render_isolated(&self, ch: &Character, opt: &RenderOptions, tab: &str) -> Option<(Image, Image)> {
        let c = opt.canvas?;
        let tree = self.build(ch);
        let r = tree.props.transform.0;
        let ss = uki_render::supersample();
        let ssf = ss as f32;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale * ssf, opt.scale * ssf));
        let mut world = HashMap::new();
        world_matrices(&tree, "", &placement, &mut world);
        let shift = Affine::translate(c.x * ssf, c.y * ssf);
        for m in world.values_mut() {
            *m = m.then(&shift);
        }
        let root_placement = placement.then(&shift);
        let mine = self.item_shapes(ch, &tree, tab);
        let (w, h) = (c.width.max(1), c.height.max(1));
        let draw = |shapes: Option<&HashSet<usize>>| {
            let keep = shapes.map(|s| layers::keep_of(&tree, s));
            let canvas = downsample(self.draw_banded(&tree, &world, &root_placement, w * ss, h * ss, opt.threads, keep.as_ref()), ss);
            Image { width: w, height: h, rgba: canvas.to_rgba(), origin: (c.x, c.y), canvas }
        };
        Some((draw(Some(&mine)), draw(None)))
    }

    /// `render_isolated` as draw lists for a graphics card, on `render`'s frame (no supersampling: the card
    /// smooths edges itself): (item alone, whole character, the item's box in output pixels [x0, y0, x1, y1]).
    /// The editor shows `a * whole + (1 - a) * item`; only that mix is redone when `a` changes.
    pub fn isolated_draw_lists(&self, ch: &Character, opt: &RenderOptions, tab: &str) -> (DrawList, DrawList, Option<[f32; 4]>) {
        let tree = self.build(ch);
        let (w, h, world, root_placement, origin) = self.frame(&tree, opt);
        let mine = self.item_shapes(ch, &tree, tab);
        let keep = layers::keep_of(&tree, &mine);
        let record = |only: Option<&HashSet<usize>>| {
            let mut out = DrawList { width: w, height: h, origin, cmds: Vec::new() };
            let mut rec = drawlist::Recorder { engine: self, root: &tree, world: &world, out: &mut out.cmds, w: w as f32, h: h as f32, only };
            rec.node(&tree, &root_placement, &Tint::IDENTITY);
            out
        };
        let (item, whole) = (record(Some(&keep)), record(None));
        // the item's box: its paths' corners through their transforms, cut to the clips they sit in (a belt piece is a
        // large shape trimmed by its clip)
        let corners = |shape: u32, path: u32, t: &Affine| -> Option<[f32; 4]> {
            let pb = self.pack.shapes.get(shape as usize).and_then(|a| a.paths.get(path as usize)).and_then(|p| p.bounds())?;
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for (x, y) in [(pb[0], pb[1]), (pb[2], pb[1]), (pb[0], pb[3]), (pb[2], pb[3])] {
                let (x, y) = t.apply(x, y);
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
            Some(b)
        };
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        // each open clip's box (union of its paths); nested clips each cut
        let mut clips: Vec<Option<[f32; 4]>> = Vec::new();
        for c in &item.cmds {
            let (shape, path, t) = match c {
                DrawCmd::Fill { shape, path, transform, .. } | DrawCmd::Stroke { shape, path, transform, .. } => (*shape, *path, transform),
                DrawCmd::ClipPush { paths } => {
                    let mut u: Option<[f32; 4]> = None;
                    for (s, p, m) in paths {
                        if let Some(x) = corners(*s, *p, m) {
                            u = Some(u.map_or(x, |u| [u[0].min(x[0]), u[1].min(x[1]), u[2].max(x[2]), u[3].max(x[3])]));
                        }
                    }
                    clips.push(u);
                    continue;
                }
                DrawCmd::ClipPop => {
                    clips.pop();
                    continue;
                }
                _ => continue,
            };
            let Some(mut x) = corners(shape, path, t) else { continue };
            for c in clips.iter().flatten() {
                x = [x[0].max(c[0]), x[1].max(c[1]), x[2].min(c[2]), x[3].min(c[3])];
            }
            if x[0] > x[2] || x[1] > x[3] {
                continue;
            }
            b = [b[0].min(x[0]), b[1].min(x[1]), b[2].max(x[2]), b[3].max(x[3])];
        }
        let bx = (b[0] <= b[2]).then(|| [b[0].max(0.0), b[1].max(0.0), b[2].min(w as f32), b[3].min(h as f32)]);
        (item, whole, bx)
    }

    /// The node ids of one worn accessory copy, for an item named `<family>:<n>` (the family's n-th copy in the
    /// character, from 0, as `render_layers` names them): "<copy_id><slot>_0" and "_1".
    pub(crate) fn copy_ids(&self, ch: &Character, item: &str) -> Vec<String> {
        let Some((fam, n)) = item.rsplit_once(':') else { return Vec::new() };
        let (Some(f), Ok(n)) = (self.accessory_named(fam), n.parse::<usize>()) else { return Vec::new() };
        let Some(c) = ch.copies.iter().filter(|c| &*c.family == fam).nth(n) else { return Vec::new() };
        let slot = c.settings.get("slot").map_or(n, |&s| s.max(0) as usize);
        (0..2).map(|s| format!("{}{slot}_{s}", f.copy_id)).collect()
    }

    /// Addresses of every shape under one of the item's roots: a tab's, or one worn copy's (`<family>:<n>`).
    fn item_shapes(&self, ch: &Character, tree: &RigNode, tab: &str) -> HashSet<usize> {
        let roots = self.item_roots(tab);
        let ids = self.copy_ids(ch, tab);
        let mut mine = HashSet::new();
        fn walk(n: &RigNode, path: &str, inside: bool, roots: &[String], ids: &[String], mine: &mut HashSet<usize>) {
            let inside = inside || roots.iter().any(|r| r == path) || ids.iter().any(|i| *i == n.id);
            if inside && matches!(n.kind, NodeKind::Shape(_)) {
                mine.insert(n as *const RigNode as usize);
            }
            for k in &n.children {
                let p = if path.is_empty() { k.id.clone() } else { format!("{path}/{}", k.id) };
                walk(k, &p, inside, roots, ids, mine);
            }
        }
        walk(tree, "", false, &roots, &ids, &mut mine);
        mine
    }

    /// Where a rig node's own units land in the canvas picture `render` gives with these options (`opt.canvas`
    /// required): node units -> output pixels. The asset editor draws its editing view through it.
    pub fn node_matrix(&self, ch: &Character, opt: &RenderOptions, path: &str) -> Option<Affine> {
        let c = opt.canvas?;
        let tree = self.build(ch);
        let r = tree.props.transform.0;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale, opt.scale)).then(&Affine::translate(c.x, c.y));
        let mut world = HashMap::new();
        world_matrices(&tree, "", &placement, &mut world);
        world.get(path).copied()
    }

    /// The inputs the frame and placement rules of a node read (sliders, number inputs, tabs), in rule order.
    fn rule_inputs(&self, path: &str) -> Vec<String> {
        let seg_eq = |r: &str, p: &str| r == p || (r.contains('*') && {
            let (a, b) = r.split_once('*').unwrap_or((r, ""));
            p.len() >= a.len() + b.len() && p.starts_with(a) && p.ends_with(b) && p[a.len()..p.len() - b.len()].chars().all(|c| c.is_ascii_digit())
        });
        let related = |rp: &str| {
            let (a, b): (Vec<&str>, Vec<&str>) = (rp.split('/').collect(), path.split('/').collect());
            let n = a.len().min(b.len());
            n >= 2 && a[..n].iter().zip(&b[..n]).all(|(x, y)| seg_eq(x, y))
        };
        let mut names: Vec<String> = Vec::new();
        let mut add = |n: &str| if !n.is_empty() && !names.iter().any(|x| x == n) { names.push(n.to_string()) };
        for r in self.pack.option_sets.iter().filter(|r| related(&r.path)) {
            add(&r.tab);
            for w in &r.when {
                for t in [&w.tab, &w.worn, &w.index_tab].into_iter().flatten() {
                    add(t);
                }
            }
            for e in [&r.expr, &r.when_expr].into_iter().flatten() {
                for f in ["slider(", "opt(", "set(", "worn("] {
                    let mut rest = e.as_str();
                    while let Some(i) = rest.find(f) {
                        rest = &rest[i + f.len()..];
                        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                        add(&name);
                    }
                }
            }
        }
        names
    }

    /// For each node in `paths`, the frames it shows and a character close to `ch` showing each (1-based frame ->
    /// character): one input changed at a time first, then random pairs. Inputs: what the nodes' rules read, then
    /// `more` (sliders, number inputs or tabs), `skip` left out. At most `budget` builds. (The asset editor: choosing
    /// a frame poses the character so it shows it.) `frames`: per path its frame count, if known: the search stops
    /// once every frame is found. In slices: `PoseSearch`.
    pub fn frame_poses(&self, ch: &Character, paths: &[String], more: &[String], skip: &[String], budget: usize, frames: &[Option<u16>]) -> Vec<std::collections::BTreeMap<u16, Character>> {
        let mut s = self.frame_search(ch, paths, more, skip, budget, frames);
        while !s.step(self, usize::MAX) {}
        s.out
    }

    /// `frame_poses` as a search run in slices (`PoseSearch::step`), so a caller can do other work between them.
    pub fn frame_search(&self, ch: &Character, paths: &[String], more: &[String], skip: &[String], budget: usize, frames: &[Option<u16>]) -> PoseSearch<u16> {
        PoseSearch::new(self, ch, paths, more, skip, budget, shown_frame, Some, frames.to_vec())
    }

    /// As `frame_poses`, keyed by the symbol (sprite) each node shows: a pose part's own symbol per limb pose, and a
    /// character showing it.
    pub fn symbol_poses(&self, ch: &Character, paths: &[String], more: &[String], skip: &[String], budget: usize) -> Vec<std::collections::BTreeMap<u32, Character>> {
        fn sym(t: &RigNode, p: &str) -> Option<u32> {
            shown_frame(t, p)?;
            t.find(p)?.sprite
        }
        let mut s = PoseSearch::new(self, ch, paths, more, skip, budget, sym, |_| None, Vec::new());
        while !s.step(self, usize::MAX) {}
        s.out
    }

    /// The worn items among `candidates` seen over the tab's item: where the item is with every candidate off, the
    /// picture changes when that one is taken off (drawn over it, or hiding or reshaping pieces of it; a body item such
    /// as the chest is partly drawn by the clothes over it). Measured on small pictures. For the asset editor, which
    /// takes them off while the item is edited.
    pub fn covering(&self, ch: &Character, tab: &str, candidates: &[String]) -> Vec<String> {
        // coarse masks are enough: no supersampling
        uki_render::with_supersample(1, || self.covering_ss(ch, tab, candidates))
    }

    fn covering_ss(&self, ch: &Character, tab: &str, candidates: &[String]) -> Vec<String> {
        let worn = |c: &Character, t: &str| {
            self.tab_named(t).is_some_and(|x| c.worn.get(t).copied().unwrap_or(c.options.get(t).copied().unwrap_or(x.default) != x.default || x.worn))
        };
        let opt = RenderOptions { scale: 0.5, padding: 0, threads: 1, focus: None, canvas: Some(crate::CanvasSpec { width: 300, height: 240, x: 150.0, y: 220.0 }) };
        let cands: Vec<&String> = candidates.iter().filter(|t| t.as_str() != tab && worn(ch, t)).collect();
        // where the item is, bare
        let mut bare = ch.clone();
        for t in &cands {
            bare.worn.insert((*t).clone(), false);
        }
        let Some((item, _)) = self.render_isolated(&bare, &opt, tab) else { return Vec::new() };
        let mask: Vec<usize> = item.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 128).map(|(i, _)| i).collect();
        if mask.is_empty() {
            return Vec::new();
        }
        // the pictures compared are cropped to the item's box (only its pixels are compared)
        let w = 300usize;
        let (x0, x1) = mask.iter().fold((usize::MAX, 0), |(a, b), &i| (a.min(i % w), b.max(i % w)));
        let (y0, y1) = (mask[0] / w, mask[mask.len() - 1] / w);
        let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
        let mask: Vec<usize> = mask.iter().map(|&i| (i / w - y0) * bw + (i % w - x0)).collect();
        let opt = RenderOptions { canvas: Some(crate::CanvasSpec { width: bw as u32, height: bh as u32, x: 150.0 - x0 as f32, y: 220.0 - y0 as f32 }), ..opt };
        // in rounds: with the jacket off, the shirt under it is seen over the item
        let mut out: Vec<String> = Vec::new();
        let mut cur = ch.clone();
        loop {
            let whole = self.render(&cur, &opt);
            let mut found = Vec::new();
            for t in cands.iter().filter(|t| !out.contains(t)) {
                let mut c = cur.clone();
                c.worn.insert((*t).clone(), false);
                let w = self.render(&c, &opt);
                let changed = mask.iter().filter(|&&i| (0..4).any(|k| (whole.rgba[i * 4 + k] as i32 - w.rgba[i * 4 + k] as i32).abs() > 24)).count();
                if changed > 8 + mask.len() / 100 {
                    found.push((*t).clone());
                }
            }
            if found.is_empty() {
                break;
            }
            for t in found {
                cur.worn.insert(t.clone(), false);
                out.push(t);
            }
        }
        out
    }
}

/// A pose search in progress (`Engine::frame_search`): `step` runs it a slice at a time; `out` holds what is found
/// so far (per path: key -> a character showing it).
pub struct PoseSearch<K: Ord + Copy> {
    ch: Character,
    paths: Vec<String>,
    key: fn(&RigNode, &str) -> Option<K>,
    /// a key as a frame number (for `want`)
    frame_of: fn(K) -> Option<u16>,
    /// per path its key count when known: done once keys 1..=n are all found (frames)
    want: Vec<Option<u16>>,
    /// (name, is a tab, values)
    inputs: Vec<(String, bool, Vec<i32>)>,
    base: Vec<Option<K>>,
    pub out: Vec<std::collections::BTreeMap<K, Character>>,
    builds: usize,
    budget: usize,
    /// next input of the one-at-a-time phase and its next value; inputs.len() = the pairs phase
    next: usize,
    next_value: usize,
    useful: Vec<usize>,
    seed: u64,
    /// pairs: found count at the last new find, builds since
    last: usize,
    since: usize,
    finished: bool,
}

/// Pairs stop after this many builds in a row that find nothing new.
const STALL: usize = 300;

impl<K: Ord + Copy> PoseSearch<K> {
    #[allow(clippy::too_many_arguments)]
    fn new(e: &Engine, ch: &Character, paths: &[String], more: &[String], skip: &[String], budget: usize, key: fn(&RigNode, &str) -> Option<K>, frame_of: fn(K) -> Option<u16>, want: Vec<Option<u16>>) -> Self {
        let mut names: Vec<String> = Vec::new();
        for p in paths {
            for n in e.rule_inputs(p) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        for m in more {
            if !names.contains(m) {
                names.push(m.clone());
            }
        }
        names.retain(|n| !skip.contains(n));
        // each input's values: a tab's options, a slider in up to 24 steps
        let inputs: Vec<(String, bool, Vec<i32>)> = names.iter().filter_map(|n| {
            if let Some(t) = e.tab_named(n) {
                return Some((n.clone(), true, (0..t.options.len().min(96) as i32).collect()));
            }
            let r = e.slider_named(n).map(|s| s.range).or_else(|| e.input_named(n).map(|s| s.range))?;
            let step = (r / 24).max(1);
            Some((n.clone(), false, (0..=r).step_by(step as usize).collect()))
        }).collect();
        let t = e.build(ch);
        let base = paths.iter().map(|p| key(&t, p)).collect();
        let mut s = PoseSearch { ch: ch.clone(), paths: paths.to_vec(), key, frame_of, want, inputs, base, out: vec![std::collections::BTreeMap::new(); paths.len()], builds: 0, budget, next: 0, next_value: 0, useful: Vec::new(), seed: 0x9E37_79B9_7F4A_7C15, last: 0, since: 0, finished: false };
        s.look(e, ch.clone());
        s.finished = s.done();
        s
    }

    /// Whether every wanted key is found.
    fn done(&self) -> bool {
        !self.want.is_empty() && self.out.iter().enumerate().all(|(k, m)| self.want.get(k).copied().flatten().is_some_and(|n| (1..=n).all(|f| self.has(m, f))))
    }

    fn has(&self, m: &std::collections::BTreeMap<K, Character>, f: u16) -> bool {
        m.keys().any(|k| (self.frame_of)(*k) == Some(f))
    }

    /// Build a character; record what each node shows. Whether any node shows another key than on the start.
    fn look(&mut self, e: &Engine, c: Character) -> bool {
        let tree = e.build(&c);
        let mut moved = false;
        for (k, p) in self.paths.iter().enumerate() {
            if let Some(f) = (self.key)(&tree, p) {
                moved |= Some(f) != self.base[k];
                self.out[k].entry(f).or_insert_with(|| c.clone());
            }
        }
        moved
    }

    fn with(&self, i: usize, v: i32, c: &mut Character) {
        let (n, tab, _) = &self.inputs[i];
        // a tab tried is also put on (a part of the bra shows only with the bra worn)
        if *tab {
            c.options.insert(n.clone(), v as u32);
            c.worn.insert(n.clone(), true);
        } else {
            c.sliders.insert(n.clone(), v);
        }
    }

    /// Run about `slice` more builds (a whole input of the first phase at least). True when the search is over.
    pub fn step(&mut self, e: &Engine, slice: usize) -> bool {
        if self.finished {
            return true;
        }
        let stop = self.builds.saturating_add(slice.max(1));
        // one input at a time; the inputs that change a frame are the ones pairs are made of
        while self.next < self.inputs.len() {
            if self.builds >= self.budget / 2 {
                self.next = self.inputs.len();
            } else {
                let i = self.next;
                let vi = self.next_value;
                if vi < self.inputs[i].2.len() {
                    self.builds += 1;
                    self.next_value += 1;
                    let mut c = self.ch.clone();
                    self.with(i, self.inputs[i].2[vi], &mut c);
                    if self.look(e, c) && !self.useful.contains(&i) {
                        self.useful.push(i);
                    }
                    if self.next_value < self.inputs[i].2.len() {
                        if self.builds >= stop {
                            return false;
                        }
                        continue;
                    }
                }
                // this input done
                (self.next, self.next_value) = (i + 1, 0);
                if self.done() {
                    self.finished = true;
                    return true;
                }
            }
            if self.next == self.inputs.len() {
                if self.useful.len() < 2 {
                    self.useful = (0..self.inputs.len()).collect();
                }
                self.last = self.out.iter().map(|m| m.len()).sum();
            }
            if self.builds >= stop {
                return false;
            }
        }
        // random pairs (a fixed seed: the same table every time)
        while self.builds < self.budget && self.useful.len() >= 2 && self.since < STALL {
            if self.builds >= stop {
                return false;
            }
            self.builds += 1;
            let n = self.useful.len();
            let (ra, rb) = (self.rnd(n), self.rnd(n));
            let (a, b) = (self.useful[ra], self.useful[rb]);
            if a == b {
                continue;
            }
            let mut c = self.ch.clone();
            let (na, nb) = (self.inputs[a].2.len(), self.inputs[b].2.len());
            let (ia, ib) = (self.rnd(na), self.rnd(nb));
            let (va, vb) = (self.inputs[a].2[ia], self.inputs[b].2[ib]);
            self.with(a, va, &mut c);
            self.with(b, vb, &mut c);
            self.look(e, c);
            let now: usize = self.out.iter().map(|m| m.len()).sum();
            if now > self.last {
                (self.last, self.since) = (now, 0);
                if self.done() {
                    break;
                }
            } else {
                self.since += 1;
            }
        }
        self.finished = true;
        true
    }

    fn rnd(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % n.max(1) as u64) as usize
    }
}
