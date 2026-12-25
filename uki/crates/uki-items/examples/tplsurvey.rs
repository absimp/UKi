//! tplsurvey <pack> <tab>: each option's slots (name x frames), to see how alike a tab's items are
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2]).unwrap();
    let mut shapes: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for o in 0..p.tabs[ti].options.len() as u32 {
        let s: Vec<String> = uki_items::item_slots(&p, ti, o).iter().map(|s| format!("{}x{}", s.path.rsplit('/').next().unwrap(), s.frames)).collect();
        shapes.entry(s.join(" ")).or_default().push(o as usize);
    }
    for (k, v) in shapes { println!("{:3} items {v:?}: {k}", v.len()); }
}
