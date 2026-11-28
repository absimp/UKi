//! Print the built rig's node paths that contain a filter string: tree <pack> <filter> Tab=option ...
use uki_engine::Engine;
use uki_format::RigNode;

#[allow(dead_code)]
#[path = "render.rs"]
mod render;

fn walk(n: &RigNode, path: &str, filter: &str) {
    if path.contains(filter) {
        println!("{path} visible={} mask={:?} is_mask={} cd={} t={:?} f={} tint={:?}", n.props.visible, n.props.mask, n.props.is_mask, n.props.clip_depth, n.props.transform.0, n.props.frame, n.props.tint.map(|t| [t.mult[0], t.mult[1], t.mult[2], t.mult[3], t.add[0], t.add[1], t.add[2], t.add[3]]));
        // UKI_TREE_SPRITE=1: the piece's sprite index too (for spritedump), on a line of its own
        if std::env::var_os("UKI_TREE_SPRITE").is_some() {
            println!("  sprite {:?}", n.sprite);
        }
    }
    for c in &n.children {
        walk(c, &if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) }, filter);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    // same arguments as render: colours and settings change the tree too
    // @<file>: the arguments one per line (long characters overflow the command line)
    let args: Vec<String> = match a.get(3).and_then(|x| x.strip_prefix('@')) {
        Some(f) => std::fs::read_to_string(f).unwrap().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        None => a[3..].to_vec(),
    };
    let (ch, _, _) = render::character(&engine, &args);
    let tree = engine.build(&ch);
    walk(&tree, &tree.id, &a[2]);
}
