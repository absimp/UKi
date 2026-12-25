//! Hidden, flipped and freely turned body parts on the real pack (skipped without one): every switch changes the
//! picture, survives a Kisekae code and draws the same picture after it. The overlay's four modes too.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use uki::{export_code, import_code, render_png, Handle};

#[test]
fn body_parts() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("body_parts: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let h = Handle::new(uki_engine::Engine::from_bytes(&bytes).expect("pack"));
    // through a code first: what a code cannot hold is the same in every picture
    let character = |settings: Value| {
        let c = json!({"sliders": {"RightShoulder": 40, "RightElbow": 60, "LeftShoulder": 40, "LeftElbow": 60}, "settings": settings});
        import_code(&h, &export_code(&h, &c.to_string()).unwrap()).unwrap()
    };
    let draw = |c: &str| render_png(&h.engine, c, 0.5).unwrap();
    let plain = draw(&character(json!({})));
    let mut switches: Vec<(String, &str, i32)> = ["Head", "Neck", "UpperBody", "LowerBody"].iter().map(|p| (format!("{p}Visible"), "visible", 0)).collect();
    for side in ["Right", "Left"] {
        for p in ["Shoulder", "UpperArm", "Forearm", "Hand", "Thigh", "Buttock", "LowerLeg", "Foot"] {
            switches.push((format!("{side}{p}Visible"), "visible", 0));
        }
        for p in ["ForearmFlip", "HandFlip", "ElbowFree"] {
            switches.push((format!("{side}{p}"), "check", 1));
        }
    }
    for (name, field, value) in &switches {
        let mut s = json!({});
        s[name][field] = json!(value);
        let c = character(s.clone());
        let read: Value = serde_json::from_str(&c).unwrap();
        assert_eq!(read["settings"][name][field], json!(value), "{name}: lost in the code");
        // (the skirt covers the buttocks)
        assert!(draw(&c) != plain || name.ends_with("ButtockVisible"), "{name}: changes nothing");
        let again = import_code(&h, &export_code(&h, &c).unwrap()).unwrap();
        assert!(draw(&again) == draw(&c), "{name}: another picture after a second round trip");
    }
    for mode in ["mix", "dim", "light", "invert"] {
        let overlay = json!({"mode": mode, "color": "306090", "amount": 40});
        let mut c: Value = serde_json::from_str(&character(json!({}))).unwrap();
        c["overlay"] = overlay.clone();
        let again = import_code(&h, &export_code(&h, &c.to_string()).unwrap()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&again).unwrap()["overlay"], overlay, "{mode}: lost in the code");
        assert!(draw(&again) == draw(&c.to_string()) && draw(&again) != plain, "{mode}: picture");
    }
}
