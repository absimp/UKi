//! Turn a SWF symbol (a clip at some frame, with nested clips, clip layers and color transforms)
//! into a single static UKi artwork.

use std::collections::{BTreeMap, HashMap};

use uki_format::{Affine, Art, Blend, ColorRef, Group, Node, Paint, Path, Rgba, Spread, Stroke};
use uki_swf::{BlendMode, Character, ColorTransform, Fill, GradientKind, Matrix, Movie, Seg, Shape};

/// Per-instance decisions made while flattening. Instance paths are dot-joined instance names
/// relative to the flattened root (unnamed instances use `#<depth>`).
pub trait Overrides {
    /// Frame (1-based) a nested clip should show instead of its first frame.
    fn frame(&self, _path: &str) -> Option<u16> {
        None
    }
    /// Force visibility of an instance.
    fn visible(&self, _path: &str) -> Option<bool> {
        None
    }
    /// Draw everything under this instance in a single (slot) color.
    fn recolor(&self, _path: &str) -> Option<ColorRef> {
        None
    }
}

pub struct NoOverrides;
impl Overrides for NoOverrides {}

/// State of one depth after replaying a timeline up to a frame.
#[derive(Clone)]
pub(crate) struct Placed {
    pub(crate) character: u16,
    pub(crate) matrix: Matrix,
    pub(crate) color: ColorTransform,
    pub(crate) name: Option<String>,
    pub(crate) clip_depth: u16,
    pub(crate) blend: BlendMode,
    pub(crate) visible: bool,
}

/// Replay a sprite's timeline from frame 1 to `frame` and return what sits at each depth.
pub(crate) fn display_list(movie: &Movie, sprite: &uki_swf::Sprite, frame: u16) -> BTreeMap<u16, Placed> {
    let mut list: BTreeMap<u16, Placed> = BTreeMap::new();
    let last = (frame.max(1) as usize).min(sprite.frames.len());
    for f in &sprite.frames[..last] {
        for d in &f.removes {
            list.remove(d);
        }
        for p in &f.places {
            let cur = list.get(&p.depth).cloned();
            let mut st = match (cur, p.character) {
                (Some(c), Some(ch)) if p.is_move => Placed { character: ch, ..c },
                (Some(c), None) => c,
                (_, Some(ch)) => Placed {
                    character: ch,
                    matrix: Matrix::IDENTITY,
                    color: ColorTransform::IDENTITY,
                    name: None,
                    clip_depth: 0,
                    blend: BlendMode::Normal,
                    visible: true,
                },
                (None, None) => continue,
            };
            if let Some(m) = p.matrix {
                st.matrix = m;
            }
            if let Some(c) = p.color {
                st.color = c;
            }
            if p.name.is_some() {
                st.name = p.name.clone();
            }
            if let Some(cd) = p.clip_depth {
                st.clip_depth = cd;
            }
            if let Some(b) = p.blend {
                st.blend = b;
            }
            if let Some(v) = p.visible {
                st.visible = v;
            }
            list.insert(p.depth, st);
        }
    }
    let _ = movie;
    list
}

pub struct Flattener<'a> {
    movie: &'a Movie,
    overrides: &'a dyn Overrides,
    art: Art,
    /// shape id -> (layer index, fill/stroke index) -> path index
    shape_paths: HashMap<(u16, usize, usize, bool), u32>,
}

/// Flatten a symbol class (e.g. "head") or character id at `frame`.
pub fn flatten(movie: &Movie, character: u16, frame: u16, overrides: &dyn Overrides) -> Art {
    let mut f = Flattener { movie, overrides, art: Art::default(), shape_paths: HashMap::new() };
    let mut root = Group { alpha: 1.0, ..Default::default() };
    f.character(&mut root, character, frame, &Matrix::IDENTITY, &ColorTransform::IDENTITY, "", None);
    f.art.root = root;
    attach_images(&mut f.art, movie);
    f.art
}

pub(crate) const TWIPS: f32 = 1.0 / 20.0;

fn affine(m: &Matrix) -> Affine {
    Affine([m.a, m.b, m.c, m.d, m.tx * TWIPS, m.ty * TWIPS])
}

impl<'a> Flattener<'a> {
    #[allow(clippy::too_many_arguments)]
    fn character(&mut self, into: &mut Group, id: u16, frame: u16, m: &Matrix, cx: &ColorTransform, path: &str, recolor: Option<ColorRef>) {
        match self.movie.characters.get(&id) {
            Some(Character::Shape(shape)) => {
                let g = self.shape(shape, cx, recolor.is_some());
                let mut wrapper = Group { transform: affine(m), alpha: 1.0, ..Default::default() };
                wrapper.children = g;
                into.children.push(Node::Group(wrapper));
            }
            Some(Character::Sprite(sprite)) => {
                let mut g = Group { transform: affine(m), alpha: 1.0, recolor, ..Default::default() };
                self.sprite(&mut g, sprite, frame, cx, path, recolor);
                if !g.children.is_empty() {
                    into.children.push(Node::Group(g));
                }
            }
            _ => {}
        }
    }

    fn sprite(&mut self, into: &mut Group, sprite: &uki_swf::Sprite, frame: u16, cx: &ColorTransform, path: &str, recolor: Option<ColorRef>) {
        let list = display_list(self.movie, sprite, frame);
        // clip layers: (until depth, group being filled)
        let mut clip_stack: Vec<(u16, Group)> = Vec::new();
        for (&depth, p) in &list {
            while let Some((until, _)) = clip_stack.last() {
                if depth > *until {
                    let (_, g) = clip_stack.pop().unwrap();
                    push(target(into, &mut clip_stack), g);
                } else {
                    break;
                }
            }
            let name = p.name.clone().unwrap_or_else(|| format!("#{depth}"));
            let child_path = if path.is_empty() { name } else { format!("{path}.{name}") };

            if p.clip_depth > 0 {
                let mut clip_group = Group { alpha: 1.0, ..Default::default() };
                let mut mask_paths = Vec::new();
                self.mask_paths(p.character, &p.matrix, &child_path, &mut mask_paths);
                clip_group.clip = mask_paths;
                clip_stack.push((p.clip_depth, clip_group));
                continue;
            }

            let visible = self.overrides.visible(&child_path).unwrap_or(p.visible);
            if !visible {
                continue;
            }
            let child_frame = self.overrides.frame(&child_path).unwrap_or(1);
            let child_recolor = self.overrides.recolor(&child_path).or(recolor);
            let child_cx = if child_recolor.is_some() && self.overrides.recolor(&child_path).is_some() { ColorTransform::IDENTITY } else { p.color.then(cx) };

            let parent = target(into, &mut clip_stack);
            if matches!(p.blend, BlendMode::Multiply | BlendMode::Screen) {
                let mut bg = Group { alpha: 1.0, blend: if p.blend == BlendMode::Multiply { Blend::Multiply } else { Blend::Screen }, ..Default::default() };
                self.character(&mut bg, p.character, child_frame, &p.matrix, &child_cx, &child_path, child_recolor);
                parent.children.push(Node::Group(bg));
            } else {
                self.character(parent, p.character, child_frame, &p.matrix, &child_cx, &child_path, child_recolor);
            }
        }
        while let Some((_, g)) = clip_stack.pop() {
            push(target(into, &mut clip_stack), g);
        }
    }

    /// Fill geometry of a mask subtree, baked into the parent's space.
    fn mask_paths(&mut self, id: u16, m: &Matrix, path: &str, out: &mut Vec<u32>) {
        match self.movie.characters.get(&id) {
            Some(Character::Shape(shape)) => {
                for layer in &shape.layers {
                    for f in &layer.fills {
                        let p = to_path(&f.path, m);
                        if !p.is_empty() {
                            out.push(self.add_path(p));
                        }
                    }
                }
            }
            Some(Character::Sprite(sprite)) => {
                let frame = self.overrides.frame(path).unwrap_or(1);
                for (&depth, p) in &display_list(self.movie, sprite, frame) {
                    if p.clip_depth > 0 || !p.visible {
                        continue;
                    }
                    let name = p.name.clone().unwrap_or_else(|| format!("#{depth}"));
                    let cm = p.matrix.then(m);
                    self.mask_paths(p.character, &cm, &format!("{path}.{name}"), out);
                }
            }
            _ => {}
        }
    }

    fn add_path(&mut self, p: Path) -> u32 {
        self.art.paths.push(p);
        (self.art.paths.len() - 1) as u32
    }

    fn shape(&mut self, shape: &Shape, cx: &ColorTransform, recolored: bool) -> Vec<Node> {
        let mut nodes = Vec::new();
        for (li, layer) in shape.layers.iter().enumerate() {
            for (fi, f) in layer.fills.iter().enumerate() {
                let key = (shape.id, li, fi, false);
                let pi = match self.shape_paths.get(&key) {
                    Some(&i) => i,
                    None => {
                        let i = self.add_path(to_path(&f.path, &Matrix::IDENTITY));
                        self.shape_paths.insert(key, i);
                        i
                    }
                };
                if let Some(paint) = paint(&f.fill, cx, recolored) {
                    nodes.push(Node::Shape { path: pi, paint, stroke: None });
                }
            }
            for (si, st) in layer.strokes.iter().enumerate() {
                let key = (shape.id, li, si, true);
                let pi = match self.shape_paths.get(&key) {
                    Some(&i) => i,
                    None => {
                        let i = self.add_path(to_path_open(&st.path));
                        self.shape_paths.insert(key, i);
                        i
                    }
                };
                let p = match &st.style.fill {
                    Some(f) => paint(f, cx, recolored),
                    None => paint(&Fill::Solid(st.style.color), cx, recolored),
                };
                if let Some(p) = p {
                    nodes.push(Node::Shape { path: pi, paint: p, stroke: Some(Stroke { width: st.style.width as f32 * TWIPS, round: st.style.cap == 0 }) });
                }
            }
        }
        nodes
    }
}

fn target<'g>(root: &'g mut Group, stack: &'g mut [(u16, Group)]) -> &'g mut Group {
    match stack.last_mut() {
        Some((_, g)) => g,
        None => root,
    }
}

fn push(into: &mut Group, g: Group) {
    if !g.children.is_empty() {
        into.children.push(Node::Group(g));
    }
}

pub(crate) fn to_path(segs: &[Seg], m: &Matrix) -> Path {
    let mut p = Path::default();
    let mut open = false;
    for s in segs {
        match *s {
            Seg::Move(x, y) => {
                if open {
                    p.close();
                }
                let (x, y) = m.apply(x as f32, y as f32);
                p.move_to(x * TWIPS, y * TWIPS);
                open = true;
            }
            Seg::Line(x, y) => {
                let (x, y) = m.apply(x as f32, y as f32);
                p.line_to(x * TWIPS, y * TWIPS);
            }
            Seg::Quad(cx, cy, x, y) => {
                let (cx, cy) = m.apply(cx as f32, cy as f32);
                let (x, y) = m.apply(x as f32, y as f32);
                p.quad_to(cx * TWIPS, cy * TWIPS, x * TWIPS, y * TWIPS);
            }
        }
    }
    if open {
        p.close();
    }
    p
}

pub(crate) fn to_path_open(segs: &[Seg]) -> Path {
    let mut p = Path::default();
    for s in segs {
        match *s {
            Seg::Move(x, y) => p.move_to(x as f32 * TWIPS, y as f32 * TWIPS),
            Seg::Line(x, y) => p.line_to(x as f32 * TWIPS, y as f32 * TWIPS),
            Seg::Quad(cx, cy, x, y) => p.quad_to(cx as f32 * TWIPS, cy as f32 * TWIPS, x as f32 * TWIPS, y as f32 * TWIPS),
        }
    }
    p
}

fn rgba(c: uki_swf::Rgba) -> Rgba {
    Rgba(c.r, c.g, c.b, c.a)
}

pub(crate) fn paint(f: &Fill, cx: &ColorTransform, recolored: bool) -> Option<Paint> {
    // under a recolor the RGB is replaced later; keep alpha only
    let col = |c: uki_swf::Rgba| if recolored { Rgba(0, 0, 0, cx.apply(c).a) } else { rgba(cx.apply(c)) };
    match f {
        Fill::Solid(c) => {
            let c = col(*c);
            (c.3 > 0).then_some(Paint::Solid(c))
        }
        Fill::Gradient(g) => {
            let stops: Vec<(f32, Rgba)> = g.stops.iter().map(|(r, c)| (*r as f32 / 255.0, col(*c))).collect();
            // unit gradient space -> gradient square (16384 twips) -> shape twips -> pixels
            let unit = Matrix { a: 16384.0, b: 0.0, c: 0.0, d: 16384.0, tx: 0.0, ty: 0.0 };
            let m = unit.then(&g.matrix);
            let transform = Affine([m.a * TWIPS, m.b * TWIPS, m.c * TWIPS, m.d * TWIPS, m.tx * TWIPS, m.ty * TWIPS]);
            let spread = match g.spread {
                1 => Spread::Reflect,
                2 => Spread::Repeat,
                _ => Spread::Pad,
            };
            Some(match g.kind {
                GradientKind::Linear => Paint::Linear { transform, stops, spread },
                GradientKind::Radial => Paint::Radial { transform, focal: 0.0, stops, spread },
                GradientKind::Focal => Paint::Radial { transform, focal: g.focal, stops, spread },
            })
        }
        // `image` holds the SWF bitmap id until `attach_images` moves the bitmap into the art
        Fill::Bitmap { id, matrix, repeat, smooth } => {
            let m = matrix;
            Some(Paint::Image { image: *id as u32, transform: Affine([m.a * TWIPS, m.b * TWIPS, m.c * TWIPS, m.d * TWIPS, m.tx * TWIPS, m.ty * TWIPS]), repeat: *repeat, smooth: *smooth })
        }
    }
}

/// Moves the SWF bitmaps that `Paint::Image` nodes name (by SWF id) into `art.images` and points the nodes
/// at them; nodes whose bitmap the movie lacks are dropped.
pub fn attach_images(art: &mut Art, movie: &Movie) {
    fn walk(g: &mut Group, movie: &Movie, images: &mut Vec<uki_format::Image>, seen: &mut HashMap<u32, u32>) {
        g.children.retain_mut(|n| match n {
            Node::Group(c) => {
                walk(c, movie, images, seen);
                true
            }
            Node::Shape { paint: Paint::Image { image, .. }, .. } => {
                let id = *image;
                let idx = match seen.get(&id) {
                    Some(&i) => Some(i),
                    None => match movie.characters.get(&(id as u16)) {
                        Some(Character::Bitmap(b)) => {
                            images.push(uki_format::Image { width: b.width, height: b.height, rgba: b.rgba.clone() });
                            let i = (images.len() - 1) as u32;
                            seen.insert(id, i);
                            Some(i)
                        }
                        _ => None,
                    },
                };
                match idx {
                    Some(i) => {
                        *image = i;
                        true
                    }
                    None => false,
                }
            }
            _ => true,
        });
    }
    let mut seen = HashMap::new();
    let mut images = std::mem::take(&mut art.images);
    walk(&mut art.root, movie, &mut images, &mut seen);
    art.images = images;
}

/// One SWF shape as a standalone artwork (shape-local space, pixels).
pub fn shape_art(movie: &Movie, id: u16) -> Option<Art> {
    let Some(Character::Shape(shape)) = movie.characters.get(&id) else { return None };
    let mut f = Flattener { movie, overrides: &NoOverrides, art: Art::default(), shape_paths: HashMap::new() };
    let nodes = f.shape(shape, &ColorTransform::IDENTITY, false);
    f.art.root = Group { alpha: 1.0, children: nodes, ..Default::default() };
    attach_images(&mut f.art, movie);
    Some(f.art)
}
