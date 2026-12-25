//! partcheck <pack> <tab> <option> [slot]: the editor's part check (frame exported through SVG and written back) on
//! the default character wearing the option; every part, or one.
//! partcheck <pack> --all [tab]: every option of every tab (or one tab); prints "N/M" progress lines and, per item
//! whose worst part changes more than 40 px (the editor's lock limit), that part; a summary at the end.
use uki_engine::{Engine, RenderOptions};
use uki_format::Pack;

/// (part, frame, pixels off) for every part of an item, or the write-back error
fn check(pack: &Pack, e: &Engine, ti: usize, o: u32, only: Option<&str>, tree_dbg: bool) -> Vec<(String, u16, Result<usize, String>)> {
    let mut ch = e.default_character();
    ch.options.insert(pack.tabs[ti].name.clone(), o);
    ch.worn.insert(pack.tabs[ti].name.clone(), true);
    let tree = e.build(&ch);
    let opt = RenderOptions { scale: 0.5, padding: 0, threads: 2, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 300, height: 240, x: 150.0, y: 220.0 }) };
    let mut base_pic = None;
    let mut out = Vec::new();
    for s in uki_items::item_slots(pack, ti, o) {
        if only.is_some_and(|x| x != s.path) { continue; }
        let Some(f) = uki_engine::shown_frame(&tree, &s.path) else { continue };
        let Ok(pieces) = uki_items::frame_pieces_shown(pack, ti, o, &s.path, f, tree.find(&s.path)) else { continue };
        if tree_dbg { for p in &pieces { println!("piece {} shape {}", p.0, p.1); } }
        let mut work = pack.clone();
        if tree_dbg { std::fs::write("../_work/partsweep/g22.svg", e.pieces_svg(&pieces)).unwrap(); }
        let back = match uki_items::import_slot_art(&mut work, "check.svg", e.pieces_svg(&pieces).as_bytes()) {
            Ok(b) => b,
            Err(x) => { out.push((s.path.clone(), f, Err(x))); continue; }
        };
        if tree_dbg { for b in &back { println!("back {} {}", b.0, b.1); } }
        let key = uki_items::slot_key(pack, ti, o, &s.path, tree.find(&s.path));
        let mut art = uki_items::SlotArtMap::new();
        art.entry(key).or_default().insert(f, back);
        if let Err(x) = uki_items::put_slots_item(&mut work, ti, o, &art, false, Some(o)) { out.push((s.path.clone(), f, Err(x))); continue; }
        let e2 = Engine::new(work);
        if tree_dbg {
            for (lab, en) in [("before", e), ("after", &e2)] {
                let t = en.build(&ch);
                if let Some(n) = t.find(&s.path) {
                    println!("{lab}: sprite {:?} frame {}", n.sprite, n.props.frame);
                    fn show(n: &uki_format::RigNode, ind: usize) {
                        for c in &n.children {
                            println!("{:ind$}{} {:?} depth {} clip {} blend {:?} vis {} tint {:?}", "", c.id, c.kind, c.depth, c.props.clip_depth, c.props.blend, c.props.visible, c.props.tint.map(|t| t.add));
                            show(c, ind + 2);
                        }
                    }
                    show(n, 2);
                }
            }
        }
        let x = base_pic.get_or_insert_with(|| e.render(&ch, &opt));
        let y = e2.render(&ch, &opt);
        let off = x.rgba.chunks_exact(4).zip(y.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
        out.push((s.path.clone(), f, Ok(off)));
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e = Engine::new(pack.clone());
    let find = |n: &str| pack.tabs.iter().position(|t| t.name == n || pack.names.tabs.get(&t.name).map(|x| x.as_str()) == Some(n)).unwrap();
    if a[2] == "--all" {
        let tabs: Vec<usize> = match a.get(3) { Some(t) => vec![find(t)], None => (0..pack.tabs.len()).collect() };
        let items: Vec<(usize, u32)> = tabs.iter().flat_map(|&ti| (0..pack.tabs[ti].options.len() as u32).map(move |o| (ti, o))).collect();
        let (mut bad, mut errs) = (0, 0);
        for (k, &(ti, o)) in items.iter().enumerate() {
            let name = pack.names.tabs.get(&pack.tabs[ti].name).cloned().unwrap_or(pack.tabs[ti].name.clone());
            let r = check(&pack, &e, ti, o, None, false);
            if let Some((p, f, x)) = r.iter().find(|x| x.2.is_err()) {
                errs += 1;
                println!("ERROR {name} {o} {p} frame {f}: {:?}", x);
            } else if let Some((p, f, Ok(off))) = r.iter().filter(|x| matches!(x.2, Ok(v) if v > 40)).max_by_key(|x| *x.2.as_ref().unwrap()) {
                bad += 1;
                println!("OFF {off} {name} {o} {p} frame {f}");
            }
            if k % 10 == 9 || k + 1 == items.len() { println!("{}/{} items, {bad} off, {errs} errors", k + 1, items.len()); }
        }
        return;
    }
    let ti = find(&a[2]);
    let o: u32 = a[3].parse().unwrap();
    for (p, f, r) in check(&pack, &e, ti, o, a.get(4).map(|s| s.as_str()), std::env::var("UKI_TREE").is_ok()) {
        println!("{p} frame {f}: {r:?}");
    }
}
