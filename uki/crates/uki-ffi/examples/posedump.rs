//! posedump <pack> <tab> <option> <slot> <out dir>: the pose versions of an item's pose part (op `pose_symbols`):
//! per pose its key, frame, the frame's art (`<n>.svg`) and the character showing it (`<n>.json`, `<n>.png`), plus
//! `list.json`. For drawing a new item's art per pose from the shapes the source item has.
use uki_engine::{Engine, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let (tab, o, slot, out) = (&a[2], a[3].parse::<u32>().unwrap(), &a[4], std::path::Path::new(&a[5]));
    std::fs::create_dir_all(out).unwrap();
    let inputs: Vec<String> = base.sliders.iter().map(|x| base.names.sliders.get(&x.name).cloned().unwrap_or(x.name.clone()))
        .chain(base.tabs.iter().map(|x| base.names.tabs.get(&x.name).cloned().unwrap_or(x.name.clone()))).collect();
    let e = Engine::new(base.clone());
    let mut h = uki::Handle::new(Engine::new(base));
    let req = serde_json::json!({ "op": "pose_symbols", "character": { "options": { tab: o }, "worn": { tab: true } }, "tab": tab, "option": o,
        "slot": slot, "inputs": inputs, "skip": [tab], "budget": 2500 });
    let r: serde_json::Value = serde_json::from_str(&uki::asset(&mut h, &req.to_string()).unwrap()).unwrap();
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 760, x: 300.0, y: 700.0 }) };
    let mut list = Vec::new();
    for (n, v) in r.as_array().unwrap().iter().enumerate() {
        std::fs::write(out.join(format!("{n}.svg")), v["svg"].as_str().unwrap()).unwrap();
        std::fs::write(out.join(format!("{n}.json")), v["character"].to_string()).unwrap();
        let c = uki::character(&e, &v["character"]);
        std::fs::write(out.join(format!("{n}.png")), e.render(&c, &opt).to_png()).unwrap();
        list.push(serde_json::json!({ "n": n, "key": v["key"], "frame": v["frame"] }));
        println!("{n}: {} frame {}", v["key"].as_str().unwrap(), v["frame"]);
    }
    std::fs::write(out.join("list.json"), serde_json::to_string_pretty(&list).unwrap()).unwrap();
}
