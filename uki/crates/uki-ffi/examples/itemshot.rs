//! itemshot <pack> <addon folder|-> <character.json> <out.png> [scale] [x y w h] [set Tab=option ...]: one character
//! rendered with a loose add-on folder stacked on the pack (`-`: none), zoomed and cropped (x, y: where the character's
//! origin goes on the canvas). For checking a hand-made item quickly without the editor.
use uki_engine::{Engine, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    if a[2] != "-" {
        let add = uki_items::AddOn::from_folder(std::path::Path::new(&a[2])).unwrap();
        let (p, rep) = uki_items::load_stack(pack, vec![add], None);
        for e in &rep.errors { eprintln!("stack error: {e}"); }
        for s in &rep.skipped { eprintln!("skipped: {s:?}"); }
        for n in &p.stack.items { eprintln!("item {} -> {} {}", n.id, n.tab, n.option); }
        pack = p;
    }
    if std::env::var("SHOT_DEBUG").is_ok() {
        eprintln!("sprites {}", pack.sprites.len());
        for (i, d) in pack.sprites.iter().enumerate().filter(|(_, d)| d.name.contains("+item")) { eprintln!("  {i} {} frames {} f1 {:?}", d.name, d.frames.len(), d.frames.get(1).map(|f| f.iter().map(|x| x.id.clone()).collect::<Vec<_>>())); }
        for s in pack.stack.sprite_swaps.iter() { eprintln!("  swap {s:?}"); }
        if let Ok(w) = std::env::var("SHOT_SPRITE") { let (i, f) = w.split_once(':').unwrap(); let d = &pack.sprites[i.parse::<usize>().unwrap()]; for x in &d.frames[f.parse::<usize>().unwrap() - 1] { eprintln!("  sprite {} f{f}: {} depth {} clip {} art {:?}", d.name, x.id, x.depth, x.clip_depth, match &x.art { uki_format::SlotArt::Sprite(n) => format!("sprite {n}"), uki_format::SlotArt::Shape(n) => format!("shape {n}"), _ => "empty".into() }); } }
    }
    let e = Engine::new(pack);
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let num = |i: usize, d: f32| a.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(d);
    let scale = num(5, 1.0);
    for kv in a.iter().skip(10) {
        let (k, val) = kv.split_once('=').unwrap();
        v["options"][k] = serde_json::json!(val.parse::<u32>().unwrap());
        v["worn"][k] = serde_json::json!(true);
    }
    let c = uki::character(&e, &v);
    if let Ok(dbg) = std::env::var("SHOT_DEBUG") {
        eprintln!("options {:?}", c.options.iter().filter(|(k, _)| k.starts_with("Kutu")).collect::<Vec<_>>());
        let t = e.build(&c);
        for p in dbg.split(',') {
            match t.find(p) { Some(n) => eprintln!("{p}: sprite {:?} frame {} visible {} tint {:?} m {:?} kind {:?} kids {:?}", n.sprite, n.props.frame, n.props.visible, n.props.tint, n.props.transform, n.kind, n.children.iter().map(|k| k.id.clone()).collect::<Vec<_>>()), None => eprintln!("{p}: not found") }
        }
    }
    let opt = RenderOptions { scale, padding: 0, threads: 0, focus: None, canvas: Some(uki_engine::CanvasSpec {
        width: num(8, 600.0) as u32, height: num(9, 760.0) as u32, x: num(6, 300.0), y: num(7, 700.0) }) };
    std::fs::write(&a[4], e.render(&c, &opt).to_png()).unwrap();
}
