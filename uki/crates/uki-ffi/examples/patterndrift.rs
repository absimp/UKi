//! patterndrift <pack>: does a pattern stay put on the part it is on? Clothes on every limb, the head and the body get a
//! pattern; limbs, head and body are turned in small steps, and the grid's place on each piece (in the piece's own space,
//! whole tiles aside) is compared with the pose before. Steps where the piece is another drawing, squashed or mirrored (KKL
//! swaps the art there) are counted apart. Prints the largest jump per part in art pixels; exit code 1 over 1.
use serde_json::json;
use std::collections::BTreeMap;
use uki_engine::Engine;
use uki_format::{Affine, RigNode};

const TILE: f32 = 12.0;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><g id="color1_0"><circle cx="3" cy="3" r="2" fill="#fff"/></g></svg>"##;
    let pieces = uki_items::import_slot_art(&mut pack, "dots.svg", svg.as_bytes()).unwrap();
    pack.stack.patterns.push(uki_format::PatternDef { id: "test:dots".into(), label: "Dots".into(), width: TILE, height: TILE, pieces });
    let e = Engine::new(pack);
    let options = json!({ "Hat": 3, "ShirtRightSleeve": 5, "ShirtLeftSleeve": 5, "Pants": 4, "PantsRightLeg": 4, "PantsLeftLeg": 4, "RightGlove": 7, "LeftGlove": 7, "RightSock": 5, "LeftSock": 5 });
    let worn = json!({ "Hat": true, "Shirt": true, "Jacket": false, "Sweater": false, "Pants": true, "Skirt": false, "RightGlove": true, "LeftGlove": true, "RightSock": true, "LeftSock": true });
    let patterns: Vec<_> = ["Hat", "Shirt", "Pants", "RightGlove", "LeftGlove", "RightSock", "LeftSock"].iter().map(|t| json!({ "tab": t, "slot": 0, "pattern": "test:dots", "scale": 1, "angle": 0 })).collect();
    // each sweep: slider values stepped, the rest at default
    let sweeps: Vec<(&str, Vec<serde_json::Value>)> = vec![
        ("shoulders", (0..=100).step_by(2).map(|v| json!({ "RightShoulder": v, "LeftShoulder": v })).collect()),
        ("elbows", (0..=360).step_by(6).map(|v| json!({ "RightElbow": v, "LeftElbow": v })).collect()),
        ("hands", (0..=100).step_by(5).map(|v| json!({ "RightHandRotation": v, "LeftHandRotation": v })).collect()),
        ("thighs", (0..=200).step_by(10).map(|v| json!({ "RightThighRotation": v, "LeftThighRotation": v })).collect()),
        ("lower legs", (0..=200).step_by(10).map(|v| json!({ "RightLowerLegRotation": v, "LeftLowerLegRotation": v })).collect()),
        ("feet", (0..=200).step_by(10).map(|v| json!({ "RightFootRotation": v, "LeftFootRotation": v })).collect()),
        ("head", (0..=100).step_by(5).map(|v| json!({ "HeadRotation": v })).collect()),
        ("body", (1700..=1900).step_by(10).map(|v| json!({ "BodyRotation": v })).collect()),
    ];
    let mut bad = false;
    for (name, steps) in sweeps {
        let mut last: BTreeMap<String, (Affine, [f32; 4])> = BTreeMap::new();
        let mut worst: BTreeMap<String, (f32, String)> = BTreeMap::new();
        let (mut seen, mut redrawn) = (0, 0);
        for s in &steps {
            let c = json!({ "options": options, "worn": worn, "sliders": s, "patterns": patterns });
            let tree = e.build(&uki::character(&e, &c));
            let mut now = BTreeMap::new();
            walk(&tree, Affine::IDENTITY, "", &mut now);
            for (p, (g, size)) in &now {
                let Some((b, size0)) = last.get(p) else { continue };
                if size.iter().zip(size0).any(|(x, y): (&f32, &f32)| (x - y).abs() > 0.01) { redrawn += 1; continue; }
                seen += 1;
                // the old grid's lattice against the new one's: turn / scale over a 100 px piece, then the shift modulo a tile
                let d = g.then(&b.inverse()).0;
                let lin = [d[0] - 1.0, d[1], d[2], d[3] - 1.0].iter().fold(0.0f32, |m, v| m.max(v.abs())) * 100.0;
                let wrap = |v: f32| (v / TILE - (v / TILE).round()).abs() * TILE;
                let off = lin.max(wrap(d[4])).max(wrap(d[5]));
                let w = worst.entry(p.clone()).or_default();
                if off > w.0 { *w = (off, s.to_string()); }
            }
            last = now;
        }
        let mut l: Vec<_> = worst.into_iter().collect();
        l.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
        let over = l.iter().filter(|x| x.1 .0 > 1.0).count();
        bad |= over > 0 || seen == 0;
        println!("{} {name}: {} pieces, {over} jump ({redrawn} of {} steps: another drawing)", if over > 0 || seen == 0 { "FAIL" } else { "ok  " }, l.len(), seen + redrawn);
        for (p, (d, s)) in l.iter().take(if over > 0 { 6 } else { 1 }) { println!("       {d:.2} px  {p}  at {s}"); }
    }
    std::process::exit(bad as i32);
}

fn first_shape(n: &RigNode) -> u32 {
    if let uki_format::NodeKind::Shape(s) = n.kind { return s; }
    n.children.iter().map(first_shape).find(|s| *s != u32::MAX).unwrap_or(u32::MAX)
}

/// Each pattern group's grid in its piece's own space (the mask beside it is the piece).
fn walk(n: &RigNode, w: Affine, path: &str, out: &mut BTreeMap<String, (Affine, [f32; 4])>) {
    for c in &n.children {
        let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
        let cw = c.props.transform.then(&w);
        if let (Some(m), true) = (&c.props.mask, c.id.contains("_pattern")) {
            let last = m.rsplit('/').next().unwrap();
            if let (Some(mask), Some(tile)) = (n.children.iter().find(|x| x.id == last), c.children.first()) {
                // (the tile's piece sits at the cell's corner: its own transform in the tile is the same for all)
                let mw = mask.props.transform.then(&w);
                let m = mw.0;
                // (the piece's width, height and side on screen, and its first shape: which drawing it is)
                let size = [(m[0] * m[0] + m[1] * m[1]).sqrt(), (m[2] * m[2] + m[3] * m[3]).sqrt(), (m[0] * m[3] - m[1] * m[2]).signum(), first_shape(mask) as f32];
                out.insert(p, (tile.props.transform.then(&cw).then(&mw.inverse()), size));
                continue;
            }
        }
        walk(c, cw, &p, out);
    }
}
