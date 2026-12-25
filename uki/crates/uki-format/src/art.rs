//! Vector artwork: what an item's drawing is made of.
//!
//! Coordinates are art pixels (1 unit = 1 output pixel at scale 1), Y down.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const BLACK: Rgba = Rgba(0, 0, 0, 255);
    pub fn rgb(rgb: u32) -> Rgba {
        Rgba((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
    }
    pub fn to_hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    pub fn from_hex(s: &str) -> Option<Rgba> {
        let s = s.trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        u32::from_str_radix(s, 16).ok().map(Rgba::rgb)
    }
}

/// 2D affine transform: x' = a*x + c*y + tx, y' = b*x + d*y + ty.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Affine(pub [f32; 6]);

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(x: f32, y: f32) -> Affine {
        Affine([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn scale(sx: f32, sy: f32) -> Affine {
        Affine([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }

    /// `self` applied first, then `outer`.
    /// The transform that undoes this one (identity if it flattens everything).
    pub fn inverse(&self) -> Affine {
        let [a, b, c, d, tx, ty] = self.0;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return Affine::IDENTITY;
        }
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Affine([ia, ib, ic, id, -(tx * ia + ty * ic), -(tx * ib + ty * id)])
    }

    pub fn then(&self, outer: &Affine) -> Affine {
        let [a, b, c, d, tx, ty] = self.0;
        let [oa, ob, oc, od, otx, oty] = outer.0;
        Affine([
            a * oa + b * oc,
            a * ob + b * od,
            c * oa + d * oc,
            c * ob + d * od,
            tx * oa + ty * oc + otx,
            tx * ob + ty * od + oty,
        ])
    }

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, tx, ty] = self.0;
        (a * x + c * y + tx, b * x + d * y + ty)
    }

    pub fn is_identity(&self) -> bool {
        *self == Affine::IDENTITY
    }

    /// How much wider this transform makes an outline: Flash draws a stroke with one width all along, scaled by the
    /// length the diagonal (1, 1) gets (over the square root of 2). Same as the average scale for plain scaling and
    /// turning; a slanted transform can make it much thinner. Measured against KKL's pictures.
    pub fn stroke_scale(&self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (((a + c) * (a + c) + (b + d) * (b + d)) / 2.0).sqrt()
    }

    /// The stretch of this transform in rough steps, for outline meshes kept between frames: how much longer its long axis
    /// is (quarter powers of two, 0 = even) and where that axis lies (32nds of a half turn). See `stretch`.
    pub fn stretch_steps(&self) -> (i32, i32) {
        let [a, b, c, d, ..] = self.0;
        let (p, q, r) = (a * a + b * b, c * c + d * d, a * c + b * d);
        let (mid, dev) = ((p + q) / 2.0, ((p - q) * (p - q) / 4.0 + r * r).sqrt());
        let ratio = ((mid + dev) / (mid - dev).max(mid * 1e-4)).sqrt();
        let k = (ratio.log2() * 4.0).round();
        if !(k >= 1.0) {
            return (0, 0);
        }
        let angle = 0.5 * (2.0 * r).atan2(p - q);
        (k as i32, ((angle * 32.0 / std::f32::consts::PI).round() as i32).rem_euclid(32))
    }

    /// The transform that stretches as `stretch_steps` says and does nothing else (its area stays). An outline has one
    /// width all along, so it is made from the path stretched by this, and placed with the inverse taken off its
    /// transform; made in the path's own space, a slanted transform would flatten the line too.
    pub fn stretch((k, angle): (i32, i32)) -> Affine {
        if k == 0 {
            return Affine::IDENTITY;
        }
        let g = 2f32.powf(k as f32 / 8.0);
        let (s, c) = (angle as f32 * std::f32::consts::PI / 32.0).sin_cos();
        let m = c * s * (g - 1.0 / g);
        Affine([c * c * g + s * s / g, m, m, s * s * g + c * c / g, 0.0, 0.0])
    }

    pub fn scale_factor(&self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }
}

impl Default for Affine {
    fn default() -> Self {
        Affine::IDENTITY
    }
}

/// Path commands. Points are flat pairs in art pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verb {
    Move,
    Line,
    Quad,
    Close,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Path {
    pub verbs: Vec<Verb>,
    pub points: Vec<f32>,
}

impl Path {
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.verbs.push(Verb::Move);
        self.points.extend([x, y]);
    }
    pub fn line_to(&mut self, x: f32, y: f32) {
        self.verbs.push(Verb::Line);
        self.points.extend([x, y]);
    }
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.verbs.push(Verb::Quad);
        self.points.extend([cx, cy, x, y]);
    }
    pub fn close(&mut self) {
        self.verbs.push(Verb::Close);
    }
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// Axis-aligned bounds (control points included, so slightly conservative).
    pub fn bounds(&self) -> Option<[f32; 4]> {
        if self.points.is_empty() {
            return None;
        }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in self.points.chunks_exact(2) {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
        Some(b)
    }
}

/// Where a color comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorRef {
    /// Exactly this color.
    Fixed(Rgba),
    /// The item's color slot `slot` (0-2), passed through tone `tone` (0 = as chosen).
    Slot { slot: u8, tone: u8 },
    /// The character's skin color, passed through a tone.
    Skin { tone: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Spread {
    #[default]
    Pad,
    Reflect,
    Repeat,
}

/// Gradients are defined in a unit space and mapped into path space by `transform`:
/// linear runs from x = -1 to x = 1; radial is the unit circle, with the focal point at (focal, 0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Paint {
    Solid(Rgba),
    Linear { transform: Affine, stops: Vec<(f32, Rgba)>, spread: Spread },
    Radial { transform: Affine, focal: f32, stops: Vec<(f32, Rgba)>, spread: Spread },
    /// a bitmap (`Art::images[image]`) placed by `transform` (image pixels -> path space); not recolorable
    Image { image: u32, transform: Affine, repeat: bool, smooth: bool },
}

/// A bitmap: premultiplied RGBA rows, `width * height * 4` bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// From straight (not premultiplied) RGBA, e.g. a decoded PNG.
    pub fn from_straight(width: u32, height: u32, mut rgba: Vec<u8>) -> Image {
        for p in rgba.chunks_mut(4) {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        Image { width, height, rgba }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// width in art pixels; anything thinner than 1 output pixel is drawn as a 1px hairline
    pub width: f32,
    pub round: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    /// A filled or stroked path. Gradients/colors are in the path's coordinate space.
    Shape { path: u32, paint: Paint, stroke: Option<Stroke> },
    Group(Group),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Group {
    pub transform: Affine,
    /// Everything inside is drawn in this single color (alpha kept): how color slots apply.
    pub recolor: Option<ColorRef>,
    /// 0..1 opacity multiplier
    pub alpha: f32,
    pub blend: Blend,
    /// Clip children to the union of these paths (indices into `Art::paths`, in this group's space).
    pub clip: Vec<u32>,
    pub children: Vec<Node>,
}

/// One drawing. Paths are stored once and referenced by index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Art {
    pub paths: Vec<Path>,
    pub root: Group,
    /// bitmaps used by `Paint::Image`
    #[serde(default)]
    pub images: Vec<Image>,
}

impl Art {
    /// Bounds of all drawn geometry in art space (control points included).
    pub fn bounds(&self) -> Option<[f32; 4]> {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        self.group_bounds(&self.root, &Affine::IDENTITY, &mut b);
        (b[0] <= b[2]).then_some(b)
    }

    fn group_bounds(&self, g: &Group, parent: &Affine, b: &mut [f32; 4]) {
        let m = g.transform.then(parent);
        for c in &g.children {
            match c {
                Node::Group(cg) => self.group_bounds(cg, &m, b),
                Node::Shape { path, .. } => {
                    if let Some(p) = self.paths.get(*path as usize) {
                        for pt in p.points.chunks_exact(2) {
                            let (x, y) = m.apply(pt[0], pt[1]);
                            b[0] = b[0].min(x);
                            b[1] = b[1].min(y);
                            b[2] = b[2].max(x);
                            b[3] = b[3].max(y);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transform with its stretch taken off is close to plain turning, mirroring and even scaling.
    #[test]
    fn stretch_comes_off() {
        for t in [[0.44, -1.4, -0.86, 0.88], [3.0, 0.0, 0.0, 0.5], [-0.35, -1.9, 0.83, -0.33], [1.0, 0.0, 0.0, 1.0], [-2.0, 0.1, 0.0, 2.0]] {
            let m = Affine([t[0], t[1], t[2], t[3], 5.0, 7.0]);
            let k = Affine::stretch(m.stretch_steps());
            let [a, b, c, d, tx, ty] = k.inverse().then(&m).0;
            let (x, y) = (a.hypot(b), c.hypot(d));
            assert!((x / y - 1.0).abs() < 0.25 && ((a * c + b * d) / (x * y)).abs() < 0.25, "{t:?}");
            assert_eq!((tx, ty), (5.0, 7.0));
        }
    }

    /// Outlines: plain scaling and turning give the scale, a slanted transform less than its average scale.
    #[test]
    fn outline_width() {
        assert!((Affine::scale(3.0, 3.0).stroke_scale() - 3.0).abs() < 1e-5);
        assert!((Affine([0.6, 0.8, -0.8, 0.6, 0.0, 0.0]).stroke_scale() - 1.0).abs() < 1e-5);
        assert!((Affine([0.44, -1.4, -0.86, 0.88, 0.0, 0.0]).stroke_scale() - 0.473).abs() < 0.01);
    }
}
