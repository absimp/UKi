//! Dev probe: every hit box shape in KKL's SWFs (placements named hitTest* / SHitTest*): bounds, strokes, fill extents.
use uki_swf::{Character, Movie, Seg};
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "swf")).collect();
    files.sort();
    let mut seen = std::collections::HashSet::new();
    for f in files {
        let Ok(m) = Movie::load_file(&f) else { continue };
        for c in m.characters.values() {
            let Character::Sprite(sp) = c else { continue };
            for fr in &sp.frames {
                for p in &fr.places {
                    let (Some(n), Some(id)) = (p.name.as_deref(), p.character) else { continue };
                    if !(n.starts_with("hitTest") || n.starts_with("SHitTest")) { continue }
                    if !seen.insert((m.name.clone(), id)) { continue }
                    let mut ids = vec![(id, String::new())];
                    if let Some(Character::Sprite(inner)) = m.characters.get(&id) {
                        ids = inner.frames.iter().flat_map(|f| f.places.iter()).filter_map(|q| q.character.map(|c| (c, format!(" child m={:?}", q.matrix)))).collect();
                    }
                    for (id, note) in ids {
                    let Some(Character::Shape(s)) = m.characters.get(&id) else { println!("{} {n} id{id} not a shape", m.name); continue };
                    let mut ext = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
                    let mut strokes = Vec::new();
                    for l in &s.layers {
                        for fl in &l.fills { for sg in &fl.path { let (x, y) = match *sg { Seg::Move(x, y) | Seg::Line(x, y) | Seg::Quad(_, _, x, y) => (x, y) }; ext = [ext[0].min(x), ext[1].min(y), ext[2].max(x), ext[3].max(y)]; } }
                        for st in &l.strokes { strokes.push(st.style.width); }
                    }
                    let b = &s.bounds;
                    println!("{} {n} id{id} bounds [{} {} {} {}] fill [{} {} {} {}] strokes {:?}{note}", m.name, b.x_min, b.y_min, b.x_max, b.y_max, ext[0], ext[1], ext[2], ext[3], strokes);
                    }
                }
            }
        }
    }
}
