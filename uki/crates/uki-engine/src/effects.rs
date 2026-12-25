//! Effects (`Stack::effects`): tears, sparkles, sweat drops... shown any number at once, each at a place on the body and
//! at the frame the caller picks. The game's own are clips of the rig: the first use without a place switches the clip
//! itself on, as the game does; further uses and uses at a place draw copies of it. Drawn ones (add-ons) are groups made
//! from their frame's pieces.
use super::*;

fn det(m: &Affine) -> f32 {
    m.0[0] * m.0[3] - m.0[1] * m.0[2]
}

impl Engine {
    pub fn effect(&self, id: &str) -> Option<&uki_format::EffectDef> {
        self.pack.stack.effects.iter().find(|e| e.id == id)
    }

    pub(crate) fn effects(&self, ch: &Character, tree: &mut RigNode) {
        let mut used = std::collections::HashSet::new();
        for (k, u) in ch.effects.iter().enumerate() {
            let Some(def) = self.effect(&u.effect) else { continue };
            let last = def.frames.max(1);
            let own = if def.frame == 0 { last } else { def.frame };
            let frame = u.frame.unwrap_or(own).clamp(1, last);
            let place = u.place.as_deref().or((!def.place.is_empty()).then_some(def.place.as_str())).and_then(|n| self.pack.stack.effect_places.iter().find(|p| p.name == n));
            let Some(place) = place.or(if def.nodes.is_empty() { self.pack.stack.effect_places.first() } else { None }) else {
                self.effect_in_rig(u, def, frame, k, tree, &mut used);
                continue;
            };
            // the drawing around its own middle, unturned, as it is on the right side
            let Some(art) = self.effect_art(u, def, frame, own, tree) else { continue };
            let sides: &[u8] = match u.sides { Some(0) => &[0, 1], Some(2) => &[1], _ => &[0] };
            for &s in sides {
                let (path, sign) = match (&place.other, s) { (Some(o), 1) => (o, -1.0), (_, 1) => (&place.parent, -1.0), _ => (&place.parent, 1.0) };
                if tree.find(path).is_none() {
                    continue;
                }
                // the part's own axes, turned with it from where the default character has it
                let rest = self.rest_world(path);
                // (a part without size on the default character has no place to give)
                if det(&rest).abs() < 1e-6 {
                    continue;
                }
                let (sn, cs) = u.angle.to_radians().sin_cos();
                let sc = u.scale;
                let put = Affine([cs * sc, sn * sc, -sn * sc, cs * sc, u.x, u.y]).then(&Affine::scale(sign, 1.0)).then(&Affine::translate(place.x * sign, place.y));
                let mut node = art.clone();
                node.id = format!("effect{k}_{s}");
                node.props.transform = put.then(&rest.inverse());
                fade(&mut node, u.opacity);
                let Some(parent) = tree.find_mut(path) else { continue };
                node.depth = if u.behind { parent.children.first().map_or(0, |c| c.depth) } else { parent.children.last().map_or(0, |c| c.depth) };
                let at = if u.behind { parent.children.iter().take_while(|c| c.id.starts_with("effect")).count() } else { parent.children.len() };
                parent.children.insert(at, node);
            }
        }
    }

    /// One of the game's own effects where the game draws it.
    fn effect_in_rig(&self, u: &EffectUse, def: &uki_format::EffectDef, frame: u16, k: usize, tree: &mut RigNode, used: &mut std::collections::HashSet<String>) {
        let pair = def.nodes.len() > 1;
        for (i, path) in def.nodes.iter().enumerate() {
            if pair && matches!((u.sides, i), (Some(1), 1) | (Some(2), 0)) {
                continue;
            }
            // one on the middle: as drawn, mirrored, or both
            let flips: &[bool] = match (pair, u.sides) { (false, Some(0)) => &[false, true], (false, Some(2)) => &[true], _ => &[false] };
            for &flip in flips {
                let Some(src) = tree.find(path) else { continue };
                let mut node = src.clone();
                self.effect_frame(&mut node, frame);
                let (parent, id) = path.rsplit_once('/').unwrap_or(("", path));
                if u.x != 0.0 || u.y != 0.0 || u.scale != 1.0 || u.angle != 0.0 {
                    // around the drawing's middle, along the character's own axes
                    let world = crate::util::world_of(tree, parent);
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    self.bounds(&node, &world, &mut b);
                    if b[0] <= b[2] && det(&world).abs() > 1e-6 {
                        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                        let sign = if i == 1 { -1.0 } else { 1.0 };
                        let (sn, cs) = (u.angle * sign).to_radians().sin_cos();
                        let sc = u.scale;
                        let turn = Affine::translate(-cx, -cy).then(&Affine([cs * sc, sn * sc, -sn * sc, cs * sc, cx + u.x * sign, cy + u.y]));
                        node.props.transform = node.props.transform.then(&world).then(&turn).then(&world.inverse());
                    }
                }
                if flip {
                    node.props.transform = node.props.transform.then(&Affine::scale(-1.0, 1.0));
                }
                fade(&mut node, u.opacity);
                let first = used.insert(path.clone());
                let par = if parent.is_empty() { Some(&mut *tree) } else { tree.find_mut(parent) };
                let Some(par) = par else { continue };
                let Some(at) = par.children.iter().position(|c| c.id == id) else { continue };
                if first {
                    par.children[at] = node;
                } else {
                    let mut n = at + 1;
                    while par.children.get(n).is_some_and(|c| c.id.starts_with("effect")) {
                        n += 1;
                    }
                    node.id = format!("effect{k}_{}", flip as u8);
                    par.children.insert(n, node);
                }
            }
        }
    }

    fn effect_frame(&self, node: &mut RigNode, frame: u16) {
        let count = node.sprite.and_then(|s| self.pack.sprites.get(s as usize)).map_or(1, |d| d.frames.len().max(1)) as u16;
        // a piece the frame brings in anew keeps the colour the character's one had (the shine of an eye)
        let mut had = Vec::new();
        self.piece_tints(node, "", &mut had);
        uki_format::play(node, (frame + 1).min(count), &self.pack.sprites);
        for (p, t) in had {
            if let Some(n) = node.find_mut(&p).filter(|n| n.props.tint.is_none()) {
                n.props.tint = Some(t);
            }
        }
        node.props.visible = true;
    }

    fn piece_tints(&self, n: &RigNode, at: &str, out: &mut Vec<(String, Tint)>) {
        for c in &n.children {
            let p = if at.is_empty() { c.id.clone() } else { format!("{at}/{}", c.id) };
            if let Some(t) = c.props.tint.filter(|_| self.pack.piece_roles.slot_of(&c.id).is_some()) {
                out.push((p.clone(), t));
            }
            self.piece_tints(c, &p, out);
        }
    }

    /// The effect's drawing around (0, 0), upright: a rig clip as the default character has it (middle of its own frame),
    /// or the drawn frame coloured.
    fn effect_art(&self, u: &EffectUse, def: &uki_format::EffectDef, frame: u16, own: u16, tree: &RigNode) -> Option<RigNode> {
        let group = |children| {
            let mut n = RigNode { id: String::new(), kind: NodeKind::Group, depth: 0, props: Default::default(), children, sprite: None };
            n.props.visible = true;
            n
        };
        if let Some(path) = def.nodes.first() {
            let src = tree.find(path)?;
            let world = crate::util::world_of(tree, path.rsplit_once('/').map_or("", |x| x.0));
            // (what cuts it off where the game draws it is not there at its place)
            let mut src = src.clone();
            src.props.mask = None;
            src.props.is_mask = false;
            let mut still = src.clone();
            self.effect_frame(&mut still, own);
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            self.bounds(&still, &world, &mut b);
            if b[0] > b[2] {
                return None;
            }
            let mut node = src;
            self.effect_frame(&mut node, frame);
            node.id = "clip".into();
            node.props.transform = node.props.transform.then(&world).then(&Affine::translate(-(b[0] + b[2]) / 2.0, -(b[1] + b[3]) / 2.0));
            return Some(group(vec![node]));
        }
        let pieces = def.art.iter().rev().find(|a| a.0 <= frame).or(def.art.first()).map(|a| &a.1)?;
        let roles = &self.pack.piece_roles;
        let kids = pieces.iter().enumerate().map(|(i, (id, shape, m))| {
            let mut n = RigNode { id: id.clone(), kind: NodeKind::Shape(*shape), depth: i as i32 + 1, props: Default::default(), children: Vec::new(), sprite: None };
            n.props.transform = *m;
            n.props.visible = true;
            if let Some((slot, shade)) = roles.item_slot(id) {
                if let Some(c) = u.colors.get(slot as usize).copied().flatten() {
                    let rgb = match self.pack.shades.first().filter(|_| shade) { Some(s) => s.apply(c), None => [c.0, c.1, c.2] };
                    let mut t = Tint { mult: [0.0, 0.0, 0.0, 1.0], add: [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, 0.0] };
                    crate::see_through(&mut t, c.3);
                    n.props.tint = Some(t);
                }
            }
            n
        }).collect();
        Some(group(kids))
    }

    /// Where the character's `k`-th effect is in her build (the first side drawn; one at a place).
    pub fn effect_path(&self, ch: &Character, k: usize) -> Option<String> {
        let u = ch.effects.get(k)?;
        let def = self.effect(&u.effect)?;
        let name = u.place.as_deref().unwrap_or(&def.place);
        let places = &self.pack.stack.effect_places;
        let p = places.iter().find(|p| p.name == name).or(places.first().filter(|_| def.nodes.is_empty()))?;
        let s = (u.sides == Some(2)) as u8;
        Some(format!("{}/effect{k}_{s}", if s == 1 { p.other.as_ref().unwrap_or(&p.parent) } else { &p.parent }))
    }

    /// One frame of an effect as flat pieces around its middle (name, shape, placement, colour), to draw from
    /// (`pieces_svg`).
    pub fn effect_pieces(&self, id: &str, frame: u16) -> Option<Vec<(String, u32, Affine, Option<Tint>)>> {
        let def = self.effect(id)?;
        let own = if def.frame == 0 { def.frames.max(1) } else { def.frame };
        let art = self.effect_art(&EffectUse::default(), def, frame.clamp(1, def.frames.max(1)), own, &self.build(&self.default_character()))?;
        fn flat(n: &RigNode, m: &Affine, t: &Tint, name: Option<&str>, roles: &uki_format::PieceRoles, out: &mut Vec<(String, u32, Affine, Option<Tint>)>) {
            if !n.props.visible || n.props.is_mask || n.props.clip_depth > 0 {
                return;
            }
            let m = n.props.transform.then(m);
            let t = n.props.tint.map_or(*t, |x| x.then(t));
            let name = name.or(roles.item_slot(&n.id).map(|_| n.id.as_str()));
            if let NodeKind::Shape(s) = n.kind {
                let base = name.map_or("piece".to_string(), |x| x.to_string());
                let k = out.iter().filter(|p| p.0 == base || p.0.starts_with(&format!("{base}-"))).count();
                out.push((if k == 0 { base } else { format!("{base}-{k}") }, s, m, (!t.is_identity()).then_some(t)));
            }
            n.children.iter().for_each(|c| flat(c, &m, &t, name, roles, out));
        }
        let mut out = Vec::new();
        flat(&art, &Affine::IDENTITY, &Tint::IDENTITY, None, &self.pack.piece_roles, &mut out);
        Some(out)
    }

    /// The game's switches a character carries (an older character, a Kisekae code) as effects; the options go back to
    /// none, their frame inputs are taken out.
    pub fn effects_from_switches(&self, ch: &mut Character) {
        for def in self.pack.stack.effects.iter().filter(|d| !d.option.is_empty()) {
            let on = ch.options.get(&def.option).is_some_and(|o| o >> def.bit & 1 == 1);
            let frame = ch.sliders.remove(&def.input);
            if !on {
                continue;
            }
            let flip = def.flip.as_ref().is_some_and(|(t, f)| ch.settings.get(t).and_then(|s| s.get(f)) == Some(&1));
            ch.effects.push(EffectUse { effect: def.id.clone(), sides: flip.then_some(2), frame: frame.map(|f| f.max(0) as u16 + 1), ..Default::default() });
        }
        for t in self.switch_tabs() {
            ch.options.remove(&t);
        }
        for (t, f) in self.pack.stack.effects.iter().filter_map(|d| d.flip.as_ref()) {
            if let Some(s) = ch.settings.get_mut(t) {
                s.remove(f);
                if s.is_empty() {
                    ch.settings.remove(t);
                }
            }
        }
    }

    /// The other way, for a Kisekae code: effects the game has, where the game draws them. Others are left out.
    pub fn effects_to_switches(&self, ch: &mut Character) {
        for u in std::mem::take(&mut ch.effects) {
            let Some(def) = self.effect(&u.effect).filter(|d| !d.option.is_empty() && u.place.is_none() && u.opacity > 0.0) else { continue };
            *ch.options.entry(def.option.clone()).or_insert(0) |= 1 << def.bit;
            if let (Some(f), false) = (u.frame, def.input.is_empty()) {
                ch.sliders.insert(def.input.clone(), f as i32 - 1);
            }
            if let (Some(2), Some((t, f))) = (u.sides, &def.flip) {
                ch.settings.entry(t.clone()).or_default().insert(f.clone(), 1);
            }
        }
    }

    /// The options that were the game's effect switches.
    pub fn switch_tabs(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for d in self.pack.stack.effects.iter().filter(|d| !d.option.is_empty()) {
            if !v.contains(&d.option) {
                v.push(d.option.clone());
            }
        }
        v
    }
}

fn fade(n: &mut RigNode, opacity: f32) {
    if opacity < 1.0 {
        let mut t = n.props.tint.unwrap_or(Tint::IDENTITY);
        t.mult[3] *= opacity.max(0.0);
        n.props.tint = Some(t);
    }
}
