//! spritedbg <pack> <tab> <option> <path>: the node in the option's edits, its sprite frames' slots (first 3 frames)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o: usize = a[3].parse().unwrap();
    let e = uki_engine::Engine::new(p.clone());
    let mut ch = e.default_character();
    ch.options.insert(p.tabs[ti].name.clone(), o as u32);
    ch.worn.insert(p.tabs[ti].name.clone(), true);
    let t = e.build(&ch);
    let n = t.find(&a[4]).unwrap();
    println!("built: frame {} sprite {:?} children {:?}", n.props.frame, n.sprite, n.children.iter().map(|c| (&c.id, c.props.visible, c.props.clip_depth, c.props.mask.clone(), c.sprite)).collect::<Vec<_>>());
    if let Some(s) = n.sprite { let d = &p.sprites[s as usize]; for (i, f) in d.frames.iter().enumerate().take(3) { println!("frame {}: {:?}", i + 1, f.iter().map(|x| (&x.id, x.clip_depth, x.depth, format!("{:?}", x.art))).collect::<Vec<_>>()); } }
}
