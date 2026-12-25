//! Draw list: the picture as a flat list of drawing commands (fills, strokes, clips, blend layers) for a graphics
//! card or a game's own drawer. The same walk as the pixel drawer (draw.rs) and the SVG export (svg.rs); colours are
//! final (recolour, tint and opacity applied), transforms go from the path's own space to output pixels.
//!
//! Paths are referenced by (shape, path) into the pack (`Engine::pack().shapes[shape].paths[path]`), so a drawer can
//! turn each into triangles once and reuse them every frame. Every path is filled with the even-odd rule.
use uki_format::{Art, Group, Node, Paint, Rgba, Spread};

use super::*;

/// One drawing command. Clip and layer pushes nest, each closed by its pop.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    /// fill a path (even-odd)
    Fill { shape: u32, path: u32, transform: Affine, paint: DrawPaint },
    /// stroke a path: `width` in output pixels (0 = a one-pixel hairline), round caps and joins or butt and miter
    Stroke { shape: u32, path: u32, transform: Affine, width: f32, round: bool, paint: DrawPaint },
    /// from here to the matching `ClipPop`, draw only inside the union of these paths (each even-odd), and inside
    /// any clip already active
    ClipPush { paths: Vec<(u32, u32, Affine)> },
    ClipPop,
    /// from here to the matching `LayerPop`, draw into a new transparent layer, then put it on what is below with
    /// this blend mode and opacity
    LayerPush { blend: Blend, alpha: f32 },
    LayerPop,
}

/// Colours are straight (not premultiplied) RGBA with the opacity already in alpha.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawPaint {
    Solid([u8; 4]),
    /// gradient space -> output pixels; the gradient runs from x = -1 to x = 1
    Linear { transform: Affine, stops: Vec<(f32, [u8; 4])>, spread: Spread },
    /// gradient space -> output pixels; from the focal point (focal, 0) to the circle of radius 1 around (0, 0)
    Radial { transform: Affine, focal: f32, stops: Vec<(f32, [u8; 4])>, spread: Spread },
    /// a pack bitmap (`shapes[shape].images[image]`, premultiplied): bitmap pixels -> output pixels
    Image { shape: u32, image: u32, transform: Affine, repeat: bool, smooth: bool, alpha: f32 },
}

/// A picture as drawing commands.
#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub width: u32,
    pub height: u32,
    /// where the character's anchor landed (as `Image::origin`, before any trim)
    pub origin: (f32, f32),
    pub cmds: Vec<DrawCmd>,
}

impl Engine {
    /// The picture `render` would draw, as commands, on the frame `render` uses before trimming (a fixed canvas or
    /// focus: exactly that frame; otherwise the shapes' bounds plus padding, which `render` then trims to the visible
    /// pixels).
    pub fn draw_list(&self, ch: &Character, opt: &RenderOptions) -> DrawList {
        let tree = self.build(ch);
        let (w, h, world, root_placement, origin) = self.frame(&tree, opt);
        let mut out = DrawList { width: w, height: h, origin, cmds: Vec::new() };
        let mut rec = Recorder { engine: self, root: &tree, world: &world, out: &mut out.cmds, w: w as f32, h: h as f32, only: None };
        rec.node(&tree, &root_placement, &Tint::IDENTITY);
        out
    }

    /// `render`'s frame without supersampling: size, world matrices (output pixels), root placement, anchor.
    pub(crate) fn frame(&self, tree: &RigNode, opt: &RenderOptions) -> (u32, u32, HashMap<String, Affine>, Affine, (f32, f32)) {
        let r = tree.props.transform.0;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale, opt.scale));
        let mut world = HashMap::new();
        world_matrices(tree, "", &placement, &mut world);
        let (w, h, shift) = if let Some(f) = &opt.focus {
            let (parent, _) = f.node.rsplit_once('/').unwrap_or(("", &f.node));
            let parent_world = world_of(tree, parent).then(&tree.props.transform).then(&placement);
            let (nx, ny) = match find_node(tree, &f.node) {
                Some(n) => {
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    self.bounds(n, &parent_world, &mut b);
                    if b[0] <= b[2] { ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0) } else { n.props.transform.then(&parent_world).apply(0.0, 0.0) }
                }
                None => (0.0, 0.0),
            };
            let (cx, cy) = (nx + f.dx * opt.scale, ny + f.dy * opt.scale);
            let side = (f.size * opt.scale).round().max(1.0);
            (side as u32, side as u32, Affine::translate(side / 2.0 - cx, side / 2.0 - cy))
        } else if let Some(c) = opt.canvas {
            (c.width.max(1), c.height.max(1), Affine::translate(c.x, c.y))
        } else {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            self.bounds(tree, &placement, &mut b);
            if b[0] > b[2] {
                b = [0.0, 0.0, 1.0, 1.0];
            }
            let pad = opt.padding as f32;
            let w = (b[2].ceil() - b[0].floor() + pad * 2.0).max(1.0) as u32;
            let h = (b[3].ceil() - b[1].floor() + pad * 2.0).max(1.0) as u32;
            (w, h, Affine::translate(pad - b[0].floor(), pad - b[1].floor()))
        };
        for m in world.values_mut() {
            *m = m.then(&shift);
        }
        let root_placement = placement.then(&shift);
        let origin = root_placement.apply(r[4], r[5]);
        (w, h, world, root_placement, origin)
    }

    /// A picture from premultiplied RGBA pixels (as a graphics card gives them), trimmed like `render` when `trim` is
    /// Some(padding).
    pub fn image_from_premultiplied(&self, width: u32, height: u32, rgba: &[u8], origin: (f32, f32), trim: Option<u32>) -> Image {
        let mut canvas = Canvas::new(width, height);
        let n = canvas.pixmap.data().len().min(rgba.len());
        canvas.pixmap.data_mut()[..n].copy_from_slice(&rgba[..n]);
        let (canvas, x0, y0) = match trim {
            Some(pad) => draw::trim(canvas, pad),
            None => (canvas, 0, 0),
        };
        let (w, h) = (canvas.pixmap.width(), canvas.pixmap.height());
        Image { width: w, height: h, rgba: canvas.to_rgba(), origin: (origin.0 - x0 as f32, origin.1 - y0 as f32), canvas }
    }
}

pub(crate) struct Recorder<'a> {
    pub(crate) engine: &'a Engine,
    pub(crate) root: &'a RigNode,
    pub(crate) world: &'a HashMap<String, Affine>,
    pub(crate) out: &'a mut Vec<DrawCmd>,
    pub(crate) w: f32,
    pub(crate) h: f32,
    /// draw only these nodes (by address); None = everything
    pub(crate) only: Option<&'a std::collections::HashSet<usize>>,
}

/// The raster drawer's colour steps: recolour (keeps alpha), tint, then opacity.
fn final_color(c: Rgba, recolor: Option<Rgba>, tint: &Tint, alpha: f32) -> [u8; 4] {
    let c = match recolor {
        Some(r) => Rgba(r.0, r.1, r.2, c.3),
        None => c,
    };
    let f = |v: u8, i: usize| (v as f32 * tint.mult[i] + tint.add[i]).round().clamp(0.0, 255.0) as u8;
    let a = (f(c.3, 3) as f32 * alpha).round().clamp(0.0, 255.0) as u8;
    [f(c.0, 0), f(c.1, 1), f(c.2, 2), a]
}

impl Recorder<'_> {
    /// Whether a shape under `m` can touch the frame at all.
    fn on_frame(&self, s: u32, m: &Affine) -> bool {
        let Some(Some(sb)) = self.engine.shape(s).map(|x| x.bounds()) else { return false };
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3]), (sb[2], sb[3])] {
            let (px, py) = m.apply(x, y);
            b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)];
        }
        // strokes reach a little past the control points
        b[2] >= -2.0 && b[3] >= -2.0 && b[0] <= self.w + 2.0 && b[1] <= self.h + 2.0
    }

    /// Fill geometry of a node (as `add_geometry`: unstroked paths, the root's own visibility ignored).
    fn geometry(&self, out: &mut Vec<(u32, u32, Affine)>, n: &RigNode, m: &Affine, is_root: bool) {
        if !n.props.visible && !is_root {
            return;
        }
        if let NodeKind::Shape(s) = n.kind {
            if let Some(sr) = self.engine.shape(s) {
                let art = sr.art();
                art_geometry(out, s, art, &art.root, m);
            }
        }
        for c in &n.children {
            if c.props.clip_depth > 0 {
                continue;
            }
            self.geometry(out, c, &c.props.transform.then(m), false);
        }
    }

    pub(crate) fn node(&mut self, n: &RigNode, m_parent: &Affine, parent_tint: &Tint) {
        if !n.props.visible || n.props.is_mask {
            return;
        }
        if self.only.is_some_and(|o| !o.contains(&(n as *const RigNode as usize))) {
            return;
        }
        let m = n.props.transform.then(m_parent);
        let tint = match &n.props.tint {
            Some(t) => t.then(parent_tint),
            None => *parent_tint,
        };
        // script mask: clip to another node's geometry; an empty one shows nothing
        let mut clipped = false;
        if let Some(mask_path) = &n.props.mask {
            if let (Some(mnode), Some(mw)) = (self.root.find(mask_path), self.world.get(mask_path)) {
                let mut paths = Vec::new();
                self.geometry(&mut paths, mnode, mw, true);
                if paths.is_empty() {
                    return;
                }
                self.out.push(DrawCmd::ClipPush { paths });
                clipped = true;
            }
        }
        let layered = n.props.blend != Blend::Normal;
        if layered {
            self.out.push(DrawCmd::LayerPush { blend: n.props.blend, alpha: 1.0 });
        }
        match n.kind {
            NodeKind::Shape(s) => {
                if self.on_frame(s, &m) {
                    if let Some(sr) = self.engine.shape(s) {
                let art = sr.art();
                        self.art_group(s, art, &art.root, &m, None, &tint, 1.0);
                    }
                }
            }
            NodeKind::Group => self.children(&n.children, &m, &tint),
            NodeKind::Empty => {}
        }
        if layered {
            self.close(DrawCmd::LayerPush { blend: n.props.blend, alpha: 1.0 }, DrawCmd::LayerPop);
        }
        if clipped {
            self.close_clip();
        }
    }

    /// Close a push: drop it when nothing was drawn inside.
    fn close(&mut self, _push: DrawCmd, pop: DrawCmd) {
        if matches!(self.out.last(), Some(DrawCmd::LayerPush { .. })) {
            self.out.pop();
        } else {
            self.out.push(pop);
        }
    }

    fn close_clip(&mut self) {
        if matches!(self.out.last(), Some(DrawCmd::ClipPush { .. })) {
            self.out.pop();
        } else {
            self.out.push(DrawCmd::ClipPop);
        }
    }

    /// Siblings in order; a clip-layer child clips the following siblings up to its clip depth.
    fn children(&mut self, kids: &[RigNode], m: &Affine, tint: &Tint) {
        let mut i = 0;
        while i < kids.len() {
            let c = &kids[i];
            if c.props.clip_depth <= 0 {
                self.node(c, m, tint);
                i += 1;
                continue;
            }
            let until = c.props.clip_depth;
            let end = kids[i + 1..].iter().position(|k| k.depth > until).map(|p| i + 1 + p).unwrap_or(kids.len());
            let cm = c.props.transform.then(m);
            let mut paths = Vec::new();
            self.geometry(&mut paths, c, &cm, true);
            // an empty clip layer clips nothing (as the drawer)
            let clipped = !paths.is_empty() && crate::env("UKI_EMPTY_CLIP_HIDES").is_none();
            if clipped {
                self.out.push(DrawCmd::ClipPush { paths });
            } else if paths.is_empty() && crate::env("UKI_EMPTY_CLIP_HIDES").is_some() {
                i = end;
                continue;
            }
            // (the clipped range can hold clip layers of its own)
            self.children(&kids[i + 1..end], m, tint);
            if clipped {
                self.close_clip();
            }
            i = end;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn art_group(&mut self, shape: u32, art: &Art, g: &Group, parent: &Affine, recolor: Option<Rgba>, tint: &Tint, alpha: f32) {
        let m = g.transform.then(parent);
        let recolor = g.recolor.as_ref().map(resolve).or(recolor);
        let alpha = alpha * g.alpha.max(0.0);
        if alpha <= 0.001 {
            return;
        }
        let clipped = !g.clip.is_empty();
        if clipped {
            self.out.push(DrawCmd::ClipPush { paths: g.clip.iter().map(|&p| (shape, p, m)).collect() });
        }
        // a blended group is its own layer with the opacity applied once (as the drawer)
        let layered = g.blend != Blend::Normal;
        let child_alpha = if layered {
            self.out.push(DrawCmd::LayerPush { blend: g.blend, alpha });
            1.0
        } else {
            alpha
        };
        for c in &g.children {
            match c {
                Node::Group(cg) => self.art_group(shape, art, cg, &m, recolor, tint, child_alpha),
                Node::Shape { path, paint, stroke } => {
                    if art.paths.get(*path as usize).is_none() {
                        continue;
                    }
                    let Some(paint) = self.paint(shape, paint, &m, recolor, tint, child_alpha) else { continue };
                    match stroke {
                        None => self.out.push(DrawCmd::Fill { shape, path: *path, transform: m, paint }),
                        Some(s) => {
                            // Flash: one device-space width for the whole matrix (`stroke_scale`); under a pixel: hairline
                            let device = s.width * m.stroke_scale();
                            let width = if device < 1.0 { 0.0 } else { device };
                            self.out.push(DrawCmd::Stroke { shape, path: *path, transform: m, width, round: s.round, paint });
                        }
                    }
                }
            }
        }
        if layered {
            self.close(DrawCmd::LayerPush { blend: g.blend, alpha }, DrawCmd::LayerPop);
        }
        if clipped {
            self.close_clip();
        }
    }

    fn paint(&self, shape: u32, p: &Paint, m: &Affine, recolor: Option<Rgba>, tint: &Tint, alpha: f32) -> Option<DrawPaint> {
        let col = |c: Rgba| final_color(c, recolor, tint, alpha);
        match p {
            // bitmaps keep their own colours (no recolor/tint), only the opacity
            Paint::Image { image, transform, repeat, smooth } => Some(DrawPaint::Image { shape, image: *image, transform: transform.then(m), repeat: *repeat, smooth: *smooth, alpha }),
            Paint::Solid(c) => {
                let c = col(*c);
                (c[3] > 0).then_some(DrawPaint::Solid(c))
            }
            Paint::Linear { transform, stops, spread } | Paint::Radial { transform, stops, spread, .. } => {
                if stops.len() == 1 {
                    return Some(DrawPaint::Solid(col(stops[0].1)));
                }
                let stops = stops.iter().map(|(t, c)| (*t, col(*c))).collect();
                Some(match p {
                    Paint::Radial { focal, .. } => DrawPaint::Radial { transform: transform.then(m), focal: *focal, stops, spread: *spread },
                    _ => DrawPaint::Linear { transform: transform.then(m), stops, spread: *spread },
                })
            }
        }
    }
}

/// Unstroked paths of an artwork (as `Canvas::add_to_mask`: group clips ignored).
fn art_geometry(out: &mut Vec<(u32, u32, Affine)>, shape: u32, art: &Art, g: &Group, parent: &Affine) {
    let m = g.transform.then(parent);
    for c in &g.children {
        match c {
            Node::Group(cg) => art_geometry(out, shape, art, cg, &m),
            Node::Shape { path, stroke: None, .. } => {
                if art.paths.get(*path as usize).is_some() {
                    out.push((shape, *path, m));
                }
            }
            _ => {}
        }
    }
}

/// Colours of the art itself (the engine draws with `NoColors`; character colours come through tints).
fn resolve(c: &uki_format::ColorRef) -> Rgba {
    use uki_render::Colors;
    match *c {
        uki_format::ColorRef::Fixed(rgba) => rgba,
        uki_format::ColorRef::Slot { slot, tone } => NoColors.slot(slot, tone),
        uki_format::ColorRef::Skin { tone } => NoColors.skin(tone),
    }
}
