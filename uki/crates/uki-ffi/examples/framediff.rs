//! framediff <pack> random:<seed> <path prefix>: frames / transforms / visibility that differ between dressed and nude
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let seed: u64 = a[2].strip_prefix("random:").unwrap().parse().unwrap();
    let mut r: u64 = seed * 6364136223846793005 + 1442695040888963407;
    let mut next = |n: u32| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((r >> 33) % n.max(1) as u64) as u32 };
    let mut ch = e.default_character();
    for t in &e.pack().tabs {
        if t.category == "Pose" || t.category == "Vibrator" { continue; }
        ch.options.insert(t.name.clone(), next(t.options.len() as u32));
        if !t.show.is_empty() || t.hide.iter().any(|h| !h.is_empty()) { ch.worn.insert(t.name.clone(), next(3) > 0); }
    }
    let tabs = "Seihuku Vest Ysyatu Tsyatu Skirt Zubon Tights Socks0 Socks1 Kutu0 Kutu1 Bura Pantu Nawa SG LegBand0 LegBand1 Glove0 Glove1 ArmBracelet0 ArmBracelet1 Elbowpad0 Elbowpad1 Wristband0 Wristband1 Armband0 Armband1 Bracelet0 Bracelet1 Hat Headband Megane Headphone Collar Necklace Necktie Earring0 Earring1";
    let mut nude = ch.clone();
    for t in tabs.split(' ') { nude.worn.insert(t.into(), false); }
    let (d, n) = (e.build(&ch), e.build(&nude));
    fn walk(a: &uki_format::RigNode, b: &uki_format::RigNode, path: &str, pre: &str) {
        for c in &a.children {
            let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
            if let Some(o) = b.children.iter().find(|x| x.id == c.id) {
                if p.starts_with(pre) && (c.props.frame != o.props.frame || c.props.transform != o.props.transform || c.props.visible != o.props.visible || c.kind != o.kind) {
                    println!("{p}: dressed frame {} vis {} {:?} | nude frame {} vis {} {:?}", c.props.frame, c.props.visible, c.kind, o.props.frame, o.props.visible, o.kind);
                }
                walk(c, o, &p, pre);
            }
        }
    }
    walk(&d, &n, "", &a[3]);
}
