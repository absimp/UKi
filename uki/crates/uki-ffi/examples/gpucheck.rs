//! gpucheck <pack> [character.json | random:<seed>] [out_prefix]: the same picture on the CPU and the graphics card;
//! size, pixel differences and time for each. With out_prefix: <prefix>_cpu.png, _gpu.png, _diff.png.
use uki_engine::{AccessoryCopy, Engine, RenderOptions};

fn save(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let cj = a.get(2).filter(|p| !p.is_empty() && !p.starts_with("random:")).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or("{}".into());
    let mut ch = uki::character(&e, &serde_json::from_str(&cj).unwrap());
    if let Some(seed) = a.get(2).and_then(|p| p.strip_prefix("random:")) {
        let mut r: u64 = seed.parse::<u64>().unwrap() * 6364136223846793005 + 1442695040888963407;
        let mut next = |n: u32| {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((r >> 33) % n.max(1) as u64) as u32
        };
        ch = e.default_character();
        for t in &e.pack().tabs {
            if t.category == "Pose" || t.category == "Vibrator" {
                continue;
            }
            ch.options.insert(t.name.clone(), next(t.options.len() as u32));
            if !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()) {
                ch.worn.insert(t.name.clone(), next(3) > 0);
            }
        }
        for fam in ["Belt", "Ribon"] {
            if let Some(f) = e.pack().accessories.iter().find(|f| f.name == fam) {
                for _ in 0..next(3) {
                    ch.copies.push(AccessoryCopy { family: fam.into(), option: next(f.options.len() as u32), ..Default::default() });
                }
            }
        }
    }
    if let Ok(prefix) = std::env::var("GPU_SEE_THROUGH") {
        // worn layer items see-through on the CPU and the card: sizes, differing pixels, times
        let k: usize = std::env::var("ITEMS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
        let worn: Vec<(String, f32)> = e.layer_items().iter().filter(|t| ch.worn.get(*t) == Some(&true)).take(k).enumerate().map(|(i, t)| (t.clone(), 0.3 + 0.15 * i as f32)).collect();
        let opt = RenderOptions { scale: 1.0, padding: 4, threads: 0, focus: None, canvas: None };
        // one fixed frame for both (trimming to visible pixels can differ by an edge pixel)
        let f = e.render(&ch, &opt);
        let opt = RenderOptions { canvas: Some(uki_engine::CanvasSpec { width: f.width, height: f.height, x: f.origin.0, y: f.origin.1 }), ..opt };
        let mut g = uki_gpu::GpuRenderer::new().expect("no graphics card");
        println!("card: {}; items {:?}", g.adapter_name, worn);
        let cpu = e.render_see_through(&ch, &opt, &worn);
        let gpu = g.render_see_through(&e, &ch, &opt, &worn);
        let t = std::time::Instant::now();
        for _ in 0..5 {
            std::hint::black_box(e.render_see_through(&ch, &opt, &worn));
        }
        let tc = t.elapsed() / 5;
        let t = std::time::Instant::now();
        for _ in 0..5 {
            std::hint::black_box(g.render_see_through(&e, &ch, &opt, &worn));
        }
        let tg = t.elapsed() / 5;
        let names: Vec<String> = worn.iter().map(|x| x.0.clone()).collect();
        let layers = e.layer_draw_lists(&ch, &opt, &names);
        let alpha: std::collections::HashMap<String, f32> = worn.iter().cloned().collect();
        let t = std::time::Instant::now();
        for _ in 0..10 {
            std::hint::black_box(g.draw_layers(&e, &layers, &alpha));
        }
        let tm = t.elapsed() / 10;
        println!("cpu {}x{} {:?}; gpu {}x{} {:?} (mix only, layers kept: {:?}, {} lists)", cpu.width, cpu.height, tc, gpu.width, gpu.height, tg, tm, layers.mix(&alpha).len());
        if (cpu.width, cpu.height) == (gpu.width, gpu.height) {
            let (mut n10, mut n100) = (0, 0);
            let mut diff = vec![0u8; cpu.rgba.len()];
            for (i, (a, b)) in cpu.rgba.chunks_exact(4).zip(gpu.rgba.chunks_exact(4)).enumerate() {
                let d = a.iter().zip(b).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
                n10 += (d > 10) as u32;
                n100 += (d > 100) as u32;
                let v = (d * 4).min(255) as u8;
                diff[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
            println!("pixels off >10: {n10}, >100: {n100} of {}", cpu.width * cpu.height);
            save(&format!("{prefix}_diff.png"), cpu.width, cpu.height, &diff);
        }
        save(&format!("{prefix}_cpu.png"), cpu.width, cpu.height, &cpu.rgba);
        save(&format!("{prefix}_gpu.png"), gpu.width, gpu.height, &gpu.rgba);
        return;
    }
    if let Ok(out) = std::env::var("SEE_THROUGH") {
        // four worn layer items see-through: time and save the picture's pixels
        let worn: Vec<(String, f32)> = e.layer_items().iter().filter(|t| ch.worn.get(*t) == Some(&true)).take(4).map(|t| (t.clone(), 0.5)).collect();
        let opt = RenderOptions { scale: 1.0, padding: 4, threads: 0, focus: None, canvas: None };
        let img = e.render_see_through(&ch, &opt, &worn);
        let t = std::time::Instant::now();
        for _ in 0..5 {
            std::hint::black_box(e.render_see_through(&ch, &opt, &worn));
        }
        println!("see-through {:?}: {:?} each", worn.iter().map(|x| &x.0).collect::<Vec<_>>(), t.elapsed() / 5);
        std::fs::write(out, &img.rgba).unwrap();
        return;
    }
    if std::env::var("DUMP_BLUE").is_ok() {
        let list = e.draw_list(&ch, &RenderOptions { scale: 1.0, padding: 4, threads: 0, focus: None, canvas: None });
        let (mut clip, mut layer) = (0, 0);
        for c in &list.cmds {
            match c {
                uki_engine::DrawCmd::ClipPush { paths } => { clip += 1; println!("clip push {} paths, depth {clip}", paths.len()); }
                uki_engine::DrawCmd::ClipPop => clip -= 1,
                uki_engine::DrawCmd::LayerPush { blend, alpha } => { layer += 1; println!("layer {blend:?} {alpha}"); }
                uki_engine::DrawCmd::LayerPop => layer -= 1,
                uki_engine::DrawCmd::Fill { shape, path, paint: uki_engine::DrawPaint::Solid(c), .. } if c[2] > 200 && c[0] < 60 && c[1] < 60 => println!("BLUE shape {shape} path {path} {c:?} clip {clip} layer {layer}"),
                _ => {}
            }
        }
        return;
    }
    let t = std::time::Instant::now();
    let mut g = uki_gpu::GpuRenderer::new().expect("no graphics card");
    println!("card: {} x{} (start {:?})", g.adapter_name, g.samples, t.elapsed());
    for scale in [1.0f32, 2.0] {
        let opt = RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas: None };
        let cpu = e.render(&ch, &opt);
        let t = std::time::Instant::now();
        let n = 10;
        for _ in 0..n {
            std::hint::black_box(e.render(&ch, &opt));
        }
        let tc = t.elapsed() / n;
        let gpu = g.render(&e, &ch, &opt);
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(g.render(&e, &ch, &opt));
        }
        let tg = t.elapsed() / n;
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(e.draw_list(&ch, &opt));
        }
        let tl = t.elapsed() / n;
        let list = e.draw_list(&ch, &opt);
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(g.draw(&e, &list));
        }
        let td = t.elapsed() / n;
        let t = std::time::Instant::now();
        for _ in 0..n {
            std::hint::black_box(e.build(&ch));
        }
        let tb = t.elapsed() / n;
        print!("[build {tb:?}, card part {td:?}] ");
        print!("scale {scale}: cpu {}x{} {tc:?} | gpu {}x{} {tg:?} (draw list {tl:?}, {} commands)", cpu.width, cpu.height, gpu.width, gpu.height, list.cmds.len());
        if (cpu.width, cpu.height) != (gpu.width, gpu.height) {
            println!(" SIZE DIFFERS");
        } else {
            let (mut worst, mut over16, mut over64) = (0u8, 0, 0);
            let mut diff = vec![0u8; cpu.rgba.len()];
            for i in 0..(cpu.width * cpu.height) as usize {
                let d = (0..4).map(|k| cpu.rgba[i * 4 + k].abs_diff(gpu.rgba[i * 4 + k])).max().unwrap();
                worst = worst.max(d);
                over16 += (d > 16) as usize;
                over64 += (d > 64) as usize;
                diff[i * 4] = d.saturating_mul(4);
                diff[i * 4 + 3] = 255;
            }
            let px = cpu.width * cpu.height;
            println!("; worst {worst}, off >16: {over16} px, >64: {over64} px of {px}");
            if let Some(pre) = a.get(3) {
                save(&format!("{pre}_s{scale}_cpu.png"), cpu.width, cpu.height, &cpu.rgba);
                save(&format!("{pre}_s{scale}_gpu.png"), gpu.width, gpu.height, &gpu.rgba);
                save(&format!("{pre}_s{scale}_diff.png"), cpu.width, cpu.height, &diff);
            }
        }
    }
}
