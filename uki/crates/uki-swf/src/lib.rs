//! Minimal SWF reader for vector art: shapes, sprites (timelines), bitmaps and AS3 class links.
//! ActionScript bytecode is skipped.

mod morph;
mod shape;
mod stream;
mod types;

use std::collections::HashMap;
use std::io::Read;

pub use shape::{Fill, Gradient, GradientKind, LineStyle, Seg, Shape, ShapeFill, ShapeLayer, ShapeStroke};
use stream::Stream;
pub use types::{BlendMode, ColorTransform, Matrix, Rect, Rgba};

#[derive(Debug)]
pub enum Error {
    NotSwf,
    Decompress(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotSwf => write!(f, "not a SWF file"),
            Error::Decompress(e) => write!(f, "decompression failed: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Contents of a PlaceObject tag; `None` means "not specified".
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub depth: u16,
    pub is_move: bool,
    pub character: Option<u16>,
    pub matrix: Option<Matrix>,
    pub color: Option<ColorTransform>,
    pub name: Option<String>,
    pub clip_depth: Option<u16>,
    pub blend: Option<BlendMode>,
    pub has_filters: bool,
    pub visible: Option<bool>,
    pub ratio: Option<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub label: Option<String>,
    pub places: Vec<Place>,
    pub removes: Vec<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct Sprite {
    pub id: u16,
    pub frames: Vec<Frame>,
}

#[derive(Clone, Debug)]
pub struct Bitmap {
    pub id: u16,
    pub width: u32,
    pub height: u32,
    /// premultiplied RGBA
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub enum Character {
    Shape(Shape),
    Sprite(Sprite),
    Bitmap(Bitmap),
    /// text, buttons, morph shapes...: drawn as nothing
    Other(u16),
}

pub struct Movie {
    pub name: String,
    pub version: u8,
    pub characters: HashMap<u16, Character>,
    pub root: Sprite,
    /// AS3 class name -> character id
    pub classes: HashMap<String, u16>,
    morphs: HashMap<u16, morph::MorphShape>,
    /// ids of the shape characters made from morph shapes at a placement's ratio
    pub morph_made: std::collections::HashSet<u16>,
}

impl Movie {
    pub fn load_file(path: &std::path::Path) -> Result<Movie, Box<dyn std::error::Error>> {
        let bytes = std::fs::read(path)?;
        let mut m = Movie::load(&bytes)?;
        m.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(m)
    }

    pub fn load(file: &[u8]) -> Result<Movie, Error> {
        if file.len() < 8 || file[1] != b'W' || file[2] != b'S' {
            return Err(Error::NotSwf);
        }
        let version = file[3];
        let length = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
        let body: Vec<u8> = match file[0] {
            b'F' => file[8..].to_vec(),
            b'C' => {
                let mut out = Vec::with_capacity(length);
                flate2::read::ZlibDecoder::new(&file[8..]).read_to_end(&mut out).map_err(|e| Error::Decompress(e.to_string()))?;
                out
            }
            b'Z' => {
                // ZWS: [8..12] compressed length, [12..17] LZMA props, then raw stream (no size field).
                // lzma-rs wants the classic header: props(5) + unpacked size(8).
                let mut stream = Vec::with_capacity(file.len() + 8);
                stream.extend_from_slice(&file[12..17]);
                stream.extend_from_slice(&((length - 8) as u64).to_le_bytes());
                stream.extend_from_slice(&file[17..]);
                let mut out = Vec::with_capacity(length);
                lzma_rs::lzma_decompress(&mut &stream[..], &mut out).map_err(|e| Error::Decompress(format!("{e:?}")))?;
                out
            }
            _ => return Err(Error::NotSwf),
        };

        let mut movie = Movie { name: String::new(), version, characters: HashMap::new(), root: Sprite::default(), classes: HashMap::new(), morphs: HashMap::new(), morph_made: Default::default() };
        let mut s = Stream::new(&body);
        s.rect();
        s.u16(); // frame rate
        s.u16(); // frame count
        let end = s.len();
        let mut root = Sprite::default();
        movie.read_timeline(&mut s, end, &mut root);
        movie.root = root;
        movie.resolve_morphs();
        Ok(movie)
    }

    fn read_timeline(&mut self, s: &mut Stream, end: usize, sprite: &mut Sprite) {
        let mut frame = Frame::default();
        while s.pos() < end {
            let code_len = s.u16();
            let code = code_len >> 6;
            let mut len = (code_len & 0x3F) as usize;
            if len == 0x3F {
                len = s.u32() as usize;
            }
            let tag_start = s.pos();
            let tag_end = (tag_start + len).min(end);
            match code {
                0 => {
                    s.seek(tag_end);
                    break;
                }
                1 => sprite.frames.push(std::mem::take(&mut frame)),
                4 => {
                    let character = Some(s.u16());
                    let depth = s.u16();
                    let matrix = Some(s.matrix());
                    let color = if s.pos() < tag_end { Some(s.cxform(false)) } else { None };
                    frame.places.push(Place { depth, character, matrix, color, ..Default::default() });
                }
                26 | 70 => frame.places.push(read_place(s, code == 70)),
                5 => {
                    s.u16();
                    frame.removes.push(s.u16());
                }
                28 => frame.removes.push(s.u16()),
                43 => {
                    if frame.label.is_none() {
                        frame.label = Some(s.string());
                    }
                }
                2 | 22 | 32 | 83 => {
                    let v = match code {
                        2 => 1,
                        22 => 2,
                        32 => 3,
                        _ => 4,
                    };
                    let sub = Stream::new(&s.data()[tag_start..tag_end]);
                    let mut sub = sub;
                    let shape = shape::read_shape(&mut sub, v);
                    self.characters.insert(shape.id, Character::Shape(shape));
                }
                46 | 84 => {
                    let m = morph::read_morph(&s.data()[tag_start..tag_end], code == 84);
                    self.characters.entry(m.id).or_insert(Character::Other(m.id));
                    self.morphs.insert(m.id, m);
                }
                39 => {
                    let id = s.u16();
                    s.u16();
                    let mut sp = Sprite { id, frames: Vec::new() };
                    self.read_timeline(s, tag_end, &mut sp);
                    if sp.frames.is_empty() {
                        sp.frames.push(Frame::default());
                    }
                    self.characters.insert(id, Character::Sprite(sp));
                }
                20 | 36 => {
                    if let Some(b) = read_lossless(&s.data()[tag_start..tag_end], code == 36) {
                        self.characters.insert(b.id, Character::Bitmap(b));
                    }
                }
                76 | 56 => {
                    let n = s.u16();
                    for _ in 0..n {
                        let id = s.u16();
                        let name = s.string();
                        if id != 0 && (code == 76 || !self.classes.contains_key(&name)) {
                            self.classes.insert(name, id);
                        }
                    }
                }
                6 | 7 | 10 | 11 | 14 | 21 | 33 | 34 | 35 | 37 | 48 | 60 | 75 | 90 => {
                    if len >= 2 {
                        let id = s.u16();
                        self.characters.entry(id).or_insert(Character::Other(id));
                    }
                }
                _ => {}
            }
            s.seek(tag_end);
        }
        if !frame.places.is_empty() || !frame.removes.is_empty() || frame.label.is_some() {
            sprite.frames.push(frame);
        }
    }

    /// Every (morph shape, ratio) a placement uses becomes a plain shape character with a new id; the
    /// placement points at it (a later move that only changes the ratio switches character).
    fn resolve_morphs(&mut self) {
        if self.morphs.is_empty() {
            return;
        }
        let mut next = self.characters.keys().copied().max().unwrap_or(0) as u32 + 1;
        let mut made: HashMap<(u16, u16), u16> = HashMap::new();
        let mut new_shapes: Vec<(u16, Shape)> = Vec::new();
        let morphs = &self.morphs;
        let mut fix = |sprite: &mut Sprite| {
            let mut state: HashMap<u16, (u16, u16)> = HashMap::new(); // depth -> (character, ratio)
            for f in &mut sprite.frames {
                for d in &f.removes {
                    state.remove(d);
                }
                for p in &mut f.places {
                    let cur = match (p.character, state.get(&p.depth).copied()) {
                        (Some(c), _) => (c, p.ratio.unwrap_or(0)),
                        (None, Some((c, r))) => (c, p.ratio.unwrap_or(r)),
                        (None, None) => continue,
                    };
                    state.insert(p.depth, cur);
                    let Some(m) = morphs.get(&cur.0) else { continue };
                    if p.character.is_none() && p.ratio.is_none() {
                        continue;
                    }
                    let id = *made.entry(cur).or_insert_with(|| {
                        let id = next.min(u16::MAX as u32) as u16;
                        next += 1;
                        new_shapes.push((id, m.at(cur.1, id)));
                        id
                    });
                    p.character = Some(id);
                }
            }
        };
        let ids: Vec<u16> = self.characters.iter().filter(|(_, c)| matches!(c, Character::Sprite(_))).map(|(k, _)| *k).collect();
        let mut ids = ids;
        ids.sort_unstable(); // new ids must not depend on hash order: recordings store them
        for id in ids {
            if let Some(Character::Sprite(sp)) = self.characters.get_mut(&id) {
                fix(sp);
            }
        }
        fix(&mut self.root);
        for (id, shape) in new_shapes {
            self.morph_made.insert(id);
            self.characters.insert(id, Character::Shape(shape));
        }
    }

    pub fn class(&self, name: &str) -> Option<&Character> {
        self.classes.get(name).and_then(|id| self.characters.get(id))
    }
}

fn read_place(s: &mut Stream, v3: bool) -> Place {
    let f1 = s.u8();
    let f2 = if v3 { s.u8() } else { 0 };
    let mut p = Place { is_move: f1 & 0x01 != 0, ..Default::default() };
    p.depth = s.u16();
    if f2 & 0x08 != 0 || (f2 & 0x10 != 0 && f1 & 0x02 != 0) {
        s.string(); // class name
    }
    if f1 & 0x02 != 0 {
        p.character = Some(s.u16());
    }
    if f1 & 0x04 != 0 {
        p.matrix = Some(s.matrix());
    }
    if f1 & 0x08 != 0 {
        p.color = Some(s.cxform(true));
    }
    if f1 & 0x10 != 0 {
        p.ratio = Some(s.u16());
    }
    if f1 & 0x20 != 0 {
        p.name = Some(s.string());
    }
    if f1 & 0x40 != 0 {
        p.clip_depth = Some(s.u16());
    }
    if f2 & 0x01 != 0 {
        p.has_filters = true;
        skip_filters(s);
    }
    if f2 & 0x02 != 0 {
        p.blend = Some(BlendMode::from_swf(s.u8()));
    }
    if f2 & 0x04 != 0 {
        s.u8(); // cache as bitmap
    }
    if f2 & 0x20 != 0 {
        p.visible = Some(s.u8() != 0);
        s.rgba();
    }
    p
}

/// UKi doesn't render filters (engines do that better); we only need to step over them.
fn skip_filters(s: &mut Stream) {
    let n = s.u8();
    for _ in 0..n {
        match s.u8() {
            0 => drop(s.bytes(4 + 4 * 4 + 2 + 1)),     // drop shadow
            1 => drop(s.bytes(4 + 4 + 1)),             // blur
            2 => drop(s.bytes(4 + 4 + 4 + 2 + 1)),     // glow
            3 => drop(s.bytes(4 + 4 + 4 * 4 + 2 + 1)), // bevel
            4 | 7 => {
                let nc = s.u8() as usize;
                drop(s.bytes(nc * 5 + 4 * 4 + 2 + 1));
            }
            5 => {
                let (x, y) = (s.u8() as usize, s.u8() as usize);
                drop(s.bytes(8 + x * y * 4 + 4 + 1));
            }
            6 => drop(s.bytes(80)),
            _ => {}
        }
    }
}

fn read_lossless(tag: &[u8], alpha: bool) -> Option<Bitmap> {
    let mut s = Stream::new(tag);
    let id = s.u16();
    let format = s.u8();
    let width = s.u16() as u32;
    let height = s.u16() as u32;
    let table = if format == 3 { s.u8() as usize + 1 } else { 0 };
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&tag[s.pos()..]).read_to_end(&mut raw).ok()?;
    let n = (width * height) as usize;
    let mut px = vec![0u8; n * 4];
    match format {
        3 => {
            let entry = if alpha { 4 } else { 3 };
            let row = ((width + 3) & !3) as usize;
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let ci = *raw.get(table * entry + y * row + x)? as usize;
                    if ci >= table {
                        continue;
                    }
                    let o = (y * width as usize + x) * 4;
                    let t = ci * entry;
                    px[o..o + 3].copy_from_slice(&raw[t..t + 3]);
                    px[o + 3] = if alpha { raw[t + 3] } else { 255 };
                }
            }
        }
        5 => {
            for i in 0..n {
                let o = i * 4;
                px[o] = *raw.get(o + 1)?;
                px[o + 1] = raw[o + 2];
                px[o + 2] = raw[o + 3];
                px[o + 3] = if alpha { raw[o] } else { 255 };
            }
        }
        _ => return None,
    }
    Some(Bitmap { id, width, height, rgba: px })
}
