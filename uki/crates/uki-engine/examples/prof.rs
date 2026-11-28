use std::time::Instant;
use uki_engine::{Character, Engine, RenderOptions};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ch = Character::default();
    let n = 20;
    let t = Instant::now();
    for _ in 0..n { std::hint::black_box(engine.build(&ch)); }
    println!("build tree: {:?}", t.elapsed() / n);
    for scale in [0.25f32, 0.5, 1.0, 2.0] {
        let opt = RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas: None };
        let t = Instant::now();
        let mut img = engine.render(&ch, &opt);
        for _ in 1..n { img = engine.render(&ch, &opt); }
        println!("scale {scale}: {}x{} {:?}", img.width, img.height, t.elapsed() / n);
    }
}
