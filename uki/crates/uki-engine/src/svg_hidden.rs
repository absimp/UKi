//! Keeps lines out of SVG pictures where the edges of shapes meet.
//!
//! Browsers smooth the edge of every shape on its own. Where a jacket sleeve lies over a shirt sleeve with the same
//! outline, or two pieces of one jacket meet, some of what is below then shows through as a line. Three remedies:
//! - a fully covered shape is switched off (`display="none"`, it stays in the file);
//! - a shape covered in part, whose edge lies at the edge of what covers it, is cut back to its visible part and a
//!   little more (`clip-path`), so the cut itself lies under the shapes above;
//! - where shapes of one colour meet, with nothing else to see there, a patch of that colour goes under the upper one.
//!
//! In a picture of layers, each can be shown without the others: shapes are switched off and cut only for what covers
//! them in their own layer, and where pieces of one item in several layers meet, the patch opens the upper one's layer.
//!
//! Found by point samples, without smoothing.
use std::fmt::Write;
use std::collections::HashMap;
use std::ops::Range;

use uki_format::{Affine, Path, Verb};

/// Closed or open runs of points, in output pixels.
pub(super) type Lines = Vec<Vec<[f32; 2]>>;

/// Samples per output pixel, along each side.
const SAMPLES: f32 = 4.0;
/// Side of the squares that cuts and patches are made of, in output pixels.
const CELL: f32 = 2.0;
/// Most samples along one side of the picture.
const MAX_SIDE: f32 = 8192.0;

pub(super) fn flatten(p: &Path, m: &Affine) -> Lines {
    let mut out: Lines = Vec::new();
    let mut i = 0;
    let mut next = || {
        let (x, y) = m.apply(p.points[i], p.points[i + 1]);
        i += 2;
        [x, y]
    };
    for v in &p.verbs {
        match v {
            Verb::Move => out.push(vec![next()]),
            Verb::Line => {
                let q = next();
                if let Some(l) = out.last_mut() {
                    l.push(q);
                }
            }
            Verb::Quad => {
                let (c, e) = (next(), next());
                let Some(l) = out.last_mut() else { continue };
                let s = l[l.len() - 1];
                let len = (c[0] - s[0]).hypot(c[1] - s[1]) + (e[0] - c[0]).hypot(e[1] - c[1]);
                let n = (len / 2.0).ceil().clamp(4.0, 32.0);
                for k in 1..=n as u32 {
                    let t = k as f32 / n;
                    let u = 1.0 - t;
                    l.push([0, 1].map(|a| u * u * s[a] + 2.0 * u * t * c[a] + t * t * e[a]));
                }
            }
            Verb::Close => {
                if let Some(l) = out.last_mut() {
                    let s = l[0];
                    l.push(s);
                }
            }
        }
    }
    out
}

struct Piece {
    lines: Lines,
    /// outline width in output pixels; None = filled (even-odd)
    stroke: Option<f32>,
    /// covers what lies below it
    solid: bool,
    /// its one colour as in `fill="..."`, when solid
    color: Option<String>,
    clip: Option<usize>,
    layer: usize,
}

struct ClipShape {
    parent: Option<usize>,
    /// the first shape inside
    first: usize,
    paths: Vec<Lines>,
}

/// Shapes in the order they are written, each marked in the text by `mark`.
#[derive(Default)]
pub(super) struct Hidden {
    pieces: Vec<Piece>,
    clips: Vec<ClipShape>,
    /// the clip the next shapes are in
    pub clip: Option<usize>,
    /// inside a blended or see-through group: its shapes cover nothing
    pub blended: bool,
    /// the layers begun: whose item each shows, None = not in the normal picture
    layers: Vec<Option<String>>,
}

/// What `Hidden` found, to be put into the text.
pub(super) struct Plan {
    fates: Vec<Fate>,
    /// text to put under a shape
    under: HashMap<usize, String>,
    /// text to put under everything in a clip
    outside: HashMap<usize, String>,
    /// text to put at the start of a layer
    pub starts: HashMap<usize, String>,
}

/// One bit per sample.
struct Bits {
    words: usize,
    rows: usize,
    bits: Vec<u64>,
    /// rows that can hold samples
    used: Range<usize>,
    /// words of those rows that can hold samples
    cols: Range<usize>,
}

impl Bits {
    fn new(width: usize, rows: usize) -> Bits {
        let words = width.div_ceil(64);
        Bits { words, rows, bits: vec![0; words * rows], used: 0..0, cols: 0..0 }
    }

    fn clear(&mut self) {
        for y in self.used.clone() {
            self.bits[y * self.words..][self.cols.clone()].fill(0);
        }
        self.used = 0..0;
        self.cols = 0..0;
    }

    fn uses(&mut self, r: &Range<usize>) {
        if !r.is_empty() {
            self.used = if self.used.is_empty() { r.clone() } else { self.used.start.min(r.start)..self.used.end.max(r.end) };
        }
    }

    fn uses_cols(&mut self, r: &Range<usize>) {
        if !r.is_empty() {
            self.cols = if self.cols.is_empty() { r.clone() } else { self.cols.start.min(r.start)..self.cols.end.max(r.end) };
        }
    }

    fn row(&self, y: usize) -> &[u64] {
        &self.bits[y * self.words..][..self.words]
    }

    fn set(&mut self, row: usize, from: usize, to: usize) {
        let r = &mut self.bits[row * self.words..][..self.words];
        let mut x = from;
        while x < to {
            let end = ((x / 64 + 1) * 64).min(to);
            let n = end - x;
            r[x / 64] |= (if n == 64 { u64::MAX } else { (1 << n) - 1 }) << (x % 64);
            x = end;
        }
    }

    /// Samples from `a` to `b` (sample units) in a row; a sample counts when its middle lies inside.
    fn span(&mut self, row: usize, a: f32, b: f32) {
        let max = (self.words * 64) as f32;
        let (a, b) = ((a - 0.5).ceil().clamp(0.0, max), (b - 0.5).ceil().clamp(0.0, max));
        if a < b {
            self.uses_cols(&(a as usize / 64..(b as usize).div_ceil(64)));
            self.set(row, a as usize, b as usize);
        }
    }

    fn rows_of(&self, y0: f32, y1: f32) -> Range<usize> {
        let f = |y: f32| (y - 0.5).ceil().clamp(0.0, self.rows as f32) as usize;
        f(y0)..f(y1)
    }

    /// Adds a path (even-odd by itself). `cross`: room for the crossings per row, kept between calls.
    fn fill(&mut self, lines: &Lines, s: f32, cross: &mut Vec<Vec<f32>>) {
        let (y0, y1) = lines.iter().flatten().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        let rows = self.rows_of(y0 * s, y1 * s);
        if rows.is_empty() {
            return;
        }
        self.uses(&rows);
        if cross.len() < rows.len() {
            cross.resize_with(rows.len(), Vec::new);
        }
        for l in lines {
            for k in 0..l.len() {
                let (a, b) = (l[k], l[(k + 1) % l.len()]);
                let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
                let (ax, ay, bx, by) = (a[0] * s, a[1] * s, b[0] * s, b[1] * s);
                for y in self.rows_of(ay, by) {
                    cross[y - rows.start].push(ax + (bx - ax) * (y as f32 + 0.5 - ay) / (by - ay));
                }
            }
        }
        for (y, c) in cross[..rows.len()].iter_mut().enumerate() {
            c.sort_by(f32::total_cmp);
            for p in c.chunks_exact(2) {
                self.span(rows.start + y, p[0], p[1]);
            }
            c.clear();
        }
    }

    /// Every line of an outline with round ends.
    fn stroke(&mut self, lines: &Lines, width: f32, s: f32) {
        let r = width * s / 2.0;
        for l in lines {
            for k in 0..l.len().max(2) - 1 {
                let (a, b) = (l[k], l[(k + 1).min(l.len() - 1)]);
                let (ax, ay, bx, by) = (a[0] * s, a[1] * s, b[0] * s, b[1] * s);
                let (dx, dy) = (bx - ax, by - ay);
                let len = dx.hypot(dy);
                let rows = self.rows_of(ay.min(by) - r, ay.max(by) + r);
                self.uses(&rows);
                for y in rows {
                    let yy = y as f32 + 0.5;
                    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                    let mut add = |x0: f32, x1: f32| {
                        lo = lo.min(x0);
                        hi = hi.max(x1);
                    };
                    for (cx, cy) in [(ax, ay), (bx, by)] {
                        let h = r * r - (yy - cy) * (yy - cy);
                        if h > 0.0 {
                            add(cx - h.sqrt(), cx + h.sqrt());
                        }
                    }
                    if len > 1e-3 {
                        let (nx, ny) = (-dy / len * r, dx / len * r);
                        let q = [[ax + nx, ay + ny], [bx + nx, by + ny], [bx - nx, by - ny], [ax - nx, ay - ny]];
                        for i in 0..4 {
                            let (p, t) = (q[i], q[(i + 1) % 4]);
                            if (p[1] <= yy) != (t[1] <= yy) {
                                let x = p[0] + (t[0] - p[0]) * (yy - p[1]) / (t[1] - p[1]);
                                add(x, x);
                            }
                        }
                    }
                    self.span(y, lo, hi);
                }
            }
        }
    }

    fn and(&mut self, o: &Bits) {
        for y in self.used.clone() {
            self.bits[y * self.words..][self.cols.clone()].iter_mut().zip(&o.row(y)[self.cols.clone()]).for_each(|(a, b)| *a &= b);
        }
    }

    fn or(&mut self, o: &Bits) {
        for y in o.used.clone() {
            self.bits[y * self.words..][o.cols.clone()].iter_mut().zip(&o.row(y)[o.cols.clone()]).for_each(|(a, b)| *a |= b);
        }
        self.uses(&o.used);
        self.uses_cols(&o.cols);
    }

    fn any(&self) -> bool {
        self.used.clone().any(|y| self.row(y)[self.cols.clone()].iter().any(|b| *b != 0))
    }

    /// The samples of this outside `cover`, without single ones (rounding along a shared edge): each stands for the
    /// 2x2 samples right and below it. Written to `out`; false when nothing is left.
    fn shown(&self, cover: &Bits, out: &mut Bits) -> bool {
        let w = self.words;
        let free = |i: usize| self.bits[i] & !cover.bits[i];
        out.clear();
        out.uses(&self.used);
        out.uses_cols(&self.cols);
        let mut any = false;
        for y in self.used.start..self.used.end.min(self.rows - 1) {
            for x in self.cols.clone() {
                let i = y * w + x;
                let both = free(i) & free(i + w);
                if both == 0 {
                    continue;
                }
                let right = if x + 1 < w { free(i + 1) & free(i + 1 + w) } else { 0 };
                out.bits[i] = both & (both >> 1 | right << 63);
                any |= out.bits[i] != 0;
            }
        }
        any
    }

    /// Every sample of the 2x2 samples `shown` found.
    fn whole(&mut self) {
        let w = self.words;
        let to = (self.used.end + 1).min(self.rows);
        self.uses(&(self.used.start..to));
        self.uses_cols(&(self.cols.start..(self.cols.end + 1).min(w)));
        for y in self.used.clone().rev() {
            for x in self.cols.clone().rev() {
                let i = y * w + x;
                let up = if y > self.used.start { self.bits[i - w] } else { 0 };
                let mut b = self.bits[i] | up;
                b |= b << 1;
                if x > 0 {
                    let left = self.bits[i - 1] | if y > self.used.start { self.bits[i - 1 - w] } else { 0 };
                    b |= left >> 63;
                }
                self.bits[i] = b;
            }
        }
    }

    /// Whether this ends under `cover` less than a pixel from where `cover` ends too.
    fn shares_edge(&self, cover: &Bits) -> bool {
        let w = self.words;
        let mut n = 0;
        for y in self.used.clone() {
            for x in self.cols.clone() {
                let i = y * w + x;
                let under = self.bits[i] & cover.bits[i];
                if under == 0 {
                    continue;
                }
                let open = |i: usize| !(self.bits[i] | cover.bits[i]);
                let (here, before, after) = (open(i), if x > 0 { open(i - 1) } else { 0 }, if x + 1 < w { open(i + 1) } else { 0 });
                let mut near = 0;
                for d in 1..=SAMPLES as usize {
                    near |= here << d | before >> (64 - d) | here >> d | after << (64 - d);
                    if y >= d {
                        near |= open(i - d * w);
                    }
                    if y + d < self.rows {
                        near |= open(i + d * w);
                    }
                }
                n += (under & near).count_ones();
                if n > SAMPLES as u32 {
                    return true;
                }
            }
        }
        false
    }

    /// Whether this fills a square of `k` samples on the grid of `squares`.
    fn fills(&self, gx: usize, gy: usize, k: usize) -> bool {
        let (x, y) = ((gx - 1) * k, (gy - 1) * k);
        y + k <= self.rows && x + k <= self.words * 64 && (y..y + k).all(|y| (x..x + k).all(|x| self.row(y)[x / 64] >> (x % 64) & 1 != 0))
    }

    /// Which squares of `k` samples hold samples of this, on a grid that starts one square outside the picture.
    fn squares(&self, k: usize) -> Squares {
        let (gw, gh) = (self.words * 64 / k + 3, self.rows / k + 3);
        let mut on = vec![false; gw * gh];
        for g in self.square_numbers(k) {
            on[g] = true;
        }
        let area = (self.cols.start * 64 / k + 1..(self.cols.end * 64).div_ceil(k) + 1, self.used.start / k + 1..self.used.end.div_ceil(k) + 1);
        Squares { on, gw, gh, area: (area.0.start..area.0.end.min(gw), area.1.start..area.1.end.min(gh)) }
    }

    /// The numbers of those squares.
    fn square_numbers(&self, k: usize) -> Vec<usize> {
        let gw = self.words * 64 / k + 3;
        let mut out = Vec::new();
        let mut row = vec![false; gw];
        for gy in self.used.start / k..self.used.end.div_ceil(k) {
            row.fill(false);
            for y in (gy * k).max(self.used.start)..((gy + 1) * k).min(self.used.end) {
                for_squares(self.row(y), self.cols.clone(), k, |x| row[x + 1] = true);
            }
            out.extend((0..gw).filter(|&x| row[x]).map(|x| (gy + 1) * gw + x));
        }
        out
    }
}

/// Every square column with samples in this row.
fn for_squares(row: &[u64], cols: Range<usize>, k: usize, mut f: impl FnMut(usize)) {
    for w in cols {
        let mut b = row[w];
        while b != 0 {
            let x = (w * 64 + b.trailing_zeros() as usize) / k;
            f(x);
            // on to the next square
            let end = (x + 1) * k - w * 64;
            b = if end < 64 { b >> end << end } else { 0 };
        }
    }
}

struct Squares {
    on: Vec<bool>,
    gw: usize,
    gh: usize,
    /// columns and rows that can hold some
    area: (Range<usize>, Range<usize>),
}

impl Squares {
    /// With the squares around each.
    fn grown(&self) -> Squares {
        let mut on = vec![false; self.on.len()];
        for y in self.area.1.clone() {
            for x in self.area.0.clone().filter(|x| self.on[y * self.gw + x]) {
                for yy in y.saturating_sub(1)..(y + 2).min(self.gh) {
                    on[yy * self.gw + x.saturating_sub(1)..yy * self.gw + (x + 2).min(self.gw)].fill(true);
                }
            }
        }
        let more = |r: &Range<usize>, max: usize| r.start.saturating_sub(1)..(r.end + 1).min(max);
        Squares { on, gw: self.gw, gh: self.gh, area: (more(&self.area.0, self.gw), more(&self.area.1, self.gh)) }
    }

    /// Their outline as path data; `side_px` = a square's side in output pixels.
    fn outline(&self, side_px: f32) -> String {
        let Squares { on, gw, gh, area } = self;
        let (gw, gh) = (*gw, *gh);
        // one path around them, with no lines between neighbours: each side goes with the square on its right
        let at = |x: usize, y: usize| x < gw && y < gh && on[y * gw + x];
        let mut from: std::collections::BTreeMap<(usize, usize), Vec<(usize, usize)>> = Default::default();
        for y in area.1.clone() {
            for x in area.0.clone() {
                if !at(x, y) {
                    continue;
                }
                let mut side = |a, b| from.entry(a).or_default().push(b);
                if y == 0 || !at(x, y - 1) {
                    side((x, y), (x + 1, y));
                }
                if !at(x + 1, y) {
                    side((x + 1, y), (x + 1, y + 1));
                }
                if !at(x, y + 1) {
                    side((x + 1, y + 1), (x, y + 1));
                }
                if x == 0 || !at(x - 1, y) {
                    side((x, y + 1), (x, y));
                }
            }
        }
        let mut d = String::new();
        let px = |v: usize| ((v as f32 - 1.0) * side_px * 100.0).round() / 100.0;
        while let Some((&start, _)) = from.first_key_value() {
            let _ = write!(d, "M{} {}", px(start.0), px(start.1));
            let (mut p, mut horizontal) = (start, true);
            while let Some(next) = from.get_mut(&p) {
                let q = next.pop().unwrap();
                if next.is_empty() {
                    from.remove(&p);
                }
                // a corner: write the point the line so far ends at
                if (q.1 == p.1) != horizontal {
                    let _ = if horizontal { write!(d, "H{}", px(p.0)) } else { write!(d, "V{}", px(p.1)) };
                    horizontal = !horizontal;
                }
                p = q;
            }
            d.push('Z');
        }
        d
    }
}

/// What shows in a square, found from the top down; numbers are shapes.
#[derive(Clone, Copy)]
enum Square {
    Free,
    One(usize),
    /// several shapes of one colour, the highest and the lowest one
    Joint(usize, usize),
    Mixed,
}

/// What a patch goes under.
#[derive(PartialEq, Eq, Hash)]
enum Place {
    Shape(usize),
    Clip(usize),
    Layer(usize),
}

/// What becomes of a shape.
#[derive(Clone)]
enum Fate {
    Keep,
    Hide,
    /// draw only inside this path
    Cut(String),
}

impl Hidden {
    /// The text to put before the next shape's element; `Plan::apply` replaces it. `fill`: its fill attributes.
    pub fn mark(&mut self, lines: Lines, stroke: Option<f32>, solid: bool, fill: &str) -> String {
        let solid = solid && !self.blended;
        let color = fill.split('"').nth(1).filter(|c| solid && c.starts_with('#')).map(String::from);
        self.pieces.push(Piece { lines, stroke, solid, color, clip: self.clip, layer: self.layers.len().max(1) - 1 });
        format!("\u{1}{}\u{2}", self.pieces.len() - 1)
    }

    /// The next shapes are a layer of their own (see `layers`).
    pub fn begin_layer(&mut self, owner: Option<String>) {
        self.layers.push(owner);
    }

    /// The text to put before the group of the current clip, when that is in no other.
    pub fn mark_clip(&self) -> String {
        match self.clip {
            Some(c) if self.clips[c].parent.is_none() => format!("\u{1}c{c}\u{2}"),
            _ => String::new(),
        }
    }

    /// Adds a clip inside the current one and makes it the current one; gives back the one before.
    pub fn push_clip(&mut self, paths: Vec<Lines>) -> Option<usize> {
        self.clips.push(ClipShape { parent: self.clip, first: self.pieces.len(), paths });
        self.clip.replace(self.clips.len() - 1)
    }

    /// What to change in a picture of this size.
    pub fn plan(&self, width: u32, height: u32) -> Plan {
        let s = SAMPLES.min(MAX_SIDE / width.max(height).max(1) as f32);
        let (w, h) = ((width as f32 * s).ceil() as usize, (height as f32 * s).ceil() as usize);
        let k = (CELL * s).ceil().max(1.0) as usize;
        let mut cross = Vec::new();
        // clips, each within its parent (parents come first)
        let mut clips: Vec<Bits> = Vec::with_capacity(self.clips.len());
        for c in &self.clips {
            let mut b = Bits::new(w, h);
            for p in &c.paths {
                b.fill(p, s, &mut cross);
            }
            if let Some(p) = c.parent {
                b.and(&clips[p]);
            }
            clips.push(b);
        }
        let layered = !self.layers.is_empty();
        // covered by the shapes above in the same layer; in all layers
        let (mut cover, mut all) = (Bits::new(w, h), Bits::new(if layered { w } else { 0 }, h));
        let (mut b, mut shown) = (Bits::new(w, h), Bits::new(w, h));
        let side = k as f32 / s;
        let grid = cover.squares(k);
        let mut squares = vec![Square::Free; grid.on.len()];
        let mut out = vec![Fate::Keep; self.pieces.len()];
        for (i, p) in self.pieces.iter().enumerate().rev() {
            if self.pieces.get(i + 1).is_some_and(|above| above.layer != p.layer) {
                cover.clear();
            }
            b.clear();
            match p.stroke {
                Some(width) => b.stroke(&p.lines, width, s),
                None => b.fill(&p.lines, s, &mut cross),
            }
            if let Some(c) = p.clip {
                b.and(&clips[c]);
            }
            // (a shape outside the picture is left alone)
            if !b.any() {
                continue;
            }
            if !b.shown(&cover, &mut shown) {
                out[i] = Fate::Hide;
                continue;
            }
            if b.shares_edge(&cover) {
                out[i] = Fate::Cut(shown.squares(k).grown().outline(side));
            }
            let in_picture = !layered || self.layers[p.layer].is_some();
            // what shows in each square
            if in_picture && (!layered || b.shown(&all, &mut shown)) {
                shown.whole();
                for g in shown.square_numbers(k) {
                    squares[g] = match squares[g] {
                        Square::Free => Square::One(i),
                        Square::One(top) | Square::Joint(top, _) if self.alike(top, i) => Square::Joint(top, i),
                        _ => Square::Mixed,
                    };
                }
            }
            if p.solid {
                cover.or(&b);
                if layered && in_picture {
                    all.or(&b);
                }
            }
        }
        let all = if layered { &all } else { &cover };
        // squares per shape or layer to put them under, with their colour
        let mut patches: HashMap<Place, Vec<(usize, Squares)>> = HashMap::new();
        for g in 0..squares.len() {
            if let Some((top, low)) = self.joint(&squares, g, grid.gw) {
                if all.fills(g % grid.gw, g / grid.gw, k) {
                    let t = &self.pieces[top];
                    // (inside the upper shape's clip, a patch would end as softly as the shape)
                    let outer = std::iter::successors(t.clip, |c| self.clips[*c].parent).last();
                    let at = match outer {
                        _ if t.layer != self.pieces[low].layer => Place::Layer(t.layer),
                        Some(c) if self.clips[c].first > low => Place::Clip(c),
                        _ => Place::Shape(top),
                    };
                    let list = patches.entry(at).or_default();
                    let n = list.iter().position(|(i, _)| self.pieces[*i].color == t.color).unwrap_or_else(|| {
                        list.push((top, Squares { on: vec![false; grid.on.len()], gw: grid.gw, gh: grid.gh, area: (0..grid.gw, 0..grid.gh) }));
                        list.len() - 1
                    });
                    list[n].1.on[g] = true;
                }
            }
        }
        let mut plan = Plan { fates: out, under: HashMap::new(), outside: HashMap::new(), starts: HashMap::new() };
        for (at, list) in patches {
            let text = list.iter().map(|(p, q)| format!("<path fill=\"{}\" d=\"{}\"/>\n", self.pieces[*p].color.as_deref().unwrap_or("none"), q.outline(side))).collect();
            match at {
                Place::Shape(i) => plan.under.insert(i, text),
                Place::Clip(i) => plan.outside.insert(i, text),
                Place::Layer(i) => plan.starts.insert(i, text),
            };
        }
        plan
    }

    /// The highest and the lowest shape that meet in a square of one colour or at its edge (soft edges reach into the
    /// next square).
    fn joint(&self, squares: &[Square], g: usize, gw: usize) -> Option<(usize, usize)> {
        let ends = |q: Square| match q {
            Square::One(i) => Some((i, i)),
            Square::Joint(top, low) => Some((top, low)),
            _ => None,
        };
        let (mut top, mut low) = ends(squares[g])?;
        for by in [1, gw - 1, gw, gw + 1] {
            for n in [g.checked_sub(by), g.checked_add(by)].into_iter().flatten() {
                if let Some((t, l)) = squares.get(n).and_then(|q| ends(*q)).filter(|(t, _)| self.alike(top, *t)) {
                    (top, low) = (top.max(t), low.min(l));
                }
            }
        }
        (top != low).then_some((top, low))
    }

    /// Whether a patch may join these two: one colour, and always seen together.
    fn alike(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.pieces[a], &self.pieces[b]);
        a.color.is_some() && a.color == b.color && (a.layer == b.layer || self.layers[a.layer] == self.layers[b.layer])
    }
}

impl Plan {
    /// The text with every mark replaced by what becomes of its shape. `clip` stores a clip path and gives its id.
    pub fn apply(&self, text: &str, mut clip: impl FnMut(&str) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        for (i, part) in text.split('\u{1}').enumerate() {
            match part.split_once('\u{2}') {
                Some((n, rest)) if i > 0 => {
                    if let Some(c) = n.strip_prefix('c') {
                        if let Some(patch) = c.parse().ok().and_then(|c: usize| self.outside.get(&c)) {
                            out.push_str(patch);
                        }
                        out.push_str(rest);
                        continue;
                    }
                    let n: usize = n.parse().unwrap_or(usize::MAX);
                    if let Some(patch) = self.under.get(&n) {
                        out.push_str(patch);
                    }
                    // the attributes go behind the element's name
                    let (name, rest) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
                    out.push_str(name);
                    match self.fates.get(n) {
                        Some(Fate::Hide) => out.push_str(" display=\"none\""),
                        Some(Fate::Cut(d)) => {
                            let _ = write!(out, " clip-path=\"url(#{})\"", clip(d));
                        }
                        _ => {}
                    }
                    out.push_str(rest);
                }
                _ => out.push_str(part),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Lines {
        vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]
    }

    fn write(h: &mut Hidden, lines: Lines, fill: &str) -> String {
        let fill = format!("fill=\"{fill}\"");
        format!("{}<path {fill}/>\n", h.mark(lines, None, true, &fill))
    }

    #[test]
    fn covered_shapes_are_off_and_partly_covered_ones_cut() {
        let mut h = Hidden::default();
        // a shirt under a jacket with the same edge; skin that also shows below both
        let text = [
            write(&mut h, rect(10.0, 10.0, 30.0, 60.0), "#skin"),
            write(&mut h, rect(10.0, 10.0, 30.0, 40.0), "#shirt"),
            write(&mut h, rect(10.0, 10.0, 30.0, 40.0), "#jacket"),
        ]
        .concat();
        let mut cuts = Vec::new();
        let out = h.plan(80, 80).apply(&text, |d| {
            cuts.push(d.to_string());
            "v1".into()
        });
        assert_eq!(out, "<path clip-path=\"url(#v1)\" fill=\"#skin\"/>\n<path display=\"none\" fill=\"#shirt\"/>\n<path fill=\"#jacket\"/>\n");
        assert_eq!(cuts, ["M8 38H32V62H8Z"]);
    }

    #[test]
    fn pieces_of_one_colour_get_a_patch_where_they_meet() {
        let mut h = Hidden::default();
        let text = [
            write(&mut h, rect(0.0, 0.0, 40.0, 40.0), "#skin"),
            write(&mut h, rect(0.0, 0.0, 40.0, 20.5), "#cloth"),
            write(&mut h, rect(0.0, 20.5, 40.0, 40.0), "#cloth"),
        ]
        .concat();
        let out = h.plan(40, 40).apply(&text, |_| "v1".into());
        let patch = out.find("<path fill=\"#cloth\" d=\"").expect("a patch");
        assert!(patch > out.find("#cloth").unwrap() && patch < out.rfind("#cloth").unwrap(), "{out}");
    }

    #[test]
    fn layers_keep_their_covered_shapes() {
        let patches = |owners: [&str; 2]| {
            let mut h = Hidden::default();
            let mut text = Vec::new();
            for (owner, r, fill) in [("", rect(0.0, 0.0, 40.0, 40.0), "#skin"), (owners[0], rect(0.0, 0.0, 40.0, 20.5), "#cloth"), (owners[1], rect(0.0, 20.5, 40.0, 40.0), "#cloth")] {
                h.begin_layer(Some(owner.into()));
                text.push(write(&mut h, r, fill));
            }
            let plan = h.plan(40, 40);
            for t in &text {
                let out = plan.apply(t, |_| panic!("cut"));
                assert!(!out.contains("display"), "{out}");
            }
            plan.starts.keys().copied().collect::<Vec<_>>()
        };
        // two layers of one item: the patch opens the upper one; of two items: none, either can be off
        assert_eq!(patches(["Jacket", "Jacket"]), [2]);
        assert!(patches(["Jacket", "Vest"]).is_empty());
    }
}
