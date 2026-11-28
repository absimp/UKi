//! DefineShape parsing. SWF stores edges with a fill style on each side; we stitch them back into
//! closed contours per fill style, and runs of connected edges per line style.

use std::collections::HashMap;

use crate::stream::Stream;
use crate::types::{Matrix, Rect, Rgba};

#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(Rgba),
    Gradient(Gradient),
    Bitmap { id: u16, matrix: Matrix, repeat: bool, smooth: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Radial,
    Focal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    /// Maps the gradient square (-16384..16384 twips) into shape space (twips).
    pub matrix: Matrix,
    /// (ratio 0..255, color)
    pub stops: Vec<(u8, Rgba)>,
    /// 0 = pad, 1 = reflect, 2 = repeat
    pub spread: u8,
    pub focal: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineStyle {
    /// Width in twips.
    pub width: u16,
    pub color: Rgba,
    pub fill: Option<Fill>,
    /// 0 round, 1 none, 2 square
    pub cap: u8,
    /// 0 round, 1 bevel, 2 miter
    pub join: u8,
    pub miter: f32,
    pub no_scale: bool,
}

/// Path command, coordinates in twips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(i32, i32),
    Line(i32, i32),
    /// control x/y, end x/y
    Quad(i32, i32, i32, i32),
}

#[derive(Clone, Debug)]
pub struct ShapeFill {
    pub fill: Fill,
    pub path: Vec<Seg>,
}

#[derive(Clone, Debug)]
pub struct ShapeStroke {
    pub style: LineStyle,
    pub path: Vec<Seg>,
}

/// One style group: fills are drawn before strokes.
#[derive(Clone, Debug, Default)]
pub struct ShapeLayer {
    pub fills: Vec<ShapeFill>,
    pub strokes: Vec<ShapeStroke>,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub id: u16,
    pub bounds: Rect,
    pub layers: Vec<ShapeLayer>,
}

#[derive(Clone, Copy)]
pub(crate) struct Edge {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) x1: i32,
    pub(crate) y1: i32,
    pub(crate) cx: i32,
    pub(crate) cy: i32,
    pub(crate) curved: bool,
}

impl Edge {
    fn reversed(&self) -> Edge {
        Edge { x0: self.x1, y0: self.y1, x1: self.x0, y1: self.y0, ..*self }
    }
    fn seg(&self) -> Seg {
        if self.curved {
            Seg::Quad(self.cx, self.cy, self.x1, self.y1)
        } else {
            Seg::Line(self.x1, self.y1)
        }
    }
}

pub(crate) struct LayerBuilder {
    fills: Vec<Fill>,
    lines: Vec<LineStyle>,
    fill_edges: HashMap<usize, Vec<Edge>>,
    line_edges: HashMap<usize, Vec<Edge>>,
}

impl LayerBuilder {
    pub(crate) fn new(fills: Vec<Fill>, lines: Vec<LineStyle>) -> Self {
        LayerBuilder { fills, lines, fill_edges: HashMap::new(), line_edges: HashMap::new() }
    }

    pub(crate) fn add(&mut self, e: Edge, fill0: usize, fill1: usize, line: usize) {
        // fill on the right side keeps direction; fill on the left side is reversed
        if fill1 > 0 {
            self.fill_edges.entry(fill1).or_default().push(e);
        }
        if fill0 > 0 {
            self.fill_edges.entry(fill0).or_default().push(e.reversed());
        }
        if line > 0 {
            self.line_edges.entry(line).or_default().push(e);
        }
    }

    pub(crate) fn build(self) -> ShapeLayer {
        let mut layer = ShapeLayer::default();
        let mut fill_ids: Vec<_> = self.fill_edges.keys().copied().collect();
        fill_ids.sort_unstable();
        for idx in fill_ids {
            let Some(fill) = self.fills.get(idx - 1) else { continue };
            let mut path = Vec::new();
            link_contours(&self.fill_edges[&idx], &mut path);
            layer.fills.push(ShapeFill { fill: fill.clone(), path });
        }
        let mut line_ids: Vec<_> = self.line_edges.keys().copied().collect();
        line_ids.sort_unstable();
        for idx in line_ids {
            let Some(style) = self.lines.get(idx - 1) else { continue };
            let mut path = Vec::new();
            let (mut cx, mut cy) = (i32::MIN, i32::MIN);
            for e in &self.line_edges[&idx] {
                if e.x0 != cx || e.y0 != cy {
                    path.push(Seg::Move(e.x0, e.y0));
                }
                path.push(e.seg());
                cx = e.x1;
                cy = e.y1;
            }
            layer.strokes.push(ShapeStroke { style: style.clone(), path });
        }
        layer
    }
}

fn link_contours(edges: &[Edge], path: &mut Vec<Seg>) {
    let mut by_start: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        by_start.entry((e.x0, e.y0)).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        let (sx, sy) = (edges[i].x0, edges[i].y0);
        path.push(Seg::Move(sx, sy));
        let mut cur = Some(i);
        while let Some(c) = cur {
            used[c] = true;
            let e = edges[c];
            path.push(e.seg());
            if e.x1 == sx && e.y1 == sy {
                break;
            }
            cur = by_start.get(&(e.x1, e.y1)).and_then(|next| next.iter().copied().find(|&n| !used[n]));
        }
    }
}

pub(crate) fn read_shape(s: &mut Stream, version: u8) -> Shape {
    let id = s.u16();
    let bounds = s.rect();
    if version == 4 {
        s.rect();
        s.u8();
    }
    let mut fills = read_fill_styles(s, version);
    let mut lines = read_line_styles(s, version);
    s.align();
    let mut fill_bits = s.ub(4);
    let mut line_bits = s.ub(4);
    let mut builder = LayerBuilder::new(fills, lines);
    let mut layers = Vec::new();
    let (mut x, mut y) = (0i32, 0i32);
    let (mut fill0, mut fill1, mut line) = (0usize, 0usize, 0usize);

    loop {
        if s.pos() >= s.len() {
            break;
        }
        let is_edge = s.flag();
        if !is_edge {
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
            }
            if fill0_flag {
                fill0 = s.ub(fill_bits) as usize;
            }
            if fill1_flag {
                fill1 = s.ub(fill_bits) as usize;
            }
            if line_flag {
                line = s.ub(line_bits) as usize;
            }
            if new_styles {
                layers.push(builder.build());
                fills = read_fill_styles(s, version);
                lines = read_line_styles(s, version);
                s.align();
                fill_bits = s.ub(4);
                line_bits = s.ub(4);
                builder = LayerBuilder::new(fills, lines);
                if !fill0_flag {
                    fill0 = 0;
                }
                if !fill1_flag {
                    fill1 = 0;
                }
                if !line_flag {
                    line = 0;
                }
            }
            continue;
        }
        let straight = s.flag();
        let nb = s.ub(4) + 2;
        let mut e = Edge { x0: x, y0: y, x1: 0, y1: 0, cx: 0, cy: 0, curved: false };
        if straight {
            let general = s.flag();
            let (mut dx, mut dy) = (0, 0);
            if general {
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
        builder.add(e, fill0, fill1, line);
    }
    layers.push(builder.build());
    layers.retain(|l| !l.fills.is_empty() || !l.strokes.is_empty());
    Shape { id, bounds, layers }
}

pub(crate) fn style_count(s: &mut Stream, version: u8) -> usize {
    let mut n = s.u8() as usize;
    if n == 0xFF && version >= 2 {
        n = s.u16() as usize;
    }
    n
}

fn read_fill_styles(s: &mut Stream, version: u8) -> Vec<Fill> {
    let n = style_count(s, version);
    (0..n).map(|_| read_fill(s, version)).collect()
}

pub(crate) fn read_fill(s: &mut Stream, version: u8) -> Fill {
    let kind = s.u8();
    match kind {
        0x00 => Fill::Solid(if version >= 3 { s.rgba() } else { s.rgb() }),
        0x10 | 0x12 | 0x13 => {
            let matrix = s.matrix();
            s.align();
            let spread = s.ub(2) as u8;
            let _interp = s.ub(2);
            let n = s.ub(4);
            let stops = (0..n)
                .map(|_| {
                    let ratio = s.u8();
                    let c = if version >= 3 { s.rgba() } else { s.rgb() };
                    (ratio, c)
                })
                .collect();
            let focal = if kind == 0x13 { s.fixed8() } else { 0.0 };
            let kind = match kind {
                0x10 => GradientKind::Linear,
                0x12 => GradientKind::Radial,
                _ => GradientKind::Focal,
            };
            Fill::Gradient(Gradient { kind, matrix, stops, spread, focal })
        }
        0x40..=0x43 => {
            let id = s.u16();
            let matrix = s.matrix();
            Fill::Bitmap { id, matrix, repeat: kind == 0x40 || kind == 0x42, smooth: kind < 0x42 }
        }
        _ => Fill::Solid(Rgba { r: 255, g: 0, b: 255, a: 255 }),
    }
}

fn read_line_styles(s: &mut Stream, version: u8) -> Vec<LineStyle> {
    let n = style_count(s, version);
    (0..n)
        .map(|_| {
            let width = s.u16();
            if version == 4 {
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
                let (color, fill) = if has_fill {
                    match read_fill(s, version) {
                        Fill::Solid(c) => (c, None),
                        f => (Rgba { r: 0, g: 0, b: 0, a: 255 }, Some(f)),
                    }
                } else {
                    (s.rgba(), None)
                };
                LineStyle { width, color, fill, cap, join, miter, no_scale: no_h || no_v }
            } else {
                let color = if version >= 3 { s.rgba() } else { s.rgb() };
                LineStyle { width, color, fill: None, cap: 0, join: 0, miter: 3.0, no_scale: false }
            }
        })
        .collect()
}
