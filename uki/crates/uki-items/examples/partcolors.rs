//! partcolors <pack> <out.png> [Part=RRGGBB ...]: the default character with body parts in their own skin colour
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let e = uki_engine::Engine::new(p);
    let mut ch = e.default_character();
    for kv in &a[3..] {
        let (k, v) = kv.split_once('=').unwrap();
        let h = |i: usize| u8::from_str_radix(&v[i..i + 2], 16).unwrap();
        ch.part_colors.push((k.to_string(), uki_format::Rgba(h(0), h(2), h(4), 255)));
    }
    let opt = uki_engine::RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    std::fs::write(&a[2], e.render(&ch, &opt).to_png()).unwrap();
}
