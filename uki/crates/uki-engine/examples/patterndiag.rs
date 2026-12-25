//! patterndiag <pack> [tab] [slot]: the pieces an item colours with one slot, as a pattern sees them: each piece's
//! art (fills / strokes, paint) and its sibling pieces, to see where line art sits relative to the coloured fill.
use uki_engine::{Engine, PatternUse};
use uki_format::{Node, Paint};
fn dump(g: &uki_format::Group, depth: usize) {
    for n in &g.children {
        match n {
            Node::Shape { path, paint, stroke } => {
                let p = match paint { Paint::Solid(c) => format!("solid {:02X}{:02X}{:02X}{:02X}", c.0, c.1, c.2, c.3), Paint::Image { .. } => "image".into(), _ => "gradient".into() };
                println!("{:w$}shape path {path} {p} {}", "", stroke.as_ref().map(|s| format!("stroke {}", s.width)).unwrap_or("fill".into()), w = depth * 2);
            }
            Node::Group(c) => {
                println!("{:w$}group recolor {:?} blend {:?} clip {:?}", "", c.recolor, c.blend, c.clip, w = depth * 2);
                dump(c, depth + 1);
            }
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    // a stand-in tile: one existing shape, small
    pack.stack.patterns.push(uki_format::PatternDef { id: "diag".into(), label: "diag".into(), width: 20.0, height: 20.0, pieces: vec![("color1_0".into(), 1301, uki_format::Affine::scale(0.05, 0.05))] });
    let want = a.get(2).cloned().unwrap_or("Skirt".into());
    let tab = pack.tabs.iter().find(|t| t.name == want || pack.names.tabs.get(&t.name) == Some(&want)).unwrap().name.clone();
    let slot: u8 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(0);
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    ch.patterns.push(PatternUse { tab: tab.clone(), slot, pattern: "diag".into(), scale: 1.0, angle: 0.0, x: 0.0, y: 0.0, ..Default::default() });
    let t = e.pack().tabs.iter().find(|x| x.name == tab).unwrap();
    let opt = ch.options.get(&tab).copied().unwrap_or(t.default);
    let tree = e.build(&ch);
    for b in t.bindings.get(opt as usize).into_iter().flatten().filter(|b| b.slot == slot && b.shade.is_none() && b.source.is_none() && b.slot_expr.is_none()) {
        let Some(n) = tree.find(&b.path) else { println!("{}: not in tree", b.path); continue };
        println!("== {} visible {} kind {:?}", b.path, n.props.visible, std::mem::discriminant(&n.kind));
        let parent = b.path.rsplit_once('/').map(|x| x.0).unwrap_or("");
        if let Some(p) = tree.find(parent) {
            println!("   siblings: {:?}", p.children.iter().map(|c| c.id.as_str()).collect::<Vec<_>>());
            if std::env::var("SIBS").is_ok() {
                for c in &p.children {
                    println!("   -- {} depth {} visible {} mask {:?} is_mask {} blend {:?} tint {:?}", c.id, c.depth, c.props.visible, c.props.mask, c.props.is_mask, c.props.blend, c.props.tint.map(|t| t.add));
                    if let uki_format::NodeKind::Shape(s) = c.kind { if let Some(r) = e.shape(s) { dump(&r.art().root, 4); } }
                }
            }
        }
        fn shapes(n: &uki_format::RigNode, e: &Engine, d: usize) {
            if let uki_format::NodeKind::Shape(s) = n.kind {
                println!("   {:w$}{} shape {s}", "", n.id, w = d * 2);
                if let Some(r) = e.shape(s) { dump(&r.art().root, d + 3); }
            }
            for c in &n.children { shapes(c, e, d + 1); }
        }
        shapes(n, &e, 0);
    }
}
