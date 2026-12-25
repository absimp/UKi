//! Regression test that needs no KKL: draws a fixed set of characters and compares each picture's hash with the
//! stored one. It answers "which pictures did my change touch?", not "is the picture right" (KKL answers that).
//!
//!   cargo test --release -p uki-engine --test regression            compare
//!   UKI_BLESS=1 cargo test --release -p uki-engine --test regression   accept the pictures as they are now
//!
//! Needs a pack: `UKI_PACK`, or `data/kkl.ukpack` in the repo. Without one the test is skipped (the pack
//! holds Kisekae art and is never committed). On a mismatch the changed pictures are written to
//! `uki/target/regression/` (`<case>.png`). Cases: `tests/regression/cases.txt` (`tools/kkl_regcases.py`); hashes:
//! `tests/regression/hashes.tsv`. Only hashes are stored, no art.
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use uki_engine::{Character, Engine, RenderOptions};

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= *b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn cases(text: &str) -> Vec<(String, Vec<String>)> {
    let mut base: Vec<&str> = Vec::new();
    let mut out: Vec<(String, Vec<&str>, HashSet<&str>)> = Vec::new();
    for l in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(name) = l.strip_prefix("@ ") {
            out.push((name.to_string(), Vec::new(), HashSet::new()));
        } else if let Some(c) = out.last_mut() {
            match l.split_at(1) {
                ("-", rest) => {
                    c.2.insert(rest);
                }
                (_, rest) => c.1.push(rest),
            }
        } else {
            base.push(l);
        }
    }
    out.into_iter()
        .map(|(name, added, removed)| {
            let args = base.iter().filter(|l| !removed.contains(*l)).chain(added.iter()).map(|l| l.to_string()).collect();
            (name, args)
        })
        .collect()
}

#[test]
fn pictures_unchanged() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&pack) else {
        eprintln!("regression: SKIPPED, no pack at {} (set UKI_PACK)", pack.display());
        return;
    };
    let engine = Engine::from_bytes(&bytes).expect("pack");
    let dir = here.join("tests/regression");
    let all = cases(&std::fs::read_to_string(dir.join("cases.txt")).expect("cases.txt"));
    let stored: BTreeMap<String, String> = std::fs::read_to_string(dir.join("hashes.tsv"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let out_dir = here.join("../../target/regression");
    let _ = std::fs::remove_dir_all(&out_dir);
    let bless = std::env::var_os("UKI_BLESS").is_some();
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(6);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(BTreeMap::new());
    let threads_differ = std::sync::Mutex::new(Vec::<String>::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((name, args)) = all.get(i) else { break };
                let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let ch = Character::from_args(&engine, args).expect("arguments");
                    let img = engine.render(&ch, &RenderOptions { scale: 1.0, padding: 4, threads: 1, focus: None, canvas: None });
                    // every 25th case also on several threads: the pixels must not depend on the thread count
                    if i % 25 == 0 {
                        let many = engine.render(&ch, &RenderOptions { scale: 1.0, padding: 4, threads: 4, focus: None, canvas: None });
                        if (many.width, many.height, &many.rgba) != (img.width, img.height, &img.rgba) {
                            threads_differ.lock().unwrap().push(name.clone());
                        }
                    }
                    img
                }));
                let hash = match &drawn {
                    Ok(img) => {
                        let mut h = 0xcbf29ce484222325u64;
                        fnv(&mut h, &img.width.to_le_bytes());
                        fnv(&mut h, &img.height.to_le_bytes());
                        fnv(&mut h, &img.rgba);
                        format!("{h:016x}")
                    }
                    Err(_) => "panicked".to_string(),
                };
                if !bless && stored.get(name) != Some(&hash) {
                    if let Ok(img) = &drawn {
                        let file = out_dir.join(format!("{}.png", name.replace(['/', '\\', ':'], "__")));
                        std::fs::create_dir_all(&out_dir).ok();
                        std::fs::write(file, img.to_png()).ok();
                    }
                }
                results.lock().unwrap().insert(name.clone(), hash);
            });
        }
    });
    let results = results.into_inner().unwrap();
    let threads_differ = threads_differ.into_inner().unwrap();
    assert!(threads_differ.is_empty(), "pictures differ between 1 and 4 threads: {threads_differ:?}");
    let changed: Vec<&String> = results.iter().filter(|(k, v)| stored.get(*k) != Some(*v)).map(|(k, _)| k).collect();
    if bless {
        let text: String = results.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        std::fs::write(dir.join("hashes.tsv"), text).expect("write hashes.tsv");
        eprintln!("regression: blessed {} pictures, {} changed", results.len(), changed.len());
        for c in changed.iter().take(60) {
            eprintln!("  changed: {c}");
        }
        return;
    }
    assert!(
        changed.is_empty(),
        "{} of {} pictures changed (new pictures in {}; if the change is meant, rerun with UKI_BLESS=1):\n  {}",
        changed.len(),
        results.len(),
        out_dir.display(),
        changed.iter().take(60).map(|s| s.as_str()).collect::<Vec<_>>().join("\n  ")
    );
}

/// Normal layers stacked source-over (multiply ones as multiply); premultiplied 0..255 colour and alpha per pixel.
fn stack(l: &uki_engine::Layers) -> Vec<[f32; 4]> {
    let (w, h) = (l.width as usize, l.height as usize);
    let mut acc = vec![[0f32; 4]; w * h];
    for x in l.layers.iter().filter(|x| x.under.is_empty()) {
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

/// Layered output of every 20th case: the layers' hashes against `layer_hashes.tsv`, and the stacked layers against
/// the normal picture (pixels off by more than 3 of 255: at most `UKI_LAYER_TOLERANCE`, default 1500 with supersampling (2026-12-03, 2x: at most 716; layers are averaged down one by one, so the seams the
/// whole picture avoids come back where two layers meet), 25 without (at most 16): edges
/// where two layers' anti-aliasing meet). `UKI_BLESS=1` accepts the hashes as they are now.
#[test]
fn layers_unchanged() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&pack) else {
        eprintln!("layers: SKIPPED, no pack at {} (set UKI_PACK)", pack.display());
        return;
    };
    let engine = Engine::from_bytes(&bytes).expect("pack");
    let items = engine.layer_items().to_vec();
    let dir = here.join("tests/regression");
    let all: Vec<_> = cases(&std::fs::read_to_string(dir.join("cases.txt")).expect("cases.txt")).into_iter().step_by(20).collect();
    let stored: BTreeMap<String, String> = std::fs::read_to_string(dir.join("layer_hashes.tsv"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let bless = std::env::var_os("UKI_BLESS").is_some();
    let tolerance: usize = std::env::var("UKI_LAYER_TOLERANCE").ok().and_then(|v| v.parse().ok()).unwrap_or(if uki_render::supersample() > 1 { 1500 } else { 25 });
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(6);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(BTreeMap::new());
    let unstacked = std::sync::Mutex::new(Vec::<String>::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((name, args)) = all.get(i) else { break };
                let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let ch = Character::from_args(&engine, args).expect("arguments");
                    // a fixed frame (layers have no padding of their own), the whole figure
                    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 640, x: 300.0, y: 580.0 }) };
                    let l = engine.render_layers(&ch, &opt, &items);
                    let full = engine.render(&ch, &opt);
                    let mut h = 0xcbf29ce484222325u64;
                    fnv(&mut h, &l.width.to_le_bytes());
                    fnv(&mut h, &l.height.to_le_bytes());
                    for x in &l.layers {
                        fnv(&mut h, format!("{:?}|{:?}|{:?}|{}|{}|{}|{}", x.owner, x.under, x.blend, x.x, x.y, x.image.width, x.image.height).as_bytes());
                        fnv(&mut h, &x.image.rgba);
                    }
                    let bad = if (full.width, full.height) != (l.width, l.height) {
                        usize::MAX
                    } else {
                        stack(&l)
                            .iter()
                            .enumerate()
                            .filter(|(i, a)| {
                                let f = &full.rgba[i * 4..][..4];
                                (0..4)
                                    .map(|k| ((if k == 3 { a[3] * 255.0 } else { a[k] * a[3] }) - (f[k] as f32 * if k == 3 { 1.0 } else { f[3] as f32 / 255.0 })).abs())
                                    .fold(0f32, f32::max)
                                    > 3.0
                            })
                            .count()
                    };
                    (format!("{h:016x}"), bad)
                }));
                let hash = match got {
                    Ok((hash, bad)) => {
                        if bad > tolerance {
                            unstacked.lock().unwrap().push(format!("{name} ({bad} pixels)"));
                        }
                        hash
                    }
                    Err(_) => "panicked".to_string(),
                };
                results.lock().unwrap().insert(name.clone(), hash);
            });
        }
    });
    let results = results.into_inner().unwrap();
    let unstacked = unstacked.into_inner().unwrap();
    assert!(unstacked.is_empty(), "stacked layers differ from the normal picture: {unstacked:?}");
    let changed: Vec<&String> = results.iter().filter(|(k, v)| stored.get(*k) != Some(*v)).map(|(k, _)| k).collect();
    if bless {
        let text: String = results.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        std::fs::write(dir.join("layer_hashes.tsv"), text).expect("write layer_hashes.tsv");
        eprintln!("layers: blessed {} cases, {} changed", results.len(), changed.len());
        return;
    }
    assert!(changed.is_empty(), "{} of {} layered cases changed (rerun with UKI_BLESS=1 if meant):\n  {}", changed.len(), results.len(), changed.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n  "));
}
