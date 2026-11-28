//! Packs: converted or custom content the engine loads.
//!
//! v0 (milestone 1) layout: a character "rig" tree (nodes with transforms, colors, visibility,
//! masks, and shape art leaves), plus switchable options grouped in tabs. Each option is a list
//! of edits applied to the rig tree.

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::art::{Affine, Art, Blend};

/// Per-channel color transform: out = in * mult + add (add in 0..255), channels r, g, b, a.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tint {
    pub mult: [f32; 4],
    pub add: [f32; 4],
}

impl Tint {
    pub const IDENTITY: Tint = Tint { mult: [1.0; 4], add: [0.0; 4] };

    pub fn from8(v: [f32; 8]) -> Tint {
        Tint { mult: [v[0], v[1], v[2], v[3]], add: [v[4], v[5], v[6], v[7]] }
    }

    /// `self` applied first, then `outer`.
    pub fn then(&self, outer: &Tint) -> Tint {
        let mut r = Tint::IDENTITY;
        for i in 0..4 {
            r.mult[i] = self.mult[i] * outer.mult[i];
            r.add[i] = self.add[i] * outer.mult[i] + outer.add[i];
        }
        r
    }

    pub fn is_identity(&self) -> bool {
        *self == Tint::IDENTITY
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    /// container
    Group,
    /// draws `Pack::shapes[i]`
    Shape(u32),
    /// draws nothing (text etc.)
    Empty,
}

/// Node properties that options can change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Props {
    pub transform: Affine,
    pub tint: Option<Tint>,
    pub visible: bool,
    pub blend: Blend,
    /// >0: this node is a clip layer for following siblings up to this depth
    pub clip_depth: i32,
    /// path (relative to the rig root) of the node used as this node's mask
    pub mask: Option<String>,
    /// this node is only used as a mask and never drawn itself
    pub is_mask: bool,
    /// shown frame of a sprite node (1-based; 0 = not a sprite or not known)
    #[serde(default)]
    pub frame: u16,
}

impl Default for Props {
    fn default() -> Self {
        Props { transform: Affine::IDENTITY, tint: None, visible: true, blend: Blend::Normal, clip_depth: 0, mask: None, is_mask: false, frame: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigNode {
    /// path segment, unique among siblings
    pub id: String,
    pub kind: NodeKind,
    /// draw-order key used by clip layers
    pub depth: i32,
    pub props: Props,
    pub children: Vec<RigNode>,
    /// the sprite (index into `Pack::sprites`) this node shows: setting its frame lays out its
    /// children from that frame of the sprite's timeline
    #[serde(default)]
    pub sprite: Option<u32>,
}

/// Whether `id` is the first segment of `path`; the rest after its `/` (empty at the end).
#[inline]
fn segment<'a>(path: &'a [u8], id: &str) -> Option<&'a [u8]> {
    let id = id.as_bytes();
    // cheap tests first (a segment boundary right after the id, the first byte), the full compare last
    let rest = match path.get(id.len()) {
        None if path.len() == id.len() => &path[path.len()..],
        Some(b'/') => &path[id.len() + 1..],
        _ => return None,
    };
    if id.first() != path.first() || &path[..id.len()] != id {
        return None;
    }
    Some(rest)
}

impl RigNode {
    /// The node at a `/`-separated path of child ids (the first child with each id).
    pub fn find(&self, path: &str) -> Option<&RigNode> {
        let mut n = self;
        let mut rest = path.as_bytes();
        while !rest.is_empty() {
            let (c, r) = n.children.iter().find_map(|c| segment(rest, &c.id).map(|r| (c, r)))?;
            n = c;
            rest = r;
        }
        Some(n)
    }

    pub fn find_mut(&mut self, path: &str) -> Option<&mut RigNode> {
        let mut n = self;
        let mut rest = path.as_bytes();
        while !rest.is_empty() {
            let (i, r) = n.children.iter().enumerate().find_map(|(i, c)| segment(rest, &c.id).map(|r| (i, r)))?;
            n = &mut n.children[i];
            rest = r;
        }
        Some(n)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ChildRef {
    /// keep the existing child with this id
    Keep(String),
    New(RigNode),
}

/// An edit to the rig tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Op {
    /// set a node's properties, except the ones flagged in `keep` (see [`Keep`]), which the
    /// edit leaves as they are (e.g. an item that only shows a node another item positions)
    Set {
        path: String,
        props: Props,
        #[serde(default)]
        keep: u8,
    },
    Replace { path: String, node: RigNode },
    Children { path: String, list: Vec<ChildRef> },
    /// put these children of `path` into the places they hold together, in this order; other
    /// children stay where they are (a layer setting swapping an item with its spare slots, so
    /// two items' settings on the same parent combine)
    Reorder { path: String, ids: Vec<String> },
}

/// Bits of `Op::Set::keep`.
pub struct Keep;
impl Keep {
    pub const TRANSFORM: u8 = 1;
    pub const TINT: u8 = 2;
    pub const VISIBLE: u8 = 4;
    pub const BLEND: u8 = 8;
    pub const CLIP_DEPTH: u8 = 16;
    pub const MASK: u8 = 32;
    pub const IS_MASK: u8 = 64;
    pub const FRAME: u8 = 128;
    pub const ALL: u8 = 255;

    /// The fields of `new` that equal `old`.
    pub fn unchanged(old: &Props, new: &Props) -> u8 {
        let mut k = 0;
        k |= if old.transform == new.transform { Self::TRANSFORM } else { 0 };
        k |= if old.tint == new.tint { Self::TINT } else { 0 };
        k |= if old.visible == new.visible { Self::VISIBLE } else { 0 };
        k |= if old.blend == new.blend { Self::BLEND } else { 0 };
        k |= if old.clip_depth == new.clip_depth { Self::CLIP_DEPTH } else { 0 };
        k |= if old.mask == new.mask { Self::MASK } else { 0 };
        k |= if old.is_mask == new.is_mask { Self::IS_MASK } else { 0 };
        k |= if old.frame == new.frame { Self::FRAME } else { 0 };
        k
    }
}

/// A node whose color follows one of the tab's color slots: its tint becomes the slot color itself,
/// or the slot color passed through one of the pack's shade tables (for shadows and highlights).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorBinding {
    pub path: String,
    pub slot: u8,
    /// a formula (`crate::expr`) for the slot instead of `slot`, e.g. by the frame of another piece; no value or a
    /// negative one: the piece shows its art colour
    #[serde(default)]
    pub slot_expr: Option<String>,
    /// index into `Pack::shades`, or None for the plain color
    pub shade: Option<u8>,
    /// the tab whose color slot this is, when not the binding's own tab (e.g. a vest's skirt piece
    /// painted with the vest's colors)
    #[serde(default)]
    pub source: Option<String>,
    /// `slot` counts from the source tab's current `slot_offset` (a one-piece skirt takes the top's
    /// colors starting at a style-dependent slot)
    #[serde(default)]
    pub shifted: bool,
}

/// A node shown or hidden depending on whether two of the tab's colors are the same
/// (e.g. a two-tone fade layer): visible iff (slot a != slot b) == shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorToggle {
    pub path: String,
    pub a: u8,
    pub b: u8,
    pub shown: bool,
    /// the tab whose two colors are compared, when not the toggle's own tab (e.g. a bangs fade that
    /// follows the hair's two colors)
    #[serde(default)]
    pub source: Option<String>,
    /// the tab of slot `b`, when not the same as slot `a`'s (bangs fade shown while the bangs' color
    /// differs from the hair's)
    #[serde(default)]
    pub b_source: Option<String>,
}

/// Per-channel lookup table: output = table[channel][input].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shade(pub [Vec<u8>; 3]);

impl Shade {
    pub fn apply(&self, c: crate::art::Rgba) -> [u8; 3] {
        let t = &self.0;
        [t[0][c.0 as usize], t[1][c.1 as usize], t[2][c.2 as usize]]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub name: String,
    pub category: String,
    pub label: String,
    /// option the base rig already shows
    pub default: u32,
    pub options: Vec<Vec<Op>>,
    /// number of color slots (0-3)
    #[serde(default)]
    pub color_slots: u8,
    /// per option: which nodes follow the color slots
    #[serde(default)]
    pub bindings: Vec<Vec<ColorBinding>>,
    /// per option: nodes whose visibility depends on colors being equal
    #[serde(default)]
    pub toggles: Vec<Vec<ColorToggle>>,
    /// per option: the item's own default colors
    #[serde(default)]
    pub default_colors: Vec<Vec<crate::art::Rgba>>,
    /// edits that replace this tab's own while another tab has a given option
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// worn in the base rig (a tab without a worn switch counts as worn)
    #[serde(default)]
    pub worn: bool,
    /// edits that put the default option on, for a tab not worn in the base rig
    #[serde(default)]
    pub show: Vec<Op>,
    /// per option: edits from that option worn to not worn (empty: nothing to take off)
    #[serde(default)]
    pub hide: Vec<Vec<Op>>,
    /// per option: first color slot that shifted bindings of other tabs use (empty: 0)
    #[serde(default)]
    pub slot_offset: Vec<u8>,
    /// per option: how many color slots the option defines; a binding of another tab that reads a slot past it keeps
    /// its art color (empty: no limit)
    #[serde(default)]
    pub slot_count: Vec<u8>,
    /// extra settings of the item (layer depth, flip...): what each non-default value changes
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// a setting of another item (sleeve, trouser leg...): its edits apply on top of that item's
    /// and only while that item is worn
    #[serde(default)]
    pub part_of: Option<String>,
}

/// A setting of a tab besides its option, e.g. "depth" (in front of / behind, trousers in / out).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    /// name, e.g. "depth"
    pub field: String,
    /// value the base rig shows
    pub default: i32,
    pub values: Vec<SettingValue>,
}

/// Edits for one non-default value of a setting, per option of the tab (applied on top of that option).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingValue {
    pub value: i32,
    pub options: Vec<Vec<Op>>,
    /// per option: color bindings for the pieces this value moved or replaced (their paths differ from the option's own)
    #[serde(default)]
    pub bindings: Vec<Vec<ColorBinding>>,
}

/// "While `when_tab` shows `when_option`, option N of this tab uses these edits instead of its own."
/// The edits apply on top of `when_tab`'s, so the engine applies `when_tab` first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub when_tab: String,
    pub when_option: u32,
    /// (option of this tab, its edits)
    pub options: Vec<(u32, Vec<Op>)>,
    /// (option of this tab, its color bindings while this variant applies; replaces the option's own)
    #[serde(default)]
    pub bindings: Vec<(u32, Vec<ColorBinding>)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub version: String,
    pub shapes: Vec<Art>,
    pub base: RigNode,
    pub tabs: Vec<Tab>,
    /// color -> shade color tables used by color bindings
    pub shades: Vec<Shade>,
    /// sliders (sizes, positions, poses), applied after the tabs
    #[serde(default)]
    pub sliders: Vec<Slider>,
    /// number inputs without art of their own that rules read (forearm angle): editors show them as sliders
    #[serde(default)]
    pub inputs: Vec<SliderInput>,
    /// sliders whose value rules set (stage `sliders`: the arm frame from upper arm and forearm); editors hide them
    #[serde(default)]
    pub computed: Vec<String>,
    /// sprites with their frames, for nodes whose frame edits change
    #[serde(default)]
    pub sprites: Vec<SpriteDef>,
    /// items a character can wear any number of copies of (ribbons, hairpieces, belts, marks)
    #[serde(default)]
    pub accessories: Vec<Accessory>,
    /// copies the base character wears (KKL's wears a ponytail and a scrunchie); a new character starts with them
    #[serde(default)]
    pub default_copies: Vec<DefaultCopy>,
    /// how the source's own menu lays the controls out, for editors: pages in header order
    #[serde(default)]
    pub menu: Vec<MenuPage>,
    /// clips that exist once per pose symbol of their limb: their art comes from the worn pose's symbol at the frame the item chose
    #[serde(default)]
    pub pose_pieces: Vec<String>,
    /// what the legs' poses tell the skirts (hit boxes sit on the thigh nodes' sprites)
    #[serde(default)]
    pub leg_rule: Option<LegRule>,
    /// general rules: positions, frames, draw order... by tables and formulas, run in stages
    #[serde(default)]
    pub option_sets: Vec<OptionSet>,
    /// Kisekae code tables as JSON text (field order per code letter, defaults, option lists, palettes): what
    /// reading and writing Kisekae character codes needs. Empty = the pack cannot read codes.
    #[serde(default)]
    pub code_tables: String,
    /// tabs and accessory families that get their own layers in a layered render (clothing, held items): what the
    /// render option `"layers": true` means
    #[serde(default)]
    pub layer_items: Vec<String>,
    /// readable names a game uses in code for the pack's own names (see `Names`)
    #[serde(default)]
    pub names: Names,
}

/// Readable names for what a game sets in code: tabs, sliders, tab settings, accessory families and their sliders and
/// settings. The pack keeps its source names inside (rules, art paths); the wrappers' JSON speaks these. A name not
/// listed is its own readable name. Maps go from the pack's name to the readable one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Names {
    pub tabs: std::collections::BTreeMap<String, String>,
    pub sliders: std::collections::BTreeMap<String, String>,
    /// per tab (or slider: inputs carry settings too), field -> readable; "*" = for every tab
    pub settings: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    pub families: std::collections::BTreeMap<String, String>,
    /// per family, slider -> readable
    pub copy_sliders: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// copy setting -> readable (every family)
    pub copy_settings: std::collections::BTreeMap<String, String>,
}

/// Which list a name belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameKind {
    Tab,
    Slider,
    Family,
    CopySetting,
}

/// Both directions of `Names`, built once per pack.
#[derive(Clone, Debug, Default)]
pub struct NameMap {
    out: HashMap<(NameKind, String), String>,
    back: HashMap<(NameKind, String), String>,
    settings_out: HashMap<(String, String), String>,
    settings_back: HashMap<(String, String), String>,
    copy_out: HashMap<(String, String), String>,
    copy_back: HashMap<(String, String), String>,
}

impl NameMap {
    pub fn new(n: &Names) -> NameMap {
        let mut m = NameMap::default();
        for (k, list) in [(NameKind::Tab, &n.tabs), (NameKind::Slider, &n.sliders), (NameKind::Family, &n.families), (NameKind::CopySetting, &n.copy_settings)] {
            for (a, b) in list {
                m.out.insert((k, a.clone()), b.clone());
                m.back.insert((k, b.clone()), a.clone());
            }
        }
        for (tab, list) in &n.settings {
            for (a, b) in list {
                m.settings_out.insert((tab.clone(), a.clone()), b.clone());
                m.settings_back.insert((tab.clone(), b.clone()), a.clone());
            }
        }
        for (fam, list) in &n.copy_sliders {
            for (a, b) in list {
                m.copy_out.insert((fam.clone(), a.clone()), b.clone());
                m.copy_back.insert((fam.clone(), b.clone()), a.clone());
            }
        }
        m
    }

    /// The readable name of a pack name.
    pub fn public(&self, k: NameKind, name: &str) -> String {
        self.out.get(&(k, name.to_string())).cloned().unwrap_or_else(|| name.to_string())
    }

    /// The pack name of a readable name. A pack name that has a different readable one is not accepted (None).
    pub fn internal(&self, k: NameKind, name: &str) -> Option<String> {
        match self.back.get(&(k, name.to_string())) {
            Some(x) => Some(x.clone()),
            None if self.out.contains_key(&(k, name.to_string())) => None,
            None => Some(name.to_string()),
        }
    }

    /// A tab or slider (settings and colours are keyed by either), readable.
    pub fn public_owner(&self, name: &str) -> String {
        for k in [NameKind::Tab, NameKind::Slider] {
            if let Some(x) = self.out.get(&(k, name.to_string())) {
                return x.clone();
            }
        }
        name.to_string()
    }

    pub fn internal_owner(&self, name: &str) -> Option<String> {
        for k in [NameKind::Tab, NameKind::Slider] {
            if let Some(x) = self.back.get(&(k, name.to_string())) {
                return Some(x.clone());
            }
        }
        if [NameKind::Tab, NameKind::Slider].iter().any(|&k| self.out.contains_key(&(k, name.to_string()))) {
            return None;
        }
        Some(name.to_string())
    }

    /// A tab setting's readable field (`tab` is the pack name).
    pub fn public_setting(&self, tab: &str, field: &str) -> String {
        self.settings_out.get(&(tab.to_string(), field.to_string()))
            .or_else(|| self.settings_out.get(&("*".to_string(), field.to_string())))
            .cloned().unwrap_or_else(|| field.to_string())
    }

    pub fn internal_setting(&self, tab: &str, field: &str) -> Option<String> {
        if let Some(x) = self.settings_back.get(&(tab.to_string(), field.to_string())) {
            return Some(x.clone());
        }
        // a field this tab renames is not accepted under its pack name
        if self.settings_out.contains_key(&(tab.to_string(), field.to_string())) {
            return None;
        }
        if let Some(x) = self.settings_back.get(&("*".to_string(), field.to_string())) {
            return Some(x.clone());
        }
        if self.settings_out.contains_key(&("*".to_string(), field.to_string())) {
            return None;
        }
        Some(field.to_string())
    }

    /// An accessory slider's readable name (`family` is the pack name).
    pub fn public_copy_slider(&self, family: &str, name: &str) -> String {
        self.copy_out.get(&(family.to_string(), name.to_string())).cloned().unwrap_or_else(|| name.to_string())
    }

    pub fn internal_copy_slider(&self, family: &str, name: &str) -> Option<String> {
        match self.copy_back.get(&(family.to_string(), name.to_string())) {
            Some(x) => Some(x.clone()),
            None if self.copy_out.contains_key(&(family.to_string(), name.to_string())) => None,
            None => Some(name.to_string()),
        }
    }
}

/// The legs: tabs of the two poses, the thigh node holding the hit boxes, and each pose's depth class
/// (`AshiFrameData[pose].depth`: 0 both legs down, 1/2 the leg is raised in front of / over the skirt).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegRule {
    pub tabs: [String; 2],
    pub thigh: [String; 2],
    pub depth: Vec<u8>,
    /// tab of the vibrator
    #[serde(default)]
    pub vibrator: Option<String>,
}

/// One menu page: `rows` of control names (tabs, sliders, accessory families and their sliders); an item and its own
/// sliders share a row. `row` is the header row the page sits in, `color` its header colour (RRGGBB); pages of one
/// colour form a group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuPage {
    pub name: String,
    pub label: String,
    pub color: String,
    pub row: u8,
    pub rows: Vec<Vec<String>>,
    /// readable names, same shape as `rows` ("" = use the name)
    #[serde(default)]
    pub labels: Vec<Vec<String>>,
    /// link switches named in `rows`: while one is on, the second of each pair follows the first (both shoes)
    #[serde(default)]
    pub links: Vec<MenuLink>,
}

/// A switch that makes pairs of controls (tabs or sliders) follow each other in an editor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MenuLink {
    pub name: String,
    pub label: String,
    /// (leader, follower)
    pub pairs: Vec<(String, String)>,
}

/// A hit box, in the coordinates of the node it hangs on: the rectangle `rect` (x0, y0, x1, y1) placed by `m`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HitBox {
    pub name: String,
    pub m: [f32; 6],
    pub rect: [f32; 4],
}

/// One accessory copy a new character wears: the same values as a worn copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefaultCopy {
    pub family: String,
    pub option: u32,
    pub attach: i32,
    pub depth: i32,
    /// which sides: 0 = both, 1 = side 1 only, 2 = side 0 only
    pub sides: u8,
    #[serde(default)]
    pub sliders: std::collections::BTreeMap<String, i32>,
    /// KKL's "turn" switch (hairpieces): the piece also turns against the head's tilt
    #[serde(default)]
    pub turn: bool,
}

/// A family of items worn in copies: each copy is one option's subtree, put under the body part its
/// attach point names, with its own side(s), sliders and colors. Paths in a copy's edits, sliders and
/// color bindings are relative to the copy ("" = the copy itself), so modders can add options and
/// attach points without knowing where other copies are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Accessory {
    /// family name, e.g. "Ribon"
    pub name: String,
    /// copy node ids are "<copy_id><n>_<side>" (KKL: "Ribon", "HairEx", "belt", "mark")
    pub copy_id: String,
    pub category: String,
    pub label: String,
    /// per option: the copy on side 0 and on side 1 (the second is usually mirrored), as drawn at the
    /// default attach point, depth and slider values
    pub options: Vec<[RigNode; 2]>,
    /// per option: which nodes of the copy follow its color slots
    #[serde(default)]
    pub bindings: Vec<Vec<ColorBinding>>,
    /// per option: nodes of the copy shown while two of its colors differ (or are equal)
    #[serde(default)]
    pub toggles: Vec<Vec<ColorToggle>>,
    pub attach: Vec<AttachPoint>,
    /// attach point (`AttachPoint::value`), depth and slider values a new copy gets
    pub default_attach: i32,
    pub default_depth: i32,
    pub sliders: Vec<AccessorySlider>,
    /// pieces of the copy whose frame a copy setting picks (KKL's line styles, BeltExtra), applied in order
    #[serde(default)]
    pub frame_rules: Vec<FrameRule>,
    /// a piece of the copy whose matrix comes straight from its sliders
    #[serde(default)]
    pub copy_matrix: Option<CopyMatrix>,
    /// a piece of the copy whose x and y come straight from its sliders
    #[serde(default)]
    pub copy_place: Option<CopyPlace>,
    /// holders a copy's mount parent needs that the base tree lacks (made when a copy goes there)
    #[serde(default)]
    pub holders: Vec<CopyHolder>,
    /// pieces inside a copy turned by a slider (their own rotation, scale kept)
    #[serde(default)]
    pub piece_rotation: Option<PieceRotation>,
    /// per option: colors a copy takes when it sets none (options built from the art; recorded ones have
    /// theirs in the art already: empty / None)
    #[serde(default)]
    pub default_colors: Vec<[Option<crate::art::Rgba>; 3]>,
    /// copies at these attach points are hidden while `when` holds (KKL: a hat hides hairpieces / ribbons on the head)
    #[serde(default)]
    pub hide_rules: Vec<CopyHide>,
    /// options the game never colours (its colour code fails on them: KKL belt 18 has no dress data): the copy keeps
    /// its art's colours (and full alpha) whatever colours it sets
    #[serde(default)]
    pub uncolored: Vec<u32>,
    /// pieces (paths relative to the copy) a copy's line colour paints (KKL Chara_ColorClass BeltColor /
    /// BeltLineColor: the `sen` pieces); empty = the family has no line colour
    #[serde(default)]
    pub line_pieces: Vec<String>,
    /// formula rules on each copy's pieces (matrices, alpha, switches...): see `CopyRules`
    #[serde(default)]
    pub rules: CopyRules,
}

/// Rules a family's copies follow, as data. Formulas read the copy through `var(...)`: `side` (0 / 1), `attach`,
/// `depth`, `turn` (0 / 1), `option`, each family slider by name as a share of its range (0..1), and `set_<setting>`
/// for a copy setting (0 unset); the character as other rules do (`slider(...)`, `meter(...)`, `set(...)`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyRules {
    /// pieces whose matrix comes from formulas (Flash's property setters), in order
    #[serde(default)]
    pub boxes: Vec<CopyBox>,
    /// pieces whose x size follows a formula (direction and rotation kept)
    #[serde(default)]
    pub widths: Vec<CopyWidth>,
    /// a copy setting at a value turns masks off and hides pieces
    #[serde(default)]
    pub switches: Vec<CopySwitch>,
    /// (piece, clip): the clip only masks the piece (hidden, used as its mask)
    #[serde(default)]
    pub seam_masks: Vec<(String, String)>,
    /// the alpha slider and where it applies
    #[serde(default)]
    pub alpha: Option<CopyAlpha>,
    /// on some attach points the copy turns with a copy of another family
    #[serde(default)]
    pub follow: Option<CopyFollow>,
}

/// A piece's matrix from formulas: `sx`, `sy`, `rot` (degrees), `skew` (radians: matrix.b = tan(skew) before the
/// rotation setter), and optionally `x`, `y` (kept when left out).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyBox {
    pub path: String,
    pub sx: String,
    pub sy: String,
    pub rot: String,
    pub skew: String,
    #[serde(default)]
    pub x: Option<String>,
    #[serde(default)]
    pub y: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyWidth {
    pub paths: Vec<String>,
    pub expr: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopySwitch {
    pub setting: String,
    pub value: i32,
    /// pieces whose mask goes off
    #[serde(default)]
    pub unmask: Vec<String>,
    #[serde(default)]
    pub hide: Vec<String>,
}

/// The alpha slider: on one piece as a whole (`piece`, "" = the copy; slider / range in 1/256 steps, not on uncoloured
/// options), or with `per_piece` set on every colour, shadow and line piece (pieces whose id starts with "color",
/// "kage", "sen"; only the line pieces on uncoloured options; pieces under "mask..." are left alone).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyAlpha {
    pub slider: String,
    #[serde(default)]
    pub piece: String,
    #[serde(default)]
    pub per_piece: bool,
}

/// At attach points `first..=last` the copy follows copy slot (attach - first) of `family`: with that copy's turn
/// switch it takes that copy's `piece` x, y and its box rotation for this side; without, its box rotation with side 0
/// and no turn. The other family's first box gives the rotation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyFollow {
    pub family: String,
    pub first: i32,
    pub last: i32,
    pub piece: String,
}

/// Hide a family's copies whose attach point is in `attach` while every condition of `when` holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyHide {
    pub attach: Vec<i32>,
    #[serde(default)]
    pub when: Vec<OrderCond>,
}

/// KKL `<piece>.gotoAndStop(table[row][value])` for a copy setting (`line`, `extra`): `rows[row][value]` is the
/// frame. Row: 0, except `ribbon_rows` (KKL Huku_RibonSet): a piece whose sprite has 6 frames uses row 2, attach
/// point 1 uses row 1. A value past the row's end uses value + 1 (`extra` = frame - 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameRule {
    pub setting: String,
    /// paths inside the copy (missing ones are skipped)
    pub paths: Vec<String>,
    pub rows: Vec<Vec<u16>>,
    #[serde(default)]
    pub ribbon_rows: bool,
    /// only for these options (empty = all)
    #[serde(default)]
    pub options: Vec<u32>,
    /// value 0 hides the pieces (KKL 108 ribbons: line type 0 = no outline)
    #[serde(default)]
    pub zero_hides: bool,
    /// value of a copy that does not set this setting (KKL's new-copy default, e.g. outline 1)
    #[serde(default)]
    pub default: i32,
    /// value from a character tab instead: `table[option of tab]` (KKL Huku_Belt: belt pieces by the waist)
    #[serde(default)]
    pub tab: Option<String>,
    #[serde(default)]
    pub table: Vec<i32>,
    /// only while these hold (character conditions)
    #[serde(default)]
    pub when: Vec<OrderCond>,
    /// only for copies at these depths (empty = all)
    #[serde(default)]
    pub depths: Vec<i32>,
    /// the value only shows (non-zero) or hides (0) the pieces; their frames stay (KKL ribbons' shadow switch)
    #[serde(default)]
    pub hide_only: bool,
}

/// A slider every copy has (position, size, turn...): its effect is per attach point
/// (`AttachPoint::sliders`), because the ranges differ (a ribbon moves further on the body than on
/// the head).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessorySlider {
    pub name: String,
    pub default: i32,
    pub range: i32,
}

/// Where a copy goes: the body part, its place among that part's children (per depth value), and
/// what changes inside the copy there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttachPoint {
    /// the attach point's number (KKL's own numbers, so codes map one to one)
    pub value: i32,
    pub mounts: Vec<Mount>,
    /// side 0 and side 1 (mirrored inside the copy, so their edits differ)
    pub sides: Vec<AttachSide>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttachSide {
    /// edits from the copy at the default attach point to the copy here (copy-relative paths)
    #[serde(default)]
    pub edits: Vec<Op>,
    /// the family's sliders here; key edits are copy-relative, from the copy at this attach point
    #[serde(default)]
    pub sliders: Vec<Slider>,
}

/// One side of a copy at one depth value: under `parent`, right above sibling `below` ("@top": last child; None: first
/// child), with the copy's own transform (see `follow`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mount {
    pub depth: i32,
    pub side: u8,
    pub parent: String,
    pub below: Option<String>,
    /// the copy's transform; with `follow`: relative to that sibling's (applied first, then the
    /// sibling's), so the copy moves with it (a root-level ribbon with the back hair holder that
    /// follows the head, a belt with the waist)
    pub transform: Affine,
    #[serde(default)]
    pub follow: Option<String>,
    /// edits inside the copy from the default depth to this one (copy-relative; a belt inside the
    /// waist clip has its inner pieces in the waist's coordinates)
    #[serde(default)]
    pub edits: Vec<Op>,
    /// the copy's placement follows the body part it hangs on (see `MountTurn`)
    #[serde(default)]
    pub turn: Option<MountTurn>,
}

/// How a mounted copy is placed by the body part: with `node`, the copy takes that node's x, y and rotation (path below
/// the mount's parent; KKL's lower-arm attach); with `slider`, its rotation in degrees is
/// `offset + per * (round(steps * value / range) + 1)` (KKL's hand attach turns with the wrist's frame); with both, the
/// node's x, y and the slider's rotation (KKL's lower-arm attach on a code load: the arm's frame number in degrees). The copy keeps
/// its own scale and mirroring.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MountTurn {
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub slider: Option<String>,
    #[serde(default)]
    pub steps: f32,
    #[serde(default)]
    pub per: f32,
    #[serde(default)]
    pub offset: f32,
}

/// A number input that only rules read (`slider(Name)`, `meter(Name)`): no art changes with it directly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliderInput {
    pub name: String,
    pub category: String,
    pub default: i32,
    /// largest value (the smallest is 0)
    pub range: i32,
}

/// A number setting (eye width, back hair length, arm angle...). Key values hold the edits from the
/// base at that value; between two keys the transforms the upper key sets are blended from the
/// lower key's state, everything else changes at the key (a different drawing of the arm).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slider {
    pub name: String,
    pub category: String,
    /// value the base rig shows
    pub default: i32,
    /// largest value (the smallest is 0)
    pub range: i32,
    /// the tab of the item it sizes: applies only while that item is worn (None: always)
    pub item: Option<String>,
    /// (value, edits from the base), ascending by value; includes 0, `default` and `range`
    pub keys: Vec<(i32, Vec<Op>)>,
}

impl Pack {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = b"UKIPACK0".to_vec();
        out.extend(postcard::to_stdvec(self).expect("serialize pack"));
        out
    }

    /// The pack gzipped (what the pack maker writes: about 19x smaller, unpacked in about 0.1 s on load).
    pub fn to_gzip_bytes(&self) -> Vec<u8> {
        use std::io::Write;
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&self.to_bytes()).expect("gzip pack");
        z.finish().expect("gzip pack")
    }

    /// A pack, plain or gzipped.
    pub fn from_bytes(b: &[u8]) -> Result<Pack, String> {
        if b.len() > 2 && b[0] == 0x1f && b[1] == 0x8b {
            use std::io::Read;
            let mut plain = Vec::new();
            flate2::read::GzDecoder::new(b).read_to_end(&mut plain).map_err(|e| format!("cannot unpack the gzipped pack: {e}"))?;
            return Pack::from_bytes(&plain);
        }
        if b.len() < 8 || &b[..8] != b"UKIPACK0" {
            return Err("not a UKi pack (or an unsupported version)".into());
        }
        postcard::from_bytes(&b[8..]).map_err(|e| e.to_string())
    }
}

/// Apply one edit to a rig tree.
pub fn apply_op(tree: &mut RigNode, op: &Op) {
    apply_op_in(tree, op, &[]);
}

/// Apply one edit; a Set that changes a sprite node's frame lays its children out from that frame
/// first (see [`goto`]).
pub fn apply_op_in(tree: &mut RigNode, op: &Op, sprites: &[SpriteDef]) {
    match op {
        Op::Set { path, props, keep } => {
            if let Some(n) = tree.find_mut(path) {
                if keep & Keep::FRAME == 0 && props.frame != n.props.frame && props.frame > 0 {
                    goto(n, props.frame, sprites);
                }
                let mut p = props.clone();
                let old = &n.props;
                if keep & Keep::FRAME != 0 {
                    p.frame = old.frame;
                }
                if keep & Keep::TRANSFORM != 0 {
                    p.transform = old.transform;
                }
                if keep & Keep::TINT != 0 {
                    p.tint = old.tint;
                }
                if keep & Keep::VISIBLE != 0 {
                    p.visible = old.visible;
                }
                if keep & Keep::BLEND != 0 {
                    p.blend = old.blend;
                }
                if keep & Keep::CLIP_DEPTH != 0 {
                    p.clip_depth = old.clip_depth;
                }
                if keep & Keep::MASK != 0 {
                    p.mask = old.mask.clone();
                }
                if keep & Keep::IS_MASK != 0 {
                    p.is_mask = old.is_mask;
                }
                n.props = p;
            }
        }
        Op::Replace { path, node } => {
            if let Some(n) = tree.find_mut(path) {
                let id = n.id.clone();
                *n = node.clone();
                n.id = id;
            }
        }
        Op::Children { path, list } => {
            if let Some(n) = tree.find_mut(path) {
                let mut old: HashMap<String, RigNode> = n.children.drain(..).map(|c| (c.id.clone(), c)).collect();
                n.children = list
                    .iter()
                    .filter_map(|c| match c {
                        ChildRef::Keep(id) => old.remove(id),
                        ChildRef::New(node) => Some(node.clone()),
                    })
                    .collect();
            }
        }
        Op::Reorder { path, ids } => {
            if let Some(n) = tree.find_mut(path) {
                let places: Vec<usize> = n.children.iter().enumerate().filter(|(_, c)| ids.contains(&c.id)).map(|(i, _)| i).collect();
                if places.len() == ids.len() {
                    let mut taken: HashMap<String, RigNode> = places.iter().map(|&i| (n.children[i].id.clone(), n.children[i].clone())).collect();
                    for (&i, id) in places.iter().zip(ids) {
                        if let Some(c) = taken.remove(id) {
                            n.children[i] = c;
                        }
                    }
                }
            }
        }
    }
}

impl Slider {
    /// The keys around `value`: (lower, upper, share of the way from lower to upper); upper is None
    /// when `value` is a key. Outside the keys (older codes hold values past today's slider ends, and KKL's
    /// MeterPersent does not clamp) the end key comes first and the share is negative: its neighbour's
    /// transforms are extrapolated away from (the end key's frames are kept). The neighbour is the nearest key at
    /// least a tenth of the keys' span away: a last step of one unit is mostly twip rounding (EyebrowY 99 -> 100
    /// moves 0.35 px where KKL's formula moves 0.3), and past the end that error grows with the distance.
    /// When the keys from the end out to a farther key lie on one straight line (KKL's MeterPersent is linear; each
    /// key is off by twip rounding only), that farther key is the neighbour: the longer the base, the smaller the
    /// rounding error past the end (EyebrowY 163 from a tenth-span key: 0.32 px off).
    pub fn span(&self, value: i32) -> Option<(&(i32, Vec<Op>), Option<&(i32, Vec<Op>)>, f32)> {
        let (first, last) = (self.keys.first()?, self.keys.last()?);
        let far = ((last.0 - first.0) / 10).max(1);
        if self.keys.len() >= 2 && value < first.0 {
            let near = self.keys[1..].iter().position(|k| k.0 - first.0 >= far).map_or(1, |i| i + 1);
            let b = (near..self.keys.len()).rev().find(|&j| straight(first, &self.keys[j], &self.keys[1..j])).unwrap_or(near);
            let b = &self.keys[b];
            return Some((first, Some(b), (value - first.0) as f32 / (b.0 - first.0) as f32));
        }
        if self.keys.len() >= 2 && value > last.0 {
            let n = self.keys.len();
            let near = self.keys[..n - 1].iter().rposition(|k| last.0 - k.0 >= far).unwrap_or(n - 2);
            let b = (0..=near).find(|&j| straight(last, &self.keys[j], &self.keys[j + 1..n - 1])).unwrap_or(near);
            let b = &self.keys[b];
            return Some((last, Some(b), (last.0 - value) as f32 / (last.0 - b.0) as f32));
        }
        let i = self.keys.iter().rposition(|k| k.0 <= value).unwrap_or(0);
        let a = self.keys.get(i)?;
        match self.keys.get(i + 1) {
            Some(b) if a.0 < value && value < b.0 => Some((a, Some(b), (value - a.0) as f32 / (b.0 - a.0) as f32)),
            _ => Some((a, None, 0.0)),
        }
    }
}

/// Every key in `mid` sets the same pieces as `end` and `far`, with the same frames, and each transform entry lies
/// on the straight line from `end` to `far` within twip rounding (0.06 px; 0.002 for scale / turn entries).
fn straight(end: &(i32, Vec<Op>), far: &(i32, Vec<Op>), mid: &[(i32, Vec<Op>)]) -> bool {
    let sets = |ops: &Vec<Op>| -> Option<Vec<(String, Props)>> {
        ops.iter().map(|op| match op { Op::Set { path, props, .. } => Some((path.clone(), props.clone())), _ => None }).collect()
    };
    let (Some(e), Some(f)) = (sets(&end.1), sets(&far.1)) else { return false };
    if e.len() != f.len() {
        return false;
    }
    for k in mid {
        let Some(m) = sets(&k.1) else { return false };
        if m.len() != e.len() {
            return false;
        }
        let t = (k.0 - end.0) as f32 / (far.0 - end.0) as f32;
        for ((pe, ae), ((pf, af), (pm, am))) in e.iter().zip(f.iter().zip(m.iter())) {
            if pe != pf || pe != pm || ae.frame != am.frame || af.frame != am.frame {
                return false;
            }
            for i in 0..6 {
                let want = ae.transform.0[i] + (af.transform.0[i] - ae.transform.0[i]) * t;
                if (am.transform.0[i] - want).abs() > if i < 4 { 0.002 } else { 0.06 } {
                    return false;
                }
            }
        }
    }
    true
}

/// Blend two transforms as scale, turn, slant and position (a turning arm keeps its length; entry
/// by entry it would shrink half way).
pub fn lerp_affine(a: &Affine, b: &Affine, t: f32) -> Affine {
    // [a b c d] = rotation(angle) * [[sx, slant*sy], [0, sy]]
    fn parts(m: &Affine) -> [f32; 4] {
        let [a, b, c, d, ..] = m.0;
        let sx = (a * a + b * b).sqrt();
        if sx == 0.0 {
            return [0.0, 0.0, 0.0, d];
        }
        let angle = b.atan2(a);
        let sy = (a * d - b * c) / sx;
        let slant = if sy == 0.0 { 0.0 } else { (a * c + b * d) / (sx * sy) };
        [sx, angle, slant, sy]
    }
    let (p, q) = (parts(a), parts(b));
    let mut turn = q[1] - p[1];
    if turn > std::f32::consts::PI {
        turn -= std::f32::consts::TAU;
    } else if turn < -std::f32::consts::PI {
        turn += std::f32::consts::TAU;
    }
    let sx = p[0] + (q[0] - p[0]) * t;
    let angle = p[1] + turn * t;
    let slant = p[2] + (q[2] - p[2]) * t;
    let sy = p[3] + (q[3] - p[3]) * t;
    let (s, c) = angle.sin_cos();
    let (tx, ty) = (a.0[4] + (b.0[4] - a.0[4]) * t, a.0[5] + (b.0[5] - a.0[5]) * t);
    Affine([c * sx, s * sx, c * slant * sy - s * sy, s * slant * sy + c * sy, tx, ty])
}

/// The transforms an edit sets, by node path: a Set's (unless it keeps the transform) and every node
/// of the subtrees a Replace or Children edit brings in.
pub fn op_transforms(op: &Op) -> Vec<(String, Affine)> {
    fn walk(n: &RigNode, path: String, out: &mut Vec<(String, Affine)>) {
        for c in &n.children {
            walk(c, format!("{path}/{}", c.id), out);
        }
        out.push((path, n.props.transform));
    }
    let join = |p: &str, id: &str| if p.is_empty() { id.to_string() } else { format!("{p}/{id}") };
    let mut out = Vec::new();
    match op {
        Op::Set { path, props, keep } => {
            if keep & Keep::TRANSFORM == 0 {
                out.push((path.clone(), props.transform));
            }
        }
        Op::Replace { path, node } => walk(node, path.clone(), &mut out),
        Op::Children { path, list } => {
            for c in list {
                if let ChildRef::New(n) = c {
                    walk(n, join(path, &n.id), &mut out);
                }
            }
        }
        Op::Reorder { .. } => {}
    }
    out
}

/// Apply a slider at a value: the lower key's edits, then each transform the upper key sets blended
/// from where the lower key left it.
pub fn apply_slider(tree: &mut RigNode, slider: &Slider, value: i32) {
    let Some((a, b, t)) = slider.span(value) else { return };
    for op in &a.1 {
        apply_op(tree, op);
    }
    for op in b.map(|b| b.1.as_slice()).unwrap_or_default() {
        for (path, to) in op_transforms(op) {
            if let Some(n) = tree.find_mut(&path) {
                n.props.transform = lerp_affine(&n.props.transform, &to, t);
            }
        }
    }
}

/// Apply several sliders together. Each one's edits change the structure as recorded, but its
/// transforms count as a change from the base (`new * base^-1`), and the changes multiply: a slider
/// that moves more pieces (thigh) acts on the result of one that moves fewer (lower leg), the way
/// KKL places the lower leg from the thigh's angle; among equals a pure move goes outermost.
/// Pieces of a forearm that items dress (Huku_Ude): the new instance takes their state, in the place its own timeline gives.
fn redress_arm(new: &mut RigNode, old: &RigNode) {
    const DRESS: [&str; 11] = ["Tsyatu", "Ysyatu", "Vest", "Seihuku", "Elbowpad", "Bracelet", "Glove", "Glove_mask", "Wristband", "item", "itemSwapMc"];
    for c in &mut new.children {
        let Some(o) = old.children.iter().find(|o| o.id == c.id) else { continue };
        if DRESS.contains(&c.id.as_str()) {
            let (t, d, cd) = (c.props.transform, c.depth, c.props.clip_depth);
            *c = o.clone();
            c.props.transform = t;
            c.depth = d;
            c.props.clip_depth = cd;
        } else {
            redress_arm(c, o);
        }
    }
}

pub fn apply_sliders(tree: &mut RigNode, base: &RigNode, active: &[(&Slider, i32)], sprites: &[SpriteDef]) {
    // structure first from the outside in: an upper arm's frame lays out the forearm sprite, whose
    // own frame comes after
    let depth = |s: &Slider, v: i32| s.span(v).map_or(usize::MAX, |(a, _, _)| a.1.iter().map(|op| match op {
        Op::Set { path, .. } | Op::Replace { path, .. } | Op::Children { path, .. } | Op::Reorder { path, .. } => path.matches('/').count(),
    }).min().unwrap_or(usize::MAX));
    let mut active: Vec<(&Slider, i32)> = active.to_vec();
    active.sort_by_key(|(s, v)| depth(s, *v));
    // per slider: the transforms it sets (blended between its keys) as changes from the base
    let mut changes: Vec<(usize, bool, HashMap<String, Affine>)> = Vec::new();
    let mut pre: HashMap<String, Option<Affine>> = HashMap::new();
    let mut absolute: HashMap<String, Affine> = HashMap::new();
    for (slider, value) in &active {
        let Some((a, b, t)) = slider.span(*value) else { continue };
        let mut targets: HashMap<String, Affine> = a.1.iter().flat_map(op_transforms).collect();
        for op in b.map(|b| b.1.as_slice()).unwrap_or_default() {
            for (path, to) in op_transforms(op) {
                let from = targets.get(&path).copied().or_else(|| base.find(&path).map(|n| n.props.transform)).unwrap_or(to);
                targets.insert(path, lerp_affine(&from, &to, t));
            }
        }
        for path in targets.keys() {
            pre.entry(path.clone()).or_insert_with(|| tree.find(path).map(|n| n.props.transform));
        }
        for op in &a.1 {
            // an arm angle's recorded forearm holds the base's dress: KKL's Huku_Ude dresses the new instance again
            let old = match op {
                Op::Children { path, .. } if path.ends_with("/hand/arm1") => tree.find(path).cloned(),
                _ => None,
            };
            apply_op_in(tree, op, sprites);
            if let (Some(old), Op::Children { path, .. }) = (old, op) {
                if let Some(n) = tree.find_mut(path) {
                    redress_arm(n, &old);
                }
            }
        }
        let mut d = HashMap::new();
        for (path, to) in targets {
            match base.find(&path) {
                Some(n) => {
                    d.insert(path, n.props.transform.inverse().then(&to));
                }
                // a piece the slider brings in: placed where recorded
                None => {
                    absolute.insert(path, to);
                }
            }
        }
        let moves_only = d.values().all(|m| {
            let [a, b, c, dd, ..] = m.0;
            (a - 1.0).abs() < 1e-4 && b.abs() < 1e-4 && c.abs() < 1e-4 && (dd - 1.0).abs() < 1e-4
        });
        changes.push((d.len(), moves_only, d));
    }
    // outermost first: more pieces, then pure moves
    changes.sort_by(|x, y| y.0.cmp(&x.0).then(y.1.cmp(&x.1)));
    for (path, start) in pre {
        let Some(n) = tree.find_mut(&path) else { continue };
        let mut m = match (absolute.get(&path), start) {
            (Some(a), _) => *a,
            (None, Some(s)) => s,
            (None, None) => n.props.transform,
        };
        for (_, _, d) in changes.iter().rev() {
            if let Some(x) = d.get(&path) {
                m = m.then(x);
            }
        }
        n.props.transform = m;
    }
}

/// A sprite of the art (a Flash MovieClip symbol): per frame, the pieces its timeline shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteDef {
    /// "movie:id", for finding it again
    pub name: String,
    pub frames: Vec<Vec<FrameSlot>>,
    /// named hit boxes of the sprite's first frame (never drawn; the game's hit tests read them)
    #[serde(default)]
    pub hits: Vec<HitBox>,
    /// per frame, Flash's currentLabel: the frame's label or the last one before it ("" = none)
    #[serde(default)]
    pub labels: Vec<String>,
}

/// One piece a sprite's frame shows: what it is and where the timeline puts it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameSlot {
    pub id: String,
    pub depth: i32,
    pub clip_depth: i32,
    pub transform: Affine,
    pub tint: Option<Tint>,
    pub visible: bool,
    pub blend: Blend,
    pub art: SlotArt,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SlotArt {
    Shape(u32),
    /// another sprite, shown at its first frame when the piece appears
    Sprite(u32),
    Empty,
}

/// A fresh piece for a frame slot (a sprite one laid out at its first frame).
pub fn instantiate(slot: &FrameSlot, sprites: &[SpriteDef]) -> RigNode {
    let (kind, sprite) = match slot.art {
        SlotArt::Shape(i) => (NodeKind::Shape(i), None),
        SlotArt::Sprite(i) => (NodeKind::Group, Some(i)),
        SlotArt::Empty => (NodeKind::Empty, None),
    };
    let props = Props { transform: slot.transform, tint: slot.tint, visible: slot.visible, blend: slot.blend, clip_depth: slot.clip_depth, mask: None, is_mask: false, frame: if sprite.is_some() { 1 } else { 0 } };
    let children = sprite.and_then(|i| sprites.get(i as usize)).and_then(|d| d.frames.first()).map(|f| f.iter().map(|s| instantiate(s, sprites)).collect()).unwrap_or_default();
    RigNode { id: slot.id.clone(), kind, depth: slot.depth, props, children, sprite }
}

/// Show another frame of a sprite node, the way Flash does: pieces the new frame also has (same
/// id and art) stay, with their own state, and take the timeline's placement; the others are
/// replaced by fresh pieces; pieces added by code (depth 16384 and up) stay.
pub fn goto(node: &mut RigNode, frame: u16, sprites: &[SpriteDef]) {
    let Some(def) = node.sprite.and_then(|i| sprites.get(i as usize)) else { return };
    let Some(slots) = def.frames.get(frame as usize - 1) else { return };
    let mut old: Vec<RigNode> = std::mem::take(&mut node.children);
    let mut kids = Vec::new();
    for slot in slots {
        let fresh = instantiate(slot, sprites);
        match old.iter().position(|c| c.id == slot.id && c.kind == fresh.kind && c.sprite == fresh.sprite) {
            Some(j) => {
                let mut c = old.remove(j);
                c.props.transform = slot.transform;
                c.props.clip_depth = slot.clip_depth;
                c.depth = slot.depth;
                kids.push(c);
            }
            None => kids.push(fresh),
        }
    }
    kids.extend(old.into_iter().filter(|c| c.depth >= 16384));
    node.children = kids;
    node.props.frame = frame;
}

/// `worn`: the tab is worn. `field`: a setting of `tab` equals `eq`. `table`: table[option of tab] equals `eq`.
/// `table2`: table2[option of tab][option of index_tab] equals `eq`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderCond {
    #[serde(default)]
    pub worn: Option<String>,
    #[serde(default)]
    pub tab: Option<String>,
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default)]
    pub table: Option<Vec<i32>>,
    #[serde(default)]
    pub table2: Option<Vec<Vec<i32>>>,
    #[serde(default)]
    pub index_tab: Option<String>,
    #[serde(default)]
    pub eq: i32,
    /// holds while this piece exists in the rig (order rules only)
    #[serde(default)]
    pub exists: Option<String>,
    /// holds while table[frame of this piece] == eq (order rules only)
    #[serde(default)]
    pub frame_of: Option<String>,
    /// holds while this slider's value is <= `le`
    #[serde(default)]
    pub slider: Option<String>,
    #[serde(default)]
    pub le: i32,
    /// holds while every one of these holds (with `not`: a negated group)
    #[serde(default)]
    pub all: Vec<OrderCond>,
    /// holds while at least one of these holds
    #[serde(default)]
    pub any: Vec<OrderCond>,
    /// the condition's result is reversed
    #[serde(default)]
    pub not: bool,
    /// holds while this piece's current frame label (Flash currentLabel) starts with one of `label_in`
    #[serde(default)]
    pub label_of: Option<String>,
    #[serde(default)]
    pub label_in: Vec<String>,
}

/// Rotation (degrees) = from + (to - from) * slider / range, set on each path inside the copy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PieceRotation {
    pub slider: String,
    pub from: f32,
    pub to: f32,
    pub paths: Vec<String>,
}

/// A copy piece's matrix from sliders; each [from, to] is per side (0, 1), over the slider's range. Position stays as it was.
/// Skew is in radians, rotation in degrees. `mirror_attach`: attach points where side 1's x scale stays positive.
/// `skip_attach`: attach points that keep the recorded matrix. Copy setting `reversal` = 1 flips the x scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopyMatrix {
    pub path: String,
    pub scale_x: String,
    pub scale_y: String,
    pub rotation: String,
    pub skew: String,
    pub scale_range: [f32; 2],
    pub rotation_range: [[f32; 2]; 2],
    pub skew_range: [[f32; 2]; 2],
    #[serde(default)]
    pub mirror_attach: Vec<i32>,
    #[serde(default)]
    pub skip_attach: Vec<i32>,
    /// pieces (paths in the copy) whose rotation is set to the piece's rotation times `counter_sign[side]`
    /// (KKL Huku_RibonSet 666-720: the balls stay upright)
    #[serde(default)]
    pub counter: Vec<String>,
    #[serde(default)]
    pub counter_sign: [f32; 2],
    /// per attach point settings (first whose `attach` lists it, or has none, wins); when set, they replace the ranges
    /// above and the side mirror rule (KKL Huku_MarkSet: other ranges and signs on the eyes than on the head)
    #[serde(default)]
    pub variants: Vec<CopyMatrixVariant>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyMatrixVariant {
    #[serde(default)]
    pub attach: Vec<i32>,
    pub scale_range: [f32; 2],
    /// per side: rotation in degrees from..to by the rotation slider, then `rotation_add`
    pub rotation_range: [[f32; 2]; 2],
    pub skew_range: [[f32; 2]; 2],
    /// per side: scaleX sign
    pub sx_sign: [f32; 2],
    #[serde(default)]
    pub rotation_add: f32,
}

/// A copy piece's place from sliders: x = `x_range[side]` over slider `x` plus `fine_x_range[side]` over `fine_x`, y
/// likewise (one range for both sides). Each sum is cut to twips (1/20 px, toward zero) as Flash stores it. The first
/// variant listing the copy's attach point replaces the ranges it names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyPlace {
    pub path: String,
    pub x: String,
    pub y: String,
    pub fine_x: String,
    pub fine_y: String,
    pub x_range: [[f32; 2]; 2],
    pub y_range: [f32; 2],
    pub fine_x_range: [[f32; 2]; 2],
    pub fine_y_range: [f32; 2],
    #[serde(default)]
    pub variants: Vec<CopyPlaceVariant>,
}

/// An empty holder made under `path`'s parent when a copy is mounted in it and it is missing (the game creates it on
/// demand). Its place: right above sibling `above`, right below sibling `below`, else first (drawn under all).
/// Its matrix: the chain of `boxes`, each Flash createBox(sx, sy, rotation in degrees, x, y) as formulas (Flash's own: [sx cos, sy sin, -sx sin, sy cos]), the first
/// applied first (innermost); none = identity. `visible`: a formula, non-zero = shown. `table2` is what the
/// formulas' `table2[i][j]` reads. Formulas run once the copies are in the tree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyHolder {
    pub path: String,
    #[serde(default)]
    pub above: Option<String>,
    #[serde(default)]
    pub below: Option<String>,
    #[serde(default)]
    pub boxes: Vec<[String; 5]>,
    #[serde(default)]
    pub visible: Option<String>,
    #[serde(default)]
    pub table2: Vec<Vec<f32>>,
    /// the boxes are a display object's scaleX / scaleY / rotation properties ([sx cos, sx sin, -sy sin, sy cos]),
    /// not createBox
    #[serde(default)]
    pub props: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyPlaceVariant {
    pub attach: Vec<i32>,
    #[serde(default)]
    pub x_range: Option<[[f32; 2]; 2]>,
    #[serde(default)]
    pub y_range: Option<[f32; 2]>,
}

fn one() -> f32 {
    1.0
}

/// While `when` holds, `field` (x, y, sx, sy, frame, nomask) of `path` = base + scale * table[option of tab]. sx and sy keep the piece's mirror.
/// frame: go to that frame; nomask: a non-zero value drops the piece's mask; mirror: a non-zero value mirrors the piece on x
/// (if it is not already). For these, 0 leaves the piece as it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OptionSet {
    /// the tab whose option picks the table row (and whose colours a frame change paints with); may be empty with `expr`
    #[serde(default)]
    pub tab: String,
    pub path: String,
    pub field: String,
    #[serde(default)]
    pub table: Vec<f32>,
    #[serde(default)]
    pub base: f32,
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default)]
    pub when: Vec<OrderCond>,
    /// row index from this setting of `tab` (default 0) instead of the tab's option; "var:NAME" = a value an earlier rule set
    #[serde(default)]
    pub setting: Option<String>,
    /// value = table2[row][value NAME] instead of table[row]
    #[serde(default)]
    pub col_var: Option<String>,
    #[serde(default)]
    pub table2: Vec<Vec<f32>>,
    /// x / y / sx / sy: the value is added to that piece's current x / y / scale (a piece placed or sized relative to another one)
    #[serde(default)]
    pub relative_to: Option<String>,
    /// a formula for the value instead of the table lookup (`crate::expr`): `table[opt(Hair)] * 0.5`, `int(6 -
    /// slider(EyeballWidth) / 200)`. It can read `opt(Tab)`, `worn(Tab)`, `set(Tab, field)`, `slider(Name)`,
    /// `frame(path)`, `exists(path)`, `shown(path)`, `x/y/sx/sy/rot(path)`, the rule's `table[i]` and `table2[i][j]`,
    /// and values earlier rules set (a bare name). `base` and `scale` still apply. No value = the rule does nothing.
    #[serde(default)]
    pub expr: Option<String>,
    /// a formula for the condition, on top of `when`: the rule runs while it is not 0
    #[serde(default)]
    pub when_expr: Option<String>,
    /// when the rule runs while the tree is built: "" with the draw-order rules, "late" after the layer swaps,
    /// "copies" after the accessory copies are mounted
    #[serde(default)]
    pub stage: String,
    /// field `after`: the piece moves right after its sibling `names[value]`; field `swap`: the piece and that
    /// sibling trade places (KKL's swapChildren with a layer guide). A negative value or one past the list leaves it
    #[serde(default)]
    pub names: Vec<String>,
    /// the rule replaces what the recording holds for `setting`: a tab setting loses its recorded edits, a
    /// `slider:NAME` its recorded keys (both keep their default)
    #[serde(default)]
    pub replaces: bool,
}
