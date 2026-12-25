//! settingscan <pack>: tabs not worn in the base whose first item is drawn from `show`: per setting value, what `show`
//! draws that the value's edits for that item do not mention, though the same value of the tab's other items does
//! (they hide or change it there: headphones on the neck are not on the head too).
use uki_format::Op;
fn paths(ops: &[Op]) -> Vec<(String, String)> {
    ops.iter().map(|o| match o {
        Op::Set { path, props, .. } => (path.clone(), format!("set vis {} f{}", props.visible, props.frame)),
        Op::Replace { path, node } => (path.clone(), format!("replace vis {}", node.props.visible)),
        Op::Children { path, list } => (path.clone(), format!("children {}", list.len())),
        Op::Reorder { path, .. } => (path.clone(), "reorder".into()),
    }).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    for t in p.tabs.iter().filter(|t| !t.worn && !t.show.is_empty()) {
        let d = t.default as usize;
        for s in &t.settings {
            for v in &s.values {
                let mine = v.options.get(d).map(|o| paths(o)).unwrap_or_default();
                let others: Vec<Vec<(String, String)>> = v.options.iter().enumerate().filter(|(i, o)| *i != d && !o.is_empty()).map(|(_, o)| paths(o)).collect();
                let show = paths(&t.show);
                let miss: Vec<_> = show.iter().filter(|(x, _)| !mine.iter().any(|m| m.0 == *x) && others.iter().any(|o| o.iter().any(|m| m.0 == *x))).map(|x| x.0.clone()).collect();
                if !miss.is_empty() || a.get(2) == Some(&t.name) {
                    println!("{} {}={} (of {} items, {} others edited): missing {miss:?}", t.name, s.field, v.value, v.options.len(), others.len());
                }
                if a.get(2) == Some(&t.name) {
                    println!("  show {show:?}\n  mine {mine:?}\n  other {:?}", others.first());
                }
            }
        }
    }
}
