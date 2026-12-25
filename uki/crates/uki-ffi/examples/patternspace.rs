//! patternspace <pack>: how the coloured pieces of limb clothes sit in a few poses: per group on the way to a piece its
//! turn on screen (degrees), scale and place. For choosing the groups patterns move with (`pattern_spaces.json`).
use serde_json::json;
use uki_engine::Engine;
use uki_format::{Affine, RigNode};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let wear = json!({ "Shirt": true, "Jacket": false, "Sweater": false, "Pants": true, "Skirt": false, "RightGlove": true, "LeftGlove": true, "RightSock": true, "LeftSock": true });
    let opts = json!({ "ShirtRightSleeve": 26, "ShirtLeftSleeve": 26, "Pants": 4, "PantsRightLeg": 4, "PantsLeftLeg": 4, "RightGlove": 7, "LeftGlove": 7, "RightSock": 5, "LeftSock": 5 });
    let mut poses = vec![];
    for (s, el, leg) in [(7, 0, 0), (0, 0, 1), (10, 0, 2), (14, 0, 3), (14, 20, 5), (30, 90, 8), (60, 180, 12), (100, 270, 16)] {
        let mut o = opts.clone();
        o["RightLegPose"] = json!(leg);
        o["LeftLegPose"] = json!(leg);
        poses.push((format!("shoulder {s} elbow {el} leg {leg}"), json!({ "options": o, "worn": wear, "sliders": { "RightShoulder": s, "LeftShoulder": s, "RightElbow": el, "LeftElbow": el } })));
    }
    // other turns: patternspace <pack> <character.json text>
    if let Some(c) = a.get(2) {
        poses = vec![("given".into(), serde_json::from_str(c).unwrap())];
    }
    let words: Vec<String> = a.get(3).map(|w| w.split(',').map(String::from).collect()).unwrap_or(["arm", "hand", "ashi", "leg", "thigh", "foot"].map(String::from).to_vec());
    for (name, c) in poses {
        println!("== {name}");
        let tree = e.build(&uki::character(&e, &c));
        fn walk(n: &RigNode, w: Affine, path: String, line: String, out: &mut Vec<String>) {
            for c in &n.children {
                if !c.props.visible || c.props.is_mask { continue; }
                let cw = c.props.transform.then(&w);
                let m = cw.0;
                let mirrored = m[0] * m[3] - m[1] * m[2] < 0.0;
                let l = format!("{line}/{}[{:.1}{} x{:.2},{:.2} @{:.0},{:.0}]", c.id, (-m[2]).atan2(m[3]).to_degrees(), if mirrored { "m" } else { "" }, (m[0] * m[0] + m[1] * m[1]).sqrt(), (m[2] * m[2] + m[3] * m[3]).sqrt(), m[4], m[5]);
                if c.id.starts_with("color0_") { out.push(l); } else { walk(c, cw, format!("{path}/{}", c.id), l, out); }
            }
        }
        let mut out = vec![];
        walk(&tree, Affine::IDENTITY, String::new(), String::new(), &mut out);
        for l in out.iter().filter(|l| words.iter().any(|k| l.contains(k.as_str()))) { println!("{l}"); }
    }
}
