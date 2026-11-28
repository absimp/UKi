//! Shapes placed under hit-box names (hitTest*/SHitTest*): hitshapes <swf>
//! Prints name, shape id, bounds (px), placement matrix, fills/strokes (width px, no_scale) per shape.
use uki_swf::Character;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = uki_swf::Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut ids: Vec<_> = movie.characters.keys().copied().collect();
    ids.sort();
    for id in ids {
        let Some(Character::Sprite(s)) = movie.characters.get(&id) else { continue };
        for f in &s.frames {
            for p in &f.places {
                let (Some(n), Some(c)) = (p.name.as_deref(), p.character) else { continue };
                if !(n.starts_with("hitTest") || n.starts_with("SHitTest")) || !seen.insert((n.to_string(), c)) {
                    continue;
                }
                let mut c = c;
                let mut inner = String::new();
                while let Some(Character::Sprite(sp)) = movie.characters.get(&c) {
                    let Some(p2) = sp.frames.iter().flat_map(|f| f.places.iter()).find(|p| p.character.is_some()) else { break };
                    inner += &format!(" > {:?}", p2.matrix.as_ref().map(|m| (m.a, m.b, m.c, m.d, m.tx as f32 / 20.0, m.ty as f32 / 20.0)));
                    c = p2.character.unwrap();
                }
                print!("{inner} ");
                let desc = match movie.characters.get(&c) {
                    Some(Character::Shape(sh)) => {
                        let b = &sh.bounds;
                        let strokes: Vec<String> = sh.layers.iter().flat_map(|l| l.strokes.iter().map(|s| format!("w{} ns{}", s.style.width as f32 / 20.0, s.style.no_scale))).collect();
                        let fills: usize = sh.layers.iter().map(|l| l.fills.len()).sum();
                        format!("shape bounds [{} {} {} {}] fills {fills} strokes {strokes:?}", b.x_min as f32 / 20.0, b.y_min as f32 / 20.0, b.x_max as f32 / 20.0, b.y_max as f32 / 20.0)
                    }
                    Some(Character::Sprite(_)) => "sprite".into(),
                    _ => "other".into(),
                };
                println!("{n} in {id} char {c} m {:?}: {desc}", p.matrix.as_ref().map(|m| (m.a, m.b, m.c, m.d, m.tx as f32 / 20.0, m.ty as f32 / 20.0)));
            }
        }
    }
}
