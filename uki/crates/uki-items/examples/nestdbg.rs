//! nestdbg <pack> <tab> <option>: write each part back alone (its shown art), report which writes fail
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = base.tabs.iter().position(|t| t.name == a[2] || base.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o: u32 = a[3].parse().unwrap();
    let slots = uki_items::item_slots(&base, ti, o);
    for s in &slots {
        let pieces = uki_items::frame_pieces(&base, ti, o, &s.path, 1).unwrap();
        println!("part {} frames {} pieces {:?}", s.path, s.frames, pieces.iter().map(|x| (&x.0, x.1, base.shapes[x.1 as usize].bounds())).collect::<Vec<_>>());
    }
    for (i, s) in slots.iter().enumerate() {
        let mut p = base.clone();
        let pieces = uki_items::frame_pieces(&p, ti, o, &s.path, 1).unwrap();
        let mut art = uki_items::SlotArtMap::new();
        art.entry(s.path.clone()).or_insert_with(BTreeMap::new).insert(1, pieces.iter().map(|(n, sh, m, _)| (n.clone(), *sh, *m)).collect());
        let r = uki_items::put_slots_item(&mut p, ti, o, &art, false, None);
        println!("{i} {} frames {} -> {:?}", s.path.split("SeihukuMune/").last().unwrap(), s.frames, r.err());
    }
    let e = uki_engine::Engine::new(base.clone());
    let mut ch = e.default_character();
    ch.options.insert(base.tabs[ti].name.clone(), o);
    ch.worn.insert(base.tabs[ti].name.clone(), true);
    let tree = e.build(&ch);
    for shown in [false, true] {
        let mut p = base.clone();
        let mut art = uki_items::SlotArtMap::new();
        for s in &slots {
            let f = if shown { uki_engine::shown_frame(&tree, &s.path).unwrap_or(1) } else { 1 };
            let pieces = uki_items::frame_pieces(&p, ti, o, &s.path, f).unwrap();
            art.entry(s.path.clone()).or_insert_with(BTreeMap::new).insert(f, pieces.iter().map(|(n, sh, m, _)| (n.clone(), *sh, *m)).collect());
        }
        println!("all at once (shown frames {shown}): {:?}", uki_items::put_slots_item(&mut p, ti, o, &art, false, None).err());
    }
}
// (all parts at once: see main2)
