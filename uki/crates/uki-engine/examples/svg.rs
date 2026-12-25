//! svg <pack> <out.svg> [Tab=option ...] [random:<seed>] [layers] [seam_fix=true|false] [scale=N] [canvas=W,H,X,Y]: the character as SVG (and <out>.png beside it,
//! the pixel picture of the same options, for comparing)
#[path = "render.rs"]
#[allow(dead_code)]
mod render;
use uki_engine::{Engine, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let (mut ch, scale, canvas) = render::character(&engine, &a[3..].iter().filter(|x| !x.starts_with("random:") && !x.starts_with("seam_fix=") && *x != "layers").cloned().collect::<Vec<_>>());
    // `random:<seed>`: random options and worn clothing, belts and ribbons (as layercheck)
    if let Some(seed) = a[3..].iter().find_map(|x| x.strip_prefix("random:")) {
        let mut r: u64 = seed.parse::<u64>().unwrap() * 6364136223846793005 + 1442695040888963407;
        let mut next = |n: u32| {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((r >> 33) % n.max(1) as u64) as u32
        };
        ch = engine.default_character();
        for t in &engine.pack().tabs {
            if t.category == "Pose" || t.category == "Vibrator" {
                continue;
            }
            ch.options.insert(t.name.clone(), next(t.options.len() as u32));
            if !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()) {
                ch.worn.insert(t.name.clone(), next(3) > 0);
            }
        }
        for fam in ["Belt", "Ribon"] {
            if let Some(f) = engine.pack().accessories.iter().find(|f| f.name == fam) {
                for _ in 0..next(3) {
                    ch.copies.push(uki_engine::AccessoryCopy { family: fam.into(), option: next(f.options.len() as u32), ..Default::default() });
                }
            }
        }
    }
    let opt = RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas };
    let t = std::time::Instant::now();
    let layers = a.iter().any(|x| x == "layers");
    let fix = a.iter().find_map(|x| x.strip_prefix("seam_fix=")).map_or(!layers, |v| v == "true");
    let svg = if layers { engine.render_svg_layers(&ch, &opt, engine.layer_items(), fix) } else { engine.render_svg(&ch, &opt, fix) };
    println!("svg {}x{}, {} KB, {:?}", svg.width, svg.height, svg.text.len() / 1024, t.elapsed());
    std::fs::write(&a[2], &svg.text).unwrap();
    std::fs::write(format!("{}.png", a[2]), engine.render(&ch, &opt).to_png()).unwrap();
}
