//! DefineMorphShape / DefineMorphShape2: a pair of shapes (start, end) with the same edges in the same
//! order. A placement's ratio (0..65535) picks the blend; `Movie::resolve_morphs` turns every (morph,
//! ratio) in use into an ordinary shape character, so nothing downstream needs to know about morphs.

use crate::shape::{style_count, Edge, Fill, Gradient, GradientKind, LayerBuilder, LineStyle, Shape};
use crate::stream::Stream;
use crate::types::{Matrix, Rect, Rgba};

pub struct MorphShape {
    pub id: u16,
    bounds: (Rect, Rect),
    fills: Vec<(Fill, Fill)>,
    lines: Vec<(LineStyle, LineStyle)>,
    /// (start edge, end edge, fill0, fill1, line)
    edges: Vec<(Edge, Edge, usize, usize, usize)>,
}

enum Rec {
    Move,
    Style { fill0: Option<usize>, fill1: Option<usize>, line: Option<usize> },
    Edge(Edge),
}

fn read_records(s: &mut Stream) -> Vec<Rec> {
    s.align();
    let fill_bits = s.ub(4);
    let line_bits = s.ub(4);
    let mut out = Vec::new();
    let (mut x, mut y) = (0i32, 0i32);
    loop {
        if s.pos() >= s.len() {
            break;
        }
        if !s.flag() {
            let new_styles = s.flag();
            let line_flag = s.flag();
            let fill1_flag = s.flag();
            let fill0_flag = s.flag();
            let move_to = s.flag();
            if !new_styles && !line_flag && !fill1_flag && !fill0_flag && !move_to {
                break;
            }
            if move_to {
                let n = s.ub(5);
                x = s.sb(n);
                y = s.sb(n);
                out.push(Rec::Move);
            }
            let fill0 = fill0_flag.then(|| s.ub(fill_bits) as usize);
            let fill1 = fill1_flag.then(|| s.ub(fill_bits) as usize);
            let line = line_flag.then(|| s.ub(line_bits) as usize);
            if fill0.is_some() || fill1.is_some() || line.is_some() {
                out.push(Rec::Style { fill0, fill1, line });
            }
            continue;
        }
        let straight = s.flag();
        let nb = s.ub(4) + 2;
        let mut e = Edge { x0: x, y0: y, x1: 0, y1: 0, cx: 0, cy: 0, curved: false };
        if straight {
            let (mut dx, mut dy) = (0, 0);
            if s.flag() {
                dx = s.sb(nb);
                dy = s.sb(nb);
            } else if s.flag() {
                dy = s.sb(nb);
            } else {
                dx = s.sb(nb);
            }
            x += dx;
            y += dy;
        } else {
            let (cdx, cdy, adx, ady) = (s.sb(nb), s.sb(nb), s.sb(nb), s.sb(nb));
            e.cx = x + cdx;
            e.cy = y + cdy;
            x = e.cx + adx;
            y = e.cy + ady;
            e.curved = true;
        }
        e.x1 = x;
        e.y1 = y;
        out.push(Rec::Edge(e));
    }
    out
}

fn morph_fill(s: &mut Stream) -> (Fill, Fill) {
    let kind = s.u8();
    match kind {
        0x00 => (Fill::Solid(s.rgba()), Fill::Solid(s.rgba())),
        0x10 | 0x12 | 0x13 => {
            let (m0, m1) = (s.matrix(), s.matrix());
            let n = s.u8();
            let mut st0 = Vec::new();
            let mut st1 = Vec::new();
            for _ in 0..n {
                let r0 = s.u8();
                let c0 = s.rgba();
                let r1 = s.u8();
                let c1 = s.rgba();
                st0.push((r0, c0));
                st1.push((r1, c1));
            }
            let (f0, f1) = if kind == 0x13 { (s.fixed8(), s.fixed8()) } else { (0.0, 0.0) };
            let k = match kind {
                0x10 => GradientKind::Linear,
                0x12 => GradientKind::Radial,
                _ => GradientKind::Focal,
            };
            (
                Fill::Gradient(Gradient { kind: k, matrix: m0, stops: st0, spread: 0, focal: f0 }),
                Fill::Gradient(Gradient { kind: k, matrix: m1, stops: st1, spread: 0, focal: f1 }),
            )
        }
        0x40..=0x43 => {
            let id = s.u16();
            let (m0, m1) = (s.matrix(), s.matrix());
            let (repeat, smooth) = (kind == 0x40 || kind == 0x42, kind < 0x42);
            (Fill::Bitmap { id, matrix: m0, repeat, smooth }, Fill::Bitmap { id, matrix: m1, repeat, smooth })
        }
        _ => {
            let c = Fill::Solid(Rgba { r: 255, g: 0, b: 255, a: 255 });
            (c.clone(), c)
        }
    }
}

fn morph_line(s: &mut Stream, v2: bool) -> (LineStyle, LineStyle) {
    let (w0, w1) = (s.u16(), s.u16());
    if !v2 {
        let (c0, c1) = (s.rgba(), s.rgba());
        let mk = |width, color| LineStyle { width, color, fill: None, cap: 0, join: 0, miter: 3.0, no_scale: false };
        return (mk(w0, c0), mk(w1, c1));
    }
    s.align();
    let cap = s.ub(2) as u8;
    let join = s.ub(2) as u8;
    let has_fill = s.flag();
    let no_h = s.flag();
    let no_v = s.flag();
    s.flag();
    s.ub(5);
    s.flag();
    s.ub(2);
    let miter = if join == 2 { s.fixed8() } else { 3.0 };
    let no_scale = no_h || no_v;
    let black = Rgba { r: 0, g: 0, b: 0, a: 255 };
    if has_fill {
        let (f0, f1) = morph_fill(s);
        let mk = |width, f: Fill| match f {
            Fill::Solid(c) => LineStyle { width, color: c, fill: None, cap, join, miter, no_scale },
            f => LineStyle { width, color: black, fill: Some(f), cap, join, miter, no_scale },
        };
        (mk(w0, f0), mk(w1, f1))
    } else {
        let (c0, c1) = (s.rgba(), s.rgba());
        let mk = |width, color| LineStyle { width, color, fill: None, cap, join, miter, no_scale };
        (mk(w0, c0), mk(w1, c1))
    }
}

/// `tag` is the whole tag body (id first); `v2` for DefineMorphShape2 (tag 84)
pub(crate) fn read_morph(tag: &[u8], v2: bool) -> MorphShape {
    let mut s = Stream::new(tag);
    let id = s.u16();
    let b0 = s.rect();
    let b1 = s.rect();
    if v2 {
        s.rect();
        s.rect();
        s.u8();
    }
    let offset = s.u32() as usize;
    let end_edges_at = s.pos() + offset;
    let nf = style_count(&mut s, 2);
    let fills: Vec<_> = (0..nf).map(|_| morph_fill(&mut s)).collect();
    let nl = style_count(&mut s, 2);
    let lines: Vec<_> = (0..nl).map(|_| morph_line(&mut s, v2)).collect();
    let start = read_records(&mut s);
    s.seek(end_edges_at.min(tag.len()));
    let end = read_records(&mut s);

    let mut end_edges = end.into_iter().filter_map(|r| if let Rec::Edge(e) = r { Some(e) } else { None });
    let (mut f0, mut f1, mut ln) = (0usize, 0usize, 0usize);
    let mut edges = Vec::new();
    for r in start {
        match r {
            Rec::Move => {}
            Rec::Style { fill0, fill1, line } => {
                f0 = fill0.unwrap_or(f0);
                f1 = fill1.unwrap_or(f1);
                ln = line.unwrap_or(ln);
            }
            Rec::Edge(e0) => {
                let e1 = end_edges.next().unwrap_or(e0);
                edges.push((e0, e1, f0, f1, ln));
            }
        }
    }
    MorphShape { id, bounds: (b0, b1), fills, lines, edges }
}

fn lerp_i(a: i32, b: i32, t: f32) -> i32 {
    (a as f32 + (b - a) as f32 * t).round() as i32
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: lerp_u8(a.r, b.r, t), g: lerp_u8(a.g, b.g, t), b: lerp_u8(a.b, b.b, t), a: lerp_u8(a.a, b.a, t) }
}

fn lerp_matrix(a: &Matrix, b: &Matrix, t: f32) -> Matrix {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Matrix { a: l(a.a, b.a), b: l(a.b, b.b), c: l(a.c, b.c), d: l(a.d, b.d), tx: l(a.tx, b.tx), ty: l(a.ty, b.ty) }
}

fn lerp_fill(a: &Fill, b: &Fill, t: f32) -> Fill {
    match (a, b) {
        (Fill::Solid(x), Fill::Solid(y)) => Fill::Solid(lerp_rgba(*x, *y, t)),
        (Fill::Gradient(x), Fill::Gradient(y)) => Fill::Gradient(Gradient {
            kind: x.kind,
            matrix: lerp_matrix(&x.matrix, &y.matrix, t),
            stops: x.stops.iter().zip(&y.stops).map(|(p, q)| (lerp_u8(p.0, q.0, t), lerp_rgba(p.1, q.1, t))).collect(),
            spread: x.spread,
            focal: x.focal + (y.focal - x.focal) * t,
        }),
        (Fill::Bitmap { id, matrix: m0, repeat, smooth }, Fill::Bitmap { matrix: m1, .. }) => {
            Fill::Bitmap { id: *id, matrix: lerp_matrix(m0, m1, t), repeat: *repeat, smooth: *smooth }
        }
        _ => a.clone(),
    }
}

fn ctrl(e: &Edge) -> (i32, i32) {
    if e.curved {
        (e.cx, e.cy)
    } else {
        ((e.x0 + e.x1) / 2, (e.y0 + e.y1) / 2)
    }
}

impl MorphShape {
    /// the shape at `ratio` (0..=65535) as a plain shape with id `id`
    pub fn at(&self, ratio: u16, id: u16) -> Shape {
        let t = ratio as f32 / 65535.0;
        let fills = self.fills.iter().map(|(a, b)| lerp_fill(a, b, t)).collect();
        let lines = self
            .lines
            .iter()
            .map(|(a, b)| LineStyle {
                width: lerp_i(a.width as i32, b.width as i32, t).max(0) as u16,
                color: lerp_rgba(a.color, b.color, t),
                fill: match (&a.fill, &b.fill) {
                    (Some(x), Some(y)) => Some(lerp_fill(x, y, t)),
                    _ => a.fill.clone(),
                },
                ..a.clone()
            })
            .collect();
        let mut builder = LayerBuilder::new(fills, lines);
        for (a, b, f0, f1, ln) in &self.edges {
            let (ca, cb) = (ctrl(a), ctrl(b));
            let e = Edge {
                x0: lerp_i(a.x0, b.x0, t),
                y0: lerp_i(a.y0, b.y0, t),
                x1: lerp_i(a.x1, b.x1, t),
                y1: lerp_i(a.y1, b.y1, t),
                cx: lerp_i(ca.0, cb.0, t),
                cy: lerp_i(ca.1, cb.1, t),
                curved: a.curved || b.curved,
            };
            builder.add(e, *f0, *f1, *ln);
        }
        let (r0, r1) = self.bounds;
        let bounds = Rect {
            x_min: lerp_i(r0.x_min, r1.x_min, t),
            x_max: lerp_i(r0.x_max, r1.x_max, t),
            y_min: lerp_i(r0.y_min, r1.y_min, t),
            y_max: lerp_i(r0.y_max, r1.y_max, t),
        };
        Shape { id, bounds, layers: vec![builder.build()] }
    }
}
