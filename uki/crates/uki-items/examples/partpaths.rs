//! partpaths <pack>: every item part (slot) path in the pack, with the tabs using it (for naming parts)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut seen: std::collections::BTreeMap<String, (std::collections::BTreeSet<String>, usize)> = Default::default();
    for (ti, t) in p.tabs.iter().enumerate() {
        for k in uki_items::template(&p, ti).kinds {
            for s in k.slots {
                let e = seen.entry(s.path).or_default();
                e.0.insert(p.names.tabs.get(&t.name).cloned().unwrap_or(t.name.clone()));
                e.1 = e.1.max(s.frames);
            }
        }
    }
    for (k, (tabs, f)) in &seen { println!("{k}\t{f}\t{}", tabs.iter().cloned().collect::<Vec<_>>().join(",")); }
}
