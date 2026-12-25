//! patternpaths <pack> [out dir]: a pattern set through the character JSON (as games do) drawn by every output: the
//! CPU picture, the layers stacked, and the graphics card (plain and kept layers + mix). Prints how many pixels the
//! pattern changes in each and how far each output is from the CPU picture.
use serde_json::json;
use uki_engine::{Engine, Image};

fn off(a: &Image, b: &Image) -> usize {
    if (a.width, a.height) != (b.width, b.height) {
        return usize::MAX;
    }
    a.rgba.chunks(4).zip(b.rgba.chunks(4)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 16)).count()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12">
      <g id="color1_0"><circle cx="3" cy="3" r="2.2" fill="#ffffff"/></g>
      <g id="color2_0"><circle cx="9" cy="9" r="1.2" fill="#000000"/></g></svg>"##;
    let pieces = uki_items::import_slot_art(&mut pack, "dots.svg", svg.as_bytes()).unwrap();
    pack.stack.patterns.push(uki_format::PatternDef { id: "test:dots".into(), label: "Dots".into(), width: 12.0, height: 12.0, pieces });
    let e = Engine::new(pack);
    let base = uki::character_json(&e, &e.default_character());
    let mut ch = base.clone();
    ch["colors"]["Skirt"] = json!(["283C5A", "FAFAFA", "DC2828"]);
    let plain_json = ch.to_string();
    ch["patterns"] = json!([{ "tab": "Skirt", "slot": 0, "pattern": "test:dots", "scale": 1.5, "angle": 20 }]);
    let with_json = ch.to_string();
    let opts = json!({ "scale": 2.0, "padding": 0, "canvas": { "width": 600, "height": 900, "x": 300, "y": 880 } }).to_string();

    let cpu = |c: &str| {
        let (ch, opt, o) = uki::prepare(&e, c, &opts).unwrap();
        uki::picture(&e, &ch, &opt, &o)
    };
    let (plain, with) = (cpu(&plain_json), cpu(&with_json));
    println!("CPU: pattern changes {} px", off(&plain, &with));

    // the skirt's own layer, with and without the pattern
    let skirt = |c: &str| {
        let (ch, opt, _) = uki::prepare(&e, c, &opts).unwrap();
        let l = e.render_layers(&ch, &opt, e.layer_items());
        l.layers.into_iter().find(|x| x.under.is_empty() && x.owner.as_deref().map(|o| e.names().public(uki_format::NameKind::Tab, o)) == Some("Skirt".to_string())).map(|x| x.image)
    };
    match (skirt(&plain_json), skirt(&with_json)) {
        (Some(a), Some(b)) => println!("layers: skirt layer {}x{}, pattern changes {} px", b.width, b.height, off(&a, &b)),
        _ => println!("layers: NO skirt layer"),
    }
    match uki::gpu::open() {
        Ok(mut g) => {
            let card = uki::gpu::render(&mut g, &e, &with_json, &opts).unwrap();
            let card_plain = uki::gpu::render(&mut g, &e, &plain_json, &opts).unwrap();
            println!("card: pattern changes {} px; card vs CPU {} px off", off(&card_plain, &card), off(&with, &card));
            let kept = uki::gpu::layers(&e, &with_json, &opts).unwrap();
            let mixed = uki::gpu::mix(&mut g, &e, &kept, "{}").unwrap();
            println!("kept layers mixed vs CPU: {} px off", off(&with, &mixed));
            if let Some(dir) = a.get(2) {
                for (n, i) in [("pattern_cpu", &with), ("pattern_card", &card), ("pattern_mix", &mixed)] {
                    std::fs::write(format!("{dir}/{n}.png"), i.to_png()).unwrap();
                }
            }
        }
        Err(err) => println!("card: {err}"),
    }
    let svg = uki::render_svg(&e, &with_json, &opts).unwrap();
    let plain_svg = uki::render_svg(&e, &plain_json, &opts).unwrap();
    println!("SVG: {} bytes with pattern, {} without", svg.len(), plain_svg.len());
}
