//! What items say about each other (`Stack::links`): tags, needs, reactions to a tag, borrowed colours, attachment
//! points. Pack data only: the engine knows no tag and no point by name, and the character's own data never changes.
//!
//! `linked` works it out once per picture, before the build, in this order:
//! 1. needs: an item with an unmet one counts as not worn, its own tags with it, until nothing changes (items only
//!    ever go, so it ends; two items that need each other both stay);
//! 2. reactions with other art: the item's stored alternate for the `when` entries that hold takes its place;
//! 3. borrowed colours, where the character sets none.
//!
//! Hidden parts (`when` with `hide`) and attachment points are read from the worn items while the tree is built.
//! An item never answers its own need, reaction or loan.
use super::*;
use std::borrow::Cow;
use uki_format::{AttachPlace, ItemLinks};

#[derive(Default)]
pub(crate) struct LinkIndex {
    /// tab or family -> option (an item's alternates too) -> index in `Stack::links`
    at: HashMap<String, HashMap<u32, usize>>,
    /// some item needs, borrows or has alternates: characters go through `linked`
    active: bool,
    hides: bool,
}

impl LinkIndex {
    pub(crate) fn new(pack: &Pack) -> LinkIndex {
        let mut x = LinkIndex::default();
        for (i, l) in pack.stack.links.iter().enumerate() {
            let m = x.at.entry(l.tab.clone()).or_default();
            m.insert(l.option, i);
            for (_, o) in &l.alternates {
                m.insert(*o, i);
            }
            x.active |= !(l.needs.is_empty() && l.borrows.is_empty() && l.alternates.is_empty());
            x.hides |= l.when.iter().any(|w| !w.hide.is_empty());
        }
        x
    }
}

/// Whose links: a tab's item, or one accessory copy (its place in `Character::copies`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Who {
    Tab(usize),
    Copy(usize),
}

/// The option of a copy that is not drawn (no family has it), so the other copies keep their numbers.
const NO_OPTION: u32 = u32::MAX;

/// Where an attached copy goes: under `parent`, placed by `transform`.
#[derive(Clone)]
pub(crate) struct CopySeat {
    pub parent: String,
    pub transform: Affine,
    pub under: bool,
}

impl Engine {
    fn links_at(&self, name: &str, option: u32) -> Option<&ItemLinks> {
        Some(&self.pack.stack.links[*self.links.at.get(name)?.get(&option)?])
    }

    fn option_of(&self, ch: &Character, t: &uki_format::Tab) -> u32 {
        ch.options.get(&t.name).copied().unwrap_or(t.default)
    }

    fn tab_is_worn(&self, ch: &Character, t: &uki_format::Tab) -> bool {
        let own = |t: &uki_format::Tab| ch.worn.get(&t.name).copied().unwrap_or(self.option_of(ch, t) != t.default || t.worn);
        own(t) && t.part_of.as_deref().and_then(|p| self.tab_named(p)).is_none_or(own)
    }

    /// The worn items that have links: tabs in pack order, then accessory copies.
    pub(crate) fn worn_links(&self, ch: &Character) -> Vec<(Who, &ItemLinks)> {
        let mut out = Vec::new();
        if self.links.at.is_empty() {
            return out;
        }
        for (i, t) in self.pack.tabs.iter().enumerate() {
            if let Some(l) = self.links_at(&t.name, self.option_of(ch, t)) {
                if self.tab_is_worn(ch, t) {
                    out.push((Who::Tab(i), l));
                }
            }
        }
        for (k, c) in ch.copies.iter().enumerate() {
            if let Some(l) = self.links_at(&c.family, c.option) {
                out.push((Who::Copy(k), l));
            }
        }
        out
    }

    /// Whether something worn has the tag; `of`: only that tab's item, or that family's copies.
    pub(crate) fn has_tag(&self, ch: &Character, tag: &str, of: Option<&str>) -> bool {
        let has = |name: &str, o: u32| self.links_at(name, o).is_some_and(|l| l.tags.iter().any(|t| t == tag));
        match of {
            Some(n) => match self.tab_named(n) {
                Some(t) => has(n, self.option_of(ch, t)) && self.tab_is_worn(ch, t),
                None => ch.copies.iter().any(|c| c.family == n && has(n, c.option)),
            },
            None => self.worn_links(ch).iter().any(|(_, l)| l.tags.iter().any(|t| t == tag)),
        }
    }

    /// Drawn on its own terms (`Character::draw_anyway`).
    fn anyway(&self, ch: &Character, w: Who) -> bool {
        !ch.draw_anyway.is_empty() && ch.draw_anyway.iter().any(|n| match w {
            Who::Tab(i) => *n == self.pack.tabs[i].name,
            Who::Copy(k) => *n == ch.copies[k].family,
        })
    }

    /// The character as it is drawn: needs, alternates and borrowed colours worked out (see the top of this file).
    pub(crate) fn linked<'a>(&self, ch: &'a Character) -> Cow<'a, Character> {
        if !self.links.active {
            return Cow::Borrowed(ch);
        }
        let mut c = ch.clone();
        let mut gone: Vec<Who> = Vec::new();
        loop {
            let worn = self.worn_links(&c);
            let unmet: Vec<Who> = worn.iter().filter(|(w, l)| !gone.contains(w) && !self.anyway(&c, *w) && l.needs.iter().any(|n| !others_have(&worn, *w, n))).map(|(w, _)| *w).collect();
            if unmet.is_empty() {
                break;
            }
            for w in unmet {
                gone.push(w);
                match w {
                    Who::Tab(i) => {
                        // the tab's first item, taken off where the tab can be (hair cannot: it shows the first one)
                        let t = &self.pack.tabs[i];
                        c.options.remove(&t.name);
                        if !t.worn || t.hide.get(t.default as usize).is_some_and(|h| !h.is_empty()) {
                            c.worn.insert(t.name.clone(), false);
                        } else {
                            c.worn.remove(&t.name);
                        }
                    }
                    Who::Copy(k) => c.copies[k].option = NO_OPTION,
                }
            }
        }
        let worn = self.worn_links(&c);
        let mut swaps: Vec<(Who, u32)> = Vec::new();
        for (w, l) in worn.iter().filter(|(w, l)| !l.alternates.is_empty() && !self.anyway(&c, *w)) {
            let hold: Vec<u16> = (0..l.when.len() as u16)
                .filter(|i| l.alternates.iter().any(|(s, _)| s.contains(i)) && others_have(&worn, *w, &l.when[*i as usize].tag))
                .collect();
            swaps.push((*w, l.alternates.iter().find(|(s, _)| *s == hold).map_or(l.option, |(_, o)| *o)));
        }
        let mut loans: Vec<(Who, u8, uki_format::Rgba)> = Vec::new();
        for (w, l) in &worn {
            for b in &l.borrows {
                if self.own_color(&c, *w, b.slot).is_none() {
                    if let Some(col) = self.lent_color(&c, &worn, *w, b, &mut vec![(*w, b.slot)]) {
                        loans.push((*w, b.slot, col));
                    }
                }
            }
        }
        for (w, o) in swaps {
            match w {
                Who::Tab(i) => {
                    c.options.insert(self.pack.tabs[i].name.clone(), o);
                }
                Who::Copy(k) => c.copies[k].option = o,
            }
        }
        for (w, slot, col) in loans {
            let list = match w {
                Who::Tab(i) => c.colors.entry(self.pack.tabs[i].name.clone()).or_default(),
                Who::Copy(k) => &mut c.copies[k].colors,
            };
            uki_format::set_color(list, slot as usize, Some(col));
        }
        Cow::Owned(c)
    }

    fn own_color(&self, ch: &Character, w: Who, slot: u8) -> Option<uki_format::Rgba> {
        match w {
            Who::Tab(i) => ch.colors.get(&self.pack.tabs[i].name)?.get(slot as usize).copied()?,
            Who::Copy(k) => ch.copies[k].colors.get(slot as usize).copied()?,
        }
    }

    /// The colour a loan gives: the lender's own, else what it borrows itself, else its default. None: nobody lends,
    /// or the loans go round in a circle (the borrower keeps its default). How see-through the lender is stays its own.
    fn lent_color(&self, ch: &Character, worn: &[(Who, &ItemLinks)], me: Who, b: &uki_format::Borrow, seen: &mut Vec<(Who, u8)>) -> Option<uki_format::Rgba> {
        let (w, l) = worn.iter().find(|(w, l)| *w != me && l.tags.iter().any(|t| *t == b.from))?;
        if seen.contains(&(*w, b.color)) {
            return None;
        }
        seen.push((*w, b.color));
        let c = self.own_color(ch, *w, b.color).or_else(|| match l.borrows.iter().find(|x| x.slot == b.color) {
            Some(x) if worn.iter().any(|(o, l)| o != w && l.tags.iter().any(|t| *t == x.from)) => self.lent_color(ch, worn, *w, x, seen),
            _ => self.item_color(ch, *w, b.color),
        })?;
        Some(uki_format::Rgba(c.0, c.1, c.2, 255))
    }

    fn item_color(&self, ch: &Character, w: Who, slot: u8) -> Option<uki_format::Rgba> {
        match w {
            Who::Tab(i) => {
                let t = &self.pack.tabs[i];
                self.default_color(&t.name, self.option_of(ch, t), slot)
            }
            Who::Copy(k) => self.default_copy_color(&ch.copies[k].family, ch.copies[k].option, slot),
        }
    }

    /// The parts worn items hide while another has a tag.
    pub(crate) fn hide_by_tags(&self, tree: &mut RigNode, ch: &Character) {
        if !self.links.hides {
            return;
        }
        let worn = self.worn_links(ch);
        for (w, l) in worn.iter().filter(|(w, _)| !self.anyway(ch, *w)) {
            for p in l.when.iter().filter(|x| !x.hide.is_empty() && others_have(&worn, *w, &x.tag)).flat_map(|x| &x.hide) {
                for p in self.link_paths(ch, *w, p) {
                    if let Some(n) = tree.find_mut(&p) {
                        n.props.visible = false;
                        n.props.clip_depth = 0;
                    } else if let Some((top, rest)) = p.strip_prefix('~').map(|p| p.split_once('/').unwrap_or((p, ""))) {
                        let at = path_of_id(tree, top, "").map(|t| if rest.is_empty() { t } else { format!("{t}/{rest}") });
                        if let Some(n) = at.and_then(|p| tree.find_mut(&p)) {
                            n.props.visible = false;
                            n.props.clip_depth = 0;
                        }
                    }
                }
            }
        }
    }

    /// A link's part path as the tree has it: as written, or inside the item's own copies (`~<copy id>/...`), one path a
    /// side with the copy's node still to be found (`~<copy id><n>_<side>/...`).
    fn link_paths(&self, ch: &Character, w: Who, path: &str) -> Vec<String> {
        let (Some(p), Who::Copy(k)) = (path.strip_prefix('~'), w) else { return vec![path.to_string()] };
        let (top, rest) = p.split_once('/').map_or((p, String::new()), |(a, b)| (a, format!("/{b}")));
        let slot = copy_slot(ch, k);
        [1, 0].iter().map(|s| format!("~{top}{slot}_{s}{rest}")).collect()
    }

    pub(crate) fn copy_attaches(&self, c: &AccessoryCopy) -> bool {
        self.links_at(&c.family, c.option).is_some_and(|l| !l.attach.is_empty())
    }

    /// The place an accessory copy sits on, when its item is made for one: None = an ordinary copy, Some(None) = nothing
    /// offers the place (not drawn, unless it is to be drawn anyway). Two offers: the part drawn on top.
    pub(crate) fn copy_seat<'e>(&'e self, tree: &RigNode, ch: &Character, c: &AccessoryCopy) -> Option<Option<CopySeat>> {
        let name = &self.links_at(&c.family, c.option).filter(|l| !l.attach.is_empty())?.attach;
        let mut best: Option<(Vec<usize>, String, &AttachPlace)> = None;
        let mut offer = |path: String, p: &'e AttachPlace| {
            let Some(order) = draw_index(tree, &path) else { return };
            if path_visible(tree, &path) && best.as_ref().is_none_or(|b| order >= b.0) {
                best = Some((order, path, p));
            }
        };
        if let Some(p) = self.pack.stack.points.get(name) {
            offer(p.part.clone(), p);
        }
        for (w, l) in self.worn_links(ch) {
            let Some(p) = l.points.get(name) else { continue };
            for path in self.link_paths(ch, w, &p.part) {
                match path.strip_prefix('~') {
                    None => offer(path, p),
                    Some(x) => {
                        let (top, rest) = x.split_once('/').map_or((x, String::new()), |(a, b)| (a, format!("/{b}")));
                        if let Some(t) = path_of_id(tree, top, "") {
                            offer(format!("{t}{rest}"), p);
                        }
                    }
                }
            }
        }
        if best.is_none() && ch.draw_anyway.contains(&c.family) {
            return None;
        }
        Some(best.map(|(_, parent, p)| {
            // upright and in its own size on the default character; from there it goes with the part
            let mut r = self.rest_world(&p.part);
            r.0[4] = 0.0;
            r.0[5] = 0.0;
            let turn = if (r.0[0] * r.0[3] - r.0[1] * r.0[2]).abs() < 1e-6 { Affine::IDENTITY } else { r.inverse() };
            CopySeat { parent, transform: turn.then(&Affine::translate(p.x, p.y)), under: p.depth == "under" }
        }))
    }

    /// Parts the places are on (`rest_world` keeps where the default character has them).
    pub(crate) fn seat_parts(&self) -> impl Iterator<Item = &String> {
        self.pack.stack.points.values().chain(self.pack.stack.links.iter().flat_map(|l| l.points.values())).map(|p| &p.part)
    }
}

/// Whether an item other than `me` has the tag.
fn others_have(worn: &[(Who, &ItemLinks)], me: Who, tag: &str) -> bool {
    worn.iter().any(|(w, l)| *w != me && l.tags.iter().any(|t| t == tag))
}

/// A copy's number in its family (its node is `<copy id><n>_<side>`).
fn copy_slot(ch: &Character, k: usize) -> usize {
    let c = &ch.copies[k];
    c.settings.get("slot").map_or_else(|| ch.copies[..k].iter().filter(|x| x.family == c.family).count(), |&s| s.max(0) as usize)
}

/// A node's place in draw order: child numbers from the root down.
fn draw_index(tree: &RigNode, path: &str) -> Option<Vec<usize>> {
    let mut n = tree;
    let mut out = Vec::new();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        let i = n.children.iter().position(|c| c.id == seg)?;
        out.push(i);
        n = &n.children[i];
    }
    Some(out)
}
