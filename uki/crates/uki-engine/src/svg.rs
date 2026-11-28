//! SVG export: the same walk as the pixel drawer (draw.rs), written as vector paths.
//!
//! Coordinates are output pixels of the PNG `render` gives for the same options (same size, same anchor), so the
//! two line up. Paths are written already transformed; groups keep the rig's structure (`data-node` = rig path).
use std::fmt::Write;

use uki_format::{Art, Group, Node, Paint, Path, Rgba, Spread, Verb};

use super::*;

/// A rendered character as SVG text.
pub struct Svg {
    pub width: u32,
    pub height: u32,
    /// where the character's anchor (its origin) landed, as in `Image::origin`
    pub origin: (f32, f32),
    pub text: String,
}

impl Engine {
    /// The character as an SVG picture, sized and placed like `render` with the same options.
    pub fn render_svg(&self, ch: &Character, opt: &RenderOptions) -> Svg {
        // a fixed canvas gives size and anchor directly; otherwise from the pixel picture (same trim and focus)
        let (width, height, origin) = match (&opt.focus, opt.canvas) {
            (None, Some(c)) => (c.width.max(1), c.height.max(1), (c.x, c.y)),
            _ => {
                let img = self.render(ch, opt);
                (img.width, img.height, img.origin)
            }
        };
        let tree = self.build(ch);
        let r = tree.props.transform.0;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale, opt.scale)).then(&Affine::translate(origin.0, origin.1));
        let mut world = HashMap::new();
        world_matrices(&tree, "", &placement, &mut world);
        let mut defs = Defs::default();
        let mut body = String::new();
        let mut w = SvgWriter { engine: self, root: &tree, world: &world, defs: &mut defs, only: None };
        w.node(&mut body, &tree, "", &placement, &Tint::IDENTITY);
        Svg { width, height, origin, text: document(width, height, &defs.text, &body) }
    }

    /// The picture as SVG with one group per layer (as `render_layers`, same frame): `<g data-layer="z"
    /// data-owner="<tab>" ...>`, bottom first. Layers with `data-under` (pieces worn items hide) are written with
    /// `display="none"`: the normal picture shows without them.
    pub fn render_svg_layers(&self, ch: &Character, opt: &RenderOptions, items: &[String]) -> Svg {
        let plan = self.layer_plan(ch, opt, items);
        let worlds: Vec<HashMap<String, Affine>> = plan.trees.iter().map(|t| plan.world(t)).collect();
        let mut defs = Defs::default();
        let mut body = String::new();
        for (z, r) in plan.runs.iter().enumerate() {
            let t = &plan.trees[r.tree];
            let keep = layers::keep_of(t, &r.shapes);
            let mut inner = String::new();
            let mut w = SvgWriter { engine: self, root: t, world: &worlds[r.tree], defs: &mut defs, only: Some(&keep) };
            w.node(&mut inner, t, "", &plan.root_placement, &Tint::IDENTITY);
            if inner.is_empty() {
                continue;
            }
            let _ = write!(body, "<g data-layer=\"{z}\"");
            if let Some(o) = &r.owner {
                let _ = write!(body, " data-owner=\"{}\"", esc(o));
            }
            if !r.under.is_empty() {
                let _ = write!(body, " data-under=\"{}\" display=\"none\"", esc(&r.under.join(" ")));
            }
            let _ = write!(body, ">\n{inner}</g>\n");
        }
        Svg { width: plan.width, height: plan.height, origin: plan.origin, text: document(plan.width, plan.height, &defs.text, &body) }
    }
}

fn document(w: u32, h: u32, defs: &str, body: &str) -> String {
    let mut text = String::with_capacity(body.len() + defs.len() + 300);
    let _ = write!(
        text,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n"
    );
    if !defs.is_empty() {
        text.push_str("<defs>\n");
        text.push_str(defs);
        text.push_str("</defs>\n");
    }
    text.push_str(body);
    text.push_str("</svg>\n");
    text
}

/// Gradients, clip paths and bitmaps shared by the whole document.
#[derive(Default)]
struct Defs {
    text: String,
    next_id: u32,
    /// (shape, image index) -> def id of the embedded bitmap
    images: HashMap<(usize, u32), String>,
}

struct SvgWriter<'a> {
    engine: &'a Engine,
    root: &'a RigNode,
    world: &'a HashMap<String, Affine>,
    defs: &'a mut Defs,
    /// draw only these nodes (by address); None = everything
    only: Option<&'a std::collections::HashSet<usize>>,
}

fn num(out: &mut String, v: f32) {
    let v = (v * 100.0).round() / 100.0;
    let _ = if v == v.trunc() { write!(out, "{}", v as i64) } else { write!(out, "{v}") };
}

fn matrix(m: &Affine) -> String {
    let mut s = String::from("matrix(");
    for (i, v) in m.0.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        let _ = write!(s, "{v}");
    }
    s.push(')');
    s
}

/// Path data with every point put through `m`.
fn path_d(p: &Path, m: &Affine) -> String {
    let mut d = String::new();
    let mut i = 0;
    let pt = |d: &mut String, i: &mut usize| {
        let (x, y) = m.apply(p.points[*i], p.points[*i + 1]);
        num(d, x);
        d.push(' ');
        num(d, y);
        *i += 2;
    };
    for v in &p.verbs {
        match v {
            Verb::Move => {
                d.push('M');
                pt(&mut d, &mut i);
            }
            Verb::Line => {
                d.push('L');
                pt(&mut d, &mut i);
            }
            Verb::Quad => {
                d.push('Q');
                pt(&mut d, &mut i);
                d.push(' ');
                pt(&mut d, &mut i);
            }
            Verb::Close => d.push('Z'),
        }
    }
    d
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn blend_style(b: Blend) -> &'static str {
    match b {
        Blend::Multiply => " style=\"mix-blend-mode:multiply\"",
        Blend::Screen => " style=\"mix-blend-mode:screen\"",
        Blend::Normal => "",
    }
}

/// The raster drawer's colour steps: recolour (keeps alpha), tint, then opacity.
fn paint_color(c: Rgba, recolor: Option<Rgba>, tint: &Tint, alpha: f32) -> (Rgba, f32) {
    let c = match recolor {
        Some(r) => Rgba(r.0, r.1, r.2, c.3),
        None => c,
    };
    let f = |v: u8, i: usize| (v as f32 * tint.mult[i] + tint.add[i]).round().clamp(0.0, 255.0) as u8;
    let c = Rgba(f(c.0, 0), f(c.1, 1), f(c.2, 2), f(c.3, 3));
    let a = ((c.3 as f32) * alpha).round().clamp(0.0, 255.0) / 255.0;
    (c, a)
}

impl SvgWriter<'_> {
    fn id(&mut self, prefix: &str) -> String {
        self.defs.next_id += 1;
        format!("{prefix}{}", self.defs.next_id)
    }

    /// A clip path holding the fill geometry of a node (as `add_geometry`); None when it holds nothing.
    fn clip_of_node(&mut self, n: &RigNode, m: &Affine) -> Option<String> {
        let mut paths = String::new();
        self.node_geometry(&mut paths, n, m, true);
        if paths.is_empty() {
            return None;
        }
        let id = self.id("c");
        let _ = write!(self.defs.text, "<clipPath id=\"{id}\" clipPathUnits=\"userSpaceOnUse\">{paths}</clipPath>\n");
        Some(id)
    }

    fn node_geometry(&self, out: &mut String, n: &RigNode, m: &Affine, is_root: bool) {
        if !n.props.visible && !is_root {
            return;
        }
        if let NodeKind::Shape(s) = n.kind {
            if let Some(art) = self.engine.pack.shapes.get(s as usize) {
                art_geometry(out, art, &art.root, m);
            }
        }
        for c in &n.children {
            if c.props.clip_depth > 0 {
                continue;
            }
            self.node_geometry(out, c, &c.props.transform.then(m), false);
        }
    }

    /// `m_parent`: parent space -> output pixels.
    fn node(&mut self, out: &mut String, n: &RigNode, path: &str, m_parent: &Affine, parent_tint: &Tint) {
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
        let mut attrs = String::new();
        if !path.is_empty() {
            let _ = write!(attrs, " data-node=\"{}\"", esc(path));
        }
        attrs.push_str(blend_style(n.props.blend));
        // script mask: clip to another node's geometry
        if let Some(mask_path) = &n.props.mask {
            if let (Some(mnode), Some(mw)) = (self.root.find(mask_path), self.world.get(mask_path)) {
                match self.clip_of_node(mnode, mw) {
                    Some(id) => {
                        let _ = write!(attrs, " clip-path=\"url(#{id})\"");
                    }
                    None => return, // empty mask: nothing shows (the drawer's empty region)
                }
            }
        }
        let mut inner = String::new();
        match n.kind {
            NodeKind::Shape(s) => {
                if let Some(art) = self.engine.pack.shapes.get(s as usize) {
                    self.art_group(&mut inner, s as usize, art, &art.root, &m, None, &tint, 1.0);
                }
            }
            NodeKind::Group => self.children(&mut inner, &n.children, path, &m, &tint),
            NodeKind::Empty => {}
        }
        if inner.is_empty() {
            return;
        }
        if attrs.is_empty() {
            out.push_str(&inner);
        } else {
            let _ = write!(out, "<g{attrs}>\n{inner}</g>\n");
        }
    }

    /// Siblings in order; a clip-layer child clips the following siblings up to its clip depth.
    fn children(&mut self, out: &mut String, kids: &[RigNode], path: &str, m: &Affine, tint: &Tint) {
        let mut i = 0;
        while i < kids.len() {
            let c = &kids[i];
            if c.props.clip_depth <= 0 {
                self.node(out, c, &join(path, &c.id), m, tint);
                i += 1;
                continue;
            }
            let until = c.props.clip_depth;
            let end = kids[i + 1..].iter().position(|k| k.depth > until).map(|p| i + 1 + p).unwrap_or(kids.len());
            let cm = c.props.transform.then(m);
            let clip = self.clip_of_node(c, &cm);
            let mut inner = String::new();
            // (the clipped range can hold clip layers of its own)
            self.children(&mut inner, &kids[i + 1..end], path, m, tint);
            if !inner.is_empty() {
                match clip {
                    // an empty clip layer clips nothing (as the drawer)
                    None => out.push_str(&inner),
                    Some(id) => {
                        let _ = write!(out, "<g clip-path=\"url(#{id})\">\n{inner}</g>\n");
                    }
                }
            }
            i = end;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn art_group(&mut self, out: &mut String, shape: usize, art: &Art, g: &Group, parent: &Affine, recolor: Option<Rgba>, tint: &Tint, alpha: f32) {
        let m = g.transform.then(parent);
        let recolor = g.recolor.as_ref().map(|c| resolve(c)).or(recolor);
        let alpha = alpha * g.alpha.max(0.0);
        if alpha <= 0.001 {
            return;
        }
        let mut attrs = String::new();
        if !g.clip.is_empty() {
            let mut paths = String::new();
            for &p in &g.clip {
                if let Some(path) = art.paths.get(p as usize) {
                    let _ = write!(paths, "<path clip-rule=\"evenodd\" d=\"{}\"/>", path_d(path, &m));
                }
            }
            let id = self.id("c");
            let _ = write!(self.defs.text, "<clipPath id=\"{id}\" clipPathUnits=\"userSpaceOnUse\">{paths}</clipPath>\n");
            let _ = write!(attrs, " clip-path=\"url(#{id})\"");
        }
        // a blended group is its own layer with the opacity applied once (as the drawer)
        let child_alpha = if g.blend != Blend::Normal {
            attrs.push_str(blend_style(g.blend));
            if alpha < 1.0 {
                let _ = write!(attrs, " opacity=\"{alpha}\"");
            }
            1.0
        } else {
            alpha
        };
        let mut inner = String::new();
        for c in &g.children {
            match c {
                Node::Group(cg) => self.art_group(&mut inner, shape, art, cg, &m, recolor, tint, child_alpha),
                Node::Shape { path, paint, stroke } => {
                    let Some(p) = art.paths.get(*path as usize) else { continue };
                    let fill = match paint {
                        Paint::Image { image, transform, smooth, .. } => {
                            self.image(&mut inner, shape, art, *image, &transform.then(&m), p, &m, *smooth, child_alpha);
                            continue;
                        }
                        _ => match self.paint(paint, &m, recolor, tint, child_alpha) {
                            Some(f) => f,
                            None => continue,
                        },
                    };
                    let d = path_d(p, &m);
                    match stroke {
                        None => {
                            let _ = write!(inner, "<path fill-rule=\"evenodd\" {fill} d=\"{d}\"/>\n");
                        }
                        Some(s) => {
                            // Flash: one device-space width from the matrix's average scale, at least a hairline
                            let [a, b, c, dd, ..] = m.0;
                            let width = (s.width * ((a * a + b * b + c * c + dd * dd) / 2.0).sqrt()).max(1.0);
                            let fill = fill.replacen("fill", "stroke", 2);
                            let (cap, join) = if s.round { ("round", "round") } else { ("butt", "miter") };
                            let mut wtxt = String::new();
                            num(&mut wtxt, width);
                            let _ = write!(inner, "<path fill=\"none\" {fill} stroke-width=\"{wtxt}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\" d=\"{d}\"/>\n");
                        }
                    }
                }
            }
        }
        if inner.is_empty() {
            return;
        }
        if attrs.is_empty() {
            out.push_str(&inner);
        } else {
            let _ = write!(out, "<g{attrs}>\n{inner}</g>\n");
        }
    }

    /// Fill attributes (`fill="..." fill-opacity="..."`), with gradients added to the defs.
    fn paint(&mut self, p: &Paint, m: &Affine, recolor: Option<Rgba>, tint: &Tint, alpha: f32) -> Option<String> {
        let solid = |c: Rgba| {
            let (c, a) = paint_color(c, recolor, tint, alpha);
            (a > 0.0).then(|| if a < 1.0 { format!("fill=\"{}\" fill-opacity=\"{}\"", hex(c), (a * 1000.0).round() / 1000.0) } else { format!("fill=\"{}\"", hex(c)) })
        };
        let (transform, stops, spread, radial) = match p {
            Paint::Solid(c) => return solid(*c),
            Paint::Image { .. } => return None,
            Paint::Linear { transform, stops, spread } => (transform, stops, spread, None),
            Paint::Radial { transform, focal, stops, spread } => (transform, stops, spread, Some(*focal)),
        };
        if stops.len() == 1 {
            return solid(stops[0].1);
        }
        let id = self.id("g");
        let spread = match spread {
            Spread::Pad => "pad",
            Spread::Reflect => "reflect",
            Spread::Repeat => "repeat",
        };
        let gt = matrix(&transform.then(m));
        let _ = match radial {
            None => write!(self.defs.text, "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"-1\" y1=\"0\" x2=\"1\" y2=\"0\" spreadMethod=\"{spread}\" gradientTransform=\"{gt}\">"),
            Some(f) => write!(self.defs.text, "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"0\" cy=\"0\" r=\"1\" fx=\"{f}\" fy=\"0\" spreadMethod=\"{spread}\" gradientTransform=\"{gt}\">"),
        };
        for (t, c) in stops {
            let (c, a) = paint_color(*c, recolor, tint, alpha);
            let _ = write!(self.defs.text, "<stop offset=\"{t}\" stop-color=\"{}\"", hex(c));
            if a < 1.0 {
                let _ = write!(self.defs.text, " stop-opacity=\"{}\"", (a * 1000.0).round() / 1000.0);
            }
            self.defs.text.push_str("/>");
        }
        self.defs.text.push_str(if radial.is_some() { "</radialGradient>\n" } else { "</linearGradient>\n" });
        Some(format!("fill=\"url(#{id})\""))
    }

    /// A bitmap fill: the image placed by its matrix, clipped to the shape's outline.
    #[allow(clippy::too_many_arguments)]
    fn image(&mut self, out: &mut String, shape: usize, art: &Art, image: u32, im: &Affine, outline: &Path, m: &Affine, smooth: bool, alpha: f32) {
        let Some(img) = art.images.get(image as usize) else { return };
        let key = (shape, image);
        let def = match self.defs.images.get(&key) {
            Some(d) => d.clone(),
            None => {
                let d = self.id("i");
                let _ = write!(
                    self.defs.text,
                    "<image id=\"{d}\" width=\"{}\" height=\"{}\"{} xlink:href=\"data:image/png;base64,{}\"/>\n",
                    img.width,
                    img.height,
                    if smooth { "" } else { " style=\"image-rendering:pixelated\"" },
                    base64(&uki_render::image_png(img))
                );
                self.defs.images.insert(key, d.clone());
                d
            }
        };
        let clip = self.id("c");
        let _ = write!(self.defs.text, "<clipPath id=\"{clip}\" clipPathUnits=\"userSpaceOnUse\"><path clip-rule=\"evenodd\" d=\"{}\"/></clipPath>\n", path_d(outline, m));
        let op = if alpha < 1.0 { format!(" opacity=\"{alpha}\"") } else { String::new() };
        let _ = write!(out, "<g clip-path=\"url(#{clip})\"{op}><use xlink:href=\"#{def}\" transform=\"{}\"/></g>\n", matrix(im));
    }
}

/// Fill geometry of an artwork for a clip path (as `Canvas::add_to_mask`: unstroked shapes, group clips ignored).
fn art_geometry(out: &mut String, art: &Art, g: &Group, parent: &Affine) {
    let m = g.transform.then(parent);
    for c in &g.children {
        match c {
            Node::Group(cg) => art_geometry(out, art, cg, &m),
            Node::Shape { path, stroke: None, .. } => {
                if let Some(p) = art.paths.get(*path as usize) {
                    let _ = write!(out, "<path clip-rule=\"evenodd\" d=\"{}\"/>", path_d(p, &m));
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

pub(crate) fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
