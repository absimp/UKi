//! drawcheck <pack> [seeds]: the draw list JSON for the default character (and random ones): command counts equal
//! the engine's, and every path it names (fills, strokes, clips) turns into triangles
use serde_json::Value;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let opt = uki_engine::RenderOptions { scale: 1.0, padding: 4, threads: 0, focus: None, canvas: None };
    let mut chars = vec![e.default_character()];
    let n: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(5);
    for seed in 1..=n {
        let mut r = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut ch = e.default_character();
        for t in &e.pack().tabs {
            if t.category == "Pose" { continue; }
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ch.options.insert(t.name.clone(), ((r >> 33) % t.options.len().max(1) as u64) as u32);
        }
        chars.push(ch);
    }
    let (mut meshes, mut tris, mut bad) = (std::collections::HashSet::new(), 0usize, 0);
    for ch in &chars {
        let t = std::time::Instant::now();
        let j: Value = serde_json::from_str(&uki::drawlist::draw_list_json(&e, ch, &opt)).unwrap();
        let ms = t.elapsed();
        let cmds = j["cmds"].as_array().unwrap();
        assert_eq!(cmds.len(), e.draw_list(ch, &opt).cmds.len());
        for c in cmds {
            let mut want = Vec::new();
            if let Some(p) = c["fill"].as_array() { want.push((p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32, 0.0, false)); }
            if let Some(p) = c["stroke"].as_array() { want.push((p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32, 1.0, c["round"].as_bool().unwrap())); }
            if let Some(ps) = c["clip"].as_array() { for p in ps { want.push((p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u32, 0.0, false)); } }
            for (s, p, w, r) in want {
                if !meshes.insert((s, p, w > 0.0, r)) { continue; }
                match uki::drawlist::path_mesh_json(&e, s, p, w, r, 0.0, (0, 0)) {
                    Ok(m) => { let m: Value = serde_json::from_str(&m).unwrap(); tris += m["indices"].as_array().unwrap().len() / 3; }
                    Err(x) => { bad += 1; if bad < 5 { println!("mesh {s}/{p}: {x}"); } }
                }
            }
        }
        println!("{}x{}: {} commands, json {:?}", j["width"], j["height"], cmds.len(), ms);
    }
    println!("{} meshes, {tris} triangles, {bad} failed", meshes.len());
    // time: build, build + record, build + record + JSON (default character, 30 runs each)
    let ch = &chars[0];
    let t = std::time::Instant::now();
    for _ in 0..30 { std::hint::black_box(e.build(ch)); }
    let tb = t.elapsed() / 30;
    let t = std::time::Instant::now();
    for _ in 0..30 { std::hint::black_box(e.draw_list(ch, &opt)); }
    let tl = t.elapsed() / 30;
    let t = std::time::Instant::now();
    for _ in 0..30 { std::hint::black_box(uki::drawlist::draw_list_json(&e, ch, &opt)); }
    println!("build {tb:?}, + record {tl:?}, + JSON {:?}", t.elapsed() / 30);
    // bitmaps: every pack image readable, straight RGBA of the right size
    let (mut ims, mut first) = (0, None);
    for (si, s) in e.pack().shapes.iter().enumerate() {
        for ii in 0..s.images.len() {
            let b = uki::drawlist::bitmap(&e, si as u32, ii as u32).unwrap();
            let (w, h) = (u32::from_le_bytes(b[0..4].try_into().unwrap()), u32::from_le_bytes(b[4..8].try_into().unwrap()));
            assert_eq!(b.len(), 8 + (w * h * 4) as usize);
            ims += 1;
            first.get_or_insert((si, ii, w, h));
        }
    }
    println!("{ims} bitmaps, first {first:?}");
    // a bitmap given as straight RGBA reads back the same (half-transparent pixels included)
    let mut pack = e.pack().clone();
    let px: Vec<u8> = (0..16u32).flat_map(|i| [200, (i * 15) as u8, 40, (i * 17) as u8]).collect();
    pack.shapes[0].images.push(uki_format::Image::from_straight(4, 4, px.clone()));
    let e2 = uki_engine::Engine::new(pack);
    let b = uki::drawlist::bitmap(&e2, 0, e2.pack().shapes[0].images.len() as u32 - 1).unwrap();
    let off = b[8..].chunks_exact(4).zip(px.chunks_exact(4)).filter(|(x, y)| y[3] > 0 && (0..4).any(|k| (x[k] as i32 - y[k] as i32).abs() > 1 + 255 / y[3] as i32)).count(); // premultiplied storage: low alpha keeps fewer colour steps
    println!("bitmap round trip: {}x{}, {off} pixels off", u32::from_le_bytes(b[0..4].try_into().unwrap()), u32::from_le_bytes(b[4..8].try_into().unwrap()));
}
