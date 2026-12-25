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
mod outfit;
mod hits;
mod copies;
mod draw;
mod layers;
mod svg;
mod svg_hidden;
mod drawlist;
mod drawlayers;
pub use drawlayers::{DrawLayer, DrawLayers, MAX_EXACT_MIX};
mod isolate;
pub use isolate::{shown_frame, PoseSearch};
pub use drawlist::{DrawCmd, DrawList, DrawPaint};
pub use uki_render::with_supersample;
mod seethrough;
mod links;
mod effects;
mod patterns;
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
    pub colors: HashMap<String, uki_format::Colors>,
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
    /// tan lines: (tab, option, amount 0..1) - the skin is tanned towards the tan colour by the largest amount and
    /// stays untanned inside each item's shape (worn or not); a smaller amount keeps less of its shape untanned
    pub tan_lines: Vec<(String, u32, f32)>,
    /// effects shown (`Stack::effects`), in order (later ones on top in the same place)
    pub effects: Vec<EffectUse>,
    /// patterns laid over items' coloured pieces, in order (later ones on top)
    pub patterns: Vec<PatternUse>,
    /// body parts in their own skin colour (`Stack::body_parts` by name), in order: a later entry wins where parts
    /// overlap (a whole arm, then its hand in another colour); shading follows as for the skin colour
    pub part_colors: Vec<(String, uki_format::Rgba)>,
    /// paint: skin in the shape of items (worn or not), towards a colour, under every item (`Paint`)
    pub paint: Vec<Paint>,
    /// a colour over the whole character (a silhouette, a night or flash tint)
    pub overlay: Option<Overlay>,
    /// tabs and accessory families whose items are drawn on their own terms: needs count as met, nothing they do when
    /// another item has a tag happens, no place to sit on is asked for. For editors and item pictures.
    pub draw_anyway: Vec<String>,
}

/// A colour over the whole character (`Character::overlay`), outlines and items included. Per colour channel, with
/// `c` the character's and `o` the overlay's: see `OverlayMode`. Rules read the name `overlay` (1 while there is one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overlay {
    pub mode: OverlayMode,
    pub color: uki_format::Rgba,
    /// 0..1
    pub amount: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayMode {
    /// from the character's colours to the overlay's: c * (1 - amount) + o * amount
    Mix,
    /// both added, then both dimmed: (c + o) * amount
    Dim,
    /// the character dimmed, the overlay added in full: c * amount + o
    Light,
    /// the character taken away from the overlay: o - c * amount
    Invert,
}

impl OverlayMode {
    pub const ALL: [(OverlayMode, &'static str); 4] =
        [(OverlayMode::Mix, "mix"), (OverlayMode::Dim, "dim"), (OverlayMode::Light, "light"), (OverlayMode::Invert, "invert")];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(m, _)| *m == self).map_or("mix", |(_, n)| n)
    }

    pub fn from_name(name: &str) -> Option<OverlayMode> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(m, _)| *m)
    }
}

impl Overlay {
    pub fn tint(&self) -> uki_format::Tint {
        let a = self.amount.clamp(0.0, 1.0);
        let (mult, add) = match self.mode {
            OverlayMode::Mix => (1.0 - a, a),
            OverlayMode::Dim => (a, a),
            OverlayMode::Light => (a, 1.0),
            OverlayMode::Invert => (-a, 1.0),
        };
        let o = [self.color.0, self.color.1, self.color.2].map(|v| v as f32 * add);
        uki_format::Tint { mult: [mult, mult, mult, 1.0], add: [o[0], o[1], o[2], 0.0] }
    }
}

/// Skin paint in an item's shape (`Character::paint`): inside the shape of `tab`'s `option` (as if worn) the skin goes
/// towards `color` by `amount` (0..1) and by the shape's own opacity (a fading gradient fades it); shading and
/// outlines stay, items are drawn over it. Later entries go over earlier ones; tan lines and body part colours first.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub tab: String,
    pub option: u32,
    pub color: uki_format::Rgba,
    pub amount: f32,
}

/// A pattern layer (`Stack::patterns`) on the pieces an item colours with one of its colour slots: the tile repeated
/// over each, clipped to it, multiplied by `color`, under the item's shading and lines; it moves with the piece.
/// Layers stack in order (a second layer of the same tile in another colour, shifted, makes two-colour checks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatternUse {
    pub tab: String,
    /// the item's colour slot (0-2) whose pieces get the pattern
    pub slot: u8,
    /// `PatternDef::id`
    pub pattern: String,
    /// tile size factor (1 = as drawn)
    pub scale: f32,
    /// turn in degrees
    pub angle: f32,
    /// shift in the piece's own units
    pub x: f32,
    pub y: f32,
    /// the tile's colours are multiplied by this (None = white: the tile as drawn); its alpha fades the layer
    pub color: Option<uki_format::Rgba>,
    /// bend the tiles over the pack's curved surfaces (`Stack::curves`: breasts) as on a sphere
    pub curve: bool,
    /// the tile mirrored left to right / top to bottom (before it is turned)
    pub mirror_x: bool,
    pub mirror_y: bool,
}

/// An effect the character shows: which, where, and the frame of the moment (the caller animates it).
#[derive(Clone, Debug, PartialEq)]
pub struct EffectUse {
    /// `EffectDef::id`
    pub effect: String,
    /// `EffectPlace::name`; None = where the effect belongs (the game's own: where the game draws it)
    pub place: Option<String>,
    /// 0 = both sides (or the middle, mirrored), 1 = the right side (or as drawn), 2 = the other side; None = as the
    /// effect comes (both eyes for one that has both, else as drawn)
    pub sides: Option<u8>,
    /// shift from the place, in art pixels (right side; mirrored on the other)
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// degrees
    pub angle: f32,
    /// 1 and up; None = the effect's own
    pub frame: Option<u16>,
    /// 0..1
    pub opacity: f32,
    /// under the part's other pieces instead of on top (with a place)
    pub behind: bool,
    pub colors: uki_format::Colors,
}

impl Default for EffectUse {
    fn default() -> Self {
        EffectUse { effect: String::new(), place: None, sides: None, x: 0.0, y: 0.0, scale: 1.0, angle: 0.0, frame: None, opacity: 1.0, behind: false, colors: Vec::new() }
    }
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
    pub colors: uki_format::Colors,
    /// the copy's line colour (the family's `line_pieces`; KKL BeltLine); None = the art's own
    pub line_color: Option<uki_format::Rgba>,
    /// KKL's "turn" switch of hairpieces: with the head's tilt the piece turns further against it
    pub turn: bool,
    /// copy settings picking frames (`line` 0-5, `extra`; see `FrameRule`; not listed = the rule's default)
    pub settings: HashMap<String, i32>,
    /// pattern layers on this copy, as `Character::patterns` (`tab` is not read)
    pub patterns: Vec<PatternUse>,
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

static NEXT_ENGINE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Shapes an engine prepared for drawing (`Engine::into_parts`), opaque.
#[derive(Default)]
pub struct PreparedShapes {
    prepared: Vec<Prepared>,
    bounds: Vec<Option<[f32; 4]>>,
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
    /// shapes made while building (tan lines projected onto another body shape), numbered after the pack's
    runtime: std::sync::RwLock<(Vec<std::sync::Arc<RtShape>>, HashMap<(u32, u64), u32>)>,
    /// this engine's number (unique in the process) and how often its made shapes started over: shape numbers
    /// mean the same art only while both stay the same (see `shape_epoch`)
    id: u64,
    resets: std::sync::atomic::AtomicU64,
    /// the pack's readable names, both ways
    names: uki_format::NameMap,
    /// tabs, sliders, inputs and accessory families by name (first of a name), and rule indices by stage
    index: Index,
    /// (tab, option) -> the option rules read instead (`Stack::rule_as`)
    rule_as: HashMap<(String, u32), u32>,
    /// what worn items say about each other (`links`)
    links: links::LinkIndex,
    /// per rule: its outfit-only conditions and the rest (`outfit`)
    rule_split: outfit::RuleSplit,
    /// the last outfit's rule conditions (`outfit`)
    outfit_cache: outfit::OutfitCache,
    /// the "inputs" rules read and write nothing of the tree: the outfit's dressed tree can be kept (`outfit`)
    inputs_tree_free: bool,
    /// where the default character has the groups patterns move with (`patterns`)
    rest_worlds: std::sync::OnceLock<HashMap<String, uki_format::Affine>>,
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
        Engine::with_shapes(pack, PreparedShapes::default())
    }

    /// The engine's pack and its prepared shapes, to stack again without preparing the same shapes twice
    /// (`with_shapes`).
    pub fn into_parts(self) -> (Pack, PreparedShapes) {
        (self.pack, PreparedShapes { prepared: self.prepared, bounds: self.shape_bounds })
    }

    /// `new`, reusing shapes another engine prepared: the first `keep` of them, which must be the same art in
    /// `pack` (stacking only adds shapes after the base's, see `uki_items::Pristine`).
    pub fn with_shapes_kept(pack: Pack, mut shapes: PreparedShapes, keep: usize) -> Engine {
        shapes.prepared.truncate(keep);
        shapes.bounds.truncate(keep);
        Engine::with_shapes(pack, shapes)
    }

    fn with_shapes(pack: Pack, shapes: PreparedShapes) -> Engine {
        let PreparedShapes { mut prepared, bounds: mut shape_bounds } = shapes;
        let have = prepared.len().min(shape_bounds.len()).min(pack.shapes.len());
        prepared.truncate(have);
        shape_bounds.truncate(have);
        prepared.extend(pack.shapes[have..].iter().map(Prepared::new));
        shape_bounds.extend(pack.shapes[have..].iter().map(|a| a.bounds()));
        let order = apply_order(&pack);
        // a formula that does not parse is a pack fault the converter refuses; here it only switches its rule off
        let parse = |t: &Option<String>| t.as_deref().map(|t| uki_format::expr::Expr::parse(t).unwrap_or(uki_format::expr::Expr::Call("unparsed".into(), Vec::new())));
        let formulas: Vec<_> = pack.option_sets.iter().map(|r| (parse(&r.expr), parse(&r.when_expr))).collect();
        let names = uki_format::NameMap::new(&pack.names);
        let index = Index::new(&pack);
        let links = links::LinkIndex::new(&pack);
        let rule_as = pack.stack.rule_as.iter().map(|(t, o, s)| ((t.clone(), *o), *s)).collect();
        let rule_split = outfit::RuleSplit::new(&pack);
        let inputs_tree_free = outfit::point_tree_free(&pack, &formulas, "inputs");
        Engine { pack, prepared, shape_bounds, order, formulas, layer_cache: std::sync::Mutex::new(Vec::new()), runtime: Default::default(), id: NEXT_ENGINE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed), resets: Default::default(), names, index, links, rule_as, rule_split, outfit_cache: Default::default(), inputs_tree_free, rest_worlds: Default::default() }
    }

    /// The option rules see for a tab: the character's (or the default), an item made from a template read as its
    /// source item.
    pub(crate) fn rule_option(&self, ch: &Character, tab: &str) -> Option<u32> {
        let o = ch.options.get(tab).copied().or_else(|| self.tab_named(tab).map(|t| t.default))?;
        if self.rule_as.is_empty() {
            return Some(o);
        }
        Some(self.rule_as.get(&(tab.to_string(), o)).copied().unwrap_or(o))
    }

    /// `option` of `tab` as rules and other items' variants see it (`rule_option`).
    pub(crate) fn rule_alias(&self, tab: &str, option: u32) -> u32 {
        if self.rule_as.is_empty() {
            return option;
        }
        self.rule_as.get(&(tab.to_string(), option)).copied().unwrap_or(option)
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

    /// A shape a tree node draws (`NodeKind::Shape`): the pack's, or one made while building (numbered after the
    /// pack's). Drawers read shapes through this, not `pack().shapes`.
    pub fn shape(&self, i: u32) -> Option<ShapeRef<'_>> {
        let n = self.pack.shapes.len();
        if (i as usize) < n {
            let k = i as usize;
            return Some(ShapeRef::Pack(&self.pack.shapes[k], &self.prepared[k], self.shape_bounds[k]));
        }
        self.runtime.read().ok()?.0.get(i as usize - n).cloned().map(ShapeRef::Made)
    }

    /// Adds a shape made while building, once per key (the same key gives the same number back).
    /// Changes whenever a shape number may name other art than before (another engine, or made shapes started
    /// over): caches keyed on shape numbers (graphics card meshes) must be cleared when it changes.
    pub fn shape_epoch(&self) -> (u64, u64) {
        (self.id, self.resets.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub(crate) fn add_shape(&self, key: (u32, u64), art: uki_format::Art) -> u32 {
        let n = self.pack.shapes.len() as u32;
        let mut rt = self.runtime.write().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = rt.1.get(&key) {
            return *k;
        }
        // a long session: start over (trees built before then lose these shapes)
        if rt.0.len() > 50_000 {
            self.resets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            rt.0.clear();
            rt.1.clear();
        }
        let k = n + rt.0.len() as u32;
        let s = RtShape { prep: Prepared::new(&art), bounds: art.bounds(), art };
        rt.0.push(std::sync::Arc::new(s));
        rt.1.insert(key, k);
        k
    }

    /// An item by its stable name (`<pack id>:<item id>`, or the base pack's `<base id>:<Tab>/<option>`, tab by its
    /// own or readable name): (the pack's tab name, option). None: no such item (a pack that is not loaded).
    pub fn item_by_name(&self, name: &str) -> Option<(String, u32)> {
        if let Some(n) = self.pack.stack.items.iter().find(|n| n.id == name) {
            return Some((n.tab.clone(), n.option));
        }
        let (p, rest) = name.split_once(':')?;
        let (tab, o) = rest.rsplit_once('/')?;
        let tab = self.names.internal_owner(tab).unwrap_or_else(|| tab.to_string());
        let o: u32 = o.parse().ok()?;
        (p == self.pack.stack_id() && self.tab_named(&tab).is_some_and(|t| (o as usize) < t.options.len())).then_some((tab, o))
    }

    /// The stable name of an option an add-on pack added or replaced; None for the base pack's own options (they are
    /// saved as plain numbers).
    pub fn item_name(&self, tab: &str, option: u32) -> Option<&str> {
        let base = format!("{}:", self.pack.stack_id());
        self.pack.stack.items.iter().find(|n| n.tab == tab && n.option == option && !n.id.starts_with(&base)).map(|n| n.id.as_str())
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
                colors: Vec::new(),
                line_color: None,
                turn: d.turn,
                settings: HashMap::new(),
                ..Default::default()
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

/// A shape made while building.
pub struct RtShape {
    pub art: uki_format::Art,
    prep: Prepared,
    bounds: Option<[f32; 4]>,
}

/// A shape as drawers see it (`Engine::shape`).
pub enum ShapeRef<'a> {
    Pack(&'a uki_format::Art, &'a Prepared, Option<[f32; 4]>),
    Made(std::sync::Arc<RtShape>),
}

impl ShapeRef<'_> {
    pub fn art(&self) -> &uki_format::Art {
        match self {
            ShapeRef::Pack(a, ..) => a,
            ShapeRef::Made(s) => &s.art,
        }
    }
    pub(crate) fn prep(&self) -> &Prepared {
        match self {
            ShapeRef::Pack(_, p, _) => p,
            ShapeRef::Made(s) => &s.prep,
        }
    }
    /// bounds in the shape's own space
    pub fn bounds(&self) -> Option<[f32; 4]> {
        match self {
            ShapeRef::Pack(_, _, b) => *b,
            ShapeRef::Made(s) => s.bounds,
        }
    }
}
