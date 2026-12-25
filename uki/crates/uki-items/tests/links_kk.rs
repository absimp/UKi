//! Items that react to the game's own by tag, on the real pack (skipped without one): a boot with other art under a
//! jacket, a bow drawn only while a belt is worn, and what the pack's tags say about the default outfit.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{AccessoryCopy, Engine};
use uki_format::{PackHeader, Rgba};
use uki_items::{load_stack, AddOn};

#[test]
fn react_to_the_games_items() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("links_kk: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let mut base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    if let Ok(t) = std::fs::read_to_string(here.join("../../../data/tags.json")) {
        base.set_tags(&t).expect("tags.json");
    }
    assert!(!base.stack.links.is_empty(), "the pack has no tags (uki-pack set-tags)");
    let id = base.stack_id().to_string();
    let shoe = "chara/ashi0/foot/actual/foot/Kutu";
    let items = format!(r#"{{ "add": [
        {{ "id": "boot", "based_on": "{id}:RightShoe/0", "scratch": true, "slots": {{ "{shoe}": {{ "2": "green.svg" }} }},
           "when": [ {{ "tag": "jacket", "slots": {{ "{shoe}": {{ "2": "blue.svg" }} }} }}, {{ "tag": "high-collar", "hide": ["{shoe}"] }} ] }},
        {{ "id": "bow", "based_on": "{id}:Ribon/102", "scratch": true, "needs": ["belt"], "slots": {{ "~Ribon/ribon0": {{ "1": "red.svg" }} }} }},
        {{ "id": "free", "based_on": "{id}:Ribon/102", "scratch": true, "slots": {{ "~Ribon/ribon0": {{ "1": "red.svg" }} }} }} ] }}"#);
    let svg = |c: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path id="fill5" fill="#{c}" d="M0 0H30V30H0Z"/></svg>"##).into_bytes();
    let files = BTreeMap::from([("items.json".to_string(), items.into_bytes()), ("green.svg".into(), svg("12ab34")), ("blue.svg".into(), svg("0000dd")), ("red.svg".into(), svg("aa0011"))]);
    let a = AddOn { header: PackHeader { id: "t.links".into(), version: "1.0".into(), ..Default::default() }, files };
    let (pack, report) = load_stack(base, vec![a], None);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let named = |x: &str| pack.stack.items.iter().find(|i| i.id == x).map(|i| (i.tab.clone(), i.option)).expect("item");
    let ((tab, boot), (fam, bow), (_, free)) = (named("t.links:boot"), named("t.links:bow"), named("t.links:free"));
    // the same boot by its own tags: those of the shoe it is made from
    assert!(pack.stack.links.iter().any(|l| l.tab == tab && l.option == boot && l.tags.iter().any(|t| t == "shoes")));
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    ch.options.insert(tab.clone(), boot);
    ch.worn.insert(tab, true);
    ch.copies = vec![AccessoryCopy { family: fam, option: bow, attach: Some(0), depth: Some(2), sides: 1, ..Default::default() }];
    let seen = |ch: &uki_engine::Character| {
        let img = e.render(ch, &uki_engine::RenderOptions { scale: 2.0, ..Default::default() });
        [Rgba(0x12, 0xab, 0x34, 255), Rgba(0, 0, 0xdd, 255), Rgba(0xaa, 0, 0x11, 255)].map(|c| img.rgba.chunks_exact(4).filter(|p| *p == [c.0, c.1, c.2, 255]).count() > 5)
    };
    ch.worn.insert("Seihuku".into(), true);
    assert_eq!(seen(&ch), [false, true, false], "a jacket: the boot's other art; no belt: no bow");
    ch.worn.insert("Seihuku".into(), false);
    assert_eq!(seen(&ch), [true, false, false], "no jacket: the boot as drawn");
    let mut twin = ch.clone();
    twin.copies[0].option = free;
    assert_eq!(seen(&twin), [true, false, true], "the same bow without the need shows");
    ch.copies.push(AccessoryCopy { family: "Belt".into(), ..Default::default() });
    assert_eq!(seen(&ch), [true, false, true], "a belt: the bow shows");
    ch.worn.insert("Tsyatu".into(), true);
    ch.options.insert("Tsyatu".into(), 4);
    assert_eq!(seen(&ch), [false, false, true], "a turtleneck: the boot is hidden");
}
