//! posesweep <pack> <tab> <option> [filter]: every value of every slider, number input and tab (one at a time, the
//! item worn), and what the item's art nodes show: each distinct (path, sprite, frame) under a node whose id contains
//! the filter, with the first input value showing it. A check of the asset editor's pose search (what it misses).
use uki_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e = Engine::new(base.clone());
    let public = &a[2];
    let tab = base.names.tabs.iter().find(|(_, p)| *p == public).map(|(i, _)| i.clone()).unwrap_or(public.clone());
    let o: u32 = a[3].parse().unwrap();
    let filter = a.get(4).cloned().unwrap_or("Kutu".into());
    let mut ch = e.default_character();
    ch.options.insert(tab.clone(), o);
    ch.worn.insert(tab.clone(), true);
    fn walk(n: &uki_format::RigNode, p: &str, inside: bool, f: &str, out: &mut Vec<(String, Option<u32>, u16)>) {
        let inside = inside || n.id.contains(f);
        if inside && n.sprite.is_some() {
            out.push((p.to_string(), n.sprite, n.props.frame));
        }
        for k in &n.children {
            walk(k, &format!("{p}/{}", k.id), inside, f, out);
        }
    }
    let shows = |c: &uki_engine::Character| { let t = e.build(c); let mut v = Vec::new(); walk(&t, &t.id, false, &filter, &mut v); v };
    let mut seen: std::collections::BTreeMap<(String, Option<u32>, u16), String> = Default::default();
    for s in shows(&ch) { seen.entry(s).or_insert("start".into()); }
    let mut inputs: Vec<(String, bool, i32)> = base.sliders.iter().map(|s| (s.name.clone(), false, s.range)).collect();
    inputs.extend(base.inputs.iter().map(|s| (s.name.clone(), false, s.range)));
    inputs.extend(base.tabs.iter().filter(|t| t.name != tab).map(|t| (t.name.clone(), true, t.options.len() as i32 - 1)));
    let t0 = std::time::Instant::now();
    let mut builds = 0;
    for (n, is_tab, r) in &inputs {
        for v in 0..=*r {
            let mut c = ch.clone();
            if *is_tab { c.options.insert(n.clone(), v as u32); c.worn.insert(n.clone(), true); } else { c.sliders.insert(n.clone(), v); }
            builds += 1;
            for s in shows(&c) {
                let pn = base.names.sliders.get(n).or(base.names.tabs.get(n)).cloned().unwrap_or(n.clone());
                seen.entry(s).or_insert(format!("{pn}={v}"));
            }
        }
    }
    println!("{builds} builds in {:.1} s", t0.elapsed().as_secs_f32());
    for ((p, sp, f), how) in &seen {
        println!("{p} sprite {sp:?} frame {f}  <- {how}");
    }
}
