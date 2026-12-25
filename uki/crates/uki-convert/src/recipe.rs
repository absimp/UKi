//! Recipe -> pack. A recipe describes how Kisekae's pieces form a character and its options using
//! only references (SWF file + character id) and numbers; the art itself is read from the user's
//! Kisekae install here.

use std::collections::HashMap;

use serde::Deserialize;
use uki_format::{Affine, Art, Blend, ChildRef, FrameSlot, HitBox, Keep, NodeKind, Op, Pack, Props, RigNode, SlotArt, SpriteDef, Tab, Tint, Variant};
use uki_swf::Movie;

use crate::flatten::shape_art;

#[derive(Deserialize)]
struct RNode {
    id: String,
    k: String,
    #[serde(default)]
    m: Option<String>,
    #[serde(default)]
    c: i32,
    #[serde(default)]
    d: i32,
    #[serde(flatten)]
    props: RProps,
    #[serde(default)]
    ch: Vec<RNode>,
}

#[derive(Deserialize, Default)]
struct RProps {
    #[serde(default)]
    f: Option<i32>,
    #[serde(default)]
    t: Option<[f32; 6]>,
    #[serde(default)]
    cx: Option<[f32; 8]>,
    #[serde(default = "yes", deserialize_with = "null_yes")]
    v: bool,
    #[serde(default)]
    bl: Option<String>,
    #[serde(default, deserialize_with = "null_zero")]
    cd: i32,
    #[serde(default)]
    mask: Option<String>,
    #[serde(default, rename = "isMask")]
    is_mask: bool,
}

fn yes() -> bool {
    true
}

// the root node's record has no visibility or clip depth (null)
fn null_yes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(d)?.unwrap_or(true))
}

fn null_zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    Ok(Option::<i32>::deserialize(d)?.unwrap_or(0))
}

#[derive(Deserialize)]
struct RChild {
    #[serde(default)]
    keep: Option<String>,
    #[serde(default)]
    new: Option<RNode>,
}

#[derive(Deserialize)]
struct ROp {
    op: String,
    path: String,
    #[serde(flatten)]
    props: RProps,
    #[serde(default)]
    node: Option<RNode>,
    #[serde(default)]
    list: Vec<RChild>,
}

#[derive(Deserialize)]
struct RTab {
    name: String,
    category: String,
    label: String,
    default: u32,
    options: Vec<Vec<ROp>>,
    #[serde(default)]
    part_of: Option<String>,
}

#[derive(Deserialize)]
struct Recipe {
    base: RNode,
    tabs: Vec<RTab>,
}

pub struct Converter<'a> {
    movies: &'a HashMap<String, Movie>,
    shapes: Vec<Art>,
    shape_index: HashMap<(String, i32), u32>,
    sprites: Vec<SpriteDef>,
    sprite_index: HashMap<(String, u16), Option<u32>>,
    /// ids from the root down to the node being built (rules match pieces by their place)
    stack: Vec<String>,
    hit_index: HashMap<(String, u16), Option<u32>>,
    pub missing: usize,
    /// per movie: id in the build the recipe was recorded on -> id in `movies` (see idmap)
    pub remap: HashMap<String, HashMap<u16, u16>>,
    /// paths (from the rig root) of clips whose frames a rule picks (check tabs): keep their sprite
    pub keep: std::collections::HashSet<String>,
    /// full paths of clips that keep their recorded frame number
    pub frame_kept: std::collections::HashSet<String>,
    /// accessory options to build from the art (see `fill_accessory`)
    pub fills: Vec<Fill>,
    /// clips one tab's option picks the frame of inside another tab's clip (`clip_picks.json`)
    pub picks: Vec<ClipPick>,
}

#[derive(Deserialize, Clone)]
pub struct Fill {
    pub family: String,
    pub movie: String,
    pub holder_id: u16,
    #[serde(default)]
    pub holder: String,
    #[serde(default)]
    pub pieces: Vec<String>,
    pub offset: u16,
    pub count: usize,
    /// per option (KKL Dress_data; one row = all options): hex color per slot
    #[serde(default)]
    pub colors: Vec<[Option<String>; 3]>,
}

impl<'a> Converter<'a> {
    pub fn new(movies: &'a HashMap<String, Movie>) -> Self {
        Converter { picks: Vec::new(), frame_kept: Default::default(), movies, shapes: Vec::new(), shape_index: HashMap::new(), sprites: Vec::new(), sprite_index: HashMap::new(), stack: Vec::new(), hit_index: HashMap::new(), missing: 0, remap: HashMap::new(), keep: Default::default(), fills: Vec::new() }
    }

    fn shape(&mut self, movie: &str, id: i32) -> Option<u32> {
        let key = (movie.to_string(), id);
        if let Some(&i) = self.shape_index.get(&key) {
            return Some(i);
        }
        let id = match self.remap.get(movie) {
            Some(map) => map.get(&(id as u16)).copied(),
            None => Some(id as u16),
        };
        let art = id.and_then(|id| self.movies.get(movie).and_then(|m| shape_art(m, id)));
        let Some(art) = art else {
            if std::env::var_os("UKI_MISSING").is_some() {
                eprintln!("missing {movie} {}", key.1);
            }
            self.missing += 1;
            return None;
        };
        self.shapes.push(art);
        let i = (self.shapes.len() - 1) as u32;
        self.shape_index.insert(key, i);
        Some(i)
    }

    /// A sprite of the art with every frame of its timeline (the game moves it between frames from its own code).
    fn sprite_def(&mut self, movie: &str, id: u16) -> Option<u32> {
        let key = (movie.to_string(), id);
        if let Some(&r) = self.sprite_index.get(&key) {
            return r;
        }
        let m = self.movies.get(movie)?;
        let Some(uki_swf::Character::Sprite(sp)) = m.characters.get(&id) else {
            self.sprite_index.insert(key, None);
            return None;
        };
        // reserve the slot first: a sprite can show itself further down
        let idx = self.sprites.len() as u32;
        self.sprites.push(SpriteDef { name: format!("{movie}:{id}"), frames: Vec::new(), hits: Vec::new(), labels: Vec::new() });
        self.sprite_index.insert(key, Some(idx));
        let mut frames = Vec::new();
        for f in 1..=sp.frames.len().max(1) {
            let list = crate::flatten::display_list(m, sp, f as u16);
            let mut seen: HashMap<String, usize> = HashMap::new();
            let mut slots = Vec::new();
            for (depth, p) in list {
                let name = p.name.clone().filter(|n| !n.is_empty() && !n.starts_with("instance")).unwrap_or_else(|| "#".into());
                let c = seen.entry(name.clone()).or_insert(0);
                let sid = if *c == 0 && name != "#" { name.clone() } else { format!("{name}{c}") };
                *c += 1;
                let art = match m.characters.get(&p.character) {
                    Some(uki_swf::Character::Shape(_)) => match self.shape(movie, p.character as i32) {
                        Some(i) => SlotArt::Shape(i),
                        None => SlotArt::Empty,
                    },
                    Some(uki_swf::Character::Sprite(_)) => match self.sprite_def(movie, p.character) {
                        Some(i) => SlotArt::Sprite(i),
                        None => SlotArt::Empty,
                    },
                    _ => SlotArt::Empty,
                };
                let ct = p.color;
                slots.push(FrameSlot {
                    id: sid,
                    depth: depth as i32,
                    clip_depth: p.clip_depth as i32,
                    transform: Affine([p.matrix.a, p.matrix.b, p.matrix.c, p.matrix.d, p.matrix.tx / 20.0, p.matrix.ty / 20.0]),
                    tint: if ct.is_identity() { None } else { Some(Tint { mult: ct.mult, add: ct.add }) },
                    visible: p.visible,
                    blend: match p.blend {
                        uki_swf::BlendMode::Multiply => Blend::Multiply,
                        uki_swf::BlendMode::Screen => Blend::Screen,
                        _ => Blend::Normal,
                    },
                    art,
                });
            }
            frames.push(slots);
        }
        self.sprites[idx as usize].frames = frames;
        // Flash's currentLabel per frame: the frame's own label, else the last one before it
        let mut cur = String::new();
        self.sprites[idx as usize].labels = sp.frames.iter().map(|f| {
            if let Some(l) = &f.label {
                cur = l.clone();
            }
            cur.clone()
        }).collect();
        // a kept sprite still answers the game's hit tests
        if let Some(h) = self.hit_def(movie, id) {
            self.sprites[idx as usize].hits = self.sprites[h as usize].hits.clone();
        }
        Some(idx)
    }

    /// A sprite that only carries hit boxes (children named `hitTest*` / `SHitTest*`): the game's hit tests read
    /// them; they are never drawn.
    fn hit_def(&mut self, movie: &str, id: u16) -> Option<u32> {
        let key = (movie.to_string(), id);
        if let Some(&r) = self.hit_index.get(&key) {
            return r;
        }
        let r = (|| {
            let m = self.movies.get(movie)?;
            let Some(uki_swf::Character::Sprite(sp)) = m.characters.get(&id) else { return None };
            let list = crate::flatten::display_list(m, sp, 1);
            let mut hits = Vec::new();
            for (_, p) in list {
                let Some(name) = p.name.as_deref() else { continue };
                if !(name.starts_with("hitTest") || name.starts_with("SHitTest")) {
                    continue;
                }
                let b = char_bounds(m, p.character, 0)?;
                hits.push(HitBox { name: name.to_string(), m: [p.matrix.a, p.matrix.b, p.matrix.c, p.matrix.d, p.matrix.tx / 20.0, p.matrix.ty / 20.0], rect: b });
            }
            if hits.is_empty() {
                return None;
            }
            Some(hits)
        })();
        let r = r.map(|hits| {
            self.sprites.push(SpriteDef { name: format!("{movie}:{id}:hits"), frames: Vec::new(), hits, labels: Vec::new() });
            (self.sprites.len() - 1) as u32
        });
        self.hit_index.insert(key, r);
        r
    }

    fn props(p: &RProps) -> Props {
        Props {
            transform: p.t.map(Affine).unwrap_or(Affine::IDENTITY),
            tint: p.cx.map(Tint::from8),
            visible: p.v,
            blend: match p.bl.as_deref() {
                Some("Multiply") => Blend::Multiply,
                Some("Screen") => Blend::Screen,
                _ => Blend::Normal,
            },
            clip_depth: p.cd,
            mask: p.mask.clone().filter(|m| m != "<outside>"),
            is_mask: p.is_mask,
            frame: 0,
        }
    }

    fn node(&mut self, r: &RNode) -> RigNode {
        let kind = match r.k.as_str() {
            "clip" => NodeKind::Group,
            "shape" => match r.m.as_deref().and_then(|m| self.shape(m, r.c)) {
                Some(i) => NodeKind::Shape(i),
                None => NodeKind::Empty,
            },
            _ => NodeKind::Empty,
        };
        // clips the game drives by frame (skirt halves) or measures (hit boxes) keep their sprite
        let sprite = match (r.k.as_str(), r.m.as_deref()) {
            ("clip", Some(m)) if r.c > 0 => {
                if r.id == "skirt0" || r.id == "skirt1" || r.id == "thighMask0" || r.id == "thighMask1" || self.vibrator_driven(&r.id) || self.kept(&r.id) {
                    self.sprite_def(m, r.c as u16)
                } else {
                    self.hit_def(m, r.c as u16)
                }
            }
            _ => None,
        };
        self.stack.push(r.id.clone());
        let children = r.ch.iter().map(|c| self.node(c)).collect();
        self.stack.pop();
        let mut props = Self::props(&r.props);
        if sprite.is_some() && self.frame_kept.contains(&self.stack.iter().map(|s| s.as_str()).chain([r.id.as_str()]).collect::<Vec<_>>().join("/")) {
            props.frame = r.props.f.unwrap_or(0).max(0) as u16;
        }
        RigNode { id: r.id.clone(), kind, depth: r.d, props, children, sprite }
    }

    /// Pieces KKL's EnterFrameClass moves between frames from Vibrator_data (body under `dou_shitaHuku/s`,
    /// the item's `color<i>_<j>`, `kage<i>_<j>`, `obj<i>` under `vibrator/.../item`).
    fn vibrator_driven(&self, id: &str) -> bool {
        let body = id == "chitu" || id == "b_s_kuri" || (id.starts_with("b_s_main") || id.starts_with("b_s_hida")) && (id.contains("_kage") || id.contains("_color"));
        if body {
            return self.stack.iter().any(|s| s == "dou_shitaHuku");
        }
        // the clip layer and line clip KKL switches with the table (Huku_VibratorSet: row [7])
        if (id == "maskMc" || id == "senMc") && self.stack.last().is_some_and(|s| s == "vibrator") {
            return true;
        }
        let item = id.starts_with("obj") || id.starts_with("sen") || (id.starts_with("color") || id.starts_with("kage")) && id.contains('_');
        item && self.stack.last().is_some_and(|s| s == "item") && self.stack.iter().any(|s| s == "vibrator")
    }

    fn kept(&self, id: &str) -> bool {
        !self.keep.is_empty() && {
            let mut p: Vec<&str> = self.stack.iter().map(|s| s.as_str()).collect();
            p.push(id);
            (0..p.len()).any(|i| self.keep.contains(&p[i..].join("/")))
        }
    }

    fn at<T>(&mut self, path: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.stack, path.split('/').filter(|s| !s.is_empty()).map(String::from).collect());
        let r = f(self);
        self.stack = saved;
        r
    }

    fn op(&mut self, o: &ROp) -> Option<Op> {
        Some(match o.op.as_str() {
            "set" => {
                let mut props = Self::props(&o.props);
                // clips the rules drive by frame keep theirs (else the frame is only in the recorded children)
                if self.frame_kept.contains(&o.path) {
                    props.frame = o.props.f.unwrap_or(0).max(0) as u16;
                }
                Op::Set { path: o.path.clone(), props, keep: 0 }
            }
            "replace" => {
                let parent = o.path.rsplit_once('/').map_or("", |p| p.0).to_string();
                let n = o.node.as_ref()?;
                Op::Replace { path: o.path.clone(), node: self.at(&parent, |c| c.node(n)) }
            }
            "children" => Op::Children {
                path: o.path.clone(),
                list: o
                    .list
                    .iter()
                    .filter_map(|c| match (&c.keep, &c.new) {
                        (Some(k), _) => Some(ChildRef::Keep(k.clone())),
                        (_, Some(n)) => Some(ChildRef::New(self.at(&o.path, |c| c.node(n)))),
                        _ => None,
                    })
                    .collect(),
            },
            _ => return None,
        })
    }

    /// Build a pack from recipe JSON plus context probes: (tab, when_tab, lines "b<TAB>a<TAB>edits",
    /// where edits "=" means "same as the tab's own") and worn probes: (tab, lines "default<TAB>1|0",
    /// "show<TAB>edits", "<option><TAB>edits").
    /// `settings`: (tab, field, parts/set_<tab>__<field>.jsonl contents).
    /// `accessories`: (family, parts/acc_<family>.jsonl contents).
    pub fn convert(mut self, recipe_json: &str, contexts: &[(String, String, String)], worn: &[(String, String)], settings: &[(String, String, String)], sliders: &[SliderFile], accessories: &[(String, String)]) -> Result<(Pack, usize), String> {
        let recipe: Recipe = serde_json::from_str(recipe_json).map_err(|e| e.to_string())?;
        let base = self.node(&recipe.base);
        let mut tabs = Vec::new();
        for t in &recipe.tabs {
            let options = t.options.iter().map(|ops| keep_unchanged(&base, ops.iter().filter_map(|o| self.op(o)).collect())).collect();
            tabs.push(Tab { name: t.name.clone(), category: t.category.clone(), label: t.label.clone(), default: t.default, options, color_slots: 0, bindings: Vec::new(), toggles: Vec::new(), default_colors: Vec::new(), variants: Vec::new(), worn: true, show: Vec::new(), hide: Vec::new(), slot_offset: Vec::new(), slot_count: Vec::new(), settings: Vec::new(), part_of: t.part_of.clone() });
        }
        for (tab, lines) in worn {
            let Some(i) = tabs.iter().position(|t| &t.name == tab) else { continue };
            let mut hide = vec![Vec::new(); tabs[i].options.len()];
            for line in lines.lines() {
                let Some((key, edits)) = line.split_once('\t') else { continue };
                if key == "default" {
                    tabs[i].worn = edits == "1";
                    continue;
                }
                let ops: Vec<ROp> = serde_json::from_str(edits).map_err(|e| format!("worn {tab}: {e}"))?;
                let ops: Vec<Op> = ops.iter().filter_map(|o| self.op(o)).collect();
                match key {
                    // recorded on top of the base like the options: what it leaves as it was stays the current state
                    "show" => tabs[i].show = keep_unchanged(&base, ops),
                    k => {
                        if let Some(h) = k.parse::<usize>().ok().and_then(|o| hide.get_mut(o)) {
                            *h = ops;
                        }
                    }
                }
            }
            tabs[i].hide = hide;
        }
        for (tab, when_tab, lines) in contexts {
            let mut by_b: std::collections::BTreeMap<u32, Vec<(u32, Vec<Op>)>> = Default::default();
            for line in lines.lines() {
                let mut p = line.splitn(3, '\t');
                let (Some(b), Some(a), Some(edits)) = (p.next(), p.next(), p.next()) else { continue };
                if edits == "=" {
                    continue;
                }
                let ops: Vec<ROp> = serde_json::from_str(edits).map_err(|e| format!("{tab} on {when_tab}: {e}"))?;
                let ops = ops.iter().filter_map(|o| self.op(o)).collect();
                by_b.entry(b.parse().map_err(|_| "bad context line")?).or_default().push((a.parse().map_err(|_| "bad context line")?, ops));
            }
            // variant edits were recorded on top of when_tab's option b: let each Set keep what it did not
            // change there (else e.g. a boot recorded without trousers hides the trouser leg again)
            let when_ops: Vec<Vec<Op>> = tabs.iter().find(|t| &t.name == when_tab).map(|t| t.options.clone()).unwrap_or_default();
            let Some(t) = tabs.iter_mut().find(|t| &t.name == tab) else { continue };
            for (b, options) in by_b {
                let mut ctx = base.clone();
                for op in when_ops.get(b as usize).into_iter().flatten() {
                    uki_format::apply_op(&mut ctx, op);
                }
                let options = options.into_iter().map(|(a, ops)| (a, keep_unchanged(&ctx, ops))).collect();
                t.variants.push(Variant { when_tab: when_tab.clone(), when_option: b, options, bindings: Vec::new() });
            }
        }
        for (tab, field, lines) in settings {
            self.add_setting(&base, &mut tabs, tab, field, lines)?;
        }
        let sliders = sliders.iter().map(|f| self.slider(&base, &f.name, &f.category, f.range, f.item.clone(), &f.lines)).collect::<Result<Vec<_>, _>>()?;
        // multi-copy accessories: (family, parts/acc_<family>.jsonl contents)
        let mut accessories = accessories.iter().map(|(n, l)| self.accessory(&base, n, n, n, l)).collect::<Result<Vec<_>, _>>()?;
        for f in std::mem::take(&mut self.fills) {
            if let Some(a) = accessories.iter_mut().find(|a| a.name == f.family) {
                let first_new = a.options.len();
                let n = self.fill_accessory(a, &f.movie, f.holder_id, &f.holder, &f.pieces, f.offset, f.count);
                if !f.colors.is_empty() {
                    let hex = |h: &Option<String>| h.as_deref().and_then(|h| u32::from_str_radix(h, 16).ok()).map(|v| uki_format::Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255));
                    // one shared entry (KKL HairEx: the slot's colours, following the hair; the same for every option):
                    // built options take the colours the recorded first option carries (its tints), as recorded ones
                    // show them, not the entry's raw codes (pink)
                    let recorded = |slot: u8| -> Option<uki_format::Rgba> {
                        let node = &a.options.first()?[0];
                        a.bindings.first()?.iter().filter(|b| b.slot == slot && b.shade.is_none())
                            .find_map(|b| node.find(&b.path).and_then(|n| n.props.tint).filter(|t| t.mult[..3].iter().all(|m| *m == 0.0)))
                            .map(|t| uki_format::Rgba(t.add[0].round().clamp(0.0, 255.0) as u8, t.add[1].round().clamp(0.0, 255.0) as u8, t.add[2].round().clamp(0.0, 255.0) as u8, 255))
                    };
                    let shared = (f.colors.len() == 1).then(|| { let r = &f.colors[0]; vec![recorded(0).or(hex(&r[0])), recorded(1).or(hex(&r[1])), recorded(2).or(hex(&r[2]))] });
                    a.default_colors = (0..a.options.len()).map(|o| if o < first_new { vec![None; 3] } else if let Some(c) = &shared { c.clone() } else { let r = &f.colors[o.min(f.colors.len() - 1)]; vec![hex(&r[0]), hex(&r[1]), hex(&r[2])] }).collect();
                    if let Some(c) = shared {
                        println!("{}: built options take the recorded colours {c:?}", f.family);
                    }
                }
                println!("{}: {n} options added from {} (now {})", f.family, f.movie, a.options.len());
            }
        }
        // the base's own copies (KKL's base wears a ribbon and a hairpiece) become the character's
        // copies: out of the rig, so a character without them shows none
        let mut base = base;
        fn strip(n: &mut RigNode, is_copy: &dyn Fn(&str) -> bool) {
            n.children.retain(|c| !is_copy(&c.id));
            for c in &mut n.children {
                strip(c, is_copy);
            }
        }
        let ids: Vec<String> = accessories.iter().map(|a| a.copy_id.clone()).collect();
        strip(&mut base, &|id: &str| ids.iter().any(|w| id.strip_prefix(w.as_str()).and_then(|r| r.split_once('_')).is_some_and(|(n, s)| n.parse::<u32>().is_ok() && (s == "0" || s == "1"))));
        let missing = self.missing;
        let mut pack = Pack { menu: Vec::new(), layer_items: Vec::new(), id: "kisekae-base".into(), version: "0.1.0".into(), shapes: std::mem::take(&mut self.shapes), base, tabs, shades: Vec::new(), sliders, inputs: Vec::new(), computed: Vec::new(), sprites: std::mem::take(&mut self.sprites), accessories, default_copies: Vec::new(), pose_pieces: Vec::new(), leg_rule: None, option_sets: Vec::new(), code_tables: String::new(), names: Default::default(), stages: Default::default(), piece_roles: Default::default(), stack: Default::default() };
        for p in std::mem::take(&mut self.picks) {
            for b in self.clip_pick(&mut pack, &p) {
                println!("clip pick: {b}");
            }
        }
        Ok((pack, missing))
    }

    /// A slider from parts/slider_<name>.jsonl (lines "default<TAB>N", "value<TAB>edits from the
    /// base"), keeping only the values that blending between their neighbours cannot reproduce.
    /// `category`, `range` and `item` come from sliders.json (tools/kkl_sliders.py).
    pub fn slider(&mut self, base: &RigNode, name: &str, category: &str, range: i32, item: Option<String>, lines: &str) -> Result<uki_format::Slider, String> {
        let mut default = 0;
        let mut keys: std::collections::BTreeMap<i32, Vec<Op>> = Default::default();
        for line in lines.lines() {
            let Some((v, edits)) = line.split_once('\t') else { continue };
            if v == "default" {
                default = edits.parse().map_err(|_| "bad slider default")?;
                continue;
            }
            let raw: Vec<ROp> = serde_json::from_str(edits).map_err(|e| format!("slider {name}: {e}"))?;
            let ops = keep_unchanged(base, raw.iter().filter_map(|o| self.op(o)).collect());
            keys.insert(v.parse().map_err(|_| "bad slider line")?, ops);
        }
        // a piece every key shows at the same frame: the slider does not drive its frame (that frame is
        // just the item the recording wore, e.g. back hair style 1); keep the frame the option gives
        let mut frames: HashMap<String, std::collections::HashSet<u16>> = HashMap::new();
        for ops in keys.values() {
            for op in ops {
                if let Op::Set { path, props, .. } = op {
                    frames.entry(path.clone()).or_default().insert(props.frame);
                }
            }
        }
        if keys.len() > 1 && std::env::var("UKI_NO_FRAME_KEEP").is_err() {
            for ops in keys.values_mut() {
                for op in ops.iter_mut() {
                    if let Op::Set { path, keep, .. } = op {
                        if frames.get(path).is_some_and(|f| f.len() == 1) {
                            *keep |= uki_format::Keep::FRAME;
                        }
                    }
                }
            }
        }
        keys.insert(default, Vec::new());
        let keys: Vec<(i32, Vec<Op>)> = keys.into_iter().collect();
        let kept = thin_keys(base, &keys, default);
        Ok(uki_format::Slider { name: name.to_string(), category: category.to_string(), default, range, item, keys: kept })
    }
}

/// `clip_picks.json`: see `Converter::clip_pick`.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct ClipPick {
    pub tab: String,
    pub path: String,
    /// the outer clip in the game's files, `<file>:<symbol>`, and the tab that picks its frame: option + `by_add`
    pub clip: String,
    pub by: String,
    pub by_add: u16,
    /// the frame per option of `tab`; past the list (or without one): option + `add`
    #[serde(default)]
    pub frames: Vec<u16>,
    #[serde(default)]
    pub add: u16,
    /// the option also shows the clip (it is hidden while the item is off)
    #[serde(default)]
    pub shows: bool,
}

fn op_path(op: &Op) -> &str {
    match op {
        Op::Set { path, .. } | Op::Replace { path, .. } | Op::Children { path, .. } | Op::Reorder { path, .. } => path,
    }
}

impl Converter<'_> {
    /// Options KKL has but the recording lacks (KKL's later additions): KKL shows option `o` as frame `o + offset`
    /// of the holder sprite (`movie`:`holder_id`) at `holder` in the copy ("" = the copy itself). New options copy
    /// option 0's tree (same place, size, mirror) and take the frame's pieces: with `pieces` empty the holder's
    /// children are the whole frame, else only those children are swapped (their place kept). Colors bind like
    /// option 0 where the same paths exist. Returns how many options were added.
    pub fn fill_accessory(&mut self, acc: &mut uki_format::Accessory, movie: &str, holder_id: u16, holder: &str, pieces: &[String], offset: u16, count: usize) -> usize {
        let Some(def) = self.sprite_def(movie, holder_id) else { return 0 };
        let Some(template) = acc.options.first().cloned() else { return 0 };
        let mut added = 0;
        while acc.options.len() < count {
            let o = acc.options.len();
            let frame = self.sprites[def as usize].frames.get(o + offset as usize - 1).cloned().unwrap_or_default();
            let mut pair = template.clone();
            for node in pair.iter_mut() {
                let Some(h) = node.find_mut(holder) else { continue };
                if pieces.is_empty() {
                    h.children = frame.iter().map(|s| uki_format::instantiate(s, &self.sprites)).collect();
                    h.props.frame = (o + offset as usize) as u16;
                } else {
                    for p in pieces {
                        let Some(c) = h.children.iter_mut().find(|c| &c.id == p) else { continue };
                        match frame.iter().find(|s| &s.id == p) {
                            Some(s) => {
                                let fresh = uki_format::instantiate(s, &self.sprites);
                                c.children = fresh.children;
                                c.sprite = fresh.sprite;
                                c.kind = fresh.kind;
                            }
                            None => c.props.visible = false,
                        }
                    }
                }
            }
            let keep = |b: &Vec<uki_format::ColorBinding>, n: &RigNode| b.iter().filter(|x| n.find(&x.path).is_some()).cloned().collect::<Vec<_>>();
            if let Some(b) = acc.bindings.first() {
                let nb = keep(b, &pair[0]);
                acc.bindings.push(nb);
            }
            if acc.toggles.len() == o {
                // two-tone toggles like option 0's where the same pieces exist
                let t = acc.toggles.first().map(|t| t.iter().filter(|x| pair[0].find(&x.path).is_some()).cloned().collect()).unwrap_or_default();
                acc.toggles.push(t);
            }
            acc.options.push(pair);
            added += 1;
        }
        added
    }

    /// A clip KKL sends to a frame by the tab's option, inside a clip another tab picks the frame of (the lower lash by the
    /// lash design, inside the eye by the eye shape). Recorded, each pair of the two was flat art of its own; here the
    /// clip gets its symbols back from the outer clip's timeline, and the option picks the frame, as KKL does. The part
    /// joins `pose_pieces`: an item can then hold one drawing per symbol. Returns what it could not place.
    pub fn clip_pick(&mut self, pack: &mut Pack, pick: &ClipPick) -> Vec<String> {
        let mut bad = Vec::new();
        let Some((holder, id)) = pick.path.rsplit_once('/') else { return vec![format!("{}: no parent", pick.path)] };
        let Some((movie, sid)) = pick.clip.split_once(':').and_then(|(m, i)| Some((m.to_string(), i.parse::<u16>().ok()?))) else { return vec![format!("bad clip {}", pick.clip)] };
        // (the pack is made: new symbols and shapes go to the end of its lists)
        std::mem::swap(&mut self.sprites, &mut pack.sprites);
        std::mem::swap(&mut self.shapes, &mut pack.shapes);
        let def = self.sprite_def(&movie, sid);
        std::mem::swap(&mut self.sprites, &mut pack.sprites);
        std::mem::swap(&mut self.shapes, &mut pack.shapes);
        let Some(def) = def else { return vec![format!("no clip {}", pick.clip)] };
        let frames = pack.sprites[def as usize].frames.clone();
        let sprites = &pack.sprites;
        // the clip as the outer clip's frame for option `o` of `by` holds it (a frame past the last shows the last)
        let fresh = |o: u32| -> Option<RigNode> {
            let f = frames.get((o as usize + pick.by_add as usize).clamp(1, frames.len()) - 1)?;
            let s = f.iter().find(|s| s.id == id && matches!(s.art, SlotArt::Sprite(_)))?;
            Some(uki_format::instantiate(s, sprites))
        };
        let put = |old: &RigNode, o: u32| -> Option<RigNode> {
            let mut n = fresh(o)?;
            n.depth = old.depth;
            let frame = n.props.frame.max(1);
            n.props = old.props.clone();
            n.props.frame = frame;
            Some(n)
        };
        let Some(by) = pack.tabs.iter().position(|t| t.name == pick.by) else { return vec![format!("no tab {}", pick.by)] };
        let by_default = pack.tabs[by].default;
        match pack.base.find_mut(&pick.path) {
            Some(n) => match put(n, by_default) {
                Some(x) => *n = x,
                None => bad.push(format!("{}: nothing for the base", pick.path)),
            },
            None => bad.push(format!("{}: not in the base", pick.path)),
        }
        let base = pack.base.find(&pick.path).cloned();
        let last = frames.len() as u32;
        for (o, ops) in pack.tabs[by].options.iter_mut().enumerate() {
            let mut met = o as u32 == by_default;
            for op in ops.iter_mut() {
                let Op::Children { path, list } = op else { continue };
                if path != holder {
                    continue;
                }
                for c in list.iter_mut() {
                    let old = match c {
                        ChildRef::New(n) if n.id == id => n.clone(),
                        ChildRef::Keep(k) if k == id => match &base {
                            Some(b) => b.clone(),
                            None => continue,
                        },
                        _ => continue,
                    };
                    met = true;
                    match put(&old, o as u32) {
                        Some(x) => *c = ChildRef::New(x),
                        None => bad.push(format!("{}: nothing for {} {o}", pick.path, pick.by)),
                    }
                }
            }
            if !met && (o as u32 + pick.by_add as u32) < last {
                bad.push(format!("{}: {} {o} does not say which it shows", pick.path, pick.by));
            }
        }
        let below = format!("{}/", pick.path);
        let Some(ti) = pack.tabs.iter().position(|t| t.name == pick.tab) else { return vec![format!("no tab {}", pick.tab)] };
        let t = &mut pack.tabs[ti];
        let default = t.default;
        let set = |ops: &mut Vec<Op>, o: u32| {
            let at = ops.iter().position(|op| op_path(op) == pick.path);
            ops.retain(|op| op_path(op) != pick.path && !op_path(op).starts_with(&below));
            let frame = pick.frames.get(o as usize).copied().unwrap_or(o as u16 + pick.add);
            let props = uki_format::Props { frame, ..Default::default() };
            let at = at.unwrap_or(ops.len()).min(ops.len());
            ops.insert(at, Op::Set { path: pick.path.clone(), props, keep: Keep::ALL & !Keep::FRAME & !if pick.shows { Keep::VISIBLE } else { 0 } });
        };
        for (o, ops) in t.options.iter_mut().enumerate() {
            if o as u32 != default || t.worn {
                set(ops, o as u32);
            }
        }
        if !t.worn {
            set(&mut t.show, default);
        }
        for v in &mut t.variants {
            for (o, ops) in &mut v.options {
                set(ops, *o);
            }
        }
        if !pack.pose_pieces.contains(&pick.path) {
            pack.pose_pieces.push(pick.path.clone());
        }
        bad
    }

    /// A multi-copy accessory family from parts/acc_<name>.jsonl (kklrecord UKI_ACCESSORIES: lines
    /// "key<TAB>{kind, ...}"). Copies are stored relative to themselves: the copy root's own transform
    /// goes to the mount, edits/sliders/bindings use copy-relative paths, per side.
    pub fn accessory(&mut self, base: &RigNode, name: &str, category: &str, label: &str, lines: &str) -> Result<uki_format::Accessory, String> {
        use serde_json::Value;
        let mut rec: HashMap<String, Value> = HashMap::new();
        for l in lines.lines() {
            let Some((k, v)) = l.split_once('\t') else { continue };
            rec.insert(k.to_string(), serde_json::from_str(v).map_err(|e| format!("acc {name} {k}: {e}"))?);
        }
        let defaults = rec.get("defaults").ok_or(format!("acc {name}: no defaults line"))?.clone();
        let opt0 = defaults["option"].as_i64().unwrap_or(0);
        let add0 = defaults["attach"].as_i64().unwrap_or(0);
        let depth0 = defaults["depth"].as_i64().unwrap_or(0);
        // a record's copy node per side (root transform cleared: the mount has it)
        // masks inside the copy point at the recorded copy's full path: made "@/<path in the copy>"
        // (the engine puts the mounted copy's path back)
        fn rel_masks(n: &mut Value, root: &str) {
            if let Some(m) = n.get("mask").and_then(|m| m.as_str()) {
                if let Some(rest) = m.strip_prefix(root) {
                    let rest = rest.trim_start_matches('/').to_string();
                    n["mask"] = Value::String(format!("@/{rest}"));
                }
            }
            if let Some(ch) = n.get_mut("ch").and_then(|c| c.as_array_mut()) {
                for c in ch {
                    rel_masks(c, root);
                }
            }
        }
        let side_node = |r: &Value, side: i64| -> Option<Value> {
            let c = r["copies"].as_array()?.iter().find(|c| c["side"] == side)?;
            let mut n = c["node"].clone();
            let parent = c["parent"].as_str().unwrap_or("");
            let id = n["id"].as_str().unwrap_or("").to_string();
            let root = if parent.is_empty() { id } else { format!("{parent}/{id}") };
            rel_masks(&mut n, &root);
            n["t"] = Value::Null;
            n["id"] = Value::String(String::new());
            Some(n)
        };
        let both = |r: Option<&Value>| -> Option<[Value; 2]> {
            let r = r?;
            let a = side_node(r, 0).or_else(|| side_node(r, 1))?;
            let b = side_node(r, 1).unwrap_or_else(|| a.clone());
            Some([a, b])
        };
        let count = rec.keys().filter_map(|k| k.strip_prefix('o')?.parse::<usize>().ok()).max().map_or(0, |m| m + 1);
        let empty = || RigNode { id: String::new(), kind: NodeKind::Group, depth: 0, props: Props::default(), children: Vec::new(), sprite: None };
        let mut options = Vec::new();
        for o in 0..count {
            options.push(match both(rec.get(&format!("o{o}"))) {
                Some([a, b]) => {
                    let ra: RNode = serde_json::from_value(a).map_err(|e| e.to_string())?;
                    let rb: RNode = serde_json::from_value(b).map_err(|e| e.to_string())?;
                    [self.node(&ra), self.node(&rb)]
                }
                None => [empty(), empty()], // KKL hung on it
            });
        }
        // the copy as recorded at the default attach point / depth / sliders (the option records)
        let reference = both(rec.get(&format!("o{opt0}"))).ok_or(format!("acc {name}: default option o{opt0} missing"))?;
        let copy_id = rec[&format!("o{opt0}")]["copies"][0]["node"]["id"].as_str().and_then(|id| id.rsplit_once('_')).map(|(w, _)| w.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()).unwrap_or_else(|| name.to_string());
        let to_ops = |conv: &mut Self, raw: Vec<Value>| -> Vec<Op> {
            raw.into_iter().filter_map(|v| serde_json::from_value::<ROp>(v).ok()).filter_map(|o| conv.op(&o)).collect()
        };
        // attach points: the values with records, their mounts per depth and side
        let mut values: Vec<i64> = rec.iter().filter(|(_, v)| v["kind"] == "attach").filter_map(|(_, v)| v["attach"].as_i64()).collect();
        values.sort();
        values.dedup();
        let mut attach = Vec::new();
        for a in values {
            // the copy here at the default depth: edits from the reference, and the sliders' base
            let here = both(rec.get(&format!("a{a}d{depth0}")).or_else(|| rec.get(&format!("a{a}d0")))).unwrap_or_else(|| reference.clone());
            let mut mounts = Vec::new();
            for d in 0..=3 {
                let Some(r) = rec.get(&format!("a{a}d{d}")) else { continue };
                let at_depth = both(Some(r));
                let copies: Vec<&Value> = r["copies"].as_array().into_iter().flatten().collect();
                // the copies were the parent's last children (nothing above them but each other): KKL added them
                // on top (addChild) and set no place, so they stay on top whatever moves below ("@top"), not
                // right above the sibling that happened to be last then (Horn, until the horn swaps moved it)
                let names: Vec<&str> = copies.iter().filter_map(|c| c["node"]["id"].as_str()).collect();
                let on_top = |c: &Value| {
                    let mut cur = c;
                    for _ in 0..copies.len() {
                        match cur["above"].as_str() {
                            None => return true,
                            Some(a) if names.contains(&a) => match copies.iter().find(|x| x["node"]["id"].as_str() == Some(a)) {
                                Some(x) => cur = x,
                                None => return false,
                            },
                            Some(_) => return false,
                        }
                    }
                    false
                };
                for c in copies.iter().copied() {
                    let t: Option<[f32; 6]> = serde_json::from_value(c["t"].clone()).ok();
                    let parent = c["parent"].as_str().unwrap_or("").to_string();
                    let transform = t.map(Affine).unwrap_or(Affine::IDENTITY);
                    // a copy whose transform is (nearly) a sibling body part's follows that part (KKL sets
                    // it from the part's): closest sibling within 0.1 scale / 30 px, not another copy
                    let mut follow = None;
                    let mut offset = transform;
                    if transform != Affine::IDENTITY {
                        let rel = |x: &str| x.starts_with(&copy_id) && x.ends_with(|ch: char| ch == '0' || ch == '1') && x.contains('_');
                        let best = base.find(&parent).into_iter().flat_map(|p| p.children.iter()).filter(|x| !rel(&x.id)).map(|x| {
                            let (a, b) = (x.props.transform.0, transform.0);
                            let lin = (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>();
                            let mv = (a[4] - b[4]).abs() + (a[5] - b[5]).abs();
                            (lin, mv, x)
                        }).filter(|(lin, mv, _)| *lin < 0.1 && *mv < 30.0)
                            // KKL places root copies from the head or the waist: those first (holders like
                            // HairBack copy the head's transform but our sliders do not move them all)
                            .min_by(|p, q| {
                                let anchor = |x: &RigNode| if x.id == "head" || x.id == "dou" { 0.0 } else { 1000.0 };
                                (anchor(p.2) + p.0 * 300.0 + p.1).total_cmp(&(anchor(q.2) + q.0 * 300.0 + q.1))
                            });
                        if let Some((_, _, x)) = best {
                            follow = Some(x.id.clone());
                            offset = transform.then(&x.props.transform.inverse());
                        }
                    }
                    let side = c["side"].as_u64().unwrap_or(0) as usize;
                    let edits = match &at_depth {
                        Some(n) if d != depth0 => {
                            let raw = crate::snapdiff::diff(&here[side.min(1)], &n[side.min(1)]);
                            let ops = to_ops(self, raw);
                            let hb: RNode = serde_json::from_value(here[side.min(1)].clone()).map_err(|e| e.to_string())?;
                            let hb = self.node(&hb);
                            keep_unchanged(&hb, ops)
                        }
                        _ => Vec::new(),
                    };
                    mounts.push(uki_format::Mount {
                        depth: d as i32,
                        side: side as u8,
                        parent,
                        below: if on_top(c) { Some("@top".to_string()) } else { c["below"].as_str().map(String::from) },
                        transform: offset,
                        follow,
                        edits,
                        turn: None,
                    });
                }
            }
            let mut sides = Vec::new();
            for s in 0..2 {
                let edits_raw = crate::snapdiff::diff(&reference[s], &here[s]);
                let edits = to_ops(self, edits_raw);
                let rb: RNode = serde_json::from_value(reference[s].clone()).map_err(|e| e.to_string())?;
                let rb = self.node(&rb);
                let edits = keep_unchanged(&rb, edits);
                let base_here: RNode = serde_json::from_value(here[s].clone()).map_err(|e| e.to_string())?;
                let base_here = self.node(&base_here);
                let mut sliders = Vec::new();
                for m in defaults["meters"].as_array().into_iter().flatten() {
                    let mname = m["name"].as_str().unwrap_or("");
                    let default = m["default"].as_i64().unwrap_or(0) as i32;
                    let mut keys: std::collections::BTreeMap<i32, Vec<Op>> = Default::default();
                    for (k, r) in &rec {
                        let Some(v) = k.strip_prefix(&format!("s{a}:{mname}:")).and_then(|v| v.parse::<i32>().ok()) else { continue };
                        let Some(n) = both(Some(r)) else { continue };
                        let ops = to_ops(self, crate::snapdiff::diff(&here[s], &n[s]));
                        keys.insert(v, keep_unchanged(&base_here, ops));
                    }
                    if keys.is_empty() {
                        continue;
                    }
                    keys.insert(default, Vec::new());
                    let keys: Vec<(i32, Vec<Op>)> = keys.into_iter().collect();
                    if keys.iter().all(|(_, o)| o.is_empty()) {
                        continue; // no visible effect here (alpha is not recorded in the tree)
                    }
                    let kept = thin_keys(&base_here, &keys, default);
                    sliders.push(uki_format::Slider { name: mname.to_string(), category: category.to_string(), default, range: m["range"].as_i64().unwrap_or(100) as i32, item: None, keys: kept });
                }
                sides.push(uki_format::AttachSide { edits, sliders });
            }
            attach.push(uki_format::AttachPoint { value: a as i32, mounts, sides });
        }
        // colours per option: paths made relative to the copy (both sides bind the same pieces)
        let mut bindings = vec![Vec::new(); count];
        let mut toggles = vec![Vec::new(); count];
        let mut uncolored = Vec::new();
        for o in 0..count {
            let Some(r) = rec.get(&format!("c{o}")) else { continue };
            // the probe ran but nothing took a colour although the option has colour pieces: the game does not colour it
            let has_color_pieces = |o: usize| options.get(o).is_some_and(|pair: &[RigNode; 2]| {
                fn any_color(n: &RigNode) -> bool { n.id.starts_with("color") || n.children.iter().any(any_color) }
                any_color(&pair[0])
            });
            if r["bindings"].as_array().is_some_and(|a| a.is_empty()) && has_color_pieces(o) {
                uncolored.push(o as u32);
            }
            let roots: Vec<String> = r["roots"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let rel = |p: &str| roots.iter().find_map(|root| if p == root { Some(String::new()) } else { p.strip_prefix(&format!("{root}/")).map(String::from) });
            let list: Vec<RBinding> = serde_json::from_value(r["bindings"].clone()).unwrap_or_default();
            for b in list {
                if b.shade < -1 || b.serr > 1.5 {
                    continue;
                }
                let Some(path) = rel(&b.path) else { continue };
                if bindings[o].iter().any(|x: &uki_format::ColorBinding| x.path == path) {
                    continue;
                }
                bindings[o].push(uki_format::ColorBinding { path, slot: b.slot, slot_expr: None, shade: (b.shade >= 0).then_some(b.shade as u8), source: None, shifted: false });
            }
            let tl: Vec<RToggle> = serde_json::from_value(r["toggles"].clone()).unwrap_or_default();
            for t in tl {
                let Some(path) = rel(&t.path) else { continue };
                if !toggles[o].iter().any(|x: &uki_format::ColorToggle| x.path == path) {
                    toggles[o].push(uki_format::ColorToggle { path, a: t.a, b: t.b, shown: t.shown, source: None, b_source: None });
                }
            }
        }
        let sliders = defaults["meters"].as_array().into_iter().flatten().map(|m| uki_format::AccessorySlider {
            name: m["name"].as_str().unwrap_or("").to_string(),
            default: m["default"].as_i64().unwrap_or(0) as i32,
            range: m["range"].as_i64().unwrap_or(100) as i32,
        }).collect();
        Ok(uki_format::Accessory { rules: Default::default(), copy_matrix: None, copy_place: None, holders: Vec::new(), piece_rotation: None, name: name.to_string(), copy_id, category: category.to_string(), label: label.to_string(), options, bindings, toggles, attach, default_attach: add0 as i32, default_depth: depth0 as i32, sliders, frame_rules: Vec::new(), default_colors: Vec::new(), hide_rules: Vec::new(), uncolored, line_pieces: Vec::new() })
    }
}

/// A recorded slider: parts/slider_<name>.jsonl contents plus its sliders.json entry.
pub struct SliderFile {
    pub name: String,
    pub category: String,
    pub range: i32,
    pub item: Option<String>,
    pub lines: String,
}

/// Keys of a slider that blending cannot do without (see `uki_format::apply_slider`): a key is
/// dropped while every recorded key between its kept neighbours is reproduced (transforms within
/// 0.002 / 0.05 px, everything else equal).
fn thin_keys(base: &RigNode, keys: &[(i32, Vec<Op>)], default: i32) -> Vec<(i32, Vec<Op>)> {
    // everything but the transforms a key sets (also inside the pieces it brings in)
    fn still(n: &RigNode) -> RigNode {
        RigNode { props: Props { transform: Affine::IDENTITY, ..n.props.clone() }, children: n.children.iter().map(still).collect(), ..n.clone() }
    }
    let shape = |ops: &[Op]| -> Vec<Op> {
        ops.iter()
            .filter_map(|op| match op {
                Op::Set { path, props, keep } => {
                    let k = keep | Keep::TRANSFORM;
                    (k != Keep::ALL).then(|| Op::Set { path: path.clone(), props: Props { transform: Affine::IDENTITY, ..props.clone() }, keep: k })
                }
                Op::Replace { path, node } => Some(Op::Replace { path: path.clone(), node: still(node) }),
                Op::Children { path, list } => Some(Op::Children {
                    path: path.clone(),
                    list: list.iter().map(|c| match c {
                        ChildRef::New(n) => ChildRef::New(still(n)),
                        k => k.clone(),
                    }).collect(),
                }),
                Op::Reorder { .. } => Some(op.clone()),
            })
            .collect()
    };
    let moves = |ops: &[Op]| -> HashMap<String, Affine> { ops.iter().flat_map(uki_format::op_transforms).collect() };
    let at = |m: &HashMap<String, Affine>, p: &str| m.get(p).copied().or_else(|| base.find(p).map(|n| n.props.transform));
    let close = |x: &Affine, y: &Affine| x.0.iter().zip(y.0).enumerate().all(|(i, (a, b))| (a - b).abs() <= if i < 4 { 0.002 } else { 0.05 });
    let shapes: Vec<Vec<Op>> = keys.iter().map(|k| shape(&k.1)).collect();
    let mv: Vec<HashMap<String, Affine>> = keys.iter().map(|k| moves(&k.1)).collect();
    let ok = |i: usize, j: usize| -> bool {
        (i + 1..j).all(|m| {
            if shapes[m] != shapes[i] {
                return false;
            }
            let t = (keys[m].0 - keys[i].0) as f32 / (keys[j].0 - keys[i].0) as f32;
            mv[i].keys().chain(mv[j].keys()).chain(mv[m].keys()).all(|p| {
                let (Some(start), Some(actual)) = (at(&mv[i], p), at(&mv[m], p)) else { return false };
                let end = mv[j].get(p).copied().unwrap_or(start);
                close(&uki_format::lerp_affine(&start, &end, t), &actual)
            })
        })
    };
    let mut kept = vec![0];
    let mut i = 0;
    while i + 1 < keys.len() {
        let mut j = i + 1;
        while j + 1 < keys.len() && keys[j].0 != default && ok(i, j + 1) {
            j += 1;
        }
        kept.push(j);
        i = j;
    }
    kept.into_iter().map(|i| keys[i].clone()).collect()
}

/// An option's edits were recorded against the default character: let each `Set` keep the
/// properties it did not change there, so it does not undo what another item sets on the same node
/// (e.g. bangs that only show a line whose position comes from the hair style). Nodes the option
/// itself creates or replaces are left alone.
fn keep_unchanged(base: &RigNode, mut ops: Vec<Op>) -> Vec<Op> {
    let mut new_paths: Vec<String> = Vec::new();
    let under = |path: &str, roots: &[String]| roots.iter().any(|r| path == r || path.starts_with(&format!("{r}/")));
    for op in &mut ops {
        match op {
            Op::Set { path, props, keep } => {
                if !under(path, &new_paths) {
                    if let Some(old) = base.find(path) {
                        *keep = Keep::unchanged(&old.props, props);
                    }
                }
            }
            Op::Replace { path, .. } => new_paths.push(path.clone()),
            Op::Children { path, list } => {
                for c in list {
                    if let ChildRef::New(n) = c {
                        new_paths.push(if path.is_empty() { n.id.clone() } else { format!("{path}/{}", n.id) });
                    }
                }
            }
            Op::Reorder { .. } => {}
        }
    }
    ops
}

#[derive(Deserialize)]
struct RColorEntry {
    tab: String,
    option: usize,
    /// the tab this option was probed on top of, and its option
    #[serde(default)]
    when: Option<String>,
    #[serde(default, rename = "whenOption")]
    when_option: usize,
    bindings: Vec<RBinding>,
    #[serde(default)]
    toggles: Vec<RToggle>,
}

#[derive(Deserialize)]
struct RToggle {
    path: String,
    a: u8,
    b: u8,
    shown: bool,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    b_source: Option<String>,
}

#[derive(Deserialize)]
struct RBinding {
    path: String,
    slot: u8,
    shade: i32,
    serr: f32,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    slot_expr: Option<String>,
}

/// Add color bindings (from the color probe) and shade tables to a converted pack.
/// Returns how many probed bindings were dropped because no shade table explained them.
pub fn add_colors(pack: &mut Pack, colors_json: &str, shades_json: &str, offsets_json: Option<&str>) -> Result<usize, String> {
    // per-option slot offsets of tabs whose colors a one-piece part takes (slotoffsets.json)
    // and, under "slots", how many color slots each option of those tabs defines
    let offsets: HashMap<String, serde_json::Value> = match offsets_json {
        Some(j) => serde_json::from_str(j).map_err(|e| e.to_string())?,
        None => HashMap::new(),
    };
    let list = |v: &serde_json::Value| -> Vec<u8> { v.as_array().map_or(Vec::new(), |a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u8).collect()) };
    for (name, v) in &offsets {
        if name == "slots" {
            for (name, v) in v.as_object().into_iter().flatten() {
                if let Some(t) = pack.tabs.iter_mut().find(|t| &t.name == name) {
                    t.slot_count = list(v);
                }
            }
        } else if let Some(t) = pack.tabs.iter_mut().find(|t| &t.name == name) {
            t.slot_offset = list(v);
        }
    }
    let shades: Vec<[Vec<u8>; 3]> = serde_json::from_str(shades_json).map_err(|e| e.to_string())?;
    pack.shades = shades.into_iter().map(uki_format::Shade).collect();
    let entries: Vec<RColorEntry> = serde_json::from_str(colors_json).map_err(|e| e.to_string())?;
    let mut dropped = 0;
    let mut filled = std::collections::HashSet::new();
    for e in entries {
        let Some(tab) = pack.tabs.iter_mut().find(|t| t.name == e.tab) else { continue };
        if tab.bindings.len() < tab.options.len() {
            tab.bindings.resize(tab.options.len(), Vec::new());
        }
        if tab.toggles.len() < tab.options.len() {
            tab.toggles.resize(tab.options.len(), Vec::new());
        }
        if let Some(t) = tab.toggles.get_mut(e.option) {
            *t = e.toggles.into_iter().map(|t| uki_format::ColorToggle { path: t.path, a: t.a, b: t.b, shown: t.shown, source: t.source, b_source: t.b_source }).collect();
        }
        let Some(list) = tab.bindings.get_mut(e.option) else { continue };
        // several entries can add to one option (its own colors, then other tabs' colors)
        if filled.insert((e.tab.clone(), e.option)) {
            list.clear();
        }
        for b in e.bindings {
            if b.shade < -1 || b.serr > 1.5 {
                dropped += 1;
                continue;
            }
            if b.source.is_none() {
                tab.color_slots = tab.color_slots.max(b.slot + 1);
            }
            if list.iter().any(|x| x.path == b.path) {
                continue; // a node follows one color; the tab's own binding wins
            }
            // a one-piece part painted by its top: the piece's own number is the slot relative to the top's
            // offset (color<j>_k / kage<j>_k), so the engine adds the offset of the style worn. The probe's
            // absolute slot only holds for the top that happened to be worn then.
            let mut slot = b.slot;
            let relative = b.path.rsplit('/').next().and_then(|n| n.strip_prefix("color").or_else(|| n.strip_prefix("kage"))).and_then(|n| n.split('_').next()).and_then(|n| n.parse::<u8>().ok());
            let shifted = b.path.contains("OnePiece/") && b.source.as_ref().is_some_and(|s| offsets.contains_key(s)) && relative.is_some();
            if shifted {
                slot = relative.unwrap();
            }
            if let Some(e) = &b.slot_expr {
                uki_format::expr::check_rule(e).map_err(|x| format!("{} slot_expr: {x}", b.path))?;
            }
            list.push(uki_format::ColorBinding { path: b.path, slot, slot_expr: b.slot_expr, shade: (b.shade >= 0).then_some(b.shade as u8), source: b.source, shifted });
        }
    }
    Ok(dropped)
}

/// Add per-variant color bindings (parts/colorsctx_<tab>__<when tab>.jsonl lines "b<TAB>a<TAB>[bindings]").
/// Returns how many bindings were dropped because no shade table explained them.
pub fn add_variant_colors(pack: &mut Pack, tab: &str, when_tab: &str, lines: &str) -> Result<usize, String> {
    let mut dropped = 0;
    let Some(t) = pack.tabs.iter_mut().find(|t| t.name == tab) else { return Ok(0) };
    for line in lines.lines() {
        let mut p = line.splitn(3, '\t');
        let (Some(b), Some(a), Some(json)) = (p.next(), p.next(), p.next()) else { continue };
        let (b, a): (u32, u32) = (b.parse().map_err(|_| "bad colorsctx line")?, a.parse().map_err(|_| "bad colorsctx line")?);
        let raw: Vec<RBinding> = serde_json::from_str(json).map_err(|e| format!("{tab} on {when_tab}: {e}"))?;
        let mut list: Vec<uki_format::ColorBinding> = Vec::new();
        for r in raw {
            if r.shade < -1 || r.serr > 1.5 {
                dropped += 1;
                continue;
            }
            if list.iter().any(|x| x.path == r.path) {
                continue;
            }
            list.push(uki_format::ColorBinding { path: r.path, slot: r.slot, slot_expr: None, shade: (r.shade >= 0).then_some(r.shade as u8), source: r.source, shifted: false });
        }
        let v = match t.variants.iter_mut().position(|v| v.when_tab == when_tab && v.when_option == b) {
            Some(i) => &mut t.variants[i],
            None => continue, // no edits of their own for this option of when_tab
        };
        v.bindings.push((a, list));
    }
    Ok(dropped)
}

impl<'a> Converter<'a> {
    /// Add a tab setting from parts/set_<tab>__<field>.jsonl: a line "default<TAB>N", then lines
    /// "option<TAB>value<TAB>edits" (edits from the option at the default value to that value).
    fn add_setting(&mut self, base: &RigNode, tabs: &mut [Tab], tab: &str, field: &str, lines: &str) -> Result<(), String> {
        let Some(ti) = tabs.iter().position(|t| t.name == tab) else { return Ok(()) };
        let n = tabs[ti].options.len();
        let mut setting = uki_format::Setting { field: field.to_string(), default: 0, values: Vec::new() };
        for line in lines.lines() {
            let p: Vec<&str> = line.splitn(3, '\t').collect();
            if p.len() == 2 && p[0] == "default" {
                setting.default = p[1].parse().map_err(|_| "bad setting default")?;
                continue;
            }
            if p.len() < 3 {
                continue;
            }
            let (o, v): (usize, i32) = (p[0].parse().map_err(|_| "bad setting line")?, p[1].parse().map_err(|_| "bad setting line")?);
            let raw: Vec<ROp> = serde_json::from_str(p[2]).map_err(|e| format!("{tab}.{field}: {e}"))?;
            let ops: Vec<Op> = raw.iter().filter_map(|r| self.op(r)).collect();
            // recorded on top of the option: keep what the setting did not change
            let mut ctx = base.clone();
            for op in tabs[ti].options.get(o).into_iter().flatten() {
                uki_format::apply_op(&mut ctx, op);
            }
            let ops = keep_unchanged(&ctx, ops);
            // a full child list that only moves existing children -> reorder just the ones that
            // moved (swap slots), so another tab's setting on the same parent is not undone
            let ops: Vec<Op> = ops
                .into_iter()
                .filter_map(|op| match &op {
                    Op::Children { path, list } => {
                        let Some(node) = ctx.find(path) else { return Some(op) };
                        let new: Option<Vec<&String>> = list.iter().map(|c| match c {
                            ChildRef::Keep(id) => Some(id),
                            ChildRef::New(_) => None,
                        }).collect();
                        let old: Vec<&String> = node.children.iter().map(|c| &c.id).collect();
                        match new {
                            Some(new) if new.len() == old.len() && new.iter().all(|id| old.contains(id)) => {
                                let ids: Vec<String> = new.iter().zip(&old).filter(|(a, b)| a != b).map(|(a, _)| (*a).clone()).collect();
                                (!ids.is_empty()).then(|| Op::Reorder { path: path.clone(), ids })
                            }
                            _ => Some(op),
                        }
                    }
                    _ => Some(op),
                })
                .collect();
            let sv = match setting.values.iter().position(|x| x.value == v) {
                Some(i) => &mut setting.values[i],
                None => {
                    setting.values.push(uki_format::SettingValue { value: v, options: vec![Vec::new(); n], bindings: Vec::new() });
                    setting.values.last_mut().unwrap()
                }
            };
            if let Some(slot) = sv.options.get_mut(o) {
                *slot = ops;
            }
        }
        tabs[ti].settings.push(setting);
        Ok(())
    }
}


/// Bounds (x0, y0, x1, y1 in px) of a character's drawing: shapes directly, sprites at their first frame.
fn char_bounds(m: &Movie, id: u16, depth: u8) -> Option<[f32; 4]> {
    match m.characters.get(&id)? {
        uki_swf::Character::Shape(s) => Some([s.bounds.x_min as f32 / 20.0, s.bounds.y_min as f32 / 20.0, s.bounds.x_max as f32 / 20.0, s.bounds.y_max as f32 / 20.0]),
        uki_swf::Character::Sprite(sp) if depth < 4 => {
            let mut r: Option<[f32; 4]> = None;
            for (_, p) in crate::flatten::display_list(m, sp, 1) {
                let Some(b) = char_bounds(m, p.character, depth + 1) else { continue };
                let mt = Affine([p.matrix.a, p.matrix.b, p.matrix.c, p.matrix.d, p.matrix.tx / 20.0, p.matrix.ty / 20.0]);
                for (x, y) in [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])] {
                    let (x, y) = mt.apply(x, y);
                    r = Some(match r {
                        None => [x, y, x, y],
                        Some(q) => [q[0].min(x), q[1].min(y), q[2].max(x), q[3].max(y)],
                    });
                }
            }
            r
        }
        _ => None,
    }
}

/// A setting can move an item to other nodes (the collar's depth puts it under another parent): the color
/// bindings recorded for the option sit on the old paths. For every setting value, find the pieces the value
/// brought (new paths) that match a binding's last path segments and bind them the same way.
pub fn repath_setting_bindings(pack: &mut Pack) {
    fn paths(n: &RigNode, p: &str, out: &mut Vec<String>) {
        out.push(p.to_string());
        for c in &n.children {
            paths(c, &if p.is_empty() { c.id.clone() } else { format!("{p}/{}", c.id) }, out);
        }
    }
    for ti in 0..pack.tabs.len() {
        if pack.tabs[ti].settings.is_empty() || pack.tabs[ti].bindings.is_empty() {
            continue;
        }
        for si in 0..pack.tabs[ti].settings.len() {
            for vi in 0..pack.tabs[ti].settings[si].values.len() {
                let n = pack.tabs[ti].settings[si].values[vi].options.len();
                let mut extra: Vec<Vec<uki_format::ColorBinding>> = vec![Vec::new(); n];
                for o in 0..n {
                    let ops = &pack.tabs[ti].settings[si].values[vi].options[o];
                    let Some(bs) = pack.tabs[ti].bindings.get(o).filter(|b| !b.is_empty()) else { continue };
                    if ops.is_empty() {
                        continue;
                    }
                    let mut before = pack.base.clone();
                    for op in pack.tabs[ti].options.get(o).into_iter().flatten() {
                        uki_format::apply_op(&mut before, op);
                    }
                    let mut after = before.clone();
                    for op in ops {
                        uki_format::apply_op(&mut after, op);
                    }
                    let (mut pb, mut pa) = (Vec::new(), Vec::new());
                    paths(&before, "", &mut pb);
                    paths(&after, "", &mut pa);
                    let old: std::collections::HashSet<&String> = pb.iter().collect();
                    let fresh: Vec<&String> = pa.iter().filter(|p| !old.contains(p)).collect();
                    if fresh.is_empty() {
                        continue;
                    }
                    for b in bs.iter().filter(|b| b.source.is_none()) {
                        let tail: Vec<&str> = b.path.rsplit('/').take(2).collect();
                        for f in &fresh {
                            let ft: Vec<&str> = f.rsplit('/').take(2).collect();
                            if ft == tail && !extra[o].iter().any(|x| &x.path == *f) {
                                let mut nb = b.clone();
                                nb.path = (*f).clone();
                                extra[o].push(nb);
                            }
                        }
                    }
                }
                pack.tabs[ti].settings[si].values[vi].bindings = extra;
            }
        }
    }
}
