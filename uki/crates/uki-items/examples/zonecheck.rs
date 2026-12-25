//! zonecheck <pack>: every Tan-like (rule-only) item rebuilt from its own zones draws the same; one zone fewer differs
use uki_engine::{Engine, RenderOptions};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e0 = Engine::new(base.clone());
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    let diff = |a: &uki_engine::Image, b: &uki_engine::Image| a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
    for (ti, t) in base.tabs.iter().enumerate() {
        if uki_items::zone_paths(&base, ti).is_empty() { continue; }
        for o in 0..t.options.len().min(6) as u32 {
            if uki_items::item_zones(&base, ti, o).is_empty() { continue; }
            let z = uki_items::item_zones(&base, ti, o);
            let mut ch = e0.default_character();
            ch.options.insert(t.name.clone(), o);
            ch.worn.insert(t.name.clone(), true);
            ch.colors.insert(t.name.clone(), vec![Some(uki_format::Rgba(90, 40, 10, 255)); 3]);
            for (tt, _) in ch.worn.clone() { if tt != t.name { ch.worn.insert(tt, false); } }
            let orig = e0.render(&ch, &opt);
            let mut c0 = ch.clone(); c0.options.insert(t.name.clone(), 0);
            println!("vs option 0: {}", diff(&orig, &e0.render(&c0, &opt)));
            let mut w = base.clone();
            let n = uki_items::put_zones_item(&mut w, ti, o, &z, None).unwrap();
            let mut c2 = ch.clone(); c2.options.insert(t.name.clone(), n);
            let same = diff(&orig, &Engine::new(w).render(&c2, &opt));
            let mut w = base.clone();
            let n = uki_items::put_zones_item(&mut w, ti, o, &z[z.len() / 2..], None).unwrap();
            c2.options.insert(t.name.clone(), n);
            let fewer = diff(&orig, &Engine::new(w).render(&c2, &opt));
            println!("{} {o}: {} zones, rebuilt off {same}, half off {fewer}", t.name, z.len());
        }
    }
}
