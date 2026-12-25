//! scratchdbg <pack> <tab> <source>: a new scratch item shaped on `source` (nothing drawn): how many pieces each of its
//! parts holds per frame (expected: none), read plain and as the built character shows it
use std::collections::BTreeMap;
use uki_engine::Engine;
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), format!(r#"{{ "add": [ {{ "id": "n", "based_on": "kk:{}/{}", "scratch": true, "slots": {{}} }} ] }}"#, a[2], a[3]).into_bytes());
    let add = AddOn { header: PackHeader { id: "t".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, rep) = load_stack(base, vec![add], None);
    println!("errors {:?}", rep.errors);
    let ti = pack.tabs.iter().position(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o = pack.tabs[ti].options.len() as u32 - 1;
    for op in &pack.tabs[ti].options[o as usize] { println!("op {}", format!("{op:?}").chars().take(160).collect::<String>()); }
    let e = Engine::new(pack.clone());
    let mut ch = e.default_character();
    ch.options.insert(pack.tabs[ti].name.clone(), o);
    ch.worn.insert(pack.tabs[ti].name.clone(), true);
    let tree = e.build(&ch);
    for s in uki_items::item_slots(&pack, ti, o) {
        let plain: Vec<usize> = (1..=s.frames.min(4) as u16).map(|f| uki_items::frame_pieces(&pack, ti, o, &s.path, f).map_or(usize::MAX, |p| p.len())).collect();
        let f = uki_engine::shown_frame(&tree, &s.path).unwrap_or(1);
        let shown = uki_items::frame_pieces_shown(&pack, ti, o, &s.path, f, tree.find(&s.path)).map(|p| p.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
        println!("{} x{}: plain frames 1-4 {:?}; shown frame {f}: {:?}; built children {:?}", s.path, s.frames, plain, shown, tree.find(&s.path).map(|n| n.children.iter().map(|c| c.id.clone()).collect::<Vec<_>>()));
    }
}
