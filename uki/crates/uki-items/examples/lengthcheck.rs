//! lengthcheck <pack> <tab> <length tab> <slot> [option...]: a part drawn by another symbol per length (a shirt's body). For
//! every item (or those given) and every symbol the lengths show: the art written back unchanged must change nothing at
//! any length (20 half-size pixels allowed: thin lines drawn as one shape); moved and with one new piece, it must change the lengths showing that symbol, no other
//! length, and nothing with another item on; the new piece must follow the item's colour. Prints what fails.
use std::collections::BTreeMap;
use uki_engine::{CanvasSpec, Character, Engine, RenderOptions};
use uki_format::{Affine, PackHeader};
use uki_items::{load_stack, AddOn};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let find = |n: &str| base.tabs.iter().position(|t| t.name == n || base.names.tabs.get(&t.name).map(|s| s.as_str()) == Some(n)).unwrap();
    let (ti, li) = (find(&a[2]), find(&a[3]));
    let (tab, len) = (base.tabs[ti].name.clone(), base.tabs[li].name.clone());
    let name = base.names.tabs.get(&tab).cloned().unwrap_or(tab.clone());
    let slot = &a[4];
    let given: Vec<u32> = a[5..].iter().map(|x| x.parse().unwrap()).collect();
    let options: Vec<u32> = if given.is_empty() { (0..base.tabs[ti].options.len() as u32).collect() } else { given };
    let e0 = Engine::new(base.clone());
    let opt = RenderOptions { scale: 0.5, padding: 0, threads: 1, focus: None, canvas: Some(CanvasSpec { width: 300, height: 240, x: 150.0, y: 220.0 }) };
    let (mut checked, mut bad) = (0, 0);
    uki_engine::with_supersample(1, || for &o in &options {
        if !uki_items::item_slots(&base, ti, o).iter().any(|s| s.path == *slot) { continue; }
        let wear = |o: u32, l: u32| -> Character {
            let mut c = e0.default_character();
            // (the other tops over it off; an undershirt stays, it can show the same symbol)
            for t in ["Seihuku", "Vest", "Ysyatu"] {
                c.worn.insert(base.tabs[find(t)].name.clone(), false);
            }
            c.options.insert(tab.clone(), o);
            c.worn.insert(tab.clone(), true);
            c.options.insert(len.clone(), l);
            c
        };
        // key -> the lengths showing it
        let mut keys: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for l in 0..base.tabs[li].options.len() as u32 {
            let tree = e0.build(&wear(o, l));
            if uki_engine::shown_frame(&tree, slot).is_none() { continue; }
            if std::env::var_os("UKI_CLIPS").is_some() && (l < 5 || l > 32) {
                let mut p = slot.clone();
                let mut line = Vec::new();
                for _ in 0..4 {
                    if let Some(n) = tree.find(&p) { line.push(format!("{:?}f{}", n.sprite, n.props.frame)); }
                    p.truncate(p.rfind('/').unwrap());
                }
                println!("  length {l}: {}", line.join(" < "));
            }
            keys.entry(uki_items::slot_key(&base, ti, o, slot, tree.find(slot))).or_default().push(l);
        }
        let plain = keys.keys().filter(|k| !k.contains('@')).count();
        println!("{name}/{o}: {:?}", keys.iter().map(|(k, v)| format!("{}:{}", k.rsplit('/').next().unwrap(), v.len())).collect::<Vec<_>>());
        if plain > 1 { println!("  BAD {plain} plain keys"); bad += 1; }
        // one length per key is drawn; the others show the same symbol
        let firsts: Vec<(&String, u32)> = keys.iter().map(|(k, v)| (k, v[0])).collect();
        for (key, l) in &firsts {
            checked += 1;
            let c = wear(o, *l);
            let tree = e0.build(&c);
            let f = uki_engine::shown_frame(&tree, slot).unwrap();
            let same: Vec<_> = match uki_items::frame_pieces_shown(&base, ti, o, slot, f, tree.find(slot)) { Ok(p) => p, Err(e) => { println!("  BAD {key}: {e}"); bad += 1; continue } };
            let stack = |svg: String| {
                let mut files = BTreeMap::new();
                files.insert("p.svg".to_string(), svg.into_bytes());
                files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "kk:{name}/{o}", "based_on": "kk:{name}/{o}", "slots": {{ "{key}": {{ "{f}": "p.svg" }} }} }} ] }}"#).into_bytes());
                let add = AddOn { header: PackHeader { id: "lc".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
                let (pack, rep) = load_stack(base.clone(), vec![add], None);
                if !rep.errors.is_empty() { println!("  errors {:?}", rep.errors); }
                Engine::new(pack)
            };
            let diff = |x: &Engine, cx: &Character, y: &Engine, cy: &Character| {
                let (p, q) = (x.render(cx, &opt), y.render(cy, &opt));
                p.rgba.chunks_exact(4).zip(q.rgba.chunks_exact(4)).filter(|(p, q)| (p[3] > 0 || q[3] > 0) && (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count()
            };
            let e1 = stack(e0.pieces_svg(&same));
            let mut fail = |t: String| { println!("  BAD {key} length {l}: {t}"); bad += 1; };
            for (_, m) in &firsts {
                let n = diff(&e0, &wear(o, *m), &e1, &wear(o, *m));
                let n = if n <= 20 { 0 } else { n };
                if let (true, Ok(d)) = (n > 0, std::env::var("UKI_SHOTS")) {
                    let o4 = RenderOptions { scale: 2.0, canvas: Some(CanvasSpec { width: 1200, height: 960, x: 600.0, y: 880.0 }), threads: 1, padding: 0, focus: None };
                    std::fs::write(format!("{d}/same_{o}_{l}_{m}.png"), e1.render(&wear(o, *m), &o4).to_png()).unwrap();
                    std::fs::write(format!("{d}/same_{o}_{l}_{m}_was.png"), e0.render(&wear(o, *m), &o4).to_png()).unwrap();
                }
                if n > 0 { fail(format!("written back unchanged, {n} px differ at length {m}")); }
            }
            if std::env::var_os("UKI_CLIPS").is_some() {
                println!("  {key} f{f}: {:?}", same.iter().map(|x| (&x.0, x.1, base.shapes[x.1 as usize].bounds(), x.3.is_some())).collect::<Vec<_>>());
                for e in [&e0, &e1] {
                    let t = e.build(&c);
                    fn show(n: &uki_format::RigNode, d: usize) { println!("    {}{} d{} clip{} {} {:?} tint {:?}", "  ".repeat(d), n.id, n.depth, n.props.clip_depth, if n.props.visible { "" } else { "hidden" }, n.sprite, n.props.tint.map(|t| (t.mult, t.add))); if d < 3 { for c in &n.children { show(c, d + 1); } } }
                    show(t.find(slot).unwrap(), 0);
                }
            }
            let mut moved = same.clone();
            for x in moved.iter_mut() { x.2 = x.2.then(&Affine([1.0, 0.0, 0.0, 1.0, 16.0, 0.0])); }
            let mut extra = moved[0].clone();
            // (in a colour the drawing's first piece does not have)
            let k = if base.piece_roles.item_slot(&same[0].0).is_some_and(|x| x.0 == 1) { 0usize } else { 1 };
            extra.0 = format!("fill{}-new", k + 1);
            extra.2 = extra.2.then(&Affine([1.0, 0.0, 0.0, 1.0, -24.0, 0.0]));
            moved.push(extra);
            let e2 = stack(e0.pieces_svg(&moved));
            // a drawing the character does not show there (all of it hidden or covered: a dress's own body over it):
            // blank, does the picture change?
            let covered = diff(&e0, &c, &stack(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#.into()), &c) == 0;
            if covered { println!("  {key} length {l}: nothing of it shows"); }
            if let Ok(d) = std::env::var("UKI_SHOTS") { std::fs::write(format!("{d}/len_{o}_{l}.png"), e2.render(&c, &opt).to_png()).unwrap(); std::fs::write(format!("{d}/len_{o}_{l}_was.png"), e0.render(&c, &opt).to_png()).unwrap(); }
            for (_, m) in &firsts {
                // (the new piece loud: under a dress part little else of the body shows)
                let mut c = wear(o, *m);
                c.colors.insert(tab.clone(), (0..3).map(|i| Some(if i == k { uki_format::art::Rgba(0, 255, 0, 255) } else { uki_format::art::Rgba(200, 40, 40, 255) })).collect());
                let n = diff(&e0, &c, &e2, &c);
                if let (true, Ok(d)) = (n > 0 && m != l, std::env::var("UKI_SHOTS")) {
                    let o4 = RenderOptions { scale: 2.0, canvas: Some(CanvasSpec { width: 1200, height: 960, x: 600.0, y: 880.0 }), threads: 1, padding: 0, focus: None };
                    std::fs::write(format!("{d}/same_{o}_{l}_{m}.png"), e2.render(&c, &o4).to_png()).unwrap();
                    std::fs::write(format!("{d}/same_{o}_{l}_{m}_was.png"), e0.render(&c, &o4).to_png()).unwrap();
                }
                if (n > 0) != (m == l && !covered) { fail(format!("moved, {n} px differ at length {m}")); }
            }
            let other = options.iter().copied().find(|x| *x != o).unwrap_or(if o == 0 { 1 } else { 0 });
            let n = diff(&e0, &wear(other, *l), &e2, &wear(other, *l));
            if n > 0 { fail(format!("{n} px differ with item {other} on")); }
            let mut col = c.clone();
            let mut cs = vec![None; 3];
            cs[k] = Some(uki_format::art::Rgba(0, 255, 0, 255));
            col.colors.insert(tab.clone(), cs);
            let tree = e2.build(&col);
            let t = tree.find(&format!("{slot}/color{k}_new")).and_then(|n| n.props.tint);
            if !t.is_some_and(|t| t.add[0] == 0.0 && t.add[1] == 255.0) {
                fail(format!("new piece does not take its colour: {t:?} among {:?}", tree.find(slot).map(|n| n.children.iter().map(|c| c.id.clone()).collect::<Vec<_>>())));
            }
        }
    });
    println!("{checked} drawings checked, {bad} failures");
}
