//! patterncheck <pack> <out.png> [tab] [slot] [scale] [angle]: a dots tile (made here from SVG) laid over an item's
//! colour slot on the default character; writes <out> with the pattern and <out>_plain.png without
use uki_engine::{Engine, PatternUse, RenderOptions};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let tab = a.get(3).cloned().unwrap_or("Skirt".into());
    let tab = pack.tabs.iter().find(|t| t.name == tab || pack.names.tabs.get(&t.name) == Some(&tab)).unwrap().name.clone();
    let slot: u8 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(0);
    // a 12 x 12 tile: one dot in the item's second colour, a small one in its third
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12">
      <g id="color1_0"><circle cx="3" cy="3" r="2.2" fill="#ffffff"/></g>
      <g id="color2_0"><circle cx="9" cy="9" r="1.2" fill="#000000"/></g></svg>"##;
    let pieces = uki_items::import_slot_art(&mut pack, "dots.svg", svg.as_bytes()).unwrap();
    println!("tile pieces: {:?}", pieces.iter().map(|p| &p.0).collect::<Vec<_>>());
    pack.stack.patterns.push(uki_format::PatternDef { id: "test:dots".into(), label: "Dots".into(), width: 12.0, height: 12.0, pieces });
    let e = Engine::new(pack);
    let mut ch = e.default_character();
    let opt = RenderOptions { scale: 2.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 900, x: 300.0, y: 880.0 }) };
    // distinct colours, so the dots show: main navy, dots white and red
    ch.colors.insert(tab.clone(), vec![Some(uki_format::Rgba(40, 50, 90, 255)), Some(uki_format::Rgba(250, 250, 250, 255)), Some(uki_format::Rgba(220, 40, 40, 255))]);
    let plain = e.render(&ch, &opt);
    ch.patterns.push(PatternUse { tab: tab.clone(), slot, pattern: "test:dots".into(), scale: a.get(5).and_then(|x| x.parse().ok()).unwrap_or(1.0), angle: a.get(6).and_then(|x| x.parse().ok()).unwrap_or(0.0), x: 0.0, y: 0.0, ..Default::default() });
    let tree = e.build(&ch);
    fn walk(n: &uki_format::RigNode, path: &str, root: &uki_format::RigNode, k: &mut usize) {
        if n.id.ends_with("_pattern0") && *k < 3 {
            *k += 1;
            let m = n.props.mask.clone().unwrap_or_default();
            println!("{path}: {} tiles, mask {m} found {} vis {}", n.children.len(), root.find(&m).is_some(), n.props.visible);
        }
        for c in &n.children { walk(c, &format!("{path}/{}", c.id), root, k); }
    }
    walk(&tree, "", &tree, &mut 0);
    let t = std::time::Instant::now();
    let with = e.render(&ch, &opt);
    println!("render with pattern {:?}", t.elapsed());
    let off = plain.rgba.chunks_exact(4).zip(with.rgba.chunks_exact(4)).filter(|(p, q)| p != q).count();
    println!("{off} pixels changed");
    std::fs::write(&a[2], with.to_png()).unwrap();
    std::fs::write(a[2].replace(".png", "_plain.png"), plain.to_png()).unwrap();
    // the SVG export draws it too
    let svg = e.render_svg(&ch, &opt, true).text;
    println!("svg has pattern groups: {}", svg.matches("_pattern0").count());
}
