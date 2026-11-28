fn main() {
    for p in std::env::args().skip(1) {
        let m = uki_swf::Movie::load_file(std::path::Path::new(&p)).unwrap();
        let mut ids: Vec<_> = m.morph_made.iter().copied().collect();
        ids.sort();
        println!("{p}: {} morph shapes in use", ids.len());
        for id in ids.iter().take(400) {
            if let Some(uki_swf::Character::Shape(s)) = m.characters.get(id) {
                let fills: usize = s.layers.iter().map(|l| l.fills.len()).sum();
                let segs: usize = s.layers.iter().flat_map(|l| l.fills.iter()).map(|f| f.path.len()).sum();
                let c: Vec<_> = s.layers.iter().flat_map(|l| l.fills.iter()).map(|f| format!("{:?}", f.fill)).collect(); println!("  {id}: {:?} bounds {:?} fills {fills} segs {segs}", c.first(), s.bounds);
            }
        }
    }
}
