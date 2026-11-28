//! bench <pack>: milliseconds per frame for the default character and three random ones: build only, plain picture
//! (CPU, graphics card), layers (same outfit, after a clothing change), at scale 1 and 2.
use uki_engine::{Character, Engine, RenderOptions};

fn random(e: &Engine, seed: u64) -> Character {
    let mut r: u64 = seed * 6364136223846793005 + 1442695040888963407;
    let mut next = |n: u32| {
        r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((r >> 33) % n.max(1) as u64) as u32
    };
    let mut ch = e.default_character();
    for t in &e.pack().tabs {
        if t.category == "Pose" || t.category == "Vibrator" {
            continue;
        }
        ch.options.insert(t.name.clone(), next(t.options.len() as u32));
        if !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()) {
            ch.worn.insert(t.name.clone(), next(3) > 0);
        }
    }
    ch
}

fn ms(n: u32, mut f: impl FnMut(u32)) -> f64 {
    f(0);
    let t = std::time::Instant::now();
    for i in 0..n {
        f(i + 1);
    }
    t.elapsed().as_secs_f64() * 1000.0 / n as f64
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let mut g = uki_gpu::GpuRenderer::new();
    println!("card: {}", g.as_ref().map(|g| g.adapter_name.clone()).unwrap_or("none".into()));
    let items = e.layer_items().to_vec();
    let chars = [("default", e.default_character()), ("random 1", random(&e, 1)), ("random 2", random(&e, 2)), ("random 3", random(&e, 3))];
    println!("{:<9} {:>5} {:>7} {:>8} {:>8} {:>11} {:>13}", "character", "scale", "build", "plain", "gpu", "layers", "layers cold");
    for (name, ch) in &chars {
        for scale in [1.0f32, 2.0] {
            let opt = RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas: None };
            let build = ms(20, |_| { std::hint::black_box(e.build(ch)); });
            let plain = ms(20, |_| { std::hint::black_box(e.render(ch, &opt)); });
            let gpu = g.as_mut().map(|g| ms(20, |_| { std::hint::black_box(g.render(&e, ch, &opt)); }));
            let layers = ms(20, |_| { std::hint::black_box(e.render_layers(ch, &opt, &items)); });
            // clothing change every frame: flip the first worn layer item
            let flip = items.iter().find(|t| ch.worn.get(*t) == Some(&true)).cloned();
            let cold = ms(6, |i| {
                let mut c = ch.clone();
                if let Some(f) = &flip { c.worn.insert(f.clone(), i % 2 == 0); }
                std::hint::black_box(e.render_layers(&c, &opt, &items));
            });
            println!("{name:<9} {scale:>5} {build:>7.1} {plain:>8.1} {:>8} {layers:>11.1} {cold:>13.1}", gpu.map(|x| format!("{x:.1}")).unwrap_or("-".into()));
        }
    }
}
