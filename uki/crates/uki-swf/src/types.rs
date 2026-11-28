//! Basic SWF value types.

/// Rectangle in twips (1/20 px).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// 2D affine matrix: x' = a*x + c*y + tx, y' = b*x + d*y + ty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    /// `self` applied first, then `outer`.
    pub fn then(&self, outer: &Matrix) -> Matrix {
        Matrix {
            a: self.a * outer.a + self.b * outer.c,
            b: self.a * outer.b + self.b * outer.d,
            c: self.c * outer.a + self.d * outer.c,
            d: self.c * outer.b + self.d * outer.d,
            tx: self.tx * outer.a + self.ty * outer.c + outer.tx,
            ty: self.tx * outer.b + self.ty * outer.d + outer.ty,
        }
    }

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)
    }

    pub fn invert(&self) -> Matrix {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return Matrix::IDENTITY;
        }
        let (ia, ib, ic, id) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Matrix { a: ia, b: ib, c: ic, d: id, tx: -(ia * self.tx + ic * self.ty), ty: -(ib * self.tx + id * self.ty) }
    }
}

impl Default for Matrix {
    fn default() -> Self {
        Matrix::IDENTITY
    }
}

/// out = in * mult + add (add in 0..255 units), channels r, g, b, a.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorTransform {
    pub mult: [f32; 4],
    pub add: [f32; 4],
}

impl ColorTransform {
    pub const IDENTITY: ColorTransform = ColorTransform { mult: [1.0; 4], add: [0.0; 4] };

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// `self` applied first, then `outer`.
    pub fn then(&self, outer: &ColorTransform) -> ColorTransform {
        let mut r = ColorTransform::IDENTITY;
        for i in 0..4 {
            r.mult[i] = self.mult[i] * outer.mult[i];
            r.add[i] = self.add[i] * outer.mult[i] + outer.add[i];
        }
        r
    }

    pub fn apply(&self, c: Rgba) -> Rgba {
        let f = |v: u8, i: usize| -> u8 { (v as f32 * self.mult[i] + self.add[i]).round().clamp(0.0, 255.0) as u8 };
        Rgba { r: f(c.r, 0), g: f(c.g, 1), b: f(c.b, 2), a: f(c.a, 3) }
    }
}

impl Default for ColorTransform {
    fn default() -> Self {
        ColorTransform::IDENTITY
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Layer,
    Multiply,
    Screen,
    Lighten,
    Darken,
    Difference,
    Add,
    Subtract,
    Invert,
    Alpha,
    Erase,
    Overlay,
    HardLight,
}

impl BlendMode {
    pub fn from_swf(v: u8) -> BlendMode {
        match v {
            2 => BlendMode::Layer,
            3 => BlendMode::Multiply,
            4 => BlendMode::Screen,
            5 => BlendMode::Lighten,
            6 => BlendMode::Darken,
            7 => BlendMode::Difference,
            8 => BlendMode::Add,
            9 => BlendMode::Subtract,
            10 => BlendMode::Invert,
            11 => BlendMode::Alpha,
            12 => BlendMode::Erase,
            13 => BlendMode::Overlay,
            14 => BlendMode::HardLight,
            _ => BlendMode::Normal,
        }
    }
}
