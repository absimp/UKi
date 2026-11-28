//! Builds a character's part tree from the pack: tabs, colours, sliders, accessory copies, then every rule in order.
use super::*;

impl Engine {
    /// The rig tree with the character's options applied.
    pub fn build(&self, ch: &Character) -> RigNode {
        let mut tree = self.pack.base.clone();
        // sliders rules set (stage sliders: the arm frame from upper arm and forearm); everything after reads them as the
        // character's own
        let computed: Vec<(&uki_format::Slider, i32)> = self
            .general_rules(&mut tree, ch, "sliders")
            .into_iter()
            .filter_map(|(n, v)| self.slider_named(&*n).map(|s| (s, v as i32)))
            .collect();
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
                        uki_format::apply_op_in(&mut tree, op, &self.pack.sprites);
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
                    uki_format::apply_op_in(&mut tree, op, &self.pack.sprites);
                }
                continue;
            }
            // a variant for the option another (worn) tab currently shows replaces the tab's own edits;
            // a part of another item (trouser leg) shows only while that item is worn. A tab that is not
            // worn takes its own edits: its take-off edits were recorded on top of those, and KKL draws
            // an unworn tab the same whatever option it holds (hidden lashes 34 on eye 13 opened the eye)
            let shows = |name: &str, opt: u32| {
                ch.options.get(name) == Some(&opt)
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
                    uki_format::apply_op_in(&mut tree, op, &self.pack.sprites);
                }
            }
            if !worn {
                for op in tab.hide.get(opt as usize).into_iter().flatten() {
                    uki_format::apply_op_in(&mut tree, op, &self.pack.sprites);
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
                        uki_format::apply_op_in(&mut tree, op, &self.pack.sprites);
                    }
                }
            }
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
        uki_format::apply_sliders(&mut tree, &self.pack.base, &active, &self.pack.sprites);
        // the hands: held item grips, their masks, the bare hand and forearm frames (Move_UdeSenClass; hand_rules.json)
        self.general_rules(&mut tree, ch, "hands");
        // pieces the game turns with a slider through its own code: back hair, wings, earrings (turn_rules.json)
        self.general_rules(&mut tree, ch, "turns");
        // the legs placed by AshiHeight and douHeight (Move_BodyYClass; leg_place.json)
        self.general_rules(&mut tree, ch, "leg_place");
        self.general_rules(&mut tree, ch, "chest");
        // the head group by sliders: turn, scale, height; wings and tail sides; emotion marks (head_rules.json)
        self.general_rules(&mut tree, ch, "head");
        // body widths and heights by sliders (Chara_SetSize, Move_BodyYClass; body_sizes.json)
        self.general_rules(&mut tree, ch, "body");
        // the legs among their spare slots by depth class (Move_AshiClass; leg_place.json)
        self.general_rules(&mut tree, ch, "leg_order");
        if let Some(h) = crate::env("UKI_HIDE") {
            for p in h.split(',') {
                if let Some(n) = tree.find_mut(p) {
                    n.props.visible = false;
                }
            }
        }
        // the thighs' masks change shape with the leg's depth class (hidden pieces: never recorded; leg_place.json)
        self.general_rules(&mut tree, ch, "thighs");
        // a pose brings its own symbol of each limb piece: the frame the item chose, from that symbol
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
        // the trousers' hip halves follow the legs' classes (Huku_ZubonAshi; trouser_frames.json)
        self.general_rules(&mut tree, ch, "trousers");
        // the held vibrator's frames and place for the picture's step (vibrator_frames.json)
        self.general_rules(&mut tree, ch, "vibrator");
        // checkbox tabs (face marks, emotion marks, eye options) as bit masks (check_rules.json)
        self.general_rules(&mut tree, ch, "checks");
        // slider frames (meter rules), before the option sets: KKL moves the holder to its slider frame right after
        // placing pieces inside it (SetClass Horn: x by hairstyle, then HornY's frame)
        self.general_rules(&mut tree, ch, "meter");
        self.order_rules(&mut tree, ch);
        // skirt halves' frames from hit tests with the thighs, after the rules that place the skirt (KKL Huku_YsyatuIn
        // widens it before Huku_Skirt's hit test; skirt_frames.json)
        self.general_rules(&mut tree, ch, "skirts");
        // pieces placed by a slider between their timeline place and a table target (slider_places.json)
        self.general_rules(&mut tree, ch, "places");
        // values KKL computes from several sliders: whole-body scale, shoulder masks, pupils (slider_scales.json)
        self.general_rules(&mut tree, ch, "scales");
        // positions the raised legs decide (leg_sets.json)
        self.general_rules(&mut tree, ch, "legs");
        // resting frames by what is worn, then masks picked from whichever pieces exist (state_frames.json, mask_picks.json)
        self.general_rules(&mut tree, ch, "settle");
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
        self.general_rules(&mut tree, ch, "late");
        // the arm sprites' layers (Move_UdeClass; arm_rules.json)
        self.general_rules(&mut tree, ch, "arms");
        // colors: re-tint the nodes bound to each customized slot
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
            // an active variant with its own bindings replaces the option's
            let variant_bindings = tab
                .variants
                .iter()
                .filter(|v| {
                    ch.options.get(&v.when_tab) == Some(&v.when_option)
                        && self.tab_named(&*v.when_tab).is_some_and(|t| is_worn(t, v.when_option))
                })
                .find_map(|v| v.bindings.iter().find(|(o, _)| *o as usize == opt).map(|(_, b)| b));
            let Some(own) = variant_bindings.or_else(|| tab.bindings.get(opt)) else { continue };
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
                        let Some(rgb) = shown.get(&(src.to_string(), slot)) else { continue };
                        if tree.find(&b.path).is_none_or(|n| n.props.tint.is_some()) {
                            continue;
                        }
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
                    see_through(&mut t, col.3);
                    n.props.tint = Some(t);
                }
            }
        }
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
            order.push((on_copy.unwrap_or(false) as u8, i, slot));
        }
        order.sort_by_key(|o| (o.0, o.1));
        for (_, i, slot) in order {
            let c = &ch.copies[i];
            self.mount_copy(&mut tree, slot, c, ch);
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
        // rules on the copies themselves (stage "copies": every copy is in the tree now)
        self.general_rules(&mut tree, ch, "copies");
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
        tree
    }
}
