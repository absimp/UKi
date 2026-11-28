//! layercheck <pack> [character.json | random:<seed>] [diff.png]: render as layers (the pack's layer items), stack
//! them, compare with the normal picture (full figure and a head close-up); and the body layers with a nude render.
use uki_engine::{AccessoryCopy, CanvasSpec, Character, Engine, Focus, Layers, RenderOptions};

/// Normal layers stacked (multiply ones as multiply), straight colour + alpha per pixel.
fn stack(l: &Layers, keep: impl Fn(&uki_engine::Layer) -> bool) -> Vec<[f32; 4]> {
    let (w, h) = (l.width as usize, l.height as usize);
    let mut acc = vec![[0f32; 4]; w * h];
    for x in l.layers.iter().filter(|x| keep(x)) {
        let mul = x.blend == uki_format::Blend::Multiply;
        for yy in 0..x.image.height as usize {
            for xx in 0..x.image.width as usize {
                let s = &x.image.rgba[(yy * x.image.width as usize + xx) * 4..][..4];
                let sa = s[3] as f32 / 255.0;
                if sa == 0.0 {
                    continue;
                }
                let d = &mut acc[(yy + x.y as usize) * w + xx + x.x as usize];
                let oa = sa + d[3] * (1.0 - sa);
                for k in 0..3 {
                    // W3C: Cs' = (1 - ab) Cs + ab B(Cb, Cs), then source-over
                    let cs = s[k] as f32;
                    let cs = if mul { (1.0 - d[3]) * cs + d[3] * (cs * d[k] / 255.0) } else { cs };
                    d[k] = (cs * sa + d[k] * d[3] * (1.0 - sa)) / oa;
                }
                d[3] = oa;
            }
        }
    }
    acc
}

/// (worst channel difference, pixels off by more than 3) between stacked layers and the normal picture.
fn compare(e: &Engine, ch: &Character, opt: &RenderOptions, items: &[String]) -> (usize, f32, usize, std::time::Duration) {
    let t = std::time::Instant::now();
    let _ = e.render_layers(ch, opt, items);
    println!("first call (works out the owners) {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let l = e.render_layers(ch, opt, items);
    let took = t.elapsed();
    let tp = std::time::Instant::now();
    let bytes: usize = l.layers.iter().map(|x| x.image.to_png().len()).sum();
    println!("png encoding of all layers: {:?} ({} KB)", tp.elapsed(), bytes / 1024);
    let full = e.render(ch, opt);
    assert_eq!((full.width, full.height), (l.width, l.height), "frames differ");
    let acc = stack(&l, |x| x.under.is_empty());
    let (mut worst, mut bad) = (0f32, 0);
    for (i, a) in acc.iter().enumerate() {
        let f = &full.rgba[i * 4..][..4];
        let d = (0..4).map(|k| ((if k == 3 { a[3] * 255.0 } else { a[k] * a[3] }) - (f[k] as f32 * if k == 3 { 1.0 } else { f[3] as f32 / 255.0 })).abs()).fold(0f32, f32::max);
        worst = worst.max(d);
        if d > 3.0 {
            bad += 1;
        }
    }
    (l.layers.len(), worst, bad, took)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let cj = a.get(2).filter(|p| !p.is_empty() && !p.starts_with("random:")).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or("{}".into());
    let mut ch = uki::character(&e, &serde_json::from_str(&cj).unwrap());
    // `random:<seed>` as the character: random worn clothing and options, a belt or two and ribbons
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
    let items = e.layer_items().to_vec();
    let canvas = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(CanvasSpec { width: 600, height: 640, x: 300.0, y: 580.0 }) };
    let head = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: Some(Focus { node: "chara/head".into(), size: 200.0, dx: 0.0, dy: 0.0 }), canvas: None };
    for (name, opt) in [("figure", &canvas), ("head", &head)] {
        let (n, worst, bad, took) = compare(&e, &ch, opt, &items);
        println!("{name}: {n} layers in {took:?} (again, same outfit); stacked vs normal: worst {worst:.1}/255, {bad} pixels off by more than 3");
    }
    let l = e.render_layers(&ch, &canvas, &items);
    let owners: std::collections::BTreeSet<&str> = l.layers.iter().filter_map(|x| x.owner.as_deref()).collect();
    println!("owners: {}", owners.into_iter().collect::<Vec<_>>().join(" "));

    // body layers alone vs the character with every layer item off (the breasts keep the dressed frame: a bra holds
    // them, KKL's buraSet)
    let mut nude = ch.clone();
    for t in &items {
        nude.worn.insert(t.clone(), false);
    }
    nude.copies.retain(|c| !items.contains(&c.family));
    let dressed = e.build(&ch);
    for side in ["0", "1"] {
        for sub in ["", "/muneMask", "/kage1_m"] {
            let p = format!("chara/mune/mune{side}/mune{sub}");
            if let Some(n) = dressed.find(&p) {
                nude.frames.push((p, n.props.frame));
            }
        }
    }
    let n = e.render(&nude, &canvas);
    let (w, h) = (l.width as usize, l.height as usize);
    // (with the body pieces the clothes hide)
    let body = stack(&l, |x| x.owner.is_none());
    let missing = (0..w * h).filter(|&i| n.rgba[i * 4 + 3] > 200 && body[i][3] < 0.2).count();
    let extra = (0..w * h).filter(|&i| n.rgba[i * 4 + 3] < 50 && body[i][3] > 0.8).count();
    println!("body layers vs nude render: {missing} pixels only in the nude, {extra} only in the body layers");
    if let Some(out) = a.get(3) {
        let mut img = vec![0u8; w * h * 4];
        for i in 0..w * h {
            let m = n.rgba[i * 4 + 3] > 200 && body[i][3] < 0.2;
            let x = n.rgba[i * 4 + 3] < 50 && body[i][3] > 0.8;
            let v = (body[i][3] * 255.0) as u8;
            img[i * 4..i * 4 + 4].copy_from_slice(&if m { [255, 0, 0, 255] } else if x { [0, 0, 255, 255] } else { [v, v, v, 255] });
        }
        let f = std::fs::File::create(out).unwrap();
        let mut enc = png::Encoder::new(f, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&img).unwrap();
    }
}
