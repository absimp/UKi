//! tagscan <pack> [tab...]: how much of each body region every option of the clothing tabs covers, for the tag file
//! (`tools/kkl_tags.py`). One line an option: `tab option region=share ...`, share = 1 - (skin of the region still showing /
//! showing without the item). A region's skin is what changes when that region alone is given another skin colour, so
//! parts an item hides or reshapes count as covered. Nothing is drawn to a file.
use std::sync::atomic::{AtomicUsize, Ordering};
use uki_engine::{CanvasSpec, Character, Engine, RenderOptions};
use uki_format::{BodyPart, Rgba};

const TABS: [(&str, &str, &[&str]); 31] = [
    ("Seihuku", "", &["breasts", "hips", "neck"]), ("Vest", "", &["breasts", "hips", "neck"]), ("Ysyatu", "", &["breasts", "hips", "neck"]), ("Tsyatu", "", &["breasts", "hips", "neck"]),
    ("SeihukuLeftArm", "Seihuku", &["upper", "fore"]), ("SeihukuRightArm", "Seihuku", &["upper", "fore"]), ("VestLeftArm", "Vest", &["upper", "fore"]), ("VestRightArm", "Vest", &["upper", "fore"]),
    ("YsyatuLeftArm", "Ysyatu", &["upper", "fore"]), ("YsyatuRightArm", "Ysyatu", &["upper", "fore"]), ("TsyatuLeftArm", "Tsyatu", &["upper", "fore"]), ("TsyatuRightArm", "Tsyatu", &["upper", "fore"]),
    ("YsyatuOption", "Ysyatu", &["neck"]), ("Collar", "", &["neck"]), ("Skirt", "", &["hips"]), ("Tights", "", &["hips", "feet"]), ("Zubon", "", &["hips"]), ("Pantu", "", &["hips"]), ("Bura", "", &["breasts"]),
    ("Socks0", "", &["foot0"]), ("Socks1", "", &["foot1"]), ("Kutu0", "", &["foot0"]), ("Kutu1", "", &["foot1"]), ("Hat", "", &["hair"]), ("Headband", "", &["hair"]),
    ("YsyatuDou", "Ysyatu", &["breasts"]), ("TsyatuDou", "Tsyatu", &["breasts"]), ("VestDou", "Vest", &["breasts"]),
    ("YsyatuSkirt", "Ysyatu", &["hips"]), ("TsyatuSkirt", "Tsyatu", &["hips"]), ("VestSkirt", "Vest", &["hips"]),
];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).expect("pack")).expect("pack");
    let part = |n: &str, p: &[&str]| BodyPart { name: n.into(), label: String::new(), paths: p.iter().map(|s| s.to_string()).collect() };
    pack.stack.body_parts = vec![
        part("breasts", &["chara/mune/mune0", "chara/mune/mune1"]), part("neck", &["chara/mune/ue/kubi0", "chara/mune/ue/kubi1"]),
        part("hips", &["chara/dou", "chara/ashi0/shiri", "chara/ashi0/thigh", "chara/ashi1/shiri", "chara/ashi1/thigh"]),
        part("upper", &["chara/handm0_0/hand/arm2", "chara/handm0_1/hand/arm2"]), part("fore", &["chara/handm1_0/hand/arm1", "chara/handm1_1/hand/arm1"]),
        part("feet", &["chara/ashi0/foot", "chara/ashi1/foot"]), part("foot0", &["chara/ashi0/foot"]), part("foot1", &["chara/ashi1/foot"]),
    ];
    let clothes = pack.layer_items.clone();
    let e = Engine::new(pack);
    let mut bare = e.default_character();
    bare.copies.clear();
    for t in e.pack().tabs.iter().filter(|t| clothes.contains(&t.name)) {
        bare.worn.insert(t.name.clone(), false);
    }
    let tree = e.build(&bare);
    let (b, _) = e.node_bounds_debug(&tree, "chara/ashi0/thigh");
    let size = tree.props.transform.0[3];
    let scale = 1.0f32;
    let (w, h) = (400u32, 600u32);
    let opt = RenderOptions { scale, padding: 0, threads: 1, focus: None, canvas: Some(CanvasSpec { width: w, height: h, x: w as f32 / 2.0, y: h as f32 - 60.0 }) };
    let shot = |c: &Character| e.render(c, &opt).rgba;
    let shows = |c: &Character, region: &str| -> usize {
        let (mut x, mut y) = (c.clone(), c.clone());
        if region == "hair" {
            for t in ["Hair", "Bangs", "HairBack"] {
                x.colors.insert(t.into(), vec![Some(Rgba(255, 0, 0, 255)); 2]);
                y.colors.insert(t.into(), vec![Some(Rgba(0, 0, 255, 255)); 2]);
            }
        } else {
            x.part_colors = vec![(region.into(), Rgba(255, 60, 60, 255))];
            y.part_colors = vec![(region.into(), Rgba(60, 60, 255, 255))];
        }
        let (p, q) = (shot(&x), shot(&y));
        // the hips: from the top of the thighs a third of the way down them
        let row = |v: f32| (v * size * scale + h as f32 - 60.0).max(0.0) as usize;
        let rows = if region == "hips" { row(b[1])..row(b[1] + (b[3] - b[1]) / 3.0) } else { 0..h as usize };
        p.chunks_exact(4).zip(q.chunks_exact(4)).enumerate().filter(|(i, (p, q))| rows.contains(&(i / w as usize)) && (p[0] as i32 - q[0] as i32).abs() > 40).count()
    };
    let mut jobs = Vec::new();
    for (tab, parent, regions) in TABS.iter().filter(|t| a.len() < 3 || a[2..].iter().any(|x| x == t.0)) {
        let t = e.pack().tabs.iter().find(|t| t.name == *tab).expect("tab");
        jobs.extend((0..t.options.len() as u32).map(|o| (*tab, *parent, *regions, o)));
    }
    let base: std::collections::BTreeMap<&str, usize> = TABS.iter().flat_map(|t| t.2).map(|r| (*r, shows(&bare, r))).collect();
    eprintln!("bare {base:?}, {} options", jobs.len());
    let next = AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((tab, parent, regions, o)) = jobs.get(i) else { break };
                let mut c = bare.clone();
                c.options.insert(tab.to_string(), *o);
                // (both sleeves alike: the other one's default would count too)
                if let Some(t) = tab.strip_suffix("LeftArm") { c.options.insert(format!("{t}RightArm"), *o); }
                if let Some(t) = tab.strip_suffix("RightArm") { c.options.insert(format!("{t}LeftArm"), *o); }
                c.worn.insert(if parent.is_empty() { tab } else { parent }.to_string(), true);
                let l: Vec<String> = regions.iter().map(|r| format!("{r}={:.2}", 1.0 - shows(&c, r) as f32 / base[r].max(1) as f32)).collect();
                out.lock().unwrap().push((i, format!("{tab} {o} {}", l.join(" "))));
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort();
    out.iter().for_each(|l| println!("{}", l.1));
}
