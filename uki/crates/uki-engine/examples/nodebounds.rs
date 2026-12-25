//! nodebounds <pack> <path>: world bounds (character space) of each child of a node in the default character, its
//! visibility aside.
use uki_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let mut ch = e.default_character();
    // OPTS="EyeOption=16" SLIDERS="EyeOption4Frame=20" (internal names)
    for (var, into) in [("OPTS", 0), ("SLIDERS", 1)] {
        for kv in std::env::var(var).unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            if into == 0 { ch.options.insert(k.into(), v.parse().unwrap()); } else { ch.sliders.insert(k.into(), v.parse().unwrap()); }
        }
    }
    let tree = e.build(&ch);
    let n = tree.find(&a[2]).unwrap();
    if std::env::var("DEEP").is_ok() {
        fn pr(n: &uki_format::RigNode, d: usize) { println!("{:w$}{} vis {} frame {} tint {:?} mask {:?} tf {:?}", "", n.id, n.props.visible, n.props.frame, n.props.tint.map(|t| (t.mult, t.add)), n.props.mask, n.props.transform.0, w = d * 2); for c in &n.children { pr(c, d + 1); } }
        pr(n, 0);
        return;
    }
    for c in &n.children {
        let p = format!("{}/{}", a[2], c.id);
        let (b, vis) = e.node_bounds_debug(&tree, &p);
        println!("{:<14} visible {:<5} clip {:<3} frame {:<3} {:?}", c.id, vis, c.props.clip_depth, c.props.frame, b.map(|v| v.round()));
    }
}
