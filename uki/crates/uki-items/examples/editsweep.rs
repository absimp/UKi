//! editsweep <pack> [tab | from:N]: every item of every tab: does it list parts, and does each part read and write back?
//! Prints per tab: items with no parts, parts that fail to read, parts that fail to write (first errors).
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let only = a.get(2).filter(|o| !o.starts_with("from:"));
    let from: usize = a.get(2).and_then(|o| o.strip_prefix("from:")).and_then(|n| n.parse().ok()).unwrap_or(1);
    for (ti, t) in base.tabs.iter().enumerate() {
        if ti + 1 < from { continue; }
        println!("tab {}/{}", ti + 1, base.tabs.len());
        let name = base.names.tabs.get(&t.name).cloned().unwrap_or(t.name.clone());
        if only.is_some_and(|o| o != &t.name && o != &name) || t.options.len() < 2 { continue; }
        let (mut empty, mut rd, mut wr, mut n) = (vec![], vec![], vec![], 0);
        for o in 0..t.options.len() as u32 {
            let slots = uki_items::item_slots(&base, ti, o);
            if slots.is_empty() { empty.push(o); continue; }
            for s in &slots {
                n += 1;
                match uki_items::frame_pieces(&base, ti, o, &s.path, 1) {
                    Err(e) => rd.push(format!("{o} {e}")),
                    Ok(pieces) => {
                        let mut p = base.clone();
                        let mut art = uki_items::SlotArtMap::new();
                        art.entry(s.path.clone()).or_insert_with(BTreeMap::new).insert(1, pieces.iter().map(|(n, sh, m, _)| (n.clone(), *sh, *m)).collect());
                        if let Err(e) = uki_items::put_slots_item(&mut p, ti, o, &art, false, None) { wr.push(format!("{o} {e}")); }
                    }
                }
            }
        }
        println!("{name} ({}): {} items, {n} parts; empty {:?}; read fails {}; write fails {}", t.name, t.options.len(), empty, rd.len(), wr.len());
        for e in rd.iter().take(3) { println!("   read  {e}"); }
        for e in wr.iter().take(3) { println!("   write {e}"); }
    }
}
