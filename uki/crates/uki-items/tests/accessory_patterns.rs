//! Pattern layers on worn accessories (on the real pack, skipped without one): each copy has its own, and every family
//! has items that take one.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{AccessoryCopy, Engine, PatternUse};
use uki_format::{PackHeader, RigNode};
use uki_items::{load_stack, AddOn};

fn tiles(n: &RigNode) -> usize {
    (n.id.contains("_pattern") && !n.id.ends_with("_mask")) as usize + n.children.iter().map(tiles).sum::<usize>()
}

#[test]
fn accessory_patterns() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("accessory_patterns: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><circle cx="3" cy="3" r="2" fill="#fff"/></svg>"##;
    let items = br#"{ "patterns": [{ "id": "dots", "art": "dots.svg" }] }"#;
    let a = AddOn { header: PackHeader { id: "t.pat".into(), version: "1.0".into(), ..Default::default() },
        files: BTreeMap::from([("items.json".to_string(), items.to_vec()), ("dots.svg".to_string(), svg.to_vec())]) };
    let (pack, report) = load_stack(uki_format::Pack::from_bytes(&bytes).expect("pack"), vec![a], None);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    let dots = || vec![PatternUse { slot: 0, pattern: "t.pat:dots".into(), scale: 1.0, ..Default::default() }];
    let copy = |option| AccessoryCopy { family: "Belt".into(), option, attach: Some(0), depth: Some(0), sides: 1, ..Default::default() };
    ch.copies = vec![copy(4), copy(2)];
    assert_eq!(tiles(&e.build(&ch)), 0);
    ch.copies[1].patterns = dots();
    let own = tiles(&e.build(&ch));
    assert!(own > 0, "the copy's layer");
    ch.copies.insert(0, copy(1));
    assert_eq!(tiles(&e.build(&ch)), own, "it follows its copy, not its number");
    // every family: a layer on colour 1 lands on some of its items
    for f in &e.pack().accessories {
        let hits = (0..f.options.len().min(12) as u32).filter(|o| {
            ch.copies = vec![AccessoryCopy { family: f.name.clone(), option: *o, patterns: dots(), ..Default::default() }];
            tiles(&e.build(&ch)) > 0
        }).count();
        assert!(hits > 0, "{}: no pattern on any item", f.name);
    }
}
