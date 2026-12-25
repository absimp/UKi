//! Item templates on the real pack (skipped without one): a tab's template, a skirt based on a KKL skirt with one
//! frame redrawn, a skirt and a hairstyle from scratch; they draw, and rules read them as their source item.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::PackHeader;
use uki_items::{load_stack, template, AddOn};

#[test]
fn template_items() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("template: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let skirt = base.tabs.iter().position(|t| t.name == "Skirt").unwrap();
    let t = template(&base, skirt);
    // long skirts (22 frames per half) are the most common kind; short ones (4 frames) another
    let names: Vec<(&str, usize)> = t.kinds[0].slots.iter().map(|s| (s.path.rsplit('/').next().unwrap(), s.frames)).collect();
    assert!(names.contains(&("skirt0", 22)) && names.contains(&("skirt1", 22)), "{names:?}");
    // (its plain pieces beside the halves are parts too, one frame each)
    assert!(t.kinds.iter().any(|k| k.items.contains(&9) && k.slots.iter().filter(|s| s.path.ends_with("skirt0") || s.path.ends_with("skirt1")).all(|s| s.frames == 4)));
    let t = &t.kinds[0];
    let hair = base.tabs.iter().position(|t| t.name == "Hair").unwrap();
    let th = template(&base, hair);
    let th = &th.kinds[0];
    let s0 = t.slots.iter().find(|s| s.path.ends_with("skirt0")).unwrap().path.clone();
    let s1 = t.slots.iter().find(|s| s.path.ends_with("skirt1")).unwrap().path.clone();
    let h0 = th.slots[0].path.clone();
    let all22: String = (1..=22).map(|f| format!("\"{f}\": \"cone.svg\"")).collect::<Vec<_>>().join(", ");
    let items = format!(r#"{{ "add": [
        {{ "id": "five", "label": "Skirt 5, frame 1 redrawn", "based_on": "kk:Skirt/5", "slots": {{ "{s0}": {{ {all22} }} }} }},
        {{ "id": "short", "based_on": "kk:Skirt/9", "scratch": true, "slots": {{ "{s0}": {{ "1": "cone.svg" }} }} }},
        {{ "id": "plain", "tab": "Skirt", "slots": {{ "{s0}": {{ "1": "cone.svg" }}, "{s1}": {{ "1": "ball.svg" }} }} }},
        {{ "id": "bob", "tab": "Hair", "slots": {{ "{h0}": {{ "1": "ball.svg" }} }} }}
    ] }}"#);
    let fix = here.join("tests/fixture");
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), items.into_bytes());
    for f in ["cone.svg", "ball.svg"] {
        files.insert(f.to_string(), std::fs::read(fix.join(f)).unwrap());
    }
    let a = AddOn { header: PackHeader { id: "t.tpl".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    assert_eq!(a.referenced().unwrap(), vec!["kk".to_string()]);
    let (pack, report) = load_stack(base, vec![a], None);
    assert!(report.errors.is_empty() && report.loaded.len() == 1, "{report:?}");
    assert_eq!(pack.stack.rule_as.len(), 4);
    let e = Engine::new(pack);
    let opt = RenderOptions { scale: 0.5, padding: 0, threads: 1, focus: None, canvas: None };
    let pic = |tab: &str, o: Option<u32>| {
        let mut ch = e.default_character();
        if let Some(o) = o {
            ch.options.insert(tab.into(), o);
        }
        e.render(&ch, &opt).rgba
    };
    let plain = pic("Skirt", None);
    for id in ["t.tpl:five", "t.tpl:short", "t.tpl:plain", "t.tpl:bob"] {
        let (tab, o) = e.item_by_name(id).unwrap();
        let p = pic(&tab, Some(o));
        assert!(p != plain, "{id} draws something");
    }
    // based on skirt 5 with one half redrawn: differs from skirt 5 itself
    let (_, five) = e.item_by_name("t.tpl:five").unwrap();
    assert!(pic("Skirt", Some(five)) != pic("Skirt", Some(5)), "redrawn half shows");

    // round trip: every frame of both halves of skirt 5 exported as SVG and read back as a new item = skirt 5's picture
    let pack = e.pack().clone();
    let mut files = BTreeMap::new();
    let mut slots = String::new();
    for sp in [&s0, &s1] {
        let mut frames = Vec::new();
        for f in 1..=22u16 {
            let pieces = uki_items::frame_pieces(&pack, skirt, 5, sp, f).unwrap();
            let name = format!("{}_{f}.svg", sp.rsplit('/').next().unwrap());
            files.insert(name.clone(), e.pieces_svg(&pieces).into_bytes());
            frames.push(format!("\"{f}\": \"{name}\""));
        }
        slots.push_str(&format!("{}\"{sp}\": {{ {} }}", if slots.is_empty() { "" } else { ", " }, frames.join(", ")));
    }
    files.insert("items.json".into(), format!(r#"{{ "add": [ {{ "id": "copy", "based_on": "kk:Skirt/5", "slots": {{ {slots} }} }} ] }}"#).into_bytes());
    let a = AddOn { header: PackHeader { id: "t.rt".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(pack, vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let e = Engine::new(pack);
    let (_, copy) = e.item_by_name("t.rt:copy").unwrap();
    for legs in [None, Some(("Ashi", 3)), Some(("Ashi", 12))] {
        let mut ch = e.default_character();
        if let Some((k, v)) = legs { ch.options.insert(k.into(), v); }
        ch.options.insert("Skirt".into(), 5);
        let a = e.render(&ch, &opt);
        ch.options.insert("Skirt".into(), copy);
        let b = e.render(&ch, &opt);
        assert_eq!((a.width, a.height), (b.width, b.height));
        let off = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
        if let Ok(d) = std::env::var("UKI_SHOTS") {
            std::fs::write(format!("{d}/rt_a.png"), a.to_png()).unwrap();
            std::fs::write(format!("{d}/rt_b.png"), b.to_png()).unwrap();
        }
        assert_eq!(off, 0, "{legs:?}: pixels off");
    }

    // an override of a base item, based on itself, one frame redrawn (what "edit a read-only item" writes)
    let base2 = uki_format::Pack::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
    let mut files = BTreeMap::new();
    files.insert("c.svg".to_string(), std::fs::read(fix.join("cone.svg")).unwrap());
    // only the frame the default pose shows
    let all = "\"2\": \"c.svg\"".to_string();
    files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "kk:Skirt/5", "based_on": "kk:Skirt/5", "slots": {{ "{s0}": {{ {all} }} }} }} ] }}"#).into_bytes());
    let before = Engine::new(base2.clone());
    let a = AddOn { header: PackHeader { id: "kk.changes".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(base2, vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let after = Engine::new(pack);
    let mut ch = after.default_character();
    ch.options.insert("Skirt".into(), 5);
    assert!(before.render(&ch, &opt).rgba != after.render(&ch, &opt).rgba, "override shows");

    // a hairstyle is one part of single pieces; exported and read back it draws as before
    let base3 = uki_format::Pack::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
    let e3 = Engine::new(base3.clone());
    let hair_slots = uki_items::item_slots(&base3, hair, 3);
    // the pieces (one part), the outline sprite and, since 2026-12-09, the plain pieces beside a nested clip (the
    // highlight group): not one part per Kisekae sub-group
    assert!(hair_slots.len() <= 4 && hair_slots.iter().any(|s| s.path == "chara/head/hair"), "hair parts: {:?}", hair_slots.iter().map(|s| &s.path).collect::<Vec<_>>());
    let mut files = BTreeMap::new();
    let mut slots = Vec::new();
    for (k, sl) in hair_slots.iter().enumerate() {
        let pieces = uki_items::frame_pieces(&base3, hair, 3, &sl.path, 1).unwrap();
        files.insert(format!("h{k}.svg"), e3.pieces_svg(&pieces).into_bytes());
        slots.push(format!("\"{}\": {{ \"1\": \"h{k}.svg\" }}", sl.path));
    }
    files.insert("items.json".into(), format!(r#"{{ "add": [ {{ "id": "h", "based_on": "kk:Hair/3", "slots": {{ {} }} }} ] }}"#, slots.join(", ")).into_bytes());
    let a = AddOn { header: PackHeader { id: "t.h".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(base3, vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let e4 = Engine::new(pack);
    let (_, h) = e4.item_by_name("t.h:h").unwrap();
    let mut ch = e4.default_character();
    ch.options.insert("Hair".into(), 3);
    let a = e4.render(&ch, &opt);
    ch.options.insert("Hair".into(), h);
    let b = e4.render(&ch, &opt);
    let off = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
    if let Ok(d) = std::env::var("UKI_SHOTS") {
        std::fs::write(format!("{d}/hair_a.png"), a.to_png()).unwrap();
        std::fs::write(format!("{d}/hair_b.png"), b.to_png()).unwrap();
    }
    // outline strokes come back a little thinner or thicker: edges only (shapes and colours match)
    assert!(off < 300, "hair round trip: {off} pixels off");
}

/// An item drawn in a colour its source does not have (`fill3` on glove 16, which has two) has that colour.
#[test]
fn colour_added_by_the_art() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("template: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let item = |id: &str| format!(r#"{{ "id": "{id}", "based_on": "kk:RightGlove/15", "slots": {{ "chara/handm1_0/hand/arm0/hand/actual": {{ "1": "{id}.svg" }} }} }}"#);
    let svg = |name: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><path id="{name}" fill="#fff" d="M0 0L9 0L9 9Z"/></svg>"##).into_bytes();
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), format!(r#"{{ "add": [{}, {}] }}"#, item("two"), item("three")).into_bytes());
    files.insert("two.svg".to_string(), svg("fill2"));
    files.insert("three.svg".to_string(), svg("fill3"));
    let a = AddOn { header: PackHeader { id: "t.col".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(uki_format::Pack::from_bytes(&bytes).expect("pack"), vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let t = pack.tabs.iter().find(|t| t.name == "Glove0").unwrap();
    let n = t.slot_count.len();
    assert_eq!((t.slot_count[15], &t.slot_count[n - 2..]), (2, &[2, 3][..]));
}

/// A shirt's body has another symbol per Shirt Length: each has its own key, art saved under it shows at that length
/// only, and a new piece in it takes the item's colour.
#[test]
fn art_per_shirt_length() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("template: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let ti = base.tabs.iter().position(|t| t.name == "Ysyatu").unwrap();
    let slot = "chara/dou/YsyatuDou/ysyatu/ysyatu/ysyatu";
    let e = Engine::new(base.clone());
    let wear = |e: &Engine, option: u32, length: u32| {
        let mut c = e.default_character();
        c.options.insert("Ysyatu".into(), option);
        c.worn.insert("Ysyatu".into(), true);
        c.options.insert("YsyatuSkirt".into(), length);
        c
    };
    // (shirt 1 shows one symbol at lengths 1, 33 and 34, under another clip each time)
    let key = |o: u32, l: u32| uki_items::slot_key(&base, ti, o, slot, e.build(&wear(&e, o, l)).find(slot));
    assert_eq!(key(0, 33), slot);
    let short = key(0, 1);
    assert!(short.starts_with(&format!("{slot}@")) && short != key(0, 3) && key(0, 4) == key(0, 5), "{short}");
    assert_eq!((key(1, 1), key(1, 34)), (slot.to_string(), slot.to_string()));
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 99 99"><path id="fill2-new" fill="#fff" d="M0 0L99 0L99 99Z"/></svg>"##;
    let items = format!(r#"{{ "add": [{{ "id": "short", "based_on": "kk:Shirt/0", "slots": {{ "{short}": {{ "1": "a.svg" }} }} }},
        {{ "id": "all", "based_on": "kk:Shirt/1", "slots": {{ "{slot}": {{ "1": "a.svg" }} }} }}] }}"#);
    let files = BTreeMap::from([("items.json".to_string(), items.into_bytes()), ("a.svg".to_string(), svg.as_bytes().to_vec())]);
    let a = AddOn { header: PackHeader { id: "t.len".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(base.clone(), vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let n = pack.tabs[ti].options.len() as u32;
    let e = Engine::new(pack);
    let drawn = |o: u32, l: u32| {
        let mut c = wear(&e, o, l);
        c.colors.insert("Ysyatu".into(), vec![None, Some(uki_format::art::Rgba(1, 2, 3, 255)), None]);
        e.build(&c).find(&format!("{slot}/color1_new")).map(|n| n.props.tint.map(|t| t.add))
    };
    let colour = Some(Some([1.0, 2.0, 3.0, 0.0]));
    assert_eq!([1, 2, 3, 4, 33, 34].map(|l| drawn(n - 2, l)), [colour, None, None, None, None, None]);
    assert_eq!([1, 33, 34, 3].map(|l| drawn(n - 1, l)), [colour, colour, colour, None]);
    assert_eq!(drawn(0, 1), None);
}

/// Shoe 20's under part is blank in the base's symbol and drawn only in leg pose 13's own: it is a part all the same, and
/// art saved for that pose shows there and changes nothing standing.
#[test]
fn part_only_a_pose_draws() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else { return };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let e0 = Engine::new(base.clone());
    for (tab, pose, slot) in [("Kutu0", "Ashi", "chara/ashi0/foot/actual/foot/KutuUnder"), ("Kutu1", "Ashi2", "chara/ashi1/foot/actual/foot/KutuUnder")] {
        let ti = base.tabs.iter().position(|t| t.name == tab).unwrap();
        assert!(uki_items::item_slots(&base, ti, 19).iter().any(|s| s.path == slot), "{tab}/19: {slot} not listed");
        assert!(!uki_items::item_slots(&base, ti, 0).iter().any(|s| s.path == slot), "{tab}/0 draws no {slot}");
        let ch = |p: u32| {
            let mut c = e0.default_character();
            c.options.insert(tab.into(), 19);
            c.worn.insert(tab.into(), true);
            c.options.insert(pose.into(), p);
            c
        };
        let key = uki_items::slot_key(&base, ti, 19, slot, e0.build(&ch(13)).find(slot));
        assert!(key.contains('@'), "{key}");
        let mut files = BTreeMap::new();
        files.insert("a.svg".to_string(), br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-40 0 80 40"><path id="fixed" fill="#00ff00" d="M-40 0H40V40H-40Z"/></svg>"##.to_vec());
        let name = base.names.tabs.get(tab).cloned().unwrap();
        files.insert("items.json".into(), format!(r#"{{ "override": [ {{ "item": "{0}:{name}/19", "based_on": "{0}:{name}/19", "slots": {{ "{key}": {{ "3": "a.svg" }} }} }} ] }}"#, base.stack_id()).into_bytes());
        let add = AddOn { header: PackHeader { id: "t".into(), version: "1".into(), needs: vec![base.stack_id().to_string()], ..Default::default() }, files };
        let (pack, rep) = load_stack(base.clone(), vec![add], None);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let e1 = Engine::new(pack);
        let o = RenderOptions { scale: 1.0, ..Default::default() };
        assert!(e0.render(&ch(0), &o).rgba == e1.render(&ch(0), &o).rgba, "{tab}: changed standing");
        assert!(e0.render(&ch(13), &o).rgba != e1.render(&ch(13), &o).rgba, "{tab}: the pose does not show the art");
    }
}

/// A scratch shirt drawn at one length only: at every other length its torso is that drawing, stretched to the source's
/// torso there; a length it has art for shows that art as it is. The source shirt keeps its own.
#[test]
fn scratch_stand_ins() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else { return };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let ti = base.tabs.iter().position(|t| t.name == "Ysyatu").unwrap();
    let slot = "chara/dou/YsyatuDou/ysyatu/ysyatu/ysyatu";
    let e0 = Engine::new(base.clone());
    let wear = |e: &Engine, o: u32, l: u32| {
        let mut c = e.default_character();
        c.options.insert("Ysyatu".into(), o);
        c.worn.insert("Ysyatu".into(), true);
        c.options.insert("YsyatuSkirt".into(), l);
        c
    };
    let long = uki_items::slot_key(&base, ti, 0, slot, e0.build(&wear(&e0, 0, 4)).find(slot));
    assert!(long.contains('@'), "{long}");
    let svg = |id: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 99 99"><path id="{id}" fill="#0f0" d="M0 0L99 0L99 99Z"/></svg>"##).into_bytes();
    let items = format!(r#"{{ "add": [
        {{ "id": "one", "based_on": "kk:Shirt/0", "scratch": true, "slots": {{ "{slot}": {{ "1": "a.svg" }} }} }},
        {{ "id": "two", "based_on": "kk:Shirt/0", "scratch": true, "slots": {{ "{slot}": {{ "1": "a.svg" }}, "{long}": {{ "1": "b.svg" }} }} }},
        {{ "id": "posed", "based_on": "kk:Shirt/0", "scratch": true, "slots": {{ "{long}": {{ "1": "b.svg" }} }} }} ] }}"#);
    let files = BTreeMap::from([("items.json".to_string(), items.into_bytes()), ("a.svg".to_string(), svg("mine-a")), ("b.svg".to_string(), svg("mine-b"))]);
    let a = AddOn { header: PackHeader { id: "t.st".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(base.clone(), vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let n = pack.tabs[ti].options.len() as u32;
    let e = Engine::new(pack);
    // the torso's pieces: their names and the first one's placement
    let torso = |o: u32, l: u32| {
        let t = e.build(&wear(&e, o, l));
        let v: Vec<_> = t.find(slot).unwrap().children.iter().filter(|c| c.props.visible && !c.id.starts_with("mask") && !c.id.starts_with("douOption")).map(|c| (c.id.clone(), c.props.transform.0)).collect();
        v
    };
    let plain = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for l in [1, 2, 3, 4, 20, 33, 34] {
        let one = torso(n - 3, l);
        assert_eq!(one.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["mine-a"], "length {l}");
        // (the short lengths are one torso slid up under the chest: nothing to stretch; from length 4 on it is another shape)
        assert_eq!(one[0].1 == plain, ![4, 20].contains(&l), "length {l}: {one:?}");
        let posed = torso(n - 1, l);
        assert_eq!(posed.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["mine-b"], "length {l}");
    }
    // (length 20 shows the same drawing as 4)
    assert_eq!((torso(n - 2, 4), torso(n - 2, 20), torso(n - 2, 33)), (vec![("mine-b".to_string(), plain)], vec![("mine-b".to_string(), plain)], vec![("mine-a".to_string(), plain)]));
    assert!(torso(0, 1).iter().all(|x| !x.0.starts_with("mine")));
}

/// Lower lashes: KKL has a clip of them in every eye shape, and shows option + 2 of it. An item can hold a drawing per eye
/// shape; a new one with drawings saved under frame 1 (blank in KKL's clips) shows on all of them.
#[test]
fn lower_lash_per_eye() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else { return };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let ti = base.tabs.iter().position(|t| t.name == "Lowerlash").unwrap();
    let eyes = base.tabs.iter().find(|t| t.name == "Eye").unwrap().options.len() as u32;
    let slot = "chara/head/eye0/eye0/under";
    let wear = |e: &Engine, o: u32, eye: u32| {
        let mut c = e.default_character();
        c.options.insert("Lowerlash".into(), o);
        c.worn.insert("Lowerlash".into(), true);
        c.options.insert("Eye".into(), eye);
        c
    };
    let e0 = Engine::new(base.clone());
    let mut keys = std::collections::BTreeSet::new();
    for eye in 0..eyes {
        for o in 1..11 {
            let t = e0.build(&wear(&e0, o, eye));
            let n = t.find(slot).unwrap();
            assert!(n.props.visible && n.props.frame == o as u16 + 2, "eye {eye} lash {o}: frame {}", n.props.frame);
            keys.insert(uki_items::slot_key(&base, ti, o, slot, Some(n)));
        }
    }
    assert_eq!(keys.len() as u32, eyes, "{keys:?}");
    let other = uki_items::slot_key(&base, ti, 3, slot, e0.build(&wear(&e0, 3, 2)).find(slot));
    let svg = |id: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><path id="{id}" fill="#0f0" d="M0 0L9 0L9 9Z"/></svg>"##).into_bytes();
    let items = format!(r#"{{ "add": [ {{ "id": "l", "based_on": "kk:LowerLashes/3", "scratch": true, "slots": {{ "{slot}": {{ "1": "a.svg" }}, "{other}": {{ "1": "b.svg" }} }} }} ] }}"#);
    let files = BTreeMap::from([("items.json".to_string(), items.into_bytes()), ("a.svg".to_string(), svg("mine-a")), ("b.svg".to_string(), svg("mine-b"))]);
    let a = AddOn { header: PackHeader { id: "t.ll".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(base, vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let n = pack.tabs[ti].options.len() as u32 - 1;
    let e = Engine::new(pack);
    for eye in 0..eyes {
        let t = e.build(&wear(&e, n, eye));
        let v: Vec<_> = t.find(slot).unwrap().children.iter().filter(|c| c.props.visible).map(|c| c.id.clone()).collect();
        // (its own drawing on the two drawn for; elsewhere the one that needs less stretching)
        match eye {
            2 => assert_eq!(v, ["mine-b"]),
            7 => assert_eq!(v, ["mine-a"]),
            _ => assert!(v == ["mine-a"] || v == ["mine-b"], "eye {eye}: {v:?}"),
        }
    }
}
