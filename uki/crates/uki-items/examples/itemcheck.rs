//! itemcheck <pack> <items folder> <out prefix>: add the folder's items to the pack and draw the default character
//! wearing each, at its art colours (<out>_<id>.png) and with custom slot colours (<out>_<id>_c.png).
use uki_engine::{Engine, RenderOptions};
use uki_format::Rgba;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).expect("pack")).expect("pack");
    let added = uki_items::add_folder(&mut pack, std::path::Path::new(&a[2])).expect("items");
    let e = Engine::new(pack);
    let opt = RenderOptions { scale: 2.0, padding: 4, threads: 0, focus: Some(uki_engine::Focus { node: "chara/head".into(), size: 260.0, dx: 0.0, dy: -40.0 }), canvas: None };
    for it in &added {
        println!("{} -> {} option {} ({} pieces, {} coloured)", it.id, it.tab, it.option, it.pieces, it.colored);
        let mut ch = e.default_character();
        ch.options.insert(it.tab.clone(), it.option);
        std::fs::write(format!("{}_{}.png", a[3], it.id), e.render(&ch, &opt).to_png()).unwrap();
        ch.colors.insert(it.tab.clone(), vec![Some(Rgba(200, 40, 60, 255)), Some(Rgba(250, 250, 250, 255)), None]);
        std::fs::write(format!("{}_{}_c.png", a[3], it.id), e.render(&ch, &opt).to_png()).unwrap();
    }
}
