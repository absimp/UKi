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
