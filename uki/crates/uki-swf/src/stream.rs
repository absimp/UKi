//! Little-endian byte + bit reader over an uncompressed SWF body.

use crate::types::{ColorTransform, Matrix, Rect, Rgba};

pub struct Stream<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bit_count: u8,
}

impl<'a> Stream<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Stream { data, pos: 0, bit_buf: 0, bit_count: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn seek(&mut self, pos: usize) {
        self.pos = pos;
        self.bit_count = 0;
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn align(&mut self) {
        self.bit_count = 0;
    }

    pub fn u8(&mut self) -> u8 {
        self.align();
        let v = self.data.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        v
    }

    pub fn u16(&mut self) -> u16 {
        let a = self.u8() as u16;
        let b = self.u8() as u16;
        a | (b << 8)
    }

    pub fn i16(&mut self) -> i16 {
        self.u16() as i16
    }

    pub fn u32(&mut self) -> u32 {
        let a = self.u16() as u32;
        let b = self.u16() as u32;
        a | (b << 16)
    }

    pub fn fixed8(&mut self) -> f32 {
        self.i16() as f32 / 256.0
    }

    pub fn fixed16(&mut self) -> f32 {
        self.u32() as i32 as f32 / 65536.0
    }

    pub fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }

    pub fn bytes(&mut self, n: usize) -> &'a [u8] {
        self.align();
        let end = (self.pos + n).min(self.data.len());
        let s = &self.data[self.pos..end];
        self.pos = end;
        s
    }

    pub fn string(&mut self) -> String {
        self.align();
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != 0 {
            self.pos += 1;
        }
        let s = String::from_utf8_lossy(&self.data[start..self.pos]).into_owned();
        self.pos += 1;
        s
    }

    pub fn ub(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            if self.bit_count == 0 {
                self.bit_buf = self.data.get(self.pos).copied().unwrap_or(0);
                self.pos += 1;
                self.bit_count = 8;
            }
            self.bit_count -= 1;
            v = (v << 1) | ((self.bit_buf >> self.bit_count) & 1) as u32;
        }
        v
    }

    pub fn sb(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        let v = self.ub(n);
        let shift = 32 - n;
        ((v << shift) as i32) >> shift
    }

    pub fn fb(&mut self, n: u32) -> f32 {
        self.sb(n) as f32 / 65536.0
    }

    pub fn flag(&mut self) -> bool {
        self.ub(1) != 0
    }

    pub fn rect(&mut self) -> Rect {
        self.align();
        let n = self.ub(5);
        let r = Rect { x_min: self.sb(n), x_max: self.sb(n), y_min: self.sb(n), y_max: self.sb(n) };
        self.align();
        r
    }

    pub fn matrix(&mut self) -> Matrix {
        self.align();
        let mut m = Matrix::IDENTITY;
        if self.flag() {
            let n = self.ub(5);
            m.a = self.fb(n);
            m.d = self.fb(n);
        }
        if self.flag() {
            let n = self.ub(5);
            m.b = self.fb(n);
            m.c = self.fb(n);
        }
        let n = self.ub(5);
        m.tx = self.sb(n) as f32;
        m.ty = self.sb(n) as f32;
        self.align();
        m
    }

    pub fn cxform(&mut self, with_alpha: bool) -> ColorTransform {
        self.align();
        let has_add = self.flag();
        let has_mult = self.flag();
        let n = self.ub(4);
        let mut c = ColorTransform::IDENTITY;
        if has_mult {
            c.mult[0] = self.sb(n) as f32 / 256.0;
            c.mult[1] = self.sb(n) as f32 / 256.0;
            c.mult[2] = self.sb(n) as f32 / 256.0;
            if with_alpha {
                c.mult[3] = self.sb(n) as f32 / 256.0;
            }
        }
        if has_add {
            c.add[0] = self.sb(n) as f32;
            c.add[1] = self.sb(n) as f32;
            c.add[2] = self.sb(n) as f32;
            if with_alpha {
                c.add[3] = self.sb(n) as f32;
            }
        }
        self.align();
        c
    }

    pub fn rgb(&mut self) -> Rgba {
        Rgba { r: self.u8(), g: self.u8(), b: self.u8(), a: 255 }
    }

    pub fn rgba(&mut self) -> Rgba {
        Rgba { r: self.u8(), g: self.u8(), b: self.u8(), a: self.u8() }
    }
}
