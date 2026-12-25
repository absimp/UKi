//! framedbg <pack> <tab> <option>: each slot's path, whether the built tree has it, its frame, and the rule inputs
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2]).unwrap();
    let o: u32 = a[3].parse().unwrap();
    let slots = uki_items::item_slots(&p, ti, o);
    let e = uki_engine::Engine::new(p);
    let mut ch = e.default_character();
    ch.options.insert(a[2].clone(), o);
    let t = e.build(&ch);
    for s in &slots {
        let n = t.find(&s.path);
        println!("{} frames {} in tree {} frame {:?}", s.path, s.frames, n.is_some(), n.map(|n| n.props.frame));
    }
    let paths: Vec<String> = slots.iter().map(|s| s.path.clone()).collect();
    let t0 = std::time::Instant::now();
    let more: Vec<String> = e.pack().sliders.iter().map(|s| s.name.clone()).collect();
    let tabs = e.frame_poses(&ch, &paths, &more, &[a[2].clone()], 2500, &[]);
    println!("frame_poses {:?}: {:?}", t0.elapsed(), tabs.iter().map(|t| t.keys().copied().collect::<Vec<_>>()).collect::<Vec<_>>());
    // rules naming these paths
    for r in e.pack().option_sets.iter().filter(|r| slots.iter().any(|s| s.path.starts_with(r.path.split('*').next().unwrap_or("")) && r.path.len() > 8)).take(12) {
        println!("rule stage {} path {} field {} tab {} expr {:?}", r.stage, r.path, r.field, r.tab, r.expr.as_deref().map(|x| &x[..x.len().min(90)]));
    }
}
