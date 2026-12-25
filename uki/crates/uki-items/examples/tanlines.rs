//! tanlines <pack> <out.png> [<tab> <option> <amount 0-100>]...: a bare character without tan (left) and with tan
//! lines in the given items' shapes (right), the Tan colour dark. PAINT="Tab:option:RRGGBB:amount;...": paint in
//! those items' shapes as well (`Character::paint`)
use uki_engine::{Engine, RenderOptions};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let internal = |n: &str| p.tabs.iter().find(|t| t.name == n || t.label == n || p.names.tabs.get(&t.name).map(|s| s.as_str()) == Some(n)).unwrap_or_else(|| panic!("no tab {n}")).name.clone();
    let e = Engine::new(p.clone());
    let mut ch = e.default_character();
    for t in &p.tabs { ch.worn.insert(t.name.clone(), false); }
    let tc = std::env::var("TAN").ok().and_then(|h| u32::from_str_radix(&h, 16).ok()).unwrap_or(0x965a32);
    ch.colors.insert(internal("Tan"), vec![Some(uki_format::Rgba((tc >> 16) as u8, (tc >> 8) as u8, tc as u8, 255)); 3]);
    // OPTS="Tab=option,...": extra options (shown); WEAR="Tab=option": the worn picture wears this instead
    for kv in std::env::var("OPTS").unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap();
        ch.options.insert(internal(k), v.parse().unwrap());
        ch.worn.insert(internal(k), true);
    }
    if let Ok(o) = std::env::var("TANOPT") { ch.options.insert(internal("Tan"), o.parse().unwrap()); }
    let sc: f32 = std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let opt = RenderOptions { scale: sc, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec { width: (300.0 * sc) as u32, height: (480.0 * sc) as u32, x: 150.0 * sc, y: 440.0 * sc }) };
    let before = e.render(&ch, &opt);
    for k in a[3..].chunks(3) {
        ch.tan_lines.push((internal(&k[0]), k[1].parse().unwrap(), k[2].parse::<f32>().unwrap() / 100.0));
    }
    for p in std::env::var("PAINT").unwrap_or_default().split(';').filter(|x| !x.is_empty()) {
        let f: Vec<&str> = p.split(':').collect();
        let c = u32::from_str_radix(f[2], 16).unwrap();
        ch.paint.push(uki_engine::Paint { tab: internal(f[0]), option: f[1].parse().unwrap(), color: uki_format::Rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, 255), amount: f[3].parse::<f32>().unwrap() / 100.0 });
    }
    let after = e.render(&ch, &opt);
    // the items worn as clothes (to compare the tan shapes with)
    let mut worn = ch.clone();
    for (t, o, _) in ch.tan_lines.clone() { worn.options.insert(t.clone(), o); worn.worn.insert(t, true); }
    if let Ok(w) = std::env::var("WEAR") { let (k, v) = w.split_once('=').unwrap(); worn.options.insert(internal(k), v.parse().unwrap()); worn.worn.insert(internal(k), true); }
    if std::env::var("WEAR").is_err() { worn.tan_lines.clear(); worn.paint.clear(); }
    std::fs::write(a[2].replace(".png", "_worn.png"), e.render(&worn, &opt).to_png()).unwrap();
    std::fs::write(a[2].replace(".png", "_before.png"), before.to_png()).unwrap();
    std::fs::write(&a[2], after.to_png()).unwrap();
}
