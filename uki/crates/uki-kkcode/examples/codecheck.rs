//! Code import check: for each KKL reference in a checker cache folder (<hash>.code.txt + <hash>.png at scale 3 +
//! <hash>.json = the arguments the old checker took from KKL's state), import the code with uki-kkcode, render it,
//! and write <out>/<hash>_ours.png next to a copy of KKL's picture <out>/<hash>_kkl.png for scoring. Prints how
//! our imported arguments differ from the checker's (most frequent first).
//! --kkl-state: (paste folders) convert KKL's own state after the paste instead of our import (engine-only check)
//! --export <dir>: also write our export of the imported state as <dir>/<hash>.txt (round-trip check)
//! --baseline: render the checker's arguments instead (what the engine scores with KKL's own state)
//! Usage: codecheck <pack> <code_tables.json> <cache dir> <out dir> [--limit N] [--baseline]
use std::collections::{BTreeMap, BTreeSet};
use uki_engine::{Character, Engine, RenderOptions};
use uki_kkcode::{export, import, slider_tabs, to_args, Tables};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap());
    let (cache, out) = (std::path::Path::new(&a[3]), std::path::Path::new(&a[4]));
    let limit: usize = a.iter().position(|x| x == "--limit").map(|i| a[i + 1].parse().unwrap()).unwrap_or(usize::MAX);
    std::fs::create_dir_all(out).unwrap();
    // checker cache (<h>.code.txt) or a paste folder from tools/kkl_codestate.py --shots (<h>.json {"code"} + <h>.png)
    let mut codes: Vec<_> = std::fs::read_dir(cache).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| {
        let n = p.to_string_lossy();
        n.ends_with(".code.txt") || (n.ends_with(".json") && !n.ends_with("base.json") && p.with_extension("png").exists())
    }).collect();
    codes.sort();
    let mut only_ours: BTreeMap<String, usize> = BTreeMap::new();
    let mut only_kkl: BTreeMap<String, usize> = BTreeMap::new();
    let (mut n, mut same, mut failed) = (0, 0, 0);
    for p in codes.iter().take(limit) {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let (h, code) = if let Some(h) = name.strip_suffix(".code.txt") {
            (h.to_string(), std::fs::read_to_string(p).unwrap())
        } else {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            (name.trim_end_matches(".json").to_string(), v["code"].as_str().unwrap_or("").to_string())
        };
        let kkl_state = if a.iter().any(|x| x == "--kkl-state") {
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(p).unwrap()).ok().and_then(|v| v["state"].as_object().cloned())
        } else {
            None
        };
        let st = match kkl_state.map(Ok).unwrap_or_else(|| import(code.trim(), &t)) {
            Ok(s) => s,
            Err(e) => {
                failed += 1;
                println!("{h}: {e}");
                continue;
            }
        };
        if let Some(i) = a.iter().position(|x| x == "--export") {
            std::fs::create_dir_all(&a[i + 1]).unwrap();
            std::fs::write(std::path::Path::new(&a[i + 1]).join(format!("{h}.txt")), export(&st, &t)).unwrap();
        }
        let mut args = to_args(&st, &t, &slider_tabs(&st, &engine));
        if a.iter().any(|x| x == "--baseline") {
            let m = std::fs::read_to_string(cache.join(format!("{h}.json"))).unwrap_or_default();
            args = serde_json::from_str::<Vec<String>>(&m).unwrap_or_default();
        }
        let ch = match Character::from_args(&engine, &args) {
            Ok(c) => c,
            Err(e) => {
                failed += 1;
                println!("{h}: {e}");
                continue;
            }
        };
        let img = engine.render(&ch, &RenderOptions { scale: 3.0, padding: 4, threads: 0, focus: None, canvas: None });
        std::fs::write(out.join(format!("{h}_ours.png")), img.to_png()).unwrap();
        let _ = std::fs::copy(cache.join(format!("{h}.png")), out.join(format!("{h}_kkl.png")));
        std::fs::write(out.join(format!("{h}_args.txt")), args.join("\n")).unwrap();
        n += 1;
        // the old checker's arguments (from KKL's live state) for comparison
        if let Ok(m) = std::fs::read_to_string(cache.join(format!("{h}.json"))) {
            let theirs: BTreeSet<String> = serde_json::from_str::<Vec<String>>(&m).unwrap_or_default().into_iter().filter(|x| !x.starts_with("frame=")).collect();
            let ours: BTreeSet<String> = args.iter().cloned().collect();
            if theirs == ours {
                same += 1;
            }
            let key = |x: &String| x.split(['=', ':']).next().unwrap_or("").to_string() + if x.starts_with("copy=") { "" } else { "" };
            for x in ours.difference(&theirs) {
                *only_ours.entry(key(x)).or_default() += 1;
            }
            for x in theirs.difference(&ours) {
                *only_kkl.entry(key(x)).or_default() += 1;
            }
        }
    }
    let top = |m: BTreeMap<String, usize>| {
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().take(25).map(|(k, c)| format!("{k} {c}")).collect::<Vec<_>>().join(", ")
    };
    println!("args only ours: {}", top(only_ours));
    println!("args only checker: {}", top(only_kkl));
    println!("{n} rendered ({failed} failed); arguments identical to the checker's: {same}/{n}");
}
