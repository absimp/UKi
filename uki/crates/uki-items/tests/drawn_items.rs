//! Items drawn by hand on the real pack (skipped without one): a line named `line` in a trouser hips frame where the
//! source has none stays in the picture, and an item from scratch starts in the colours it is drawn in.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_format::PackHeader;
use uki_items::{load_stack, AddOn};

#[test]
fn drawn_items() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("drawn_items: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let id = base.stack_id().to_string();
    let hips = "chara/dou/dou_Skirt/Zubon/Zubon0";
    let items = format!(r#"{{ "add": [
        {{ "id": "hips", "based_on": "{id}:Pants/4", "slots": {{ "{hips}": {{ "2": "a.svg", "3": "a.svg" }} }} }},
        {{ "id": "bow", "based_on": "{id}:Ribon/102", "scratch": true, "slots": {{ "~Ribon/ribon0": {{ "1": "a.svg" }} }} }},
        {{ "id": "boot", "based_on": "{id}:RightShoe/0", "scratch": true, "color_names": ["Leather", "Sole", "Lining", "Laces"], "slots": {{ "chara/ashi0/foot/actual/foot/Kutu": {{ "2": "b.svg" }} }} }},
        {{ "id": "bag", "based_on": "{id}:Ribon/102", "slots": {{ "~Ribon/ribon0": {{ "1": "c.svg" }} }} }},
        {{ "id": "hoof", "based_on": "{id}:RightShoe/0", "scratch": true, "slots": {{ "chara/ashi0/foot/actual/foot/Kutu": {{ "2": "a.svg" }} }} }} ] }}"#);
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path id="fill1" fill="#12ab34" d="M0 0H30V30H0Z"/><path id="line" fill="none" stroke="#000" d="M0 0H30V30H0Z"/></svg>"##;
    let files = BTreeMap::from([("items.json".to_string(), items.into_bytes()), ("a.svg".to_string(), svg.to_vec()),
        ("b.svg".to_string(), br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path id="fill1" fill="#12ab34" d="M0 0H30V30H0Z"/><path id="laces-front" fill="#aa0011" d="M0 0H9V9H0Z"/><path id="laces-back" fill="#aa0011" d="M9 9H20V20H9Z"/></svg>"##.to_vec()),
        ("c.svg".to_string(), br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><path id="fill1" fill="#12ab34" d="M0 0H30V30H0Z"/><path id="fill5" fill="#0000dd" d="M0 0H9V9H0Z"/></svg>"##.to_vec())]);
    let a = AddOn { header: PackHeader { id: "t.drawn".into(), version: "1.0".into(), ..Default::default() }, files };
    let (pack, report) = load_stack(base, vec![a], None);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let named = |x: &str| pack.stack.items.iter().find(|i| i.id == x).map(|i| (i.tab.clone(), i.option)).expect("item");
    let (tab, o) = named("t.drawn:hips");
    let ti = pack.tabs.iter().position(|t| t.name == tab).unwrap();
    let names = |f: u16| uki_items::frame_pieces(&pack, ti, o, hips, f).unwrap().into_iter().map(|p| p.0).collect::<Vec<_>>();
    assert!(names(2).contains(&"sen".to_string()), "the frame with KKL's own line keeps its name: {:?}", names(2));
    assert!(names(3).contains(&"sen_1".to_string()), "a line where the source has none is its own: {:?}", names(3));
    let green = uki_format::art::Rgba(0x12, 0xab, 0x34, 255);
    let (fam, o) = named("t.drawn:bow");
    assert_eq!(pack.accessories.iter().find(|f| f.name == fam).unwrap().default_colors[o as usize][0], Some(green));
    // colours past the game's three, by name and by number: their own slot, the art's colour as the default, painted
    let (tab, o) = named("t.drawn:boot");
    let (bow, b) = named("t.drawn:bag");
    assert_eq!(pack.stack.items.iter().find(|i| i.id == "t.drawn:boot").unwrap().color_names[3], "Laces");
    let e = uki_engine::Engine::new(pack.clone());
    let red = uki_format::art::Rgba(0xaa, 0, 0x11, 255);
    assert_eq!(e.default_color(&tab, o, 3), Some(red));
    assert_eq!(e.default_copy_color(&bow, b, 4), Some(uki_format::art::Rgba(0, 0, 0xdd, 255)));
    let mut ch = e.default_character();
    ch.options.insert(tab.clone(), o);
    ch.worn.insert(tab.clone(), true);
    ch.copies = vec![uki_engine::AccessoryCopy { family: bow.clone(), option: b, attach: Some(0), depth: Some(0), sides: 1, ..Default::default() }];
    // (every tint whose colour is exactly this one)
    fn count(n: &uki_format::RigNode, c: [f32; 3]) -> usize {
        n.props.tint.is_some_and(|t| t.add[..3] == c && t.mult[0] == 0.0) as usize + n.children.iter().map(|x| count(x, c)).sum::<usize>()
    }
    assert_eq!(count(&e.build(&ch), [1.0, 2.0, 3.0]), 0);
    let mut boot = vec![None; 4];
    boot[3] = Some(uki_format::art::Rgba(1, 2, 3, 255));
    ch.colors.insert(tab.clone(), boot);
    assert_eq!(count(&e.build(&ch), [1.0, 2.0, 3.0]), 2, "both laces take the one colour");
    uki_format::set_color(&mut ch.copies[0].colors, 4, Some(uki_format::art::Rgba(4, 5, 6, 255)));
    assert_eq!(count(&e.build(&ch), [4.0, 5.0, 6.0]), 1, "the bag's fifth colour");
    let (tab, o) = named("t.drawn:hoof");
    assert_eq!(pack.tabs.iter().find(|t| t.name == tab).unwrap().default_colors[o as usize][0], green);
}
