//! treelevels <pack> <path> [depth]: the default character's tree below a path, a few levels deep (id, visible,
//! sprite, clip layers).
use uki_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let tree = e.build(&e.default_character());
    let depth: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(2);
    fn walk(n: &uki_format::RigNode, d: usize, max: usize) {
        for c in &n.children {
            if !c.props.visible { continue; }
            println!("{:w$}{} {}{}", "", c.id, c.sprite.map(|s| format!("sprite {s} frame {}", c.props.frame)).unwrap_or_default(), if c.props.clip_depth > 0 { " CLIP" } else { "" }, w = d * 2);
            if d + 1 < max { walk(c, d + 1, max); }
        }
    }
    walk(tree.find(&a[2]).unwrap(), 0, depth);
}
