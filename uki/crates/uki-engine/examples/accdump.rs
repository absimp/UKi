//! Print a pack's accessory attach points and mounts: accdump <pack> [family]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("base root id {:?}, children {}", engine.pack().base.id, engine.pack().base.children.len());
    for f in &engine.pack().accessories {
        if a.get(2).is_some_and(|x| x != &f.name) { continue; }
        println!("{} copy_id={} default attach {} depth {}", f.name, f.copy_id, f.default_attach, f.default_depth);
        println!("  family sliders: {:?}", f.sliders.iter().map(|s| (&s.name, s.default, s.range)).collect::<Vec<_>>());
        for ap in &f.attach {
            for (i, sd) in ap.sides.iter().enumerate() {
                println!("  a{} side{}: {:?}", ap.value, i, sd.sliders.iter().map(|s| (&s.name, s.default, s.keys.len())).collect::<Vec<_>>());
            }
        }
        for ap in &f.attach {
            for m in &ap.mounts {
                println!("  a{} d{} s{} parent={:?} below={:?} follow={:?} t={:?} edits={}", ap.value, m.depth, m.side, m.parent, m.below, m.follow, m.transform.0, m.edits.len());
            }
        }
    }
}
