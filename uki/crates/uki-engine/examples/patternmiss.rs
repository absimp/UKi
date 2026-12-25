//! patternmiss <pack> <tab> <hex>: with a pattern on the tab's slot 0 coloured <hex>, every visible piece tinted
//! that colour without a pattern beside it (pieces the pattern misses).
use uki_engine::{Engine, PatternUse};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    pack.stack.patterns.push(uki_format::PatternDef { id: "diag".into(), label: "diag".into(), width: 20.0, height: 20.0, pieces: vec![("color1_0".into(), 1301, uki_format::Affine::scale(0.05, 0.05))] });
    let tab = pack.tabs.iter().find(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).unwrap().name.clone();
    let hex = u32::from_str_radix(&a[3], 16).unwrap();
    let rgb = [(hex >> 16) as f32, ((hex >> 8) & 255) as f32, (hex & 255) as f32];
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    ch.colors.insert(tab.clone(), vec![Some(uki_format::Rgba((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)), None, None]);
    if let Ok(o) = std::env::var("OPT") { ch.options.insert(tab.clone(), o.parse().unwrap()); ch.worn.insert(tab.clone(), true); }
    ch.patterns.push(PatternUse { tab, slot: 0, pattern: "diag".into(), scale: 1.0, angle: 0.0, x: 0.0, y: 0.0, ..Default::default() });
    let tree = e.build(&ch);
    fn walk(n: &uki_format::RigNode, path: &str, rgb: &[f32; 3], vis: bool) {
        let vis = vis && n.props.visible && !n.props.is_mask;
        if !vis { return; }
        for c in &n.children {
            let p = if path.is_empty() { c.id.clone() } else { format!("{path}/{}", c.id) };
            if c.props.visible && !c.props.is_mask && c.props.tint.is_some_and(|t| (0..3).all(|k| (t.add[k] - rgb[k]).abs() < 1.5)) {
                fn has_pat(n: &uki_format::RigNode) -> bool { n.children.iter().any(|k| k.id.contains("_pattern") || has_pat(k)) }
                let patterned = n.children.iter().any(|s| s.id == format!("{}_pattern0", c.id)) || has_pat(c);
                if !patterned && !c.id.contains("_pattern") { println!("{p}"); }
            }
            walk(c, &p, rgb, vis);
        }
    }
    walk(&tree, "", &rgb, true);
    fn pats(n: &uki_format::RigNode, at: &str) { for c in &n.children { let p = if at.is_empty() { c.id.clone() } else { format!("{at}/{}", c.id) }; if c.id.contains("_pattern") && !c.id.ends_with("_mask") { println!("PAT {p} tiles {} visible {}", c.children.len(), c.props.visible); } else { pats(c, &p); } } }
    pats(&tree, "");
    fn paths(n: &uki_format::RigNode, at: &str, out: &mut std::collections::HashMap<String, usize>) {
        for c in &n.children {
            let p = if at.is_empty() { c.id.clone() } else { format!("{at}/{}", c.id) };
            *out.entry(p.clone()).or_default() += 1;
            paths(c, &p, out);
        }
    }
    let mut all = std::collections::HashMap::new();
    paths(&tree, "", &mut all);
    // world bounds of the mask copy and of the tiles, for each chest piece's pattern
    fn wb(e: &Engine, n: &uki_format::RigNode, m: &uki_format::Affine, b: &mut [f32; 4], skip_hidden: bool) {
        if skip_hidden && !n.props.visible { return; }
        let m = n.props.transform.then(m);
        if let uki_format::NodeKind::Shape(s) = n.kind {
            if let Some(Some(sb)) = e.shape(s).map(|x| x.bounds()) {
                for (x, y) in [(sb[0], sb[1]), (sb[2], sb[3]), (sb[0], sb[3]), (sb[2], sb[1])] { let (px, py) = m.apply(x, y); b[0] = b[0].min(px); b[1] = b[1].min(py); b[2] = b[2].max(px); b[3] = b[3].max(py); }
            }
        }
        for c in &n.children { wb(e, c, &m, b, true); }
    }
    fn world(tree: &uki_format::RigNode, path: &str) -> uki_format::Affine {
        let mut m = uki_format::Affine::IDENTITY; let mut n = tree; let mut at = String::new();
        for seg in path.split('/') { at = if at.is_empty() { seg.into() } else { format!("{at}/{seg}") }; n = n.children.iter().find(|c| c.id == seg).unwrap(); m = n.props.transform.then(&m); }
        let _ = at; m
    }
    for side in ["ysyatu0", "ysyatu1"] {
        let base = format!("chara/mune/SeihukuMune/{side}/ysyatu/color0_1");
        for k in ["color", "color_pattern0_mask", "color_pattern0"] {
            let p = format!("{base}/{k}");
            let n = tree.find(&p).unwrap();
            let parent_w = world(&tree, &base);
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            wb(&e, n, &parent_w, &mut b, false);
            println!("{side} {k}: world bounds {:?}", b.map(|v| v.round()));
        }
    }
    {
        let target = "chara/mune/SeihukuMune/ysyatu0/ysyatu/color0_1/color";
        let mut n = &tree; let mut at = String::new();
        for seg in target.split('/') {
            let idx = n.children.iter().position(|c| c.id == seg).unwrap();
            for (i, c) in n.children.iter().enumerate().take(idx) {
                if c.props.clip_depth > 0 { println!("CLIP at {at}: {} clip_depth {} (index {i}), target index {idx} depth {}", c.id, c.props.clip_depth, n.children[idx].depth); }
            }
            if n.props.mask.is_some() { println!("MASKED {at}: {:?}", n.props.mask); }
            at = if at.is_empty() { seg.into() } else { format!("{at}/{seg}") };
            n = &n.children[idx];
        }
    }
    for side in ["ysyatu0"] {
        let n = tree.find(&format!("chara/mune/SeihukuMune/{side}/ysyatu/color0_1/color")).unwrap();
        fn pr(n: &uki_format::RigNode, d: usize) { println!("PROPS {:w$}{} depth {} vis {} clip_depth {} is_mask {} mask {:?} tf {:?}", "", n.id, n.depth, n.props.visible, n.props.clip_depth, n.props.is_mask, n.props.mask, n.props.transform.0, w = d * 2); for c in &n.children { pr(c, d + 1); } }
        pr(n, 0);
    }
    let mut dup: Vec<_> = all.iter().filter(|(p, n)| **n > 1 && p.contains("SeihukuMune")).collect();
    dup.sort();
    for (p, n) in dup.iter().take(12) { println!("DUP {n} {p}"); }
    if let Some(q) = a.get(4) {
        let n = tree.find(q).unwrap();
        for c in &n.children {
            println!("  {} props: transform {:?} clip_depth {} blend {:?} frame {} sprite {:?}", c.id, c.props.transform.0, c.props.clip_depth, c.props.blend, c.props.frame, c.sprite.as_ref().map(|s| format!("{s:?}").chars().take(80).collect::<String>()));
            if c.id.ends_with("_pattern0") { if let Some(t) = c.children.first() { println!("    first tile transform {:?}", t.props.transform.0); } }
            println!("  child {} visible {} mask {:?} is_mask {} kind {:?} tint {:?} n_children {}", c.id, c.props.visible, c.props.mask, c.props.is_mask, match c.kind { uki_format::NodeKind::Shape(s) => format!("shape {s}"), _ => "group".into() }, c.props.tint.map(|t| t.add), c.children.len());
            for g in &c.children { println!("     {} visible {} kind {}", g.id, g.props.visible, match g.kind { uki_format::NodeKind::Shape(s) => format!("shape {s}"), _ => "group".into() }); }
        }
    }
}
