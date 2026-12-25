//! framediff2 <pack> <tab> <option>: sprite frames that differ between the bare character and the one wearing the item
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = p.tabs.iter().find(|t| t.name == a[2] || t.label == a[2] || p.names.tabs.get(&t.name).map(|s| s.as_str()) == Some(a[2].as_str())).unwrap().name.clone();
    let e = uki_engine::Engine::new(p.clone());
    let mut ch = e.default_character();
    for t in &p.tabs { ch.worn.insert(t.name.clone(), false); }
    let t1 = e.build(&ch);
    ch.options.insert(t.clone(), a[3].parse().unwrap());
    ch.worn.insert(t, true);
    let t2 = e.build(&ch);
    fn walk(n: &uki_format::RigNode, path: &str, other: &uki_format::RigNode) {
        if n.sprite.is_some() {
            if let Some(o) = other.find(path.trim_start_matches('/')) {
                if o.props.frame != n.props.frame { println!("{path}: bare {} worn {} (sprite {:?} vs {:?})", n.props.frame, o.props.frame, n.sprite, o.sprite); }
            }
        }
        for c in &n.children { walk(c, &format!("{path}/{}", c.id), other); }
    }
    walk(&t1, "", &t2);
}
