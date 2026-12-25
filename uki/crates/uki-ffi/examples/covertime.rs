//! covertime <pack>: time of the asset editor's cover check (`Engine::covering`) and of one build / one small render.
use std::time::Instant;
use uki_engine::{Engine, RenderOptions};
fn main() {
    let p = std::env::args().nth(1).unwrap();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(p).unwrap()).unwrap());
    let mut ch = e.default_character();
    ch.options.insert("Skirt".into(), 4);
    let cands = e.pack().layer_items.clone();
    let t = Instant::now();
    let r = e.covering(&ch, "Skirt", &cands);
    println!("covering {:>7.1} ms -> {r:?}", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    for _ in 0..10 { let mut c = ch.clone(); c.worn.insert("Jacket".into(), false); std::hint::black_box(e.build(&c)); let mut c2 = ch.clone(); c2.worn.insert("Shirt".into(), false); std::hint::black_box(e.build(&c2)); }
    println!("build    {:>7.1} ms each (outfit changes)", t.elapsed().as_secs_f64() * 1e3 / 20.0);
    let opt = RenderOptions { scale: 0.5, padding: 0, threads: 1, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 300, height: 240, x: 150.0, y: 220.0 }) };
    let t = Instant::now();
    uki_engine::with_supersample(1, || for _ in 0..10 { let mut c = ch.clone(); c.worn.insert("Jacket".into(), false); std::hint::black_box(e.render(&c, &opt)); let mut c2 = ch.clone(); c2.worn.insert("Shirt".into(), false); std::hint::black_box(e.render(&c2, &opt)); });
    println!("render   {:>7.1} ms each (build + draw, 300x240, no supersampling)", t.elapsed().as_secs_f64() * 1e3 / 20.0);
}
