//! bindingdump <pack> <tab> [option]: an option's colour bindings (path, slot, source, shade, expression) and
//! whether each path is in the default character's tree.
use uki_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = pack.tabs.iter().find(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).unwrap().clone();
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    let opt: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(ch.options.get(&t.name).copied().unwrap_or(t.default) as usize);
    ch.options.insert(t.name.clone(), opt as u32);
    ch.worn.insert(t.name.clone(), true);
    if let Some(p) = &t.part_of { ch.worn.insert(p.clone(), true); }
    let tree = e.build(&ch);
    println!("{} option {opt} part_of {:?}", t.name, t.part_of);
    for b in t.bindings.get(opt).into_iter().flatten() {
        println!("  slot {} src {:?} shade {:?} expr {:?} shifted {} in tree {} : {}", b.slot, b.source, b.shade, b.slot_expr, b.shifted, tree.find(&b.path).is_some_and(|n| n.props.visible), b.path);
    }
}
