//! Builds a character's part tree from the pack: tabs, colours, sliders, accessory copies, then every rule in order.
use super::*;
use uki_format::Props;

impl Engine {
    /// The rig tree with the character's options applied.
    pub fn build(&self, ch: &Character) -> RigNode {
        self.build_linked(&self.linked(ch))
    }

    /// `build` for a character `linked` has been through (layers take items off one by one: what the others were
    /// given by them stays).
    pub(crate) fn build_linked(&self, ch: &Character) -> RigNode {
        let tree = self.build_once(ch);
        if crate::env("UKI_OUTFIT_CHECK").is_some() {
            let full = crate::outfit::without_cache(|| self.build_once(ch));
            assert!(tree == full, "outfit cache: build differs from a full build");
        }
        tree
    }

    fn build_once(&self, ch: &Character) -> RigNode {
        let mut tree = self.build_plain(ch);
        self.tan_lines(ch, &mut tree);
        self.part_colors(ch, &mut tree);
        self.paint(ch, &mut tree);
        self.effects(ch, &mut tree);
        // rules on the coloured character (pieces another item's parts go in front of)
        self.run_stages(&mut tree, ch, "drawn");
        // Flash never draws a display object that masks another
        let mut masks = Vec::new();
        fn collect(n: &RigNode, out: &mut Vec<String>) {
            if let Some(m) = &n.props.mask {
                out.push(m.clone());
            }
            for c in &n.children {
                collect(c, out);
            }
        }
        collect(&tree, &mut masks);
        for m in masks {
            if let Some(n) = tree.find_mut(&m) {
                n.props.is_mask = true;
            }
        }
        // patterns last: their masks are copies of the pieces, so the pieces stay drawn
        self.patterns(ch, &mut tree);
        // the overlay goes over everything the character draws
        if let Some(o) = &ch.overlay {
            let t = tree.props.tint.unwrap_or(Tint::IDENTITY);
            tree.props.tint = Some(t.then(&o.tint()));
        }
        tree
    }

    /// The colour an item shows in a slot when the character sets none: the item's own default (or one an add-on
    /// gave it), else the colour it was recorded with on its first plain piece of that slot.
    pub fn default_color(&self, tab: &str, option: u32, slot: u8) -> Option<uki_format::Rgba> {
        let t = self.tab_named(tab)?;
        if let Some((_, _, c)) = self.pack.stack.colors.iter().find(|(x, o, _)| x == tab && *o == option) {
            if let Some(c) = c.get(slot as usize).copied().flatten() {
                return Some(c);
            }
        }
        if let Some(c) = t.default_colors.get(option as usize).and_then(|d| d.get(slot as usize)) {
            return Some(*c);
        }
        let ops = t.options.get(option as usize)?;
        let find = |path: &str| -> Option<Tint> {
            for op in ops {
                match op {
                    uki_format::Op::Replace { path: p, node } => {
                        if path == p { return node.props.tint; }
                        if let Some(r) = path.strip_prefix(&format!("{p}/")) { if let Some(n) = node.find(r) { return n.props.tint; } }
                    }
                    uki_format::Op::Children { path: p, list } => {
                        for c in list {
                            if let uki_format::ChildRef::New(n) = c {
                                let base = format!("{p}/{}", n.id);
                                if path == base { return n.props.tint; }
                                if let Some(r) = path.strip_prefix(&format!("{base}/")) { if let Some(n) = n.find(r) { return n.props.tint; } }
                            }
                        }
                    }
                    uki_format::Op::Set { path: p, props, .. } if p == path && props.tint.is_some() => return props.tint,
                    _ => {}
                }
            }
            self.pack.base.find(path).and_then(|n| n.props.tint)
        };
        t.bindings.get(option as usize)?.iter().filter(|b| b.slot == slot && b.shade.is_none() && b.source.is_none() && b.slot_expr.is_none())
            .find_map(|b| find(&b.path).filter(|t| t.mult[..3].iter().all(|m| *m == 0.0)))
            .map(|t| uki_format::Rgba(t.add[0].round().clamp(0.0, 255.0) as u8, t.add[1].round().clamp(0.0, 255.0) as u8, t.add[2].round().clamp(0.0, 255.0) as u8, 255))
    }

    /// An accessory copy's colour when the copy sets none: the option's stored default, else the tint its art
    /// carries on the first plain piece bound to that slot. None for options KKL leaves uncoloured.
    pub fn default_copy_color(&self, family: &str, option: u32, slot: u8) -> Option<uki_format::Rgba> {
        let f = self.accessory_named(family)?;
        if f.uncolored.contains(&option) {
            return None;
        }
        if let Some(c) = f.default_colors.get(option as usize).and_then(|d| d.get(slot as usize).copied().flatten()) {
            return Some(c);
        }
        let [node, _] = f.options.get(option as usize)?;
        f.bindings.get(option as usize)?.iter().filter(|b| b.slot == slot && b.shade.is_none())
            .find_map(|b| node.find(&b.path).and_then(|n| n.props.tint).filter(|t| t.mult[..3].iter().all(|m| *m == 0.0)))
            .map(|t| uki_format::Rgba(t.add[0].round().clamp(0.0, 255.0) as u8, t.add[1].round().clamp(0.0, 255.0) as u8, t.add[2].round().clamp(0.0, 255.0) as u8, 255))
    }

    /// The tan tab (its options only recolour body pieces) and the skin tab (the other tab colouring most of them),
    /// found from the pack's data.
    pub fn tan_tabs(&self) -> Option<(String, String)> {
        let free = uki_format::Keep::TINT | uki_format::Keep::FRAME;
        let tint_only = |op: &uki_format::Op| matches!(op, uki_format::Op::Set { keep, .. } if *keep | free == uki_format::Keep::ALL);
        let tan = self.pack.tabs.iter().find(|t| {
            t.options.iter().flatten().all(tint_only) && t.options.iter().flatten().any(tint_only) && t.bindings.iter().any(|b| !b.is_empty())
        })?;
        let zones: std::collections::HashSet<&str> = tan.bindings.iter().flatten().map(|b| b.path.as_str()).collect();
        let skin = self.pack.tabs.iter().filter(|t| t.name != tan.name).max_by_key(|t| {
            t.bindings.get(t.default as usize).map_or(0, |b| b.iter().filter(|b| zones.contains(b.path.as_str())).count())
        })?;
        Some((tan.name.clone(), skin.name.clone()))
    }

    /// Body parts in their own skin colour (`Character::part_colors`): the character built again with that colour as
    /// its skin; under the part's paths every tint that differs between the two builds (what the skin colour paints,
    /// shades included) is taken from it.
    fn part_colors(&self, ch: &Character, tree: &mut RigNode) {
        if ch.part_colors.is_empty() {
            return;
        }
        let Some((_, skin)) = self.tan_tabs() else { return };
        let Some(st) = self.tab_named(&skin) else { return };
        let mut c0 = ch.clone();
        c0.part_colors.clear();
        c0.tan_lines.clear();
        c0.patterns.clear();
        let plain = self.build_plain(&c0);
        let mut built: Vec<(uki_format::Rgba, RigNode)> = Vec::new();
        fn copy(to: &mut RigNode, plain: &RigNode, other: &RigNode) {
            if plain.props.tint != other.props.tint && to.id == other.id {
                to.props.tint = other.props.tint;
            }
            for c in to.children.iter_mut() {
                if let (Some(p), Some(o)) = (plain.children.iter().find(|x| x.id == c.id), other.children.iter().find(|x| x.id == c.id)) {
                    copy(c, p, o);
                }
            }
        }
        for (name, color) in &ch.part_colors {
            let Some(part) = self.pack.stack.body_parts.iter().find(|p| p.name == *name) else { continue };
            if !built.iter().any(|(c, _)| c == color) {
                let mut c1 = c0.clone();
                let mut slots = c1.colors.get(&st.name).cloned().unwrap_or_default();
                uki_format::set_color(&mut slots, 0, Some(*color));
                c1.colors.insert(st.name.clone(), slots);
                built.push((*color, self.build_plain(&c1)));
            }
            let other = &built.iter().find(|(c, _)| c == color).unwrap().1;
            for p in &part.paths {
                if let (Some(n), Some(a), Some(b)) = (tree.find_mut(p), plain.find(p), other.find(p)) {
                    copy(n, a, b);
                }
            }
        }
    }

    /// Tan lines (`Character::tan_lines`): every skin piece goes towards the tan colour by the largest amount (shades
    /// by the same ratio); inside each item's shape, built as if worn, it goes back to its untanned colour (fully at
    /// the largest amount, partly below). The shape is drawn over each skin piece its item is drawn above, clipped to
    /// that piece (nipples, shading and outlines stay on top), multiplied or screened so the skin keeps its shading.
    /// Where an item puts a body part in another frame (a bra's supported chest), the shape on that part is moved
    /// from the worn frame's outline onto the bare one's (`reshaped_parts`).
    fn tan_lines(&self, ch: &Character, tree: &mut RigNode) {
        if ch.tan_lines.iter().all(|t| t.2 <= 0.0) {
            return;
        }
        let Some((tan_tab, skin_tab)) = self.tan_tabs() else { return };
        // the tan colour: custom, else the option's own default
        let tan = {
            let Some(tt) = self.tab_named(&tan_tab) else { return };
            let to = ch.options.get(&tan_tab).copied().unwrap_or(tt.default) as usize;
            let Some(c) = ch.colors.get(&tan_tab).and_then(|c| c.first().copied().flatten()).or_else(|| tt.default_colors.get(to)?.first().copied()) else { return };
            [c.0, c.1, c.2].map(|v| v as f32)
        };
        let amax = ch.tan_lines.iter().map(|t| t.2.clamp(0.0, 1.0)).fold(0.0f32, f32::max);
        let lines: Vec<(String, u32, f32)> = ch.tan_lines.iter().map(|(t, o, a)| (t.clone(), *o, a.clamp(0.0, 1.0) / amax)).collect();
        let Some(st) = self.tab_named(&skin_tab) else { return };
        let so = ch.options.get(&skin_tab).copied().unwrap_or(st.default) as usize;
        // tan the skin: every piece the skin tab colours goes towards the tan colour by the largest amount, shades by
        // the same ratio as the first fill piece (keeps the shading); the untanned tree is kept for the lines
        let untanned = tree.clone();
        let fills: Vec<&String> = st.bindings.get(so).into_iter().flatten().filter(|b| b.slot == 0 && b.shade.is_none() && b.source.is_none()).map(|b| &b.path).collect();
        let Some(fill) = fills.iter().find_map(|s| tree.find(s).filter(|n| n.props.visible).and_then(|n| n.props.tint)) else { return };
        let ratio = [0, 1, 2].map(|i| (fill.add[i] + (tan[i] - fill.add[i]) * amax) / fill.add[i].max(1.0));
        let mut all: Vec<&str> = st.bindings.get(so).into_iter().flatten().filter(|b| b.source.is_none()).map(|b| b.path.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        for p in all {
            if let Some(t) = tree.find_mut(p).and_then(|n| n.props.tint.as_mut()) {
                for i in 0..3 {
                    t.add[i] = (t.add[i] * ratio[i]).clamp(0.0, 255.0);
                    t.mult[i] *= ratio[i];
                }
            }
        }
        // inside the shapes: back to the untanned colour
        self.shape_overlays(ch, tree, &lines, "tan", &|s, body, _| {
            let sk = tint_rgb(untanned.find(s))?;
            if (0..3).all(|i| (body[i] - sk[i]).abs() < 0.5 / 255.0) {
                return None;
            }
            Some(sk)
        });
    }

    /// Paint (`Character::paint`): skin in the shape of items (worn or not), as tan lines but the other way round:
    /// inside each shape the skin goes towards the paint's colour by its amount, and by the shape's own opacity (an
    /// item drawn with a fading gradient fades the paint). Shades keep their ratio to the skin, outlines stay. Done
    /// after tan lines and body part colours, on the skin as they leave it; drawn on the skin, so under every item.
    fn paint(&self, ch: &Character, tree: &mut RigNode) {
        if ch.paint.iter().all(|p| p.amount <= 0.0) {
            return;
        }
        let Some((_, skin_tab)) = self.tan_tabs() else { return };
        let Some(st) = self.tab_named(&skin_tab) else { return };
        let so = ch.options.get(&skin_tab).copied().unwrap_or(st.default) as usize;
        // each piece's colour against the skin's main fill, in the plain character (shades are darker by a ratio)
        let mut c0 = ch.clone();
        c0.paint.clear();
        c0.tan_lines.clear();
        c0.part_colors.clear();
        c0.patterns.clear();
        let plain = self.build_plain(&c0);
        let fill = st.bindings.get(so).into_iter().flatten()
            .filter(|b| b.slot == 0 && b.shade.is_none() && b.source.is_none())
            .find_map(|b| tint_rgb(plain.find(&b.path).filter(|n| n.props.visible)));
        let Some(fill) = fill else { return };
        let lines: Vec<(String, u32, f32)> = ch.paint.iter().map(|p| (p.tab.clone(), p.option, p.amount.clamp(0.0, 1.0))).collect();
        let colors: Vec<[f32; 3]> = ch.paint.iter().map(|p| [p.color.0, p.color.1, p.color.2].map(|v| v as f32 / 255.0)).collect();
        self.shape_overlays(ch, tree, &lines, "paint", &|s, _, k| {
            let own = tint_rgb(plain.find(s))?;
            Some([0, 1, 2].map(|i| (colors[k][i] * own[i] / fill[i].max(1e-3)).clamp(0.0, 1.0)))
        });
    }

    /// Items' shapes over the skin (tan lines, paint): each line's item built as if worn, its shape drawn over every
    /// skin piece its item is drawn above, clipped to that piece, multiplied and screened so the piece goes from its
    /// colour now (`body`) towards `target(piece, body, line)` by the line's amount (None: this piece stays).
    fn shape_overlays(&self, ch: &Character, tree: &mut RigNode, lines: &[(String, u32, f32)], tag: &str, target: &dyn Fn(&str, [f32; 3], usize) -> Option<[f32; 3]>) {
        let Some((_, skin_tab)) = self.tan_tabs() else { return };
        let mut c0 = ch.clone();
        c0.tan_lines.clear();
        c0.paint.clear();
        let mut c3 = c0.clone();
        for (t, o, _) in lines {
            c3.options.insert(t.clone(), *o);
            c3.worn.insert(t.clone(), true);
        }
        let worn2 = self.build_plain(&c3);
        let reshaped = self.reshaped_parts(tree, &worn2);
        // every line's shapes: (node, world transform, amount)
        let mut copies: Vec<(RigNode, Affine, f32, usize, usize)> = Vec::new();
        // draw order of the worn build (preorder), so a shape only goes on skin drawn under its item
        let mut order: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        fn number(n: &RigNode, path: &str, order: &mut std::collections::HashMap<String, usize>) {
            for c in &n.children {
                let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
                let k = order.len();
                order.insert(p.clone(), k);
                number(c, &p, order);
            }
        }
        number(&worn2, "", &mut order);
        let rank = |p: &str| -> usize {
            let mut p = p;
            loop {
                if let Some(k) = order.get(p) {
                    return *k;
                }
                match p.rsplit_once('/') {
                    Some((up, _)) => p = up,
                    None => return 0,
                }
            }
        };
        let mut cb = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (li, (t, o, a)) in lines.iter().enumerate() {
            let a = *a;
            if a <= 0.0 {
                continue;
            }
            let Some(it) = self.tab_named(t) else { continue };
            let mut paths: Vec<String> = Vec::new();
            for op in it.options.get(*o as usize).into_iter().flatten() {
                match op {
                    uki_format::Op::Replace { path, .. } | uki_format::Op::Set { path, .. } => paths.push(path.clone()),
                    uki_format::Op::Children { path, list } => paths.extend(list.iter().filter_map(|c| match c {
                        uki_format::ChildRef::New(n) => Some(format!("{path}/{}", n.id)),
                        _ => None,
                    })),
                    _ => {}
                }
            }
            // and the pieces its colours paint (parts the rules set, not the option: a sock's foot by the leg pose)
            for b in it.bindings.get(*o as usize).into_iter().flatten() {
                if b.source.is_none() && !paths.contains(&b.path) {
                    paths.push(b.path.clone());
                }
            }
            // each from its highest container the character hides (a bra's container when no bra is worn), once
            let visible = |t: &RigNode, p: &str| t.find(p).is_some_and(|n| n.props.visible);
            let mut tops: Vec<String> = Vec::new();
            for mut p in paths {
                while let Some((up, _)) = p.rsplit_once('/') {
                    if visible(tree, up) || !visible(&worn2, up) {
                        break;
                    }
                    p = up.to_string();
                }
                if !tops.iter().any(|t| p == *t || p.starts_with(&format!("{t}/"))) {
                    tops.retain(|t| !t.starts_with(&format!("{p}/")));
                    tops.push(p);
                }
            }
            for p in tops {
                if !worn2.find(&p).is_some_and(|n| n.props.visible) {
                    continue;
                }
                // with the clip layers that cut it in the worn character (a sock's leg piece is cut by the leg's
                // outline: without it its art spills over the other leg)
                let Some((src, w)) = with_clips(&worn2, &p) else { continue };
                let mut pts = Vec::new();
                self.outline_points(&RigNode { props: Props { transform: Affine::IDENTITY, ..src.props.clone() }, ..src.clone() }, &w, &mut pts);
                for q in pts {
                    cb = [cb[0].min(q.0), cb[1].min(q.1), cb[2].max(q.0), cb[3].max(q.1)];
                }
                copies.push((src, w, a, rank(&p), li));
            }
        }
        if copies.is_empty() {
            return;
        }
        // the skin pieces: what the skin tab colours
        let Some(st) = self.tab_named(&skin_tab) else { return };
        let so = ch.options.get(&skin_tab).copied().unwrap_or(st.default) as usize;
        let mut skins: Vec<String> = Vec::new();
        for b in st.bindings.get(so).into_iter().flatten() {
            if b.slot == 0 && b.source.is_none() && !skins.contains(&b.path) {
                skins.push(b.path.clone());
            }
        }
        fn paint(n: &mut RigNode, rgb: [f32; 3]) {
            n.props.tint = match n.kind {
                NodeKind::Shape(_) => Some(Tint { mult: [0.0, 0.0, 0.0, 1.0], add: [rgb[0], rgb[1], rgb[2], 0.0] }),
                _ => None,
            };
            n.props.blend = Default::default();
            for c in &mut n.children {
                paint(c, rgb);
            }
        }
        for s in skins {
            let Some(sn) = tree.find(&s).filter(|n| n.props.visible).cloned() else { continue };
            let Some(sw) = node_world(tree, &s) else { continue };
            // this piece's colour now (0..1)
            let Some(body) = tint_rgb(tree.find(&s)) else { continue };
            // only pieces the shapes reach
            let mut pts = Vec::new();
            self.outline_points(&RigNode { props: Props { transform: Affine::IDENTITY, ..sn.props.clone() }, ..sn.clone() }, &sw, &mut pts);
            if !pts.iter().any(|q| q.0 >= cb[0] && q.0 <= cb[2] && q.1 >= cb[1] && q.1 <= cb[3]) {
                continue;
            }
            let (parent, last) = s.rsplit_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), s.clone()));
            let pw = sn.props.transform.inverse().then(&sw);
            // on a reshaped part (a breast) the shape is projected from its covered outline onto its freed one and
            // clipped to the part's outline; elsewhere it stays as drawn, clipped to the skin piece
            let re = reshaped.iter().find(|r| s.starts_with(&format!("{}/", r.path)));
            let mask_id = format!("{last}_{tag}mask");
            let mask_path = if parent.is_empty() { mask_id.clone() } else { format!("{parent}/{mask_id}") };
            let outline = re.and_then(|r| r.outline.as_ref()).and_then(|o| Some((tree.find(o)?.clone(), node_world(tree, o)?)));
            let mask = match outline {
                Some((mut o, ow)) => {
                    o.props.transform = ow.then(&pw.inverse());
                    o.props.clip_depth = 0;
                    o.props.visible = true;
                    RigNode { id: mask_id, depth: sn.depth, ..o }
                }
                None => RigNode { id: mask_id, ..sn.clone() },
            };
            let mut add = vec![mask];
            for (k, blend, idle) in [(0, uki_format::Blend::Multiply, 255.0), (1, uki_format::Blend::Screen, 0.0)] {
                let mut kids = Vec::new();
                for (c, w, a, at, li) in &copies {
                    if *at <= rank(&s) {
                        continue;
                    }
                    let Some(to) = target(&s, body, *li) else { continue };
                    let want = [0, 1, 2].map(|i| body[i] + (to[i] - body[i]) * a);
                    // multiply by want/body where darker; screen with s where lighter: 1 - (1 - body)(1 - s) = want
                    let rgb = if k == 0 {
                        [0, 1, 2].map(|i| 255.0 * if want[i] < body[i] { want[i] / body[i].max(1e-3) } else { 1.0 })
                    } else {
                        [0, 1, 2].map(|i| 255.0 * if want[i] > body[i] { 1.0 - (1.0 - want[i]) / (1.0 - body[i]).max(1e-3) } else { 0.0 })
                    };
                    if rgb.iter().all(|v| (*v - idle).abs() < 0.5) {
                        continue;
                    }
                    let mut c = c.clone();
                    paint(&mut c, rgb);
                    c.props.transform = w.then(&pw.inverse());
                    c.props.visible = true;
                    if let Some(r) = re {
                        self.project_copy(&mut c, &pw, r);
                    }
                    kids.push(c);
                }
                if kids.is_empty() {
                    continue;
                }
                add.push(RigNode {
                    id: format!("{last}_{tag}{k}"),
                    kind: NodeKind::Group,
                    depth: sn.depth,
                    props: Props { blend, mask: Some(mask_path.clone()), ..Props::default() },
                    children: kids,
                    sprite: None,
                });
            }
            if add.len() < 2 {
                continue;
            }
            let par = if parent.is_empty() { Some(&mut *tree) } else { tree.find_mut(&parent) };
            let Some(par) = par else { continue };
            let Some(mut at) = par.children.iter().position(|c| c.id == last) else { continue };
            // after the piece's earlier overlays (paint goes over tan lines)
            let mine = format!("{last}_");
            while par.children.get(at + 1).is_some_and(|c| c.id.starts_with(&mine)) {
                at += 1;
            }
            for (i, n) in add.into_iter().enumerate() {
                par.children.insert(at + 1 + i, n);
            }
        }
    }

    /// Body parts the worn items show at another frame than bare (a bra's covered chest vs the freed one), each as
    /// a radial projection from its covered outline onto its freed one. The outline is the part's clip layer (the
    /// shape that cuts the part out), else its own drawn shapes.
    fn reshaped_parts(&self, bare: &RigNode, worn: &RigNode) -> Vec<Reshape> {
        let mut out = Vec::new();
        fn walk(e: &Engine, b: &RigNode, w: &RigNode, path: String, bm: Affine, wm: Affine, out: &mut Vec<Reshape>) {
            let (bm, wm) = (b.props.transform.then(&bm), w.props.transform.then(&wm));
            if !b.props.visible || !w.props.visible {
                return;
            }
            if b.sprite.is_some() && b.sprite == w.sprite && b.props.frame != w.props.frame {
                let clip = |n: &RigNode| n.children.iter().position(|c| c.props.visible && c.props.clip_depth > 0);
                let own = |n: &RigNode, m: &Affine| {
                    let mut pts = Vec::new();
                    match clip(n) {
                        Some(k) => e.outline_points(&n.children[k], &n.children[k].props.transform.then(m), &mut pts),
                        None => {
                            for c in n.children.iter().filter(|c| c.props.visible && matches!(c.kind, NodeKind::Shape(_))) {
                                e.outline_points(c, &c.props.transform.then(m), &mut pts);
                            }
                        }
                    }
                    pts
                };
                let (pw, pb) = (own(w, &wm), own(b, &bm));
                // landmark: a piece shown in both frames at another place, nearest the covered outline's middle (a
                // nipple): the projection is seen from it, so it lands exactly on its freed place
                let mid = |p: &[(f32, f32)]| {
                    let n = p.len().max(1) as f32;
                    p.iter().fold((0.0, 0.0), |a, q| (a.0 + q.0 / n, a.1 + q.1 / n))
                };
                let mw = mid(&pw);
                let mut mark: Option<((f32, f32), (f32, f32))> = None;
                for c in b.children.iter().filter(|c| c.props.visible && c.props.clip_depth == 0) {
                    let Some(o) = w.children.iter().find(|o| o.id == c.id && o.props.visible) else { continue };
                    let (cb, cw) = (c.props.transform.then(&bm).apply(0.0, 0.0), o.props.transform.then(&wm).apply(0.0, 0.0));
                    if d2(cb, cw) > 0.01 && mark.is_none_or(|m| d2(cw, mw) < d2(m.0, mw)) {
                        mark = Some((cw, cb));
                    }
                }
                if let (Some(rw), Some(rb)) = (Radial::new(&pw, mark.map(|m| m.0)), Radial::new(&pb, mark.map(|m| m.1))) {
                    let outline = clip(b).map(|k| format!("{path}/{}", b.children[k].id));
                    out.push(Reshape { path, outline, from: rw, to: rb });
                }
                return;
            }
            for c in &b.children {
                if let Some(o) = w.children.iter().find(|o| o.id == c.id) {
                    let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
                    walk(e, c, o, p, bm, wm, out);
                }
            }
        }
        walk(self, bare, worn, String::new(), Affine::IDENTITY, Affine::IDENTITY, &mut out);
        out
    }

    /// The node's shapes (`world`: its world transform) projected by `r`, as shapes made for this build.
    fn project_copy(&self, n: &mut RigNode, world: &Affine, r: &Reshape) {
        let w = n.props.transform.then(world);
        if let NodeKind::Shape(i) = n.kind {
            if let Some(sr) = self.shape(i) {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                for v in w.0.iter().chain(&[r.from.c.0, r.from.c.1, r.to.c.0, r.to.c.1]).chain(&r.from.r).chain(&r.to.r) {
                    v.to_bits().hash(&mut h);
                }
                let art = project_art(sr.art(), &w, &|p| r.map(p));
                n.kind = NodeKind::Shape(self.add_shape((i, h.finish()), art));
            }
        }
        for c in &mut n.children {
            self.project_copy(c, &w, r);
        }
    }

    /// Points along every visible shape's paths under `n` (whose world transform is `m`), about 2 px apart.
    pub(crate) fn outline_points(&self, n: &RigNode, m: &Affine, out: &mut Vec<(f32, f32)>) {
        if !n.props.visible {
            return;
        }
        if let NodeKind::Shape(i) = n.kind {
            if let Some(sr) = self.shape(i) {
                let art = sr.art();
                fn g(art: &uki_format::Art, gr: &uki_format::Group, m: &Affine, out: &mut Vec<(f32, f32)>) {
                    let m = gr.transform.then(m);
                    for c in &gr.children {
                        match c {
                            uki_format::Node::Group(cg) => g(art, cg, &m, out),
                            uki_format::Node::Shape { path, .. } => {
                                let Some(p) = art.paths.get(*path as usize) else { continue };
                                let mut last: Option<(f32, f32)> = None;
                                for pt in p.points.chunks_exact(2) {
                                    let q = m.apply(pt[0], pt[1]);
                                    if let Some(l) = last {
                                        let k = (d2(l, q).sqrt() / 2.0).ceil().min(200.0) as usize;
                                        for s in 1..k {
                                            let t = s as f32 / k as f32;
                                            out.push((l.0 + (q.0 - l.0) * t, l.1 + (q.1 - l.1) * t));
                                        }
                                    }
                                    out.push(q);
                                    last = Some(q);
                                }
                            }
                        }
                    }
                }
                g(art, &art.root, m, out);
            }
        }
        for c in &n.children {
            self.outline_points(c, &c.props.transform.then(m), out);
        }
    }

    /// The option a tab shows, as other items' variants see it: the character's, else the tab's default.
    fn chosen(&self, ch: &Character, tab: &str) -> Option<u32> {
        let o = ch.options.get(tab).copied().or_else(|| self.tab_named(tab).map(|t| t.default))?;
        Some(self.rule_alias(tab, o))
    }

    /// The option of `by` whose drawing a part shared with `tab` shows in this tree, when a rule picked it (a held item
    /// brings its own hand shape); None: the chosen one.
    fn drawn_option(&self, tree: &RigNode, tab: &str, by: &str) -> Option<u32> {
        let p = self.pack.stack.shared_parts.iter().find(|p| p.tab == tab && p.by == by)?;
        tree.find(&p.path).map(|n| n.props.frame).filter(|f| *f > 0).map(|f| f as u32 - 1)
    }

    /// The colour bindings of a tab's option as it shows now: an active variant with its own replaces the option's.
    pub(crate) fn shown_bindings<'a>(&self, tree: &RigNode, ch: &Character, tab: &'a uki_format::Tab, opt: usize) -> Option<&'a Vec<uki_format::ColorBinding>> {
        tab.variants
            .iter()
            .filter(|v| {
                self.drawn_option(tree, &tab.name, &v.when_tab).or_else(|| self.chosen(ch, &v.when_tab)) == Some(v.when_option)
                    && self.tab_named(&*v.when_tab).is_some_and(|t| ch.worn.get(&t.name).copied().unwrap_or(v.when_option != t.default || t.worn))
            })
            .find_map(|v| v.bindings.iter().find(|(o, _)| *o as usize == opt).map(|(_, b)| b))
            .or_else(|| tab.bindings.get(opt))
    }

    /// The tree before tan lines and masks.
    /// The outfit's edits: each tab's option (shown, hidden, variants), then settings. Reads only options, worn
    /// switches and settings (the outfit cache relies on it).
    pub(crate) fn dress(&self, tree: &mut RigNode, ch: &Character) {
        let is_worn = |tab: &uki_format::Tab, opt: u32| ch.worn.get(&tab.name).copied().unwrap_or(opt != tab.default || tab.worn);
        for &i in &self.order {
            let tab = &self.pack.tabs[i];
            let opt = ch.options.get(&tab.name).copied().unwrap_or(tab.default);
            if let Some(parent) = tab.part_of.as_deref().and_then(|p| self.tab_named(&*p)) {
                if !is_worn(parent, ch.options.get(&parent.name).copied().unwrap_or(parent.default)) {
                    continue;
                }
                // a part's default option can carry art of its own (nothing else shows it: the recordings start from it)
                if opt == tab.default {
                    for op in tab.options.get(opt as usize).into_iter().flatten() {
                        uki_format::apply_op_in(tree, op, &self.pack.sprites);
                    }
                }
            }
            let worn = is_worn(tab, opt);
            // KKL draws an unworn tab the same whatever option it holds (hidden lashes 34 vs 101 on
            // eye 13), and the base and every other tab were recorded with this one unworn
            if !worn && !tab.worn {
                continue;
            }
            if opt == tab.default {
                let ops = match (worn, tab.worn) {
                    (true, false) => &tab.show,
                    (false, true) => match tab.hide.get(opt as usize) {
                        Some(h) => h,
                        None => continue,
                    },
                    _ => continue,
                };
                for op in ops {
                    uki_format::apply_op_in(tree, op, &self.pack.sprites);
                }
                continue;
            }
            // a variant for the option another (worn) tab currently shows replaces the tab's own edits;
            // a part of another item (trouser leg) shows only while that item is worn. A tab that is not
            // worn takes its own edits: its take-off edits were recorded on top of those, and KKL draws
            // an unworn tab the same whatever option it holds (hidden lashes 34 on eye 13 opened the eye)
            let shows = |name: &str, opt: u32| {
                self.chosen(ch, name) == Some(opt)
                    && self.tab_named(&*name).is_some_and(|t| {
                        is_worn(t, opt)
                            && t.part_of.as_deref().and_then(|p| self.tab_named(&*p)).is_none_or(|pt| {
                                is_worn(pt, ch.options.get(&pt.name).copied().unwrap_or(pt.default))
                            })
                    })
            };
            let variant = tab
                .variants
                .iter()
                .filter(|v| worn && shows(&v.when_tab, v.when_option))
                .find_map(|v| v.options.iter().find(|(o, _)| *o == opt).map(|(_, ops)| ops));
            if let Some(ops) = variant.or_else(|| tab.options.get(opt as usize)) {
                for op in ops {
                    uki_format::apply_op_in(tree, op, &self.pack.sprites);
                }
            }
            if !worn {
                for op in tab.hide.get(opt as usize).into_iter().flatten() {
                    uki_format::apply_op_in(tree, op, &self.pack.sprites);
                }
            }
        }
        // settings (layer depth, ...): edits for the chosen value on top of the tab's option
        for tab in &self.pack.tabs {
            let Some(chosen) = ch.settings.get(&tab.name) else { continue };
            let opt = ch.options.get(&tab.name).copied().unwrap_or(tab.default) as usize;
            // an item not worn keeps its setting but shows nothing (the edits were recorded worn and
            // would put it back on: a hidden Tin at depth 3 drew)
            if !is_worn(tab, opt as u32) {
                continue;
            }
            for s in &tab.settings {
                // (the default value can have edits too: KKL's proper slot for it)
                let Some(&v) = chosen.get(&s.field) else { continue };
                if let Some(ops) = s.values.iter().find(|x| x.value == v).and_then(|x| x.options.get(opt)) {
                    for op in ops {
                        uki_format::apply_op_in(tree, op, &self.pack.sprites);
                    }
                }
            }
        }
    }

    pub(crate) fn build_plain(&self, ch: &Character) -> RigNode {
        // the outfit's tab and setting edits, kept from the last build of this outfit where the pack allows (`outfit`)
        let (mut tree, dressed) = match self.dressed_tree(ch) {
            Some(t) => ((*t).clone(), true),
            None => (self.pack.base.clone(), false),
        };
        // colours an add-on pack gave an item, where the character sets none
        let stacked;
        let ch = if self.pack.stack.colors.is_empty() {
            ch
        } else {
            let mut c = ch.clone();
            for (tab, o, cols) in &self.pack.stack.colors {
                let worn = c.options.get(tab).copied().or_else(|| self.tab_named(tab).map(|t| t.default));
                if worn == Some(*o) {
                    let have = c.colors.entry(tab.clone()).or_default();
                    for (i, x) in cols.iter().enumerate() {
                        if have.get(i).copied().flatten().is_none() {
                            uki_format::set_color(have, i, *x);
                        }
                    }
                }
            }
            stacked = c;
            &stacked
        };
        // sliders rules set (stage sliders: the arm frame from upper arm and forearm); everything after reads them as the
        // character's own
        // (set twice: the last value counts, its moves are applied once)
        let mut computed: Vec<(&uki_format::Slider, i32)> = Vec::new();
        for (n, v) in self.run_stages(&mut tree, ch, "inputs") {
            let Some(s) = self.slider_named(n) else { continue };
            match computed.iter_mut().find(|(c, _)| c.name == s.name) {
                Some(c) => c.1 = v as i32,
                None => computed.push((s, v as i32)),
            }
        }
        let with;
        let ch = if computed.is_empty() {
            ch
        } else {
            let mut c = ch.clone();
            for (s, v) in &computed {
                c.sliders.insert(s.name.clone(), *v);
            }
            with = c;
            &with
        };
        let is_worn = |tab: &uki_format::Tab, opt: u32| ch.worn.get(&tab.name).copied().unwrap_or(opt != tab.default || tab.worn);
        if !dressed {
            self.dress(&mut tree, ch);
        }
        // sliders (sizes, positions, poses), each only while its item is worn; their moves combine
        let mut active = Vec::new();
        for s in &self.pack.sliders {
            if computed.iter().any(|(c, _)| c.name == s.name) {
                continue;
            }
            let Some(&v) = ch.sliders.get(&s.name) else { continue };
            if v == s.default {
                continue;
            }
            if let Some(t) = s.item.as_deref().and_then(|i| self.tab_named(&*i)) {
                if !is_worn(t, ch.options.get(&t.name).copied().unwrap_or(t.default)) {
                    continue;
                }
            }
            active.push((s, v));
        }
        // the computed sliders, whatever is worn
        for &(s, v) in &computed {
            if v != s.default {
                active.push((s, v));
            }
        }
        uki_format::apply_sliders(&mut tree, &self.pack.base, &active, &self.pack.sprites, &self.pack.piece_roles.dress);
        // rules on the posed pieces: hands, turns, leg places, chest, head, body sizes, leg order, thighs
        self.run_stages(&mut tree, ch, "posed");
        if let Some(h) = crate::env("UKI_HIDE") {
            for p in h.split(',') {
                if let Some(n) = tree.find_mut(p) {
                    n.props.visible = false;
                }
            }
        }
        // a pose brings its own symbol of each limb piece: the frame the item chose, from that symbol
        // (or the worn item's own redraw of it: stack sprite_swaps)
        let worn_opt = |t: &String, o: u32| {
            self.tab_named(t).is_some_and(|tab| {
                let opt = ch.options.get(t).copied().unwrap_or(tab.default);
                opt == o && ch.worn.get(t).copied().unwrap_or(opt != tab.default || tab.worn)
            })
        };
        let swaps: HashMap<u32, u32> = self.pack.stack.sprite_swaps.iter().filter(|(t, o, _, _)| worn_opt(t, *o)).map(|(_, _, a, b)| (*a, *b)).collect();
        // swaps limited to the item's own nodes (stack swap_paths)
        let mut swap_at: HashMap<u32, Vec<&str>> = HashMap::new();
        for (t, o, a, p) in &self.pack.stack.swap_paths {
            if worn_opt(t, *o) && swaps.contains_key(a) {
                swap_at.entry(*a).or_default().push(p.as_str());
            }
        }
        let swap_here = |s: u32, path: &str| swap_at.get(&s).map_or(true, |v| v.iter().any(|p| path == *p || path.strip_prefix(*p).is_some_and(|r| r.starts_with('/'))));
        for p in &self.pack.pose_pieces {
            let base = self.pack.base.find(p).and_then(|n| n.sprite);
            // ... and places it where that symbol's timeline does
            let placed = p.rsplit_once('/').and_then(|(holder, id)| {
                let h = tree.find(holder)?;
                let def = self.pack.sprites.get(h.sprite? as usize)?;
                let slots = def.frames.get(h.props.frame.max(1) as usize - 1)?;
                (h.sprite != self.pack.base.find(holder).and_then(|n| n.sprite)).then(|| slots.iter().find(|s| s.id == id).map(|s| (s.transform, match s.art { uki_format::SlotArt::Sprite(i) => Some(i), _ => None }))).flatten()
            });
            if crate::env("UKI_DEBUG_POSE").is_some() {
                let h = p.rsplit_once('/').and_then(|(holder, _)| tree.find(holder)).and_then(|h| h.sprite);
                eprintln!("pose piece {p}: holder sprite {h:?} base {:?} piece {:?} placed {:?}", p.rsplit_once('/').and_then(|(holder, _)| self.pack.base.find(holder)).and_then(|n| n.sprite), tree.find(p).and_then(|n| n.sprite), placed.map(|x| x.1));
            }
            if let (Some((t, s)), Some(n)) = (placed, tree.find_mut(p)) {
                n.props.transform = t;
                // the holder's symbol brings its own symbol of the piece (KKL: a forearm frame range has its own clips)
                if let Some(s) = s.filter(|s| n.sprite.is_some() && Some(*s) != n.sprite) {
                    n.sprite = Some(s);
                }
            }
            if let Some(n) = tree.find_mut(p) {
                if let Some(to) = n.sprite.filter(|s| swap_here(*s, p)).and_then(|s| swaps.get(&s)) {
                    n.sprite = Some(*to);
                }
            }
            if let Some(n) = tree.find_mut(p) {
                // (Flash stops at a clip's last frame: an eye white with one frame, asked for its third)
                if let Some(d) = n.sprite.and_then(|i| self.pack.sprites.get(i as usize)) {
                    n.props.frame = n.props.frame.min(d.frames.len().max(1) as u16);
                }
                if n.sprite.is_some() && n.sprite != base && n.props.frame >= 1 {
                    let f = n.props.frame;
                    // what the game set on the pieces stays: their masks, shown state and colours
                    let old: Vec<(String, uki_format::Props)> = n.children.iter().map(|c| (c.id.clone(), c.props.clone())).collect();
                    uki_format::goto(n, f, &self.pack.sprites);
                    for c in n.children.iter_mut() {
                        if let Some((_, o)) = old.iter().find(|(id, _)| *id == c.id) {
                            c.props.mask = o.mask.clone();
                            c.props.is_mask = o.is_mask;
                            c.props.visible = o.visible;
                            c.props.tint = o.tint.or(c.props.tint);
                        }
                    }
                }
                // a clip used only as a mask is never drawn
                for c in n.children.iter_mut() {
                    if c.props.clip_depth == 0 && c.id.to_ascii_lowercase().contains("mask") {
                        c.props.visible = false;
                    }
                }
                self.tint_unbound(n, p, ch);
            }
        }
        // rules after the pose pieces: item frames, draw order, hit tests, places, scales, resting frames
        self.run_stages(&mut tree, ch, "pieces");
        let mut fr = ch.frames.clone();
        fr.sort_by_key(|(p, _)| p.matches('/').count());
        for (path, f) in &fr {
            if let Some(h) = path.strip_prefix("!hide:") {
                if let Some(n) = tree.find_mut(h) {
                    n.props.visible = false;
                    n.props.clip_depth = 0;
                }
                continue;
            }
            if let Some(n) = tree.find_mut(path) {
                if n.sprite.is_some() && *f >= 1 {
                    uki_format::goto(n, *f, &self.pack.sprites);
                }
            }
        }
        for (path, a) in &ch.alphas {
            if let Some(n) = tree.find_mut(path) {
                let mut t = n.props.tint.unwrap_or(uki_format::Tint::IDENTITY);
                t.mult[3] = a.clamp(0.0, 1.0);
                n.props.tint = Some(t);
            }
        }
        // rules after the character's own frames: late fixes, arm layers
        self.run_stages(&mut tree, ch, "framed");
        // an item's redraw of a frame of a clip it shares with other items (a brow shape is a frame of the brow
        // clip): the worn item's copy of the clip, at the frame shown (stack sprite_swaps; pose pieces had theirs)
        if !swaps.is_empty() {
            fn walk(n: &mut RigNode, path: &str, swaps: &HashMap<u32, u32>, here: &dyn Fn(u32, &str) -> bool, sprites: &[uki_format::SpriteDef]) {
                if let Some((from, to)) = n.sprite.filter(|s| here(*s, path)).and_then(|s| swaps.get(&s).map(|t| (s, *t))) {
                    // children the clip's frame placed (nested clips as clips), not a recorded copy the item drew
                    let from_frames = n.props.frame >= 1 && sprites.get(from as usize).and_then(|d| d.frames.get(n.props.frame as usize - 1)).is_some_and(|fr| {
                        fr.iter().all(|x| match x.art {
                            uki_format::SlotArt::Sprite(_) => n.children.iter().find(|c| c.id == x.id).map_or(true, |c| c.sprite.is_some()),
                            _ => true,
                        })
                    });
                    if !from_frames {
                        return;
                    }
                    n.sprite = Some(to);
                    if n.props.frame >= 1 {
                        let f = n.props.frame;
                        let old: Vec<(String, uki_format::Props)> = n.children.iter().map(|c| (c.id.clone(), c.props.clone())).collect();
                        uki_format::goto(n, f, sprites);
                        for c in n.children.iter_mut() {
                            if let Some((_, o)) = old.iter().find(|(id, _)| *id == c.id) {
                                c.props.mask = o.mask.clone();
                                c.props.is_mask = o.is_mask;
                                c.props.visible = o.visible;
                                c.props.tint = o.tint.or(c.props.tint);
                            }
                        }
                    }
                }
                for c in n.children.iter_mut() {
                    let cp = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
                    walk(c, &cp, swaps, here, sprites);
                }
            }
            walk(&mut tree, "", &swaps, &swap_here, &self.pack.sprites);
        }
        // colors: re-tint the nodes bound to each customized slot
        // (several tabs can colour one piece, a chest its top's: the last one's opacity counts, not all of them
        // multiplied; here each piece's own from before)
        let mut own_alpha: HashMap<String, f32> = HashMap::new();
        for tab in &self.pack.tabs {
            let opt = ch.options.get(&tab.name).copied().unwrap_or(tab.default) as usize;
            // an item not worn paints nothing: its bindings can be pieces another item shows (gloves
            // and tan colour the bare hand and skin pieces)
            if !is_worn(tab, opt as u32) {
                continue;
            }
            if let Some(parent) = tab.part_of.as_deref().and_then(|p| self.tab_named(&*p)) {
                if !is_worn(parent, ch.options.get(&parent.name).copied().unwrap_or(parent.default)) {
                    continue;
                }
            }
            let Some(own) = self.shown_bindings(&tree, ch, tab, opt) else { continue };
            // pieces a chosen setting value moved or replaced carry the option's bindings under their new paths
            let mut bindings: Vec<&uki_format::ColorBinding> = own.iter().collect();
            for st in &tab.settings {
                if let Some(v) = ch.settings.get(&tab.name).and_then(|m| m.get(&st.field)) {
                    if let Some(sv) = st.values.iter().find(|x| x.value == *v) {
                        bindings.extend(sv.bindings.get(opt).into_iter().flatten());
                    }
                }
            }
            // two-tone layers: compare the effective colors (custom, else the item's own default)
            if let Some(toggles) = tab.toggles.get(opt).filter(|t| !t.is_empty()) {
                // effective color of a tab's slot: custom, else the item's own default (its plain binding)
                let effective = |src: &str, slot: u8| -> Option<[u8; 3]> {
                    if let Some(Some(c)) = ch.colors.get(src).and_then(|c| c.get(slot as usize)) {
                        return Some([c.0, c.1, c.2]);
                    }
                    let st = self.tab_named(&*src)?;
                    let so = ch.options.get(src).copied().unwrap_or(st.default) as usize;
                    let b = st.bindings.get(so)?.iter().find(|b| b.slot == slot && b.shade.is_none() && b.source.is_none())?;
                    let t = tree.find(&b.path)?.props.tint?;
                    let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                    Some([c(t.add[0]), c(t.add[1]), c(t.add[2])])
                };
                // only re-evaluated when the compared tab has custom colors (else the rig already matches)
                let states: Vec<(String, bool)> = toggles
                    .iter()
                    .filter_map(|t| {
                        let src = t.source.as_deref().unwrap_or(&tab.name);
                        let src_b = t.b_source.as_deref().unwrap_or(src);
                        (ch.colors.contains_key(src) || ch.colors.contains_key(src_b)).then_some(())?;
                        Some((t.path.clone(), (effective(src, t.a)? != effective(src_b, t.b)?) == t.shown))
                    })
                    .collect();
                for (path, visible) in states {
                    if let Some(n) = tree.find_mut(&path) {
                        n.props.visible = visible;
                    }
                }
            }
            // a slot left at its default keeps the rig's recorded colours; a bound piece the rig shows uncoloured (a frame a rule
            // entered brought it fresh) takes the colour that slot shows on its other plain pieces
            let mut shown: HashMap<(String, usize), crate::Rgb3> = HashMap::new();
            for b in bindings.iter().filter(|b| b.shade.is_none() && !b.shifted) {
                let src = b.source.as_deref().unwrap_or(&tab.name).to_string();
                if let Some(t) = tree.find(&b.path).and_then(|n| n.props.tint).filter(|t| t.mult[..3].iter().all(|m| *m == 0.0)) {
                    shown.entry((src, b.slot as usize)).or_insert([t.add[0].round().clamp(0.0, 255.0) as u8, t.add[1].round().clamp(0.0, 255.0) as u8, t.add[2].round().clamp(0.0, 255.0) as u8]);
                }
            }
            for b in bindings.iter().copied() {
                // the slot belongs to the binding's source tab (another item's colors) or this tab
                let src = b.source.as_deref().unwrap_or(&tab.name);
                let mut slot = b.slot as usize;
                if let Some(e) = &b.slot_expr {
                    let vars = HashMap::new();
                    let scope = crate::formula::RuleScope { engine: self, ch, tree: &tree, vars: &vars, rule: None, table2: None };
                    match uki_format::expr::Expr::parse(e).ok().and_then(|x| x.eval(&scope)) {
                        Some(v) if v >= 0.0 => slot = v as usize,
                        // KKL does not colour it: the piece shows its art colour (not the recorded character's)
                        _ => {
                            if let Some(n) = tree.find_mut(&b.path) {
                                n.props.tint = None;
                            }
                            continue;
                        }
                    }
                }
                if b.shifted {
                    if let Some(st) = self.tab_named(&*src) {
                        let so = ch.options.get(src).copied().unwrap_or(st.default) as usize;
                        slot += st.slot_offset.get(so).copied().unwrap_or(0) as usize;
                    }
                }
                // a slot the option does not define is never coloured, the tab's own or another's (KKL's colour
                // check throws for it): the piece keeps its art colour
                if let Some(st) = self.tab_named(&*src) {
                    let so = ch.options.get(src).copied().unwrap_or(st.default) as usize;
                    if st.slot_count.get(so).is_some_and(|n| slot >= *n as usize) {
                        continue;
                    }
                }
                let custom = ch.colors.get(src).and_then(|c| c.get(slot)).copied().flatten();
                let col = match custom {
                    Some(c) => c,
                    None => {
                        if tree.find(&b.path).is_none_or(|n| n.props.tint.is_some()) {
                            continue;
                        }
                        // (an item made from a template has no recorded tints: its art carries its colours, as exported)
                        let Some(rgb) = shown.get(&(src.to_string(), slot)) else { continue };
                        uki_format::Rgba(rgb[0], rgb[1], rgb[2], 255)
                    }
                };
                let col = &col;
                // KKL reaches a piece through its timeline name, which names the LAST instance placed under it; the
                // converter names a second instance <name>1 (a real piece of that name has its own binding)
                let mut path = String::new();
                for seg in b.path.split('/') {
                    let base = if path.is_empty() { seg.to_string() } else { format!("{path}/{seg}") };
                    let dup = format!("{base}1");
                    let named = |p: &str| bindings.iter().any(|o| o.path == p || o.path.strip_prefix(p).is_some_and(|r| r.starts_with('/')));
                    path = if tree.find(&dup).is_some() && !named(&dup) { dup } else { base };
                }
                if let Some(n) = tree.find_mut(&path) {
                    let mut t = n.props.tint.unwrap_or(Tint::IDENTITY);
                    let rgb = match b.shade.and_then(|i| self.pack.shades.get(i as usize)) {
                        Some(shade) => shade.apply(*col),
                        None => [col.0, col.1, col.2],
                    };
                    for i in 0..3 {
                        t.mult[i] = 0.0;
                        t.add[i] = rgb[i] as f32;
                    }
                    t.mult[3] = *own_alpha.entry(path).or_insert(t.mult[3]);
                    see_through(&mut t, col.3);
                    n.props.tint = Some(t);
                }
            }
        }
        // before the copies: a hidden part offers no place
        self.hide_by_tags(&mut tree, ch);
        // accessory copies, each under its attach point's body part. A copy is numbered by its slot in its family (KKL's
        // `<copy id><slot>_<side>`; setting "slot" when imported from a code); copies that hang on another copy (a ribbon
        // on a hairpiece) go after the copies they hang on
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut order: Vec<(u8, usize, usize)> = Vec::new();
        for (i, c) in ch.copies.iter().enumerate() {
            let k = seen.entry(c.family.as_str()).or_insert(0);
            let slot = c.settings.get("slot").map_or(*k, |&s| s.max(0) as usize);
            *k += 1;
            let on_copy = self.accessory_named(&*c.family).and_then(|fam| {
                let attach = c.attach.unwrap_or(fam.default_attach);
                fam.attach.iter().find(|a| a.value == attach).map(|ap| ap.mounts.iter().any(|m| self.pack.base.find(&m.parent).is_none()))
            });
            // (and copies on an offered place last of all)
            order.push((if self.copy_attaches(c) { 2 } else { on_copy.unwrap_or(false) as u8 }, i, slot));
        }
        order.sort_by_key(|o| (o.0, o.1));
        for (_, i, slot) in order {
            let c = &ch.copies[i];
            if let Some(seat) = self.copy_seat(&tree, ch, c) {
                if let Some(seat) = seat {
                    self.seat_copy(&mut tree, slot, c, ch, seat);
                }
                continue;
            }
            self.mount_copy(&mut tree, slot, c, ch, None);
            // hidden by another tab (a hat over hairpieces / ribbons on the head): both sides, things hung on it go too
            if let Some(fam) = self.accessory_named(&*c.family) {
                let attach = c.attach.unwrap_or(fam.default_attach);
                if fam.hide_rules.iter().any(|r| r.attach.contains(&attach) && r.when.iter().all(|w| self.cond_holds(w, ch))) {
                    for s in 0..2 {
                        if let Some(p) = path_of_id(&tree, &format!("{}{slot}_{s}", fam.copy_id), "") {
                            if let Some(n) = tree.find_mut(&p) {
                                n.props.visible = false;
                            }
                        }
                    }
                }
            }
        }
        // rules on the copies themselves (every copy is in the tree now)
        self.run_stages(&mut tree, ch, "copies");
        self.hide_by_tags(&mut tree, ch);
        tree
    }
}

fn d2(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)
}

/// World transform of the node at `path` (its own transform included).
fn node_world(tree: &RigNode, path: &str) -> Option<Affine> {
    let mut m = tree.props.transform;
    let mut n = tree;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        n = n.children.iter().find(|c| c.id == seg)?;
        m = n.props.transform.then(&m);
    }
    Some(m)
}


/// A part's outline seen from its centre: the farthest outline point per direction.
#[derive(Clone, Debug)]
pub(crate) struct Radial {
    pub(crate) c: (f32, f32),
    pub(crate) r: Vec<f32>,
}

const RAYS: usize = 120;

impl Radial {
    /// `centre`: the point both outlines are seen from (a landmark), else the outline's middle
    pub(crate) fn new(pts: &[(f32, f32)], centre: Option<(f32, f32)>) -> Option<Radial> {
        if pts.len() < 8 {
            return None;
        }
        let n = pts.len() as f32;
        let c = centre.unwrap_or_else(|| pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n)));
        let mut r = vec![-1.0f32; RAYS];
        for p in pts {
            let k = ray(c, *p);
            r[k] = r[k].max(d2(c, *p).sqrt());
        }
        // rays no point fell in: from the nearest filled ones on both sides
        if r.iter().all(|v| *v < 0.0) {
            return None;
        }
        let filled = r.clone();
        for k in 0..RAYS {
            if filled[k] >= 0.0 {
                continue;
            }
            let (mut a, mut da) = (0, 1);
            while filled[(k + RAYS - da) % RAYS] < 0.0 {
                da += 1;
            }
            a = (a + k + RAYS - da) % RAYS;
            let mut db = 1;
            while filled[(k + db) % RAYS] < 0.0 {
                db += 1;
            }
            let b = (k + db) % RAYS;
            r[k] = filled[a] + (filled[b] - filled[a]) * da as f32 / (da + db) as f32;
        }
        Some(Radial { c, r })
    }

    /// outline distance in the direction of `p`, between rays
    pub(crate) fn at(&self, p: (f32, f32)) -> f32 {
        let t = (p.1 - self.c.1).atan2(p.0 - self.c.0);
        let f = (t / std::f32::consts::TAU).rem_euclid(1.0) * RAYS as f32;
        let k = f.floor() as usize % RAYS;
        let u = f - f.floor();
        self.r[k] * (1.0 - u) + self.r[(k + 1) % RAYS] * u
    }
}

fn ray(c: (f32, f32), p: (f32, f32)) -> usize {
    let t = (p.1 - c.1).atan2(p.0 - c.0);
    ((t / std::f32::consts::TAU).rem_euclid(1.0) * RAYS as f32).floor() as usize % RAYS
}

/// A body part the worn items reshape: points on it go from its covered outline (`from`) to its freed one (`to`).
struct Reshape {
    path: String,
    /// the part's clip layer in the bare tree (what cuts the part out), when it has one
    outline: Option<String>,
    from: Radial,
    to: Radial,
}

impl Reshape {
    fn map(&self, p: (f32, f32)) -> (f32, f32) {
        let (dx, dy) = (p.0 - self.from.c.0, p.1 - self.from.c.1);
        let rf = self.from.at(p).max(1e-3);
        let q = (self.to.c.0 + dx, self.to.c.1 + dy);
        let edge = self.to.at(q) / rf;
        // like skin on a sphere: around the centre one even scale (the shape keeps its look around the nipple),
        // blending into the exact outline-to-outline stretch at the outline
        let even = self.to.r.iter().sum::<f32>() / self.from.r.iter().sum::<f32>().max(1e-3);
        let t = ((dx * dx + dy * dy).sqrt() / rf).min(1.0);
        let k = even + (edge - even) * t * t;
        (self.to.c.0 + dx * k, self.to.c.1 + dy * k)
    }
}

/// `art` with every path point moved by `f` in world space (`m`: art root -> world); straight lines are cut into
/// short pieces first so they can bend.
pub(crate) fn project_art(art: &uki_format::Art, m: &Affine, f: &dyn Fn((f32, f32)) -> (f32, f32)) -> uki_format::Art {
    use uki_format::{Group, Node, Path, Verb};
    let mut out = uki_format::Art { paths: Vec::new(), root: Group::default(), images: art.images.clone() };
    fn path(p: &Path, m: &Affine, f: &dyn Fn((f32, f32)) -> (f32, f32)) -> Path {
        let inv = m.inverse();
        let mv = |x: f32, y: f32| {
            let w = f(m.apply(x, y));
            inv.apply(w.0, w.1)
        };
        let mut o = Path::default();
        let (mut k, mut last) = (0usize, (0.0f32, 0.0f32));
        for v in &p.verbs {
            match v {
                Verb::Move => {
                    let (x, y) = (p.points[k], p.points[k + 1]);
                    k += 2;
                    let q = mv(x, y);
                    o.verbs.push(Verb::Move);
                    o.points.extend([q.0, q.1]);
                    last = (x, y);
                }
                Verb::Line => {
                    let (x, y) = (p.points[k], p.points[k + 1]);
                    k += 2;
                    let (a, b) = (m.apply(last.0, last.1), m.apply(x, y));
                    let n = ((d2(a, b).sqrt() / 1.5).ceil() as usize).clamp(1, 400);
                    for s in 1..=n {
                        let t = s as f32 / n as f32;
                        let q = mv(last.0 + (x - last.0) * t, last.1 + (y - last.1) * t);
                        o.verbs.push(Verb::Line);
                        o.points.extend([q.0, q.1]);
                    }
                    last = (x, y);
                }
                Verb::Quad => {
                    let (cx, cy, x, y) = (p.points[k], p.points[k + 1], p.points[k + 2], p.points[k + 3]);
                    k += 4;
                    // in halves, so the bend follows
                    let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                    let (p0, p1, p2) = (last, (cx, cy), (x, y));
                    let (a, b) = (mid(p0, p1), mid(p1, p2));
                    let c = mid(a, b);
                    for (cc, e) in [(a, c), (b, p2)] {
                        let (q1, q2) = (mv(cc.0, cc.1), mv(e.0, e.1));
                        o.verbs.push(Verb::Quad);
                        o.points.extend([q1.0, q1.1, q2.0, q2.1]);
                    }
                    last = (x, y);
                }
                Verb::Close => o.verbs.push(Verb::Close),
            }
        }
        o
    }
    fn group(art: &uki_format::Art, g: &Group, m: &Affine, f: &dyn Fn((f32, f32)) -> (f32, f32), paths: &mut Vec<Path>) -> Group {
        let gm = g.transform.then(m);
        let add = |i: u32, paths: &mut Vec<Path>| -> u32 {
            paths.push(art.paths.get(i as usize).map(|p| path(p, &gm, f)).unwrap_or_default());
            paths.len() as u32 - 1
        };
        let clip = g.clip.iter().map(|i| add(*i, paths)).collect();
        let children = g
            .children
            .iter()
            .map(|c| match c {
                Node::Shape { path: i, paint, stroke } => Node::Shape { path: add(*i, paths), paint: paint.clone(), stroke: stroke.clone() },
                Node::Group(cg) => Node::Group(group(art, cg, &gm, f, paths)),
            })
            .collect();
        Group { clip, children, ..g.clone() }
    }
    out.root = group(art, &art.root, m, f, &mut out.paths);
    out
}

/// The node at `path` with the clip layers that cut it, up to three levels up: each level a copy of the parent with only
/// its clip layers over the node (Flash: a child with `clip_depth` clips its siblings up to that depth) and the node.
/// Returns the copy and the world transform of its top (to draw it elsewhere as the worn character shows it).
fn with_clips(root: &RigNode, path: &str) -> Option<(RigNode, Affine)> {
    let segs: Vec<&str> = path.split('/').collect();
    let mut node = root.find(path)?.clone();
    let mut at = segs.len();
    for _ in 0..3 {
        if at < 2 {
            break;
        }
        let pp = segs[..at - 1].join("/");
        let Some(parent) = root.find(&pp) else { break };
        let d = node.depth;
        let mut kids: Vec<RigNode> = parent.children.iter().filter(|c| c.props.clip_depth > 0 && c.depth < d && d <= c.props.clip_depth).cloned().collect();
        kids.push(node);
        let mut up = RigNode { children: kids, ..parent.clone() };
        up.props.visible = true;
        node = up;
        at -= 1;
    }
    let top = segs[..at].join("/");
    Some((node, node_world(root, &top)?))
}

/// A piece's tint colour (0..1), if it has one.
fn tint_rgb(n: Option<&RigNode>) -> Option<[f32; 3]> {
    n.and_then(|n| n.props.tint).map(|t| [0, 1, 2].map(|i| (t.add[i] / 255.0).clamp(0.0, 1.0)))
}
