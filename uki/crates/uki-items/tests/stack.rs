//! Packs that stack, on the real pack (skipped without one): add, change, override, needs, missing packs, conflicts,
//! load order, the packed form's exact round trip, and characters saving add-on items by name.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::{PackHeader, Rgba};
use uki_items::{load_stack, AddOn};

fn addon(id: &str, needs: &[&str], items: &str, art: &[&str]) -> AddOn {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), items.as_bytes().to_vec());
    for a in art {
        files.insert(a.to_string(), std::fs::read(here.join(a)).unwrap());
    }
    AddOn { header: PackHeader { id: id.into(), version: "1.0".into(), needs: needs.iter().map(|s| s.to_string()).collect(), ..Default::default() }, files }
}

#[test]
fn packs_stack() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("stack: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let base_id = base.stack_id().to_string();
    let hats = base.tabs.iter().find(|t| t.name == "Hat").unwrap().options.len() as u32;
    let cone = r#"{ "add": [ { "id": "cone", "tab": "Hat", "label": "Cone", "part": "chara/head/Hat", "art": "cone.svg",
        "origin": [40, 80], "place": { "y": -60 } } ] }"#;
    let a = addon("t.hats", &[], cone, &["cone.svg"]);
    // b builds on a: recolours a's cone, replaces the base pack's hat 1 with the ball
    let b_items = format!(r#"{{ "change": [ {{ "item": "t.hats:cone", "colors": ["C82838", "F0D040"], "label": "Red cone" }} ],
        "override": [ {{ "item": "{base_id}:Hat/1", "part": "chara/head/Hat", "art": "ball.svg", "origin": [30, 58], "place": {{ "y": -60 }} }} ] }}"#);
    let b = addon("t.recolour", &["t.hats>=1.0"], &b_items, &["ball.svg"]);
    let c = addon("t.orphan", &["t.missing"], cone, &["cone.svg"]);
    let d = addon("t.again", &["t.hats"], r#"{ "change": [ { "item": "t.hats:cone", "colors": ["102030"] } ] }"#, &[]);
    let old = addon("t.too-old", &["t.hats>=2"], cone, &["cone.svg"]);
    assert_eq!(b.referenced().unwrap(), vec![base_id.clone(), "t.hats".to_string()]);

    // packed form: exact round trip
    let back = AddOn::from_bytes(&b.to_bytes()).unwrap();
    assert_eq!(back, b);

    // given in the "wrong" order: needs put a first; then alphabetical, so t.recolour (last) wins over t.again: a conflict
    let (pack, report) = load_stack(base, vec![d, c, b, old, a], None);
    assert_eq!(report.loaded, vec!["t.hats", "t.again", "t.recolour"], "{report:?}");
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let skipped: Vec<&str> = report.skipped.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(skipped, vec!["t.orphan", "t.too-old"]);
    assert!(report.skipped[0].1.contains("t.missing"));
    assert_eq!(report.conflicts, vec![("t.hats:cone".to_string(), vec!["t.again".to_string(), "t.recolour".to_string()])]);
    let named = pack.stack.items.iter().find(|n| n.id == "t.hats:cone").unwrap();
    assert_eq!((named.option, named.label.as_str()), (hats, "Red cone"));

    // the pack with its stack survives saving
    let saved = uki_format::Pack::from_bytes(&pack.to_bytes()).unwrap();
    assert_eq!(saved.stack, pack.stack);

    let e = Engine::new(pack);
    assert_eq!(e.item_by_name("t.hats:cone"), Some(("Hat".to_string(), hats)));
    assert_eq!(e.item_name("Hat", hats), Some("t.hats:cone"));
    assert_eq!(e.item_by_name(&format!("{base_id}:Hat/1")), Some(("Hat".to_string(), 1)));
    assert_eq!(e.item_by_name("t.gone:thing"), None);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: Some(uki_engine::Focus { node: "chara/head".into(), size: 260.0, dx: 0.0, dy: -40.0 }), canvas: None };
    let count = |img: &uki_engine::Image, c: [u8; 3]| img.rgba.chunks_exact(4).filter(|p| p[3] == 255 && (0..3).all(|k| (p[k] as i32 - c[k] as i32).abs() <= 2)).count();
    let mut ch = e.default_character();
    ch.options.insert("Hat".into(), hats);
    let img = e.render(&ch, &opt);
    assert!(count(&img, [0xC8, 0x28, 0x38]) > 300, "the last change wins: t.recolour's red");
    // hat 1 is now the ball (greens)
    ch.options.insert("Hat".into(), 1);
    let ball = e.render(&ch, &opt);
    assert!(ball.rgba.chunks_exact(4).filter(|p| p[3] == 255 && p[1] > p[0].saturating_add(30) && p[1] > p[2].saturating_add(30)).count() > 300, "override drawn");
    let _ = Rgba(0, 0, 0, 0);
}

/// A pattern from an add-on, laid over a skirt's main colour: loads, changes the picture only on the skirt's rows,
/// and saves in the character JSON
#[test]
fn patterns_from_addon() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("patterns: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><g id="color1_0"><circle cx="3" cy="3" r="2.2" fill="#fff"/></g></svg>"##;
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), br#"{ "patterns": [ { "id": "dots", "label": "Dots", "width": 12, "height": 12, "art": "dots.svg" }, { "id": "bad", "width": 0, "height": 12, "art": "dots.svg" } ] }"#.to_vec());
    files.insert("dots.svg".to_string(), svg.as_bytes().to_vec());
    let a = AddOn { header: PackHeader { id: "t.pat".into(), version: "1".into(), ..Default::default() }, files };
    let (pack, rep) = load_stack(base, vec![a], None);
    // a zero width / height takes the file's size (since the UKiAddons tiles): both load
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert!(pack.stack.patterns.iter().any(|p| p.id == "t.pat:bad"));
    assert!(pack.stack.patterns.iter().any(|p| p.id == "t.pat:dots" && p.pieces.len() == 1));
    let e = Engine::new(pack);
    let skirt = e.pack().tabs.iter().find(|t| t.name == "Skirt").unwrap().name.clone();
    let mut ch = e.default_character();
    ch.colors.insert(skirt.clone(), vec![Some(Rgba(40, 50, 90, 255)), Some(Rgba(250, 250, 250, 255)), None]);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 300, height: 450, x: 150.0, y: 440.0 }) };
    let plain = e.render(&ch, &opt);
    ch.patterns.push(uki_engine::PatternUse { tab: skirt, slot: 0, pattern: "t.pat:dots".into(), scale: 1.0, angle: 0.0, x: 0.0, y: 0.0, ..Default::default() });
    let with = e.render(&ch, &opt);
    let rows: Vec<usize> = plain.rgba.chunks_exact(4).zip(with.rgba.chunks_exact(4)).enumerate().filter(|(_, (p, q))| p != q).map(|(i, _)| i / 300).collect();
    assert!(rows.len() > 100, "the dots show ({} pixels)", rows.len());
    // only around the skirt (rows below the chest, above the knees)
    assert!(rows.iter().all(|r| (150..330).contains(r)), "rows {:?}..{:?}", rows.iter().min(), rows.iter().max());
}
