//! A glove's hand pieces named `front` go over what the hand holds, on the real pack (skipped without one).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_engine::{Engine, RenderOptions};
use uki_format::{PackHeader, Rgba};
use uki_items::{load_stack, AddOn};

#[test]
fn front_pieces() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("front pieces: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-30 -13 63 55" width="63" height="55"><path id="fill1" fill="#00f" d="M-14 -3L22 -3L6 30Z"/><path id="fill2-front" fill="#ff0" d="M-18 6L2 2L4 28L-14 30Z"/><path id="line-front" d="M-18 6L2 2L2 3Z"/><path id="skin-front" fill="#fdd" d="M-24 10L-16 9L-15 14Z"/></svg>"##;
    let hand = |i: usize| format!("chara/handm1_{i}/hand/arm0/hand/actual");
    let grip = |i: usize| format!("chara/handm1_{i}/hand/item/hand/actual/hand");
    let frames = (1..=57).map(|f| format!(r#""{f}": "hand.svg""#)).collect::<Vec<_>>().join(", ");
    let item = |id: &str, tab: &str, i: usize| format!(r#"{{ "id": "{id}", "based_on": "kk:{tab}/16", "slots": {{ "{}": {{ {frames} }} }} }}"#, hand(i));
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), format!(r#"{{ "add": [{}, {}], "patterns": [{{ "id": "p", "label": "p", "width": 4, "height": 4, "art": "tile.svg" }}] }}"#, item("r", "RightGlove", 0), item("l", "LeftGlove", 1)).into_bytes());
    files.insert("hand.svg".to_string(), svg.to_vec());
    files.insert("tile.svg".to_string(), br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4" width="4" height="4"><path fill="#fff" d="M0 0L2 0L2 4L0 4Z"/></svg>"##.to_vec());
    let a = AddOn { header: PackHeader { id: "t".into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files };
    let (pack, report) = load_stack(uki_format::Pack::from_bytes(&bytes).expect("pack"), vec![a], None);
    assert!(report.errors.is_empty(), "{report:?}");
    let e = Engine::new(pack);
    let red = Rgba(200, 10, 20, 255);
    let (mut over, mut plain) = (0, 0);
    for i in 0..2 {
        let (glove, prop, shape) = (format!("Glove{i}"), format!("Item{i}"), ["LeftHand", "RightHand"][i]);
        let (_, g) = e.item_by_name(["t:r", "t:l"][i]).unwrap();
        let ti = e.pack().tabs.iter().position(|t| t.name == glove).unwrap();
        let mut ch = e.default_character();
        ch.options.insert(glove.clone(), g);
        ch.worn.insert(glove.clone(), true);
        ch.colors.insert(glove.clone(), vec![None, Some(red), None]);
        // nothing held: the pieces stay in the hand
        let t = e.build(&ch);
        assert!(t.find(&hand(i)).unwrap().children.iter().filter(|c| c.id.contains("front")).all(|c| c.props.visible));
        ch.worn.insert(prop.clone(), true);
        let props = e.pack().tabs.iter().find(|t| t.name == prop).unwrap().options.len() as u32;
        for o in 0..props {
            ch.options.insert(prop.clone(), o);
            for s in 0..4 {
                ch.options.insert(shape.into(), s);
                let t = e.build(&ch);
                let Some(gr) = t.find(&grip(i)) else { continue };
                let cut = gr.children.iter().any(|c| c.id.starts_with("mask") && c.id != "maskNashi");
                let front = gr.children.iter().find(|c| c.id == "front");
                assert_eq!(front.is_some(), cut, "hand {i}, prop {o}, shape {s}");
                let Some(front) = front else { plain += 1; continue };
                over += 1;
                assert_eq!(gr.children.last().unwrap().id, "front");
                assert_eq!(front.children.len(), 3);
                assert!(gr.children.iter().filter(|c| c.id == "sen").all(|c| !c.props.visible));
                assert!(gr.children.iter().filter(|c| c.id == "item").all(|c| c.props.mask.is_none()));
                let tint = front.children.iter().find(|c| c.id.starts_with("color1")).unwrap().props.tint.unwrap();
                assert_eq!([tint.add[0], tint.add[1], tint.add[2]], [200.0, 10.0, 20.0]);
                assert!(t.find(&hand(i)).unwrap().children.iter().filter(|c| c.id.contains("front")).all(|c| !c.props.visible));
            }
        }
        // the editor reads the whole hand while something is held
        ch.options.insert(prop.clone(), 5);
        ch.options.insert(shape.into(), 0);
        let t = e.build(&ch);
        let part = uki_items::shared_part(e.pack(), ti, &hand(i)).unwrap();
        let n = t.find(&hand(i)).unwrap();
        let read = uki_items::shared_pieces(e.pack(), ti, g, part, n.props.frame, n);
        assert_eq!(read.iter().filter(|p| p.0.contains("front")).count(), 3, "{:?}", read.iter().map(|p| &p.0).collect::<Vec<_>>());
        // patterns follow the piece
        let mut p = ch.clone();
        p.patterns.push(uki_engine::PatternUse { tab: glove.clone(), slot: 1, pattern: "t:p".into(), scale: 1.0, angle: 0.0, x: 0.0, y: 0.0, color: None, curve: false, ..Default::default() });
        assert!(e.build(&p).find(&format!("{}/front", grip(i))).unwrap().children.iter().any(|c| c.id.contains("_pattern")));
        // as layers: glove pieces over the prop, and the layers stack to the picture
        let opt = RenderOptions { scale: 1.0, padding: 4, threads: 2, focus: None, canvas: None };
        ch.sliders.insert(["LeftArm", "RightArm"][i].into(), 100);
        let l = e.render_layers(&ch, &opt, &[glove.clone(), prop.clone()]);
        let normal: Vec<_> = l.layers.iter().filter(|x| x.under.is_empty()).collect();
        let last = |w: &str| normal.iter().rposition(|x| x.owner.as_deref() == Some(w)).unwrap();
        assert!(last(&glove) > last(&prop), "{:?}", normal.iter().map(|x| x.owner.clone()).collect::<Vec<_>>());
    }
    assert!(over > 100 && plain > 0, "{over} over, {plain} plain");
}
