//! Tags, needs, reactions, borrowed colours and attachment points (`Stack::links`), on a base pack made here with
//! nothing of KKL's in it: a stick figure with empty places for clothes. Every item is drawn from scratch.
use std::collections::BTreeMap;
use uki_engine::{AccessoryCopy, CanvasSpec, Character, Engine, Image, RenderOptions};
use uki_format::art::{Affine, Art, Group, Node, Paint, Path, Rgba, Verb};
use uki_format::{Accessory, NodeKind, OptionSet, Pack, PackHeader, PieceRoles, Props, RigNode, Tab};
use uki_items::{load_stack, AddOn, Report};

fn rect(x: f32, y: f32, w: f32, h: f32, c: Rgba) -> Art {
    let path = Path { verbs: vec![Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close], points: vec![x, y, x + w, y, x + w, y + h, x, y + h] };
    Art { paths: vec![path], root: Group { children: vec![Node::Shape { path: 0, paint: Paint::Solid(c), stroke: None }], alpha: 1.0, ..Default::default() }, images: Vec::new() }
}

fn group(id: &str, depth: i32, children: Vec<RigNode>) -> RigNode {
    RigNode { id: id.into(), depth, children, ..Default::default() }
}

const SKIN: Rgba = Rgba(240, 200, 170, 255);

/// Head, trunk and arms; empty parts for shirt, scarf, jacket and belt. The jacket hangs in a part turned upside
/// down and doubled in size, as rigs do.
fn stick_figure() -> Pack {
    let shapes = vec![rect(-15.0, 10.0, 30.0, 30.0, SKIN), rect(-20.0, 40.0, 40.0, 80.0, SKIN), rect(-50.0, 45.0, 100.0, 12.0, SKIN)];
    let shape = |id: &str, i: u32| RigNode { id: id.into(), kind: NodeKind::Shape(i), depth: i as i32 + 1, ..Default::default() };
    let odd = Props { transform: Affine([2.0, 0.0, 0.0, -2.0, 0.0, 200.0]), ..Default::default() };
    let body = group("body", 1, vec![
        shape("head", 0), shape("trunk", 1), shape("arms", 2),
        group("shirt", 10, vec![]), group("shirt_sleeves", 11, vec![]), group("belt", 12, vec![]),
        RigNode { props: odd, ..group("jacket", 13, vec![]) }, group("scarf", 14, vec![]),
    ]);
    let tab = |name: &str| Tab { name: name.into(), category: "clothes".into(), label: name.into(), default: 0, options: vec![Vec::new()], color_slots: 3, bindings: vec![], toggles: vec![], default_colors: vec![],
        variants: vec![], worn: false, show: vec![], hide: vec![], slot_offset: vec![], slot_count: vec![], settings: vec![], part_of: None };
    let badge = Accessory { name: "Badge".into(), copy_id: "badge".into(), category: "clothes".into(), label: "Badge".into(), options: vec![], bindings: vec![], toggles: vec![], attach: vec![], default_attach: 0, default_depth: 0,
        sliders: vec![], frame_rules: vec![], copy_matrix: None, copy_place: None, holders: vec![], piece_rotation: None, default_colors: vec![], hide_rules: vec![], uncolored: vec![], line_pieces: vec![], rules: Default::default() };
    Pack {
        id: "stick".into(), version: "1".into(), shapes, base: group("", 0, vec![body]),
        tabs: ["Shirt", "Belt", "Jacket", "Scarf"].map(tab).to_vec(), accessories: vec![badge],
        piece_roles: PieceRoles { fill: vec!["color".into()], shade: vec!["kage".into()], line: vec!["sen".into()], ..Default::default() },
        layer_items: ["Shirt", "Belt", "Jacket", "Scarf", "Badge"].map(String::from).to_vec(),
        ..Default::default()
    }
}

fn svg(name: &str, x: i32, y: i32, w: i32, h: i32, c: &str) -> String {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 200 200"><rect id="{name}" x="0" y="0" width="{w}" height="{h}" transform="translate({x} {y})" fill="#{c}"/></svg>"##)
}

fn load(base: Pack, packs: &[(&str, &str, &[(&str, String)])]) -> (Pack, Report) {
    let addons = packs.iter().map(|(id, items, art)| {
        let mut files: BTreeMap<String, Vec<u8>> = art.iter().map(|(n, s)| (n.to_string(), s.clone().into_bytes())).collect();
        files.insert("items.json".into(), items.as_bytes().to_vec());
        AddOn { header: PackHeader { id: id.to_string(), version: "1".into(), ..Default::default() }, files }
    }).collect();
    load_stack(base, addons, None)
}

const CLOTHES: &str = r#"{ "add": [
  { "id": "long", "tab": "Shirt", "tags": ["shirt", "long-sleeves"],
    "slots": { "body/shirt": { "1": "shirt.svg" }, "body/shirt_sleeves": { "1": "sleeves.svg" } },
    "when": [ { "tag": "jacket", "hide": ["body/shirt_sleeves"] },
              { "tag": "tight", "slots": { "body/shirt": { "1": "slim.svg" } } },
              { "tag": "festive", "slots": { "body/shirt": { "1": "party.svg" } } } ],
    "points": { "chest": { "part": "body/shirt", "x": -10, "y": 60 } } },
  { "id": "short", "tab": "Shirt", "tags": ["shirt"], "slots": { "body/shirt": { "1": "shirt.svg" }, "body/shirt_sleeves": { "1": "cuffs.svg" } } },
  { "id": "copy", "based_on": "t.clothes:long", "slots": { "body/shirt": { "1": "shirt.svg" } } },
  { "id": "jacket", "tab": "Jacket", "tags": ["jacket"], "slots": { "body/jacket": { "1": "jacket.svg" } },
    "points": { "chest": { "part": "body/jacket", "x": 10, "y": 60 } } },
  { "id": "tight-belt", "tab": "Belt", "tags": ["belt", "tight"], "slots": { "body/belt": { "1": "belt.svg" } },
    "borrows": [ { "slot": 0, "from": "jacket", "color": 0 } ] },
  { "id": "loop-belt", "tab": "Belt", "tags": ["belt"], "slots": { "body/belt": { "1": "belt.svg" } }, "borrows": [ { "from": "scarf" } ] },
  { "id": "scarf", "tab": "Scarf", "tags": ["scarf", "festive"], "needs": ["jacket"], "slots": { "body/scarf": { "1": "scarf.svg" } } },
  { "id": "loop-scarf", "tab": "Scarf", "tags": ["scarf"], "needs": ["belt"], "slots": { "body/scarf": { "1": "scarf.svg" } }, "borrows": [ { "from": "belt" } ] },
  { "id": "own-need", "tab": "Scarf", "tags": ["odd"], "needs": ["odd"], "slots": { "body/scarf": { "1": "scarf.svg" } } },
  { "id": "badge", "tab": "Badge", "attach": "chest", "slots": { "~badge/pin": { "1": "badge.svg" } } },
  { "id": "ribbon", "tab": "Badge", "needs": ["scarf"], "tags": ["ribbon"], "attach": "chest", "slots": { "~badge/pin": { "1": "badge.svg" } } }
] }"#;

const SHIRT: [u8; 3] = [0x20, 0x40, 0xC0];
const SLEEVE: [u8; 3] = [0x20, 0x41, 0xC1];
const SLIM: [u8; 3] = [0x10, 0x20, 0x60];
const PARTY: [u8; 3] = [0x90, 0x20, 0xA0];
const JACKET: [u8; 3] = [0x30, 0x90, 0x30];
const BELT: [u8; 3] = [0x80, 0x50, 0x10];
const SCARF: [u8; 3] = [0xD0, 0x30, 0x30];
const BADGE: [u8; 3] = [0xF0, 0xE0, 0x10];

fn art() -> Vec<(&'static str, String)> {
    let h = |c: [u8; 3]| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    vec![
        ("shirt.svg", svg("fill1", -20, 40, 40, 70, &h(SHIRT))), ("sleeves.svg", svg("cloth", -50, 45, 100, 12, &h(SLEEVE))), ("cuffs.svg", svg("cloth", -30, 45, 60, 12, &h(SLEEVE))),
        ("slim.svg", svg("fill1", -16, 40, 32, 70, &h(SLIM))), ("party.svg", svg("fill1", -20, 40, 40, 70, &h(PARTY))),
        // (its part is upside down and doubled: y 40..90 there is 20..120 here)
        ("jacket.svg", svg("fill1", 0, 40, 12, 50, &h(JACKET))),
        ("belt.svg", svg("fill1", -20, 100, 20, 8, &h(BELT))), ("scarf.svg", svg("fill1", -20, 36, 40, 6, &h(SCARF))), ("badge.svg", svg("fill1", -3, -3, 6, 6, &h(BADGE))),
    ]
}

fn opt() -> RenderOptions {
    RenderOptions { scale: 1.0, padding: 0, threads: 1, focus: None, canvas: Some(CanvasSpec { width: 160, height: 160, x: 80.0, y: 10.0 }) }
}

fn count(i: &Image, c: [u8; 3]) -> usize {
    i.rgba.chunks_exact(4).filter(|p| p[3] == 255 && p[..3] == c).count()
}

/// Middle of the pixels of one colour, in the character's coordinates.
fn middle(i: &Image, c: [u8; 3]) -> Option<(f32, f32)> {
    let at: Vec<(f32, f32)> = i.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] == 255 && p[..3] == c).map(|(k, _)| ((k as u32 % i.width) as f32 - 79.5, (k as u32 / i.width) as f32 - 9.5)).collect();
    let n = at.len() as f32;
    (n > 0.0).then(|| (at.iter().map(|p| p.0).sum::<f32>() / n, at.iter().map(|p| p.1).sum::<f32>() / n))
}

fn wear(e: &Engine, items: &[&str]) -> Character {
    let mut ch = e.default_character();
    for i in items {
        let (tab, option) = e.item_by_name(&format!("t.clothes:{i}")).unwrap_or_else(|| panic!("no item {i}"));
        if tab == "Badge" {
            ch.copies.push(AccessoryCopy { family: tab, option, ..Default::default() });
        } else {
            ch.options.insert(tab, option);
        }
    }
    ch
}

fn engine() -> Engine {
    let art = art();
    let (pack, report) = load(stick_figure(), &[("t.clothes", CLOTHES, &art)]);
    assert!(report.errors.is_empty() && report.skipped.is_empty(), "{report:?}");
    // the links are part of the saved pack
    let back = Pack::from_bytes(&pack.to_bytes()).unwrap();
    assert_eq!(back.stack, pack.stack);
    Engine::new(back)
}

#[test]
fn reactions() {
    let e = engine();
    let draw = |items: &[&str]| e.render(&wear(&e, items), &opt());
    let long = draw(&["long"]);
    assert!(count(&long, SHIRT) > 1500 && count(&long, SLEEVE) > 900, "{} {}", count(&long, SHIRT), count(&long, SLEEVE));
    let short = draw(&["short"]);
    assert!(count(&short, SLEEVE) > 300 && count(&short, SLEEVE) < count(&long, SLEEVE));
    // the jacket hides the long sleeves (the skin of the arms shows again), not the short shirt's, which says nothing
    let under = draw(&["long", "jacket"]);
    assert_eq!(count(&under, SLEEVE), 0);
    assert!(count(&under, JACKET) > 1500 && count(&under, SHIRT) > 500);
    assert!(count(&draw(&["short", "jacket"]), SLEEVE) > 100);
    // the copy takes the tags of the item it is based on, not its reactions
    assert!(count(&draw(&["copy", "jacket"]), SLEEVE) > 100);
    // other art; of two that hold the later wins; order of the clothes does not matter
    let slim = draw(&["long", "loop-belt"]);
    assert_eq!(count(&slim, SLIM), 0);
    let slim = draw(&["long", "tight-belt"]);
    assert!(count(&slim, SLIM) > 1500 && count(&slim, SHIRT) == 0);
    let party = draw(&["scarf", "tight-belt", "jacket", "long"]);
    assert!(count(&party, PARTY) > 500 && count(&party, SLIM) == 0 && count(&party, SLEEVE) == 0);
    // a colour the character gives goes to the other art too
    let mut ch = wear(&e, &["long", "tight-belt"]);
    ch.colors.insert("Shirt".into(), vec![Some(Rgba(1, 2, 3, 255))]);
    assert!(count(&e.render(&ch, &opt()), [1, 2, 3]) > 1500);
}

#[test]
fn needs() {
    let e = engine();
    let draw = |items: &[&str]| e.render(&wear(&e, items), &opt());
    assert_eq!(count(&draw(&["scarf"]), SCARF), 0);
    assert!(draw(&["scarf"]).rgba == draw(&[]).rgba);
    assert!(count(&draw(&["scarf", "jacket"]), SCARF) > 200);
    // a tag goes with the item that had it: the ribbon needs the scarf, the scarf the jacket
    assert_eq!(count(&draw(&["long", "scarf", "ribbon"]), BADGE), 0);
    assert!(count(&draw(&["long", "scarf", "jacket", "ribbon"]), BADGE) > 20);
    assert_eq!(count(&draw(&["own-need"]), SCARF), 0);
    // the character is not changed: the scarf is back with the jacket
    let mut ch = wear(&e, &["scarf", "jacket"]);
    ch.worn.insert("Jacket".into(), false);
    assert_eq!(count(&e.render(&ch, &opt()), SCARF), 0);
    ch.worn.insert("Jacket".into(), true);
    assert!(count(&e.render(&ch, &opt()), SCARF) > 200);
}

#[test]
fn borrowed_colours() {
    let e = engine();
    let mut ch = wear(&e, &["tight-belt"]);
    let belt = |ch: &Character, c: [u8; 3]| count(&e.render(ch, &opt()), c);
    assert!(belt(&ch, BELT) > 100, "nobody lends: its own");
    ch.options.extend(wear(&e, &["jacket"]).options);
    assert_eq!(belt(&ch, BELT), 0, "the jacket's default colour");
    ch.colors.insert("Jacket".into(), vec![Some(Rgba(9, 8, 7, 255))]);
    let all = belt(&ch, [9, 8, 7]);
    ch.colors.insert("Belt".into(), vec![Some(Rgba(70, 80, 90, 255))]);
    assert!(belt(&ch, [70, 80, 90]) > 100 && belt(&ch, [9, 8, 7]) < all, "its own colour, once set");
    // two that borrow from each other: both defaults
    let ch = wear(&e, &["loop-belt", "loop-scarf"]);
    assert!(belt(&ch, BELT) > 100 && belt(&ch, SCARF) > 200);
}

#[test]
fn places() {
    let e = engine();
    let at = |items: &[&str]| middle(&e.render(&wear(&e, items), &opt()), BADGE);
    let near = |a: Option<(f32, f32)>, b: (f32, f32)| a.is_some_and(|a| (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6);
    assert_eq!(at(&["badge"]), None);
    assert_eq!(at(&["short", "badge"]), None);
    assert!(near(at(&["long", "badge"]), (-10.0, 60.0)), "{:?}", at(&["long", "badge"]));
    // the jacket is on top: (10, 60) in its doubled, upside down part; the badge keeps its size
    assert!(near(at(&["long", "badge", "jacket"]), (20.0, 80.0)), "{:?}", at(&["long", "badge", "jacket"]));
    let n = |items: &[&str]| count(&e.render(&wear(&e, items), &opt()), BADGE);
    assert_eq!(n(&["long", "badge"]), 36);
    assert_eq!(n(&["long", "badge", "jacket"]), 36);
}

#[test]
fn layers_stack_to_the_picture() {
    let e = engine();
    let ch = wear(&e, &["long", "jacket", "scarf", "tight-belt", "badge"]);
    let items = e.layer_items().to_vec();
    let l = e.render_layers(&ch, &opt(), &items);
    let whole = e.render(&ch, &opt());
    let mut px = vec![[0u8; 4]; (l.width * l.height) as usize];
    for x in l.layers.iter().filter(|x| x.under.is_empty()) {
        for (k, p) in x.image.rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] == 255) {
            let (i, j) = (k as u32 % x.image.width + x.x, k as u32 / x.image.width + x.y);
            px[(j * l.width + i) as usize].copy_from_slice(p);
        }
    }
    let off = px.iter().zip(whole.rgba.chunks_exact(4)).filter(|(a, b)| b[3] == 255 && a[..] != b[..]).count();
    assert_eq!(off, 0);
    let owner = |c: [u8; 3]| l.layers.iter().filter(|x| x.under.is_empty() && count(&x.image, c) > 0).map(|x| x.owner.clone().unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(owner(BADGE), ["Badge:0"]);
    assert_eq!(owner(SCARF), ["Scarf"]);
    assert_eq!(owner(PARTY), ["Shirt"]);
    // the sleeves the jacket hides come as a layer under it
    assert!(l.layers.iter().any(|x| x.under == ["Jacket"] && x.owner.as_deref() == Some("Shirt") && count(&x.image, SLEEVE) > 0));
}

/// Editors draw an item on its own terms: needs met, no reactions, no place to sit on asked for.
#[test]
fn drawn_anyway() {
    let e = engine();
    let draw = |items: &[&str], anyway: &[&str]| {
        let mut ch = wear(&e, items);
        ch.draw_anyway = anyway.iter().map(|s| s.to_string()).collect();
        e.render(&ch, &opt())
    };
    assert!(count(&draw(&["scarf"], &["Scarf"]), SCARF) > 200);
    assert_eq!(count(&draw(&["scarf"], &["Shirt"]), SCARF), 0);
    // the party art the scarf brings out stays away
    assert!(count(&draw(&["long", "jacket", "scarf"], &[]), PARTY) > 0);
    assert_eq!(count(&draw(&["long", "jacket", "scarf"], &["Shirt"]), PARTY), 0);
}

/// A pack's own rules can ask for tags.
#[test]
fn formulas_read_tags() {
    let mut base = stick_figure();
    base.stages.insert("pieces".into(), vec!["".into()]);
    let rule: OptionSet = serde_json::from_value(serde_json::json!({ "path": "body/arms", "field": "hide", "expr": "tag('long-sleeves') && !tag(Jacket, 'long-sleeves') && !tag('no-such-tag')" })).unwrap();
    uki_format::expr::check_rule(rule.expr.as_deref().unwrap()).unwrap();
    base.option_sets.push(rule);
    let art = art();
    let e = Engine::new(load(base, &[("t.clothes", CLOTHES, &art)]).0);
    let skin = |items: &[&str]| count(&e.render(&wear(&e, items), &opt()), [SKIN.0, SKIN.1, SKIN.2]);
    assert!(skin(&[]) > skin(&["short"]), "{} {}", skin(&[]), skin(&["short"]));
    let bare = 30 * 30 + 40 * 80;
    // (long sleeves cover the arms, and then the rule hides them: under the jacket only the trunk and head are left)
    assert!(skin(&["copy", "jacket"]) < bare && skin(&["short", "jacket"]) > skin(&["copy", "jacket"]) + 200, "{} {}", skin(&["short", "jacket"]), skin(&["copy", "jacket"]));
}

#[test]
fn a_later_pack_overrides_and_faults_are_told() {
    let art = art();
    let over = r#"{ "override": [ { "item": "t.clothes:jacket", "slots": { "body/jacket": { "1": "jacket.svg" } }, "tags": ["coat"] } ],
        "add": [ { "id": "bad", "tab": "Shirt", "slots": { "body/nowhere": { "1": "shirt.svg" } } },
                 { "id": "bad2", "tab": "Shirt", "attach": "chest", "slots": { "body/shirt": { "1": "shirt.svg" } } } ] }"#;
    let (pack, report) = load(stick_figure(), &[("t.clothes", CLOTHES, &art), ("t.over", over, &art)]);
    assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    let e = Engine::new(pack);
    let img = e.render(&wear(&e, &["long", "jacket", "scarf"]), &opt());
    assert!(count(&img, SLEEVE) > 100 && count(&img, SCARF) == 0, "no longer a jacket");
}
