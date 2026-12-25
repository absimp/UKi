//! tabops <pack> <tab> <option>: the option's edits (op kind, path, sprite/frame): what an item changes
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let ops = &p.tabs[ti].options[a[3].parse::<usize>().unwrap()];
    if let Ok(k) = std::env::var("UKI_BIND") {
        let o = a[3].parse::<usize>().unwrap();
        for b in p.tabs[ti].bindings.get(o).into_iter().flatten().filter(|b| b.path.contains(&k)) { println!("bind {} slot {} expr {:?} shade {:?} source {:?}", b.path, b.slot, b.slot_expr, b.shade, b.source); }
        println!("defaults {:?}", p.tabs[ti].default_colors.get(o));
        return;
    }
    for op in ops {
        match op {
            uki_format::Op::Set { path, props, keep } => println!("set {path} frame {} vis {} keep {:08b} tint {:?}", props.frame, props.visible, keep, props.tint.map(|t| (t.mult, t.add))),
            uki_format::Op::Replace { path, node } => println!("replace {path} sprite {:?} kids {}", node.sprite, node.children.len()),
            uki_format::Op::Children { path, list } => println!("children {path} {}", list.len()),
            uki_format::Op::Reorder { path, .. } => println!("reorder {path}"),
        }
    }
}
// (bindings) UKI_BIND=<substring>: the option's colour bindings whose path holds it, and its default colours
#[allow(dead_code)]
fn _unused() {}
