//! UKi engine: applies a character's choices to a pack's rig and renders the result.

use std::collections::HashMap;

use uki_format::{Affine, Blend, NodeKind, Pack, RigNode, Tint};
use uki_render::{Canvas, Mask, NoColors, Prepared};

mod build;
mod conds;
mod formula;
mod frames;
mod pieces;
mod order;
mod hits;
mod copies;
mod draw;
mod layers;
mod svg;
mod drawlist;
pub use drawlist::{DrawCmd, DrawList, DrawPaint};
mod seethrough;
pub use seethrough::MAX_SEE_THROUGH;
pub use svg::Svg;
pub use layers::{Layer, Layers};
mod character;
mod util;
#[allow(unused_imports)]
pub(crate) use draw::*;
#[allow(unused_imports)]
pub(crate) use util::*;


/// What a character is: chosen option per tab (tabs not listed keep the pack default).
#[derive(Clone, Debug, Default)]
pub struct Character {
    pub options: HashMap<String, u32>,
    /// worn switch per tab; not listed = worn when a non-default option is chosen, else as in the pack
    pub worn: HashMap<String, bool>,
    /// settings per tab besides the option, e.g. settings["Bangs"]["depth"] = 1 (not listed = default)
    pub settings: HashMap<String, HashMap<String, i32>>,
    /// custom colors per tab and slot (None = keep the item's default)
    pub colors: HashMap<String, [Option<uki_format::Rgba>; 3]>,
    /// slider values (not listed = the pack's default)
    pub sliders: HashMap<String, i32>,
    /// worn copies of multi-copy accessories (ribbons, hairpieces, belts, marks), in stacking order
    pub copies: Vec<AccessoryCopy>,
    /// frames for pieces by path (outer pieces first): the state of KKL's self-playing clips at one moment
    /// (frames, not animations: a caller or a check gives the frame it wants)
    pub frames: Vec<(String, u16)>,
    /// opacity per piece by path (0..1), set on the piece like Flash's `alpha` (outer pieces first); for
    /// half-transparent sleeves, ghost overlays and the like
    pub alphas: Vec<(String, f32)>,
}

/// One worn copy of a pack accessory family.
#[derive(Clone, Debug, Default)]
pub struct AccessoryCopy {
    pub family: String,
    pub option: u32,
    /// attach point (`AttachPoint::value`); None = the family's default
    pub attach: Option<i32>,
    /// which sides: 0 = both, 1 = side 1 only, 2 = side 0 only (KKL's numbers)
    pub sides: u8,
    /// layer depth value; None = the family's default
    pub depth: Option<i32>,
    /// slider values (not listed = default)
    pub sliders: HashMap<String, i32>,
    /// custom colors per slot (None = the option's own)
    pub colors: [Option<uki_format::Rgba>; 3],
    /// the copy's line colour (the family's `line_pieces`; KKL BeltLine); None = the art's own
    pub line_color: Option<uki_format::Rgba>,
    /// KKL's "turn" switch of hairpieces: with the head's tilt the piece turns further against it
    pub turn: bool,
    /// copy settings picking frames (`line` 0-5, `extra`; see `FrameRule`; not listed = the rule's default)
    pub settings: HashMap<String, i32>,
}

pub struct RenderOptions {
    /// 1.0 = art pixels
    pub scale: f32,
    /// transparent border in output pixels
    pub padding: u32,
    /// render threads; 0 = one per CPU core
    pub threads: usize,
    /// only a square window around one rig node (portraits, close-ups); None = the whole character
    pub focus: Option<Focus>,
    /// a fixed picture size with the character's anchor at a fixed point (steady sprites while poses change
    /// the outline); None = trimmed to the character
    pub canvas: Option<CanvasSpec>,
}

/// Output `width` x `height` pixels with the character's anchor (its origin) at (`x`, `y`).
#[derive(Clone, Copy, Debug)]
pub struct CanvasSpec {
    pub width: u32,
    pub height: u32,
    pub x: f32,
    pub y: f32,
}

/// A square window around a rig node's origin, in art pixels (output size = `size * scale`).
#[derive(Clone, Debug)]
pub struct Focus {
    /// node path, e.g. the pack's head node
    pub node: String,
    /// side of the square
    pub size: f32,
    /// window centre relative to the centre of what the node draws (character space, before scaling)
    pub dx: f32,
    pub dy: f32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { scale: 0.5, padding: 4, threads: 0, focus: None, canvas: None }
    }
}

/// A rendered character: straight-alpha RGBA8, rows top to bottom.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// where the character's anchor (its origin) landed, in image pixels
    pub origin: (f32, f32),
    canvas: Canvas,
}

impl Image {
    pub fn to_png(&self) -> Vec<u8> {
        self.canvas.encode_png()
    }
}

pub struct Engine {
    pack: Pack,
    prepared: Vec<Prepared>,
    /// per shape: bounds in its own space
    shape_bounds: Vec<Option<[f32; 4]>>,
    /// tab indices in apply order: a tab with variants comes after the tabs they depend on
    order: Vec<usize>,
    /// per `option_sets` rule: its value and condition formulas, parsed once
    formulas: Vec<(Option<uki_format::expr::Expr>, Option<uki_format::expr::Expr>)>,
    /// which item owns which piece, from the last few layered renders, newest first (`layers::LayerCache`)
    layer_cache: std::sync::Mutex<Vec<layers::LayerCache>>,
    /// the pack's readable names, both ways
    names: uki_format::NameMap,
    /// tabs, sliders, inputs and accessory families by name (first of a name), and rule indices by stage
    index: Index,
}

#[derive(Default)]
struct Index {
    tabs: HashMap<String, usize>,
    sliders: HashMap<String, usize>,
    inputs: HashMap<String, usize>,
    accessories: HashMap<String, usize>,
    stages: HashMap<String, Vec<usize>>,
    /// every ancestor path of a colour binding's path -> (tab, option) pairs with such a binding, tabs in pack order
    binding_under: HashMap<String, Vec<(usize, usize)>>,
}

impl Index {
    fn new(pack: &Pack) -> Index {
        fn first<T>(items: &[T], name: impl Fn(&T) -> &str) -> HashMap<String, usize> {
            let mut m = HashMap::new();
            for (i, x) in items.iter().enumerate() {
                m.entry(name(x).to_string()).or_insert(i);
            }
            m
        }
        let mut stages: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, r) in pack.option_sets.iter().enumerate() {
            stages.entry(r.stage.clone()).or_default().push(i);
        }
        let mut binding_under: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (ti, t) in pack.tabs.iter().enumerate() {
            for (oi, bs) in t.bindings.iter().enumerate() {
                for b in bs {
                    let mut at = 0;
                    while let Some(k) = b.path[at..].find('/') {
                        let v = binding_under.entry(b.path[..at + k].to_string()).or_default();
                        if v.last() != Some(&(ti, oi)) {
                            v.push((ti, oi));
                        }
                        at += k + 1;
                    }
                }
            }
        }
        Index {
            binding_under,
            tabs: first(&pack.tabs, |t| &t.name),
            sliders: first(&pack.sliders, |t| &t.name),
            inputs: first(&pack.inputs, |t| &t.name),
            accessories: first(&pack.accessories, |t| &t.name),
            stages,
        }
    }
}

impl Engine {
    pub fn new(pack: Pack) -> Engine {
        let prepared = pack.shapes.iter().map(Prepared::new).collect();
        let shape_bounds = pack.shapes.iter().map(|a| a.bounds()).collect();
        let order = apply_order(&pack);
        // a formula that does not parse is a pack fault the converter refuses; here it only switches its rule off
        let parse = |t: &Option<String>| t.as_deref().map(|t| uki_format::expr::Expr::parse(t).unwrap_or(uki_format::expr::Expr::Call("unparsed".into(), Vec::new())));
        let formulas = pack.option_sets.iter().map(|r| (parse(&r.expr), parse(&r.when_expr))).collect();
        let names = uki_format::NameMap::new(&pack.names);
        let index = Index::new(&pack);
        Engine { pack, prepared, shape_bounds, order, formulas, layer_cache: std::sync::Mutex::new(Vec::new()), names, index }
    }

    pub(crate) fn tab_named(&self, name: &str) -> Option<&uki_format::Tab> {
        self.index.tabs.get(name).map(|&i| &self.pack.tabs[i])
    }

    pub(crate) fn slider_named(&self, name: &str) -> Option<&uki_format::Slider> {
        self.index.sliders.get(name).map(|&i| &self.pack.sliders[i])
    }

    pub(crate) fn input_named(&self, name: &str) -> Option<&uki_format::SliderInput> {
        self.index.inputs.get(name).map(|&i| &self.pack.inputs[i])
    }

    pub(crate) fn accessory_named(&self, name: &str) -> Option<&uki_format::Accessory> {
        self.index.accessories.get(name).map(|&i| &self.pack.accessories[i])
    }

    /// (tab, option) pairs with a colour binding somewhere under `path`, tabs in pack order.
    pub(crate) fn bindings_under(&self, path: &str) -> &[(usize, usize)] {
        self.index.binding_under.get(path).map_or(&[], |v| v.as_slice())
    }

    /// Indices of the rules of one stage, in pack order.
    pub(crate) fn stage_rules(&self, stage: &str) -> &[usize] {
        self.index.stages.get(stage).map_or(&[], |v| v.as_slice())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Engine, String> {
        Ok(Engine::new(Pack::from_bytes(bytes)?))
    }

    /// Whether `name` is a slider of the pack (or a number input rules read).
    pub fn is_slider(&self, name: &str) -> bool {
        self.index.sliders.contains_key(name) || self.index.inputs.contains_key(name)
    }

    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    /// Readable names for code (the wrappers' JSON) and the pack's own, both ways.
    pub fn names(&self) -> &uki_format::NameMap {
        &self.names
    }

    /// A new character as the base wears it: the pack's default accessory copies, everything else at defaults.
    pub fn default_character(&self) -> Character {
        let mut ch = Character::default();
        for d in &self.pack.default_copies {
            ch.copies.push(AccessoryCopy {
                family: d.family.clone(),
                option: d.option,
                attach: Some(d.attach),
                sides: d.sides,
                depth: Some(d.depth),
                sliders: d.sliders.iter().map(|(k, v)| (k.clone(), *v)).collect(),
                colors: [None; 3],
                line_color: None,
                turn: d.turn,
                settings: HashMap::new(),
            });
        }
        ch
    }
}

/// A debugging environment variable, read once per name (reading the environment is slow on Windows and some of
/// these sit in per-piece loops).
pub(crate) fn env(name: &'static str) -> Option<&'static str> {
    static CACHE: std::sync::Mutex<Vec<(&'static str, Option<&'static str>)>> = std::sync::Mutex::new(Vec::new());
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = c.iter().find(|(n, _)| *n == name) {
        return *v;
    }
    let v: Option<&'static str> = std::env::var(name).ok().map(|s| &*Box::leak(s.into_boxed_str()));
    c.push((name, v));
    v
}
