//! CPU rasterizer for UKi artwork, built on tiny-skia.

use tiny_skia as ts;
pub use tiny_skia::IntRect;
use uki_format::{Affine, Art, Blend, ColorRef, Group, Node, Paint, Path, Rgba, Spread, Tint, Verb};

/// Resolves color references while drawing.
pub trait Colors {
    /// Color for an item slot passed through a tone.
    fn slot(&self, slot: u8, tone: u8) -> Rgba;
    /// Skin color passed through a tone.
    fn skin(&self, tone: u8) -> Rgba;
}

/// Uses only the colors baked into the art (slot references fall back to grey).
pub struct NoColors;

impl Colors for NoColors {
    fn slot(&self, _: u8, _: u8) -> Rgba {
        Rgba(160, 160, 160, 255)
    }
    fn skin(&self, _: u8) -> Rgba {
        Rgba(250, 225, 205, 255)
    }
}

/// Supersampling factor for new canvases: above 1, shapes are drawn hard-edged at that many pixels per output pixel
/// and the caller averages blocks down (Flash resolves coverage for the whole scene, so two shapes sharing an edge
/// leave no seam; per-shape anti-aliasing lets the shape below bleed through).
/// Default 2 (2026-12-03: seams gone; pool solid 10,316 -> 9,420, preset sample 486 -> 343, same misses; 4 scored
/// worse than 2 and cost ~5x the CPU of 1).
pub static SUPERSAMPLE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(2);

pub fn supersample() -> u32 {
    let own = SUPERSAMPLE_HERE.with(|c| c.get());
    if own > 0 {
        return own;
    }
    SUPERSAMPLE.load(std::sync::atomic::Ordering::Relaxed).max(1)
}

std::thread_local! {
    /// this thread's supersampling while `with_supersample` runs (0 = the global one)
    static SUPERSAMPLE_HERE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Run `f` with renders started on this thread drawn at `ss` pixels per output pixel (1 = no supersampling: for
/// checks that compare small pictures, not for pictures people see). Other threads keep the global setting.
pub fn with_supersample<R>(ss: u32, f: impl FnOnce() -> R) -> R {
    let old = SUPERSAMPLE_HERE.with(|c| c.replace(ss.max(1)));
    let r = f();
    SUPERSAMPLE_HERE.with(|c| c.set(old));
    r
}

/// A target image (premultiplied RGBA) plus drawing helpers.
pub struct Canvas {
    pub pixmap: ts::Pixmap,
    pub antialias: bool,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas { pixmap: ts::Pixmap::new(width.max(1), height.max(1)).expect("canvas size"), antialias: supersample() == 1 }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    pub fn clear(&mut self, c: Rgba) {
        self.pixmap.fill(ts::Color::from_rgba8(c.0, c.1, c.2, c.3));
    }

    /// Draw an artwork with `transform` (art space -> canvas pixels), optionally clipped.
    pub fn draw_art(&mut self, art: &Art, transform: &Affine, colors: &dyn Colors, clip: Option<&ts::Mask>) {
        let prep = Prepared::new(art);
        self.draw_prepared(art, &prep, transform, colors, None, clip);
    }

    /// Draw an artwork whose paths were prepared once (much faster for repeated draws).
    pub fn draw_prepared(&mut self, art: &Art, prep: &Prepared, transform: &Affine, colors: &dyn Colors, tint: Option<&Tint>, clip: Option<&ts::Mask>) {
        let mut ctx = DrawCtx { art, cache: &prep.0, colors, aa: self.antialias, tint: tint.copied().filter(|t| !t.is_identity()) };
        ctx.group(&mut self.pixmap, &art.root, transform, None, clip, 1.0);
    }

    /// An empty (fully clipped) mask the size of the canvas.
    pub fn empty_mask(&self) -> ts::Mask {
        ts::Mask::new(self.width(), self.height()).expect("mask")
    }

    /// Add all fill geometry of an artwork to a mask (union).
    pub fn add_to_mask(&self, mask: &mut ts::Mask, art: &Art, prep: &Prepared, transform: &Affine) {
        fn walk(g: &Group, parent: &Affine, prep: &PathCache, mask: &mut ts::Mask, aa: bool) {
            let m = g.transform.then(parent);
            for c in &g.children {
                match c {
                    Node::Group(cg) => walk(cg, &m, prep, mask, aa),
                    Node::Shape { path, stroke: None, .. } => {
                        if let Some(p) = prep.get(*path) {
                            mask.fill_path(p, ts::FillRule::EvenOdd, false, to_ts(&m));
                        }
                    }
                    _ => {}
                }
            }
        }
        walk(&art.root, transform, &prep.0, mask, self.antialias);
    }

    /// Copy another canvas of the same width into this one starting at row y.
    pub fn paste_rows(&mut self, part: &Canvas, y: u32) {
        let row = self.width() as usize * 4;
        let start = y as usize * row;
        let src = part.pixmap.data();
        let n = src.len().min(self.pixmap.data().len() - start);
        self.pixmap.data_mut()[start..start + n].copy_from_slice(&src[..n]);
    }

    /// A transparent canvas of the given size with the same settings.
    pub fn layer_sized(&self, width: u32, height: u32) -> Canvas {
        let mut c = Canvas::new(width, height);
        c.antialias = self.antialias;
        c
    }

    /// A transparent layer the size of this canvas.
    pub fn layer(&self) -> Canvas {
        let mut c = Canvas::new(self.width(), self.height());
        c.antialias = self.antialias;
        c
    }

    /// Composite a smaller canvas onto this one with its top-left at (x, y).
    pub fn composite_at(&mut self, layer: &Canvas, x: i32, y: i32, blend: Blend) {
        let paint = ts::PixmapPaint {
            opacity: 1.0,
            blend_mode: match blend {
                Blend::Multiply => ts::BlendMode::Multiply,
                Blend::Screen => ts::BlendMode::Screen,
                Blend::Normal => ts::BlendMode::SourceOver,
            },
            quality: ts::FilterQuality::Nearest,
        };
        self.pixmap.draw_pixmap(x, y, layer.pixmap.as_ref(), &paint, ts::Transform::identity(), None);
    }

    /// Composite a layer onto this canvas.
    pub fn composite(&mut self, layer: &Canvas, blend: Blend, opacity: f32) {
        let paint = ts::PixmapPaint {
            opacity,
            blend_mode: match blend {
                Blend::Multiply => ts::BlendMode::Multiply,
                Blend::Screen => ts::BlendMode::Screen,
                Blend::Normal => ts::BlendMode::SourceOver,
            },
            quality: ts::FilterQuality::Nearest,
        };
        self.pixmap.draw_pixmap(0, 0, layer.pixmap.as_ref(), &paint, ts::Transform::identity(), None);
    }

    /// Build a clip mask from art paths (union), for clipping other drawings.
    pub fn mask_from(&self, art: &Art, paths: &[u32], transform: &Affine) -> Option<ts::Mask> {
        let cache = PathCache::new(art);
        let mut mask = ts::Mask::new(self.width(), self.height())?;
        let _ = &mut mask;
        let mut any = false;
        for &p in paths {
            if let Some(path) = cache.get(p) {
                mask.fill_path(path, ts::FillRule::EvenOdd, false, to_ts(transform));
                any = true;
            }
        }
        any.then_some(mask)
    }

    /// Straight-alpha RGBA8 (what game engines expect).
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixmap.data().len());
        for p in self.pixmap.pixels() {
            let c = p.demultiply();
            out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        out
    }

    pub fn encode_png(&self) -> Vec<u8> {
        self.pixmap.encode_png().unwrap_or_default()
    }
}

/// Paths of an artwork converted for drawing; build once per artwork and reuse.
pub struct Prepared(PathCache);

impl Prepared {
    pub fn new(art: &Art) -> Prepared {
        Prepared(PathCache::new(art))
    }
}

pub use tiny_skia::Mask;

struct PathCache {
    paths: Vec<Option<ts::Path>>,
    images: Vec<Option<ts::Pixmap>>,
}

impl PathCache {
    fn new(art: &Art) -> PathCache {
        let images = art.images.iter().map(|im| {
            let mut px = ts::Pixmap::new(im.width.max(1), im.height.max(1))?;
            if im.rgba.len() == px.data().len() {
                px.data_mut().copy_from_slice(&im.rgba);
            }
            Some(px)
        }).collect();
        PathCache { paths: art.paths.iter().map(build_path).collect(), images }
    }
    fn get(&self, i: u32) -> Option<&ts::Path> {
        self.paths.get(i as usize).and_then(|p| p.as_ref())
    }
}

fn build_path(p: &Path) -> Option<ts::Path> {
    let mut pb = ts::PathBuilder::new();
    let mut i = 0;
    for v in &p.verbs {
        match v {
            Verb::Move => {
                pb.move_to(p.points[i], p.points[i + 1]);
                i += 2;
            }
            Verb::Line => {
                pb.line_to(p.points[i], p.points[i + 1]);
                i += 2;
            }
            Verb::Quad => {
                pb.quad_to(p.points[i], p.points[i + 1], p.points[i + 2], p.points[i + 3]);
                i += 4;
            }
            Verb::Close => pb.close(),
        }
    }
    pb.finish()
}

fn to_ts(m: &Affine) -> ts::Transform {
    let [a, b, c, d, tx, ty] = m.0;
    ts::Transform::from_row(a, b, c, d, tx, ty)
}

struct DrawCtx<'a> {
    #[allow(dead_code)]
    art: &'a Art,
    cache: &'a PathCache,
    colors: &'a dyn Colors,
    aa: bool,
    tint: Option<Tint>,
}

impl DrawCtx<'_> {
    fn resolve(&self, c: &ColorRef) -> Rgba {
        match *c {
            ColorRef::Fixed(rgba) => rgba,
            ColorRef::Slot { slot, tone } => self.colors.slot(slot, tone),
            ColorRef::Skin { tone } => self.colors.skin(tone),
        }
    }

    fn group(&mut self, target: &mut ts::Pixmap, g: &Group, parent: &Affine, recolor: Option<Rgba>, clip: Option<&ts::Mask>, alpha: f32) {
        let m = g.transform.then(parent);
        let recolor = g.recolor.as_ref().map(|c| self.resolve(c)).or(recolor);
        let alpha = alpha * if g.alpha > 0.0 { g.alpha } else { 0.0 };
        if alpha <= 0.001 {
            return;
        }

        // clip: intersect with the incoming one
        let own_mask;
        let clip = if g.clip.is_empty() {
            clip
        } else {
            let mut mask = match clip {
                Some(c) => c.clone(),
                None => {
                    let mut full = ts::Mask::new(target.width(), target.height()).expect("mask");
                    full.data_mut().fill(255);
                    full
                }
            };
            let mut clip_mask = ts::Mask::new(target.width(), target.height()).expect("mask");
            for &p in &g.clip {
                if let Some(path) = self.cache.get(p) {
                    clip_mask.fill_path(path, ts::FillRule::EvenOdd, false, to_ts(&m));
                }
            }
            for (a, b) in mask.data_mut().iter_mut().zip(clip_mask.data()) {
                *a = ((*a as u16 * *b as u16) / 255) as u8;
            }
            own_mask = mask;
            Some(&own_mask)
        };

        if g.blend != Blend::Normal {
            // draw the group into its own layer, then composite with the blend mode
            let mut layer = ts::Pixmap::new(target.width(), target.height()).expect("layer");
            for child in &g.children {
                self.node(&mut layer, child, &m, recolor, clip, 1.0);
            }
            let paint = ts::PixmapPaint {
                opacity: alpha,
                blend_mode: match g.blend {
                    Blend::Multiply => ts::BlendMode::Multiply,
                    Blend::Screen => ts::BlendMode::Screen,
                    Blend::Normal => ts::BlendMode::SourceOver,
                },
                quality: ts::FilterQuality::Nearest,
            };
            target.draw_pixmap(0, 0, layer.as_ref(), &paint, ts::Transform::identity(), None);
            return;
        }
        for child in &g.children {
            self.node(target, child, &m, recolor, clip, alpha);
        }
    }

    fn node(&mut self, target: &mut ts::Pixmap, n: &Node, m: &Affine, recolor: Option<Rgba>, clip: Option<&ts::Mask>, alpha: f32) {
        match n {
            Node::Group(g) => self.group(target, g, m, recolor, clip, alpha),
            Node::Shape { path, paint, stroke } => {
                let Some(p) = self.cache.get(*path) else { return };
                let shader = match paint {
                    // bitmaps keep their own colours (no recolor/tint), only the opacity
                    Paint::Image { image, transform, repeat, smooth } => {
                        let Some(Some(px)) = self.cache.images.get(*image as usize) else { return };
                        let spread = if *repeat { ts::SpreadMode::Repeat } else { ts::SpreadMode::Pad };
                        let q = if *smooth { ts::FilterQuality::Bilinear } else { ts::FilterQuality::Nearest };
                        ts::Pattern::new(px.as_ref(), spread, q, alpha, to_ts(transform))
                    }
                    _ => match make_shader(paint, recolor, alpha, self.tint.as_ref()) {
                        Some(s) => s,
                        None => return,
                    },
                };
                let paint = ts::Paint { shader, anti_alias: self.aa, ..Default::default() };
                let tr = to_ts(m);
                match stroke {
                    None => target.fill_path(p, &paint, ts::FillRule::EvenOdd, tr, clip),
                    Some(s) => {
                        // Flash strokes in device space with ONE width for the whole matrix (`stroke_scale`), not the
                        // local stroke squashed by the matrix: a shape flattened by its matrix keeps its lines. Never
                        // thinner than one output pixel (0 = hairline)
                        let device = s.width * m.stroke_scale();
                        let px = supersample() as f32;
                        let width = if device < px { if px > 1.0 { px } else { 0.0 } } else { device };
                        let cap = if s.round { ts::LineCap::Round } else { ts::LineCap::Butt };
                        let join = if s.round { ts::LineJoin::Round } else { ts::LineJoin::Miter };
                        let st = ts::Stroke { width, line_cap: cap, line_join: join, ..Default::default() };
                        if let Some(dp) = p.clone().transform(tr) {
                            target.stroke_path(&dp, &paint, &st, ts::Transform::identity(), clip);
                        }
                    }
                }
            }
        }
    }
}

fn color(c: Rgba, alpha: f32) -> ts::Color {
    ts::Color::from_rgba8(c.0, c.1, c.2, ((c.3 as f32) * alpha).round().clamp(0.0, 255.0) as u8)
}

fn apply_tint(c: Rgba, t: Option<&Tint>) -> Rgba {
    match t {
        None => c,
        Some(t) => {
            let f = |v: u8, i: usize| (v as f32 * t.mult[i] + t.add[i]).round().clamp(0.0, 255.0) as u8;
            Rgba(f(c.0, 0), f(c.1, 1), f(c.2, 2), f(c.3, 3))
        }
    }
}

fn make_shader(p: &Paint, recolor: Option<Rgba>, alpha: f32, tint: Option<&Tint>) -> Option<ts::Shader<'static>> {
    let col = |c: Rgba| {
        let c = match recolor {
            Some(r) => Rgba(r.0, r.1, r.2, c.3),
            None => c,
        };
        color(apply_tint(c, tint), alpha)
    };
    let spread = |s: Spread| match s {
        Spread::Pad => ts::SpreadMode::Pad,
        Spread::Reflect => ts::SpreadMode::Reflect,
        Spread::Repeat => ts::SpreadMode::Repeat,
    };
    match p {
        Paint::Image { .. } => None,
        Paint::Solid(c) => {
            let c = col(*c);
            if c.alpha() <= 0.0 {
                None
            } else {
                Some(ts::Shader::SolidColor(c))
            }
        }
        Paint::Linear { transform, stops, spread: sp } => {
            if stops.len() == 1 {
                return Some(ts::Shader::SolidColor(col(stops[0].1)));
            }
            let stops: Vec<_> = stops.iter().map(|(t, c)| ts::GradientStop::new(*t, col(*c))).collect();
            ts::LinearGradient::new(ts::Point::from_xy(-1.0, 0.0), ts::Point::from_xy(1.0, 0.0), stops, spread(*sp), to_ts(transform))
        }
        Paint::Radial { transform, focal, stops, spread: sp } => {
            if stops.len() == 1 {
                return Some(ts::Shader::SolidColor(col(stops[0].1)));
            }
            let stops: Vec<_> = stops.iter().map(|(t, c)| ts::GradientStop::new(*t, col(*c))).collect();
            ts::RadialGradient::new(ts::Point::from_xy(*focal, 0.0), 0.0, ts::Point::from_xy(0.0, 0.0), 1.0, stops, spread(*sp), to_ts(transform))
        }
    }
}

/// A pack bitmap as PNG bytes (for vector exports that embed it).
pub fn image_png(im: &uki_format::Image) -> Vec<u8> {
    let Some(mut px) = ts::Pixmap::new(im.width.max(1), im.height.max(1)) else { return Vec::new() };
    if im.rgba.len() == px.data().len() {
        px.data_mut().copy_from_slice(&im.rgba);
    }
    px.encode_png().unwrap_or_default()
}
