//! compare <pack> <ref.png> <out.png> [Tab=option ...] [Tab:slot=RRGGBB ...]
//! compare <pack> --list <list.txt> <refdir>   (batch; prints "name %differing mean")
//! Renders like `render` and diffs against a reference render (ref.json next to ref.png holds its
//! origin). Writes our render to out.png and a diff image (red = differs) next to it.
use uki_engine::{Character, Engine, RenderOptions};

fn load_png(path: &str) -> (u32, u32, Vec<u8>) {
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    (info.width, info.height, buf)
}

fn save_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

/// Renders `args` (Tab=option, Tab:slot=RRGGBB) and diffs against a reference render.
/// Writes our render to `out` and a diff image next to it; returns (% differing pixels, mean diff,
/// largest patch): the patch is the biggest connected area that differs even faintly and is more than
/// a thin edge, so a missing or extra piece shows up however small it is next to the whole picture.
fn compare(engine: &Engine, args: &[String], ref_png: &str, out: &str) -> (f64, f64, usize) {
    let mut ch = Character::default();
    for kv in args {
        let (k, v) = kv.split_once('=').unwrap();
        if let Some(tab) = k.strip_suffix(".depth") {
            // Tab.depth=N: a setting besides the option
            ch.settings.entry(tab.to_string()).or_default().insert("depth".into(), v.parse().unwrap());
            continue;
        }
        if let Some((tab, slot)) = k.split_once(':') {
            let n = u32::from_str_radix(v, 16).unwrap();
            let col = uki_format::Rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255);
            let (list, slot) = (ch.colors.entry(tab.to_string()).or_default(), slot.parse::<usize>().unwrap());
            if list.len() <= slot { list.resize(slot + 1, None); }
            list[slot] = Some(col);
        } else {
            // Tab=option, Tab=option:hidden (not worn) or Tab=option:worn
            let (v, worn) = v.split_once(':').map_or((v, None), |(o, w)| (o, Some(w == "worn")));
            ch.options.insert(k.to_string(), v.parse().unwrap());
            if let Some(w) = worn {
                ch.worn.insert(k.to_string(), w);
            }
        }
    }
    let img = engine.render(&ch, &RenderOptions { scale: 1.0, padding: 4, threads: 0, focus: None, canvas: None });
    std::fs::write(out, img.to_png()).unwrap();

    let (rw, rh, rpx) = load_png(ref_png);
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(ref_png).with_extension("json")).unwrap()).unwrap();
    let (rox, roy) = (meta["originX"].as_f64().unwrap() as f32, meta["originY"].as_f64().unwrap() as f32);
    let (dx, dy) = ((img.origin.0 - rox).round() as i32, (img.origin.1 - roy).round() as i32);
    let (w, h) = (img.width, img.height);
    let mut diff = vec![0u8; (rw * rh * 4) as usize];
    let (mut total, mut differ, mut sum) = (0u64, 0u64, 0u64);
    let mut faint = vec![false; (rw * rh) as usize];
    for y in 0..rh as i32 {
        for x in 0..rw as i32 {
            let i = ((y as u32 * rw + x as u32) * 4) as usize;
            let r = &rpx[i..][..4];
            let (mx, my) = (x + dx, y + dy);
            let m: [u8; 4] = if mx >= 0 && my >= 0 && (mx as u32) < w && (my as u32) < h { img.rgba[((my as u32 * w + mx as u32) * 4) as usize..][..4].try_into().unwrap() } else { [0; 4] };
            let gray = ((r[0] as u32 + r[1] as u32 + r[2] as u32) / 3 * r[3] as u32 / 255) as u8;
            diff[i..i + 4].copy_from_slice(&[gray, gray, gray, 255]);
            if r[3] == 0 && m[3] == 0 {
                continue;
            }
            total += 1;
            let d: u32 = (0..3).map(|c| (r[c] as i32 * r[3] as i32 - m[c] as i32 * m[3] as i32).unsigned_abs() / 255).sum::<u32>() + (r[3] as i32 - m[3] as i32).unsigned_abs();
            sum += d as u64;
            faint[(y as u32 * rw + x as u32) as usize] = d > 40;
            if d > 96 {
                differ += 1;
                diff[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
    }
    save_png(&out.replace(".png", "_diff.png"), rw, rh, &diff);
    (differ as f64 * 100.0 / total.max(1) as f64, sum as f64 / total.max(1) as f64, largest_patch(&faint, rw as usize, rh as usize))
}

/// Biggest 4-connected area of `mask` after dropping pixels on a thin line (edge noise): a pixel
/// counts only if it and its 4 neighbours all differ.
fn largest_patch(mask: &[bool], w: usize, h: usize) -> usize {
    let at = |x: usize, y: usize| mask[y * w + x];
    let mut core = vec![false; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            core[y * w + x] = at(x, y) && at(x - 1, y) && at(x + 1, y) && at(x, y - 1) && at(x, y + 1);
        }
    }
    let (mut best, mut stack) = (0, Vec::new());
    for start in 0..w * h {
        if !core[start] {
            continue;
        }
        core[start] = false;
        stack.push(start);
        let mut n = 0;
        while let Some(i) = stack.pop() {
            n += 1;
            let (x, y) = (i % w, i / w);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < w && ny < h && core[ny * w + nx] {
                    core[ny * w + nx] = false;
                    stack.push(ny * w + nx);
                }
            }
        }
        best = best.max(n);
    }
    best
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    if a[2] == "--list" {
        // batch: compare <pack> --list <list.txt> <refdir>; lines "name Tab=option ..."; prints "name pct mean"
        let dir = std::path::Path::new(&a[4]);
        std::fs::create_dir_all(dir.join("ours")).unwrap();
        for line in std::fs::read_to_string(&a[3]).unwrap().lines().filter(|l| !l.trim().is_empty()) {
            let parts: Vec<String> = line.split_whitespace().map(String::from).collect();
            let ref_png = dir.join(format!("{}.png", parts[0]));
            if !ref_png.exists() {
                continue;
            }
            let out = dir.join("ours").join(format!("{}.png", parts[0]));
            let (pct, mean, patch) = compare(&engine, &parts[1..], ref_png.to_str().unwrap(), out.to_str().unwrap());
            println!("{} {:.3} {:.2} {}", parts[0], pct, mean, patch);
        }
        return;
    }
    let (pct, mean, patch) = compare(&engine, &a[4..], &a[2], &a[3]);
    println!("differing pixels {:.2}%, mean diff {:.2}, largest patch {} px", pct, mean, patch);
}
