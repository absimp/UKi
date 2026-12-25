//! A glove's cloth on the forearm (KKL's `Glove_mask`, a drawn part despite its name) can be drawn and emptied, on the
//! real pack (skipped without one).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

#[test]
fn glove_arm() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("glove arm: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let part = "chara/handm1_0/hand/arm1/arm1/arm1/actual/Glove_mask";
    let ti = base.tabs.iter().position(|t| t.name == "Glove0").unwrap();
    let e = Engine::new(base.clone());
    let bare = |e: &Engine, option: u32, arm: i32| {
        let mut ch = e.default_character();
        for t in ["Seihuku", "Vest", "Ysyatu", "Tsyatu", "Skirt"] {
            ch.worn.insert(t.into(), false);
        }
        ch.options.insert("Glove0".into(), option);
        ch.worn.insert("Glove0".into(), true);
        ch.sliders.insert("LeftArm".into(), arm);
        ch
    };
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 520, x: 300.0, y: 460.0 }) };
    let changed = |a: &uki_engine::Image, b: &uki_engine::Image| a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
    for option in [7u32, 8] {
        for arm in [100, 200] {
            let ch = bare(&e, option, arm);
            let tree = e.build(&ch);
            assert!(uki_items::item_slots(&base, ti, option).iter().any(|s| s.path == part), "glove {option} has the part");
            let f = uki_engine::shown_frame(&tree, part).unwrap();
            let key = uki_items::slot_key(&base, ti, option, part, tree.find(part));
            let pieces = uki_items::frame_pieces_shown(&base, ti, option, part, f, tree.find(part)).unwrap();
            assert!(!pieces.is_empty());
            let same = e.pieces_svg(&pieces).into_bytes();
            let none = br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_vec();
            let files = |svg: Vec<u8>| BTreeMap::from([("p.svg".to_string(), svg), ("items.json".to_string(), format!(r#"{{ "add": [{{ "id": "g", "based_on": "kk:RightGlove/{option}", "slots": {{ "{key}": {{ "{f}": "p.svg" }} }} }}] }}"#).into_bytes())]);
            let before = e.render(&ch, &opt);
            let mut off = Vec::new();
            for svg in [same, none] {
                let a = AddOn { header: PackHeader { id: "t".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files: files(svg) };
                let (pack, report) = load_stack(base.clone(), vec![a], None);
                assert!(report.errors.is_empty(), "{report:?}");
                let e2 = Engine::new(pack);
                let (_, o) = e2.item_by_name("t:g").unwrap();
                off.push(changed(&before, &e2.render(&bare(&e2, o, arm), &opt)));
            }
            eprintln!("glove {option}, arm {arm}, {key} frame {f}: same {}, emptied {}", off[0], off[1]);
            assert!(off[0] < 10, "written back unchanged");
            assert!(off[1] > 5, "emptied");
        }
    }
}
