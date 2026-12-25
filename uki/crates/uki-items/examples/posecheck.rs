//! posecheck <pack> <tab> <option> <pose option>: in that leg pose, each pose part's art moved 30 px through its
//! `path@sprite` key; prints the keys and how many pixels change (moved art must show), worn and not worn
use std::collections::BTreeMap;
use uki_engine::{Engine, RenderOptions};
use uki_format::{Affine, PackHeader};
use uki_items::{load_stack, AddOn};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = base.tabs.iter().position(|t| t.name == a[2] || base.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let tab = base.tabs[ti].name.clone();
    let name = base.names.tabs.get(&tab).cloned().unwrap_or(tab.clone());
    let o: u32 = a[3].parse().unwrap();
    let e0 = Engine::new(base.clone());
    let mut ch = e0.default_character();
    ch.options.insert(tab.clone(), o);
    ch.worn.insert(tab.clone(), true);
    for t in ["LeftLegPose", "RightLegPose"] {
        let k = base.tabs.iter().find(|x| base.names.tabs.get(&x.name).map(|s| s.as_str()) == Some(t) || x.name == t).unwrap().name.clone();
        ch.options.insert(k, a[4].parse().unwrap());
    }
    let tree = e0.build(&ch);
    let mut files = BTreeMap::new();
    let mut slots = Vec::new();
    for (n, s) in uki_items::item_slots(&base, ti, o).iter().enumerate() {
        if !base.pose_pieces.iter().any(|pp| s.path == *pp || s.path.starts_with(&format!("{pp}/"))) { continue; }
        let Some(f) = uki_engine::shown_frame(&tree, &s.path) else { continue };
        let key = uki_items::slot_key(&base, ti, o, &s.path, tree.find(&s.path));
        let Ok(mut p) = uki_items::frame_pieces_shown(&base, ti, o, &s.path, f, tree.find(&s.path)) else { continue };
        for x in p.iter_mut() { x.2 = x.2.then(&Affine([1.0, 0.0, 0.0, 1.0, 30.0, 0.0])); }
        println!("{key} frame {f}: {} pieces", p.len());
        files.insert(format!("p{n}.svg"), e0.pieces_svg(&p).into_bytes());
        slots.push(format!("\"{key}\": {{ \"{f}\": \"p{n}.svg\" }}"));
    }
    files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "kk:{name}/{o}", "based_on": "kk:{name}/{o}", "slots": {{ {} }} }} ] }}"#, slots.join(", ")).into_bytes());
    let add = AddOn { header: PackHeader { id: "pc".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, rep) = load_stack(base.clone(), vec![add], None);
    println!("errors {:?}, swaps {:?}", rep.errors, pack.stack.sprite_swaps);
    let e1 = Engine::new(pack);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    let diff = |c: &uki_engine::Character, l: &str| {
        let (x, y) = (e0.render(c, &opt), e1.render(c, &opt));
        if let Ok(d) = std::env::var("UKI_SHOTS") { std::fs::write(format!("{d}/pc_{l}.png"), y.to_png()).unwrap(); }
        x.rgba.chunks_exact(4).zip(y.rgba.chunks_exact(4)).filter(|(p, q)| (p[3] > 0 || q[3] > 0) && (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count()
    };
    println!("worn: {} px changed", diff(&ch, "worn"));
    let mut off = ch.clone();
    off.worn.insert(tab.clone(), false);
    println!("not worn: {} px changed", diff(&off, "off"));
}
