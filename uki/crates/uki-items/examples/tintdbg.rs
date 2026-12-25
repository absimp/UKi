//! tintdbg <pack> <tab> <option> <path>: the tints of a part's pieces: recorded vs the built character's
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let tab = p.tabs[ti].name.clone();
    let o: u32 = a[3].parse().unwrap();
    let e = uki_engine::Engine::new(p.clone());
    let mut ch = e.default_character();
    ch.options.insert(tab.clone(), o);
    ch.worn.insert(tab.clone(), true);
    let t = e.build(&ch);
    let n = t.find(&a[4]).unwrap();
    fn tree(n: &uki_format::RigNode, d: usize) { println!("{}{} sprite {:?} frame {}", "  ".repeat(d), n.id, n.sprite, n.props.frame); for c in &n.children { tree(c, d + 1); } }
    if std::env::var("TREE").is_ok() { tree(n, 0); }
    println!("built frame {} sprite {:?} children:", n.props.frame, n.sprite);
    for c in &n.children { println!("  {} tint {:?}", c.id, c.props.tint.map(|t| (t.mult, t.add))); }
    let f = uki_engine::shown_frame(&t, &a[4]).unwrap_or(1);
    for (lab, b) in [("recorded", None), ("shown", Some(n))] {
        println!("{lab} pieces at frame {f}:");
        for (id, _, _, tt) in uki_items::frame_pieces_shown(&p, ti, o, &a[4], f, b).unwrap() { println!("  {id} {:?}", tt.map(|t| t.add)); }
    }
}
