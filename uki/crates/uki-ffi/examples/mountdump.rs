//! mountdump <pack> <family>: each attach point's mounts (depth, side, parent, the sibling it goes above, transform).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let f = e.pack().accessories.iter().find(|f| f.name == a[2]).expect("no such family");
    for s in &f.sliders { println!("slider {} default {} range {}", s.name, s.default, s.range); }
    for p in &f.attach { for m in &p.mounts { println!("{} depth {} side {} {} above {:?} follow {:?} {:?} edits {}", p.value, m.depth, m.side, m.parent, m.below, m.follow, m.transform, m.edits.len()); } }
}
