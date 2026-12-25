//! Outlines taken from the base pack, kept as references (`docs/PACKS.md`, "Shapes of the base pack").
//!
//! An add-on's drawing often starts from one of the base pack's: the same outline with a colour changed, a button added,
//! a piece cut out. Its file must not carry the base pack's art, so stretches of outline that are the base's are written
//! as references inside the SVG's path data:
//!
//! `d="{812.0 5f0c2a91de 0-14}L3 4Z"`: commands 0 to 14 of path 0 of the base's shape 812, then a line of the add-on's own.
//! `14~3` runs the outline backwards; `*a,b,c,d,e,f` after it places it. `3@0.25:1` is a part of command
//! 3 (a stroke cut in two), with what it is off by in hundredths after `+` (control point, end). The middle part is a
//! checksum of the path: a base pack with other shape numbers is searched for it, and one without that shape is refused.
//!
//! [`AddOn::take_refs`] writes them (saving), [`AddOn::fill_refs`] puts the outlines back (loading). Filling gives the
//! very numbers the file had, so an item draws the same either way.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

use uki_format::{Affine, ChildRef, FrameSlot, NodeKind, Op, Pack, RigNode, SlotArt, Verb};

use crate::AddOn;

/// One path command with absolute points in hundredths of a unit (what SVG files of the engine are written in).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Cmd {
    verb: Verb,
    /// where the pen was
    from: [i32; 2],
    /// a curve's control point (0 otherwise)
    ctrl: [i32; 2],
    to: [i32; 2],
}

/// The control point of a cubic curve (no base pack has any): never looked for, kept as its text.
const CUBIC: [i32; 2] = [i32::MIN; 2];

/// A drawn command as a map key; the same line or curve run backwards has the `flip` of it.
type Key = ([i32; 2], [i32; 2], [i32; 2], bool);

impl Cmd {
    fn key(&self) -> Option<Key> {
        match self.verb {
            Verb::Line | Verb::Quad if self.ctrl != CUBIC => Some((self.from, self.ctrl, self.to, self.verb == Verb::Quad)),
            _ => None,
        }
    }
    fn flipped(&self) -> Cmd {
        Cmd { from: self.to, to: self.from, ..*self }
    }
}

/// Where a command of the base sits: shape, path, command, placement (index into the placements tried).
type Place = (u32, u32, u32, u32);

/// How many places of one line or curve are tried: hands and collars share many (a few hundred at most in practice).
const MOST: usize = 2000;

/// Two strokes in a row, by their form alone (not where they are). None for two plain lines that are short: too common.
fn form(a: Cmd, b: Cmd) -> Option<[i32; 9]> {
    let (ka, kb) = (a.key()?, b.key()?);
    let d = |p: [i32; 2]| [p[0] - a.from[0], p[1] - a.from[1]];
    let c = |c: &Cmd| if c.verb == Verb::Quad { d(c.ctrl) } else { [0; 2] };
    if !ka.3 && !kb.3 && a.to == b.from && (b.to[0] - a.from[0]).abs() + (b.to[1] - a.from[1]).abs() < 100 {
        return None;
    }
    let ([p, q], [r, s], [t, u], [v, w]) = (c(&a), d(a.to), c(&b), d(b.to));
    Some([p, q, r, s, t, u, v, w, ka.3 as i32 + 2 * kb.3 as i32])
}

fn hundredths(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

/// The stroke `c` from `a` to `b` (0..1 along it; a > b: backwards): its control point and end, in hundredths.
fn part(c: &Cmd, a: f64, b: f64) -> ([i32; 2], [i32; 2]) {
    let mut out = ([0; 2], [0; 2]);
    for i in 0..2 {
        let (p, q, r) = (c.from[i] as f64, c.ctrl[i] as f64, c.to[i] as f64);
        if c.verb == Verb::Quad {
            out.0[i] = ((1.0 - a) * (1.0 - b) * p + (a * (1.0 - b) + b * (1.0 - a)) * q + a * b * r).round() as i32;
            out.1[i] = ((1.0 - b) * (1.0 - b) * p + 2.0 * b * (1.0 - b) * q + b * b * r).round() as i32;
        } else {
            out.1[i] = (p + (r - p) * b).round() as i32;
        }
    }
    out
}

/// How far along `c` the point `p` lies (it is on the stroke, but for rounding). None: not on it.
fn along(c: &Cmd, p: [i32; 2]) -> Option<f64> {
    let far = |t: f64| {
        let (mut d, u) = (0.0, 1.0 - t);
        for i in 0..2 {
            let (a, q, b) = (c.from[i] as f64, c.ctrl[i] as f64, c.to[i] as f64);
            let v = if c.verb == Verb::Quad { u * u * a + 2.0 * u * t * q + t * t * b } else { u * a + t * b };
            d += (v - p[i] as f64).powi(2);
        }
        d
    };
    for i in 0..2 {
        let (mut lo, mut hi) = (c.from[i].min(c.to[i]), c.from[i].max(c.to[i]));
        if c.verb == Verb::Quad {
            lo = lo.min(c.ctrl[i]);
            hi = hi.max(c.ctrl[i]);
        }
        if p[i] < lo - NEAR || p[i] > hi + NEAR {
            return None;
        }
    }
    let n = if c.verb == Verb::Quad { 24 } else { 2 };
    let k = (0..=n).min_by(|a, b| far(*a as f64 / n as f64).total_cmp(&far(*b as f64 / n as f64)))? as f64;
    let (mut a, mut b) = (((k - 1.0) / n as f64).max(0.0), ((k + 1.0) / n as f64).min(1.0));
    if c.verb == Verb::Line {
        (a, b) = (0.0, 1.0);
    }
    for _ in 0..40 {
        let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if far(x) < far(y) { b = y } else { a = x }
    }
    let t = ((a + b) / 2.0 * 1e5).round() / 1e5;
    (far(t) <= (NEAR * NEAR) as f64).then_some(t)
}

/// How far off (hundredths of a unit) a stroke may be to count as a part of the base's: rounding, no more.
const NEAR: i32 = 3;

/// `own` as a part of the base's stroke `c`: from, to, and what is left over.
fn part_of(own: &Cmd, c: &Cmd) -> Option<(f64, f64, [i32; 4])> {
    if own.verb != c.verb || own.key().is_none() || own.from == own.to {
        return None;
    }
    let (a, b) = (along(c, own.from)?, along(c, own.to)?);
    if a == b {
        return None;
    }
    let (q, e) = part(c, a, b);
    let off = [own.ctrl[0] - q[0], own.ctrl[1] - q[1], own.to[0] - e[0], own.to[1] - e[1]];
    off.iter().all(|x| x.abs() <= NEAR).then_some((a, b, off))
}

/// The commands of a base path, placed by `m`.
fn base_cmds(p: &uki_format::Path, m: &Affine) -> Vec<Cmd> {
    let mut out = Vec::with_capacity(p.verbs.len());
    let (mut i, mut at, mut start) = (0, [0; 2], [0; 2]);
    let mut pt = || {
        let (x, y) = m.apply(p.points[i], p.points[i + 1]);
        i += 2;
        [hundredths(x), hundredths(y)]
    };
    for v in &p.verbs {
        let (from, mut ctrl) = (at, [0; 2]);
        match v {
            Verb::Move => {
                at = pt();
                start = at;
            }
            Verb::Line => at = pt(),
            Verb::Quad => {
                ctrl = pt();
                at = pt();
            }
            Verb::Close => at = start,
        }
        out.push(Cmd { verb: *v, from, ctrl, to: at });
    }
    out
}

/// A path's checksum, over its commands and points as stored.
fn sum(p: &uki_format::Path) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |b: u8| h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    p.verbs.iter().for_each(|v| eat(*v as u8));
    p.points.iter().flat_map(|v| v.to_bits().to_le_bytes()).for_each(&mut eat);
    (h ^ (h >> 40)) & 0xff_ffff_ffff
}

fn num(out: &mut String, v: i32) {
    let (a, sign) = (v.unsigned_abs(), if v < 0 { "-" } else { "" });
    let _ = match (a / 100, a % 100) {
        (w, 0) => write!(out, "{sign}{w}"),
        (w, f) if f % 10 == 0 => write!(out, "{sign}{w}.{}", f / 10),
        (w, f) => write!(out, "{sign}{w}.{f:02}"),
    };
}

fn write_cmd(out: &mut String, c: &Cmd) {
    let pt = |out: &mut String, p: [i32; 2]| {
        num(out, p[0]);
        out.push(' ');
        num(out, p[1]);
    };
    match c.verb {
        Verb::Move => out.push('M'),
        Verb::Line => out.push('L'),
        Verb::Quad => {
            out.push('Q');
            pt(out, c.ctrl);
            out.push(' ');
        }
        Verb::Close => return out.push('Z'),
    }
    pt(out, c.to);
}

/// Path data as commands, each with its own text. None: something else than absolute M, L, Q, C and Z, or finer than
/// hundredths (such a path stays as it is).
fn parse(d: &str) -> Option<Vec<(Cmd, &str)>> {
    let mut out: Vec<(Cmd, &str)> = Vec::new();
    let (mut at, mut start) = ([0; 2], [0; 2]);
    let heads: Vec<usize> = d.char_indices().filter(|(_, c)| c.is_ascii_alphabetic() && *c != 'e').map(|x| x.0).collect();
    if d[..*heads.first()?].trim() != "" {
        return None;
    }
    for (k, &h) in heads.iter().enumerate() {
        let text = &d[h..heads.get(k + 1).copied().unwrap_or(d.len())];
        let mut v = Vec::new();
        // ("1-2" and "1.5.5" are two numbers each)
        let mut word = String::new();
        for c in text[1..].chars().chain([' ']) {
            let split = c == ',' || c.is_whitespace();
            if split || (c == '-' && !word.is_empty() && !word.ends_with('e')) || (c == '.' && word.contains('.')) {
                if !word.is_empty() {
                    let x: f64 = word.parse().ok()?;
                    let r = (x * 100.0).round();
                    if (x * 100.0 - r).abs() > 1e-4 || r.abs() > 1e8 {
                        return None;
                    }
                    v.push(r as i32);
                    word.clear();
                }
            }
            if !split {
                word.push(c);
            }
        }
        let (verb, per) = match &text[..1] {
            "M" => (Verb::Move, 2),
            "L" => (Verb::Line, 2),
            "Q" => (Verb::Quad, 4),
            "C" if v.len() == 6 => {
                out.push((Cmd { verb: Verb::Quad, from: at, ctrl: CUBIC, to: [v[4], v[5]] }, text));
                at = [v[4], v[5]];
                continue;
            }
            "Z" | "z" if v.is_empty() => {
                out.push((Cmd { verb: Verb::Close, from: at, ctrl: [0; 2], to: start }, text));
                at = start;
                continue;
            }
            _ => return None,
        };
        // (several points after one letter: only the first keeps the text; those are written anew)
        if v.is_empty() || v.len() % per != 0 {
            return None;
        }
        for (i, p) in v.chunks(per).enumerate() {
            let verb = if verb == Verb::Move && i > 0 { Verb::Line } else { verb };
            let to = [p[per - 2], p[per - 1]];
            let ctrl = if per == 4 { [p[0], p[1]] } else { [0; 2] };
            out.push((Cmd { verb, from: at, ctrl, to }, if v.len() == per { text } else { "" }));
            at = to;
            if verb == Verb::Move {
                start = to;
            }
        }
    }
    Some(out)
}

/// Every `d="..."` of an SVG text put through `f` (None: left as it is).
fn each_path(text: &str, mut f: impl FnMut(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let (mut rest, mut changed) = (text, false);
    loop {
        let Some((i, q)) = rest.char_indices().find_map(|(i, c)| {
            let r = &rest[i..];
            (c.is_whitespace() && (r[c.len_utf8()..].starts_with("d=\"") || r[c.len_utf8()..].starts_with("d='"))).then(|| (i + c.len_utf8() + 3, r.as_bytes()[c.len_utf8() + 2] as char))
        }) else { break };
        let end = i + rest[i..].find(q)?;
        out.push_str(&rest[..i]);
        match f(&rest[i..end]) {
            Some(d) => {
                out.push_str(&d);
                changed = true;
            }
            None => out.push_str(&rest[i..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    changed.then_some(out)
}

fn is_svg(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".svg")
}

/// What `take_refs` did, in drawn commands (lines and curves).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    pub refs: usize,
    pub taken: usize,
    pub own: usize,
}

impl AddOn {
    /// Write the outlines that are the base pack's own as references. `shapes`: how many of the pack's shapes are the
    /// base's (add-ons put theirs after them).
    pub fn take_refs(&mut self, pack: &Pack, shapes: usize) -> Taken {
        let mut n = Taken::default();
        let files: Vec<(String, String)> = self.files.iter().filter(|(k, _)| is_svg(k))
            .filter_map(|(k, d)| Some((k.clone(), std::str::from_utf8(d).ok()?.to_string()))).collect();
        // only what the files draw is looked for in the base (its whole outline list would be large)
        let mut found: HashMap<Key, Vec<Place>> = HashMap::new();
        let mut forms: HashMap<[i32; 9], Vec<[i32; 2]>> = HashMap::new();
        for (_, t) in &files {
            each_path(t, |d| {
                let cmds = parse(d)?;
                for w in cmds.windows(2) {
                    let (a, b) = (w[0].0, w[1].0);
                    for (a, b) in [(a, b), (b.flipped(), a.flipped())] {
                        if let Some(k) = form(a, b) {
                            let l = forms.entry(k).or_default();
                            if l.len() < 50 && !l.contains(&a.from) {
                                l.push(a.from);
                            }
                        }
                    }
                }
                for (c, _) in cmds {
                    if let (Some(k), Some(r)) = (c.key(), c.flipped().key()) {
                        found.entry(k).or_default();
                        found.entry(r).or_default();
                    }
                }
                None
            });
        }
        if found.is_empty() {
            return n;
        }
        let mut places = self.placements(pack, shapes);
        let mut seen: HashSet<([u32; 6], u32)> = places.iter().filter_map(|(m, s)| Some((m.0.map(f32::to_bits), (*s)?))).collect();
        // and wherever two strokes in a row have the form of two of the base's: moved by the difference
        for s in 0..shapes.min(pack.shapes.len()) as u32 {
            moved(pack, s, &Affine::IDENTITY, &forms, &mut seen, &mut places);
        }
        look(pack, shapes, &places, 0, &mut found);
        // a turned or scaled shape: its neighbours (the rest of the same drawing) turned the same way
        let turned: BTreeSet<([u32; 4], u32)> = found.iter().filter(|(k, _)| k.3).flat_map(|(_, l)| l).filter_map(|p| {
            let [a, b, c, d, ..] = places[p.3 as usize].0.0;
            ([a, b, c, d] != [1.0, 0.0, 0.0, 1.0]).then(|| ([a, b, c, d].map(f32::to_bits), p.0))
        }).collect();
        let near: BTreeSet<([u32; 4], u32)> = turned.iter().flat_map(|&(t, s)| (s.saturating_sub(40)..(s + 40).min(shapes as u32)).map(move |s| (t, s))).collect();
        let first = places.len();
        for (t, s) in near {
            let [a, b, c, d] = t.map(f32::from_bits);
            moved(pack, s, &Affine([a, b, c, d, 0.0, 0.0]), &forms, &mut seen, &mut places);
        }
        look(pack, shapes, &places, first, &mut found);
        let mut cache: HashMap<(u32, u32, u32), Vec<Cmd>> = HashMap::new();
        for (name, t) in &files {
            // a lone short line says nothing about where it is from, unless the file has more of the base's
            let mut some = false;
            // the base's paths this file draws with, for strokes cut out of them
            let mut used: BTreeSet<(u32, u32, u32)> = BTreeSet::new();
            let mut write = |d: &str, n: &mut Taken, some: &mut bool, lone: bool| {
                let own = parse(d)?;
                let cmds: Vec<Cmd> = own.iter().map(|x| x.0).collect();
                let (mut out, mut i, mut any) = (String::new(), 0, false);
                let plain = |out: &mut String, j: usize| if own[j].1.is_empty() { write_cmd(out, &own[j].0) } else { out.push_str(own[j].1) };
                while i < cmds.len() {
                    // the longest stretch from here (a move that starts it included) that is the base's
                    let s = if cmds[i].verb == Verb::Move { i + 1 } else { i };
                    let mut best: Option<(usize, usize, Place, i64)> = None;
                    if let Some(c) = cmds.get(s).filter(|c| c.key().is_some()) {
                        for (dir, k) in [(1i64, c.key()), (-1, c.flipped().key())] {
                            for &pl in found.get(&k.unwrap()).into_iter().flatten() {
                                let b = cache.entry((pl.0, pl.1, pl.3)).or_insert_with(|| base_cmds(&pack.shapes[pl.0 as usize].paths[pl.1 as usize], &places[pl.3 as usize].0));
                                let at = |j: usize| -> Option<Cmd> {
                                    let q = pl.2 as i64 + dir * j as i64;
                                    let c = *b.get(usize::try_from(q).ok()?)?;
                                    if dir > 0 { Some(c) } else { c.key().map(|_| c.flipped()) }
                                };
                                let len = (0..).take_while(|&j| s + j < cmds.len() && at(j) == Some(cmds[s + j])).count();
                                // (the move before it, when the base's outline starts here too)
                                let head = dir > 0 && s > i && pl.2 > 0 && { let b = b[pl.2 as usize - 1]; b.verb == Verb::Move && b.to == cmds[i].to };
                                let total = len + head as usize;
                                if best.map_or(true, |x| total > x.0) {
                                    best = Some((total, if head { i } else { s }, (pl.0, pl.1, pl.2 - head as u32, pl.3), dir));
                                }
                            }
                        }
                    }
                    let good = best.filter(|&(len, from, _, _)| {
                        let part = &cmds[from..from + len];
                        lone || part.iter().any(|c| c.verb == Verb::Quad) || part.iter().filter(|c| c.key().is_some()).count() > 2 || (len > 1 && len == cmds.len())
                    });
                    let Some((len, from, pl, dir)) = good else {
                        let cut = lone.then(|| used.iter().find_map(|&(s, p, m)| {
                            let b = cache.get(&(s, p, m))?;
                            b.iter().enumerate().find_map(|(k, c)| part_of(&cmds[i], c).map(|x| (s, p, m, k, x)))
                        })).flatten();
                        if let Some((s, p, m, k, (a, b, off))) = cut {
                            let _ = write!(out, "{{{s}.{p} {:010x} {k}@{a}:{b}", sum(&pack.shapes[s as usize].paths[p as usize]));
                            if off != [0; 4] {
                                let _ = write!(out, "+{},{},{},{}", off[0], off[1], off[2], off[3]);
                            }
                            place(&mut out, &places[m as usize].0);
                            n.refs += 1;
                            n.taken += 1;
                            any = true;
                        } else {
                            plain(&mut out, i);
                            n.own += matches!(cmds[i].verb, Verb::Line | Verb::Quad) as usize;
                        }
                        i += 1;
                        continue;
                    };
                    if from > i {
                        plain(&mut out, i);
                    }
                    let last = pl.2 as i64 + dir * (len as i64 - 1);
                    let _ = write!(out, "{{{}.{} {:010x} {}{}{}", pl.0, pl.1, sum(&pack.shapes[pl.0 as usize].paths[pl.1 as usize]), pl.2, if dir > 0 { '-' } else { '~' }, last);
                    place(&mut out, &places[pl.3 as usize].0);
                    used.insert((pl.0, pl.1, pl.3));
                    n.refs += 1;
                    n.taken += cmds[from..from + len].iter().filter(|c| c.key().is_some()).count();
                    any = true;
                    *some = true;
                    i = from + len;
                }
                any.then_some(out)
            };
            each_path(t, |d| write(d, &mut Taken::default(), &mut some, false));
            let new = each_path(t, |d| write(d, &mut n, &mut true, some));
            if let Some(new) = new {
                self.files.insert(name.clone(), new.into_bytes());
            }
        }
        n
    }

    /// The placements base shapes are looked for in: as they are (every shape), as the frames of the pack's clips place
    /// them, and as the items these are based on do.
    fn placements(&self, pack: &Pack, shapes: usize) -> Vec<(Affine, Option<u32>)> {
        let mut out = vec![(Affine::IDENTITY, None)];
        let mut seen = HashSet::new();
        let mut put = |m: Affine, s: u32| {
            if !m.is_identity() && (s as usize) < shapes && seen.insert((m.0.map(f32::to_bits), s)) {
                out.push((m, Some(s)));
            }
        };
        let mut been = HashSet::new();
        for f in pack.sprites.iter().flat_map(|d| &d.frames) {
            placed(pack, f, &Affine::IDENTITY, 0, &mut been, &mut put);
        }
        let mut trees = vec![&pack.base];
        let ops = pack.tabs.iter().flat_map(|t| t.options.iter().chain(t.settings.iter().flat_map(|s| s.values.iter().flat_map(|v| &v.options)))
            .chain(t.variants.iter().flat_map(|v| v.options.iter().map(|o| &o.1))).chain([&t.show]).flatten());
        for op in ops {
            match op {
                Op::Replace { node, .. } => trees.push(node),
                Op::Children { list, .. } => trees.extend(list.iter().filter_map(|c| match c {
                    ChildRef::New(n) => Some(n),
                    ChildRef::Keep(_) => None,
                })),
                _ => {}
            }
        }
        while let Some(n) = trees.pop() {
            trees.extend(&n.children);
            under(n, &Affine::IDENTITY, 0, &mut put);
            // (a list's own pieces: placed in the part the list belongs to)
            if let NodeKind::Shape(s) = n.kind {
                put(n.props.transform, s);
            }
        }
        let items = self.files.get("items.json").and_then(|t| serde_json::from_slice::<serde_json::Value>(t).ok()).unwrap_or_default();
        let defs = ["add", "items", "override"].iter().flat_map(|k| items[k].as_array().into_iter().flatten());
        for d in defs {
            let source = d["based_on"].as_str().or_else(|| d["item"].as_str());
            let Some((tab, option)) = source.and_then(|s| s.strip_prefix(pack.stack_id())?.strip_prefix(':')?.split_once('/')) else { continue };
            let (Some(ti), Ok(option)) = (crate::tab_index(pack, tab), option.parse::<u32>()) else { continue };
            for slot in d["slots"].as_object().into_iter().flatten().map(|x| x.0) {
                for f in 1..=200u16 {
                    let Ok(pieces) = crate::frame_pieces(pack, ti, option, slot.split('@').next().unwrap_or(slot), f) else { break };
                    for (_, s, m, _) in pieces {
                        put(m, s);
                    }
                }
            }
        }
        out
    }

    /// Put the base pack's outlines back where the files refer to them. A file whose shapes the pack does not have is
    /// taken out and named in the answer.
    pub fn fill_refs(&mut self, pack: &Pack) -> Vec<String> {
        let mut bad = Vec::new();
        // checksum -> place, made only for a pack with other shape numbers
        let mut all: Option<HashMap<u64, (usize, usize)>> = None;
        for (name, data) in self.files.iter_mut().filter(|(k, d)| is_svg(k) && d.contains(&b'{')) {
            let Ok(text) = std::str::from_utf8(data) else { continue };
            let mut fail = None;
            let new = each_path(text, |d| {
                if !d.contains('{') {
                    return None;
                }
                let mut out = String::new();
                let mut rest = d;
                while let Some((own, r)) = rest.split_once('{') {
                    out.push_str(own);
                    let (one, r) = r.split_once('}').unwrap_or((r, ""));
                    rest = r;
                    if let Err(e) = fill_one(pack, one, &mut all, &mut out) {
                        fail.get_or_insert(e);
                    }
                }
                out.push_str(rest);
                Some(out)
            });
            match (fail, new) {
                (Some(e), _) => bad.push((name.clone(), e)),
                (None, Some(t)) => *data = t.into_bytes(),
                _ => {}
            }
        }
        bad.into_iter().map(|(f, e)| {
            self.files.remove(&f);
            format!("{}: {f}: {e}", self.header.id)
        }).collect()
    }
}

/// Placements of base shape `s`, turned as `m`, that put two strokes in a row where the files have two of that form.
fn moved(pack: &Pack, s: u32, m: &Affine, forms: &HashMap<[i32; 9], Vec<[i32; 2]>>, seen: &mut HashSet<([u32; 6], u32)>, out: &mut Vec<(Affine, Option<u32>)>) {
    for p in &pack.shapes[s as usize].paths {
        for w in base_cmds(p, m).windows(2) {
            for at in form(w[0], w[1]).and_then(|k| forms.get(&k)).into_iter().flatten() {
                let mut m = *m;
                m.0[4] += (at[0] - w[0].from[0]) as f32 / 100.0;
                m.0[5] += (at[1] - w[0].from[1]) as f32 / 100.0;
                if !m.is_identity() && seen.insert((m.0.map(f32::to_bits), s)) {
                    out.push((m, Some(s)));
                }
            }
        }
    }
}

/// Note where the strokes in `found` are in the base's shapes, for the placements from `first` on.
fn look(pack: &Pack, shapes: usize, places: &[(Affine, Option<u32>)], first: usize, found: &mut HashMap<Key, Vec<Place>>) {
    for (mi, (m, only)) in places.iter().enumerate().skip(first) {
        let all = 0..shapes.min(pack.shapes.len()) as u32;
        for s in only.map_or(all, |s| s..s + 1) {
            for (pi, p) in pack.shapes[s as usize].paths.iter().enumerate() {
                for (ci, c) in base_cmds(p, m).iter().enumerate() {
                    if let Some(l) = c.key().and_then(|k| found.get_mut(&k)) {
                        if l.len() < MOST {
                            l.push((s, pi as u32, ci as u32, mi as u32));
                        }
                    }
                }
            }
        }
    }
}

/// The end of a reference: its placement, if it has one.
fn place(out: &mut String, m: &Affine) {
    if !m.is_identity() {
        let v: Vec<String> = m.0.iter().map(|x| x.to_string()).collect();
        let _ = write!(out, " *{}", v.join(","));
    }
    out.push('}');
}

/// The shapes a clip's frame draws, those of the clips in it included (every frame of theirs, once per placement).
fn placed(pack: &Pack, slots: &[FrameSlot], m: &Affine, depth: u8, been: &mut HashSet<([u32; 6], u32)>, put: &mut impl FnMut(Affine, u32)) {
    for f in slots {
        let m = f.transform.then(m);
        match f.art {
            SlotArt::Shape(s) => put(m, s),
            SlotArt::Sprite(i) if depth < 3 && !m.is_identity() && been.insert((m.0.map(f32::to_bits), i)) => {
                for f in pack.sprites.get(i as usize).into_iter().flat_map(|d| &d.frames) {
                    placed(pack, f, &m, depth + 1, been, put);
                }
            }
            _ => {}
        }
    }
}

/// The shapes under a node of the rig, as placed in it.
fn under(n: &RigNode, m: &Affine, depth: u8, put: &mut impl FnMut(Affine, u32)) {
    for c in &n.children {
        let m = c.props.transform.then(m);
        match c.kind {
            NodeKind::Shape(s) => put(m, s),
            _ if depth < 4 => under(c, &m, depth + 1, put),
            _ => {}
        }
    }
}

fn fill_one(pack: &Pack, one: &str, all: &mut Option<HashMap<u64, (usize, usize)>>, out: &mut String) -> Result<(), String> {
    let wrong = || format!("a reference that cannot be read: {{{one}}}");
    let mut w = one.split(' ');
    let (at, code, range) = (w.next().ok_or_else(wrong)?, w.next().ok_or_else(wrong)?, w.next().ok_or_else(wrong)?);
    let two = |s: &str, by: char| s.split_once(by).and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
    let (s, p) = two(at, '.').ok_or_else(wrong)?;
    let code = u64::from_str_radix(code, 16).map_err(|_| wrong())?;
    let m = match w.next().and_then(|m| m.strip_prefix('*')) {
        Some(m) => {
            let v: Vec<f32> = m.split(',').filter_map(|x| x.parse().ok()).collect();
            Affine(v.try_into().map_err(|_| wrong())?)
        }
        None => Affine::IDENTITY,
    };
    let mut path = pack.shapes.get(s).and_then(|x| x.paths.get(p)).filter(|x| sum(x) == code);
    if path.is_none() {
        let all = all.get_or_insert_with(|| {
            let mut t = HashMap::new();
            for (s, x) in pack.shapes.iter().enumerate() {
                for (p, x) in x.paths.iter().enumerate() {
                    t.entry(sum(x)).or_insert((s, p));
                }
            }
            t
        });
        path = all.get(&code).map(|&(s, p)| &pack.shapes[s].paths[p]);
    }
    let cmds = base_cmds(path.ok_or("draws with a shape this base pack does not have")?, &m);
    // a part of one stroke
    if let Some((k, r)) = range.split_once('@') {
        let (r, off) = r.split_once('+').unwrap_or((r, "0,0,0,0"));
        let c = k.parse::<usize>().ok().and_then(|k| cmds.get(k)).filter(|c| c.key().is_some()).ok_or_else(wrong)?;
        let (a, b) = r.split_once(':').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))).ok_or_else(wrong)?;
        let off: Vec<i32> = off.split(',').filter_map(|x| x.parse().ok()).collect();
        let (q, e) = part(c, a, b);
        let [i, j, k, l] = off[..] else { return Err(wrong()) };
        write_cmd(out, &Cmd { verb: c.verb, from: [0; 2], ctrl: [q[0] + i, q[1] + j], to: [e[0] + k, e[1] + l] });
        return Ok(());
    }
    let back = range.contains('~');
    let (a, b) = two(range, if back { '~' } else { '-' }).ok_or_else(wrong)?;
    if a.max(b) >= cmds.len() || (a > b && !back) || (a < b && back) {
        return Err(wrong());
    }
    if !back {
        cmds[a..=b].iter().for_each(|c| write_cmd(out, c));
    } else {
        cmds[b..=a].iter().rev().for_each(|c| write_cmd(out, &c.flipped()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use uki_format::{Art, PackHeader, Path};

    fn base() -> Pack {
        let mut p = Path::default();
        p.move_to(1.0, 2.0);
        p.quad_to(3.05, 4.0, 5.0, -6.15);
        p.line_to(7.0, 8.0);
        p.quad_to(9.0, 9.0, 1.5, 2.25);
        p.close();
        Pack { id: "b".into(), shapes: vec![Art::default(), Art { paths: vec![p], ..Default::default() }], ..Default::default() }
    }

    fn addon(d: &[&str]) -> AddOn {
        let svg: String = d.iter().map(|d| format!("<path id=\"fill1\" d=\"{d}\"/>\n")).collect();
        AddOn { header: PackHeader { id: "a".into(), ..Default::default() }, files: BTreeMap::from([("x.svg".to_string(), format!("<svg>{svg}</svg>").into_bytes())]) }
    }

    #[test]
    fn round_trip() {
        let pack = base();
        let whole = "M1 2Q3.05 4 5 -6.15L7 8Q9 9 1.5 2.25Z";
        // whole; own start and end around a part; backwards; nothing of the base's; a command form left alone
        let a = addon(&[whole, "M0 0L5 -6.15L7 8Q9 9 1.5 2.25L0 1Z", "M1.5 2.25Q9 9 7 8L5 -6.15Q3.05 4 1 2Z", "M0 0L1 1L2 0Z", "M0 0L5 -6.15L7 8", "m1 2l3 4", "M0 0L5 -6.15Q3.05 4 1 2"]);
        let mut r = a.clone();
        let n = r.take_refs(&pack, 2);
        let text = String::from_utf8(r.files["x.svg"].clone()).unwrap();
        assert_eq!((n.refs, n.taken), (5, 10), "{text}");
        assert!(!text.contains("3.05") && !text.contains("9 9") && text.contains("m1 2l3 4"), "{text}");
        assert_eq!(r.fill_refs(&pack), Vec::<String>::new());
        assert_eq!(r, a);
        // a file that draws with the base's shape: a part of its line and a curve a hundredth off are the base's too, a curve
        // that is not on it stays the file's own
        let a = addon(&[whole, "M3.03 0.96Q3.75 -1.08 5 -6.15L6 1", "M1 2Q3.06 4 5 -6.15C1 1 2 2 3 3"]);
        let mut r = a.clone();
        let n = r.take_refs(&pack, 2);
        let text = String::from_utf8(r.files["x.svg"].clone()).unwrap();
        assert!(text.contains("@") && !text.contains("3.06") && text.contains("C1 1 2 2 3 3") && text.contains("M3.03 0.96Q3.75 -1.08 5 -6.15") && n.own == 2, "{n:?} {text}");
        assert_eq!(r.fill_refs(&pack), Vec::<String>::new());
        assert_eq!(r, a);
        let a = addon(&[whole]);
        // another numbering finds the shape by its checksum; a pack without it refuses the file
        let mut r = a.clone();
        r.take_refs(&pack, 2);
        let mut moved = r.clone();
        let mut other = base();
        other.shapes.insert(0, Art::default());
        assert!(moved.fill_refs(&other).is_empty());
        assert_eq!(moved, a);
        assert_eq!(r.fill_refs(&Pack::default()).len(), 1);
        assert!(!r.files.contains_key("x.svg"));
    }
}
