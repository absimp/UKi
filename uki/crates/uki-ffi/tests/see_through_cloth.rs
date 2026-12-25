//! See-through cloth on the real pack (skipped without one), on every breast size and chest cut: a colour's opacity
//! counts once however many tabs colour a piece, and pattern layers bent over the breasts leave the cloth as it is.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use uki_format::RigNode;

const OPTS: &str = r#"{ "scale": 0.75, "padding": 0, "canvas": { "width": 300, "height": 380, "x": 150, "y": 370 } }"#;
const ALPHA: u8 = 0x80;

/// (pieces with a colour of their own, those of them fainter than the opacity given) under the undershirt.
fn faint(n: &RigNode, inside: bool, out: &mut (usize, Vec<String>)) {
    for c in &n.children {
        let inside = inside || c.id.starts_with("Tsyatu");
        if let (true, true, Some(t)) = (inside, c.props.visible && !c.id.contains("_pattern"), c.props.tint) {
            // (the test's colour: 100 of each)
            if t.add[..3] == [100.0; 3] {
                out.0 += 1;
                if t.mult[3] < ALPHA as f32 / 255.0 - 0.001 { out.1.push(format!("{} {}", c.id, t.mult[3])); }
            }
        }
        if c.props.visible { faint(c, inside, out); }
    }
}

#[test]
fn see_through_cloth() {
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("see_through_cloth: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let e = uki::builtin::engine_with_builtins(&bytes).expect("pack");
    let mut card = uki::gpu::open().ok();
    let color = format!("646464{ALPHA:02X}");
    let layers = |c: &str| -> Value {
        (0..6).map(|i| json!({ "tab": "Undershirt", "slot": i % 3, "pattern": "uki.addons:pinstripes", "color": c, "angle": if i < 3 { 45 } else { -45 }, "curve": true })).collect()
    };
    let sizes = uki::pack_info(&e)["tabs"].as_array().unwrap().iter().find(|t| t["name"] == "Breasts").unwrap()["count"].as_u64().unwrap();
    let mut bad = Vec::new();
    for size in 0..sizes {
        for chest in 0..3 {
            let ch = |patterns: Value| json!({
                "options": { "Breasts": size, "Undershirt": 1, "UndershirtLength": 1, "UndershirtChest": chest },
                "worn": { "Undershirt": true, "Shirt": false, "Jacket": false, "Sweater": false, "Skirt": false, "Bra": false },
                "colors": { "Undershirt": [color, color, color] }, "patterns": patterns,
            }).to_string();
            let (plain, clear, striped) = (ch(json!([])), ch(layers("00000000")), ch(layers("000000")));
            let pic = |c: &str| uki::render_rgba(&e, c, OPTS).unwrap();
            let off = |p: &[u8], q: &[u8]| p.chunks(4).zip(q.chunks(4)).filter(|(x, y)| x.iter().zip(*y).any(|(a, b)| a.abs_diff(*b) > 2)).count();
            let bare = pic(&plain);
            let n = off(&bare, &pic(&clear));
            if n > 0 { bad.push(format!("size {size} chest {chest}: clear layers change {n} px")); }
            // (some sizes leave none of the cloth uncovered without a chest cut: then flat layers show nothing either)
            let flat = off(&bare, &pic(&striped.replace("\"curve\":true", "\"curve\":false")));
            let bent = off(&bare, &pic(&striped));
            println!("size {size} chest {chest}: {bent} px bent, {flat} flat, {} of cloth", off(&bare, &pic(&plain.replace("\"Undershirt\":true", "\"Undershirt\":false"))));
            if bent * 2 < flat { bad.push(format!("size {size} chest {chest}: bent layers change {bent} px, flat ones {flat}")); }
            if let Some(g) = card.as_mut().filter(|_| size % 3 == 0) {
                let mut card_pic = |c: &str| uki::gpu::render(g, &e, c, OPTS).unwrap().rgba;
                let n = off(&card_pic(&plain), &card_pic(&clear));
                if n > 0 { bad.push(format!("size {size} chest {chest}, graphics card: clear layers change {n} px")); }
            }
            let mut f = (0, Vec::new());
            faint(&e.build(&uki::prepare(&e, &plain, OPTS).unwrap().0), false, &mut f);
            if f.0 == 0 { bad.push(format!("size {size} chest {chest}: no coloured cloth found")); }
            if !f.1.is_empty() { bad.push(format!("size {size} chest {chest}: fainter than its colour: {:?}", f.1)); }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
