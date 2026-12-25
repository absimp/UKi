//! outfitbench <pack> [seeds]: build time of slider-only changes on random outfits (the outfit cache's case).
//! Compare runs with and without UKI_NO_OUTFIT_CACHE=1; UKI_OUTFIT_CHECK=1 checks every build against a full one.
use std::time::Instant;
use uki_engine::{AccessoryCopy, Engine};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let seeds: u64 = a.get(2).map_or(8, |s| s.parse().unwrap());
    let mut total = std::time::Duration::ZERO;
    let mut builds = 0u32;
    for seed in 0..seeds {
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
        for fam in ["Belt", "Ribon"] {
            if let Some(f) = e.pack().accessories.iter().find(|f| f.name == fam) {
                for _ in 0..next(3) {
                    ch.copies.push(AccessoryCopy { family: fam.into(), option: next(f.options.len() as u32), ..Default::default() });
                }
            }
        }
        // frames: some sliders move each time (a pose changing), the outfit stays
        for _ in 0..20 {
            for s in e.pack().sliders.iter().step_by(7) {
                ch.sliders.insert(s.name.clone(), next(s.range.max(0) as u32 + 1) as i32);
            }
            let t = Instant::now();
            std::hint::black_box(e.build(&ch));
            total += t.elapsed();
            builds += 1;
        }
    }
    println!("{builds} builds, {:?} each", total / builds);
}
