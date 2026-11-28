//! Render a Kisekae code with UKi: rendercode <pack> <code_tables.json> <code.txt> <out.png> [scale]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = uki_kkcode::Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap());
    let ch = uki_kkcode::import_character(std::fs::read_to_string(&a[3]).unwrap().trim(), &t, &engine).unwrap();
    let scale = a.get(5).map_or(1.0, |s| s.parse().unwrap());
    let img = engine.render(&ch, &uki_engine::RenderOptions { scale, padding: 4, threads: 0, focus: None, canvas: None });
    std::fs::write(&a[4], img.to_png()).unwrap();
}
