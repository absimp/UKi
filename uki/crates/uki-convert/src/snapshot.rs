//! Rebuild artwork from a scene snapshot (a recorded display tree: which SWF character each node
//! shows, its transform, color, visibility and masks) using the SWF files of a Kisekae install.

use std::collections::HashMap;

use serde::Deserialize;
use uki_format::{Affine, Art, Group, Node, Stroke};
use uki_swf::{Character, ColorTransform, Fill, Matrix, Movie};

use crate::flatten::{paint, to_path, to_path_open, TWIPS};

#[derive(Deserialize, Debug, Clone)]
pub struct SNode {
    pub id: String,
    pub k: String,
    #[serde(default)]
    pub m: Option<String>,
    #[serde(default)]
    pub c: i32,
    #[serde(default)]
    pub f: i32,
    #[serde(default)]
    pub t: Option<[f32; 6]>,
    #[serde(default)]
    pub cx: Option<[f32; 8]>,
    #[serde(default = "yes")]
    pub v: bool,
    #[serde(default)]
    pub bl: Option<String>,
    #[serde(default)]
    pub cd: i32,
    #[serde(default)]
    pub d: i32,
    #[serde(default)]
    pub mask: Option<String>,
    #[serde(default, rename = "isMask")]
    pub is_mask: bool,
    #[serde(default)]
    pub ch: Vec<SNode>,
}

fn yes() -> bool {
    true
}

impl SNode {
    pub fn matrix(&self) -> Matrix {
        match self.t {
            Some([a, b, c, d, tx, ty]) => Matrix { a, b, c, d, tx, ty },
            None => Matrix::IDENTITY,
        }
    }
    pub fn cxform(&self) -> ColorTransform {
        match self.cx {
            Some(v) => ColorTransform { mult: [v[0], v[1], v[2], v[3]], add: [v[4], v[5], v[6], v[7]] },
            None => ColorTransform::IDENTITY,
        }
    }
}

pub struct Scene<'a> {
    pub root: SNode,
    movies: &'a HashMap<String, Movie>,
    /// node id -> transform from node space to scene root space
    world: HashMap<String, Matrix>,
    by_id: HashMap<String, *const SNode>,
}

impl<'a> Scene<'a> {
    pub fn new(root: SNode, movies: &'a HashMap<String, Movie>) -> Scene<'a> {
        let mut s = Scene { root, movies, world: HashMap::new(), by_id: HashMap::new() };
        let mut world = HashMap::new();
        let mut by_id = HashMap::new();
        fn walk(n: &SNode, parent: &Matrix, world: &mut HashMap<String, Matrix>, by_id: &mut HashMap<String, *const SNode>) {
            let m = n.matrix().then(parent);
            world.insert(n.id.clone(), m);
            by_id.insert(n.id.clone(), n as *const SNode);
            for c in &n.ch {
                walk(c, &m, world, by_id);
            }
        }
        walk(&s.root, &Matrix::IDENTITY, &mut world, &mut by_id);
        s.world = world;
        s.by_id = by_id;
        s
    }

    pub fn node(&self, id: &str) -> Option<&SNode> {
        // SAFETY: pointers point into self.root, which is never mutated after construction.
        self.by_id.get(id).map(|p| unsafe { &**p })
    }

    /// Artwork of one subtree, in the space of that node's parent with `placement` applied on top
    /// (so the node's own transform is kept).
    pub fn build(&self, id: &str, placement: &Affine) -> Art {
        let mut b = Builder { scene: self, art: Art::default(), cache: HashMap::new() };
        let mut root = Group { alpha: 1.0, transform: *placement, ..Default::default() };
        if let Some(n) = self.node(id) {
            b.node(&mut root, n, &ColorTransform::IDENTITY);
        }
        b.art.root = root;
        b.art
    }
}

struct Builder<'s, 'a> {
    scene: &'s Scene<'a>,
    art: Art,
    cache: HashMap<(String, i32, usize, usize, bool), u32>,
}

fn affine(m: &Matrix) -> Affine {
    Affine([m.a, m.b, m.c, m.d, m.tx, m.ty])
}

impl Builder<'_, '_> {
    fn add_path(&mut self, p: uki_format::Path) -> u32 {
        self.art.paths.push(p);
        (self.art.paths.len() - 1) as u32
    }

    fn node(&mut self, into: &mut Group, n: &SNode, parent_cx: &ColorTransform) {
        if !n.v || n.is_mask {
            return;
        }
        let cx = n.cxform().then(parent_cx);
        let mut g = Group { transform: affine(&n.matrix()), alpha: 1.0, ..Default::default() };
        g.blend = match n.bl.as_deref() {
            Some("Multiply") => uki_format::Blend::Multiply,
            Some("Screen") => uki_format::Blend::Screen,
            _ => uki_format::Blend::Normal,
        };
        if let Some(mask_id) = &n.mask {
            g.clip = self.mask_geometry(mask_id, &n.id);
        }
        match n.k.as_str() {
            "shape" => self.shape(&mut g, n, &cx),
            "clip" => {
                // clip layers: a child with clip depth d clips following siblings up to depth d
                let mut stack: Vec<(i32, Group)> = Vec::new();
                for c in &n.ch {
                    while let Some((until, _)) = stack.last() {
                        if c.d > *until {
                            let (_, cg) = stack.pop().unwrap();
                            push(target(&mut g, &mut stack), cg);
                        } else {
                            break;
                        }
                    }
                    if c.cd > 0 {
                        let mut cg = Group { alpha: 1.0, ..Default::default() };
                        let mut paths = Vec::new();
                        self.collect_geometry(c, &Matrix::IDENTITY, &mut paths, true);
                        cg.clip = paths;
                        if cg.clip.is_empty() {
                            continue;
                        }
                        stack.push((c.cd, cg));
                        continue;
                    }
                    let t = target(&mut g, &mut stack);
                    self.node(t, c, &cx);
                }
                while let Some((_, cg)) = stack.pop() {
                    push(target(&mut g, &mut stack), cg);
                }
            }
            _ => {}
        }
        if !g.children.is_empty() {
            into.children.push(Node::Group(g));
        }
    }

    fn shape(&mut self, g: &mut Group, n: &SNode, cx: &ColorTransform) {
        let Some(movie) = n.m.as_ref().and_then(|m| self.scene.movies.get(m)) else { return };
        let Some(Character::Shape(shape)) = movie.characters.get(&(n.c as u16)) else { return };
        let mname = n.m.clone().unwrap_or_default();
        for (li, layer) in shape.layers.iter().enumerate() {
            for (fi, f) in layer.fills.iter().enumerate() {
                let key = (mname.clone(), n.c, li, fi, false);
                let pi = match self.cache.get(&key) {
                    Some(&i) => i,
                    None => {
                        let i = self.add_path(to_path(&f.path, &Matrix::IDENTITY));
                        self.cache.insert(key, i);
                        i
                    }
                };
                if let Some(p) = paint(&f.fill, cx, false).filter(|p| !matches!(p, uki_format::Paint::Image { .. })) {
                    g.children.push(Node::Shape { path: pi, paint: p, stroke: None });
                }
            }
            for (si, st) in layer.strokes.iter().enumerate() {
                let key = (mname.clone(), n.c, li, si, true);
                let pi = match self.cache.get(&key) {
                    Some(&i) => i,
                    None => {
                        let i = self.add_path(to_path_open(&st.path));
                        self.cache.insert(key, i);
                        i
                    }
                };
                let fill = st.style.fill.clone().unwrap_or(Fill::Solid(st.style.color));
                if let Some(p) = paint(&fill, cx, false).filter(|p| !matches!(p, uki_format::Paint::Image { .. })) {
                    g.children.push(Node::Shape { path: pi, paint: p, stroke: Some(Stroke { width: st.style.width as f32 * TWIPS, round: st.style.cap == 0 }) });
                }
            }
        }
    }

    /// Geometry of a mask subtree expressed in the masked node's own space.
    fn mask_geometry(&mut self, mask_id: &str, owner_id: &str) -> Vec<u32> {
        let Some(mask) = self.scene.node(mask_id) else { return Vec::new() };
        let (Some(mw), Some(ow)) = (self.scene.world.get(mask_id), self.scene.world.get(owner_id)) else { return Vec::new() };
        let to_owner = mw.then(&ow.invert());
        let mut out = Vec::new();
        // the mask node's own transform is already part of its world matrix
        self.collect_children_geometry(mask, &to_owner, &mut out);
        out
    }

    fn collect_children_geometry(&mut self, n: &SNode, m: &Matrix, out: &mut Vec<u32>) {
        if n.k == "shape" {
            self.shape_geometry(n, m, out);
        }
        for c in &n.ch {
            self.collect_geometry(c, m, out, false);
        }
    }

    /// Fill geometry of `n` (including its own transform) under `m`. Masks ignore their own
    /// visibility in Flash, but hidden children inside them don't count.
    fn collect_geometry(&mut self, n: &SNode, m: &Matrix, out: &mut Vec<u32>, is_root: bool) {
        if !n.v && !is_root {
            return;
        }
        let nm = n.matrix().then(m);
        if n.k == "shape" {
            self.shape_geometry(n, &nm, out);
        }
        for c in &n.ch {
            if c.cd > 0 {
                continue;
            }
            self.collect_geometry(c, &nm, out, false);
        }
    }

    fn shape_geometry(&mut self, n: &SNode, m: &Matrix, out: &mut Vec<u32>) {
        let Some(movie) = n.m.as_ref().and_then(|mm| self.scene.movies.get(mm)) else { return };
        let Some(Character::Shape(shape)) = movie.characters.get(&(n.c as u16)) else { return };
        // shape paths are in twips; m is in pixels: scale m's translation into twips space
        let tm = Matrix { tx: m.tx / TWIPS, ty: m.ty / TWIPS, ..*m };
        for layer in &shape.layers {
            for f in &layer.fills {
                let p = to_path(&f.path, &tm);
                if !p.is_empty() {
                    out.push(self.add_path(p));
                }
            }
        }
    }
}

fn target<'g>(root: &'g mut Group, stack: &'g mut [(i32, Group)]) -> &'g mut Group {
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
