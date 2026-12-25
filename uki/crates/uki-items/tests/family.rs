//! Accessory family items (hairpieces...) in add-on packs, on the real pack (skipped without one): one made from
//! another draws as it, one with its own art draws that art on both sides.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

#[test]
fn family_items() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("family: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let id = base.stack_id().to_string();
    let n = base.accessories.iter().find(|f| f.name == "HairEx").unwrap().options.len() as u32;
    let items = format!(r#"{{ "add": [
        {{ "id": "same", "label": "Same", "based_on": "{id}:HairEx/48" }},
        {{ "id": "belt", "based_on": "{id}:Belt/1" }},
        {{ "id": "ball", "label": "Ball", "based_on": "{id}:HairEx/48", "scratch": true, "slots": {{ "~HairEx/HairEx0": {{ "1": "ball.svg" }} }} }} ] }}"#);
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), items.into_bytes());
    files.insert("ball.svg".to_string(), std::fs::read(here.join("tests/fixture/ball.svg")).unwrap());
    let a = AddOn { header: PackHeader { id: "t.acc".into(), version: "1.0".into(), ..Default::default() }, files };
    let (pack, report) = load_stack(base, vec![a], None);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let fam = pack.accessories.iter().find(|f| f.name == "HairEx").unwrap();
    assert_eq!(fam.options.len() as u32, n + 2);
    let named = |x: &str| pack.stack.items.iter().find(|i| i.id == x).map(|i| (i.tab.clone(), i.option));
    assert_eq!(named("t.acc:same"), Some(("HairEx".into(), n)));
    assert_eq!(named("t.acc:ball"), Some(("HairEx".into(), n + 1)));
    let named_belt = named("t.acc:belt").expect("belt");
    let opt_body = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 520, height: 560, x: 260.0, y: 520.0 }) };
    let e = Engine::new(pack);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: Some(uki_engine::Focus { node: "chara/head".into(), size: 300.0, dx: 0.0, dy: -40.0 }), canvas: None };
    let ch = e.default_character();
    let k = ch.copies.iter().position(|c| c.family == "HairEx").expect("a default hairpiece");
    let draw = |ch: &uki_engine::Character, o: u32, sides: u8| {
        let mut c = ch.clone();
        c.copies[k].option = o;
        c.copies[k].sides = sides;
        e.render(&c, &opt)
    };
    // a belt with fewer default colours than slots keeps them as they are
    let belt = named_belt.1;
    let mut b = ch.clone();
    b.copies = vec![uki_engine::AccessoryCopy { family: "Belt".into(), option: 1, attach: Some(0), depth: Some(0), sides: 1, ..Default::default() }];
    let src = e.render(&b, &opt_body);
    b.copies[0].option = belt;
    assert!(e.render(&b, &opt_body).rgba == src.rgba, "a copy of belt 1 draws as belt 1");
    for sides in [0, 1, 2] {
        assert!(draw(&ch, n, sides).rgba == draw(&ch, 48, sides).rgba, "a copy of 48 draws as 48 (sides {sides})");
    }
    // the ball: drawn on each side (behind the head, as 48's base: few pixels show), mirrored about the middle
    let copt = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 520, height: 560, x: 260.0, y: 520.0 }) };
    let bx = |o: u32, sides: u8| {
        let mut c = ch.clone();
        c.copies[k].option = o;
        c.copies[k].sides = sides;
        e.isolated_draw_lists(&c, &copt, "HairEx:0").2.expect("drawn")
    };
    let (both, one, other) = (bx(n + 1, 0), bx(n + 1, 1), bx(n + 1, 2));
    assert!(one[2] - one[0] > 20.0 && one[3] - one[1] > 20.0, "ball size {one:?}");
    assert!(((one[0] + other[2]) / 2.0 - 260.0).abs() < 2.0, "sides mirrored: {one:?} {other:?}");
    assert_eq!(both, [one[0], one[1], other[2], other[3]], "both sides");
    assert!(bx(48, 1) != one, "the ball is not 48");
}
