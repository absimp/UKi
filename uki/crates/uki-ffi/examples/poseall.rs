//! poseall <pack> <tab> <option> <slot>: the asset editor's "use in every pose": the pose versions of a pose part
//! (`pose_symbols`), this pose's art fitted onto each, saved as an override; prints per pose the key, frame and how
//! many pixels change in a character showing it (each must change: the copy shows)
use uki_engine::{Engine, RenderOptions};
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut h = uki::Handle::new(Engine::new(base.clone()));
    let (tab, o, slot) = (&a[2], a[3].parse::<u32>().unwrap(), &a[4]);
    // every slider then tab (the editor passes its menu's, pose pages first)
    let inputs: Vec<String> = base.sliders.iter().map(|x| base.names.sliders.get(&x.name).cloned().unwrap_or(x.name.clone()))
        .chain(base.tabs.iter().map(|x| base.names.tabs.get(&x.name).cloned().unwrap_or(x.name.clone()))).collect();
    let req = serde_json::json!({ "op": "pose_symbols", "character": { "options": { tab: o }, "worn": { tab: true } }, "tab": tab, "option": o, "slot": slot,
        "inputs": inputs, "skip": [tab], "budget": 1500 });
    let t0 = std::time::Instant::now();
    let r: serde_json::Value = serde_json::from_str(&uki::asset(&mut h, &req.to_string()).unwrap()).unwrap();
    let list = r.as_array().unwrap();
    println!("{} pose versions in {:.1} s", list.len(), t0.elapsed().as_secs_f32());
    let bx = |t: &str| -> Vec<f32> { let i = t.find("viewBox=\"").unwrap() + 9; t[i..i + t[i..].find('"').unwrap()].split(' ').map(|x| x.parse().unwrap()).collect() };
    let src = list[0]["svg"].as_str().unwrap();
    let from = bx(src);
    let inner = &src[src.find('>').unwrap() + 1..src.rfind("</svg>").unwrap()];
    let mut files = std::collections::BTreeMap::new();
    let mut slots = Vec::new();
    for (n, v) in list.iter().enumerate().skip(1) {
        let to = bx(v["svg"].as_str().unwrap());
        let k = if std::env::var("POSEALL_SHRINK").is_ok() { 0.5 } else { 1.0 };
        let (sx, sy) = (to[2] / from[2] * k, to[3] / from[3] * k);
        let (tx, ty) = (to[0] - from[0] * sx, to[1] - from[1] * sy);
        let text = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"{} {} {} {}\"><g transform=\"matrix({sx} 0 0 {sy} {tx} {ty})\">{inner}</g></svg>", to[0], to[1], to[2], to[3]);
        files.insert(format!("p{n}.svg"), text.into_bytes());
        slots.push(format!("\"{}\": {{ \"{}\": \"p{n}.svg\" }}", v["key"].as_str().unwrap(), v["frame"]));
    }
    let name = base.names.tabs.get(tab).cloned().unwrap_or(tab.clone());
    files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "kk:{name}/{o}", "based_on": "kk:{name}/{o}", "slots": {{ {} }} }} ] }}"#, slots.join(", ")).into_bytes());
    let add = AddOn { header: PackHeader { id: "pa".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, rep) = load_stack(base.clone(), vec![add], None);
    if !rep.errors.is_empty() { println!("errors {:?}", rep.errors); }
    let (e0, e1) = (Engine::new(base), Engine::new(pack));
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    for (n, v) in list.iter().enumerate() {
        let c = uki::character(&e0, &v["character"]);
        let (x, y) = (e0.render(&c, &opt), e1.render(&c, &opt));
        if let Ok(d) = std::env::var("UKI_SHOTS") { std::fs::write(format!("{d}/pa_{n}.png"), y.to_png()).unwrap(); }
        let off = x.rgba.chunks_exact(4).zip(y.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
        println!("{} frame {}: {off} px changed{}", v["key"].as_str().unwrap(), v["frame"], if n == 0 { " (the source pose: 0 expected)" } else { "" });
    }
}
