//! List a pack's sliders: sliders <pack> [name] -> name, category, default, range, kept keys, edit
//! bytes; with a name, its keys and edits
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    for s in &pack.sliders {
        if a.get(2).is_some_and(|n| *n != s.name) {
            continue;
        }
        let bytes = serde_json::to_string(&s.keys).map(|v| v.len()).unwrap_or(0);
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{:?}", s.name, s.category, s.default, s.range, s.keys.len(), bytes, s.item);
        if a.len() > 2 {
            for (v, ops) in &s.keys {
                println!("  {v}: {}", serde_json::to_string(ops).unwrap().chars().take(300).collect::<String>());
            }
        }
    }
}
