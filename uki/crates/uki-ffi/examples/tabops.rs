//! tabops <pack> <tab> [option]: a tab's structure for looking at item data: options, default, variants (when, options),
//! and one option's edits (op, path, depth-limited nodes) and colour bindings.
fn node(n: &uki_format::RigNode, d: usize) {
    println!("{}{} {:?} sprite {:?} frame {} kids {}", "  ".repeat(d + 2), n.id, n.kind, n.sprite, n.props.frame, n.children.len());
    if d < 2 { for c in &n.children { node(c, d + 1); } }
}
fn ops(list: &[uki_format::Op]) {
    for op in list {
        match op {
            uki_format::Op::Replace { path, node: n } => { println!("  replace {path}"); node(n, 0); }
            uki_format::Op::Children { path, list } => { println!("  children {path}"); for c in list { match c { uki_format::ChildRef::Keep(k) => println!("    keep {k}"), uki_format::ChildRef::New(n) => node(n, 0) } } }
            uki_format::Op::Set { path, props, keep } => println!("  set {path} keep {keep:b} frame {} visible {}", props.frame, props.visible),
            uki_format::Op::Reorder { path, ids } => println!("  reorder {path} {ids:?}"),
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("tabs: {}", p.tabs.iter().enumerate().map(|(i, t)| format!("{i}:{}", t.name)).collect::<Vec<_>>().join(" "));
    let Some(t) = p.tabs.iter().find(|t| t.name == a[2]) else { println!("no tab {}", a[2]); return };
    println!("{}: {} options, default {}, worn {}, part_of {:?}, show {}, variants {:?}", t.name, t.options.len(), t.default, t.worn, t.part_of, t.show.len(), t.variants.iter().map(|v| (v.when_tab.clone(), v.when_option, v.options.len(), v.bindings.len())).take(12).collect::<Vec<_>>());
    if let Some(o) = a.get(3).and_then(|x| x.parse::<usize>().ok()) {
        ops(&t.options[o]);
        for b in t.bindings.get(o).into_iter().flatten() { println!("  bind {} slot {} shade {:?} source {:?}", b.path, b.slot, b.shade, b.source); }
        for r in p.option_sets.iter().filter(|r| r.tab == t.name) { println!("  rule {} {} {:?}", r.path, r.field, r.expr); }
    }
}
