//! zonevis <pack> <tab> <option>: which of a rule-only tab's zones the built character shows
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let e = uki_engine::Engine::new(p.clone());
    let mut ch = e.default_character();
    ch.options.insert(p.tabs[ti].name.clone(), a[3].parse().unwrap());
    ch.worn.insert(p.tabs[ti].name.clone(), true);
    let t = e.build(&ch);
    let z = uki_items::zone_paths(&p, ti);
    let on: Vec<&String> = z.iter().filter(|x| t.find(x).is_some_and(|n| n.props.visible)).collect();
    println!("{} of {} shown", on.len(), z.len());
}
