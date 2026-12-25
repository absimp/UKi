//! Kisekae character codes (KKL 108 format): import a single-character code into a Kisekae tab state, and
//! export a tab state back to a code. The state has the shape of KKL's own character data (`tab -> {"_menu":
//! 2, "_color0": ["FF0000"], "_meter": 500, "_visible": [true], ...}`); turning it into a UKi character is a
//! separate step.
//!
//! The tables (`Tables`) are data read from the user's Kisekae install (KKL's code table, part defaults, the
//! state of a freshly reset character), not baked into this crate. Scene and multi-character codes are
//! rejected: UKi is one character without scene items.

use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub type State = Map<String, Value>;

#[derive(Debug)]
pub enum CodeError {
    /// no `<version>**` head
    NoVersion,
    /// version older than 28 (pre-2012 format, not read)
    TooOld(i32),
    /// a code for several characters or a whole scene
    MultiCharacter,
    Empty,
}

impl std::fmt::Display for CodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            CodeError::NoVersion => write!(f, "not a Kisekae code (no version)"),
            CodeError::TooOld(v) => write!(f, "Kisekae code version {v} is too old"),
            CodeError::MultiCharacter => write!(f, "code holds several characters or a scene; UKi reads single-character codes"),
            CodeError::Empty => write!(f, "code holds no character"),
        }
    }
}

impl std::error::Error for CodeError {}

/// A multi-copy part with its own loader (KKL `Part.deserializeProperties`): ribbons, hairpieces.
#[derive(Clone, Debug)]
pub struct PartDef {
    /// state prefix, e.g. "Ribon"
    pub prefix: String,
    /// code letter, e.g. "m"
    pub code: String,
    /// fields in code order: (key suffix, parameter), e.g. ("Scale", "_meter") -> RibonScale<slot>._meter
    pub props: Vec<(String, String)>,
    /// key suffix -> default object
    pub defaults: Map<String, Value>,
}

/// What the code reader needs from the install.
#[derive(Clone, Debug)]
pub struct Tables {
    /// code prefix ("aa", "t05", "m00"...) -> fields in order (tab, parameter)
    pub ie: HashMap<String, Vec<(String, String)>>,
    /// export groups in order (prefixes); only the character groups (those before the scene groups)
    pub groups: Vec<Vec<String>>,
    /// KKL's default character (charaDefoData): missing values are filled from it
    pub defaults: State,
    /// the character right after KKL's full reset: what a code is loaded over
    pub base: State,
    /// the pack's own base character (the code it was recorded from): what an exported character's unset values are
    /// written from, so a code round-trips to the same character. None: `base`
    pub export_base: Option<State>,
    /// tab -> highest option (MenuClass.menuData)
    pub menu: HashMap<String, i64>,
    pub parts: Vec<PartDef>,
    /// option lists an imported option is snapped to (KKL Dress_data.menuCustom)
    pub custom: HashMap<String, Vec<i64>>,
    /// held item -> highest hand pose per item option (from the item art)
    pub item_hands: HashMap<String, Vec<Option<i64>>>,
    /// belt option -> number of belt extras
    pub belt_extra: Vec<i64>,
    /// shirt option -> top clip frame; [top frame][shirt _g1][shirt option] -> highest option number (-1 = none)
    pub ysyatu_top: Vec<i64>,
    pub ysyatu_numbers: Vec<Vec<Vec<i64>>>,
    /// tab -> per option {"_colorN": [palette group, ?, entry, ...]} (KKL Dress_data.DressData)
    pub dress: HashMap<String, Vec<Map<String, Value>>>,
    /// palette groups: [group][number] = [meta, hex entry 1, hex entry 2, ...] (KKL Color_data.ColorData)
    pub colors: Vec<Vec<Vec<Value>>>,
    pub version: i32,
    pub minor: i64,
    pub alpha: i64,
}

impl Tables {
    /// From the JSON written by `tools/kkl_codestate.py`'s table dump (recorder request `code_tables` +
    /// `dump_ie` + `base`).
    pub fn from_json(v: &Value) -> Tables {
        let ie = v["ie"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, rows)| {
                        let rows = rows
                            .as_array()
                            .map(|a| a.iter().map(|r| (s(&r[0]), s(&r[1]))).collect())
                            .unwrap_or_default();
                        (k.clone(), rows)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut groups: Vec<Vec<String>> = v["groups"]
            .as_array()
            .map(|a| a.iter().map(|g| g.as_array().map(|g| g.iter().map(s).collect()).unwrap_or_default()).collect())
            .unwrap_or_default();
        // the character groups end where the scene groups begin (a00: free items)
        if let Some(n) = groups.iter().position(|g| g.first().map(|p| p == "a00").unwrap_or(false)) {
            groups.truncate(n);
        }
        let menu = v["menu"]
            .as_object()
            .map(|m| m.iter().filter_map(|(k, n)| n.as_i64().map(|n| (k.clone(), n))).collect())
            .unwrap_or_default();
        let parts = v["parts"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(prefix, p)| PartDef {
                        prefix: prefix.clone(),
                        code: s(&p["code"]),
                        props: p["props"]
                            .as_array()
                            .map(|a| a.iter().map(|r| (s(&r[0]), s(&r[1]))).collect())
                            .unwrap_or_default(),
                        defaults: p["defaults"].as_object().cloned().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Tables {
            ie,
            groups,
            defaults: v["defaults"].as_object().cloned().unwrap_or_default(),
            base: v["base"].as_object().cloned().unwrap_or_default(),
            export_base: None,
            menu,
            parts,
            custom: v["custom"].as_object().map(|m| m.iter().map(|(k, a)| (k.clone(), ints(a))).collect()).unwrap_or_default(),
            item_hands: v["item_hands"]
                .as_object()
                .map(|m| m.iter().map(|(k, a)| (k.clone(), a.as_array().map(|a| a.iter().map(|x| x.as_i64()).collect()).unwrap_or_default())).collect())
                .unwrap_or_default(),
            belt_extra: ints(&v["belt_extra"]),
            ysyatu_top: ints(&v["ysyatu_mune_top"]),
            ysyatu_numbers: v["ysyatu_option_numbers"]
                .as_array()
                .map(|a| a.iter().map(|t| t.as_array().map(|t| t.iter().map(ints).collect()).unwrap_or_default()).collect())
                .unwrap_or_default(),
            dress: v["dress"]
                .as_object()
                .map(|m| m.iter().map(|(k, a)| (k.clone(), a.as_array().map(|a| a.iter().map(|o| o.as_object().cloned().unwrap_or_default()).collect()).unwrap_or_default())).collect())
                .unwrap_or_default(),
            colors: v["colors"]
                .as_array()
                .map(|g| g.iter().map(|g| g.as_array().map(|g| g.iter().map(|e| e.as_array().cloned().unwrap_or_default()).collect()).unwrap_or_default()).collect())
                .unwrap_or_default(),
            version: v["version"].as_i64().unwrap_or(108) as i32,
            minor: v["minor"].as_i64().unwrap_or(0),
            alpha: v["alpha"].as_i64().unwrap_or(0),
        }
    }

    fn part(&self, code_letter: &str) -> Option<&PartDef> {
        self.parts.iter().find(|p| p.code == code_letter)
    }
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_i64().unwrap_or(0)).collect()).unwrap_or_default()
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// AS3 `int(String)`: ToInt32(Number(text)); text that is not a number gives 0.
pub fn as3_int(text: &str) -> i64 {
    let t = text.trim_matches(|c: char| c.is_whitespace());
    let n: f64 = if t.is_empty() {
        0.0
    } else if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).map(|x| x as f64).unwrap_or(f64::NAN)
    } else {
        t.parse::<f64>().unwrap_or(f64::NAN)
    };
    if !n.is_finite() {
        return 0;
    }
    let m = n.trunc().rem_euclid(4294967296.0);
    let m = if m >= 2147483648.0 { m - 4294967296.0 } else { m };
    m as i64
}

/// AS3 truthiness of a stored value
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(x) => !x.is_empty(),
        _ => true,
    }
}

/// AS3 `String(value)` of a stored value (arrays join with commas)
fn as3_str(v: &Value) -> String {
    match v {
        Value::Null => "undefined".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else {
                let f = n.as_f64().unwrap_or(0.0);
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{}", f as i64)
                } else {
                    format!("{f}")
                }
            }
        }
        Value::String(x) => x.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { as3_str(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// element `i` of a KKL list, stored as a JSON array or as a sparse object {"0": ...}
fn list_get(v: &Value, i: usize) -> Value {
    match v {
        Value::Array(a) => a.get(i).cloned().unwrap_or(Value::Null),
        Value::Object(m) => m.get(&i.to_string()).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn list_set(v: &mut Value, i: usize, x: Value) {
    match v {
        Value::Array(a) => {
            while a.len() <= i {
                a.push(Value::Null);
            }
            a[i] = x;
        }
        Value::Object(m) => {
            m.insert(i.to_string(), x);
        }
        other => {
            let mut a = vec![Value::Null; i + 1];
            a[i] = x;
            *other = Value::Array(a);
        }
    }
}

fn list_len(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.len(),
        Value::Object(m) => m.keys().filter_map(|k| k.parse::<usize>().ok()).map(|k| k + 1).max().unwrap_or(0),
        _ => 0,
    }
}

fn tab<'a>(st: &'a mut State, name: &str) -> &'a mut Map<String, Value> {
    let e = st.entry(name.to_string()).or_insert_with(|| Value::Object(Map::new()));
    if !e.is_object() {
        *e = Value::Object(Map::new());
    }
    e.as_object_mut().unwrap()
}

fn get<'a>(st: &'a State, t: &str, p: &str) -> Option<&'a Value> {
    st.get(t).and_then(|o| o.get(p))
}

/// The tabs listed one by one in KKL's import (a missing value = shown, not hidden)
const BODY_VISIBLE: &[&str] = &[
    "EmotionMouth", "LeftShoulderVisible", "RightShoulderVisible", "LeftUpperArmVisible", "RightUpperArmVisible",
    "LeftArmVisible", "RightArmVisible", "LeftHandVisible", "RightHandVisible", "LeftThighVisible", "RightThighVisible",
    "LeftShiriVisible", "RightShiriVisible", "LeftLegVisible", "RightLegVisible", "LeftFootVisible", "RightFootVisible",
    "NeckVisible", "HeadVisible", "UpperBodyVisible", "LowerBodyVisible",
];

/// copy-slot code letters whose worn switches live in `<Name>Plus._visible`
fn plus_tab(letter: char) -> Option<&'static str> {
    Some(match letter {
        't' => "MarkPlus",
        's' => "BeltPlus",
        'n' => "HairpinPlus",
        'r' => "HairExPlus",
        'm' => "RibonPlus",
        'f' => "CharaLoadPlus",
        _ => return None,
    })
}

/// A parsed code before it is applied: version and the character's fields.
pub struct Parsed {
    pub version: i32,
    /// fields in code order: (prefix, raw text after the prefix)
    pub fields: Vec<(String, String)>,
    /// user image names after `/#]` (character images; kept for export)
    pub image_names: Vec<String>,
    /// the code was in the all-characters form with exactly one character
    pub all_form: bool,
}

/// Split a code into its fields (KKL `Tab_IEInOut.exec` + the field naming of `fcIn`).
pub fn parse(code: &str) -> Result<Parsed, CodeError> {
    let strip = |x: &str| x.chars().filter(|c| !matches!(c, '\n' | '\r' | ' ' | '\u{3000}')).collect::<String>();
    // "#/]" starts the scene part (ignored)
    let chara = code.split("#/]").next().unwrap_or("");
    let mut parts: Vec<&str> = chara.split("**").collect();
    if parts.len() < 2 {
        return Err(CodeError::NoVersion);
    }
    let version = as3_int(&strip(parts[0])) as i32;
    parts.remove(0);
    let body = strip(parts[0]);
    let mut chars: Vec<&str> = body.split('*').collect();
    let mut all_form = false;
    if chars.len() >= 2 {
        // all-characters (scene) form `<v>***<c0>*<c1>*...`: "0" marks an empty slot. Read when exactly one
        // character is filled in (tools such as KisekaeImporter write single characters this way).
        all_form = true;
        chars.remove(0);
        chars.retain(|c| !c.is_empty() && *c != "0");
        if chars.len() > 1 {
            return Err(CodeError::MultiCharacter);
        }
        if chars.is_empty() {
            return Err(CodeError::Empty);
        }
    }
    if version < 28 {
        return Err(CodeError::TooOld(version));
    }
    let one = chars[0];
    if one.is_empty() || one == "0" {
        return Err(CodeError::Empty);
    }
    let mut pieces = one.split("/#]");
    let main = pieces.next().unwrap_or("");
    let image_names = pieces.map(|x| x.to_string()).collect();
    let mut fields = Vec::new();
    for seg in main.split('_') {
        let c: Vec<char> = seg.chars().collect();
        let first = c.first().copied().unwrap_or(' ');
        let digit = c.get(1).map(|d| d.is_ascii_digit()).unwrap_or(false);
        // three-letter names (letter + 2-digit slot) from the version each family got 2-digit slots
        let three = digit
            && match first {
                'r' => version >= 42,
                'm' => version >= 43,
                'n' | 's' => version >= 44,
                't' => version >= 45,
                'f' => version >= 67,
                _ => false,
            };
        let old_one_digit = digit && matches!(first, 'r' | 'm' | 'n' | 's' | 't') && !three;
        let (name, rest): (String, String) = if three {
            (c.iter().take(3).collect(), c.iter().skip(3).collect())
        } else if old_one_digit {
            // r5... (one-digit slot) -> r05
            (format!("{first}0{}", c[1]), c.iter().skip(2).collect())
        } else {
            (c.iter().take(2).collect(), c.iter().skip(2).collect())
        };
        fields.push((name, rest));
    }
    Ok(Parsed { version, fields, image_names, all_form })
}

/// Load a single-character code over the freshly reset character (KKL `Tab_IEInOut` "IN", all import groups on).
pub fn import(code: &str, t: &Tables) -> Result<State, CodeError> {
    let p = parse(code)?;
    let mut st = t.base.clone();
    apply(&mut st, &p, t);
    settle(&mut st, &t.base, t);
    Ok(st)
}

/// KKL `fcIn`: apply parsed fields to a state.
pub fn apply(st: &mut State, p: &Parsed, t: &Tables) {
    let version = p.version;
    // items held before the load keep their hand shape unless the code sets the item
    let item_before = [
        get(st, "Item0", "_visible").map(|v| truthy(&list_get(v, 0))).unwrap_or(false),
        get(st, "Item1", "_visible").map(|v| truthy(&list_get(v, 0))).unwrap_or(false),
    ];
    let hand_before = [get(st, "LeftHand", "_menu").cloned(), get(st, "RightHand", "_menu").cloned()];
    let mut item_set = [false, false];

    if version == t.version {
        let sv = tab(st, "SourceVersion");
        sv.insert("_minor".into(), t.minor.into());
        sv.insert("_alpha".into(), t.alpha.into());
    } else {
        let sv = tab(st, "SourceVersion");
        sv.insert("_minor".into(), 0.into());
        sv.insert("_alpha".into(), 0.into());
    }

    // copy-slot worn switches: letter -> (any field of that family, slots with values)
    let mut slot_seen: HashMap<char, Vec<bool>> = HashMap::new();
    let mut first_part_load: HashMap<String, bool> = HashMap::new();

    for (name, text) in &p.fields {
        let vals: Vec<&str> = text.split('.').collect();
        let first = name.chars().next().unwrap_or(' ');
        let digit = name.chars().nth(1).map(|d| d.is_ascii_digit()).unwrap_or(false);
        if name == "cb" {
            continue; // small-character switch: a stage setting
        }
        // ribbons and hairpieces: their own loader
        if let Some(pd) = t.part(&first.to_string()).filter(|_| digit || name == &format!("x{first}")) {
            let pd = pd.clone();
            if !first_part_load.contains_key(&pd.prefix) {
                first_part_load.insert(pd.prefix.clone(), true);
                // every ribbon (hairpiece) is taken off first
                if let Some(v) = st.get_mut(&format!("{}Plus", pd.prefix)).and_then(|o| o.get_mut("_visible")) {
                    match v {
                        Value::Array(a) => a.iter_mut().for_each(|x| *x = Value::Bool(false)),
                        Value::Object(m) => m.values_mut().for_each(|x| *x = Value::Bool(false)),
                        _ => {}
                    }
                }
            }
            load_part(st, &pd, name, &vals);
            continue;
        }
        let Some(rows) = t.ie.get(name) else { continue };
        let Some(top) = rows.first().map(|r| r.0.clone()) else { continue };
        let mut prev_menu: HashMap<String, Value> = HashMap::new();
        for (j, (tname, param)) in rows.iter().enumerate() {
            if let Some(m) = get(st, tname, "_menu") {
                prev_menu.entry(tname.clone()).or_insert_with(|| m.clone());
            }
            // position fields (Xmove) are not read by a single-character load, except the shadow
            if top == "Xmove" && tname != "Shadow" && !p.all_form {
                continue;
            }
            if digit && matches!(first, 'n' | 's' | 't' | 'f') {
                let slot = as3_int(&name[1..]) as usize;
                let seen = slot_seen.entry(first).or_default();
                if seen.len() <= slot {
                    seen.resize(slot + 1, false);
                }
                if vals.len() != 1 {
                    seen[slot] = true;
                }
            }
            if top == "Item0" {
                item_set[0] = true;
            }
            if top == "Item1" {
                item_set[1] = true;
            }
            // an option above the menu's last is brought back to it (on the value before this field)
            if top != "Item0" && top != "Item1" {
                if let (Some(cur), Some(max)) = (get(st, &top, "_menu").and_then(|v| v.as_i64()), t.menu.get(&top)) {
                    if cur >= *max {
                        tab(st, &top).insert("_menu".into(), (*max).into());
                    }
                }
            }
            let v = vals.get(j).copied();
            if text.is_empty() && !matches!(name.as_str(), "ff" | "gd" | "ge" | "gh") {
                // an empty field takes the item off
                if let Some(vis) = st.get_mut(&top).and_then(|o| o.get_mut("_visible")) {
                    list_set(vis, 0, Value::Bool(false));
                }
            } else if param == "_visible" && BODY_VISIBLE.contains(&tname.as_str()) {
                let x = match v {
                    Some(x) if !x.is_empty() => Value::from(as3_int(&x[..x.char_indices().nth(1).map(|c| c.0).unwrap_or(x.len())])),
                    _ => Value::Bool(true),
                };
                let o = tab(st, tname);
                let vis = o.entry("_visible").or_insert_with(|| Value::Array(vec![]));
                list_set(vis, 0, x);
            } else if param == "_visible" {
                let o = tab(st, tname);
                let vis = o.entry("_visible").or_insert_with(|| Value::Array(vec![]));
                let n = list_len(vis);
                if let Some(x) = v {
                    let cs: Vec<char> = x.chars().collect();
                    for r in 0..n {
                        let d = cs.get(r).map(|c| as3_int(&c.to_string())).unwrap_or(0);
                        list_set(vis, r, d.into());
                    }
                }
                // (a missing value throws in KKL and stops the load there; left as it was)
            } else {
                if let Some(vis) = st.get_mut(&top).and_then(|o| o.get_mut("_visible")) {
                    if list_len(vis) == 1 {
                        list_set(vis, 0, Value::Bool(true));
                    }
                }
                if param == "_color0" || param == "_color1" || param == "_color2" {
                    if let Some(x) = v {
                        let val = if x.chars().count() == 6 { Value::String(x.to_string()) } else { as3_int(x).into() };
                        let o = tab(st, tname);
                        let c = o.entry(param.clone()).or_insert_with(|| Value::Array(vec![]));
                        list_set(c, 0, val);
                    }
                } else if v.is_none() && param == "_menu" {
                    if let Some(m) = prev_menu.get(tname) {
                        tab(st, tname).insert("_menu".into(), m.clone());
                    }
                } else if v.is_none() {
                    if let Some(d) = get(&t.defaults, tname, param) {
                        let d = d.clone();
                        tab(st, tname).insert(param.clone(), d);
                    }
                } else if param == "_swfColor" {
                    let x = v.unwrap();
                    let mut arr = vec![Value::from(0); 24];
                    let cs: Vec<char> = x.chars().collect();
                    for (r, ch) in cs.chunks(6).enumerate().take(cs.len() / 6) {
                        if r < arr.len() {
                            arr[r] = Value::String(ch.iter().collect());
                        } else {
                            arr.push(Value::String(ch.iter().collect()));
                        }
                    }
                    tab(st, tname).insert(param.clone(), Value::Array(arr));
                } else {
                    tab(st, tname).insert(param.clone(), as3_int(v.unwrap()).into());
                }
            }
        }
    }

    for i in 0..2 {
        if !item_set[i] && item_before[i] {
            if let Some(h) = hand_before[i].clone() {
                tab(st, if i == 0 { "LeftHand" } else { "RightHand" }).insert("_menu".into(), h);
            }
        }
    }
    for (letter, seen) in &slot_seen {
        let Some(plus) = plus_tab(*letter) else { continue };
        let vis = tab(st, plus).entry("_visible").or_insert_with(|| Value::Array(vec![]));
        let n = list_len(vis).max(seen.len());
        for i in 0..n {
            list_set(vis, i, Value::Bool(seen.get(i).copied().unwrap_or(false)));
        }
    }
    let tin_worn = get(st, "Tin", "_visible").map(|v| truthy(&list_get(v, 0))).unwrap_or(false);
    let tin_manual = get(st, "TinManualAuto", "_check").map(truthy).unwrap_or(false);
    if tin_worn && !tin_manual {
        tab(st, "TinMove").insert("_mode".into(), 0.into());
    }
    // KKL Tab_SaveUpdate: older codes are brought up to date, by the tabs the code had fields for
    let mut tabs: HashSet<String> = HashSet::new();
    for (name, _) in &p.fields {
        let first = name.chars().next().unwrap_or(' ');
        let digit = name.chars().nth(1).map(|d| d.is_ascii_digit()).unwrap_or(false);
        if let Some(pd) = t.part(&first.to_string()).filter(|_| digit || name == &format!("x{first}")) {
            tabs.insert(pd.prefix.clone());
        } else if let Some(top) = t.ie.get(name).and_then(|r| r.first()) {
            tabs.insert(top.0.clone());
        }
    }
    save_update(st, version, &tabs);
}

/// KKL `Tab_SaveUpdate`, the branches for codes of version 105 and the 107.x minor versions (older branches are not
/// ported yet). `tabs`: the top tabs the code had fields for (KKL SaveUpdateTabName).
fn save_update(st: &mut State, version: i32, tabs: &HashSet<String>) {
    let has = |n: &str| tabs.contains(n);
    let starts = |p: &str| tabs.iter().any(|t| t.starts_with(p));
    let (ribbon, mark, belt, hair_ex, chara_image) = (starts("Ribon"), starts("Mark"), starts("Belt"), starts("HairEx"), starts("CharaLoadScale"));
    let num = |st: &State, t: &str, p: &str| get(st, t, p).and_then(|v| v.as_f64());
    fn put(st: &mut State, t: &str, p: &str, x: f64) {
        let v = if x.fract() == 0.0 { Value::from(x as i64) } else { Value::from(x) };
        tab(st, t).insert(p.into(), v);
    }
    let scale = |st: &mut State, t: &str, k: f64, add: f64| {
        if let Some(x) = num(st, t, "_meter") {
            put(st, t, "_meter", x * k + add);
        }
    };
    let set = |st: &mut State, t: &str, x: f64| put(st, t, "_meter", x);
    let worn0 = |st: &State, t: &str| get(st, t, "_visible").map(|v| truthy(&list_get(v, 0))).unwrap_or(false);
    let minor = get(st, "SourceVersion", "_minor").and_then(|v| v.as_i64()).unwrap_or(0);
    let alpha = get(st, "SourceVersion", "_alpha").and_then(|v| v.as_i64()).unwrap_or(0);
    let before = |major: i32, mi: i64, al: i64| (version, minor, alpha) < (major, mi, al);
    let ribbons = worn_slots(st, "RibonPlus");
    let belts = worn_slots(st, "BeltPlus");
    let marks = worn_slots(st, "MarkPlus");
    let images = worn_slots(st, "CharaLoadPlus");
    let hairpieces = worn_slots(st, "HairExPlus");
    if version <= 105 {
        if chara_image {
            for i in &images {
                set(st, &format!("CharaLoadFineX{i}"), 50.0);
                set(st, &format!("CharaLoadFineY{i}"), 50.0);
            }
        }
        if ribbon {
            for i in &ribbons {
                set(st, &format!("RibonFineX{i}"), 50.0);
                set(st, &format!("RibonFineY{i}"), 50.0);
            }
        }
        if belt {
            for i in &belts {
                set(st, &format!("BeltFineX{i}"), 50.0);
                set(st, &format!("BeltFineY{i}"), 50.0);
            }
        }
        if mark {
            for i in &marks {
                tab(st, &format!("MarkVary{i}")).insert("_menu".into(), 0.into());
                tab(st, &format!("MarkAdd{i}")).insert("_add0".into(), 0.into());
            }
        }
        if has("Tin") {
            tab(st, "TinSizeAuto").insert("_check".into(), true.into());
            for t in ["TinScaleX", "TinScaleY", "TinOffsetX", "TinOffsetY"] {
                set(st, t, 50.0);
            }
        }
        if has("Eyebrow") {
            set(st, "EyebrowX", 50.0);
        }
        if has("EmotionEyebrowLeft") {
            set(st, "EyebrowMoveHorizontalLeft", 50.0);
            set(st, "EyebrowMoveHorizontalRight", 50.0);
        }
        if has("LeftArm") {
            tab(st, "LeftArmFreeRotation").insert("_check".into(), false.into());
            tab(st, "RightArmFreeRotation").insert("_check".into(), false.into());
        }
    }
    if before(107, 0, 2) && ribbon {
        for i in &ribbons {
            let k = format!("Ribon{i}");
            if num(st, &k, "_menu").is_some_and(|m| (143.0..=150.0).contains(&m)) {
                tab(st, &format!("RibonLine{i}")).insert("_menu".into(), 0.into());
            }
        }
    }
    if before(107, 0, 5) {
        for side in ["Left", "Right"] {
            let v = get(st, &format!("{side}ThighVisible"), "_visible").map(|v| list_get(v, 0));
            if let Some(v) = v {
                let o = tab(st, &format!("{side}ShiriVisible"));
                let vis = o.entry("_visible").or_insert_with(|| Value::Array(vec![]));
                list_set(vis, 0, v);
            }
        }
        if hair_ex {
            for i in &hairpieces {
                set(st, &format!("HairExFineX{i}"), 50.0);
                set(st, &format!("HairExFineY{i}"), 50.0);
            }
        }
        if mark {
            for i in &marks {
                set(st, &format!("MarkFineX{i}"), 50.0);
                set(st, &format!("MarkFineY{i}"), 50.0);
            }
        }
    }
    if before(107, 0, 6) {
        for (on, fam, slots) in [(ribbon, "Ribon", &ribbons), (belt, "Belt", &belts), (chara_image, "CharaLoad", &images)] {
            if on {
                for i in slots {
                    scale(st, &format!("{fam}FineX{i}"), 5.0, -200.0);
                    scale(st, &format!("{fam}FineY{i}"), 5.0, -200.0);
                }
            }
        }
    }
    if before(107, 1, 1) {
        let x10 = |st: &mut State, names: &[&str]| names.iter().for_each(|t| scale(st, t, 10.0, 0.0));
        if has("Rmove") {
            x10(st, &["Rmove", "Jump"]);
        }
        if has("CharaDropShadow") && worn0(st, "CharaDropShadow") {
            x10(st, &["CharaDropShadowRotation"]);
        }
        let sides = |parts: &[&str], kinds: &[&str]| -> Vec<String> {
            let mut v = Vec::new();
            for side in ["Left", "Right"] {
                for p in parts {
                    for k in kinds {
                        v.push(format!("{side}{p}{k}"));
                    }
                }
            }
            v
        };
        if has("LeftThighRotation") {
            let mut v = sides(&["Thigh", "Leg", "Foot"], &["Rotation", "ScaleX", "ScaleY", "OffsetX", "OffsetY"]);
            v.sort();
            v.iter().for_each(|t| scale(st, t, 10.0, 0.0));
        }
        if has("BodyHeight") {
            x10(st, &["BodyHeight", "AshiHeight", "AshiWidth", "BodyWidth", "ShoulderWidth", "HipWidth", "douHeight"]);
        }
        if has("Body") {
            x10(st, &["HeadScale", "NeckHeight", "ContourWidth", "ContourHeight"]);
        }
        if has("LeftUpperArmScaleX") {
            sides(&["UpperArm", "Arm", "Hand"], &["ScaleX", "ScaleY", "OffsetX", "OffsetY"]).iter().for_each(|t| scale(st, t, 10.0, 0.0));
        }
        if has("Eye") {
            x10(st, &["EyeX", "EyeY", "EyeScaleX", "EyeScaleY", "EyeballScale", "EyeballScaleY", "EyeballX", "EyeballY", "EyeballLightRotation"]);
        }
        if has("EmotionEyeLeft") {
            x10(st, &["EyeballWidth", "EyeballWidthRight", "EyeballXMove", "EyeballXMoveRight", "EyeballYMove", "EyeballYMoveRight",
                "EyebrowMoveLeft", "EyebrowMoveHorizontalLeft", "EyebrowMoveRight", "EyebrowMoveHorizontalRight", "MouthWidth", "MouthHeight",
                "MouthXMove", "MouthYMove"]);
        }
        if has("Hair") {
            if worn0(st, "Bangs") {
                x10(st, &["Bangs_Height"]);
            }
            if worn0(st, "HairBack") {
                x10(st, &["HairBack_Height", "HairBack_Width", "HairBack_Y"]);
            }
            for side in ["SideBurnLeft", "SideBurnRight"] {
                if worn0(st, side) {
                    x10(st, &[&format!("{side}_Height"), &format!("{side}_x")]);
                }
            }
        }
        for (on, fam, slots, kinds) in [
            (hair_ex, "HairEx", &hairpieces, &["Rotation", "RotationPlus", "ScaleX", "ScaleY"][..]),
            (ribbon, "Ribon", &ribbons, &["Rotation", "Scale", "ScaleY"][..]),
            (belt, "Belt", &belts, &["Rotation", "Scale", "ScaleY"][..]),
            (mark, "Mark", &marks, &["Rotation", "ScaleX", "ScaleY"][..]),
            (chara_image, "CharaLoad", &images, &["Scale", "ScaleY", "Rotation"][..]),
        ] {
            if on {
                for i in slots {
                    for k in kinds {
                        scale(st, &format!("{fam}{k}{i}"), 10.0, 0.0);
                    }
                }
            }
        }
    }
}

fn int_at(st: &State, t: &str, p: &str) -> i64 {
    get(st, t, p).map(|v| match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0) as i64,
        Value::Bool(b) => *b as i64,
        other => as3_int(&as3_str(other)),
    }).unwrap_or(0)
}

fn worn(st: &State, t: &str) -> bool {
    get(st, t, "_visible").map(|v| truthy(&list_get(v, 0))).unwrap_or(false)
}

/// The tab's code-visible values differ from `old` (KKL `SetCharaData` only re-sets changed tabs)
fn changed(st: &State, old: &State, tabs: &[&str]) -> bool {
    tabs.iter().any(|t| st.get(*t) != old.get(*t))
}

/// What KKL's dress setters change after a load (`SetCharaData` "move" -> `SetClass` -> `Huku_*`): options
/// snapped to their lists, hand poses and option numbers clamped to what the art has, linked layer depths.
/// `old` is the character the code was loaded over.
pub fn settle(st: &mut State, old: &State, t: &Tables) {
    // snap to the option list; a value not in it takes the list entry the old value had
    let snap = |st: &mut State, name: &str| {
        let Some(list) = t.custom.get(name) else { return };
        let cur = int_at(st, name, "_menu");
        if list.contains(&cur) || list.is_empty() {
            return;
        }
        let idx = list.iter().position(|x| *x == int_at(old, name, "_menu")).unwrap_or(0);
        tab(st, name).insert("_menu".into(), list[idx].into());
    };
    // Huku_Item: a held item's hand pose above what the item art has goes to 0
    for (item, hand) in [("Item0", "LeftHand"), ("Item1", "RightHand")] {
        snap(st, item);
        if worn(st, item) {
            let m = int_at(st, item, "_menu");
            if let Some(Some(max)) = t.item_hands.get(item).and_then(|h| h.get(m.max(0) as usize)) {
                if int_at(st, hand, "_menu") > *max {
                    tab(st, hand).insert("_menu".into(), 0.into());
                }
            }
        }
    }
    for cloth in ["Seihuku", "Ysyatu", "Tsyatu", "Vest"] {
        snap(st, &format!("{cloth}BreastOption"));
    }
    // Huku_Ysyatu: the option number goes down to what the shirt's option clip has (0 if it has none)
    if worn(st, "Ysyatu") {
        let top = t.ysyatu_top.get(int_at(st, "Ysyatu", "_menu").max(0) as usize).copied().unwrap_or(0) as usize;
        let g1 = int_at(st, "Ysyatu", "_g1").max(0) as usize;
        let opt = int_at(st, "YsyatuOption", "_menu").max(0) as usize;
        // gotoAndStop past the last frame stops on the last one
        let pick = |n: usize, len: usize| n.min(len.saturating_sub(1));
        let max = t.ysyatu_numbers.get(top).filter(|f| !f.is_empty()).and_then(|f| f.get(pick(g1, f.len()))).filter(|o| !o.is_empty()).map(|o| o[pick(opt, o.len())]);
        let n = int_at(st, "YsyatuOption", "_number");
        match max {
            Some(m) if m >= 0 => {
                if n > m {
                    tab(st, "YsyatuOption").insert("_number".into(), m.into());
                }
            }
            _ => {
                tab(st, "YsyatuOption").insert("_number".into(), 0.into());
            }
        }
    }
    // a worn skirt (trousers) sets the other's layer depth, skirt first (SetCharaData order); only for a tab the
    // load changed. With both worn both end at the skirt's depth (measured on clean pastes: 103/103)
    if changed(st, old, &["Skirt"]) && worn(st, "Skirt") {
        let d = get(st, "Skirt", "_depth").cloned().unwrap_or(Value::Null);
        tab(st, "Zubon").insert("_depth".into(), d);
    }
    if changed(st, old, &["Zubon"]) && worn(st, "Zubon") {
        let d = get(st, "Zubon", "_depth").cloned().unwrap_or(Value::Null);
        tab(st, "Skirt").insert("_depth".into(), d);
    }
    // Huku_BeltSet: the belt extra of the slot open in the menu (slot 0 after a reset) stays below the belt's count
    let bslot = 0;
    if get(st, "BeltPlus", "_visible").map(|v| truthy(&list_get(v, bslot))).unwrap_or(false) {
        let b = int_at(st, &format!("Belt{bslot}"), "_menu");
        if let Some(n) = t.belt_extra.get(b.max(0) as usize) {
            let k = format!("BeltExtra{bslot}");
            if int_at(st, &k, "_menu") > n - 1 {
                tab(st, &k).insert("_menu".into(), (n - 1).into());
            }
        }
    }
}

/// KKL `Ribbon/Hairpiece.loadData` + `Part.deserializeProperties`
fn load_part(st: &mut State, pd: &PartDef, name: &str, vals: &[&str]) {
    let (slot, offset) = if name.starts_with('x') {
        (vals.first().map(|x| as3_int(x)).unwrap_or(0), 1)
    } else {
        (as3_int(&name[1..]), 0)
    };
    if !(0..=999).contains(&slot) {
        return;
    }
    let key = |suffix: &str| format!("{}{}{}", pd.prefix, suffix, slot);
    // a slot's data is made from the part's defaults when first used
    for (suffix, d) in &pd.defaults {
        st.entry(key(suffix)).or_insert_with(|| d.clone());
    }
    let mut prev_menu: HashMap<String, Value> = HashMap::new();
    for (i, (suffix, param)) in pd.props.iter().enumerate() {
        let k = key(suffix);
        if let Some(m) = get(st, &k, "_menu") {
            prev_menu.entry(k.clone()).or_insert_with(|| m.clone());
        }
        let input = vals.get(i + offset).copied().unwrap_or("");
        if !input.is_empty() {
            if param.starts_with("_color") {
                let val = if input.chars().count() == 6 { Value::String(input.to_string()) } else { as3_int(input).into() };
                let o = tab(st, &k);
                let c = o.entry(param.clone()).or_insert_with(|| Value::Array(vec![]));
                list_set(c, 0, val);
            } else {
                tab(st, &k).insert(param.clone(), as3_int(input).into());
            }
        } else if param.starts_with("_color") {
            continue;
        } else if param == "_menu" {
            if let Some(m) = prev_menu.get(&k).cloned() {
                tab(st, &k).insert("_menu".into(), m);
            }
        } else if let Some(d) = pd.defaults.get(suffix.as_str()).and_then(|o| o.get(param.as_str())) {
            let d = d.clone();
            tab(st, &k).insert(param.clone(), d);
        }
    }
    let worn = vals.len() > offset && !vals[offset].is_empty();
    let vis = tab(st, &format!("{}Plus", pd.prefix)).entry("_visible").or_insert_with(|| Value::Object(Map::new()));
    list_set(vis, slot as usize, Value::Bool(worn));
}

/// Export a state as a single-character code (KKL `Tab_IEInOut` "OUT", every group).
pub fn export(st: &State, t: &Tables) -> String {
    let mut out = String::new();
    let shown = |tab: &str| -> bool {
        match get(st, tab, "_visible") {
            None => true,
            Some(v) => truthy(&list_get(v, 0)),
        }
    };
    let mut image_names = Vec::new();
    for group in &t.groups {
        if out.ends_with('.') {
            out.pop();
            out.push('_');
        }
        let fam = group.first().and_then(|g| {
            let c = g.chars().next()?;
            if g[1..] == *"00" { t.part(&c.to_string()) } else { None }
        });
        if let (Some(pd), true) = (fam, group.len() == 1) {
            let slots = worn_slots(st, &format!("{}Plus", pd.prefix));
            if slots.is_empty() {
                out.push_str(&format!("{}00_", pd.code));
            }
            for slot in slots {
                if slot >= 99 {
                    out.push_str(&format!("x{}{}.", pd.code, slot));
                } else {
                    out.push_str(&format!("{}{:02}", pd.code, slot));
                }
                let vals: Vec<String> = pd
                    .props
                    .iter()
                    .map(|(suffix, param)| {
                        let k = format!("{}{}{}", pd.prefix, suffix, slot);
                        let v = get(st, &k, param).cloned().or_else(|| pd.defaults.get(suffix.as_str()).and_then(|o| o.get(param.as_str())).cloned()).unwrap_or(Value::Null);
                        if param.starts_with("_color") { as3_str(&list_get(&v, 0)) } else { as3_str(&v) }
                    })
                    .collect();
                out.push_str(&vals.join("."));
                out.push('_');
            }
            continue;
        }
        for name in group {
            let Some(rows) = t.ie.get(name) else { continue };
            let first = name.chars().next().unwrap_or(' ');
            let digit = name.chars().nth(1).map(|d| d.is_ascii_digit()).unwrap_or(false);
            out.push_str(name);
            let top = rows[0].0.clone();
            let m = rows.len() - 1;
            for (j, (tname, param)) in rows.iter().enumerate() {
                let sep = if j == m { "_" } else { "." };
                if digit && plus_tab(first).is_some() {
                    let plus = plus_tab(first).unwrap();
                    let slot = as3_int(&name[1..3.min(name.len())]) as usize;
                    let worn = get(st, plus, "_visible").map(|v| truthy(&list_get(v, slot))).unwrap_or(false);
                    if worn {
                        if param == "_swfColor" && j != m {
                            let arr = get(st, tname, "_swfColor").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                            let mut sc: String = arr.iter().filter(|x| !x.is_null() && as3_str(x) != "0").map(as3_str).collect();
                            if sc.is_empty() {
                                sc = "0".into();
                            }
                            out.push_str(&sc);
                        } else {
                            out.push_str(&as3_str(get(st, tname, param).unwrap_or(&Value::Null)));
                        }
                        out.push_str(sep);
                        if first == 'f' && j == m {
                            image_names.push(slot);
                        }
                    } else if j == m {
                        // an unworn slot: its name is taken back off; if no slot of the family is worn, "<letter>00_"
                        out.truncate(out.len() - 3);
                        let last = if first == 'm' { 999 } else { (t.groups.iter().find(|g| g.contains(name)).map(|g| g.len()).unwrap_or(1) - 1) as usize };
                        if slot == last && worn_slots(st, plus).is_empty() {
                            out.push_str(&format!("{first}00_"));
                        }
                    }
                    continue;
                }
                let val = || get(st, tname, param).cloned().unwrap_or(Value::Null);
                let text = if param == "_visible" {
                    let v = val();
                    Some((0..list_len(&v)).map(|i| if truthy(&list_get(&v, i)) { "1" } else { "0" }).collect::<String>())
                } else if top == "EmotionOption" && j == m {
                    Some(as3_int(&as3_str(get(st, tname, "_reversal").unwrap_or(&Value::Null))).to_string())
                } else if shown(&top) {
                    Some(match param.as_str() {
                        "_check" => (truthy(&val()) as i32).to_string(),
                        "_reversal" => as3_int(&as3_str(&val())).to_string(),
                        "_meter" => {
                            let v = val();
                            v.as_f64().map(|f| (f.floor() as i64).to_string()).unwrap_or_else(|| as3_str(&v))
                        }
                        _ => as3_str(&val()),
                    })
                } else if j == m {
                    Some(String::new())
                } else {
                    None
                };
                if let Some(x) = text {
                    out.push_str(&x);
                    out.push_str(sep);
                }
            }
        }
    }
    out.pop();
    if t.version >= 107 {
        out.push_str(&format!("_fv{}.{}", t.minor, t.alpha));
    }
    for slot in image_names {
        let name = get(st, &format!("CharaLoadAdd{slot}"), "_name").map(as3_str).unwrap_or_default();
        out.push_str("/#]");
        out.push_str(&name);
    }
    format!("{}**{}", t.version, out)
}

fn worn_slots(st: &State, plus: &str) -> Vec<usize> {
    let Some(v) = get(st, plus, "_visible") else { return vec![] };
    let mut out: Vec<usize> = match v {
        Value::Array(a) => a.iter().enumerate().filter(|(_, x)| truthy(x)).map(|(i, _)| i).collect(),
        Value::Object(m) => m.iter().filter(|(_, x)| truthy(x)).filter_map(|(k, _)| k.parse().ok()).collect(),
        _ => vec![],
    };
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as3_ints() {
        assert_eq!(as3_int(""), 0);
        assert_eq!(as3_int("12"), 12);
        assert_eq!(as3_int("-3"), -3);
        assert_eq!(as3_int("1.9"), 1);
        assert_eq!(as3_int("abc"), 0);
        assert_eq!(as3_int("0x10"), 16);
    }

    #[test]
    fn rejects_multi() {
        assert!(matches!(parse("108***aa1*aa2*aa3"), Err(CodeError::MultiCharacter)));
        assert!(parse("108***aa1").unwrap().all_form);
        // one character in a nine-slot scene code (KisekaeImporter's form)
        let p = parse("83***bc410.500.0.0.1_aa5*0*0*0*0*0*0*0*0#/]ua1.0.0.0").unwrap();
        assert!(p.all_form);
        assert_eq!(p.fields[1], ("aa".to_string(), "5".to_string()));
        assert!(matches!(parse("108***0*0*0"), Err(CodeError::Empty)));
    }
}

/// The main colour of a colour field as hex: a hex value as is, a palette number looked up the way KKL does
/// (`Chara_ColorClass.codeCheck`: ColorData[group][number][entry], group and entry from the option's dress data).
pub fn color_hex(st: &State, t: &Tables, tab_name: &str, family: Option<&str>, slot: usize) -> Option<String> {
    let v = list_get(get(st, tab_name, &format!("_color{slot}"))?, 0);
    let text = as3_str(&v);
    if text.len() >= 4 {
        return (text.len() == 6 && text.chars().all(|c| c.is_ascii_hexdigit())).then(|| text.to_uppercase());
    }
    let n = as3_int(&text);
    let rows = t.dress.get(tab_name).filter(|r| !r.is_empty()).or_else(|| family.and_then(|f| t.dress.get(f)))?;
    let menu = if rows.len() == 1 { 0 } else { int_at(st, tab_name, "_menu").max(0) as usize };
    let spec = rows.get(menu)?.get(&format!("_color{slot}"))?.as_array()?;
    let group = spec.first()?.as_i64()? as usize;
    let entry = spec.get(2)?.as_i64()? as usize;
    let hex = t.colors.get(group)?.get(n.max(0) as usize)?.get(entry)?.as_str()?;
    Some(hex.to_uppercase())
}

/// Accessory families with numbered copies (worn = `<Family>Plus._visible[slot]`)
const COPY_FAMILIES: &[&str] = &["Ribon", "HairEx", "Belt", "Mark"];
/// checkbox tabs given as a bit mask of their `_visible` list
const CHECK_TABS: &[&str] = &["FaceOption", "EmotionOption", "EyeOption"];

/// A Kisekae state as UKi character arguments (`Tab=option[:worn|:hidden]`, `Tab.depth=N`, `Slider=v`,
/// `Tab:slot=RRGGBB`, `copy=Family/option/attach/depth/sides/sliders/colors/turn/settings`): the form
/// `uki_engine::Character::from_args` reads. `sliders`: the pack's slider tabs.
pub fn to_args(st: &State, t: &Tables, sliders: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    // option tabs: those the code table gives an option (_menu)
    let mut fields: Vec<String> = Vec::new();
    for rows in t.ie.values() {
        for (tb, p) in rows {
            if p == "_menu" && !fields.contains(tb) {
                fields.push(tb.clone());
            }
        }
    }
    fields.sort();
    let num = |v: &Value| -> Option<i64> {
        match v {
            Value::Number(n) => n.as_f64().map(|f| f as i64),
            _ => None,
        }
    };
    for tb in &fields {
        let Some(m) = get(st, tb, "_menu").and_then(num) else { continue };
        let vis = get(st, tb, "_visible");
        let suffix = match vis {
            Some(v) if list_len(v) == 1 => if truthy(&list_get(v, 0)) { ":worn" } else { ":hidden" },
            _ => "",
        };
        out.push(format!("{tb}={m}{suffix}"));
    }
    let mut set_tabs = fields.clone();
    set_tabs.extend(sliders.iter().filter(|s| s.ends_with("Arm2") || *s == "EyeballXMove").cloned());
    for tb in &set_tabs {
        for kind in ["_depth", "_reversal", "_turn", "_turn2", "_number"] {
            if let Some(v) = get(st, tb, kind).filter(|v| v.is_number()).and_then(num) {
                out.push(format!("{tb}.{}={v}", &kind[1..]));
            }
        }
    }
    for s in sliders {
        if let Some(v) = get(st, s, "_meter").and_then(|v| v.as_f64()) {
            out.push(format!("{s}={}", v.round() as i64));
        }
    }
    // switches and counters the code carries outside the option tabs (style `_g0`/`_g1`, `_check` boxes, the
    // vibrator step `_count`): kept as settings so a written code gives them back
    let mut extra: Vec<(String, String)> = Vec::new();
    for rows in t.ie.values() {
        for (tb, p) in rows {
            if ["_g0", "_g1", "_g2", "_check", "_count", "_sen", "_senColor", "_hair0", "_hair1", "_hair2", "_hair3", "_hair4", "_posi0", "_posi1", "_mimihat", "_separate", "_reversal2"].contains(&p.as_str()) && (p != "_reversal2" || tb.ends_with("BreastOption")) && !extra.iter().any(|(a, b)| a == tb && b == p) {
                extra.push((tb.clone(), p.clone()));
            }
        }
    }
    extra.sort();
    for (tb, p) in &extra {
        if let Some(v) = get(st, tb, p).filter(|v| v.is_number() || v.is_boolean()).map(|v| int_of(v)) {
            out.push(format!("{tb}.{}={v}", &p[1..]));
        }
    }
    // body parts a code hides (shown is the default and not kept)
    for tb in BODY_VISIBLE.iter().filter(|t| t.ends_with("Visible")) {
        if get(st, tb, "_visible").is_some_and(|v| list_len(v) > 0 && !truthy(&list_get(v, 0))) {
            out.push(format!("{tb}.visible=0"));
        }
    }
    if let Some(r) = get(st, "EmotionOption", "_reversal").filter(|v| v.is_number()).and_then(num) {
        out.push(format!("EmotionOption.reversal={r}"));
    }
    for tb in CHECK_TABS {
        if let Some(v) = get(st, tb, "_visible") {
            let mask: i64 = (0..list_len(v)).filter(|&i| truthy(&list_get(v, i))).map(|i| 1i64 << i).sum();
            out.push(format!("{tb}={mask}"));
        }
    }
    for tb in &fields {
        for slot in 0..3 {
            if let Some(raw) = get(st, tb, &format!("_color{slot}")) {
                if let Some(h) = color_hex(st, t, tb, None, slot) {
                    out.push(format!("{tb}:{slot}={h}"));
                }
                // a palette number is kept as a setting: a written code gives it back while the colour is
                // unchanged (KKL's own lookup can differ from the hex UKi shows)
                if let Some(n) = palette_number(raw) {
                    out.push(format!("{tb}.color{slot}={n}"));
                }
            }
        }
    }
    // colour-only tabs (no _menu): the skin
    for tb in ["Body"] {
        if get(st, tb, "_color0").is_some() {
            if let Some(h) = color_hex(st, t, tb, None, 0) {
                out.push(format!("{tb}:0={h}"));
            }
        }
    }
    for fam in COPY_FAMILIES {
        for n in worn_slots(st, &format!("{fam}Plus")) {
            let key = format!("{fam}{n}");
            let Some(menu) = get(st, &key, "_menu").and_then(num) else { continue };
            let add = get(st, &format!("{fam}Add{n}"), "_add0").map(as3_str).unwrap_or_default();
            let mut meters: Vec<String> = Vec::new();
            for (k, v) in st.iter() {
                let Some(rest) = k.strip_prefix(fam) else { continue };
                let Some(name) = rest.strip_suffix(&n.to_string()) else { continue };
                if name.is_empty() || !name.chars().next().unwrap().is_ascii_uppercase() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
                    continue;
                }
                if ["Add", "Line", "Extra", "Vary", "Plus"].contains(&name) {
                    continue;
                }
                if let Some(m) = v.get("_meter").and_then(|m| m.as_f64()) {
                    meters.push(format!("{fam}{name}:{}", m.round() as i64));
                }
            }
            meters.sort();
            let mut cols: Vec<String> = (0..3).map(|i| color_hex(st, t, &key, Some(fam), i).unwrap_or_default()).collect();
            // the line colour (KKL BeltLine<n>._color0; the pack says which pieces it paints)
            if let Some(h) = color_hex(st, t, &format!("{fam}Line{n}"), None, 0) {
                cols.push(h);
            }
            let mut sets = Vec::new();
            for i in 0..3 {
                if let Some(n) = get(st, &key, &format!("_color{i}")).and_then(palette_number) {
                    sets.push(format!("color{i}:{n}"));
                }
            }
            for (name, k) in [("line", "Line"), ("extra", "Extra"), ("vary", "Vary")] {
                if let Some(v) = get(st, &format!("{fam}{k}{n}"), "_menu").filter(|v| v.is_number()).and_then(num) {
                    sets.push(format!("{name}:{v}"));
                }
            }
            if let Some(m) = get(st, &key, "_mask") {
                sets.push(format!("mask:{}", truthy(m) as i32));
            }
            // ribbons: 0 = no shadow and light pieces (Huku_RibonSet)
            if *fam == "Ribon" {
                if let Some(s) = get(st, &key, "_shadow") {
                    sets.push(format!("shadow:{}", truthy(s) as i32));
                }
            }
            if let Some(r) = get(st, &key, "_reversal").filter(|v| v.is_number()).and_then(num) {
                sets.push(format!("reversal:{r}"));
            }
            // the Kisekae slot: written back to the same slot on export (slot order is draw order in KKL)
            sets.push(format!("slot:{n}"));
            let depth = get(st, &key, "_depth").map(as3_str).unwrap_or_default();
            let sides = get(st, &key, "_reversal2").map(as3_str).unwrap_or_else(|| "0".into());
            let turn = if get(st, &key, "_turn").map(truthy).unwrap_or(false) { "turn" } else { "" };
            out.push(format!("copy={fam}/{menu}/{add}/{depth}/{sides}/{}/{}/{turn}/{}", meters.join(";"), cols.join(";"), sets.join(";")));
        }
    }
    out
}

/// Import a single-character Kisekae code as a UKi character for the pack's engine.
pub fn import_character(code: &str, t: &Tables, engine: &uki_engine::Engine) -> Result<uki_engine::Character, Box<dyn std::error::Error>> {
    let st = import(code, t)?;
    let args = to_args(&st, t, &slider_tabs(&st, engine));
    let mut ch = uki_engine::Character::from_args(engine, &args)?;
    engine.effects_from_switches(&mut ch);
    ch.overlay = overlay(&st, t);
    // a one-character code does not carry the position (KKL keeps the old one): the pack's default, not KKL's reset
    if !parse(code).map(|p| p.all_form).unwrap_or(false) {
        if let Some(rows) = t.ie.values().find(|r| r.first().is_some_and(|x| x.0 == "Xmove")) {
            for (name, param) in rows {
                if param == "_meter" {
                    ch.sliders.remove(name);
                }
            }
        }
    }
    Ok(ch)
}

/// tabs of the state that are sliders in the pack
pub fn slider_tabs(st: &State, engine: &uki_engine::Engine) -> Vec<String> {
    let mut v: Vec<String> = st.iter().filter(|(k, o)| o.get("_meter").is_some() && engine.is_slider(k)).map(|(k, _)| k.clone()).collect();
    v.sort();
    v
}

impl Tables {
    /// The code tables a pack carries (`Pack::code_tables`); None when the pack was made without them.
    pub fn from_pack(pack: &uki_format::Pack) -> Option<Tables> {
        if pack.code_tables.is_empty() {
            return None;
        }
        let v: Value = serde_json::from_str(&pack.code_tables).ok()?;
        let mut t = Tables::from_json(&v);
        if let Some(code) = v["pack_base_code"].as_str() {
            t.export_base = import(code, &t).ok();
        }
        Some(t)
    }
}

/// Kisekae's body overlay (BodyPlus: how it mixes and its colour; BodyPlusMeter: the amount).
fn overlay(st: &State, t: &Tables) -> Option<uki_engine::Overlay> {
    let (mode, _) = *uki_engine::OverlayMode::ALL.get(usize::try_from(int_at(st, "BodyPlus", "_menu") - 1).ok()?)?;
    let v = u32::from_str_radix(&color_hex(st, t, "BodyPlus", None, 0)?, 16).ok()?;
    let color = uki_format::Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255);
    Some(uki_engine::Overlay { mode, color, amount: int_at(st, "BodyPlusMeter", "_meter") as f32 / 100.0 })
}

/// A colour field holding a palette number (not a hex colour): that number
fn palette_number(v: &Value) -> Option<i64> {
    let x = list_get(v, 0);
    let text = as3_str(&x);
    (!text.is_empty() && text.len() < 4 && text.chars().all(|c| c.is_ascii_digit())).then(|| as3_int(&text))
}

fn int_of(v: &Value) -> i64 {
    match v {
        Value::Bool(b) => *b as i64,
        Value::Number(n) => n.as_f64().map(|f| f as i64).unwrap_or(0),
        other => as3_int(&as3_str(other)),
    }
}

/// Colour slots from the palette numbers a read code had (settings `color0..2`): the number is written back when
/// the character gives no colour for the slot or still the colour that number stands for.
fn palette_settings(st: &mut State, t: &Tables, key: &str, family: Option<&str>, settings: &HashMap<String, i32>, cols: &[Option<uki_format::Rgba>]) {
    for i in 0..3 {
        let Some(&n) = settings.get(&format!("color{i}")) else { continue };
        let field = format!("_color{i}");
        let before = get(st, key, &field).cloned();
        tab(st, key).insert(field.clone(), Value::Array(vec![Value::from(n as i64)]));
        if let Some(c) = cols.get(i).copied().flatten() {
            if color_hex(st, t, key, family, i).as_deref() != Some(hex6(&c).as_str()) {
                // the colour was changed: keep the hex
                match before {
                    Some(b) => tab(st, key).insert(field, b),
                    None => tab(st, key).remove(&field),
                };
            }
        }
    }
}

/// Set a value the way the state already holds it: a number stays a number, a bool a bool.
fn set_like(o: &mut Map<String, Value>, param: &str, x: i64) {
    let v = match o.get(param) {
        Some(Value::Bool(_)) => Value::Bool(x != 0),
        Some(Value::String(_)) => Value::String(x.to_string()),
        _ => Value::from(x),
    };
    o.insert(param.to_string(), v);
}

/// A worn switch in the type the list already holds (KKL keeps body parts as 0/1, clothes as true/false).
fn set_worn(st: &mut State, tab_name: &str, slot: usize, worn: bool) {
    let vis = tab(st, tab_name).entry("_visible").or_insert_with(|| Value::Array(vec![]));
    let x = match list_get(vis, slot) {
        Value::Number(_) => Value::from(worn as i64),
        _ => Value::Bool(worn),
    };
    list_set(vis, slot, x);
}

fn hex6(c: &uki_format::Rgba) -> String {
    format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

/// A UKi character as a Kisekae tab state (the inverse of [`to_args`]): the freshly reset character with the
/// character's options, worn switches, settings, sliders, colours and accessory copies written in. Colours are
/// written as hex (KKL reads hex and palette numbers alike). Copies go back to their Kisekae slot (copy
/// setting `slot`, set on import); copies without one take the lowest free slots. Tabs the code format does not know (custom items) are left out.
pub fn character_state(ch: &uki_engine::Character, t: &Tables, engine: &uki_engine::Engine) -> State {
    let mut st = t.export_base.clone().unwrap_or_else(|| t.base.clone());
    let known = |st: &State, name: &str| st.contains_key(name) || t.defaults.contains_key(name);
    let pack = engine.pack();
    for (name, &opt) in &ch.options {
        if !known(&st, name) {
            continue;
        }
        if CHECK_TABS.contains(&name.as_str()) {
            let n = get(&st, name, "_visible").map(list_len).unwrap_or(0).max(32 - opt.leading_zeros() as usize);
            for i in 0..n {
                set_worn(&mut st, name, i, opt >> i & 1 == 1);
            }
            continue;
        }
        set_like(tab(&mut st, name), "_menu", opt as i64);
        // not listed as worn or not: worn when a non-default option is chosen (the engine's rule)
        if !ch.worn.contains_key(name) && get(&st, name, "_visible").map(list_len) == Some(1) {
            if let Some(pt) = pack.tabs.iter().find(|x| &x.name == name) {
                if opt != pt.default {
                    set_worn(&mut st, name, 0, true);
                }
            }
        }
    }
    for (name, &w) in &ch.worn {
        if known(&st, name) && get(&st, name, "_visible").map(list_len).unwrap_or(1) == 1 {
            set_worn(&mut st, name, 0, w);
        }
    }
    for (name, fields) in &ch.settings {
        if !known(&st, name) {
            continue;
        }
        for (f, &v) in fields {
            if f == "visible" && BODY_VISIBLE.contains(&name.as_str()) {
                set_worn(&mut st, name, 0, v != 0);
                continue;
            }
            if ["depth", "reversal", "turn", "turn2", "number", "g0", "g1", "g2", "check", "count", "sen", "senColor", "hair0", "hair1", "hair2", "hair3", "hair4", "posi0", "posi1", "mimihat", "separate", "reversal2"].contains(&f.as_str()) {
                // (UKi's own skirt / trouser layer over the sweater: Kisekae's nearest is over the shirt)
                let v = if f == "depth" && (name == "Skirt" || name == "Zubon") && v > 3 { 2 } else { v };
                set_like(tab(&mut st, name), &format!("_{f}"), v as i64);
            }
        }
    }
    // settings Kisekae holds in one combined number (`from`: a lower pocket's turn and size): the number nearest to them
    let mut combined: Vec<(&str, &str)> = pack.stack.slider_settings.iter().filter_map(|s| Some((s.slider.as_str(), s.from.as_ref()?.field.as_str()))).collect();
    combined.dedup();
    for (name, field) in combined {
        let Some(set) = ch.settings.get(name).filter(|_| known(&st, name)) else { continue };
        let own: Vec<_> = pack.stack.slider_settings.iter().filter(|s| s.slider == name)
            .filter_map(|s| s.from.as_ref().filter(|f| f.field == field).map(|f| (set.get(&s.field).copied(), f))).collect();
        if own.iter().all(|(v, _)| v.is_none()) {
            continue;
        }
        let off = |n: usize| -> i32 {
            own.iter().map(|(v, f)| {
                let now = set.get(field).copied().unwrap_or(f.default) as usize;
                let want = v.or_else(|| f.values.get(now).copied()).unwrap_or(f.values[n]);
                (f.values[n] - want).abs()
            }).sum()
        };
        let count = own.iter().map(|(_, f)| f.values.len()).min().unwrap_or(0);
        if let Some(n) = (0..count).min_by_key(|&n| off(n)) {
            set_like(tab(&mut st, name), &format!("_{field}"), n as i64);
        }
    }
    for (name, &v) in &ch.sliders {
        if known(&st, name) {
            set_like(tab(&mut st, name), "_meter", v as i64);
        }
    }
    for (name, cols) in &ch.colors {
        if !known(&st, name) {
            continue;
        }
        // (a code holds three colours: an item's further ones are left out)
        for (i, c) in cols.iter().take(3).enumerate() {
            if let Some(c) = c {
                tab(&mut st, name).insert(format!("_color{i}"), Value::Array(vec![Value::String(hex6(c))]));
            }
        }
    }
    for (name, fields) in &ch.settings {
        if known(&st, name) {
            let cols = ch.colors.get(name).cloned().unwrap_or_default();
            palette_settings(&mut st, t, name, None, fields, &cols);
        }
    }
    // accessory copies: every slot off, then the copies in order
    for fam in COPY_FAMILIES {
        if let Some(vis) = st.get_mut(&format!("{fam}Plus")).and_then(|o| o.get_mut("_visible")) {
            let n = list_len(vis);
            for i in 0..n {
                list_set(vis, i, Value::Bool(false));
            }
        }
    }
    // a copy keeps its Kisekae slot (setting "slot") when it has one; others take the lowest free slots
    let mut used: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut slots: Vec<Option<usize>> = Vec::new();
    for c in &ch.copies {
        let fam = COPY_FAMILIES.iter().copied().find(|f| *f == c.family);
        let want = c.settings.get("slot").filter(|&&s| (0..=98).contains(&s)).map(|&s| s as usize);
        match (fam, want) {
            (Some(f), Some(s)) if !used.get(f).map_or(false, |u| u.contains(&s)) => {
                used.entry(f).or_default().push(s);
                slots.push(Some(s));
            }
            _ => slots.push(None),
        }
    }
    for (c, slot) in ch.copies.iter().zip(slots.iter_mut()) {
        let Some(fam) = COPY_FAMILIES.iter().copied().find(|f| *f == c.family) else { continue };
        if slot.is_none() {
            let u = used.entry(fam).or_default();
            *slot = (0..=98).find(|s| !u.contains(s));
            if let Some(s) = *slot {
                u.push(s);
            }
        }
    }
    for (c, slot) in ch.copies.iter().zip(slots) {
        let Some(fam) = COPY_FAMILIES.iter().copied().find(|f| *f == c.family) else { continue };
        let Some(n) = slot else { continue };
        // a slot never used before starts from the part's defaults (ribbons, hairpieces) or KKL's defaults
        if let Some(pd) = t.parts.iter().find(|p| p.prefix == fam) {
            for (suffix, d) in &pd.defaults {
                st.entry(format!("{fam}{suffix}{n}")).or_insert_with(|| d.clone());
            }
        }
        for (k, v) in t.defaults.iter().filter(|(k, _)| k.starts_with(fam) && k.strip_prefix(fam).map_or(false, |r| r.ends_with(&n.to_string()))) {
            st.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let key = format!("{fam}{n}");
        {
            let o = tab(&mut st, &key);
            set_like(o, "_menu", c.option as i64);
            if let Some(d) = c.depth {
                set_like(o, "_depth", d as i64);
            }
            set_like(o, "_reversal2", c.sides as i64);
            if fam == "HairEx" {
                set_like(o, "_turn", c.turn as i64);
            }
            if let Some(&m) = c.settings.get("mask") {
                set_like(o, "_mask", m as i64);
            }
            if let Some(&s) = c.settings.get("shadow").filter(|_| fam == "Ribon") {
                set_like(o, "_shadow", s as i64);
            }
            if let Some(&r) = c.settings.get("reversal") {
                set_like(o, "_reversal", r as i64);
            }

            for (i, col) in c.colors.iter().take(3).enumerate() {
                if let Some(col) = col {
                    o.insert(format!("_color{i}"), Value::Array(vec![Value::String(hex6(col))]));
                }
            }
        }
        if let Some(a) = c.attach {
            set_like(tab(&mut st, &format!("{fam}Add{n}")), "_add0", a as i64);
        }
        for (set, k) in [("line", "Line"), ("extra", "Extra"), ("vary", "Vary")] {
            if let Some(&v) = c.settings.get(set) {
                set_like(tab(&mut st, &format!("{fam}{k}{n}")), "_menu", v as i64);
            }
        }
        if let Some(col) = &c.line_color {
            tab(&mut st, &format!("{fam}Line{n}")).insert("_color0".into(), Value::Array(vec![Value::String(hex6(col))]));
        }
        for (name, &v) in &c.sliders {
            set_like(tab(&mut st, &format!("{name}{n}")), "_meter", v as i64);
        }
        palette_settings(&mut st, t, &key, Some(fam), &c.settings, &c.colors);
        set_worn(&mut st, &format!("{fam}Plus"), n, true);
    }
    if let Some(o) = &ch.overlay {
        let menu = uki_engine::OverlayMode::ALL.iter().position(|(m, _)| *m == o.mode).unwrap_or(0) + 1;
        let body = tab(&mut st, "BodyPlus");
        body.insert("_menu".into(), Value::from(menu as i64));
        body.insert("_color0".into(), Value::Array(vec![Value::String(hex6(&o.color))]));
        tab(&mut st, "BodyPlusMeter").insert("_meter".into(), Value::from((o.amount * 100.0).round() as i64));
    }
    st
}

/// Export a UKi character as a single-character Kisekae code (KKL latest format).
pub fn export_character(ch: &uki_engine::Character, t: &Tables, engine: &uki_engine::Engine) -> String {
    // every control written out, the pack's default where the character sets nothing: the code then reads back as
    // the same character (a code's missing values mean KKL's own defaults, not the pack's)
    let pack = engine.pack();
    let mut full = ch.clone();
    engine.effects_to_switches(&mut full);
    for tab in &pack.tabs {
        let opt = *full.options.entry(tab.name.clone()).or_insert(tab.default);
        full.worn.entry(tab.name.clone()).or_insert(opt != tab.default || tab.worn);
        let set = full.settings.entry(tab.name.clone()).or_default();
        for s in &tab.settings {
            set.entry(s.field.clone()).or_insert(s.default);
        }
        // a colour left to the item: the option's own colour, as the engine shows it
        if let Some(own) = tab.default_colors.get(opt as usize).filter(|c| !c.is_empty()) {
            let cols = full.colors.entry(tab.name.clone()).or_default();
            for (i, c) in own.iter().take(3).enumerate() {
                if cols.get(i).copied().flatten().is_none() {
                    uki_format::set_color(cols, i, Some(*c));
                }
            }
        }
    }
    export(&character_state(&full, t, engine), t)
}
