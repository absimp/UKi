//! clipkinds <pack> <tab> <node path> <piece>...: over every option of a tab, the clip an option puts at a node: per frame, which of
//! the named pieces (a prefix: `mask` = mask0, mask1...) it shows and which art they are (equal art = equal number).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = p.tabs.iter().find(|t| t.name == a[2]).unwrap();
    let mut kinds: Vec<String> = Vec::new();
    fn art(p: &uki_format::Pack, s: &uki_format::SlotArt, m: &uki_format::Affine) -> String {
        match s {
            uki_format::SlotArt::Shape(i) => format!("{:?} {:?}", m.0.map(|v| (v * 100.0).round()), p.shapes[*i as usize]),
            uki_format::SlotArt::Sprite(i) => p.sprites[*i as usize].frames.first().into_iter().flatten().map(|f| art(p, &f.art, &f.transform.then(m))).collect::<Vec<_>>().join("+"),
            uki_format::SlotArt::Empty => "-".into(),
        }
    }
    let mut rows: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (o, ops) in t.options.iter().enumerate() {
        let ops = if o as u32 == t.default && !t.show.is_empty() { &t.show } else { ops };
        let mut tree = p.base.clone();
        for op in ops { uki_format::apply_op_in(&mut tree, op, &p.sprites); }
        let Some(d) = tree.find(&a[3]).and_then(|n| n.sprite).map(|i| &p.sprites[i as usize]) else { println!("option {o}: no clip"); continue };
        for (f, fr) in d.frames.iter().enumerate() {
            let mut row = Vec::new();
            for s in fr.iter().filter(|s| a[4..].iter().any(|x| s.id.starts_with(x.as_str()))) {
                let k = art(&p, &s.art, &s.transform);
                let i = kinds.iter().position(|x| *x == k).unwrap_or_else(|| { kinds.push(k); kinds.len() - 1 });
                row.push(format!("{}=#{i}", s.id));
            }
            rows.entry(row.join(" ")).or_default().push(format!("{o}:{}", f + 1));
        }
    }
    println!("{} kinds of art", kinds.len());
    for (k, v) in &rows { println!("{k}  x{}  {}", v.len(), v.iter().take(6).cloned().collect::<Vec<_>>().join(" ")); }
}
