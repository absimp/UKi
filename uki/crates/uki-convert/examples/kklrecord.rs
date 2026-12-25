//! Record menu options from the recorder KKL (tools/kkl_rec_build.py, port 8009) into recipe parts.
//!   kklrecord <kkl folder> <out dir> <base code.txt> <tab meta recipe.json> [Tab,Tab,...]
//! For each option: fastload it, dump the display tree, resolve (kkltree), diff with the baseline
//! (snapdiff) -> <out>/parts/<tab>.jsonl ("index<TAB>ops"), resumable. Then the tab is set back; if
//! the character is not clean again, the base code is reloaded. When every tab is done,
//! <out>/recipe.json is assembled (tab names/categories/labels from the meta recipe).
//! Worn switch: setting any field of a code prefix puts its item on (KKL RequestServer), so the
//! baseline takes off again what the base code does not wear. parts/worn_<tab>.jsonl (same format as
//! RecipeGen worn): "default<TAB>1|0", "show<TAB>edits" (default option put on, tabs not worn by
//! default), "<option><TAB>edits" (that option worn -> taken off).
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Instant;

use serde_json::{json, Value};
use uki_convert::{kkltree, snapdiff};

struct Kkl {
    s: TcpStream,
    next: u64,
    /// (code prefix, tab whose field to set again): KKL builds some parts only while drawing another
    /// tab (back hair while drawing the hair), so a fastload of the prefix alone shows nothing
    redraw: Vec<(String, String, (String, u64))>,
}

impl Kkl {
    fn connect() -> Kkl {
        // UKI_KKL_PORT: which recorder copy (tools/kkl_rec_build.py; copy n = port 8008 + n)
        let port = std::env::var("UKI_KKL_PORT").unwrap_or_else(|_| "8009".into());
        let s = TcpStream::connect(format!("127.0.0.1:{port}")).expect("recorder KKL not running (python -I tools/kkl.py fresh [n] starts it)");
        Kkl { s, next: 1, redraw: Vec::new() }
    }

    fn read_exact(&mut self, n: usize) -> Vec<u8> {
        let mut b = vec![0; n];
        self.s.read_exact(&mut b).expect("KKL closed the connection");
        b
    }

    fn message(&mut self) -> (u8, Vec<u8>) {
        let mut w = [0u8; 4];
        while &w != b"KKL " {
            let b = self.read_exact(1)[0];
            w = [w[1], w[2], w[3], b];
        }
        let kind = self.read_exact(1)[0];
        let len = u32::from_be_bytes(self.read_exact(4).try_into().unwrap()) as usize;
        (kind, self.read_exact(len))
    }

    /// a request KKL may refuse (None then)
    fn try_request(&mut self, req: Value) -> Option<Value> {
        let r = self.send(req);
        (r.is_null() || r["status"] == "done").then_some(r)
    }

    /// send a request; the final JSON reply (or Null for an image reply)
    fn request(&mut self, req: Value) -> Value {
        let kind = req["type"].clone();
        let r = self.send(req);
        assert!(r.is_null() || r["status"] == "done", "KKL {kind}: {r}");
        r
    }

    fn send(&mut self, mut req: Value) -> Value {
        let id = self.next;
        self.next += 1;
        req["id"] = json!(id);
        let payload = serde_json::to_vec(&req).unwrap();
        let mut msg = b"KKL \x01".to_vec();
        msg.extend((payload.len() as u32).to_be_bytes());
        msg.extend(payload);
        self.s.write_all(&msg).unwrap();
        // KKL's heartbeats keep the socket alive, so a request it never finishes (some options hang
        // its loader) needs a deadline: exit 5 (the caller marks what was being tried and restarts)
        let start = Instant::now();
        loop {
            if start.elapsed().as_secs() > 60 {
                eprintln!("KKL {}: no answer in 60 s (hang)", req["type"]);
                std::process::exit(5);
            }
            let (kind, data) = self.message();
            match kind {
                3 if data.len() >= 4 && u32::from_be_bytes(data[..4].try_into().unwrap()) as u64 == id => return Value::Null,
                2 => {
                    let r: Value = serde_json::from_slice(&data).unwrap();
                    if r["id"] == json!(id) && r["status"] != "in_progress" {
                        return r;
                    }
                }
                _ => {}
            }
        }
    }

    fn load(&mut self, code: &str) {
        // twice: KKL fetches art files on first use
        for _ in 0..2 {
            self.request(json!({"type": "import", "code": code}));
        }
        // UKI_SYSTEM_MENU=Name:value,...: menu selections to hold while recording (BeltPlus:1 records belt slot 0
        // without the selected-slot code; needs the "system_menu" request of tools/kkl_patch)
        if let Ok(v) = std::env::var("UKI_SYSTEM_MENU") {
            for kv in v.split(',') {
                if let Some((n, x)) = kv.split_once(':') {
                    self.request(json!({"type": "system_menu", "name": n, "value": x.parse::<i64>().unwrap()}));
                }
            }
        }
    }

    fn set(&mut self, field: &(String, u64), value: i64) {
        self.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[field.0, field.1, value.to_string()]]}));
        self.redraw_after(&field.0);
    }

    /// take off the item a code prefix belongs to (an empty value; any other value puts it on)
    fn take_off(&mut self, prefix: &str) {
        self.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[prefix, 0, ""]]}));
        self.redraw_after(prefix);
    }

    /// set the tabs that draw this prefix's parts again, at their current value
    fn redraw_after(&mut self, prefix: &str) {
        let targets: Vec<(String, (String, u64))> = self.redraw.iter().filter(|r| r.0 == prefix).map(|r| (r.1.clone(), r.2.clone())).collect();
        if targets.is_empty() {
            return;
        }
        let chara = self.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
        for (tab, f) in targets {
            let v = chara[tab.as_str()]["_menu"].as_i64().unwrap();
            self.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, v.to_string()]]}));
        }
    }
}

/// `code` with value `index` of field `prefix` set to `value` (fields look like _fa7.500.550...)
fn code_value(code: &str, prefix: &str, index: usize, value: &str) -> String {
    // fields start with "_" (the first one with "*"); a field the code lacks is added at the end
    let found = code.match_indices(prefix).filter(|(i, _)| *i > 0 && matches!(&code[i - 1..*i], "_" | "*")).map(|(i, _)| i + prefix.len())
        .find(|&e| !code[e..].starts_with(|c: char| c.is_ascii_alphabetic()));
    let Some(start) = found else {
        let mut vals = vec![String::new(); index + 1];
        vals[index] = value.to_string();
        return format!("{code}_{prefix}{}", vals.join("."));
    };
    let end = code[start..].find(['_', '*']).map_or(code.len(), |e| start + e);
    let mut vals: Vec<String> = code[start..end].split('.').map(String::from).collect();
    if vals.len() <= index {
        vals.resize(index + 1, String::new());
    }
    vals[index] = value.to_string();
    format!("{}{}{}", &code[..start], vals.join("."), &code[end..])
}

/// progress bar above the Claude Code prompt (UKI_PROGRESS=<id> -> ~/.claude/progress/<id>.json)
fn progress(done: usize, total: usize) {
    let (Ok(id), Ok(home)) = (std::env::var("UKI_PROGRESS"), std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"))) else { return };
    let path = std::path::Path::new(&home).join(".claude").join("progress").join(format!("{id}.json"));
    let mut j: Value = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({"label": id, "state": "running"}));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    j["done"] = json!(done);
    j["total"] = json!(total);
    j["updated"] = json!(now);
    // the bar's clock runs from the first update (without "started" it restarted at every value);
    // a run resumed later starts a new clock, with "resumed_at" = items already done, so the time
    // left is estimated from this run's own speed
    if j.get("started").is_none_or(|s| s.is_null()) || j["state"] != "running" {
        j["started"] = json!(now);
        j["resumed_at"] = json!(done);
    }
    j["state"] = json!(if done >= total { "done" } else { "running" });
    let _ = std::fs::write(&path, j.to_string());
}

/// path -> (colour transform, visible) of every node of a resolved snapshot (paths as in snapdiff)
fn flatten(n: &Value, path: &str, into: &mut HashMap<String, (Option<Vec<f64>>, bool)>) {
    let cx = n.get("cx").and_then(|c| c.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
    into.insert(path.to_string(), (cx, n.get("v") != Some(&Value::Bool(false))));
    for c in n.get("ch").and_then(|c| c.as_array()).into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or("");
        let p = if path.is_empty() { id.to_string() } else { format!("{path}/{id}") };
        flatten(c, &p, into);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 4 {
        eprintln!("usage: kklrecord <kkl folder> <out dir> <base code.txt> <tab meta recipe.json> [Tab,Tab,...]");
        std::process::exit(2);
    }
    let movies = uki_convert::movies::load(&a[0]);
    let mut resolver = kkltree::Resolver::new(&movies);
    let out = std::path::Path::new(&a[1]);
    let parts = out.join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    // automatic emotion off (code field "ga"): with it on KKL blinks at random and a recording can
    // catch a blink
    let base_code = std::fs::read_to_string(&a[2]).unwrap().trim().replacen("_ga1", "_ga0", 1);
    let meta: Value = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let only: Option<HashSet<&str>> = a.get(4).map(|t| t.split(',').collect());
    let tabs: Vec<&Value> = meta["tabs"].as_array().unwrap().iter().filter(|t| only.as_ref().is_none_or(|o| o.contains(t["name"].as_str().unwrap()))).collect();

    let mut k = Kkl::connect();
    // tab -> its "_menu" code field
    let ie = k.request(json!({"type": "dump_ie"}))["data"].clone();
    let mut field: HashMap<String, (String, u64)> = HashMap::new();
    for (prefix, rows) in ie.as_object().unwrap() {
        for (i, r) in rows.as_array().unwrap().iter().enumerate() {
            if r[1] == "_menu" {
                field.entry(r[0].as_str().unwrap().to_string()).or_insert((prefix.clone(), i as u64));
            }
        }
    }
    let mut menus = k.request(json!({"type": "menu_data"}))["data"].clone();
    // UKI_MENU_MAX=Tab:n,...: probe that many options of a tab whose menu the base state shortens (VibratorMove depends on the item)
    if let Ok(v) = std::env::var("UKI_MENU_MAX") {
        for kv in v.split(',') {
            if let Some((t, n)) = kv.split_once(':') {
                menus[t] = json!(n.parse::<i64>().unwrap());
            }
        }
    }
    // the chest tabs (code block ae) show their frames one fastload late: set them all again
    for (part, by) in [("HairBack", "Hair"), ("BreastLeft", "BreastLeft"), ("BreastLeft", "BreastRight"), ("BreastLeft", "NippleLeft"), ("BreastLeft", "NippleRight")] {
        k.redraw.push((field[part].0.clone(), by.to_string(), field[by].clone()));
    }

    let snap = |resolver: &kkltree::Resolver, k: &mut Kkl| -> Value {
        let r = k.request(json!({"type": "dump_tree", "character": 0}));
        let pt = serde_json::from_value::<[f64; 6]>(r["parent_t"].clone()).ok();
        resolver.snapshot(&r["data"], pt, &mut kkltree::Stats::default())
    };
    // base: the code, then every recorded tab set to its own value once (the first fastload moves
    // some frames that a code load leaves elsewhere)
    // (every tab of the meta recipe, so the baseline does not depend on which tabs are recorded)
    // (a reload loads the code once: its art files are fetched by then)
    k.load(&base_code);
    let chara = k.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
    // a tab the base does not wear has no value in the code: KKL keeps whatever an earlier code or
    // recording left there, so the first run's values are kept in parts/defaults.json and reused
    let defaults_path = parts.join("defaults.json");
    // (tabs added to the meta recipe later get this process's value, added to the file, and are not
    // set by the settle step: setting glasses, hand items etc. once moves them into other swap slots
    // than a code load, which would change the baseline the earlier tabs were recorded against;
    // parts/settled.json keeps the tabs that are)
    let settled_path = parts.join("settled.json");
    let (base_vals, settled): (HashMap<String, i64>, HashSet<String>) = {
        let mut vals: HashMap<String, i64> = std::fs::read_to_string(&defaults_path).ok().map(|t| serde_json::from_str(&t).unwrap()).unwrap_or_default();
        let settled: HashSet<String> = match std::fs::read_to_string(&settled_path) {
            Ok(t) => serde_json::from_str(&t).unwrap(),
            Err(_) => {
                let s: HashSet<String> = if vals.is_empty() { meta["tabs"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect() } else { vals.keys().cloned().collect() };
                std::fs::create_dir_all(&parts).unwrap();
                std::fs::write(&settled_path, serde_json::to_string(&s).unwrap()).unwrap();
                s
            }
        };
        let before = vals.len();
        for t in meta["tabs"].as_array().unwrap() {
            let n = t["name"].as_str().unwrap();
            vals.entry(n.to_string()).or_insert_with(|| chara[n]["_menu"].as_i64().unwrap());
        }
        if vals.len() != before {
            std::fs::create_dir_all(&parts).unwrap();
            std::fs::write(&defaults_path, serde_json::to_string(&vals).unwrap()).unwrap();
        }
        (vals, settled)
    };
    // the item (top tab of the code prefix) each tab belongs to, and whether the base wears it
    let top = |name: &str| ie[&field[name].0][0][0].as_str().unwrap().to_string();
    let worn_flag = |name: &str| chara[name]["_visible"].as_array().filter(|v| v.len() == 1).and_then(|v| v[0].as_bool());
    let off_in_base: HashSet<String> = meta["tabs"].as_array().unwrap().iter().filter_map(|t| {
        let p = &field[t["name"].as_str().unwrap()].0;
        (worn_flag(&top(t["name"].as_str().unwrap())) == Some(false)).then(|| p.clone())
    }).collect();
    // the part of it the settle step takes off (tabs added later are left as the code load has them)
    let settle_off: HashSet<String> = off_in_base.iter().filter(|p| settled.iter().any(|n| field[n.as_str()].0 == **p)).cloned().collect();
    // sliders of an item the base does not wear also keep leftovers (back hair length 0 squashed every
    // back hair). A code that wears the item gets KKL's defaults for the values it leaves out, so the
    // sliders are read from the base with each such field holding only its menu value, and set on
    // every settle.
    let meter_defaults: Vec<(String, u64, String)> = {
        let mut code = base_code.clone();
        for p in &settle_off {
            let tab = ie[p][0][0].as_str().unwrap();
            let menu = base_vals.get(tab).copied().unwrap_or(0);
            let start = code.match_indices(&format!("_{p}")).map(|(i, _)| i + 1 + p.len())
                .find(|&e| !code[e..].starts_with(|c: char| c.is_ascii_alphabetic())).expect("code field");
            let end = code[start..].find(['_', '*']).map_or(code.len(), |e| start + e);
            code.replace_range(start..end, &menu.to_string());
        }
        k.request(json!({"type": "import", "code": code}));
        let filled = k.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
        settle_off.iter().flat_map(|p| ie[p].as_array().unwrap().iter().enumerate().filter(|(_, r)| r[1] == "_meter").map(|(i, r)| {
            (p.clone(), i as u64, filled[r[0].as_str().unwrap()]["_meter"].to_string())
        }).collect::<Vec<_>>()).collect()
    };
    println!("slider defaults of unworn items: {}", meter_defaults.iter().map(|(p, i, v)| format!("{p}.{i}={v}")).collect::<Vec<_>>().join(" "));
    let settle = |k: &mut Kkl, base_vals: &HashMap<String, i64>| {
        k.request(json!({"type": "import", "code": base_code}));
        for (p, i, v) in &meter_defaults {
            k.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[p, i, v]]}));
        }
        for t in meta["tabs"].as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            if settled.contains(name) {
                k.set(&field[name], base_vals[name]);
            }
        }
        for p in &settle_off {
            k.take_off(p);
        }
    };
    // set a tab back to the base (its value, and taken off again if the base does not wear it)
    let restore = |k: &mut Kkl, name: &str| {
        k.set(&field[name], base_vals[name]);
        if off_in_base.contains(&field[name].0) {
            k.take_off(&field[name].0);
        }
    };
    settle(&mut k, &base_vals);
    // pieces KKL animates by itself (seen changing over a few seconds without edits, or between two
    // loads of the same code: some shirt pieces get a random frame per load)
    let mut unstable = HashSet::new();
    let first = snap(&resolver, &mut k);
    for i in 0..6 {
        if i % 2 == 1 {
            settle(&mut k, &base_vals);
        } else {
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        unstable.extend(snapdiff::changed_paths(&first, &snap(&resolver, &mut k)));
    }
    println!("{} pieces change by themselves: {:?}", unstable.len(), unstable);
    resolver.unstable = unstable;
    let mut baseline = snap(&resolver, &mut k);
    // what options are recorded against: the baseline, or this process's own start when KKL stacks
    // swap slots in another order (see below), or the state a recording left behind when the only
    // leftover is such an order (see back_to_base)
    let reference = std::cell::RefCell::new(baseline.clone());
    let base_path = parts.join("base.json");
    let base_text = serde_json::to_string(&baseline).unwrap();
    // only child lists in another order (same named pieces)
    let reorder_only = |ops: &[Value]| ops.iter().filter(|op| op["op"] == "children").all(|op| op["list"].as_array().is_some_and(|l| l.iter().all(|c| c.get("keep").is_some())));
    match std::fs::read_to_string(&base_path) {
        Ok(old) if old != base_text => {
            // a few pieces take a random frame per KKL process (shirt pieces, the necktie mask): fine;
            // more means the character is not the one recorded before
            let old: Value = serde_json::from_str(&old).unwrap();
            let ops = snapdiff::diff(&old, &baseline);
            let changed: Vec<&str> = ops.iter().filter_map(|op| op["path"].as_str()).collect();
            std::fs::write(parts.join("base.new.json"), &base_text).unwrap();
            // KKL also stacks some parts in a random one of two swap slots per process (the glasses:
            // depends on KKL's random start character). Pieces have stable names, so that is only
            // another order: record against this process's start (edits that touch such a parent
            // carry the order seen here, as KKL would draw it after the same history). Anything else
            // under a child list: exit 3 = restart this KKL fresh and try again.
            let layering: Vec<&str> = ops.iter().filter(|op| op["op"] == "children").filter_map(|op| op["path"].as_str()).collect();
            if !layering.is_empty() && !reorder_only(&ops) {
                eprintln!("baseline stacks parts differently from the earlier run (under {layering:?}); restart KKL fresh");
                std::process::exit(3);
            }
            let others = ops.iter().filter(|op| op["op"] != "children").count();
            if others > 8 {
                eprintln!("baseline differs from the earlier run in {} pieces (this one: base.new.json); delete {} to start over", changed.len(), parts.display());
                std::process::exit(1);
            }
            if !layering.is_empty() {
                println!("baseline stacks swap slots in another order (under {layering:?}); recording against this process's start");
            }
            println!("baseline differs from the earlier run in {} pieces (random per KKL process): {changed:?}", changed.len());
            // the recipe keeps the stored base; recordings diff against this process's start
            baseline = old;
        }
        Ok(_) => {}
        Err(_) => std::fs::write(&base_path, &base_text).unwrap(),
    }

    // colour phase inputs (the phase runs when <out>/shades.json exists): Kisekae's shade tables
    // (RecipeGen shades) and <out>/colorlinks.tsv (RecipeGen colorlinks: "tab<TAB>option<TAB>painting
    // tab<TAB>...", which other tabs' colours paint a tab's pieces)
    let shades: Option<Vec<[Vec<u8>; 3]>> = std::fs::read_to_string(out.join("shades.json")).ok().map(|s| serde_json::from_str(&s).unwrap());
    let mut links: HashMap<String, Vec<String>> = HashMap::new();
    for l in std::fs::read_to_string(out.join("colorlinks.tsv")).unwrap_or_default().lines() {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() > 2 && p[2] != "-" && p[2] != p[0] && field.contains_key(p[2]) {
            let v = links.entry(p[0].to_string()).or_default();
            if !v.iter().any(|x| x == p[2]) {
                v.push(p[2].to_string());
            }
        }
    }
    // a tab's colour slots: (slot, code field)
    let color_fields = |name: &str| -> Vec<(usize, (String, u64))> {
        let prefix = &field[name].0;
        ie[prefix].as_array().unwrap().iter().enumerate().filter_map(|(i, r)| {
            let slot = r[1].as_str()?.strip_prefix("_color")?.parse().ok()?;
            (r[0] == name).then(|| (slot, (prefix.clone(), i as u64)))
        }).collect()
    };
    let color_tab = |name: &str| shades.is_some() && (!color_fields(name).is_empty() || links.contains_key(name));

    // the bar counts all phases: options, worn switches (each option + "show" if not worn), colours
    let worn_jobs = |name: &str| worn_flag(name).filter(|_| top(name) == name).map_or(0, |w| menus[name].as_u64().unwrap() as usize + 1 + usize::from(!w));
    let color_jobs = |name: &str| if color_tab(name) { menus[name].as_u64().unwrap() as usize + 1 } else { 0 };
    let total: usize = tabs.iter().map(|t| {
        let n = t["name"].as_str().unwrap();
        menus[n].as_u64().unwrap() as usize + worn_jobs(n) + color_jobs(n)
    }).sum();
    // jobs recorded by an earlier run count as done (the bar resumes where it was)
    let lines = |f: String| std::fs::read_to_string(parts.join(f)).map(|s| s.lines().filter(|l| !l.starts_with("default\t")).count()).unwrap_or(0);
    let before: usize = tabs.iter().map(|t| {
        let n = t["name"].as_str().unwrap();
        lines(format!("{n}.jsonl")) + lines(format!("worn_{n}.jsonl")) + lines(format!("colors_{n}.jsonl"))
    }).sum();
    let (mut done_n, mut reloads, mut dirty) = (before, 0usize, 0usize);
    // pieces still dirty after reloading, per tab (path -> how often)
    let mut dirty_paths: HashMap<String, HashMap<String, usize>> = HashMap::new();
    // after a tab was set back: reload the base if the character is not clean (up to 3 times)
    // pieces a leftover may stay on until the current tab is done (its own options change them anyway,
    // e.g. NippleG stays shown after any nipple accessory): saves a KKL restart per option
    let tolerate: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::new(HashSet::new());
    let back_to_base = |k: &mut Kkl, name: &str, reloads: &mut usize, dirty: &mut usize, dirty_paths: &mut HashMap<String, HashMap<String, usize>>| {
        let now0 = snap(&resolver, k);
        let ops0 = snapdiff::diff(&reference.borrow(), &now0);
        if ops0.is_empty() {
            return;
        }
        // only swap slots in another order: no reload puts them back (the shirt's chest order), so
        // record against it at once instead of after three useless reloads
        if ops0.iter().all(|op| op["op"] == "children") && reorder_only(&ops0) {
            *reference.borrow_mut() = now0;
            return;
        }
        *reloads += 1;
        let mut left = Vec::new();
        let mut now = Value::Null;
        for _ in 0..3 {
            settle(k, &base_vals);
            now = snap(&resolver, k);
            left = snapdiff::changed_paths(&reference.borrow(), &now);
            if left.is_empty() {
                return;
            }
        }
        // only child lists in another order (KKL keeps swap slots where a recording moved them): keep
        // recording against this state; an option touching such a parent records the order it saw
        if !tolerate.borrow().is_empty() && left.iter().all(|p| tolerate.borrow().contains(p)) {
            println!("  {name}: {left:?} left changed; the tab's next option changes it anyway");
            return;
        }
        let left_ops = snapdiff::diff(&reference.borrow(), &now);
        if left_ops.iter().all(|op| op["op"] == "children") && reorder_only(&left_ops) {
            println!("  {name}: layer order left changed under {left:?}; recording against it");
            *reference.borrow_mut() = now;
            return;
        }
        *dirty += 1;
        // some KKL state survives every reload (the genitals' and hand items' swap slots once their
        // tab was changed): every later recording would carry it. Exit 4 = restart this KKL fresh and
        // resume (kkl_record_parallel does); the option just recorded was taken from a clean state.
        if std::env::var("UKI_DIRTY_RESTART").is_ok() {
            println!("  {name}: still dirty after reloading ({left:?}); restart KKL fresh");
            for op in &left_ops {
                let mut o = op.clone();
                if let Some(l) = o.get_mut("list").and_then(|l| l.as_array_mut()) {
                    for c in l.iter_mut() {
                        if let Some(n) = c.get_mut("new") { *n = json!({"id": n["id"], "c": n["c"], "n": n.get("n")}); }
                    }
                }
                if let Some(n) = o.get_mut("node") { *n = json!({"id": n["id"], "c": n["c"]}); }
                println!("    {}", serde_json::to_string(&o).unwrap().chars().take(600).collect::<String>());
            }
            std::process::exit(4);
        }
        let per = dirty_paths.entry(name.to_string()).or_default();
        for p in left {
            *per.entry(p).or_default() += 1;
        }
    };
    let report_dirty = |name: &str, dirty_paths: &HashMap<String, HashMap<String, usize>>| {
        if let Some(per) = dirty_paths.get(name) {
            let mut v: Vec<_> = per.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            println!("  {name}: {} dirty paths after reloading: {:?}", v.len(), &v[..v.len().min(8)]);
        }
    };
    let t0 = Instant::now();
    for t in &tabs {
        let name = t["name"].as_str().unwrap();
        let count = menus[name].as_u64().unwrap() as i64 + 1;
        let path = parts.join(format!("{name}.jsonl"));
        let done: HashSet<i64> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| l.split('\t').next()?.parse().ok()).collect();
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
        // a setting of an item the base does not wear (trouser leg...): recorded with that item on,
        // so its edits hold only its own change (the engine applies it on top of the item)
        let sub_off = top(name) != name && off_in_base.contains(&field[name].0);
        let wear = |k: &mut Kkl| {
            k.set(&field[name], base_vals[name]);
            snap(&resolver, k)
        };
        let mut sub_base = if sub_off && (0..count).any(|i| i != base_vals[name] && !done.contains(&i)) { Some(wear(&mut k)) } else { None };
        for i in 0..count {
            if i == base_vals[name] || done.contains(&i) {
                continue;
            }
            k.set(&field[name], i);
            let ops = snapdiff::diff(sub_base.as_ref().unwrap_or(&reference.borrow()), &snap(&resolver, &mut k));
            writeln!(file, "{i}\t{}", serde_json::to_string(&ops).unwrap()).unwrap();
            if let Some(sb) = &sub_base {
                k.set(&field[name], base_vals[name]);
                if !snapdiff::diff(sb, &snap(&resolver, &mut k)).is_empty() {
                    restore(&mut k, name);
                    back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
                    let again = wear(&mut k);
                    if !snapdiff::diff(sb, &again).is_empty() {
                        *dirty_paths.entry(name.to_string()).or_default().entry("(item worn: not clean)".into()).or_default() += 1;
                    }
                    sub_base = Some(again);
                }
            } else {
                restore(&mut k, name);
                back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
            }
            done_n += 1;
            progress(done_n, total);
            if done_n % 20 == 0 {
                println!("{done_n}/{total} options, {:.0}s, {reloads} reloads, {dirty} dirty", t0.elapsed().as_secs_f64());
            }
        }
        if sub_base.is_some() {
            restore(&mut k, name);
            back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
        }
        println!("{name}: {count} options ({:.0}s)", t0.elapsed().as_secs_f64());
        report_dirty(name, &dirty_paths);
    }

    // worn switch, for tabs that are an item of their own (a one-flag "_visible")
    for t in &tabs {
        let name = t["name"].as_str().unwrap();
        let Some(worn) = worn_flag(name).filter(|_| top(name) == name) else { continue };
        let path = parts.join(format!("worn_{name}.jsonl"));
        let done: HashSet<String> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| Some(l.split_once('\t')?.0.to_string())).collect();
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
        if !done.contains("default") {
            writeln!(file, "default\t{}", worn as u8).unwrap();
        }
        let count = menus[name].as_u64().unwrap() as i64 + 1;
        let jobs = std::iter::once("show".to_string()).filter(|_| !worn).chain((0..count).map(|i| i.to_string())).filter(|j| !done.contains(j));
        for job in jobs {
            let ops = if job == "show" {
                k.set(&field[name], base_vals[name]);
                snapdiff::diff(&reference.borrow(), &snap(&resolver, &mut k))
            } else {
                k.set(&field[name], job.parse().unwrap());
                let on = snap(&resolver, &mut k);
                k.take_off(&field[name].0);
                snapdiff::diff(&on, &snap(&resolver, &mut k))
            };
            writeln!(file, "{job}\t{}", serde_json::to_string(&ops).unwrap()).unwrap();
            restore(&mut k, name);
            back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
            done_n += 1;
            progress(done_n, total);
        }
        println!("worn {name} done (worn by default: {worn}) - {done_n}/{total}");
    }

    // colours: per option, how each piece's tint follows the colour slots of the tab and of the tabs
    // painting its pieces (the slot colour itself or one of Kisekae's shade tables of it, told apart
    // with three test colours), and pieces shown only while two colours differ (two-tone; they must
    // flip twice, so a passing animation is not taken for one). parts/colors_<tab>.jsonl lines
    // "option<TAB>{tab, option, bindings, toggles}" (RecipeGen colors2 format) -> <out>/colors.json
    if let Some(shades) = &shades {
        const TEST: [[usize; 3]; 3] = [[100, 140, 180], [180, 120, 60], [60, 200, 120]];
        let hex = |c: [usize; 3]| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
        let flat = |k: &mut Kkl| {
            let mut m = HashMap::new();
            flatten(&snap(&resolver, k), "", &mut m);
            m
        };
        // the base code's value of a colour field (a palette number or a hex colour)
        let orig = |tab: &str, slot: usize| -> String {
            match &chara[tab][format!("_color{slot}")][0] {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            }
        };
        // KKL links a tab's first colour to another tab's (ponytail -> hair) while the two are equal;
        // a code load decides that for every tab, an edit only for the edited tab. So after a first
        // colour is painted, the worn tabs linked to it get their own colour again (their link is
        // decided anew), as in a loaded code.
        let linked: HashMap<String, String> = serde_json::from_value(k.request(json!({"type": "color_links"}))["data"].clone()).unwrap();
        let owner: HashMap<(String, u64), (String, usize)> = ie.as_object().unwrap().iter().flat_map(|(prefix, rows)| {
            rows.as_array().unwrap().iter().enumerate().filter_map(move |(i, r)| {
                let slot = r[1].as_str()?.strip_prefix("_color")?.parse().ok()?;
                Some(((prefix.clone(), i as u64), (r[0].as_str()?.to_string(), slot)))
            })
        }).collect();
        let worn_now = std::cell::RefCell::new(String::new()); // code prefix the current option put on
        let paint = |k: &mut Kkl, f: &(String, u64), v: &str| {
            k.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, v]]}));
            let Some((tab, 0)) = owner.get(f) else { return };
            for (l, to) in &linked {
                if to != tab || !field.contains_key(l.as_str()) {
                    continue;
                }
                let Some((_, lf)) = color_fields(l).into_iter().find(|(s, _)| *s == 0) else { continue };
                if !off_in_base.contains(&lf.0) || *worn_now.borrow() == lf.0 {
                    k.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[lf.0, lf.1, orig(l, 0)]]}));
                }
            }
        };
        let probe = |k: &mut Kkl, tab: &str, keep: &dyn Fn(&str) -> bool, source: Option<&str>| -> Vec<Value> {
            let mut out = Vec::new();
            for (s, f) in color_fields(tab) {
                let shots: Vec<_> = TEST.iter().map(|&tc| {
                    paint(k, &f, &hex(tc));
                    flat(k)
                }).collect();
                paint(k, &f, &orig(tab, s));
                for (path, (a, _)) in &shots[0] {
                    let (Some(a), Some(Some(b)), Some(Some(c))) = (a, shots[1].get(path).map(|x| &x.0), shots[2].get(path).map(|x| &x.0)) else { continue };
                    if !keep(path) || !(4..7).any(|i| (a[i] - b[i]).abs() > 0.5) {
                        continue;
                    }
                    let obs = [a, b, c];
                    let (mut kk, mut off, mut err) = ([0.0; 3], [0.0; 3], 0f64);
                    for ch in 0..3 {
                        let (x0, x1, x2) = (TEST[0][ch] as f64, TEST[1][ch] as f64, TEST[2][ch] as f64);
                        kk[ch] = (b[4 + ch] - a[4 + ch]) / (x1 - x0);
                        off[ch] = a[4 + ch] - kk[ch] * x0;
                        err = err.max((kk[ch] * x2 + off[ch] - c[4 + ch]).abs());
                    }
                    // which shade (-1 = the colour itself) explains all three
                    let (mut shade, mut serr) = (-2i32, f64::MAX);
                    for si in -1..shades.len() as i32 {
                        let mut e = 0f64;
                        for t in 0..3 {
                            for ch in 0..3 {
                                let want = if si < 0 { TEST[t][ch] as f64 } else { shades[si as usize][ch][TEST[t][ch]] as f64 };
                                e = e.max((obs[t][4 + ch] - want).abs());
                            }
                        }
                        if e < serr {
                            (shade, serr) = (si, e);
                        }
                    }
                    let name = path.rsplit('/').next().unwrap_or("");
                    let mut bnd = json!({"path": path, "name": name, "slot": s, "k": kk, "c": off, "mult": &a[0..3], "err": err, "shade": shade, "serr": serr});
                    if let Some(src) = source {
                        bnd["source"] = json!(src);
                    }
                    out.push(bnd);
                }
            }
            out
        };
        // pieces shown or hidden depending on whether two colours are equal: `mine` = (tab, slots
        // set to the alternating colour), `fixed` = slots held at the first one; `a`/`b` say which
        // slots are compared
        let flips = |k: &mut Kkl, mine: &[(usize, (String, u64))], fixed: &[(usize, (String, u64))], keep: &dyn Fn(&str) -> bool| -> Vec<(String, bool)> {
            let mut shots = Vec::new();
            for v in ["8090A0", "305070", "8090A0", "305070"] {
                for (_, f) in fixed {
                    paint(k, f, "8090A0");
                }
                for (_, f) in mine {
                    paint(k, f, v);
                }
                shots.push(flat(k));
            }
            let mut out = Vec::new();
            for (path, (_, same)) in &shots[0] {
                let vis = |i: usize| shots[i].get(path).map(|x| x.1);
                if keep(path) && vis(1) == Some(!same) && vis(2) == Some(*same) && vis(3) == Some(!same) {
                    out.push((path.clone(), !same));
                }
            }
            out
        };
        let reset = |k: &mut Kkl, tab: &str| {
            for (s, f) in color_fields(tab) {
                paint(k, &f, &orig(tab, s));
            }
        };
        // multi-copy accessories (ribbons, hairpieces, belts, marks): UKI_ACCESSORIES=1 records the
        // families in <out>/accessories.json (tools/kkl_acc_meta.py) and exits. KKL puts each copy in
        // a clip "<wrapper><slot>_<side>" under the body part its attach point names; slot 0 is driven
        // (the only one a fastload reaches), sides both on. parts/acc_<family>.jsonl lines
        // "key<TAB>{kind, ..., copies}" where copies = [{side, parent, index, below, above, node}]
        // (below/above = the sibling ids next to it, node = the copy's resolved subtree):
        //   option  - each option (at the default attach point, depth and sliders)
        //   attach  - each attach point x depth value that shows a copy
        //   slider  - per attach point, each slider at 13 values over its range
        //   line    - each outline style
        //   color   - per option: colour bindings + two-tone toggles (paths absolute; the converter
        //             makes them relative to the copy)
        if std::env::var("UKI_ACCESSORIES").is_ok() {
            let fams: Value = serde_json::from_str(&std::fs::read_to_string(out.join("accessories.json")).expect("<out>/accessories.json (tools/kkl_acc_meta.py)")).unwrap();
            for (fam, def) in fams.as_object().unwrap() {
                let wrapper = def["wrapper"].as_str().unwrap();
                let slot = format!("{fam}0");
                let Some((prefix, _)) = field.get(&slot).cloned() else {
                    println!("{fam}: no code field {slot}; skipped");
                    continue;
                };
                let rows = ie[&prefix].as_array().unwrap().clone();
                let fi = |n: &str, kind: &str| rows.iter().position(|r| r[0] == n && r[1] == kind).map(|i| (prefix.clone(), i as u64));
                let menu = fi(&slot, "_menu").unwrap();
                let add = fi(&format!("{fam}Add0"), "_add0");
                let rev2 = fi(&slot, "_reversal2");
                let depth = fi(&slot, "_depth");
                let line = fi(&format!("{fam}Line0"), "_menu");
                let meters: Vec<(String, (String, u64), i64)> = def["meters"].as_object().unwrap().iter()
                    .filter_map(|(m, r)| Some((m.clone(), fi(&format!("{m}0"), "_meter")?, r.as_i64().unwrap()))).collect();
                let count = def["menu"].as_i64().expect("menu count") + 1;
                let path = parts.join(format!("acc_{fam}.jsonl"));
                let done: HashSet<String> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| Some(l.split_once('\t')?.0.to_string())).collect();
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
                // the key being recorded: a KKL hang (exit 5) leaves it in acc_<fam>.try, and the next
                // run writes it as "hang" and skips it
                let try_path = parts.join(format!("acc_{fam}.try"));
                if let Ok(key) = std::fs::read_to_string(&try_path) {
                    if !key.is_empty() && !done.contains(&key) {
                        println!("{fam}: {key} hung KKL; skipped");
                        writeln!(file, "{key}\t{}", json!({"kind": "hang"})).unwrap();
                    }
                }
                let done: HashSet<String> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| Some(l.split_once('\t')?.0.to_string())).collect();
                let trying = |key: &str| std::fs::write(&try_path, key).unwrap();
                let set = |k: &mut Kkl, f: &(String, u64), v: i64| k.try_request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, v.to_string()]]})).is_some();
                let re_copy = |id: &str| id.strip_prefix(wrapper).and_then(|r| r.strip_prefix("0_")).is_some_and(|s| s == "0" || s == "1");
                // the copies in the current state (full subtrees, or only their place)
                let copies = |k: &mut Kkl, with_node: bool| -> Vec<Value> {
                    let tree = snap(&resolver, k);
                    let mut out = Vec::new();
                    fn walk(n: &Value, path: &str, re: &dyn Fn(&str) -> bool, with_node: bool, out: &mut Vec<Value>) {
                        let kids = n.get("ch").and_then(|c| c.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
                        for (i, c) in kids.iter().enumerate() {
                            let id = c["id"].as_str().unwrap_or("");
                            let p = if path.is_empty() { id.to_string() } else { format!("{path}/{id}") };
                            if re(id) {
                                let side: i64 = id.rsplit('_').next().unwrap().parse().unwrap();
                                let near = |j: Option<usize>| j.and_then(|j| kids.get(j)).map(|s| s["id"].clone()).unwrap_or(Value::Null);
                                let mut e = json!({"side": side, "parent": path, "index": i, "below": near(i.checked_sub(1)), "above": near(Some(i + 1)), "t": c["t"]});
                                if with_node {
                                    e["node"] = c.clone();
                                }
                                out.push(e);
                            } else {
                                walk(c, &p, re, with_node, out);
                            }
                        }
                    }
                    walk(&tree, "", &re_copy, with_node, &mut out);
                    out.sort_by_key(|e| e["side"].as_i64());
                    out
                };
                let put = |file: &mut std::fs::File, key: String, line: Value| {
                    writeln!(file, "{key}\t{line}").unwrap();
                };
                settle(&mut k, &base_vals);
                let chara_now = |k: &mut Kkl| k.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
                let c0 = chara_now(&mut k);
                let worn0 = c0[&slot]["_visible"].as_array().and_then(|v| v.first()).and_then(|v| v.as_bool()).unwrap_or(false);
                let opt0 = if worn0 { c0[&slot]["_menu"].as_i64().unwrap_or(0) } else { 0 };
                // on, both sides
                let on = |k: &mut Kkl| {
                    set(k, &menu, opt0);
                    if let Some(f) = &rev2 {
                        set(k, f, 0);
                    }
                };
                on(&mut k);
                let c1 = chara_now(&mut k);
                let get = |c: &Value, tab: &str, key: &str| c[tab][key].as_i64();
                let add0 = add.as_ref().and_then(|_| get(&c1, &format!("{fam}Add0"), "_add0")).unwrap_or(0);
                let depth0 = get(&c1, &slot, "_depth").unwrap_or(0);
                let line0 = get(&c1, &format!("{fam}Line0"), "_menu").unwrap_or(0);
                let meter0: Vec<i64> = meters.iter().map(|(m, _, _)| get(&c1, &format!("{m}0"), "_meter").unwrap_or(0)).collect();
                let defaults = json!({"option": opt0, "worn": worn0, "attach": add0, "depth": depth0, "line": line0, "meters": meters.iter().zip(&meter0).map(|((m, _, r), v)| json!({"name": m, "range": r, "default": v})).collect::<Vec<_>>()});
                if !done.contains("defaults") {
                    put(&mut file, "defaults".into(), defaults.clone());
                }
                println!("{fam}: {count} options, defaults {defaults}");
                let t0 = Instant::now();
                // options
                for o in 0..count {
                    let key = format!("o{o}");
                    if done.contains(&key) {
                        continue;
                    }
                    trying(&key);
                    set(&mut k, &menu, o);
                    put(&mut file, key, json!({"kind": "option", "value": o, "copies": copies(&mut k, true)}));
                }
                set(&mut k, &menu, opt0);
                println!("{fam}: options done ({:.0}s)", t0.elapsed().as_secs_f64());
                // attach points x depth values
                let mut attach_points = Vec::new();
                {
                    // no attach field (belts): one attach point, its depth values still recorded
                    let candidates: Vec<i64> = if add.is_none() { vec![add0] } else if let Some(l) = def["attach"].as_array() { l.iter().filter_map(|v| v.as_i64()).collect() } else { (0..=130).collect() };
                    for a in candidates {
                        let akey = format!("a{a}");
                        if done.contains(&akey) {
                            continue;
                        }
                        trying(&akey);
                        if let Some(af) = &add {
                            if !set(&mut k, af, a) {
                                continue;
                            }
                        }
                        let here = copies(&mut k, false);
                        if here.is_empty() {
                            continue;
                        }
                        attach_points.push(a);
                        for d in 0..=3 {
                            let key = format!("a{a}d{d}");
                            trying(&key);
                            if let Some(df) = &depth {
                                if !set(&mut k, df, d) {
                                    continue;
                                }
                            } else if d > 0 {
                                break;
                            }
                            if !done.contains(&key) {
                                put(&mut file, key, json!({"kind": "attach", "attach": a, "depth": d, "copies": copies(&mut k, true)}));
                            }
                        }
                        if let Some(df) = &depth {
                            set(&mut k, df, depth0);
                        }
                    }
                    if let Some(af) = &add {
                        set(&mut k, af, add0);
                    }
                }
                println!("{fam}: attach points {attach_points:?} ({:.0}s)", t0.elapsed().as_secs_f64());
                // sliders per attach point
                for &a in &attach_points {
                    if let Some(af) = &add {
                        set(&mut k, af, a);
                    }
                    for ((m, f, range), d) in meters.iter().zip(&meter0) {
                        let mut values: Vec<i64> = (0..=12).map(|i| range * i / 12).collect();
                        values.push(*d);
                        values.sort();
                        values.dedup();
                        for v in values {
                            let key = format!("s{a}:{m}:{v}");
                            if done.contains(&key) {
                                continue;
                            }
                            trying(&key);
                            set(&mut k, f, v);
                            put(&mut file, key, json!({"kind": "slider", "attach": a, "slider": m, "value": v, "copies": copies(&mut k, true)}));
                        }
                        set(&mut k, f, *d);
                    }
                }
                if let Some(af) = &add {
                    set(&mut k, af, add0);
                }
                println!("{fam}: sliders done ({:.0}s)", t0.elapsed().as_secs_f64());
                // outline styles
                if let Some(lf) = &line {
                    for l in 0..=5 {
                        let key = format!("l{l}");
                        if done.contains(&key) {
                            continue;
                        }
                        trying(&key);
                        if !set(&mut k, lf, l) {
                            continue;
                        }
                        put(&mut file, key, json!({"kind": "line", "value": l, "copies": copies(&mut k, true)}));
                    }
                    set(&mut k, lf, line0);
                }
                // colours per option (pieces inside the copies only)
                let own = color_fields(&slot);
                let pair = |f: &[(usize, (String, u64))]| f.iter().filter(|(s, _)| *s == 1).cloned().collect::<Vec<_>>();
                let first = |f: &[(usize, (String, u64))]| f.iter().filter(|(s, _)| *s == 0).cloned().collect::<Vec<_>>();
                for o in 0..count {
                    let key = format!("c{o}");
                    if done.contains(&key) {
                        continue;
                    }
                    trying(&key);
                    set(&mut k, &menu, o);
                    let roots: Vec<String> = copies(&mut k, false).iter().map(|c| {
                        let p = c["parent"].as_str().unwrap();
                        let id = format!("{wrapper}0_{}", c["side"]);
                        if p.is_empty() { id } else { format!("{p}/{id}") }
                    }).collect();
                    let inside = |p: &str| roots.iter().any(|r| p == r || p.starts_with(&format!("{r}/")));
                    let bindings = probe(&mut k, &slot, &inside, None);
                    let mut toggles = Vec::new();
                    if own.len() > 1 {
                        for (p, shown) in flips(&mut k, &pair(&own), &first(&own), &inside) {
                            toggles.push(json!({"path": p, "a": 0, "b": 1, "shown": shown}));
                        }
                        reset(&mut k, &slot);
                    }
                    put(&mut file, key, json!({"kind": "color", "value": o, "roots": roots, "bindings": bindings, "toggles": toggles}));
                }
                println!("{fam}: colours done ({:.0}s)", t0.elapsed().as_secs_f64());
            }
            println!("accessories done");
            std::process::exit(0);
        }
        for t in &tabs {
            let name = t["name"].as_str().unwrap();
            if !color_tab(name) {
                continue;
            }
            let own = color_fields(name);
            let sources: Vec<&String> = links.get(name).into_iter().flatten().collect();
            let path = parts.join(format!("colors_{name}.jsonl"));
            let done: HashSet<i64> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| l.split('\t').next()?.parse().ok()).collect();
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
            // pieces any option of the tab edits (the base option edits nothing itself)
            let any_option: HashSet<String> = std::fs::read_to_string(parts.join(format!("{name}.jsonl"))).unwrap_or_default().lines().filter_map(|l| serde_json::from_str::<Vec<Value>>(l.split_once('\t')?.1).ok()).flatten().filter_map(|op| op["path"].as_str().map(String::from)).collect();
            let count = menus[name].as_i64().unwrap() + 1;
            let last_todo = (0..count).filter(|o| !done.contains(o)).last();
            for o in 0..count {
                if done.contains(&o) {
                    continue;
                }
                *tolerate.borrow_mut() = if Some(o) == last_todo { HashSet::new() } else { any_option.clone() };
                k.set(&field[name], o); // also puts the item on
                *worn_now.borrow_mut() = field[name].0.clone();
                let touched: HashSet<String> = if o == base_vals[name] { any_option.clone() } else { snapdiff::changed_paths(&reference.borrow(), &snap(&resolver, &mut k)).into_iter().collect() };
                let under = |p: &str| touched.iter().any(|r| p == r || p.starts_with(&format!("{r}/")));
                let mut bindings = probe(&mut k, name, &|_| true, None);
                let mut toggles = Vec::new();
                let pair = |f: &[(usize, (String, u64))]| f.iter().filter(|(s, _)| *s == 1).cloned().collect::<Vec<_>>();
                let first = |f: &[(usize, (String, u64))]| f.iter().filter(|(s, _)| *s == 0).cloned().collect::<Vec<_>>();
                if own.len() > 1 {
                    for (p, shown) in flips(&mut k, &pair(&own), &first(&own), &|_| true) {
                        toggles.push(json!({"path": p, "a": 0, "b": 1, "shown": shown}));
                    }
                    reset(&mut k, name);
                }
                for s in &sources {
                    bindings.extend(probe(&mut k, s, &under, Some(s.as_str())));
                    let theirs = color_fields(s);
                    if theirs.len() > 1 {
                        for (p, shown) in flips(&mut k, &pair(&theirs), &first(&theirs), &under) {
                            toggles.push(json!({"path": p, "a": 0, "b": 1, "shown": shown, "source": s}));
                        }
                    }
                    // the tab's colours against the source's (bangs fade while they differ from the hair)
                    if !own.is_empty() && !theirs.is_empty() {
                        for (p, shown) in flips(&mut k, &own, &theirs, &under) {
                            toggles.push(json!({"path": p, "a": 0, "b": 0, "shown": shown, "b_source": s}));
                        }
                    }
                    reset(&mut k, s);
                    reset(&mut k, name);
                }
                worn_now.borrow_mut().clear();
                let line = json!({"tab": name, "option": o, "bindings": bindings, "toggles": toggles});
                writeln!(file, "{o}\t{line}").unwrap();
                restore(&mut k, name);
                for s in &sources {
                    restore(&mut k, s);
                }
                back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
                done_n += 1;
                progress(done_n, total);
            }
            tolerate.borrow_mut().clear();
            println!("colours {name} done ({} sources) - {done_n}/{total}", sources.len());
        }
        let all: Vec<String> = meta["tabs"].as_array().unwrap().iter().filter_map(|t| std::fs::read_to_string(parts.join(format!("colors_{}.jsonl", t["name"].as_str().unwrap()))).ok()).flat_map(|s| s.lines().filter_map(|l| Some(l.split_once('\t')?.1.to_string())).collect::<Vec<_>>()).collect();
        std::fs::write(out.join("colors.json"), format!("[{}]", all.join(","))).unwrap();
        println!("colors.json written ({} options)", all.len());
    }

    // contexts (variants): A's options on top of each option of B. Pairs from <out>/contexts.txt
    // (lines "A:B") -> parts/ctx_A__B.jsonl lines "b<TAB>a<TAB>edits", or "=" when the edits equal A's
    // own (RecipeGen context format). UKI_CTX_SAMPLE=N scans instead: every pair (A of this run's
    // tabs, B any other tab), N spread options of each, -> parts/scan_A__B.jsonl, to find which pairs
    // interact at all.
    let sample: Option<i64> = std::env::var("UKI_CTX_SAMPLE").ok().and_then(|s| s.parse().ok());
    let pairs: Vec<(String, String)> = match sample {
        Some(_) => tabs.iter().flat_map(|ta| meta["tabs"].as_array().unwrap().iter().map(move |tb| (ta["name"].as_str().unwrap().to_string(), tb["name"].as_str().unwrap().to_string()))).filter(|(x, y)| x != y).collect(),
        None => std::fs::read_to_string(out.join("contexts.txt")).unwrap_or_default().lines().filter_map(|l| {
            let (x, y) = l.trim().split_once(':')?;
            tabs.iter().any(|t| t["name"] == x).then(|| (x.to_string(), y.to_string()))
        }).collect(),
    };
    // the options probed of a tab: all but the base one, or N spread over the menu
    let opts = |name: &str| -> Vec<i64> {
        let mut all: Vec<i64> = (0..menus[name].as_i64().unwrap() + 1).filter(|&i| i != base_vals[name]).collect();
        // UKI_CTX_B=Tab:o1,o2: probe only these options of that tab (as the context to stand on)
        if let Some((t, list)) = std::env::var("UKI_CTX_B").ok().as_deref().and_then(|v| v.split_once(':').map(|(a, b)| (a.to_string(), b.to_string()))) {
            if t == name {
                all = list.split(',').filter_map(|x| x.parse().ok()).collect();
            }
        }
        match sample {
            Some(n) if (all.len() as i64) > n => (0..n).map(|j| all[(j as usize * all.len() + all.len() / 2) / n as usize]).collect(),
            _ => all,
        }
    };
    let ctx_file = |x: &str, y: &str| parts.join(format!("{}_{x}__{y}.jsonl", if sample.is_some() { "scan" } else { "ctx" }));
    let ctx_done = |x: &str, y: &str| -> HashSet<(i64, i64)> {
        std::fs::read_to_string(ctx_file(x, y)).unwrap_or_default().lines().filter_map(|l| {
            let mut p = l.split('\t');
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
        }).collect()
    };
    if !pairs.is_empty() {
        let jobs: usize = pairs.iter().map(|(x, y)| opts(x).len() * opts(y).len()).sum();
        let before: usize = pairs.iter().map(|(x, y)| ctx_done(x, y).len()).sum();
        let (total, mut done_c) = (total + jobs, done_n + before);
        progress(done_c, total);
        let mut own_cache: HashMap<String, HashMap<i64, String>> = HashMap::new();
        let parsed: std::cell::RefCell<HashMap<String, HashMap<i64, Vec<Value>>>> = Default::default();
        let order: HashMap<&str, usize> = meta["tabs"].as_array().unwrap().iter().enumerate().map(|(i, t)| (t["name"].as_str().unwrap(), i)).collect();
        for (x, y) in &pairs {
            let own = own_cache.entry(x.clone()).or_insert_with(|| {
                std::fs::read_to_string(parts.join(format!("{x}.jsonl"))).unwrap_or_default().lines().filter_map(|l| {
                    let (i, ops) = l.split_once('\t')?;
                    Some((i.parse().ok()?, ops.to_string()))
                }).collect()
            });
            let done = ctx_done(x, y);
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(ctx_file(x, y)).unwrap();
            // A's own edits of a setting of an unworn item (trouser leg) were recorded with the item on
            let sub_off = top(x) != *x && off_in_base.contains(&field[x.as_str()].0);
            let mut differ = 0;
            for b in opts(y) {
                let todo: Vec<i64> = opts(x).into_iter().filter(|a| !done.contains(&(b, *a))).collect();
                if todo.is_empty() {
                    continue;
                }
                k.set(&field[y.as_str()], b);
                if sub_off {
                    k.set(&field[x.as_str()], base_vals[x.as_str()]);
                }
                let mut on_b = snap(&resolver, &mut k);
                for a in todo {
                    k.set(&field[x.as_str()], a);
                    let now = snap(&resolver, &mut k);
                    let ops = serde_json::to_string(&snapdiff::diff(&on_b, &now)).unwrap();
                    // "=" when the engine gets this right without a variant: both tabs' own edits in
                    // pack order, each keeping what it did not change
                    let own_ops = |t: &str, o: i64| -> Vec<Value> {
                        let mut c = parsed.borrow_mut();
                        let m = c.entry(t.to_string()).or_insert_with(|| {
                            std::fs::read_to_string(parts.join(format!("{t}.jsonl"))).unwrap_or_default().lines().filter_map(|l| {
                                let (i, v) = l.split_once('\t')?;
                                Some((i.parse().ok()?, serde_json::from_str(v).ok()?))
                            }).collect()
                        });
                        m.get(&o).cloned().unwrap_or_default()
                    };
                    let mut predicted = reference.borrow().clone();
                    let (first, second) = if order[x.as_str()] < order[y.as_str()] { ((x, a), (y, b)) } else { ((y, b), (x, a)) };
                    snapdiff::apply_kept(&mut predicted, &reference.borrow(), &own_ops(first.0, first.1));
                    snapdiff::apply_kept(&mut predicted, &reference.borrow(), &own_ops(second.0, second.1));
                    let same = own.get(&a) == Some(&ops) || snapdiff::diff(&predicted, &now).is_empty();
                    differ += usize::from(!same);
                    writeln!(file, "{b}\t{a}\t{}", if same { "=" } else { &ops }).unwrap();
                    // back to B's option b (A at its base value); a fresh B if that is not clean
                    k.set(&field[x.as_str()], base_vals[x.as_str()]);
                    if !sub_off {
                        restore(&mut k, x);
                    }
                    let after = snap(&resolver, &mut k);
                    let left = snapdiff::diff(&on_b, &after);
                    // only another stacking order (the shirt's chest): continue from there
                    if !left.is_empty() && left.iter().all(|op| op["op"] == "children") && reorder_only(&left) {
                        on_b = after;
                    } else if !left.is_empty() {
                        restore(&mut k, x);
                        restore(&mut k, y);
                        back_to_base(&mut k, x, &mut reloads, &mut dirty, &mut dirty_paths);
                        k.set(&field[y.as_str()], b);
                        if sub_off {
                            k.set(&field[x.as_str()], base_vals[x.as_str()]);
                        }
                        on_b = snap(&resolver, &mut k);
                    }
                    done_c += 1;
                    progress(done_c, total);
                }
                restore(&mut k, x);
                restore(&mut k, y);
                back_to_base(&mut k, x, &mut reloads, &mut dirty, &mut dirty_paths);
            }
            if differ > 0 {
                println!("{x} on {y}: {differ} differ from {x}'s own - {done_c}/{total}");
            }
        }
        println!("contexts done: {} pairs", pairs.len());
    }

    // sliders: UKI_SLIDERS=Name,Name,... (or "all") from <out>/sliders.json (tools/kkl_sliders.py:
    // name -> {range, field, item}). Each is set to about 100 values over its range (and the base
    // value); parts/slider_<name>.jsonl lines "value<TAB>edits" against the base (a slider of an item
    // the base does not wear: against the base with the item on).
    if let Ok(list) = std::env::var("UKI_SLIDERS") {
        let table: Value = serde_json::from_str(&std::fs::read_to_string(out.join("sliders.json")).unwrap()).unwrap();
        let names: Vec<String> = if list == "all" { table.as_object().unwrap().keys().cloned().collect() } else { list.split(',').map(String::from).collect() };
        let chara_now = k.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
        let t1 = Instant::now();
        // the values to record per slider: about 100 (every value for a 0-100 slider): turning
        // pieces do not blend, so the converter keeps what it needs ("every": true: every value,
        // e.g. an arm sprite's frames); (values still to record, values recorded before)
        let todo = |name: &str| -> (Vec<i64>, usize) {
            let s = &table[name];
            let range = s["range"].as_i64().unwrap();
            let base_v = chara_now[name]["_meter"].as_f64().map_or(0, |v| v.round() as i64);
            let done: HashSet<i64> = std::fs::read_to_string(parts.join(format!("slider_{name}.jsonl"))).unwrap_or_default().lines().filter_map(|l| l.split('\t').next()?.parse().ok()).collect();
            let step = if s["every"].as_bool() == Some(true) { 1 } else { (range / 100).max(1) };
            let mut all: Vec<i64> = (0..=range).step_by(step as usize).chain([range, base_v]).collect();
            all.sort();
            all.dedup();
            let left: Vec<i64> = all.iter().copied().filter(|v| !done.contains(v)).collect();
            let before = all.len() - left.len();
            (left, before)
        };
        // the bar counts values, so it moves every second or so
        let (mut bar_done, bar_total) = names.iter().map(|n| todo(n)).fold((0, 0), |(d, t), (l, b)| (d + b, t + b + l.len()));
        progress(bar_done, bar_total);
        for (n, name) in names.iter().enumerate() {
            let s = &table[name.as_str()];
            let f = (s["field"][0].as_str().unwrap().to_string(), s["field"][1].as_u64().unwrap());
            let range = s["range"].as_i64().unwrap();
            let base_v = chara_now[name.as_str()]["_meter"].as_f64().map_or(0, |v| v.round() as i64);
            let path = parts.join(format!("slider_{name}.jsonl"));
            let (values, before) = todo(name);
            if values.is_empty() {
                continue;
            }
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
            if before == 0 {
                writeln!(file, "default\t{base_v}").unwrap();
            }
            // the slider's item, put on if the base does not wear it
            let item = s["item"].as_str().unwrap().to_string();
            let off = off_in_base.contains(&f.0) || worn_flag(&item) == Some(false);
            let wear = |k: &mut Kkl| {
                if off {
                    k.set(&(f.0.clone(), 0), chara_now[item.as_str()]["_menu"].as_i64().unwrap_or(0));
                }
                snap(&resolver, k)
            };
            let mut start = wear(&mut k);
            // sliders KKL added (arm and leg parts, some right-side ones) are stored by a fastload
            // but not drawn until a code load: those are recorded with one code load per value
            // (UKI_SLIDER_BY_CODE=1: always; a fastload of a left slider also moves the linked right
            // side, which a code keeps where it says)
            // ("set": [[prefix, index, value], ...]: other code values the slider is recorded with,
            // e.g. the arm's free rotation, which makes the forearm slider pick the arm frame)
            let extra: Vec<(String, usize, String)> = s["set"].as_array().map(|a| a.iter().map(|x| (x[0].as_str().unwrap().to_string(), x[1].as_u64().unwrap() as usize, x[2].as_str().unwrap().to_string())).collect()).unwrap_or_default();
            let by_code = s["fastload"].as_bool() != Some(true) || !extra.is_empty() || std::env::var("UKI_SLIDER_BY_CODE").is_ok() || [0, range].iter().all(|&v| {
                k.set(&f, v);
                let same = snapdiff::diff(&start, &snap(&resolver, &mut k)).is_empty();
                k.set(&f, base_v);
                same
            });
            // the code the values are written into: for an item the base does not wear, its field
            // filled with the item's values as KKL holds them once put on (a value written into an
            // empty field leaves blanks before it, read as 0: back hair length 0)
            let mut code0 = base_code.clone();
            for (p, i, v) in &extra {
                code0 = code_value(&code0, p, *i, v);
            }
            if by_code {
                if off {
                    let state = k.request(json!({"type": "dump_character", "character": 0}))["data"].clone();
                    let text = |v: &Value| match v {
                        Value::Array(a) => a.first().map(|x| x.to_string().trim_matches('"').to_string()).unwrap_or_default(),
                        Value::Bool(b) => (if *b { "1" } else { "0" }).to_string(),
                        Value::Null => String::new(),
                        v => v.to_string().trim_matches('"').to_string(),
                    };
                    for (i, r) in ie[&f.0].as_array().unwrap().iter().enumerate() {
                        let v = text(&state[r[0].as_str().unwrap()][r[1].as_str().unwrap()]);
                        code0 = code_value(&code0, &f.0, i, &v);
                    }
                }
                k.request(json!({"type": "import", "code": code0}));
                start = snap(&resolver, &mut k);
                println!("  {name}: recorded by code loads");
            }
            for v in values {
                if by_code {
                    k.request(json!({"type": "import", "code": code_value(&code0, &f.0, f.1 as usize, &v.to_string())}));
                } else {
                    k.set(&f, v);
                }
                let ops = snapdiff::diff(&start, &snap(&resolver, &mut k));
                writeln!(file, "{v}\t{}", serde_json::to_string(&ops).unwrap()).unwrap();
                bar_done += 1;
                progress(bar_done, bar_total);
                if by_code {
                    continue;
                }
                k.set(&f, base_v);
                if !snapdiff::diff(&start, &snap(&resolver, &mut k)).is_empty() {
                    settle(&mut k, &base_vals);
                    start = wear(&mut k);
                    reloads += 1;
                }
            }
            if off || by_code {
                settle(&mut k, &base_vals);
            }
            println!("{}/{} sliders: {name} ({:.0}s, {reloads} reloads)", n + 1, names.len(), t1.elapsed().as_secs_f64());
        }
        if !snapdiff::diff(&reference.borrow(), &snap(&resolver, &mut k)).is_empty() {
            settle(&mut k, &base_vals);
        }
    }

    // settings (layer depth, flip, turn): UKI_SETTINGS=1, per tab of this run, per setting field
    // (`_depth` 0-3, `_reversal`/`_turn` 0-1) and option: edits from the option at the base's value
    // to the option at each other value -> parts/set_<tab>__<field>.jsonl ("default<TAB>N", then
    // "option<TAB>value<TAB>edits"; the converter's settings format). Values KKL refuses are skipped.
    if std::env::var("UKI_SETTINGS").is_ok() {
        // UKI_SETTING_KINDS="_separate:2,_posi0:1" records those fields instead (code fields that change the art per
        // option: KKL's Bura one-piece split, wing / tail position...)
        let kinds: Vec<(String, i64)> = match std::env::var("UKI_SETTING_KINDS") {
            Ok(s) => s.split(',').filter_map(|k| k.split_once(':').and_then(|(n, m)| Some((n.trim().to_string(), m.trim().parse().ok()?)))).collect(),
            Err(_) => vec![("_depth".into(), 3), ("_reversal".into(), 1), ("_turn".into(), 1)],
        };
        for t in &tabs {
            let name = t["name"].as_str().unwrap();
            let prefix = field[name].0.clone();
            for (kind, max) in kinds.iter().map(|(k, m)| (k.as_str(), *m)) {
                let Some(idx) = ie[&prefix].as_array().unwrap().iter().position(|r| r[0] == name && r[1] == kind) else { continue };
                let f = (prefix.clone(), idx as u64);
                let fname = kind.trim_start_matches('_');
                let path = parts.join(format!("set_{name}__{fname}.jsonl"));
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let done: HashSet<(i64, i64)> = text.lines().filter_map(|l| {
                    let mut p = l.split('\t');
                    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
                }).collect();
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
                let default = chara[name][kind].as_i64().unwrap_or(0);
                if text.is_empty() {
                    writeln!(file, "default\t{default}").unwrap();
                }
                let count = menus[name].as_i64().unwrap() + 1;
                let t0 = Instant::now();
                for o in 0..count {
                    // the base's value too: set back after another value, KKL puts the item into the slot
                    // that value means (a code load leaves it in whichever swap slot the process used)
                    let todo: Vec<i64> = (0..=max).filter(|v| !done.contains(&(o, *v))).filter(|v| *v != default).chain(std::iter::once(default).filter(|d| !done.contains(&(o, *d)))).collect();
                    if todo.is_empty() {
                        continue;
                    }
                    k.set(&field[name], o);
                    let at = snap(&resolver, &mut k);
                    for v in todo {
                        if v == default {
                            // after the other values (each set back to the default): where that leaves it
                            let other = if default == 0 { 1 } else { 0 };
                            k.try_request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, other.to_string()]]}));
                            k.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, default.to_string()]]}));
                            let ops = snapdiff::diff(&at, &snap(&resolver, &mut k));
                            writeln!(file, "{o}	{v}	{}", serde_json::to_string(&ops).unwrap()).unwrap();
                            continue;
                        }
                        let ok = k.try_request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, v.to_string()]]})).is_some();
                        let ops = if ok { snapdiff::diff(&at, &snap(&resolver, &mut k)) } else { Vec::new() };
                        writeln!(file, "{o}\t{v}\t{}", serde_json::to_string(&ops).unwrap()).unwrap();
                        k.request(json!({"type": "fastload", "character": 0, "read_from_cache": false, "write_to_cache": false, "data": [[f.0, f.1, default.to_string()]]}));
                    }
                    restore(&mut k, name);
                    back_to_base(&mut k, name, &mut reloads, &mut dirty, &mut dirty_paths);
                }
                println!("setting {name}.{fname} done ({:.0}s)", t0.elapsed().as_secs_f64());
            }
        }
    }
    // assemble recipe.json from the tabs recorded so far (in the meta recipe's order)
    let all: Vec<&Value> = meta["tabs"].as_array().unwrap().iter().filter(|t| parts.join(format!("{}.jsonl", t["name"].as_str().unwrap())).exists()).collect();
    {
        let mut out_tabs = Vec::new();
        for t in all {
            let name = t["name"].as_str().unwrap();
            let lines: HashMap<i64, Value> = std::fs::read_to_string(parts.join(format!("{name}.jsonl"))).unwrap().lines().filter_map(|l| {
                let (i, ops) = l.split_once('\t')?;
                Some((i.parse().ok()?, serde_json::from_str(ops).ok()?))
            }).collect();
            let count = menus[name].as_i64().unwrap() + 1;
            let options: Vec<Value> = (0..count).map(|i| lines.get(&i).cloned().unwrap_or(json!([]))).collect();
            let default = json!(base_vals[name]);
            let part_of = (top(name) != name).then(|| top(name));
            out_tabs.push(json!({"name": name, "category": t["category"], "label": t["label"], "default": default, "options": options, "part_of": part_of}));
        }
        std::fs::write(out.join("recipe.json"), serde_json::to_string(&json!({"base": baseline, "tabs": out_tabs})).unwrap()).unwrap();
        println!("recipe.json written ({} tabs)", out_tabs.len());
    }
    println!("done: {done_n} options in {:.0}s, {reloads} reloads, {dirty} still dirty", t0.elapsed().as_secs_f64());
}
