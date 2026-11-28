//! Placements whose instance name contains a string: named <swf> <substring>
//! Prints "sprite <id> frame <n> depth <d> name char matrix" for every PlaceObject that sets such a name or moves it.
use uki_swf::Character;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = uki_swf::Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    let mut ids: Vec<_> = movie.characters.keys().copied().collect();
    ids.sort();
    for id in ids {
        let Some(Character::Sprite(s)) = movie.characters.get(&id) else { continue };
        let mut names = std::collections::HashMap::new();
        for (i, f) in s.frames.iter().enumerate() {
            for p in &f.places {
                if let Some(n) = &p.name {
                    names.insert(p.depth, n.clone());
                }
                let Some(n) = names.get(&p.depth) else { continue };
                if !n.contains(&a[2]) {
                    continue;
                }
                println!("sprite {id} frame {} depth {} {n} char {:?} m {:?}", i + 1, p.depth, p.character, p.matrix.as_ref().map(|m| (m.a, m.b, m.c, m.d, m.tx as f32 / 20.0, m.ty as f32 / 20.0)));
            }
            for d in &f.removes {
                names.remove(d);
            }
        }
    }
}
