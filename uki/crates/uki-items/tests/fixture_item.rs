//! The test item folder on the real pack (skipped without one, like the regression test): it becomes a new Hat option,
//! draws, and its colour slots recolour.
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::Rgba;

#[test]
fn fixture_item_draws_and_recolours() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&pack) else {
        eprintln!("items: SKIPPED, no pack at {} (set UKI_PACK)", pack.display());
        return;
    };
    let mut p = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let options = p.tabs.iter().find(|t| t.name == "Hat").unwrap().options.len() as u32;
    let added = uki_items::add_folder(&mut p, &here.join("tests/fixture")).expect("items");
    assert_eq!(added.len(), 3);
    assert_eq!((added[0].option, added[0].pieces, added[0].colored), (options, 3, 2));
    let e = Engine::new(p);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: Some(uki_engine::Focus { node: "chara/head".into(), size: 260.0, dx: 0.0, dy: -40.0 }), canvas: None };
    let count = |img: &uki_engine::Image, c: [u8; 3]| img.rgba.chunks_exact(4).filter(|p| p[3] == 255 && (0..3).all(|k| (p[k] as i32 - c[k] as i32).abs() <= 2)).count();
    let mut ch = e.default_character();
    let plain = e.render(&ch, &opt);
    ch.options.insert("Hat".into(), added[0].option);
    let worn = e.render(&ch, &opt);
    assert_eq!(count(&plain, [0x30, 0x60, 0xc0]), 0);
    assert!(count(&worn, [0x30, 0x60, 0xc0]) > 300, "the cone's own blue");
    ch.colors.insert("Hat".into(), vec![Some(Rgba(200, 40, 60, 255)), None, None]);
    let red = e.render(&ch, &opt);
    assert_eq!(count(&red, [0x30, 0x60, 0xc0]), 0);
    assert!(count(&red, [200, 40, 60]) > 300, "slot 0 recoloured");
    assert!(count(&red, [0xf0, 0xd0, 0x40]) > 20, "slot 1 keeps its art colour");
    // the bitmap item: its own red and white stripes
    let mut ch = e.default_character();
    ch.options.insert("Hat".into(), added[2].option);
    let png = e.render(&ch, &opt);
    // (resampled at the hat's scale: clearly red, not the exact stripe colour)
    let reds = png.rgba.chunks_exact(4).filter(|p| p[3] > 200 && p[0] > 180 && p[1] < 120 && p[2] < 120).count();
    assert!(reds > 100, "bitmap drawn: {reds} red pixels");
    // the gradient item with its shade piece: more distinct greens than a flat fill would give
    ch.options.insert("Hat".into(), added[1].option);
    let ball = e.render(&ch, &opt);
    let greens: std::collections::HashSet<[u8; 3]> = ball.rgba.chunks_exact(4).filter(|p| p[3] == 255 && p[1] > p[0].saturating_add(30) && p[1] > p[2].saturating_add(30)).map(|p| [p[0], p[1], p[2]]).collect();
    assert!(greens.len() > 50, "gradient: {} greens", greens.len());
}
