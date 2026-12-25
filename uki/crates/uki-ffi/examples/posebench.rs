//! posebench <pack>: the asset editor's pose search (`frame_poses`) on the multi-frame parts of a few items: frames
//! found and time per part, and totals (to check a faster search finds the same frames).
use uki_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut h = uki::Handle::new(Engine::new(base.clone()));
    let inputs: Vec<String> = base.sliders.iter().map(|x| base.names.sliders.get(&x.name).cloned().unwrap_or(x.name.clone()))
        .chain(base.tabs.iter().map(|x| base.names.tabs.get(&x.name).cloned().unwrap_or(x.name.clone()))).collect();
    let (mut found, mut total_ms) = (0usize, 0f64);
    for (tab, o) in [("Skirt", 4u32), ("Skirt", 8), ("Jacket", 1), ("Shirt", 2), ("Socks", 3), ("Hair", 2), ("Pants", 1)] {
        let req = serde_json::json!({ "op": "item_slots", "tab": tab, "option": o });
        let Ok(r) = uki::asset(&mut h, &req.to_string()) else { println!("{tab} {o}: no item"); continue };
        let slots: serde_json::Value = serde_json::from_str(&r).unwrap();
        for s in slots.as_array().unwrap().iter().filter(|s| s["frames"].as_u64().unwrap_or(1) > 1).take(4) {
            let path = s["path"].as_str().unwrap();
            let req = serde_json::json!({ "op": "frame_poses", "character": { "options": { tab: o }, "worn": { tab: true } }, "paths": [path],
                "inputs": inputs, "skip": [tab], "budget": 2000, "frames": [s["frames"]] });
            let t0 = std::time::Instant::now();
            let r: serde_json::Value = serde_json::from_str(&uki::asset(&mut h, &req.to_string()).unwrap()).unwrap();
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            let n = r[0].as_object().map_or(0, |m| m.len());
            found += n;
            total_ms += ms;
            println!("{tab:>7} {o:>2} {:<40} {n:>3} of {:>3} frames {ms:>7.0} ms", path.rsplit('/').take(2).collect::<Vec<_>>().join("<"), s["frames"]);
        }
    }
    println!("total: {found} frames found, {total_ms:.0} ms");
}
