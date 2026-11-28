//! Print a sprite's timeline (all frames): `sprite <file.swf> <id>`; shapes show their bounds in px.
//! `sprite <file.swf> <text>` lists the classes whose name contains <text>.
use uki_swf::{Character, Movie};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    if let Some(name) = a[2].strip_prefix("name:") {
        // sprites whose timeline places an instance with this name
        let mut ids: Vec<_> = movie.characters.keys().copied().collect();
        ids.sort();
        for id in ids {
            if let Some(Character::Sprite(sp)) = movie.characters.get(&id) {
                for (i, f) in sp.frames.iter().enumerate() {
                    for p in f.places.iter().filter(|p| p.name.as_deref() == Some(name)) {
                        println!("sprite {id} f{} d{} ch={:?}", i + 1, p.depth, p.character);
                    }
                }
            }
        }
        return;
    }
    let Ok(id) = a[2].parse::<u16>() else {
        let mut v: Vec<_> = movie.classes.iter().filter(|(c, _)| c.contains(a[2].as_str())).collect();
        v.sort();
        for (c, id) in v {
            println!("{c} {id}");
        }
        return;
    };
    let Some(Character::Sprite(sp)) = movie.characters.get(&id) else { panic!("{id} is not a sprite") };
    for (i, f) in sp.frames.iter().enumerate() {
        for d in &f.removes {
            println!("f{} remove d{}", i + 1, d);
        }
        for p in &f.places {
            let what = match p.character.and_then(|c| movie.characters.get(&c)) {
                Some(Character::Shape(s)) => {
                    let b = &s.bounds;
                    format!("shape [{:.2} {:.2} {:.2} {:.2}]", b.x_min as f64 / 20.0, b.y_min as f64 / 20.0, b.x_max as f64 / 20.0, b.y_max as f64 / 20.0)
                }
                Some(Character::Sprite(_)) => "sprite".into(),
                Some(_) => "other".into(),
                None => String::new(),
            };
            println!("f{} d{} move={} ch={:?} name={:?} cd={:?} {}", i + 1, p.depth, p.is_move, p.character, p.name, p.clip_depth, what);
        }
    }
}
