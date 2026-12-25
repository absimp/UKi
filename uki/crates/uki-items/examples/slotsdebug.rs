//! slotsdebug <pack> <tab> <option>: an option's edits as a tree (ids, sprites, children) and the slots found.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = pack.tabs.iter().position(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o: u32 = a[3].parse().unwrap();
    fn pr(n: &uki_format::RigNode, d: usize, pack: &uki_format::Pack) {
        let sp = n.sprite.and_then(|s| pack.sprites.get(s as usize)).map(|s| format!("sprite '{}' {} frames, slots f1 {:?}", s.name, s.frames.len(), s.frames.first().map(|f| f.iter().map(|x| (x.id.clone(), format!("{:?}", x.art))).collect::<Vec<_>>()))).unwrap_or_default();
        println!("{:w$}{} {:?} {}", "", n.id, n.kind, sp, w = d * 2);
        for c in &n.children { pr(c, d + 1, pack); }
    }
    for op in &pack.tabs[ti].options[o as usize] {
        match op {
            uki_format::Op::Children { path, list } => { println!("Children {path}"); for c in list { if let uki_format::ChildRef::New(n) = c { pr(n, 1, &pack); } } }
            uki_format::Op::Replace { path, node } => { println!("Replace {path}"); pr(node, 1, &pack); }
            uki_format::Op::Set { path, props, keep } => println!("Set {path} frame {} visible {} keep {keep}", props.frame, props.visible),
            _ => {}
        }
    }
    println!("slots: {:?}", uki_items::item_slots(&pack, ti, o).iter().map(|s| (&s.path, s.frames)).collect::<Vec<_>>());
}
