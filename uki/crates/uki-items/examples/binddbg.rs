//! binddbg <pack> <tab> <option> <path part>: the option's colour bindings whose path holds the text
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o: usize = a[3].parse().unwrap();
    for b in p.tabs[ti].bindings.get(o).into_iter().flatten().filter(|b| b.path.contains(&a[4])) { println!("{b:?}"); }
}
