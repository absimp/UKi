//! Saved characters and outfits on the real pack (skipped without one): an outfit put on another character looks as on
//! its own, adding leaves the rest alone, files read back, items of packs that are not loaded are left out.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use uki::saves::{open, outfit, save, tag_png, wear};
use uki_engine::Engine;

fn engine() -> Option<Engine> {
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("saves_kk: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return None;
    };
    Some(uki::builtin::engine_with_builtins(&bytes).expect("pack"))
}

fn picture(e: &Engine, v: &Value) -> Vec<u8> {
    let canvas = json!({ "scale": 0.5, "padding": 0, "canvas": { "width": 300, "height": 260, "x": 150, "y": 240 } });
    uki::render_rgba(e, &v.to_string(), &canvas.to_string()).expect("picture")
}

/// A character with random clothes (every outfit tab and slider), a little of everything else.
fn random(e: &Engine, seed: u64) -> Value {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut r = move |n: u64| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s % n.max(1) };
    let info = uki::pack_info(e);
    let mut v = json!({ "options": {}, "worn": {}, "settings": {}, "colors": {}, "sliders": {}, "copies": [], "patterns": [] });
    let clothes = outfit(e, &json!({})).unwrap();
    let is = |t: &str| clothes["worn"].get(t).is_some();
    for t in info["tabs"].as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        if !is(name) && !t["part_of"].as_str().is_some_and(is) { continue; }
        v["options"][name] = json!(r(t["count"].as_u64().unwrap()));
        if is(name) { v["worn"][name] = json!(r(3) == 0); }
        v["colors"][name] = json!([format!("{:06X}", r(1 << 24)), null, format!("{:06X}", r(1 << 24))]);
        for f in t["settings"].as_array().unwrap() {
            let l = f["values"].as_array().unwrap();
            v["settings"][name][f["field"].as_str().unwrap()] = l[r(l.len() as u64) as usize].clone();
        }
    }
    for x in ["HornScale", "TailScale", "WingScale", "GlassesY", "CrotchPastyScale", "LeftNipplePastyScale"] {
        let sl = info["sliders"].as_array().unwrap().iter().find(|s| s["name"] == x).unwrap_or_else(|| panic!("no slider {x}"));
        v["sliders"][x] = json!(r(sl["range"].as_u64().unwrap()));
    }
    for f in ["Ribbon", "Belt"] {
        for _ in 0..r(3) { v["copies"].as_array_mut().unwrap().push(json!({ "family": f, "option": r(30), "sides": 1, "colors": ["FF0000", null, null] })); }
    }
    for t in ["Shirt", "Skirt", "Hat"] {
        v["patterns"].as_array_mut().unwrap().push(json!({ "tab": t, "slot": 0, "pattern": "uki.addons:diagonal", "color": "00FF00" }));
    }
    // (add-on items by name, as files have them)
    let file = save(e, &v.to_string(), "{\"format\":\"json\"}").unwrap();
    let mut v = open(e, &file).unwrap()["data"].take();
    v.as_object_mut().unwrap().remove("packs");
    v
}

#[test]
fn outfits() {
    let Some(e) = engine() else { return };
    let mut bad = 0;
    let seeds = std::env::var("UKI_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
    for seed in 1..=seeds {
        let (a, b) = (random(&e, seed), random(&e, seed + 100));
        let o = outfit(&e, &a).unwrap();
        assert_eq!(outfit(&e, &o).unwrap(), o, "an outfit's outfit is itself");
        // both have the same body: in a's outfit, b looks like a
        let (p, q) = (picture(&e, &wear(&e, &b, &o, false).unwrap()), picture(&e, &a));
        let off = p.iter().zip(&q).filter(|(x, y)| x != y).count();
        if off > 0 {
            // (`--example outfitdiff` says which entry it is)
            for (n, v) in [("a", &a), ("b", &b)] { std::fs::write(std::env::temp_dir().join(format!("uki_outfit_{seed}_{n}.json")), v.to_string()).unwrap(); }
            eprintln!("seed {seed}: {off} bytes differ");
            bad += 1;
        }
        assert_eq!(outfit(&e, &wear(&e, &b, &o, false).unwrap()).unwrap(), o, "seed {seed}");
        // added: what a has on, and what b had on besides
        let sum = wear(&e, &b, &o, true).unwrap();
        for (t, on) in o["worn"].as_object().unwrap() {
            let from = if on == true { &a } else { &b };
            assert_eq!(sum["worn"][t], from["worn"][t], "seed {seed} {t}");
            assert_eq!(sum["options"][t], from["options"][t], "seed {seed} {t}");
            assert_eq!(sum["colors"][t], from["colors"][t], "seed {seed} {t}");
        }
        let again = wear(&e, &sum, &o, true).unwrap();
        assert_eq!(again["copies"], sum["copies"], "added twice: the ribbons once");
        assert_eq!(again["patterns"].as_array().unwrap().len(), sum["patterns"].as_array().unwrap().len());
    }
    assert_eq!(bad, 0, "replaced, not the same picture");
    // the body stays, and so do the hairpieces (a character that leaves its accessories to the pack has one)
    let me = json!({ "options": { "Hair": 5 }, "sliders": { "BodyHeight": 80 }, "colors": { "Skin": ["AA7755"] } });
    let v = wear(&e, &me, &json!({ "kind": "outfit" }), false).unwrap();
    assert_eq!((&v["options"]["Hair"], &v["sliders"]["BodyHeight"], &v["colors"]["Skin"][0]), (&json!(5), &json!(80), &json!("AA7755")));
    let families: Vec<&str> = v["copies"].as_array().unwrap().iter().map(|c| c["family"].as_str().unwrap()).collect();
    assert_eq!(families, ["Hairpiece"], "an empty outfit takes the ribbon, not the hairpiece");
    // held items go with the outfit, the arms do not
    let holds = json!({ "options": { "RightProp": 5, "RightHand": 3 }, "worn": { "RightProp": true }, "colors": { "RightProp": ["FF0000", null, null] }, "sliders": { "RightShoulder": 20 }, "copies": [] });
    let o = outfit(&e, &holds).unwrap();
    assert_eq!((&o["options"], &o["sliders"], &o["worn"]["RightProp"], &o["worn"]["LeftProp"]), (&json!({ "RightProp": 5 }), &json!({}), &json!(true), &json!(false)));
    for add in [false, true] {
        let v = wear(&e, &me, &o, add).unwrap();
        assert_eq!((&v["options"]["RightProp"], &v["worn"]["RightProp"], &v["colors"]["RightProp"][0]), (&json!(5), &json!(true), &json!("FF0000")));
        assert!(picture(&e, &v) != picture(&e, &wear(&e, &me, &json!({ "kind": "outfit" }), add).unwrap()), "the held item is drawn");
    }
    for v in [&holds, &o] {
        for format in ["png", "json"] {
            let r = open(&e, &save(&e, &v.to_string(), &json!({ "format": format }).to_string()).unwrap()).unwrap();
            assert_eq!((&r["data"]["options"]["RightProp"], &r["data"]["worn"]["RightProp"]), (&json!(5), &json!(true)));
        }
    }
}

#[test]
fn files() {
    let Some(e) = engine() else { return };
    let a = random(&e, 5);
    let o = outfit(&e, &a).unwrap();
    for (v, kind) in [(&a, "character"), (&o, "outfit")] {
        for format in ["png", "json"] {
            let f = save(&e, &v.to_string(), &json!({ "format": format }).to_string()).unwrap();
            assert_eq!(f.starts_with(b"\x89PNG"), format == "png");
            let r = open(&e, &f).unwrap();
            assert_eq!(r["kind"], kind);
            assert_eq!(r["missing"], json!({ "packs": [], "items": [] }));
            assert_eq!(r["data"]["options"], v["options"]);
            assert_eq!(r["data"]["patterns"], v["patterns"]);
            let ids: Vec<&str> = r["data"]["packs"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
            let tiles = v["patterns"].as_array().unwrap().len();
            assert_eq!(ids, if tiles > 0 { vec!["kk", "uki.addons"] } else { vec!["kk"] });
        }
    }
    // a picture still reads as one (the chunk's checksum), and one tagged twice holds the last character
    let png = save(&e, &a.to_string(), "").unwrap();
    let twice = tag_png(&e, &png, &json!({ "options": { "Hair": 7 } }).to_string()).unwrap();
    let d = png::Decoder::new(std::io::Cursor::new(&twice)).read_info().expect("a sound PNG");
    assert_eq!(d.info().utf8_text.len(), 1);
    assert_eq!(open(&e, &twice).unwrap()["data"]["options"]["Hair"], 7);
    // not ours
    let plain = uki::render_png(&e, "{}", 0.2).unwrap();
    assert!(open(&e, &plain).unwrap_err().contains("ordinary PNG"));
    assert!(open(&e, &png[..png.len() / 2]).unwrap_err().contains("cut off"));
    for bad in [&b"hello"[..], b"[1,2]", b"{\"a\":1}", b"", b"\xff\xfe", b"{\"kind\":\"pose\",\"options\":{}}"] {
        assert!(open(&e, bad).is_err(), "{bad:?}");
    }
}

#[test]
fn packs_not_loaded() {
    let Some(e) = engine() else { return };
    // an old file (no list of packs): the packs by the items' names
    let v = json!({ "options": { "Shirt": "me.hats:gown", "Hair": 3 }, "worn": { "Shirt": true, "Jacket": false }, "copies": [{ "family": "Ribbon", "option": "me.hats:bow" }] });
    let f = save(&e, &v.to_string(), "{\"format\":\"json\"}").unwrap();
    let r = open(&e, &f).unwrap();
    assert_eq!(r["missing"], json!({ "packs": [{ "id": "me.hats", "label": "" }], "items": ["me.hats:bow", "me.hats:gown"] }));
    assert_eq!(r["data"]["options"]["Shirt"], "me.hats:gown", "the name stays in the file");
    // (what is off needs no pack)
    let mut off = v.clone();
    off["worn"]["Shirt"] = json!(false);
    off["copies"] = json!([]);
    assert_eq!(uki::saves::missing(&e, &off), json!({ "packs": [], "items": [] }));
    // drawn without them: as with no shirt and no ribbon
    let bare = json!({ "options": { "Hair": 3 }, "worn": { "Shirt": false, "Jacket": false }, "copies": [] });
    assert!(picture(&e, &v) == picture(&e, &bare), "a missing item is not drawn");
    // added: a missing shirt does not take the one worn; as the whole outfit it does
    let o = outfit(&e, &v).unwrap();
    let me = json!({ "options": { "Shirt": 2 }, "worn": { "Shirt": true }, "copies": [] });
    let sum = wear(&e, &me, &o, true).unwrap();
    assert_eq!((&sum["options"]["Shirt"], sum["copies"].as_array().unwrap().len()), (&json!(2), 0));
    assert_eq!(wear(&e, &me, &o, false).unwrap()["options"]["Shirt"], "me.hats:gown");
    // a tile of one's own has no pack
    let own = json!({ "options": {}, "packs": [{ "id": "kk", "label": "" }], "patterns": [{ "tab": "Skirt", "slot": 0, "pattern": "my:tile" }] });
    let r = open(&e, own.to_string().as_bytes()).unwrap();
    assert_eq!(r["missing"], json!({ "packs": [], "items": ["my:tile"] }));
}

#[test]
fn trouser_legs() {
    let Some(e) = engine() else { return };
    // at the shortest leg only the hips are left, in the leg's colour: a pattern on a leg covers its half of them
    let with = |tabs: &[&str]| json!({ "options": { "Pants": 4, "PantsRightLeg": 0, "PantsLeftLeg": 0 }, "worn": { "Pants": true, "Skirt": false, "Jacket": false }, "copies": [],
        "patterns": tabs.iter().map(|t| json!({ "tab": t, "slot": 0, "pattern": "uki.addons:diagonal", "color": "00FF00" })).collect::<Vec<_>>() });
    let of = |tabs: &[&str]| picture(&e, &with(tabs));
    let (none, right, left, both) = (of(&[]), of(&["PantsRightLeg"]), of(&["PantsLeftLeg"]), of(&["PantsRightLeg", "PantsLeftLeg"]));
    assert!(none != right && none != left && right != left && both != right && both != left);
    let areas = e.pattern_areas(&uki::character(&e, &with(&[]))).0;
    let has = |t: &str| areas.iter().any(|(x, s)| e.names().public_owner(x) == t && *s == 0);
    assert!(has("PantsRightLeg") && has("PantsLeftLeg") && !has("Pants") && !has("Skirt") && !has("Jacket"));
}

#[test]
fn mirrored_patterns() {
    let Some(e) = engine() else { return };
    let with = |mx: bool, my: bool, angle: i32| {
        let mut v = json!({ "worn": { "Skirt": true }, "patterns": [{ "tab": "Skirt", "slot": 0, "pattern": "uki.addons:diagonal", "color": "00FF00", "angle": angle }] });
        v["patterns"][0]["mirror_x"] = json!(mx);
        v["patterns"][0]["mirror_y"] = json!(my);
        picture(&e, &v)
    };
    let plain = with(false, false, 0);
    assert!(with(true, false, 0) != plain && with(false, true, 0) != plain, "a diagonal mirrored is another diagonal");
    // both ways = half a turn
    let (both, half) = (with(true, true, 0), with(false, false, 180));
    let off = both.iter().zip(&half).filter(|(a, b)| a.abs_diff(**b) > 8).count();
    assert!(off < 40, "mirrored both ways is not half a turn: {off}");
}
