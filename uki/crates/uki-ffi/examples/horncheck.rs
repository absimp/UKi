//! horncheck <pack> <svg>: a copy of Horns 2 with the right horn's frame replaced by an SVG, stacked fresh and by
//! restack: which pieces each horn part shows (frame_svg ids) and whether the picture changes.
use uki_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let svg = std::fs::read_to_string(&a[2]).unwrap();
    let p0 = "chara/head/Horn/Horn0/Horn/Horn";
    let p1 = "chara/head/Horn/Horn1/Horn/Horn";
    let both = std::env::var("BOTH").is_ok();
    let slots = if both { format!(r#"{{ "{p0}": {{ "1": "a.svg" }}, "{p1}": {{ "1": "b.svg" }} }}"#) } else { format!(r#"{{ "{p0}": {{ "1": "a.svg" }} }}"#) };
    let src: u32 = std::env::var("SRC").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let p0 = std::env::var("P0").unwrap_or(p0.to_string());
    let p0 = p0.as_str();
    let bundle = serde_json::json!({ "pack": { "id": "me.test", "version": "1", "needs": ["kk"] }, "files": {
        "items.json": format!(r#"{{ "add": [ {{ "id": "item1", "label": "copy", "based_on": "kk:Horns/{src}", "slots": {slots} }} ] }}"#).replace("{src}", &src.to_string()),
        "a.svg": svg.clone(), "b.svg": svg } });
    let req = serde_json::json!({ "packs": [bundle] }).to_string();
    for how in ["fresh", "restack"] {
        let mut h = uki::Handle::new(Engine::new(base.clone()));
        let rep = if how == "fresh" { uki::add_packs(&mut h, &req).unwrap() } else { uki::restack(&mut h, r#"{"packs": []}"#).unwrap(); uki::restack(&mut h, &req).unwrap() };
        let r: serde_json::Value = serde_json::from_str(&rep).unwrap();
        let o = r["items"].as_array().unwrap().iter().find(|i| i["id"] == "me.test:item1").map(|i| i["option"].as_u64().unwrap()).unwrap();
        let st = &h.engine.pack().stack;
        println!("{how}: rule_as {:?}", st.rule_as.iter().filter(|x| x.0 == "Horn").collect::<Vec<_>>());
        println!("{how}: sprite_swaps {:?} swap_paths {:?}", st.sprite_swaps.iter().filter(|x| x.0 == "Horn").collect::<Vec<_>>(), st.swap_paths.iter().filter(|x| x.0 == "Horn").collect::<Vec<_>>());
        let t = h.engine.pack().tabs.iter().find(|t| t.name == "Horn").unwrap();
        println!("{how}: option {o} ops {}: {:?}", t.options[o as usize].len(), t.options[o as usize].iter().map(|op| format!("{op:?}").chars().take(90).collect::<String>()).collect::<Vec<_>>());
        println!("{how}: source ops {}: {:?}", t.options[src as usize].len(), t.options[src as usize].iter().map(|op| format!("{op:?}").chars().take(90).collect::<String>()).collect::<Vec<_>>());
        println!("{how}: option ops equal the source's: {}", t.options[o as usize] == t.options[src as usize]);
        {
            let mut c = h.engine.default_character(); c.options.insert("Horn".into(), o as u32); c.worn.insert("Horn".into(), true);
            let tree = h.engine.build(&c);
            for p in ["chara/head/Horn", "chara/head/Horn/Horn0", "chara/head/Horn/Horn0/Horn", "chara/head/Horn/Horn0/Horn/Horn"] {
                match tree.find(p) { Some(n) => println!("  built {p}: sprite {:?} frame {} children {:?}", n.sprite, n.props.frame, n.children.iter().map(|k| format!("{}:{:?}", k.id, k.kind)).collect::<Vec<_>>()), None => println!("  built {p}: MISSING") }
            }
        }
        for sp in [5949usize, 11308] {
            if let Some(d) = h.engine.pack().sprites.get(sp) {
                let fr: Vec<String> = d.frames.iter().map(|fr| fr.iter().map(|x| format!("{}={:?}", x.id, x.art)).collect::<Vec<_>>().join(",")).collect();
                println!("  sprite {sp} {} frames {}: {:?}", d.name, fr.len(), fr.iter().take(6).collect::<Vec<_>>());
            }
        }
        for oo in [0usize, 1, 2, 3] {
            for op in &t.options[oo] { if let uki_format::Op::Children { list, .. } = op { for c in list { if let uki_format::ChildRef::New(n) = c {
                let d = n.sprite.and_then(|i| h.engine.pack().sprites.get(i as usize));
                let sub: Vec<String> = d.map(|d| d.frames.iter().map(|fr| fr.iter().map(|x| format!("{}={:?}", x.id, x.art)).collect::<Vec<_>>().join(",")).collect()).unwrap_or_default();
                let rec: Vec<String> = n.children.iter().map(|k| format!("{}:{:?}", k.id, k.sprite)).collect();
                println!("  option {oo} {}: frame {} sprite {:?} recorded {:?} clip frames {}: {:?}", n.id, n.props.frame, n.sprite, rec, sub.len(), sub.iter().take(4).collect::<Vec<_>>());
            } } } }
        }
        // the node at the slot in the option's tree: its kind, sprite and children
        fn find<'a>(n: &'a uki_format::RigNode, path: &[&str]) -> Option<&'a uki_format::RigNode> { if path.is_empty() { return Some(n); } n.children.iter().find(|c| c.id == path[0]).and_then(|c| find(c, &path[1..])) }
        for (label, oo) in [("copy", o as usize), ("source", src as usize)] {
            for op in &t.options[oo] {
                if let uki_format::Op::Children { list, .. } = op {
                    for c in list { if let uki_format::ChildRef::New(n) = c {
                        fn walk(n: &uki_format::RigNode, p: String, out: &mut Vec<String>) { if n.sprite.is_some() { out.push(format!("{p}={:?}", n.sprite)); } for k in &n.children { walk(k, format!("{p}/{}", k.id), out); } }
                        let mut out = Vec::new(); walk(n, n.id.clone(), &mut out);
                        println!("{how} {label}: clips {out:?}");
                    } }
                }
            }
        }
        for op in &t.options[o as usize] {
            if let uki_format::Op::Children { list, .. } = op {
                for c in list { if let uki_format::ChildRef::New(n) = c {
                    let node = find(n, &["Horn", "Horn"]);
                    println!("{how}: {} -> Horn/Horn: {:?}", n.id, node.map(|x| (format!("{:?}", x.kind), x.sprite, x.children.iter().map(|k| format!("{}:{:?}:{:?}", k.id, k.kind, k.sprite)).collect::<Vec<_>>())));
                } }
            }
        }
        for p in [p0, p1] {
            let q = serde_json::json!({ "op": "frame_svg", "tab": "Horns", "option": o, "slot": p, "frame": 1, "character": { "options": { "Horns": o }, "worn": { "Horns": true } } });
            let f: serde_json::Value = serde_json::from_str(&uki::asset(&mut h, &q.to_string()).unwrap()).unwrap();
            let ids: Vec<&str> = f["svg"].as_str().unwrap().match_indices("<g id=\"").map(|(i, _)| { let t = &f["svg"].as_str().unwrap()[i + 7..]; &t[..t.find('"').unwrap()] }).collect();
            let q0 = serde_json::json!({ "op": "frame_svg", "tab": "Horns", "option": src, "slot": p, "frame": 1, "character": { "options": { "Horns": src }, "worn": { "Horns": true } } });
            let f0: serde_json::Value = serde_json::from_str(&uki::asset(&mut h, &q0.to_string()).unwrap()).unwrap();
            let paths = f["svg"].as_str().unwrap().matches("<path").count();
            let opt = uki_engine::RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 300, height: 300, x: 150.0, y: 280.0 }) };
            let pic = |oo: u64| { let mut c = h.engine.default_character(); c.options.insert("Horn".into(), oo as u32); c.worn.insert("Horn".into(), true); h.engine.render(&c, &opt).rgba };
            let diff = pic(o).iter().zip(pic(src as u64).iter()).filter(|(a, b)| (**a as i32 - **b as i32).abs() > 30).count();
            println!("{how:>8} picture differs from the source in {diff} values");
            println!("{how:>8} option {o} {}: {ids:?} paths {paths} same as original: {}", p.split('/').nth(3).unwrap(), f["svg"] == f0["svg"]);
        }
    }
}
