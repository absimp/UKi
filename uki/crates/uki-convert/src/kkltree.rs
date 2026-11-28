//! KKL display-tree dump (the recorder copy's "dump_tree" request) -> recipe node format.
//! KKL reports what is drawn but not which SWF character each piece is: exported/timeline symbols
//! come with their class name, plain clips and shapes do not. Those are found in the parent's
//! timeline at its current frame: by instance name, then by symbol, by shape bounds, or in order.
//! Timeline depth and clip depth (not visible to ActionScript) come from the timeline too.
use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};
use uki_swf::{Character, Movie};

#[derive(Default, Debug)]
pub struct Stats {
    pub nodes: usize,
    pub shapes: usize,
    pub shapes_unresolved: usize,
    pub clips_unresolved: usize,
    /// hidden clips left playing (recorded without frame and children)
    pub idle: usize,
    /// visible clips playing or unstable (their frame is a moment of an animation)
    pub playing: usize,
    pub examples: Vec<String>,
}

pub struct Resolver<'a> {
    movies: &'a HashMap<String, Movie>,
    /// paths of clips that change on their own (KKL code animates them); recorded without frame and
    /// children while hidden
    pub unstable: HashSet<String>,
    /// class name ("a_fla.B" or "B") -> (movie, id)
    classes: HashMap<String, Vec<(&'a str, u16)>>,
}

/// one timeline slot of a sprite at a frame
struct Slot {
    depth: u16,
    ch: u16,
    name: Option<String>,
    clip_depth: u16,
}

fn timeline(sp: &uki_swf::Sprite, frame: usize) -> Vec<Slot> {
    let mut list: std::collections::BTreeMap<u16, Slot> = Default::default();
    for f in sp.frames.iter().take(frame.max(1)) {
        for d in &f.removes {
            list.remove(d);
        }
        for p in &f.places {
            match (p.is_move, p.character) {
                (_, Some(c)) if !p.is_move || list.get(&p.depth).is_none_or(|s| s.ch != c) => {
                    let keep = if p.is_move { list.get(&p.depth).map(|s| (s.name.clone(), s.clip_depth)) } else { None };
                    let (name, cd) = keep.unwrap_or((None, 0));
                    list.insert(p.depth, Slot { depth: p.depth, ch: c, name: p.name.clone().or(name), clip_depth: p.clip_depth.unwrap_or(cd) });
                }
                _ => {
                    if let Some(s) = list.get_mut(&p.depth) {
                        if p.name.is_some() {
                            s.name = p.name.clone();
                        }
                        if let Some(cd) = p.clip_depth {
                            s.clip_depth = cd;
                        }
                    }
                }
            }
        }
    }
    list.into_values().collect()
}

fn generic(class: &str) -> bool {
    class.starts_with("flash.")
}

impl<'a> Resolver<'a> {
    pub fn new(movies: &'a HashMap<String, Movie>) -> Self {
        let mut classes: HashMap<String, Vec<(&str, u16)>> = HashMap::new();
        for (name, m) in movies {
            for (c, &id) in &m.classes {
                classes.entry(c.clone()).or_default().push((name.as_str(), id));
            }
        }
        for v in classes.values_mut() {
            v.sort();
        }
        Resolver { movies, classes, unstable: HashSet::new() }
    }

    fn class(&self, as3: &str, prefer: Option<&str>) -> Option<(&'a str, u16)> {
        let v = self.classes.get(&as3.replace("::", "."))?;
        prefer.and_then(|p| v.iter().find(|(m, _)| *m == p)).or(v.first()).copied()
    }

    /// dump (the reply's "data") + the parent's matrix -> recipe base node
    pub fn snapshot(&self, dump: &Value, parent_t: Option<[f64; 6]>, stats: &mut Stats) -> Value {
        let mut paths: HashMap<i64, String> = HashMap::new();
        let mut links: HashMap<i64, (i64, String)> = HashMap::new();
        assign(dump, "chara".into(), &mut paths, &mut links);
        // KKL reports a mask pair from both ends (masker.mask == maskee and maskee.mask == masker);
        // the masker is the one named "...mask..."
        let mut mask_of: HashMap<i64, i64> = HashMap::new();
        for (&i, (m, name)) in &links {
            let back = links.get(m).is_some_and(|(b, _)| *b == i);
            let i_masks = back && name.to_lowercase().contains("mask") && !links[m].1.to_lowercase().contains("mask");
            if !i_masks {
                mask_of.insert(i, *m);
            }
        }
        let masks: HashSet<i64> = mask_of.values().copied().collect();
        let chara = self.node(dump, "chara", None, None, &paths, &mask_of, &masks, stats);
        let mut root = Map::new();
        root.insert("id".into(), json!(""));
        root.insert("k".into(), json!("clip"));
        root.insert("d".into(), json!(1));
        root.insert("f".into(), json!(1));
        root.insert("t".into(), parent_t.map(|t| json!(t)).unwrap_or(Value::Null));
        root.insert("ch".into(), json!([chara]));
        Value::Object(root)
    }

    #[allow(clippy::too_many_arguments)]
    fn node(&self, o: &Value, seg: &str, def: Option<(&'a str, u16)>, slot: Option<(u16, u16)>, paths: &HashMap<i64, String>, mask_of: &HashMap<i64, i64>, masks: &HashSet<i64>, stats: &mut Stats) -> Value {
        stats.nodes += 1;
        let class = o["c"].as_str().unwrap_or("");
        let is_shape = class == "flash.display::Shape" || class == "flash.display::MorphShape";
        let mut n = Map::new();
        n.insert("id".into(), json!(seg));
        let kind = if is_shape {
            "shape"
        } else if o.get("f").is_some() || class == "flash.display::Sprite" {
            "clip"
        } else {
            "other"
        };
        n.insert("k".into(), json!(kind));
        if is_shape {
            stats.shapes += 1;
        }
        match def {
            Some((m, c)) => {
                n.insert("m".into(), json!(m));
                n.insert("c".into(), json!(c));
            }
            None if is_shape => {
                stats.shapes_unresolved += 1;
                if stats.examples.len() < 20 {
                    stats.examples.push(format!("shape {} {:?}", paths.get(&o["i"].as_i64().unwrap_or(-1)).cloned().unwrap_or_default(), o["b"]));
                }
            }
            None if !generic(class) => stats.clips_unresolved += 1,
            None => {}
        }
        let (depth, cd) = slot.unwrap_or((0, 0));
        n.insert("d".into(), json!(depth));
        n.insert("f".into(), json!(o["f"].as_i64().unwrap_or(0)));
        let t = rounded(o.get("t"));
        n.insert("t".into(), t.filter(|t| *t != json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])).unwrap_or(Value::Null));
        n.insert("cx".into(), rounded(o.get("cx")).unwrap_or(Value::Null));
        n.insert("v".into(), json!(o.get("v").and_then(|v| v.as_bool()).unwrap_or(true)));
        let bl = o.get("bl").and_then(|b| b.as_str()).map(|b| {
            let mut s = b.to_string();
            s[..1].make_ascii_uppercase();
            s
        });
        n.insert("bl".into(), json!(bl));
        n.insert("cd".into(), json!(cd));
        let mask = mask_of.get(&o["i"].as_i64().unwrap_or(-1)).map(|m| paths.get(m).cloned().unwrap_or("<outside>".into()));
        n.insert("mask".into(), json!(mask));
        if masks.contains(&o["i"].as_i64().unwrap_or(-1)) {
            n.insert("isMask".into(), json!(true));
        }
        // a hidden clip left playing changes frame between dumps without changing the picture
        let moving = o.get("p").is_some() || paths.get(&o["i"].as_i64().unwrap_or(-1)).is_some_and(|p| self.unstable.contains(p));
        let idle = moving && o.get("v") == Some(&json!(false));
        stats.playing += (moving && !idle) as usize;
        if idle {
            n.insert("f".into(), json!(0));
            stats.idle += 1;
        }
        let kids = if idle { &[][..] } else { o.get("ch").and_then(|c| c.as_array()).map(|v| v.as_slice()).unwrap_or(&[]) };
        if !kids.is_empty() {
            let segs = segs(kids);
            let resolved = self.children(kids, def, o["f"].as_u64().unwrap_or(1) as usize);
            // hit-test clips (hitTest, SHitTest3...) are only for KKL's collision checks: they are
            // drawn under other art and KKL flips them on and off, which made recordings look dirty
            let ch: Vec<Value> = kids
                .iter()
                .zip(segs)
                .zip(resolved)
                .filter(|((_, s), _)| !s.trim_start_matches('S').to_ascii_lowercase().starts_with("hittest"))
                .map(|((k, s), (d, sl))| self.node(k, &s, d, sl, paths, mask_of, masks, stats))
                .collect();
            n.insert("ch".into(), json!(ch));
        }
        Value::Object(n)
    }

    /// which character (and timeline slot) each child is
    #[allow(clippy::type_complexity)]
    fn children(&self, kids: &[Value], parent: Option<(&'a str, u16)>, frame: usize) -> Vec<(Option<(&'a str, u16)>, Option<(u16, u16)>)> {
        let movie_name = parent.map(|p| p.0);
        let slots = match parent.and_then(|(m, id)| Some((self.movies.get(m)?, id))) {
            Some((m, id)) => match m.characters.get(&id) {
                Some(Character::Sprite(sp)) => timeline(sp, frame),
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let movie = movie_name.and_then(|m| self.movies.get(m));
        let mut used = vec![false; slots.len()];
        let mut last = 0usize; // slots are in depth order, so are the children (unless script reordered them)
        let mut out = Vec::new();
        for (i, k) in kids.iter().enumerate() {
            let class = k["c"].as_str().unwrap_or("");
            let name = k["n"].as_str().unwrap_or("");
            let own = (!generic(class)).then(|| self.class(class, movie_name)).flatten();
            let fits = |s: &Slot| -> bool {
                if !name.is_empty() && !name.starts_with("instance") {
                    return s.name.as_deref() == Some(name);
                }
                if let Some((m, c)) = own {
                    return Some(m) == movie_name && s.ch == c;
                }
                let ch = movie.and_then(|m| m.characters.get(&s.ch));
                match (class, ch) {
                    ("flash.display::Shape", Some(Character::Shape(sh))) => {
                        let b = &k["b"];
                        let f = |j: usize| b[j].as_f64().unwrap_or(f64::NAN);
                        let r = &sh.bounds;
                        let near = |a: f64, t: i32| (a - t as f64 / 20.0).abs() < 0.11;
                        near(f(0), r.x_min) && near(f(1), r.y_min) && near(f(0) + f(2), r.x_max) && near(f(1) + f(3), r.y_max)
                    }
                    ("flash.display::MorphShape", Some(Character::Shape(_))) => movie.is_some_and(|m| m.morph_made.contains(&s.ch)),
                    ("flash.display::MovieClip", Some(Character::Sprite(_))) => true,
                    _ => false,
                }
            };
            let pick = (last..slots.len()).chain(0..last).find(|&j| !used[j] && fits(&slots[j]));
            match pick {
                Some(j) => {
                    used[j] = true;
                    last = j + 1;
                    // KKL may swap a named slot's content for a class from another file (ribon22's
                    // "ear" -> ribon22_1 ears): the art is the class, the slot gives the depth
                    let ch = match own {
                        Some((m, c)) if Some(m) != movie_name => (m, c),
                        _ => (movie_name.unwrap(), slots[j].ch),
                    };
                    out.push((Some(ch), Some((slots[j].depth, slots[j].clip_depth))));
                }
                None => {
                    // added by code: known by its class, ordered after the timeline
                    let d = if slots.is_empty() { i as u16 + 1 } else { 16384 + i as u16 };
                    out.push((own, Some((d, 0))));
                }
            }
        }
        out
    }
}

/// numbers rounded to 4 decimals (like the C# recorder), so float noise is not a change
fn rounded(v: Option<&Value>) -> Option<Value> {
    let a = v?.as_array()?;
    Some(Value::Array(a.iter().map(|x| json!((x.as_f64().unwrap_or(0.0) * 1e4).round() / 1e4)).collect()))
}

/// path segments like the C# recorder: instance name, "#" for unnamed, numbered when repeated. A
/// piece KKL added by code has no name but the parent's property that holds it ("pn": handm1_0),
/// which stays the same when KKL swaps layers (a "#" number would then point at another piece).
fn segs(kids: &[Value]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    kids.iter()
        .map(|k| {
            let n = k["n"].as_str().unwrap_or("");
            let n = if n.is_empty() || n.starts_with("instance") { k["pn"].as_str().unwrap_or(n) } else { n };
            let name = if n.is_empty() || n.starts_with("instance") { "#".to_string() } else { n.to_string() };
            let c = seen.entry(name.clone()).or_insert(0);
            let s = if *c == 0 && name != "#" { name.clone() } else { format!("{name}{c}") };
            *c += 1;
            s
        })
        .collect()
}

fn assign(o: &Value, path: String, paths: &mut HashMap<i64, String>, links: &mut HashMap<i64, (i64, String)>) {
    if let Some(m) = o.get("m").and_then(|m| m.as_i64()) {
        links.insert(o["i"].as_i64().unwrap_or(-1), (m, o["n"].as_str().unwrap_or("").to_string()));
    }
    paths.insert(o["i"].as_i64().unwrap_or(-1), path.clone());
    if let Some(kids) = o.get("ch").and_then(|c| c.as_array()) {
        for (k, s) in kids.iter().zip(segs(kids)) {
            assign(k, format!("{path}/{s}"), paths, links);
        }
    }
}
