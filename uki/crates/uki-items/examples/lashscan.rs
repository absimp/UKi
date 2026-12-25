//! lashscan <pack> <tab> <holder path> <child id>: the symbols a clip's frames give a child, and what the tab's options and
//! variants do to that child (which are recorded flat, which pick a frame).
use uki_format::{Op, SlotArt};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let h = p.base.find(&a[3]).expect("holder");
    let d = &p.sprites[h.sprite.expect("clip") as usize];
    println!("holder {} frames {} base frame {}", d.name, d.frames.len(), h.props.frame);
    for (i, f) in d.frames.iter().enumerate() {
        let s: Vec<String> = f.iter().filter(|s| s.id == a[4]).map(|s| match s.art {
            SlotArt::Sprite(i) => format!("{}#{i} ({} frames) at {:?}", p.sprites[i as usize].name, p.sprites[i as usize].frames.len(), s.transform.0),
            _ => "shape".into(),
        }).collect();
        println!("  frame {}: {s:?}", i + 1);
    }
    let t = p.tabs.iter().find(|t| t.name == a[2]).expect("tab");
    let line = |ops: &[Op]| ops.iter().filter(|o| match o {
        Op::Set { path, .. } | Op::Replace { path, .. } | Op::Children { path, .. } | Op::Reorder { path, .. } => path.contains(&format!("/{}", a[4])),
    }).map(|o| match o {
        Op::Set { path, props, keep } => format!("set {path} f{} vis {} keep {keep:b}", props.frame, props.visible),
        Op::Replace { path, node } => format!("replace {path} sprite {:?} f{}", node.sprite, node.props.frame),
        Op::Children { path, list } => format!("children {path} {}", list.len()),
        Op::Reorder { path, .. } => format!("reorder {path}"),
    }).collect::<Vec<_>>();
    println!("default {} worn {} options {} show {:?}", t.default, t.worn, t.options.len(), line(&t.show));
    for (i, o) in t.options.iter().enumerate() {
        println!("  option {i}: {:?}", line(o));
    }
    println!("{} variants", t.variants.len());
    for v in &t.variants {
        println!("  when {}={}: options {:?}; first {:?}", v.when_tab, v.when_option, v.options.iter().map(|x| x.0).collect::<Vec<_>>(), v.options.first().map(|x| line(&x.1)));
    }
}
