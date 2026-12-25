//! skinpaths <pack>: the skin tab's colour-0 binding paths of its default option, grouped by their first 4 segments
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e = uki_engine::Engine::new(p.clone());
    let (_, skin) = e.tan_tabs().unwrap();
    let t = p.tabs.iter().find(|t| t.name == skin).unwrap();
    println!("skin tab {skin}");
    let mut g: std::collections::BTreeMap<String, usize> = Default::default();
    for b in &t.bindings[t.default as usize] { *g.entry(b.path.split('/').take(4).collect::<Vec<_>>().join("/")).or_default() += 1; }
    for (k, v) in g { println!("{v:4} {k}"); }
}
