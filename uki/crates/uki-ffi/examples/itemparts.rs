//! itemparts <pack> <tab>: every item of a tab with its parts (asset request item_slots): path and frame count.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = base.tabs.iter().position(|t| base.names.tabs.get(&t.name).unwrap_or(&t.name) == &a[2] || t.name == a[2]).expect("tab");
    let n = base.tabs[ti].options.len();
    let mut h = uki::Handle::new(uki_engine::Engine::new(base));
    for o in 0..n {
        let r = uki::asset(&mut h, &serde_json::json!({ "op": "item_slots", "tab": a[2], "option": o }).to_string()).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
        let parts: Vec<String> = v.as_array().into_iter().flatten().map(|s| format!("{} ({}f) {} {}", s["label"].as_str().unwrap_or(""), s["frames"], s["path"].as_str().unwrap_or(""), s["pieces"])).collect();
        if parts.len() > 1 { println!("{:>3}: {}", o + 1, parts.join(" | ")); }
    }
}
