//! tagsheet <pack> <out dir> <tab>[/<parent>]:<node>:<size>:<dy> ...: a small picture of every option of a tab on a character
//! dressed in a bra and trousers only, to check tags by eye: `<tab>_<n>.png`.
use uki_engine::{Engine, Focus, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).expect("pack")).expect("pack");
    let mut jobs = Vec::new();
    for s in &a[3..] {
        let p: Vec<&str> = s.split(':').collect();
        let (tab, parent) = p[0].split_once('/').unwrap_or((p[0], p[0]));
        // a family's copies too; `Tab=3` = with that item worn under it (shirt collars)
        let (parent, under) = parent.split_once('=').map_or((parent, None), |(p, o)| (p, o.parse::<u32>().ok()));
        let family = e.pack().accessories.iter().find(|f| f.name == tab);
        let count = family.map(|f| f.options.len()).or_else(|| e.pack().tabs.iter().find(|t| t.name == tab).map(|t| t.options.len())).expect("tab");
        for o in 0..count as u32 {
            let mut c = e.default_character();
            c.copies.clear();
            for t in e.pack().tabs.iter().filter(|t| e.pack().layer_items.contains(&t.name)) {
                c.worn.insert(t.name.clone(), false);
            }
            for w in ["Zubon", "Pantu", "Bura", parent] {
                c.worn.insert(w.into(), true);
            }
            if tab.ends_with("Arm") {
                let stem = tab.trim_end_matches("LeftArm").trim_end_matches("RightArm");
                c.options.insert(format!("{stem}LeftArm"), o);
                c.options.insert(format!("{stem}RightArm"), o);
            }
            if let Some(u) = under {
                c.options.insert(parent.into(), u);
            }
            if family.is_some() {
                c.copies.push(uki_engine::AccessoryCopy { family: tab.into(), option: o, ..Default::default() });
            } else {
                c.options.insert(tab.into(), o);
            }
            let f = Focus { node: p[1].into(), size: p[2].parse().unwrap(), dx: 0.0, dy: p[3].parse().unwrap() };
            jobs.push((format!("{}/{tab}_{o:03}.png", a[2]), c, f));
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..4 {
        s.spawn(|| while let Some((name, c, f)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let scale = 130.0 / f.size;
            std::fs::write(name, e.render(c, &RenderOptions { scale, padding: 0, threads: 1, focus: Some(f.clone()), canvas: None }).to_png()).unwrap();
        });
    });
}
