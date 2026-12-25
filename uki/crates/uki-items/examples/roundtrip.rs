//! roundtrip <pack> [tab]: for each tab's kinds, the source item's shown frame of every part exported as SVG and read
//! back (what the asset editor does on any edit), then the picture compared with the original. Prints the worst.
use std::collections::BTreeMap;
use uki_engine::{Engine, RenderOptions};
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e0 = Engine::new(base.clone());
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    let mut rows = Vec::new();
    for (ti, t) in base.tabs.iter().enumerate() {
        if a.len() > 2 && t.name != a[2] && base.names.tabs.get(&t.name) != Some(&a[2]) { continue; }
        let tpl = uki_items::template(&base, ti);
        let name0 = base.names.tabs.get(&t.name).cloned().unwrap_or(t.name.clone());
        // UKI_OPT=n: that option only (any tab's), not the template kinds' sources
        let forced: Option<u32> = std::env::var("UKI_OPT").ok().and_then(|x| x.parse().ok());
        let srcs: Vec<u32> = match forced { Some(o) if (o as usize) < t.options.len() => vec![o], Some(_) => vec![], None => tpl.kinds.iter().take(3).map(|k| k.source).collect() };
        for o in srcs {
            let mut ch = e0.default_character();
            ch.options.insert(t.name.clone(), o);
            ch.worn.insert(t.name.clone(), true);
            // UKI_POSE="Tab=option,...": other settings (a leg pose brings its own symbols of socks and shoes)
            for kv in std::env::var("UKI_POSE").unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
                let (k, v) = kv.split_once('=').unwrap();
                let k = base.tabs.iter().find(|t| t.name == k || base.names.tabs.get(&t.name).map(|x| x.as_str()) == Some(k)).map_or(k.to_string(), |t| t.name.clone());
                ch.options.insert(k, v.parse().unwrap());
            }
            let tree = e0.build(&ch);
            let mut files = BTreeMap::new();
            let mut slots = Vec::new();
            // UKI_PART=n or n,m,...: those parts only
            let only: Option<Vec<usize>> = std::env::var("UKI_PART").ok().map(|x| x.split(',').filter_map(|k| k.parse().ok()).collect());
            for (n, s) in uki_items::item_slots(&base, ti, o).iter().enumerate() {
                if only.as_ref().is_some_and(|k| !k.contains(&n)) { continue; }
                if only.is_some() { eprintln!("{name0} {o} part {n}: {}", s.path); }
                let f = uki_engine::shown_frame(&tree, &s.path).unwrap_or(1);
                let Ok(mut p) = uki_items::frame_pieces_shown(&base, ti, o, &s.path, f, tree.find(&s.path)) else { continue };
                // UKI_DROP=1: every part loses its first piece (the picture must change: edits reach it)
                match std::env::var("UKI_DROP").as_deref() { Ok("all") => p.clear(), Ok("shift") => p.iter_mut().for_each(|x| { x.2 = x.2.then(&uki_format::art::Affine([1.0, 0.0, 0.0, 1.0, 6.0, 6.0])); }), Ok(_) if !p.is_empty() => { p.remove(0); } _ => {} }
                files.insert(format!("p{n}.svg"), e0.pieces_svg(&p).into_bytes());
                slots.push(format!("\"{}\": {{ \"{f}\": \"p{n}.svg\" }}", uki_items::slot_key(&base, ti, o, &s.path, tree.find(&s.path))));
            }
            if slots.is_empty() { continue; }
            let name = base.names.tabs.get(&t.name).cloned().unwrap_or(t.name.clone());
            files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "kk:{name}/{o}", "based_on": "kk:{name}/{o}", "slots": {{ {} }} }} ] }}"#, slots.join(", ")).into_bytes());
            let add = AddOn { header: PackHeader { id: "rt".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
            let (pack, rep) = load_stack(base.clone(), vec![add], None);
            if !rep.errors.is_empty() { rows.push((usize::MAX, format!("{} {o}: {:?}", name, rep.errors))); continue; }
            let e1 = Engine::new(pack);
            if let Ok(tp) = std::env::var("UKI_TREE") {
                for (lab, e) in [("before", &e0), ("after", &e1)] {
                    let t = e.build(&ch);
                    if let Some(n) = t.find(&tp) {
                        println!("{lab}: sprite {:?} frame {} mask {:?} vis {}", n.sprite, n.props.frame, n.props.mask, n.props.visible);
                        for c in &n.children { println!("  {} {:?} depth {} clip {} mask {:?} vis {} tint {:?} kids {}", c.id, c.kind, c.depth, c.props.clip_depth, c.props.mask, c.props.visible, c.props.tint.map(|t| t.add), c.children.len()); }
                    }
                }
            }
            // UKI_TREEDIFF=1: built nodes whose sprite, frame, visibility, tint or child count differ after the save
            if std::env::var("UKI_TREEDIFF").is_ok() {
                fn walk(a: &uki_format::pack::RigNode, b: &uki_format::RigNode, path: &str, n: &mut usize) {
                    let (pa, pb) = (&a.props, &b.props);
                    if a.sprite != b.sprite || pa.frame != pb.frame || pa.visible != pb.visible || pa.tint.map(|t| t.add) != pb.tint.map(|t| t.add) || pa.transform.0 != pb.transform.0 || a.children.len() != b.children.len() {
                        *n += 1;
                        if *n <= 40 { println!("diff {path}: sprite {:?}/{:?} frame {}/{} vis {}/{} kids {}/{}", a.sprite, b.sprite, pa.frame, pb.frame, pa.visible, pb.visible, a.children.len(), b.children.len()); }
                    }
                    for c in &a.children {
                        if let Some(d) = b.children.iter().find(|d| d.id == c.id && d.depth == c.depth) { walk(c, d, &format!("{path}/{}", c.id), n); }
                    }
                }
                let mut n = 0;
                walk(&e0.build(&ch), &e1.build(&ch), "", &mut n);
                println!("{n} nodes differ");
            }
            let (x, y) = (e0.render(&ch, &opt), e1.render(&ch, &opt));
            let off = x.rgba.chunks_exact(4).zip(y.rgba.chunks_exact(4)).filter(|(p, q)| (p[3] > 0 || q[3] > 0) && (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
            if let Ok(d) = std::env::var("UKI_SHOTS") {
                if off > std::env::var("UKI_SHOT_MIN").ok().and_then(|x| x.parse().ok()).unwrap_or(150) {
                    std::fs::write(format!("{d}/rt_{name}_{o}_a.png"), x.to_png()).unwrap();
                    std::fs::write(format!("{d}/rt_{name}_{o}_b.png"), y.to_png()).unwrap();
                }
            }
            rows.push((off, format!("{name} {o} ({} parts)", slots.len())));
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    let bad = rows.iter().filter(|r| r.0 > 150).count();
    println!("{} items, {} off by more than 150 px", rows.len(), bad);
    for (off, n) in rows.iter().take(if std::env::var("UKI_ALL").is_ok() { usize::MAX } else { 40 }) { println!("{off:>7} {n}"); }
}
