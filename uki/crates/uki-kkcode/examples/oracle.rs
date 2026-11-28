//! Check uki-kkcode against KKL (oracle from tools/kkl_codestate.py): for every saved code, our import vs KKL's
//! state after loading it, and our export of KKL's state vs KKL's own export.
//! Usage: oracle <code_tables.json> <oracle dir> [--show N]
use serde_json::Value;
use std::collections::BTreeMap;
use uki_kkcode::{export, import, State, Tables};

/// KKL's JSON writes booleans and 0/1 alike, lists as arrays or sparse objects: compare by meaning
fn norm(v: &Value) -> Value {
    match v {
        Value::Bool(b) => Value::from(*b as i64),
        Value::Number(n) => n.as_f64().map(|f| if f.fract() == 0.0 { Value::from(f as i64) } else { v.clone() }).unwrap_or(v.clone()),
        Value::String(s) if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) => Value::String(s.to_uppercase()),
        Value::Array(a) => {
            let mut a: Vec<Value> = a.iter().map(norm).collect();
            while a.last().map(|x| x.is_null() || *x == Value::from(0)).unwrap_or(false) {
                a.pop();
            }
            Value::Array(a)
        }
        Value::Object(m) if !m.is_empty() && m.keys().all(|k| k.parse::<usize>().is_ok()) => {
            let n = m.keys().filter_map(|k| k.parse::<usize>().ok()).max().unwrap() + 1;
            norm(&Value::Array((0..n).map(|i| m.get(&i.to_string()).cloned().unwrap_or(Value::Null)).collect()))
        }
        Value::Object(m) if m.is_empty() => Value::Array(vec![]),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
        _ => v.clone(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap());
    let show: usize = a.iter().position(|x| x == "--show").map(|i| a[i + 1].parse().unwrap()).unwrap_or(3);
    let mut files: Vec<_> = std::fs::read_dir(&a[2]).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|x| x == "json").unwrap_or(false) && !p.ends_with("base.json")).collect();
    files.sort();
    // tab -> its item's top tab; the (tab, parameter) pairs a code carries
    let mut tops: std::collections::HashMap<String, String> = Default::default();
    let mut fields: std::collections::HashSet<(String, String)> = Default::default();
    for rows in t.ie.values() {
        for (tb, p) in rows {
            tops.entry(tb.clone()).or_insert_with(|| rows[0].0.clone());
            fields.insert((tb.clone(), p.clone()));
        }
    }
    let prefixes: Vec<String> = t.parts.iter().map(|p| p.prefix.clone()).collect();
    let part_tab = |k: &str| prefixes.iter().any(|p| k.starts_with(p.as_str()) && k[p.len()..].chars().last().map(|c| c.is_ascii_digit()).unwrap_or(false));
    let mut field_miss: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let (mut clean, mut exp_ok, mut exp2_ok, mut failed) = (0, 0, 0, 0);
    let mut shown = 0;
    for f in &files {
        let d: Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let code = d["code"].as_str().unwrap();
        let kkl: State = d["state"].as_object().unwrap().clone();
        let ours = match import(code, &t) {
            Ok(s) => s,
            Err(e) => {
                failed += 1;
                println!("{}: import failed: {e}", f.display());
                continue;
            }
        };
        let mut bad = 0;
        // only what a code carries: code fields (tabs of the code table, copy-slot parts, worn switches),
        // and for an item off on both sides only its worn switches (KKL keeps a hidden item's old values
        // from earlier codes: they neither draw nor export)
        let is_shown = |st: &State, top: &str| {
            // copy slots (Mark3, BeltScale1, RibonX12...): worn = <Family>Plus._visible[slot]
            for fam in ["Mark", "Belt", "Hairpin", "CharaLoad", "Ribon", "HairEx"] {
                if let Some(rest) = top.strip_prefix(fam) {
                    let digits: String = rest.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                    if !digits.is_empty() && !rest.starts_with("Plus") {
                        let v = st.get(&format!("{fam}Plus")).and_then(|o| o.get("_visible")).map(norm).unwrap_or(Value::Null);
                        return v.as_array().and_then(|a| a.get(digits.parse::<usize>().unwrap())).map(|x| *x == Value::from(1)).unwrap_or(false);
                    }
                }
            }
            st.get(top).and_then(|o| o.get("_visible")).map(|v| { let v = norm(v); v.as_array().and_then(|a| a.first()).map(|x| *x == Value::from(1)).unwrap_or(false) }).unwrap_or(true)
        };
        let keys: std::collections::BTreeSet<&String> = kkl.keys().chain(ours.keys()).filter(|k| tops.contains_key(*k) || part_tab(k)).collect();
        for k in keys {
            let top = tops.get(k).cloned().unwrap_or_else(|| k.to_string());
            let off = !is_shown(&kkl, &top) && !is_shown(&ours, &top);
            let (x, y) = (kkl.get(k).map(norm), ours.get(k).map(norm));
            if x == y {
                continue;
            }
            // compare per parameter
            let (xo, yo) = (x.clone().unwrap_or(Value::Null), y.clone().unwrap_or(Value::Null));
            let params: std::collections::BTreeSet<String> = xo.as_object().into_iter().flat_map(|m| m.keys().cloned()).chain(yo.as_object().into_iter().flat_map(|m| m.keys().cloned())).collect();
            if params.is_empty() {
                bad += 1;
                let e = field_miss.entry(k.clone()).or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() {
                    e.1 = format!("kkl {} ours {}", xo, yo);
                }
                continue;
            }
            for p in params {
                if off && p != "_visible" {
                    continue;
                }
                if !part_tab(k) && !fields.contains(&(k.to_string(), p.clone())) {
                    continue;
                }
                let (xp, yp) = (xo.get(&p).cloned().unwrap_or(Value::Null), yo.get(&p).cloned().unwrap_or(Value::Null));
                if xp != yp {
                    bad += 1;
                    let e = field_miss.entry(format!("{k}.{p}")).or_insert((0, String::new()));
                    e.0 += 1;
                    if e.1.is_empty() {
                        e.1 = format!("kkl {} ours {}  [{}]", xp, yp, f.file_name().unwrap().to_string_lossy());
                    }
                }
            }
        }
        if bad == 0 {
            clean += 1;
        }
        let kexp = d["export"].as_str().unwrap_or("");
        let e1 = export(&kkl, &t);
        if e1 == kexp {
            exp_ok += 1;
        } else if shown < show {
            shown += 1;
            let (ka, oa): (Vec<&str>, Vec<&str>) = (kexp.split('_').collect(), e1.split('_').collect());
            let diffs: Vec<String> = (0..ka.len().max(oa.len())).filter(|&i| ka.get(i) != oa.get(i)).take(4).map(|i| format!("kkl {:?} ours {:?}", ka.get(i), oa.get(i))).collect();
            println!("export differs {}: {}", f.file_name().unwrap().to_string_lossy(), diffs.join(" | "));
        }
        if export(&ours, &t) == kexp {
            exp2_ok += 1;
        }
    }
    let mut v: Vec<_> = field_miss.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (k, (n, ex)) in v.iter().filter(|x| !x.0.ends_with("._count")).take(60) {
        println!("{n:4} {k}: {ex}");
    }
    println!("{} fields differ somewhere", v.len());
    let n = files.len();
    println!("import: {clean}/{n} states identical ({failed} failed); export of KKL state: {exp_ok}/{n} identical; code -> ours -> export: {exp2_ok}/{n}");
}
