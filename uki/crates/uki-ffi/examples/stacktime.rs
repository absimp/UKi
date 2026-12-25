//! Where a stack rebuild's time goes: pack decode, pack copy, engine setup, add-on stacking.
//!   cargo run --release -p uki-ffi --example stacktime -- <pack>
use std::time::Instant;
fn main() {
    let path = std::env::args().nth(1).expect("pack");
    let bytes = std::fs::read(&path).unwrap();
    let t = Instant::now();
    let pack = uki_format::Pack::from_bytes(&bytes).unwrap();
    println!("decode      {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let c = pack.clone();
    println!("clone       {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let shapes = c.shapes.clone();
    println!("  shapes    {:>6.1} ms ({} shapes)", t.elapsed().as_secs_f64() * 1e3, shapes.len());
    let t = Instant::now();
    let sprites = c.sprites.clone();
    println!("  sprites   {:>6.1} ms ({} sprites)", t.elapsed().as_secs_f64() * 1e3, sprites.len());
    let t = Instant::now();
    let tabs = c.tabs.clone();
    println!("  tabs      {:>6.1} ms ({} tabs)", t.elapsed().as_secs_f64() * 1e3, tabs.len());
    let t = Instant::now();
    let b = c.base.clone();
    println!("  base      {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let st = c.stack.clone();
    println!("  stack     {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    drop((b, st));
    let t = Instant::now();
    let (stacked, _) = uki_items::load_stack(c, Vec::new(), None);
    println!("load_stack  {:>6.1} ms (no add-ons)", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let e = uki_engine::Engine::new(stacked);
    println!("Engine::new {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let (p, sh) = e.into_parts();
    let n = p.shapes.len();
    let e = uki_engine::Engine::with_shapes_kept(p, sh, n);
    println!("rebuild, shapes kept {:>6.1} ms", t.elapsed().as_secs_f64() * 1e3);
    drop(e);
}
