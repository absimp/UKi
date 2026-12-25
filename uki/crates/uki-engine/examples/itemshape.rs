//! What one item is made of: itemshape <pack> <tab> <option>... : per edit, the path, kind, and for sprite nodes
//! the sprite's frame count (states the item carries); plus which rules (option_sets) name the tab.
use uki_format::{NodeKind, Op, RigNode};
fn count(n: &RigNode, sprites: &mut Vec<u32>, shapes: &mut usize) {
    if let Some(s) = n.sprite { sprites.push(s); }
    if matches!(n.kind, NodeKind::Shape(_)) { *shapes += 1; }
    for c in &n.children { count(c, sprites, shapes); }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = p.tabs.iter().find(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).expect("tab");
    println!("tab {} ({}) options {} slots {} settings {:?} variants {}", t.name, p.names.tabs.get(&t.name).cloned().unwrap_or_default(), t.options.len(), t.color_slots,
        t.settings.iter().map(|s| (&s.field, s.values.len())).collect::<Vec<_>>(), t.variants.len());
    for o in &a[3..] {
        let o: usize = o.parse().unwrap();
        println!("-- option {o}: {} edits, {} bindings, hide {}", t.options[o].len(), t.bindings.get(o).map_or(0, |b| b.len()), t.hide.get(o).map_or(0, |h| h.len()));
        for op in &t.options[o] {
            match op {
                Op::Set { path, props, .. } => println!("   set {path} frame {} visible {}", props.frame, props.visible),
                Op::Replace { path, node } => {
                    let (mut s, mut sh) = (Vec::new(), 0);
                    count(node, &mut s, &mut sh);
                    let fr: Vec<usize> = s.iter().map(|&i| p.sprites[i as usize].frames.len()).collect();
                    println!("   replace {path}: {sh} shapes, sprites with frames {fr:?}");
                }
                Op::Children { path, list } => {
                    println!("   children {path}: {}", list.len());
                    for c in list {
                        match c {
                            uki_format::ChildRef::Keep(id) => println!("      keep {id}"),
                            uki_format::ChildRef::New(n) => {
                                let (mut s, mut sh) = (Vec::new(), 0);
                                count(n, &mut s, &mut sh);
                                let fr: Vec<(String, usize)> = s.iter().map(|&i| (p.sprites[i as usize].name.clone(), p.sprites[i as usize].frames.len())).collect();
                                println!("      new {}: {sh} shapes, {} sprites {:?}", n.id, s.len(), &fr[..fr.len().min(6)]);
                            }
                        }
                    }
                }
                Op::Reorder { path, ids } => println!("   reorder {path}: {}", ids.len()),
            }
        }
    }
    let n = p.option_sets.iter().filter(|r| format!("{r:?}").contains(&format!("\"{}\"", t.name))).count();
    println!("rules naming the tab: {n}");
}
