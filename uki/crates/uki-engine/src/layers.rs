//! Layered output: the dressed picture split into layers in draw order, so a game can change one piece of
//! clothing (torn, wet, dirty) and stack the layers back. Stacking every normal layer in order gives the normal
//! picture (a layer whose `blend` is not Normal is composited with that blend mode, e.g. multiply).
//!
//! Which item owns a piece is found by building the character again with that item taken off: the pieces that go
//! away are the item's. Items are tabs and worn accessory copies; everything not owned by a listed item is the body
//! (owner None). Which items get layers is pack data (`layer_items`) or the caller's list, so the engine knows no
//! item names.
//!
//! Some items hide pieces they cover: a bare foot under socks, a bra's straps under a top. Those pieces come as
//! extra layers with `under` = the items that hide them (and `owner` = whose pieces they are, None = body), drawn
//! from the character without those items and placed just under them. They are not part of the normal picture, so
//! a caller shows them only when one of those items is see-through, torn or gone.
use std::collections::{HashMap, HashSet};

use super::*;

/// One layer: a run of pieces with the same owner, cropped to what it draws.
pub struct Layer {
    /// the tab whose pieces these are; None = body (everything not owned by a listed tab)
    pub owner: Option<String>,
    /// pieces these tabs hide while worn (not part of the normal picture: show them when one of these items is
    /// see-through, torn or gone); empty = a normal layer
    pub under: Vec<String>,
    /// how to composite the layer onto the ones below
    pub blend: Blend,
    /// place of the crop in the full picture
    pub x: u32,
    pub y: u32,
    pub image: Image,
}

/// All layers of one picture (bottom first), all in one `width` x `height` frame.
pub struct Layers {
    pub width: u32,
    pub height: u32,
    /// where the character's anchor landed, in picture pixels
    pub origin: (f32, f32),
    pub layers: Vec<Layer>,
}

/// A drawn shape: path, address, nearest blend group (address, mode).
type Drawn = (String, usize, Option<(usize, Blend)>);

/// Shapes in draw order. Skips what the drawer skips (hidden pieces, masks, clip layers).
fn drawn(n: &RigNode, path: &str, blend: Option<(usize, Blend)>, out: &mut Vec<Drawn>) {
    if !n.props.visible || n.props.is_mask || n.props.clip_depth > 0 {
        return;
    }
    let me = n as *const RigNode as usize;
    let blend = if n.props.blend != Blend::Normal { Some((me, n.props.blend)) } else { blend };
    if let NodeKind::Shape(_) = n.kind {
        out.push((path.to_string(), me, blend));
    }
    for c in &n.children {
        drawn(c, &join(path, &c.id), blend, out);
    }
}

/// Addresses of every node on the way to one of `shapes` (the shapes included).
fn keep_set(n: &RigNode, shapes: &HashSet<usize>, out: &mut HashSet<usize>) -> bool {
    let me = n as *const RigNode as usize;
    let mut any = shapes.contains(&me);
    for c in &n.children {
        any |= keep_set(c, shapes, out);
    }
    if any {
        out.insert(me);
    }
    any
}

/// Pieces the dressed picture hides: a tree they show in, and runs of them (addresses in that tree), each with the
/// index in the dressed draw order it goes before, the tabs that hide it and its owner (None = body).
struct Under {
    tree: RigNode,
    runs: Vec<(usize, Vec<usize>, Option<usize>, HashSet<usize>)>,
}

/// Who owns what, kept from the last layered render: finding it takes a build per worn item and more, but it only
/// changes with what is worn. Reused when the outfit (`key`: everything but colours, sliders, frames, opacities)
/// and the drawn pieces (`order`) are the same; the hidden pieces' trees are still built anew (they follow the pose).
/// Outfit / pose combinations remembered (an animation cycling through a few poses finds each once).
const LAYER_CACHE_SIZE: usize = 8;

pub(crate) struct LayerCache {
    key: String,
    order: Vec<String>,
    owner: HashMap<String, usize>,
    /// per hidden-piece tree: units off, and its runs with shapes by path
    unders: Vec<(Vec<usize>, Vec<(usize, Vec<usize>, Option<usize>, Vec<String>)>)>,
}

/// The outfit part of a character (what decides who owns what), in a fixed order.
fn outfit_key(ch: &Character, items: &[String]) -> String {
    fn sorted<V: std::fmt::Debug>(m: &HashMap<String, V>) -> String {
        let mut v: Vec<String> = m.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
        v.sort();
        v.join(",")
    }
    let mut s = format!("{items:?}|{}|{}|", sorted(&ch.options), sorted(&ch.worn));
    let settings: HashMap<String, String> = ch.settings.iter().map(|(k, v)| (k.clone(), sorted(v))).collect();
    s.push_str(&sorted(&settings));
    for c in &ch.copies {
        s.push_str(&format!("|{}/{}/{:?}/{}/{:?}/{}/{}", c.family, c.option, c.attach, c.sides, c.depth, c.turn, sorted(&c.settings)));
    }
    s
}

/// `f` over `items`, results in order; on several threads when `multi` (each takes the next item in turn).
pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], multi: bool, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = if multi { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(items.len()) } else { 1 };
    if threads <= 1 {
        return items.iter().map(&f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut got = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= items.len() {
                            break got;
                        }
                        got.push((i, f(&items[i])));
                    }
                })
            })
            .collect();
        for h in hs {
            for (i, r) in h.join().expect("worker thread") {
                out[i] = Some(r);
            }
        }
    });
    out.into_iter().map(|r| r.expect("every item done")).collect()
}

/// Path per drawn address of a tree.
fn path_of_addr(list: &[Drawn]) -> HashMap<usize, String> {
    list.iter().map(|(p, a, _)| (*a, p.clone())).collect()
}

/// Runs of pieces drawn in `rest` but not in the dressed picture (and not found before), in `rest`'s order. A run goes
/// just under the first piece of one of its tabs after the last shared piece before it, else just under the next
/// shared piece. `cover`: the tabs that hide a piece (none = skipped); `own`: whose piece it is.
fn hidden_runs(rest: &[Drawn], full: &HashMap<&str, usize>, order: &[Drawn], owner: &HashMap<String, usize>, hidden: &mut HashSet<String>, cover: &dyn Fn(&str) -> Vec<usize>, own: &dyn Fn(&str) -> Option<usize>) -> Vec<(usize, Vec<usize>, Option<usize>, HashSet<usize>)> {
    let place = |prev: usize, at: usize, tabs: &[usize]| (prev..at).find(|k| owner.get(&order[*k].0).is_some_and(|o| tabs.contains(o))).unwrap_or(at);
    let mut runs = Vec::new();
    let mut groups: Vec<(Vec<usize>, Option<usize>, HashSet<usize>)> = Vec::new();
    let mut prev = 0;
    for (p, a, _) in rest {
        if let Some(&at) = full.get(p.as_str()) {
            for (tabs, o, set) in groups.drain(..) {
                runs.push((place(prev, at, &tabs), tabs, o, set));
            }
            prev = at;
        } else if !hidden.contains(p) {
            let tabs = cover(p);
            if tabs.is_empty() {
                continue;
            }
            hidden.insert(p.clone());
            let o = own(p);
            match groups.last_mut() {
                Some((t, lo, set)) if *t == tabs && *lo == o => {
                    set.insert(*a);
                }
                _ => groups.push((tabs, o, HashSet::from([*a]))),
            }
        }
    }
    for (tabs, o, set) in groups {
        runs.push((place(prev, order.len(), &tabs), tabs, o, set));
    }
    runs
}

/// One layer to draw: shapes (addresses in `LayerPlan::trees[tree]`) and what the caller is told about them.
pub(crate) struct PlanRun {
    pub tree: usize,
    pub owner: Option<String>,
    pub under: Vec<String>,
    pub blend: Blend,
    pub shapes: HashSet<usize>,
}

/// The layers of one picture before drawing, bottom first, in one `width` x `height` frame. `trees[0]` is the
/// dressed character; the others show pieces it hides.
pub(crate) struct LayerPlan {
    pub width: u32,
    pub height: u32,
    pub origin: (f32, f32),
    placement: Affine,
    shift: Affine,
    pub root_placement: Affine,
    pub trees: Vec<RigNode>,
    pub runs: Vec<PlanRun>,
}

impl LayerPlan {
    /// Node path -> frame pixels for one of the trees.
    pub fn world(&self, t: &RigNode) -> HashMap<String, Affine> {
        let mut world = HashMap::new();
        world_matrices(t, "", &self.placement, &mut world);
        for m in world.values_mut() {
            *m = m.then(&self.shift);
        }
        world
    }
}

/// Addresses of every node on the way to one of `shapes` (the shapes included).
pub(crate) fn keep_of(t: &RigNode, shapes: &HashSet<usize>) -> HashSet<usize> {
    let mut keep = HashSet::new();
    keep_set(t, shapes, &mut keep);
    keep
}

/// What gets a layer: a tab, or one worn accessory copy (by its place in `Character::copies`).
#[derive(Clone, Debug)]
enum Unit {
    Tab(String),
    Copy(usize),
}

/// The character with these units taken off (tabs not worn, copies removed).
fn without(ch: &Character, units: &[Unit], off: &[usize]) -> Character {
    let mut c = ch.clone();
    let mut drop = HashSet::new();
    for &u in off {
        match &units[u] {
            Unit::Tab(n) => {
                c.worn.insert(n.clone(), false);
            }
            Unit::Copy(k) => {
                drop.insert(*k);
            }
        }
    }
    if !drop.is_empty() {
        c.copies = ch.copies.iter().enumerate().filter(|(k, _)| !drop.contains(k)).map(|(_, x)| x.clone()).collect();
    }
    c
}

impl Engine {
    /// The tabs and accessory families that get their own layers by default (the pack's `layer_items`).
    pub fn layer_items(&self) -> &[String] {
        &self.pack.layer_items
    }

    /// The picture as layers. `items`: the tabs and accessory families that get their own layers (in priority order:
    /// a piece two of them need goes to the first); each worn copy of a family is its own item, named
    /// `<family>:<n>` (its n-th copy of that family, from 0). Uses `opt.focus` or `opt.canvas` when set, else a frame
    /// around the whole character.
    pub fn render_layers(&self, ch: &Character, opt: &RenderOptions, items: &[String]) -> Layers {
        let plan = self.layer_plan(ch, opt, items);
        let (w, h, origin) = (plan.width, plan.height, plan.origin);
        // drawn at `ss` pixels per output pixel and averaged down, as `render` (uki_render::SUPERSAMPLE)
        let ss = uki_render::supersample();
        let up = Affine::scale(ss as f32, ss as f32);
        let root = plan.root_placement.then(&up);
        let worlds: Vec<HashMap<String, Affine>> = plan.trees.iter().map(|t| plan.world(t).into_iter().map(|(k, m)| (k, m.then(&up))).collect()).collect();
        // runs are small and many: one run per thread (not bands of one run), taken in turn from a shared counter
        let threads = if opt.threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) } else { opt.threads };
        let runs = plan.runs;
        let next = std::sync::atomic::AtomicUsize::new(0);
        let draw_run = |i: usize| -> Option<(u32, u32, Canvas)> {
            let r = &runs[i];
            let t = &plan.trees[r.tree];
            let mut keep = HashSet::new();
            keep_set(t, &r.shapes, &mut keep);
            // only the bands this run's shapes reach (masks only take away)
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            self.rows_of(t, &root, &keep, &mut b);
            if b[1] > b[3] {
                return None;
            }
            let ssf = ss as f32;
            let rows = ((b[1] / ssf).floor() - 2.0).max(0.0) as u32 * ss;
            let rows = (rows, ((b[3] / ssf).ceil() + 2.0).max(0.0) as u32 * ss);
            if rows.0 >= h * ss {
                return None;
            }
            // bands start on multiples of BAND_ROWS, so `top` is a whole number of output rows
            let (canvas, top) = self.draw_bands_rows(t, &worlds[r.tree], &root, w * ss, h * ss, rows, Some(&keep));
            let (canvas, x, y) = trim(crate::draw::downsample(canvas, ss), 0);
            let y = y + top / ss;
            // a run that draws nothing visible (fully masked) is left out
            if canvas.pixmap.data().chunks_exact(4).all(|p| p[3] == 0) {
                return None;
            }
            Some((x, y, canvas))
        };
        let mut done: Vec<Option<(u32, u32, Canvas)>> = (0..runs.len()).map(|_| None).collect();
        // one thread (wasm has none to start): in turn, here
        if threads <= 1 {
            for (i, d) in done.iter_mut().enumerate() {
                *d = draw_run(i);
            }
        } else { std::thread::scope(|s| {
            let hs: Vec<_> = (0..threads.min(runs.len()).max(1))
                .map(|_| {
                    s.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= runs.len() {
                                break out;
                            }
                            out.push((i, draw_run(i)));
                        }
                    })
                })
                .collect();
            for h in hs {
                for (i, c) in h.join().expect("layer thread") {
                    done[i] = c;
                }
            }
        }) };
        let mut layers = Vec::new();
        for (r, c) in runs.into_iter().zip(done) {
            let Some((x, y, canvas)) = c else { continue };
            let (cw, chh) = (canvas.pixmap.width(), canvas.pixmap.height());
            let image = Image { width: cw, height: chh, rgba: canvas.to_rgba(), origin: (origin.0 - x as f32, origin.1 - y as f32), canvas };
            layers.push(Layer { owner: r.owner, under: r.under, blend: r.blend, x, y, image });
        }
        Layers { width: w, height: h, origin, layers }
    }

    /// Which pieces make which layer, in draw order, and the frame they share (`render_layers`, `render_svg_layers`).
    pub(crate) fn layer_plan(&self, ch: &Character, opt: &RenderOptions, items: &[String]) -> LayerPlan {
        // copies are numbered by their place in their family: pin the numbers, so taking one off renames no other
        let mut ch = ch.clone();
        let mut seen: HashMap<String, i32> = HashMap::new();
        for c in ch.copies.iter_mut() {
            let k = seen.entry(c.family.clone()).or_insert(0);
            c.settings.entry("slot".into()).or_insert(*k);
            *k += 1;
        }
        // needs, alternates and loans once, for the dressed character: taking an item off below changes no other
        let ch = &*self.linked(&ch);
        let mut units: Vec<Unit> = Vec::new();
        let mut tabs: Vec<String> = Vec::new(); // unit names
        for it in items {
            if self.pack.tabs.iter().any(|t| &t.name == it) {
                units.push(Unit::Tab(it.clone()));
                tabs.push(it.clone());
            } else {
                let mut n = 0;
                for (k, c) in ch.copies.iter().enumerate() {
                    if &c.family == it {
                        units.push(Unit::Copy(k));
                        tabs.push(format!("{it}:{n}"));
                        n += 1;
                    }
                }
            }
        }
        let key = outfit_key(ch, items);
        // the trees a cached plan for this outfit will need, built alongside the dressed one (a pose change keeps
        // the outfit: the usual case); used only if the cache entry still fits the new draw order
        let guess: Vec<Vec<usize>> = self.layer_cache.lock().ok().and_then(|c| c.iter().find(|c| c.key == key).map(|e| e.unders.iter().map(|(off, _)| off.clone()).collect())).unwrap_or_default();
        let multi = std::thread::available_parallelism().map(|n| n.get() > 1).unwrap_or(false) && opt.threads != 1;
        let (tree, mut prebuilt): (RigNode, Vec<(Vec<usize>, RigNode)>) = if !multi {
            (self.build_linked(ch), Vec::new())
        } else { std::thread::scope(|s| {
            let units = &units;
            let hs: Vec<_> = guess.iter().map(|off| s.spawn(move || (off.clone(), self.build_linked(&without(ch, units, off))))).collect();
            let tree = self.build_linked(ch);
            (tree, hs.into_iter().map(|h| h.join().expect("build thread")).collect())
        }) };
        let mut order = Vec::new();
        drawn(&tree, "", None, &mut order);

        let paths: Vec<String> = order.iter().map(|(p, ..)| p.clone()).collect();
        // newest first; a hit moves to the front (a pose that switches back and forth keeps both)
        let cached = self.layer_cache.lock().ok().and_then(|mut c| {
            let i = c.iter().position(|c| c.key == key && c.order == paths)?;
            let e = c.remove(i);
            let r = (e.owner.clone(), e.unders.clone());
            c.insert(0, e);
            Some(r)
        });
        let (owner, unders) = match cached {
            Some((owner, cu)) => {
                let mut unders = Vec::new();
                for (off, runs) in cu {
                    let t = match prebuilt.iter().position(|(o, _)| *o == off) {
                        Some(i) => prebuilt.swap_remove(i).1,
                        None => self.build_linked(&without(ch, &units, &off)),
                    };
                    let mut list = Vec::new();
                    drawn(&t, "", None, &mut list);
                    let addr: HashMap<&str, usize> = list.iter().map(|(p, a, _)| (p.as_str(), *a)).collect();
                    let runs = runs.into_iter().map(|(at, by, o, ps)| (at, by, o, ps.iter().filter_map(|p| addr.get(p.as_str()).copied()).collect())).collect();
                    unders.push(Under { tree: t, runs });
                }
                (owner, unders)
            }
            None => {
        // owner per drawn path: what goes away when the tab comes off; and what shows only without the tab
        let full: HashMap<&str, usize> = order.iter().enumerate().map(|(i, (p, ..))| (p.as_str(), i)).collect();
        let mut owner: HashMap<String, usize> = HashMap::new();
        let mut hidden: HashSet<String> = HashSet::new();
        let mut unders: Vec<Under> = Vec::new();
        let mut unders_paths = Vec::new();
        let names_of = |t: &RigNode| {
            let mut v = Vec::new();
            drawn(t, "", None, &mut v);
            v
        };
        // tabs that change the picture (worn), with what is drawn without them
        let mut active: Vec<(usize, RigNode, Vec<Drawn>)> = Vec::new();
        let offs = par_map(&(0..units.len()).collect::<Vec<_>>(), multi, |&i| {
            let t = self.build_linked(&without(ch, &units, &[i]));
            let rest = names_of(&t);
            (t, rest)
        });
        for (i, (off_tree, rest)) in offs.into_iter().enumerate() {
            let names: HashSet<&str> = rest.iter().map(|(p, ..)| p.as_str()).collect();
            let mut changed = names.len() != full.len();
            for p in full.keys() {
                if !names.contains(p) {
                    owner.entry(p.to_string()).or_insert(i);
                    changed = true;
                }
            }
            if changed {
                active.push((i, off_tree, rest));
            }
        }
        // everything off, and each worn tab alone: pieces two tabs share (a foot under a sock and a shoe; a shadow
        // either top casts) and whose a hidden piece is. Owners first, so the hidden pieces below can be placed.
        let mut shared: Option<(RigNode, Vec<Drawn>, Vec<(usize, HashSet<String>)>)> = None;
        if !active.is_empty() {
            let worn: Vec<usize> = active.iter().map(|(i, ..)| *i).collect();
            // job 0: everything off; then each worn tab alone
            let jobs: Vec<Option<usize>> = std::iter::once(None).chain(worn.iter().map(|i| Some(*i))).collect();
            let mut built = par_map(&jobs, multi, |j| match j {
                None => self.build_linked(&without(ch, &units, &worn)),
                Some(i) => {
                    let others: Vec<usize> = worn.iter().copied().filter(|k| k != i).collect();
                    self.build_linked(&without(ch, &units, &others))
                }
            });
            let bare_tree = built.remove(0);
            let bare_list = names_of(&bare_tree);
            let bare_names: HashSet<&str> = bare_list.iter().map(|(p, ..)| p.as_str()).collect();
            let alone: Vec<(usize, HashSet<String>)> = worn.iter().zip(built).map(|(i, t)| (*i, names_of(&t).into_iter().map(|(p, ..)| p).collect())).collect();
            for p in full.keys() {
                if !owner.contains_key(*p) && !bare_names.contains(*p) {
                    if let Some((i, _)) = alone.iter().find(|(_, n)| n.contains(*p)) {
                        owner.insert(p.to_string(), *i);
                    }
                }
            }
            // drawn only while two tabs are worn together: the clothing next to it in draw order (before, else after)
            let combo: Vec<usize> = (0..order.len()).filter(|k| !owner.contains_key(&order[*k].0) && !bare_names.contains(order[*k].0.as_str())).collect();
            for k in combo {
                let near = order[..k].iter().rev().chain(order[k + 1..].iter()).find_map(|(p, ..)| owner.get(p).copied());
                if let Some(i) = near {
                    owner.insert(order[k].0.clone(), i);
                }
            }
            shared = Some((bare_tree, bare_list, alone));
        }
        // a copy on another item's place goes away with that item too: still its own
        for (i, u) in units.iter().enumerate() {
            let Unit::Copy(k) = u else { continue };
            let c = &ch.copies[*k];
            let Some(fam) = self.accessory_named(&c.family).filter(|_| self.copy_attaches(c)) else { continue };
            let id = format!("{}{}_", fam.copy_id, c.settings.get("slot").copied().unwrap_or(0));
            for p in full.keys().filter(|p| p.split('/').any(|s| s.strip_prefix(&id).is_some_and(|x| x == "0" || x == "1"))) {
                owner.insert(p.to_string(), i);
            }
        }
        if let Some((bare_tree, bare_list, alone)) = shared {
            // a hidden piece is the body's when it shows with everything off, else the first tab that draws it alone
            let bare_names: HashSet<String> = bare_list.iter().map(|(p, ..)| p.clone()).collect();
            let own = |p: &str| if bare_names.contains(p) { None } else { alone.iter().find(|(_, n)| n.contains(p)).map(|(i, _)| *i) };
            // pieces hidden by one tab: they show without it (drawn with everything else still worn)
            for (i, off_tree, rest) in active {
                let runs = hidden_runs(&rest, &full, &order, &owner, &mut hidden, &|_| vec![i], &own);
                if !runs.is_empty() {
                    let names = path_of_addr(&rest);
                    unders_paths.push((vec![i], runs.iter().map(|(at, by, o, set)| (*at, by.clone(), *o, set.iter().filter_map(|a| names.get(a).cloned()).collect())).collect()));
                    unders.push(Under { tree: off_tree, runs });
                }
            }
            // the tabs that hide it alone; hidden only by two together: every worn tab
            let all: Vec<usize> = alone.iter().map(|(i, _)| *i).collect();
            let cover = |p: &str| {
                let v: Vec<usize> = alone.iter().filter(|(_, n)| !n.contains(p)).map(|(i, _)| *i).collect();
                if v.is_empty() { all.clone() } else { v }
            };
            let runs = hidden_runs(&bare_list, &full, &order, &owner, &mut hidden, &cover, &own);
            if !runs.is_empty() {
                let names = path_of_addr(&bare_list);
                unders_paths.push((all.clone(), runs.iter().map(|(at, by, o, set)| (*at, by.clone(), *o, set.iter().filter_map(|a| names.get(a).cloned()).collect())).collect()));
                unders.push(Under { tree: bare_tree, runs });
            }
        }
        if let Ok(mut c) = self.layer_cache.lock() {
            c.insert(0, LayerCache { key, order: paths, owner: owner.clone(), unders: unders_paths });
            c.truncate(LAYER_CACHE_SIZE);
        }
        (owner, unders)
            }
        };

        // runs of the same owner and blend group, in draw order: (owner, blend group, first index, shapes)
        let mut runs: Vec<(Option<usize>, Option<(usize, Blend)>, usize, HashSet<usize>)> = Vec::new();
        for (k, (p, a, b)) in order.iter().enumerate() {
            let o = owner.get(p).copied();
            match runs.last_mut() {
                Some((lo, lb, _, set)) if *lo == o && *lb == *b => {
                    set.insert(*a);
                }
                _ => runs.push((o, *b, k, HashSet::from([*a]))),
            }
        }

        // the frame: as `render` places her
        let r = tree.props.transform.0;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale, opt.scale));
        let focus = opt.focus.as_ref().map(|f| {
            // a square around the node's visible bounds (its origin when it draws nothing), as `render`
            let (parent, _) = f.node.rsplit_once('/').unwrap_or(("", &f.node));
            let parent_world = world_of(&tree, parent).then(&tree.props.transform).then(&placement);
            let (nx, ny) = match find_node(&tree, &f.node) {
                Some(n) => {
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    self.bounds(n, &parent_world, &mut b);
                    if b[0] <= b[2] { ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0) } else { n.props.transform.then(&parent_world).apply(0.0, 0.0) }
                }
                None => (0.0, 0.0),
            };
            let (cx, cy) = (nx + f.dx * opt.scale, ny + f.dy * opt.scale);
            let side = (f.size * opt.scale).round().max(1.0);
            (side as u32, side as u32, Affine::translate(side / 2.0 - cx, side / 2.0 - cy))
        });
        let (w, h, shift) = match (focus, opt.canvas) {
            (Some(f), _) => f,
            (None, Some(c)) => (c.width.max(1), c.height.max(1), Affine::translate(c.x, c.y)),
            (None, None) => {
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                self.bounds(&tree, &placement, &mut b);
                if b[0] > b[2] {
                    b = [0.0, 0.0, 1.0, 1.0];
                }
                let pad = opt.padding as f32;
                let w = (b[2].ceil() - b[0].floor() + pad * 2.0).max(1.0) as u32;
                let h = (b[3].ceil() - b[1].floor() + pad * 2.0).max(1.0) as u32;
                (w, h, Affine::translate(pad - b[0].floor(), pad - b[1].floor()))
            }
        };
        let root_placement = placement.then(&shift);
        let origin = root_placement.apply(r[4], r[5]);
        // (index in the draw order it goes before, kind, run): hidden pieces sort before the run they precede
        let mut out: Vec<(usize, u8, PlanRun)> = Vec::new();
        for (o, b, at, shapes) in runs {
            let blend = b.map(|b| b.1).unwrap_or(Blend::Normal);
            out.push((at, 1, PlanRun { tree: 0, owner: o.map(|i| tabs[i].clone()), under: Vec::new(), blend, shapes }));
        }
        let mut trees = vec![tree];
        for u in unders {
            trees.push(u.tree);
            for (at, by, o, shapes) in u.runs {
                let under = by.iter().map(|i| tabs[*i].clone()).collect();
                out.push((at, 0, PlanRun { tree: trees.len() - 1, owner: o.map(|i| tabs[i].clone()), under, blend: Blend::Normal, shapes }));
            }
        }
        out.sort_by_key(|(at, k, _)| (*at, *k));
        LayerPlan { width: w, height: h, origin, placement, shift, root_placement, trees, runs: out.into_iter().map(|(.., r)| r).collect() }
    }
}
