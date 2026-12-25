//! Accessory copies (ribbons, hairpieces, belts, marks): mounting a copy on its attach point.
use super::*;

impl Engine {
    /// Put one accessory copy into the tree: the option's subtree per side, the attach point's edits,
    /// the copy's sliders and colors, then under the mount's parent right above its `below` sibling
    /// (after copies already there).
    /// A copy's own values for its rule formulas (`CopyRules`): side, attach, depth, turn, option (an item made from
    /// another reads as that one: `rule_alias`), each family slider as a share of its range, `set_<setting>`.
    pub(crate) fn copy_vars(&self, fam: &uki_format::Accessory, c: &AccessoryCopy, s: u8, attach: i32, depth: i32) -> HashMap<String, f64> {
        let mut v: HashMap<String, f64> = HashMap::new();
        v.insert("side".into(), s as f64);
        v.insert("attach".into(), attach as f64);
        v.insert("depth".into(), depth as f64);
        v.insert("turn".into(), c.turn as u8 as f64);
        v.insert("option".into(), self.rule_alias(&fam.name, c.option) as f64);
        for sl in &fam.sliders {
            let x = c.sliders.get(&sl.name).copied().unwrap_or(sl.default);
            v.insert(sl.name.clone(), x as f64 / sl.range.max(1) as f64);
        }
        for (k, x) in &c.settings {
            v.insert(format!("set_{k}"), *x as f64);
        }
        v
    }

    /// One copy rule formula (None: it does not parse or reads something missing).
    pub(crate) fn copy_eval(&self, text: &str, vars: &HashMap<String, f64>, ch: &Character, tree: &RigNode) -> Option<f64> {
        let vars: HashMap<&str, f64> = vars.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        let scope = crate::formula::RuleScope { engine: self, ch, tree, vars: &vars, rule: None, table2: None };
        uki_format::expr::Expr::parse(text).ok()?.eval(&scope)
    }

    /// The rotation (degrees) the family's first box gives a copy.
    fn copy_box_rot(&self, fam: &uki_format::Accessory, vars: &HashMap<String, f64>, ch: &Character, tree: &RigNode) -> Option<f32> {
        let b = fam.rules.boxes.first()?;
        self.copy_eval(&b.rot, vars, ch, tree).map(|v| v as f32)
    }

    /// the family's holder for `path` (`CopyHolder`), made empty under its parent at its place, with its matrix and
    /// shown state from its formulas
    fn make_holder(&self, tree: &mut RigNode, fam: &uki_format::Accessory, path: &str, ch: &Character) {
        let Some(h) = fam.holders.iter().find(|h| h.path == path) else { return };
        let Some((ppath, id)) = path.rsplit_once('/') else { return };
        let (m, visible) = {
            let vars = HashMap::new();
            let scope = crate::formula::RuleScope { engine: self, ch, tree: &*tree, vars: &vars, rule: None, table2: Some(&h.table2) };
            let ev = |e: &str| uki_format::expr::Expr::parse(e).ok().and_then(|x| x.eval(&scope));
            let mut m = Affine::IDENTITY;
            for b in &h.boxes {
                let v: Vec<f64> = b.iter().map(|e| ev(e)).collect::<Option<_>>().unwrap_or_else(|| vec![1.0, 1.0, 0.0, 0.0, 0.0]);
                let r = v[2].to_radians();
                // Flash's createBox: b takes the y scale and c the x scale (not scale-then-rotate); `props`: scale then rotate
                let (sb, sc) = if h.props { (v[0], v[1]) } else { (v[1], v[0]) };
                let bx = Affine([(v[0] * r.cos()) as f32, (sb * r.sin()) as f32, (-sc * r.sin()) as f32, (v[1] * r.cos()) as f32, v[3] as f32, v[4] as f32]);
                m = m.then(&bx);
            }
            (m, h.visible.as_deref().map_or(true, |e| ev(e).is_some_and(|v| v != 0.0)))
        };
        let Some(parent) = tree.find_mut(ppath) else { return };
        let props = uki_format::Props { transform: m, visible, ..Default::default() };
        let node = RigNode { id: id.to_string(), kind: uki_format::NodeKind::Group, depth: 0, props, children: Vec::new(), sprite: None };
        let at = if let Some(i) = h.above.as_deref().and_then(|a| parent.children.iter().position(|x| x.id == a)) {
            i + 1
        } else if let Some(i) = h.below.as_deref().and_then(|b| parent.children.iter().position(|x| x.id == b)) {
            i
        } else {
            0
        };
        parent.children.insert(at, node);
    }

    /// A copy on an offered place (`links`): one side, its drawing's own origin on the place while its sliders are at
    /// their defaults (families move and turn their copies' drawings inside the copy).
    pub(crate) fn seat_copy(&self, tree: &mut RigNode, n: usize, c: &AccessoryCopy, ch: &Character, mut seat: crate::links::CopySeat) {
        let Some(fam) = self.accessory_named(&c.family) else { return };
        let holder = fam.rules.boxes.first().map(|b| &b.path).or(fam.copy_matrix.as_ref().map(|m| &m.path)).or(fam.copy_place.as_ref().map(|p| &p.path));
        if let Some(h) = holder.filter(|h| !h.is_empty()) {
            let plain = AccessoryCopy { sliders: HashMap::new(), ..c.clone() };
            self.mount_copy(tree, n, &plain, ch, Some(&crate::links::CopySeat { transform: Affine::IDENTITY, ..seat.clone() }));
            if let Some(p) = tree.find_mut(&seat.parent) {
                let id = format!("{}{n}_", fam.copy_id);
                if let Some(i) = p.children.iter().position(|x| x.id.strip_prefix(&id).is_some_and(|s| s == "0" || s == "1")) {
                    let x = p.children.remove(i);
                    let at = world_of(&x, h).0;
                    seat.transform = Affine::translate(-at[4], -at[5]).then(&seat.transform);
                }
            }
        }
        self.mount_copy(tree, n, c, ch, Some(&seat));
    }

    /// `seat`: an offered place the copy sits on instead of the family's attach points.
    pub(crate) fn mount_copy(&self, tree: &mut RigNode, n: usize, c: &AccessoryCopy, ch: &Character, seat: Option<&crate::links::CopySeat>) {
        let Some(fam) = self.accessory_named(&*c.family) else { return };
        let Some(opt) = fam.options.get(c.option as usize) else { return };
        let attach = c.attach.filter(|_| seat.is_none()).unwrap_or(fam.default_attach);
        let depth = c.depth.filter(|_| seat.is_none()).unwrap_or(fam.default_depth);
        // (a family made only for offered places has no attach points of its own)
        let none = uki_format::AttachPoint { value: attach, mounts: Vec::new(), sides: Vec::new() };
        let found = fam.attach.iter().find(|a| a.value == attach).or_else(|| fam.attach.iter().find(|a| a.value == fam.default_attach));
        let Some(ap) = found.or(seat.map(|_| &none)) else { return };
        let sides: &[u8] = match c.sides {
            0 if seat.is_some() => &[1],
            1 => &[1],
            2 => &[0],
            _ => &[0, 1],
        };
        let is_copy = |id: &str| id.strip_prefix(fam.copy_id.as_str()).is_some_and(|r| r.split_once('_').is_some_and(|(n, s)| n.parse::<u32>().is_ok() && (s == "0" || s == "1")));
        for &s in sides {
            let mount = ap.mounts.iter().find(|m| m.side == s && m.depth == depth).or_else(|| ap.mounts.iter().find(|m| m.side == s));
            let seated = seat.map(|p| uki_format::Mount { depth, side: s, parent: p.parent.clone(), below: (!p.under).then(|| "@top".to_string()), transform: p.transform, follow: None, edits: mount.map_or_else(Vec::new, |m| m.edits.clone()), turn: None });
            let Some(mount) = seated.as_ref().or(mount) else { continue };
            // a parent that is another copy (recorded where that copy sat by default) is wherever that copy is now
            let mount = &{
                let mut m = mount.clone();
                if tree.find(&m.parent).is_none() {
                    self.make_holder(tree, fam, &m.parent, ch);
                }
                if tree.find(&m.parent).is_none() {
                    // only a parent inside another copy may have moved anywhere; a body part is looked for under
                    // its nearest ancestor that exists (a pose without leg 1's lower leg has no place for leg 1's
                    // ribbon, and KKL draws none, rather than the first "leg" found: leg 0's)
                    let copy_like = |seg: &str| seg.rsplit_once('_').is_some_and(|(a, s)| (s == "0" || s == "1") && a.ends_with(|c: char| c.is_ascii_digit()));
                    let id = m.parent.rsplit('/').next().unwrap_or("");
                    let found = if m.parent.split('/').any(copy_like) {
                        path_of_id(tree, id, "")
                    } else {
                        let mut anc = m.parent.as_str();
                        loop {
                            match anc.rsplit_once('/') {
                                Some((a, _)) => anc = a,
                                None => break None,
                            }
                            if let Some(n) = tree.find(anc) {
                                // our tree keeps one node for Flash's nested holder (leg/actual/leg = leg)
                                break if anc.rsplit('/').next() == Some(id) { Some(anc.to_string()) } else { path_of_id(n, id, anc) };
                            }
                        }
                    };
                    match found {
                        Some(p) => m.parent = p,
                        None => continue,
                    }
                }
                m
            };
            let mut node = opt[s as usize].clone();
            if let Some(side) = ap.sides.get(s as usize) {
                for op in side.edits.iter().chain(&mount.edits) {
                    uki_format::apply_op_in(&mut node, op, &self.pack.sprites);
                }
                let active: Vec<(&uki_format::Slider, i32)> = side.sliders.iter().filter_map(|sl| {
                    let v = *c.sliders.get(&sl.name)?;
                    (v != sl.default).then_some((sl, v))
                }).collect();
                if !active.is_empty() {
                    let base = node.clone();
                    uki_format::apply_sliders(&mut node, &base, &active, &self.pack.sprites, &self.pack.piece_roles.dress);
                }
            }
            if let Some(r) = fam.copy_matrix.as_ref().filter(|r| !r.skip_attach.contains(&attach)) {
                let m = |n: &str| -> f32 {
                    let sl = fam.sliders.iter().find(|x| x.name == n);
                    c.sliders.get(n).copied().or(sl.map(|x| x.default)).unwrap_or(0) as f32 / sl.map_or(1000, |x| x.range.max(1)) as f32
                };
                let lerp = |a: [f32; 2], t: f32| a[0] + (a[1] - a[0]) * t;
                let si = (s as usize).min(1);
                let variant = r.variants.iter().find(|v| v.attach.is_empty() || v.attach.contains(&attach));
                let (t, rr, sx, sy) = match variant {
                    Some(v) => (
                        lerp(v.skew_range[si], m(&r.skew)),
                        lerp(v.rotation_range[si], m(&r.rotation)) + v.rotation_add,
                        v.sx_sign[si] * lerp(v.scale_range, m(&r.scale_x)),
                        lerp(v.scale_range, m(&r.scale_y)),
                    ),
                    None => {
                        let mut sx = lerp(r.scale_range, m(&r.scale_x));
                        if s == 1 && !r.mirror_attach.contains(&attach) {
                            sx = -sx;
                        }
                        if c.settings.get(&self.pack.piece_roles.mirror_setting).copied().unwrap_or(0) == 1 {
                            sx = -sx;
                        }
                        // on a mirror attach point side 1 hangs on its own (mirrored) holder and takes side 0's skew and rotation
                        let ri = if r.mirror_attach.contains(&attach) { 0 } else { si };
                        (lerp(r.skew_range[ri], m(&r.skew)), lerp(r.rotation_range[ri], m(&r.rotation)), sx, lerp(r.scale_range, m(&r.scale_y)))
                    }
                };
                if let Some(x) = node.find_mut(&r.path) {
                    let old = x.props.transform.0;
                    // matrix.b = tan(t), so the rotation setter starts from skewY = t: the y axis stays t behind
                    let [a, b, c, d] = flash_matrix(sx, sy, degrees(rr), -(t as f64).to_degrees());
                    x.props.transform = Affine([a, b, c, d, old[4], old[5]]);
                }
                for p in &r.counter {
                    if let Some(x) = node.find_mut(p) {
                        let t = x.props.transform.0;
                        let sx = (t[0] * t[0] + t[1] * t[1]).sqrt() * if t[0] * t[3] - t[1] * t[2] < 0.0 { -1.0 } else { 1.0 };
                        let sy = (t[2] * t[2] + t[3] * t[3]).sqrt();
                        let [ma, mb, mc, md] = flash_matrix(sx, sy, degrees(rr * r.counter_sign[si]), 0.0);
                        x.props.transform = Affine([ma, mb, mc, md, t[4], t[5]]);
                    }
                }
            }
            // a piece placed straight from its sliders (KKL: plain sums of slider ranges, each stored in twips)
            if let Some(r) = &fam.copy_place {
                let m = |n: &str| -> f32 {
                    let sl = fam.sliders.iter().find(|x| x.name == n);
                    c.sliders.get(n).copied().or(sl.map(|x| x.default)).unwrap_or(0) as f32 / sl.map_or(1000, |x| x.range.max(1)) as f32
                };
                let lerp = |a: [f32; 2], t: f32| a[0] + (a[1] - a[0]) * t;
                let twips = |v: f32| (v * 20.0).trunc() / 20.0;
                let si = (s as usize).min(1);
                let v = r.variants.iter().find(|v| v.attach.contains(&attach));
                let xr = v.and_then(|v| v.x_range).unwrap_or(r.x_range);
                let yr = v.and_then(|v| v.y_range).unwrap_or(r.y_range);
                if let Some(x) = node.find_mut(&r.path) {
                    x.props.transform.0[4] = twips(twips(lerp(xr[si], m(&r.x))) + lerp(r.fine_x_range[si], m(&r.fine_x)));
                    x.props.transform.0[5] = twips(twips(lerp(yr, m(&r.y))) + lerp(r.fine_y_range, m(&r.fine_y)));
                }
            }
            if let Some(pr) = &fam.piece_rotation {
                let sl = fam.sliders.iter().find(|x| x.name == pr.slider);
                let v = c.sliders.get(&pr.slider).copied().or(sl.map(|x| x.default)).unwrap_or(0) as f32 / sl.map_or(1000, |x| x.range.max(1)) as f32;
                let r = (pr.from + (pr.to - pr.from) * v) as f64;
                for p in &pr.paths {
                    if let Some(x) = node.find_mut(p) {
                        let t = x.props.transform.0;
                        let sx = (t[0] * t[0] + t[1] * t[1]).sqrt() * if t[0] * t[3] - t[1] * t[2] < 0.0 { -1.0 } else { 1.0 };
                        let sy = (t[2] * t[2] + t[3] * t[3]).sqrt();
                        // Flash's rotation setter, with its own sine and cosine
                        let [ma, mb, mc, md] = flash_matrix(sx, sy, r, 0.0);
                        x.props.transform = Affine([ma, mb, mc, md, t[4], t[5]]);
                    }
                }
            }
            // pieces whose matrix comes from the family's formulas (Flash's property setters)
            let vars = self.copy_vars(fam, c, s, attach, depth);
            for b in &fam.rules.boxes {
                let ev = |e: &str| self.copy_eval(e, &vars, ch, &*tree).map(|v| v as f32);
                let (Some(sx), Some(sy), Some(r), Some(t)) = (ev(&b.sx), ev(&b.sy), ev(&b.rot), ev(&b.skew)) else { continue };
                let (x, y) = (b.x.as_deref().and_then(ev), b.y.as_deref().and_then(ev));
                if let Some(p) = node.find_mut(&b.path) {
                    let old = p.props.transform.0;
                    // matrix.b = tan(t), so the rotation setter starts from skewY = t: the y axis stays t behind
                    let [ma, mb, mc, md] = flash_matrix(sx, sy, degrees(r), -(t as f64).to_degrees());
                    p.props.transform = Affine([ma, mb, mc, md, x.unwrap_or(old[4]), y.unwrap_or(old[5])]);
                }
            }
            // pieces whose x size follows a formula (direction and rotation kept)
            for w in &fam.rules.widths {
                let Some(v) = self.copy_eval(&w.expr, &vars, ch, &*tree).map(|v| v as f32) else { continue };
                for path in &w.paths {
                    if let Some(x) = node.find_mut(path) {
                        let t = &mut x.props.transform.0;
                        let old = (t[0] * t[0] + t[1] * t[1]).sqrt().max(1e-6);
                        t[0] *= v / old;
                        t[1] *= v / old;
                    }
                }
            }
            // a copy setting at a value: masks off, pieces hidden
            for sw in fam.rules.switches.iter().filter(|sw| c.settings.get(&sw.setting).copied().unwrap_or(0) == sw.value) {
                for p in &sw.unmask {
                    if let Some(x) = node.find_mut(p) {
                        x.props.mask = None;
                    }
                }
                for p in &sw.hide {
                    if let Some(x) = node.find_mut(p) {
                        x.props.visible = false;
                    }
                }
            }
            // frames picked by copy settings (line style, belt extra)
            for r in fam.frame_rules.iter().filter(|r| r.options.is_empty() || r.options.contains(&self.rule_alias(&fam.name, c.option))) {
                if !(r.depths.is_empty() || r.depths.contains(&depth)) || !r.when.iter().all(|w| self.cond_holds(w, ch)) {
                    continue;
                }
                let v = match &r.tab {
                    Some(t) => {
                        let o = self.rule_option(ch, t).unwrap_or(0) as usize;
                        let Some(&v) = r.table.get(o) else { continue };
                        v.max(0) as usize
                    }
                    None => c.settings.get(&r.setting).copied().unwrap_or(r.default).max(0) as usize,
                };
                for p in &r.paths {
                    let Some(x) = node.find_mut(p) else { continue };
                    if r.hide_only {
                        x.props.visible = v != 0;
                        continue;
                    }
                    let count = x.sprite.and_then(|s| self.pack.sprites.get(s as usize)).map_or(0, |d| d.frames.len());
                    if crate::env("UKI_DEBUG").is_some() { eprintln!("frame rule {} {p}: sprite {:?} frames {count}", r.setting, x.sprite); }
                    if count == 0 {
                        continue;
                    }
                    if r.zero_hides && v == 0 {
                        x.props.visible = false;
                        continue;
                    }
                    let row = if !r.ribbon_rows { 0 } else if count == 6 { 2 } else if attach == 1 { 1 } else { 0 };
                    let f = r.rows.get(row).and_then(|w| w.get(v)).copied().unwrap_or(v as u16 + 1).clamp(1, count as u16);
                    if crate::env("UKI_DEBUG").is_some() { eprintln!("  -> value {v} row {row} frame {f}"); }
                    uki_format::goto(x, f, &self.pack.sprites);
                }
            }
            // colors (the copy's own, else the option's default for options built from the art)
            let defaults = fam.default_colors.get(c.option as usize).cloned().unwrap_or_default();
            let slot = |l: &uki_format::Colors, i: usize| l.get(i).copied().flatten();
            let colors: uki_format::Colors = if fam.uncolored.contains(&c.option) { Vec::new() } else { (0..c.colors.len().max(defaults.len())).map(|i| slot(&c.colors, i).or(slot(&defaults, i))).collect() };
            if let Some(bindings) = fam.bindings.get(c.option as usize) {
                let mut own_alpha: HashMap<&str, f32> = HashMap::new(); // (a piece bound twice fades once)
                for b in bindings {
                    let Some(Some(col)) = colors.get(b.slot as usize) else { continue };
                    if let Some(x) = node.find_mut(&b.path) {
                        let mut t = x.props.tint.unwrap_or(Tint::IDENTITY);
                        let rgb = match b.shade.and_then(|i| self.pack.shades.get(i as usize)) {
                            Some(shade) => shade.apply(*col),
                            None => [col.0, col.1, col.2],
                        };
                        for i in 0..3 {
                            t.mult[i] = 0.0;
                            t.add[i] = rgb[i] as f32;
                        }
                        t.mult[3] = *own_alpha.entry(b.path.as_str()).or_insert(t.mult[3]);
                        crate::see_through(&mut t, col.3);
                        x.props.tint = Some(t);
                    }
                }
            }
            // Chara_ColorClass colours pieces by name (color<slot>_<n>): pieces the probes never saw recoloured (hidden
            // when probed) still take their slot
            fn by_name(roles: &uki_format::PieceRoles, x: &mut RigNode, colors: &[Option<uki_format::Rgba>], bound: &std::collections::HashSet<String>, unreached: &std::collections::HashSet<String>, path: &str) {
                for c in &mut x.children {
                    let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
                    let own = !unreached.contains(&p);
                    if !bound.contains(&p) && own {
                        if let Some((sl, _)) = roles.slot_of(&c.id).filter(|s| !s.1).and_then(|(r, _)| r.split_once('_')) {
                            if let Some(Some(col)) = sl.parse::<usize>().ok().and_then(|i| colors.get(i)) {
                                let mut t = c.props.tint.unwrap_or(Tint::IDENTITY);
                                for (i, v) in [col.0, col.1, col.2].into_iter().enumerate() {
                                    t.mult[i] = 0.0;
                                    t.add[i] = v as f32;
                                }
                                crate::see_through(&mut t, col.3);
                                c.props.tint = Some(t);
                            }
                        }
                    }
                    by_name(roles, c, colors, bound, unreached, &p);
                }
            }
            // the copy's line colour on the family's line pieces (KKL colours them even on uncoloured options)
            if let Some(col) = c.line_color {
                for p in &fam.line_pieces {
                    if let Some(x) = node.find_mut(p) {
                        let mut t = x.props.tint.unwrap_or(Tint::IDENTITY);
                        for (i, v) in [col.0, col.1, col.2].into_iter().enumerate() {
                            t.mult[i] = 0.0;
                            t.add[i] = v as f32;
                        }
                        crate::see_through(&mut t, col.3);
                        x.props.tint = Some(t);
                    }
                }
            }
            let bound: std::collections::HashSet<String> = fam.bindings.get(c.option as usize).into_iter().flatten().map(|b| b.path.clone()).collect();
            let unreached = unreached_by_name(&node, &bound, "");
            by_name(&self.pack.piece_roles, &mut node, &colors, &bound, &unreached, "");
            // the alpha slider. Per piece (set, never multiplied: the slider's recording reaches only some of them; KKL sets
            // the colour and shadow pieces only when the option has colour data, the line pieces always), or on one clip
            // as a whole, slider / range in 1/256 steps (Flash stores it so)
            let uncolored = fam.uncolored.contains(&c.option);
            if let Some(ar) = &fam.rules.alpha {
                if let Some(v) = c.sliders.get(&ar.slider) {
                    let range = fam.sliders.iter().find(|x| x.name == ar.slider).map_or(100, |x| x.range.max(1)) as f32;
                    if ar.per_piece {
                        let al = *v as f32 / range;
                        fn set_pieces(roles: &uki_format::PieceRoles, x: &mut RigNode, al: f32, lines_only: bool, unreached: &std::collections::HashSet<String>, path: &str) {
                            for c in &mut x.children {
                                let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
                                if c.id.starts_with("mask") || unreached.contains(&p) {
                                    continue;
                                }
                                if roles.is_line(&c.id) || !lines_only && (roles.is_fill(&c.id) || roles.is_shade(&c.id)) {
                                    let mut t = c.props.tint.unwrap_or(Tint::IDENTITY);
                                    t.mult[3] = al;
                                    // a line piece nothing coloured is black, not its art's colour
                                    if roles.is_line(&c.id) && t.mult[0] != 0.0 {
                                        t.mult[..3].fill(0.0);
                                        t.add[..3].fill(0.0);
                                    }
                                    c.props.tint = Some(t);
                                } else {
                                    set_pieces(roles, c, al, lines_only, unreached, &p);
                                }
                            }
                        }
                        set_pieces(&self.pack.piece_roles, &mut node, al, uncolored, &unreached, "");
                    } else if !uncolored {
                        let al = (*v as f32 / range * 256.0).floor() / 256.0;
                        let inner = if ar.piece.is_empty() { Some(&mut node) } else { node.find_mut(&ar.piece) };
                        if let Some(x) = inner {
                            let mut t = x.props.tint.unwrap_or(Tint::IDENTITY);
                            t.mult[3] = al;
                            x.props.tint = Some(t);
                        }
                    }
                }
            }
            // two-tone pieces: compare the copy's effective colors (custom, else its own plain binding)
            if let Some(toggles) = fam.toggles.get(c.option as usize).filter(|t| !t.is_empty() && c.colors.iter().any(|x| x.is_some())) {
                let effective = |node: &RigNode, slot: u8| -> Option<[u8; 3]> {
                    if let Some(Some(col)) = c.colors.get(slot as usize) {
                        return Some([col.0, col.1, col.2]);
                    }
                    let b = fam.bindings.get(c.option as usize)?.iter().find(|b| b.slot == slot && b.shade.is_none())?;
                    let t = node.find(&b.path)?.props.tint?;
                    let f = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                    Some([f(t.add[0]), f(t.add[1]), f(t.add[2])])
                };
                let states: Vec<(String, bool)> = toggles.iter().filter_map(|t| Some((t.path.clone(), (effective(&node, t.a)? != effective(&node, t.b)?) == t.shown))).collect();
                for (path, visible) in states {
                    if let Some(x) = node.find_mut(&path) {
                        x.props.visible = visible;
                    }
                }
            }
            node.id = format!("{}{n}_{s}", fam.copy_id);
            node.props.transform = mount.transform;
            if let Some(f) = &mount.follow {
                if let Some(x) = tree.find(&mount.parent).and_then(|p| p.children.iter().find(|x| &x.id == f)) {
                    node.props.transform = mount.transform.then(&x.props.transform);
                }
            }
            // the copy follows its body part: a node's x, y, rotation, or a rotation from a slider's frame; own scale kept
            if let Some(tu) = &mount.turn {
                let t = node.props.transform.0;
                let sx = (t[0] * t[0] + t[1] * t[1]).sqrt() * if t[0] * t[3] - t[1] * t[2] < 0.0 { -1.0 } else { 1.0 };
                let sy = (t[2] * t[2] + t[3] * t[3]).sqrt();
                let mut place = None;
                if let Some(p) = &tu.node {
                    if let Some(x) = tree.find(&format!("{}/{p}", mount.parent)) {
                        let m = x.props.transform.0;
                        place = Some((m[1].atan2(m[0]), m[4], m[5]));
                    }
                }
                if let Some(sl) = &tu.slider {
                    let s = self.pack.sliders.iter().find(|x| &x.name == sl);
                    let v = self.slider_now(ch, sl).unwrap_or(0) as f32;
                    let frame = (tu.steps * v / s.map_or(100, |x| x.range.max(1)) as f32).round() + 1.0;
                    // with a node too: the node's x, y and the slider's rotation
                    let (x, y) = place.map_or((t[4], t[5]), |(_, x, y)| (x, y));
                    place = Some(((tu.offset + tu.per * frame).to_radians(), x, y));
                }
                if let Some((r, x, y)) = place {
                    node.props.transform = Affine([sx * r.cos(), sx * r.sin(), -sy * r.sin(), sy * r.cos(), x, y]);
                }
            }
            // on some attach points the copy turns with copy slot (attach - first) of another family: with that copy's turn
            // switch it takes its piece's x, y and its rotation for this side; without, its rotation at side 0, no turn
            if let Some(f) = fam.rules.follow.as_ref().filter(|f| seat.is_none() && (f.first..=f.last).contains(&attach)) {
                let slot = (attach - f.first) as usize;
                let other = ch.copies.iter().filter(|x| x.family == f.family).enumerate().find(|(i, x)| x.settings.get("slot").map_or(*i, |&v| v.max(0) as usize) == slot).map(|(_, x)| x);
                if let Some((ofam, oc)) = self.accessory_named(&*f.family).zip(other) {
                    let oattach = oc.attach.unwrap_or(ofam.default_attach);
                    let odepth = oc.depth.unwrap_or(ofam.default_depth);
                    let t = node.props.transform.0;
                    let sx = (t[0] * t[0] + t[1] * t[1]).sqrt() * if t[0] * t[3] - t[1] * t[2] < 0.0 { -1.0 } else { 1.0 };
                    let sy = (t[2] * t[2] + t[3] * t[3]).sqrt();
                    let placed = if oc.turn {
                        let at = tree.find(&format!("{}/{}", mount.parent, f.piece)).map(|h| (h.props.transform.0[4], h.props.transform.0[5])).unwrap_or((t[4], t[5]));
                        self.copy_box_rot(ofam, &self.copy_vars(ofam, oc, s, oattach, odepth), ch, &*tree).map(|r| (r, at.0, at.1))
                    } else {
                        let mut v = self.copy_vars(ofam, oc, 0, oattach, odepth);
                        v.insert("turn".into(), 0.0);
                        self.copy_box_rot(ofam, &v, ch, &*tree).map(|r| (r, t[4], t[5]))
                    };
                    if let Some((r, x, y)) = placed {
                        let r = r.to_radians();
                        node.props.transform = Affine([sx * r.cos(), sx * r.sin(), -sy * r.sin(), sy * r.cos(), x, y]);
                    }
                }
            }
            // clips that only mask a piece of the copy
            for (seam, clip) in &fam.rules.seam_masks {
                if let Some(x) = node.find_mut(clip) {
                    x.props.is_mask = true;
                    x.props.visible = false;
                }
                if let Some(x) = node.find_mut(seam) {
                    x.props.mask = Some(format!("@/{clip}"));
                }
            }
            // masks inside the copy ("@/<path in the copy>") -> the mounted copy's path
            fn fix_masks(x: &mut RigNode, root: &str) {
                if let Some(m) = x.props.mask.as_deref().and_then(|m| m.strip_prefix("@/")) {
                    x.props.mask = Some(if m.is_empty() { root.to_string() } else { format!("{root}/{m}") });
                }
                for c in &mut x.children {
                    fix_masks(c, root);
                }
            }
            let root = if mount.parent.is_empty() { node.id.clone() } else { format!("{}/{}", mount.parent, node.id) };
            fix_masks(&mut node, &root);
            let Some(parent) = tree.find_mut(&mount.parent) else { continue };
            // right above `below` (a sibling copy of the recording, e.g. the other side, counts as any copy)
            // a recorded neighbour that is the copy's other side: that side's own neighbour
            let mut below = mount.below.clone();
            if below.as_deref().is_some_and(&is_copy) {
                below = ap.mounts.iter().find(|m| m.side != s && m.depth == mount.depth).and_then(|m| m.below.clone()).filter(|b| !is_copy(b));
            }
            let mut at = match below.as_deref() {
                // the copy goes on top of its parent (KKL addChild with no place set)
                Some("@top") => parent.children.len(),
                Some(b) => parent.children.iter().position(|x| x.id == b).map_or(parent.children.len(), |i| i + 1),
                None => 0,
            };
            while parent.children.get(at).is_some_and(|x| is_copy(&x.id)) {
                at += 1;
            }
            parent.children.insert(at, node);
        }
    }
}
