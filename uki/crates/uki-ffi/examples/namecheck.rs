//! Check the readable names: every code in the folders, imported the direct way (pack names) and through the JSON the
//! wrappers use (readable names), must draw the same picture and export the same code; the JSON must hold no pack
//! name that has a readable one. `namecheck <pack> <folder with .txt codes>...`
use std::collections::HashSet;
use uki::{character, export_code, import_code, Handle};
use uki_engine::RenderOptions;


fn main() {
    let a: Vec<String> = std::env::args().collect();
    let h = Handle::new(uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let e = &h.engine;
    let t = uki_kkcode::Tables::from_pack(e.pack()).unwrap();
    // pack names that read differently: must not show up in the JSON
    let mut old: HashSet<String> = HashSet::new();
    let mut public: HashSet<String> = HashSet::new();
    let p = &e.pack().names;
    for m in [&p.tabs, &p.sliders, &p.families] {
        for (k, v) in m {
            if k != v { old.insert(k.clone()); }
            public.insert(v.clone());
        }
    }
    let leaked: Vec<String> = old.iter().filter(|x| !public.contains(*x)).cloned().collect();
    let opt = RenderOptions { scale: 0.25, padding: 2, threads: 0, focus: None, canvas: None };
    let (mut total, mut bad) = (0, 0);
    for dir in &a[2..] {
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|f| f.ok()).map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        files.sort();
        for f in files {
            let code = std::fs::read_to_string(&f).unwrap();
            let code = code.trim();
            let Ok(direct) = uki_kkcode::import_character(code, &t, e) else { continue };
            total += 1;
            let js = import_code(&h, code).unwrap();
            let mut why = Vec::new();
            for l in &leaked {
                if js.contains(&format!("\"{l}\"")) { why.push(format!("old name {l}")); }
            }
            let v: serde_json::Value = serde_json::from_str(&js).unwrap();
            let via = character(e, &v);
            if e.render(&direct, &opt).rgba != e.render(&via, &opt).rgba { why.push("picture differs".into()); }
            if uki_kkcode::export_character(&direct, &t, e) != export_code(&h, &js).unwrap() { why.push("exported code differs".into()); }
            if !why.is_empty() {
                bad += 1;
                if bad <= 20 { println!("{}: {}", f.display(), why.join(", ")); }
            }
        }
    }
    println!("{total} codes, {bad} differ");
}
