//! Draw order and show/hide by condition.
use super::*;

impl Engine {
    /// The general rules (`OptionSet`) of one stage, in pack order: while a rule's conditions hold, one property of
    /// one piece is set from a table or a formula. Stages: "" runs with the draw-order rules, "late" after the
    /// layer swaps, "copies" after the accessory copies are mounted (see `build`). A path may name every copy at once:
    /// `*` in a segment stands for digits.
    /// Returns the slider values rules of the stage set (field `slider:NAME`), in order.
    pub(crate) fn general_rules(&self, tree: &mut RigNode, ch: &Character, stage: &str) -> Vec<(&str, f64)> {
        let mut sliders_set = Vec::new();
        let opt = |n: &str| self.rule_option(ch, n).unwrap_or(0) as usize;
        // named values rules set for later rules (field var:NAME sets a whole number, num:NAME the exact value,
        // var+:NAME adds; the last match wins)
        let mut vars: std::collections::HashMap<&str, f64> = Default::default();
        if ch.overlay.is_some() {
            vars.insert("overlay", 1.0);
        }
        let outfit = self.outfit_rules(ch);
        for &ri in self.stage_rules(stage) {
            let (r, (value, when)) = (&self.pack.option_sets[ri], &self.formulas[ri]);
            let holds = match &outfit {
                Some(bits) => bits[ri] && self.rule_split.live[ri].iter().all(|&i| self.cond_in(&r.when[i], ch, Some(&*tree))),
                None => r.when.iter().all(|c| self.cond_in(c, ch, Some(&*tree))),
            };
            if !holds {
                continue;
            }
            // formulas: the condition must hold (not 0), and a formula without a value leaves the piece alone
            let scope = formula::RuleScope { engine: self, ch, tree: &*tree, vars: &vars, rule: Some(r), table2: None };
            if when.as_ref().is_some_and(|w| w.eval(&scope).is_none_or(|v| v == 0.0)) {
                continue;
            }
            let formula_value = match value.as_ref().map(|e| e.eval(&scope)) {
                Some(None) => continue,
                v => v.flatten(),
            };
            let row = match &r.setting {
                Some(f) => match (f.strip_prefix("var:"), f.strip_prefix("slider:")) {
                    (Some(name), _) => vars.get(name).copied().unwrap_or(0.0).max(0.0) as usize,
                    // the slider's value (its default when the character does not set it) is the row
                    (_, Some(name)) => ch.sliders.get(name).copied().or_else(|| self.slider_named(&*name).map(|x| x.default)).unwrap_or(0).max(0) as usize,
                    _ => ch.settings.get(&r.tab).and_then(|m| m.get(f)).copied().unwrap_or(0).max(0) as usize,
                },
                None => opt(&r.tab),
            };
            let v = match (&r.col_var, formula_value) {
                (_, Some(v)) => v as f32,
                (Some(cv), _) => {
                    let col = vars.get(cv.as_str()).copied().unwrap_or(0.0).max(0.0) as usize;
                    let Some(&v) = r.table2.get(row).and_then(|t| t.get(col)) else { continue };
                    v
                }
                (None, _) => {
                    let Some(&v) = r.table.get(row) else { continue };
                    v
                }
            };
            let v = r.base + r.scale * v;
            // a formula's value in doubles, as the game computes it (x / y are cut from it exactly, see below)
            let exact = formula_value.map(|f| r.base as f64 + r.scale as f64 * f);
            if let Some(name) = r.field.strip_prefix("var:") {
                vars.insert(name, v as i32 as f64);
                continue;
            }
            if let Some(name) = r.field.strip_prefix("num:") {
                vars.insert(name, exact.unwrap_or(v as f64));
                // UKI_NUMDUMP=<prefix>: print the rule numbers whose name starts with it (debugging)
                if let Some(p) = crate::env("UKI_NUMDUMP") {
                    if name.starts_with(p) {
                        eprintln!("NUM {name} {}", exact.unwrap_or(v as f64));
                    }
                }
                continue;
            }
            if let Some(name) = r.field.strip_prefix("var+:") {
                *vars.entry(name).or_insert(0.0) += v as i32 as f64;
                continue;
            }
            // slider:NAME: the slider takes that value (a whole number) before the sliders are applied (stage sliders)
            if let Some(name) = r.field.strip_prefix("slider:") {
                sliders_set.push((name, v as i32 as f64));
                continue;
            }
            let rel = r.relative_to.as_deref().and_then(|p| tree.find(p)).map(|n| n.props.transform.0);
            let v = match (rel, r.field.as_str()) {
                (Some(t), "x") => v + t[4],
                (Some(t), "y") => v + t[5],
                // scales: added to the other piece's scale (its size, mirror left out)
                (Some(t), "sx") => v + t[0].hypot(t[1]),
                (Some(t), "sy") => v + t[2].hypot(t[3]),
                _ => v,
            };
            // a path with `*` (digits) names every piece that matches: all the copies of an accessory
            let expanded;
            let targets: &[String] = if r.path.contains('*') {
                expanded = crate::util::glob_paths(tree, &r.path);
                &expanded
            } else {
                std::slice::from_ref(&r.path)
            };
            for path in targets {
            // after: the piece moves right after the sibling the value names; swap: the piece and that sibling trade
            // places (Flash swapChildren, with a layer guide). A negative value or one past the list leaves it.
            if r.field == "after" || r.field == "swap" {
                if v < 0.0 {
                    continue;
                }
                let Some(anchor) = r.names.get(v as usize) else { continue };
                let (parent, id) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
                let Some(p) = tree.find_mut(parent) else { continue };
                let Some(a) = p.children.iter().position(|c| &c.id == id) else { continue };
                if r.field == "swap" {
                    if let Some(b) = p.children.iter().position(|c| &c.id == anchor) {
                        let (da, db) = (p.children[a].depth, p.children[b].depth);
                        p.children.swap(a, b);
                        p.children[a].depth = da;
                        p.children[b].depth = db;
                    }
                    continue;
                }
                let mut it = p.children.remove(a);
                match p.children.iter().position(|c| &c.id == anchor) {
                    Some(b) => {
                        it.depth = p.children[b].depth;
                        p.children.insert(b + 1, it);
                    }
                    None => p.children.insert(a, it),
                }
                continue;
            }
            // mask_pick: each existing piece of `names` is set as the piece's mask in turn (KKL's order), so the last
            // existing one masks and the ones before it are released (Flash draws a released mask as a plain piece)
            if r.field == "mask_pick" {
                let present: Vec<&String> = r.names.iter().filter(|p| tree.find(p).is_some()).collect();
                let Some(last) = present.last().map(|s| s.to_string()) else { continue };
                if tree.find(path).is_none() {
                    continue;
                }
                for p in &present {
                    if let Some(m) = tree.find_mut(p) {
                        m.props.is_mask = **p == last;
                    }
                }
                if let Some(t) = tree.find_mut(path) {
                    t.props.mask = Some(last);
                }
                continue;
            }
            // above: the piece and its sibling names[0] swap places when the piece is not above it (value 1) or not
            // below it (value 0)
            if r.field == "above" {
                let (Some(b), Some((parent, a))) = (r.names.first(), path.rsplit_once('/')) else { continue };
                let Some(p) = tree.find_mut(parent) else { continue };
                let i = p.children.iter().position(|c| c.id == a);
                let j = p.children.iter().position(|c| &c.id == b);
                if let (Some(i), Some(j)) = (i, j) {
                    if (i > j) != (v != 0.0) {
                        let (di, dj) = (p.children[i].depth, p.children[j].depth);
                        p.children.swap(i, j);
                        p.children[i].depth = di;
                        p.children[j].depth = dj;
                    }
                }
                continue;
            }
            // mask: when the clip names[0] exists it becomes a shown mask and cuts the piece
            if r.field == "mask" {
                let Some(mask) = r.names.first() else { continue };
                if tree.find(mask).is_some() {
                    if let Some(m) = tree.find_mut(mask) {
                        m.props.is_mask = true;
                        m.props.visible = true;
                    }
                    if let Some(n) = tree.find_mut(path) {
                        n.props.mask = Some(mask.clone());
                    }
                }
                continue;
            }
            // lift: the children of the piece names[0] whose names hold the word names[1] are drawn in this piece, over
            // everything in it, in a group of that name (they stay where they are, hidden, for whoever reads the drawing)
            if r.field == "lift" {
                let [from, word, ..] = r.names.as_slice() else { continue };
                let to_here = crate::util::world_of(tree, from).then(&crate::util::world_of(tree, path).inverse());
                if v == 0.0 || tree.find(path).is_none() {
                    continue;
                }
                let Some(src) = tree.find_mut(from) else { continue };
                let mut up = Vec::new();
                for c in src.children.iter_mut().filter(|c| c.props.visible && !c.props.is_mask && uki_format::has_word(&c.id, word)) {
                    up.push(c.clone());
                    c.props.visible = false;
                }
                let tint = src.props.tint;
                if let (false, Some(n)) = (up.is_empty(), tree.find_mut(path)) {
                    let depth = n.children.iter().map(|c| c.depth.max(c.props.clip_depth as i32)).max().unwrap_or(0) + 1;
                    let props = uki_format::Props { transform: to_here, tint, ..Default::default() };
                    n.children.push(RigNode { id: word.clone(), kind: NodeKind::Group, depth, props, children: up, sprite: None });
                }
                continue;
            }
            // matrix_at: the piece takes the whole matrix its holder's timeline gives it on that frame (the holder stays
            // on its own frame)
            if r.field == "matrix_at" {
                let Some((parent, id)) = path.rsplit_once('/') else { continue };
                let slot = (v >= 1.0)
                    .then(|| tree.find(parent))
                    .flatten()
                    .and_then(|h| h.sprite)
                    .and_then(|i| self.pack.sprites.get(i as usize))
                    .and_then(|d| d.frames.get(v as usize - 1))
                    .and_then(|f| f.iter().find(|s| s.id == id))
                    .map(|s| s.transform);
                if let (Some(t), Some(n)) = (slot, tree.find_mut(path)) {
                    n.props.transform = t;
                }
                continue;
            }
            // option: the piece goes back to the base character's (keeping its place), then takes what option `value`
            // (0 = first) of the rule's tab records (a piece whose frames were recorded as a tab's options)
            if r.field == "option" {
                let Some(t) = self.tab_named(&*r.tab) else { continue };
                if v < 0.0 {
                    continue;
                }
                let held = tree.find(path).map(|n| n.props.transform);
                if let (Some(b), Some(n)) = (self.pack.base.find(path).cloned(), tree.find_mut(path)) {
                    *n = b;
                    if let Some(t) = held {
                        n.props.transform = t;
                    }
                }
                for op in t.options.get(v as usize).into_iter().flatten() {
                    uki_format::apply_op_in(tree, op, &self.pack.sprites);
                }
                // a worn item's own drawing of this part for that option goes back on (a glove's hand)
                for p in self.pack.stack.shared_parts.iter().filter(|p| p.path == *path && p.by == t.name) {
                    // (a held item can show another option than the chosen one: the node says which, for the colours)
                    if let Some(n) = tree.find_mut(path) {
                        n.props.frame = v as u16 + 1;
                    }
                    let Some(owner) = self.tab_named(&p.tab) else { continue };
                    let o = ch.options.get(&owner.name).copied().unwrap_or(owner.default);
                    if !ch.worn.get(&owner.name).copied().unwrap_or(o != owner.default || owner.worn) {
                        continue;
                    }
                    let drawn = owner.variants.iter().filter(|x| x.when_tab == p.by && x.when_option == v as u32).find_map(|x| x.options.iter().find(|(n, _)| *n == o));
                    for op in drawn.into_iter().flat_map(|(_, ops)| ops).filter(|op| matches!(op, uki_format::Op::Children { path: q, .. } if q == path)) {
                        uki_format::apply_op_in(tree, op, &self.pack.sprites);
                    }
                }
                continue;
            }
            let Some(n) = tree.find_mut(path) else { continue };
            // dress: the clip goes to that frame and its children keep what was set on them (colours, masks, shown
            // state, inner frames); jump: a plain timeline goto; play: a goto on a clip that plays (gotoAndPlay), so
            // the clips inside it have played on since they came on stage (a fading puff part-way through its fade)
            if r.field == "dress" || r.field == "jump" || r.field == "play" {
                if v >= 1.0 {
                    let old = (r.field == "dress").then(|| n.clone());
                    if r.field == "play" {
                        uki_format::play(n, v as u16, &self.pack.sprites);
                    } else {
                        uki_format::goto(n, v as u16, &self.pack.sprites);
                    }
                    if let Some(old) = old {
                        crate::util::carry_dress(n, &old);
                    }
                }
                continue;
            }
            // flip_x: a non-zero value mirrors the piece on x (both entries of its x column negated)
            if r.field == "flip_x" {
                if v != 0.0 {
                    let t = &mut n.props.transform.0;
                    t[0] = -t[0];
                    t[1] = -t[1];
                }
                continue;
            }
            // sx_sign: the x column's first entry made positive (non-zero value) or negative (0): a side switch
            if r.field == "sx_sign" {
                let t = &mut n.props.transform.0;
                t[0] = if v != 0.0 { t[0].abs() } else { -t[0].abs() };
                continue;
            }
            // as_mask: a non-zero value draws the piece as a mask
            if r.field == "as_mask" {
                if v != 0.0 {
                    n.props.is_mask = true;
                }
                continue;
            }
            // cut_by: the piece's mask is names[0], whether or not that clip exists
            if r.field == "cut_by" {
                if let Some(m) = r.names.first() {
                    n.props.mask = Some(m.clone());
                }
                continue;
            }
            // show: a non-zero value shows the piece; 0 leaves it as it is
            if r.field == "show" {
                if v != 0.0 {
                    n.props.visible = true;
                }
                continue;
            }
            // settle: the piece rests on that frame (KKL code that settles a clip by what is worn); a frame the
            // character sets for the piece itself wins, a frame past the clip's end leaves it
            if r.field == "settle" {
                let total = n.sprite.and_then(|s| self.pack.sprites.get(s as usize)).map_or(0, |d| d.frames.len());
                let f = v as u16;
                if v >= 1.0 && total >= f as usize && n.props.frame != f && !ch.frames.iter().any(|(q, _)| q == path) {
                    // the new frame's pieces keep what was set on the old ones (colours, shown state); the children
                    // only: carrying the node's own state would put its old frame back
                    let old = n.clone();
                    uki_format::goto(n, f, &self.pack.sprites);
                    crate::util::graft_recorded(n, &old);
                    for c in n.children.iter_mut() {
                        if let Some(o) = old.children.iter().find(|o| o.id == c.id) {
                            self.carry_state(o, c);
                        }
                    }
                }
                continue;
            }
            // arrange: the siblings named in `names` (all of them must exist) take the places they hold among
            // themselves in the listed order; the path names their parent
            if r.field == "arrange" {
                let Some(p) = tree.find_mut(path) else { continue };
                let at: Option<Vec<usize>> = r.names.iter().map(|id| p.children.iter().position(|c| &c.id == id)).collect();
                let Some(mut at) = at else { continue };
                let nodes: Vec<RigNode> = at.iter().map(|&i| p.children[i].clone()).collect();
                at.sort();
                for (i, n) in at.into_iter().zip(nodes) {
                    p.children[i] = n;
                }
                continue;
            }
            // move_to: the piece is taken out and put back at that place among its siblings (counted without it; past
            // the end = last)
            if r.field == "move_to" {
                let Some((parent, id)) = path.rsplit_once('/') else { continue };
                let Some(p) = tree.find_mut(parent) else { continue };
                let Some(i) = p.children.iter().position(|c| c.id == id) else { continue };
                if v < 0.0 {
                    continue;
                }
                let it = p.children.remove(i);
                let at = (v as usize).min(p.children.len());
                p.children.insert(at, it);
                continue;
            }
            // relayer: the children take the depth and clip depth that frame of the piece's timeline gives them and are
            // drawn in that order (the piece keeps its frame; children keep their place); children named in `names` take
            // that frame's own symbol when it differs, keeping their shown state and mask
            if r.field == "relayer" {
                let Some(n) = tree.find_mut(path) else { continue };
                let slots = (v >= 1.0).then_some(()).and_then(|_| n.sprite).and_then(|i| self.pack.sprites.get(i as usize)).and_then(|d| d.frames.get(v as usize - 1)).cloned();
                let Some(slots) = slots else { continue };
                for c in n.children.iter_mut() {
                    let Some(sl) = slots.iter().find(|s| s.id == c.id) else { continue };
                    if r.names.contains(&c.id) && matches!(sl.art, uki_format::SlotArt::Sprite(_)) {
                        let fresh = uki_format::instantiate(sl, &self.pack.sprites);
                        if fresh.sprite != c.sprite {
                            let (vis, mask) = (c.props.visible, c.props.mask.clone());
                            *c = fresh;
                            c.props.visible = vis;
                            c.props.mask = mask;
                        }
                    }
                    c.props.clip_depth = sl.clip_depth;
                    c.depth = sl.depth;
                }
                n.children.sort_by_key(|c| c.depth);
                continue;
            }
            // paint: pieces in the piece that have no colour yet (a frame change brought them) take the rule's tab
            // colours by name: `color<slot>_<n>` its custom colour, else the colour that slot shows on the first of
            // `names` (then the piece itself) that has one; `kage<slot>_<n>` through the tab's shadow shade, else the
            // shade numbered by the value
            if r.field == "paint" {
                let mut refs: HashMap<u8, Tint> = HashMap::new();
                for p in &r.names {
                    if let Some(m) = tree.find(p) {
                        slot_tints(m, &mut refs);
                    }
                }
                if let Some(m) = tree.find(path) {
                    slot_tints(m, &mut refs);
                }
                let custom = ch.colors.get(&r.tab).cloned().unwrap_or_default();
                let own = self.tab_named(&*r.tab).and_then(|t| {
                    t.bindings.get(opt(&t.name)).and_then(|b| b.iter().find(|b| b.path.rsplit('/').next().is_some_and(|n| self.pack.piece_roles.is_shade(n))).and_then(|b| b.shade))
                });
                let shade = own.map(|s| s as usize).or((v >= 0.0).then_some(v as usize)).and_then(|s| self.pack.shades.get(s));
                if let Some(n) = tree.find_mut(path) {
                    paint_new(n, &refs, &custom, shade, &self.pack.piece_roles);
                }
                continue;
            }
            // slot_color: the piece takes the colour of the rule's tab's slot `value`: the character's own, else the one that
            // slot shows on the first of `names` that has one. The piece keeps its alpha
            if r.field == "slot_color" {
                if v < 0.0 {
                    continue;
                }
                let slot = v as u8;
                let mut refs: HashMap<u8, Tint> = HashMap::new();
                for p in &r.names {
                    if let Some(m) = tree.find(p) {
                        slot_tints(m, &mut refs);
                    }
                }
                let own = ch.colors.get(&r.tab).and_then(|c| c.get(slot as usize).copied().flatten()).map(|c| [c.0 as f32, c.1 as f32, c.2 as f32]);
                let col = own.or_else(|| refs.get(&slot).map(|t| [t.add[0], t.add[1], t.add[2]]));
                if let (Some(c), Some(n)) = (col, tree.find_mut(path)) {
                    let mut t = n.props.tint.unwrap_or(Tint::IDENTITY);
                    for i in 0..3 {
                        t.mult[i] = 0.0;
                        t.add[i] = c[i];
                    }
                    n.props.tint = Some(t);
                }
                continue;
            }
            // enter: the frame change of `frame` (the same clips keep what was set inside them), without colouring the
            // pieces the new frame brings (they keep the art's own colours or their holder's)
            if r.field == "enter" {
                if v >= 1.0 {
                    self.enter_frame_keeping(n, v as u16);
                }
                continue;
            }
            // frame and nomask: 0 in the table leaves the piece as it is
            if r.field == "frame" {
                if v >= 1.0 {
                    let changed = self.enter_frame_keeping(n, v as u16);
                    if !changed {
                        continue;
                    }
                    // pieces the new frame brought take the rule's item colours by name (the recordings never saw them):
                    // KKL's colour class runs over the whole clip after the frame change
                    let custom = ch.colors.get(&r.tab).cloned().unwrap_or_default();
                    let shade = self.tab_named(&*r.tab).and_then(|t| {
                        t.bindings.get(opt(&t.name) as usize).and_then(|b| b.iter().find(|b| b.path.rsplit('/').next().is_some_and(|n| self.pack.piece_roles.is_shade(n))).and_then(|b| b.shade))
                    }).and_then(|s| self.pack.shades.get(s as usize));
                    let mut refs: HashMap<u8, Tint> = HashMap::new();
                    slot_tints(n, &mut refs);
                    paint_new(n, &refs, &custom, shade, &self.pack.piece_roles);
                }
                continue;
            }
            // goto: Flash gotoAndStop. Unlike frame, the timeline places the children even when the piece is already
            // on that frame by its recorded number (recordings summed by slider do not), and no colours are painted
            if r.field == "goto" {
                if v >= 1.0 {
                    let f = v as u16;
                    if n.props.frame == f {
                        uki_format::goto(n, f, &self.pack.sprites);
                    }
                    self.enter_frame_keeping(n, f);
                }
                continue;
            }
            // place: only the children are placed as that frame places them (the piece keeps its frame and content)
            if r.field == "place" {
                let slots = (v >= 1.0).then_some(()).and_then(|_| n.sprite).and_then(|i| self.pack.sprites.get(i as usize)).and_then(|d| d.frames.get(v as usize - 1));
                if let Some(slots) = slots {
                    for c in n.children.iter_mut() {
                        if let Some(sl) = slots.iter().find(|sl| sl.id == c.id) {
                            c.props.transform = sl.transform;
                        }
                    }
                }
                continue;
            }
            // reframe: like frame, but rebuilds the frame's children even when already there (drops recorded leftovers)
            if r.field == "reframe" {
                if v >= 1.0 {
                    // fresh from the timeline (old clips are not reused), then empty holders get back what the game
                    // added into them at run time (KKL addChild: not in the timeline)
                    let old = n.children.clone();
                    n.children.clear();
                    n.props.frame = 0;
                    self.enter_frame(n, v as u16, false);
                    fn graft(fresh: &mut RigNode, old: &RigNode) {
                        if fresh.children.is_empty() && !old.children.is_empty() {
                            fresh.children = old.children.clone();
                            return;
                        }
                        for c in fresh.children.iter_mut() {
                            if let Some(o) = old.children.iter().find(|o| o.id == c.id) {
                                c.props.tint = o.props.tint.or(c.props.tint);
                                c.props.visible = o.props.visible;
                                graft(c, o);
                            }
                        }
                    }
                    let mut holder = n.clone();
                    holder.children = old;
                    graft(n, &holder);
                }
                continue;
            }
            // shown: 0 hides the piece, otherwise shows it at that frame
            if r.field == "shown" {
                n.props.visible = v >= 1.0;
                if v >= 1.0 {
                    self.enter_frame_keeping(n, v as u16);
                }
                continue;
            }
            // alpha: Flash's alpha on the piece (0..1), set, never multiplied (KKL Hair_Sen line styles)
            if r.field == "alpha" {
                let mut t = n.props.tint.unwrap_or(uki_format::Tint::IDENTITY);
                t.mult[3] = v.clamp(0.0, 1.0);
                n.props.tint = Some(t);
                continue;
            }
            // hide: a non-zero value hides the piece; 0 leaves it as it is
            if r.field == "hide" {
                if v != 0.0 {
                    n.props.visible = false;
                }
                continue;
            }
            if r.field == "nomask" {
                if v != 0.0 {
                    n.props.mask = None;
                }
                continue;
            }
            let t = &mut n.props.transform.0;
            match r.field.as_str() {
                // a non-zero value: the piece is mirrored on x (Flash scaleX = -1 on an unmirrored piece); 0 leaves it
                "mirror" => {
                    if v != 0.0 && t[0] * t[3] - t[1] * t[2] > 0.0 {
                        let len = t[0].hypot(t[1]);
                        crate::util::flash_scale_x(t, -len);
                    }
                }
                // Flash's rotation setter: degrees, the scales (and a mirror) kept
                "rot" => {
                    let flip = if t[0] * t[3] - t[1] * t[2] < 0.0 { -1.0 } else { 1.0 };
                    let (sx, sy) = ((t[0] * t[0] + t[1] * t[1]).sqrt() * flip, (t[2] * t[2] + t[3] * t[3]).sqrt());
                    let d = exact.unwrap_or(v as f64);
                    let (sn, cs) = (crate::util::flash_sin(d) as f32, crate::util::flash_cos(d) as f32);
                    (t[0], t[1], t[2], t[3]) = (sx * cs, sx * sn, -sy * sn, sy * cs);
                }
                // Flash's x/y setters keep whole twips, cut toward zero: a formula's double exactly (as Flash does), a
                // table's f32 with a thousandth of a twip of slack (a value meant as a whole twip may sit just below it)
                "x" => t[4] = exact.map_or_else(|| twip_cut(v), exact_twip),
                "y" => t[5] = exact.map_or_else(|| twip_cut(v), exact_twip),
                "sx" => set_scale_x(t, v),
                "sy" => set_scale_y(t, v),
                // both sizes at once (Flash's scale), each axis keeps its direction
                "scale" => {
                    for (i, j) in [(0, 1), (2, 3)] {
                        let len = t[i].hypot(t[j]).max(1e-9);
                        t[i] *= v / len;
                        t[j] *= v / len;
                    }
                }
                _ => {}
            }
            }
        }
        sliders_set
    }

    /// Where the rules draw a part's lifted pieces (field `lift`): the groups they go into.
    pub(crate) fn lifted_to<'a>(&'a self, part: &'a str) -> impl Iterator<Item = String> + 'a {
        self.pack.stages.get("drawn").into_iter().flatten().flat_map(|s| self.stage_rules(s)).map(|&i| &self.pack.option_sets[i])
            .filter(move |r| r.field == "lift" && r.names.len() > 1 && r.names[0] == part).map(|r| format!("{}/{}", r.path, r.names[1]))
    }

    /// Every stage the pack runs at build point `point`, in order; the sliders they set.
    pub(crate) fn run_stages(&self, tree: &mut RigNode, ch: &Character, point: &str) -> Vec<(&str, f64)> {
        let mut set = Vec::new();
        for st in self.pack.stages.get(point).into_iter().flatten() {
            set.extend(self.general_rules(tree, ch, st));
        }
        set
    }
}

/// Flash's x/y setter on a double: whole twips, cut toward zero.
fn exact_twip(v: f64) -> f32 {
    ((v * 20.0).trunc() / 20.0) as f32
}
