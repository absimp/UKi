//! Effects on the real pack (skipped without one): an add-on's own frames, colours and place; the game's effects as list
//! entries draw what its switches draw; an unknown place or a missing file is reported.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{EffectUse, Engine};
use uki_format::{PackHeader, Rgba};
use uki_items::{load_stack, AddOn};

#[test]
fn effects() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("effects: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    assert!(!base.stack.effects.is_empty(), "the pack has effects");
    let own = base.stack.effects.len();
    let items = r#"{ "effects": [
        { "id": "puff", "label": "Puff", "frames": ["a.svg", "", "b.svg", "a.svg"], "frame": 3, "place": "AboveHead", "color_names": ["Smoke"] },
        { "id": "far", "frames": ["a.svg"], "place": "Moon" },
        { "id": "lost", "frames": ["gone.svg"] } ] }"#;
    let a = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-10 -10 20 20"><rect id="smoke" x="-5" y="-5" width="10" height="10" fill="#00ff00"/></svg>"##;
    let b = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 20 20"><rect id="fill1" x="0" y="0" width="20" height="20" fill="#00ff00"/></svg>"##;
    let add = AddOn { header: PackHeader { id: "t.fx".into(), version: "1.0".into(), ..Default::default() },
        files: BTreeMap::from([("items.json".to_string(), items.as_bytes().to_vec()), ("a.svg".to_string(), a.to_vec()), ("b.svg".to_string(), b.to_vec())]) };
    let (pack, report) = load_stack(base, vec![add], None);
    assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    assert!(report.errors[0].starts_with("t.fx:far: no place Moon") && report.errors[1].starts_with("t.fx:lost"), "{:?}", report.errors);
    // (kept through the pack file)
    let pack = uki_format::Pack::from_bytes(&pack.to_bytes()).unwrap();
    assert_eq!(pack.stack.effects.len(), own + 1);
    let place = pack.stack.effect_places.iter().find(|p| p.name == "AboveHead").unwrap().clone();
    let e = Engine::new(pack);
    let def = e.effect("t.fx:puff").unwrap();
    assert_eq!((def.frames, def.frame, def.colors[0]), (4, 3, Some(Rgba(0, 255, 0, 255))));
    let show = |u: EffectUse| {
        let mut ch = e.default_character();
        ch.effects = vec![EffectUse { effect: "t.fx:puff".into(), ..u }];
        let t = e.build(&ch);
        let at = format!("{}/effect0_0", place.parent);
        let (b, _) = e.node_bounds_debug(&t, &at);
        (b, t.find(&at).and_then(|n| n.children.first()).and_then(|n| n.props.tint).map(|t| [t.add[0], t.add[1], t.add[2]]))
    };
    let near = |b: [f32; 4], x: f32, y: f32, half: f32| b.iter().zip([x - half, y - half, x + half, y + half]).all(|(p, q)| (p - q).abs() < 0.1);
    let (b, c) = show(EffectUse::default());
    assert!(near(b, place.x, place.y, 10.0), "its own frame, on its place: {b:?}");
    assert_eq!(c, None, "its art's own colour");
    let (b, c) = show(EffectUse { frame: Some(1), scale: 2.0, x: 7.0, colors: vec![Some(Rgba(255, 0, 0, 255))], ..Default::default() });
    assert!(near(b, place.x + 7.0, place.y, 10.0), "moved and twice as big: {b:?}");
    assert_eq!(c, Some([255.0, 0.0, 0.0]), "the character's colour");
    let empty = show(EffectUse { frame: Some(2), ..Default::default() }).0;
    assert!(empty[0] > empty[2], "an empty frame: {empty:?}");
    assert!(near(show(EffectUse { frame: Some(99), ..Default::default() }).0, place.x, place.y, 5.0), "past the end: the last");
    assert_eq!(e.effect_pieces("t.fx:puff", 3).unwrap().len(), 1);
    assert!(e.pack().stack.effects.iter().all(|d| !e.effect_pieces(&d.id, d.frames.max(1) / 2 + 1).unwrap().is_empty()), "art to draw from");
    // the game's own, as its switches and as list entries
    let mut ch = e.default_character();
    for d in e.pack().stack.effects.iter().filter(|d| !d.option.is_empty()) {
        *ch.options.entry(d.option.clone()).or_insert(0) |= 1 << d.bit;
    }
    let old = e.build(&ch);
    let mut new = ch.clone();
    e.effects_from_switches(&mut new);
    assert_eq!(new.effects.len(), own);
    assert!(new.options.keys().all(|k| !e.switch_tabs().contains(k)));
    assert!(e.build(&new) == old, "the same drawing");
    e.effects_to_switches(&mut new);
    assert!(new.effects.is_empty() && e.switch_tabs().iter().all(|t| new.options[t] == ch.options[t]), "and back");
}
