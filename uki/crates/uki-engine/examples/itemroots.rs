//! itemroots <pack> <tab> [option]: the paths an option's edits touch (where the item hangs in the rig).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = pack.tabs.iter().find(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let e = uki_engine::Engine::new(pack.clone());
    let ch = e.default_character();
    let o: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(ch.options.get(&t.name).copied().unwrap_or(t.default) as usize);
    println!("{} option {o}", t.name);
    for op in t.options.get(o).into_iter().flatten() {
        let s = format!("{op:?}");
        println!("{}", s.chars().take(140).collect::<String>());
    }
}
