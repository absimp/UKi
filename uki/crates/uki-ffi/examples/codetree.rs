//! Rig paths of an imported Kisekae code that contain a filter: `codetree <pack> <code file> <filter>`
use uki::{character, import_code, Handle};

fn walk(n: &uki_format::RigNode, path: &str, filter: &str) {
    if path.contains(filter) {
        println!("{path} visible={} frame={}", n.props.visible, n.props.frame);
    }
    for c in &n.children {
        walk(c, &format!("{path}/{}", c.id), filter);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let h = Handle::new(uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let code = std::fs::read_to_string(&a[2]).unwrap();
    let js: serde_json::Value = serde_json::from_str(&import_code(&h, code.trim()).unwrap()).unwrap();
    let tree = h.engine.build(&character(&h.engine, &js));
    walk(&tree, &tree.id, &a[3]);
}
