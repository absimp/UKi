//! Where a shape sits in one build and what is at the same steps in another.
//!   idtrace <old.swf> <new.swf> <id>...
use uki_swf::{Character, Movie};

fn kind(m: &Movie, id: Option<u16>) -> String {
    match id.and_then(|i| m.characters.get(&i)) {
        Some(Character::Shape(_)) => "shape".into(),
        Some(Character::Sprite(s)) => format!("sprite({} frames)", s.frames.len()),
        Some(Character::Bitmap(_)) => "bitmap".into(),
        Some(Character::Other(_)) => "other".into(),
        None => "-".into(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (old, new) = (Movie::load_file(a[0].as_ref()).unwrap(), Movie::load_file(a[1].as_ref()).unwrap());
    let places = uki_convert::idmap::places(&old);
    for id in &a[2..] {
        let id: u16 = id.parse().unwrap();
        let Some(p) = places.get(&id) else {
            println!("{id}: not placed anywhere in old");
            continue;
        };
        println!("{id}: {:?}", p.iter().map(|s| if s.0.is_empty() { format!("f{}d{}", s.1, s.2) } else { s.0.clone() }).collect::<Vec<_>>());
        for n in 1..=p.len() {
            let (o, w) = (uki_convert::idmap::at(&old, &p[..n]), uki_convert::idmap::at(&new, &p[..n]));
            println!("   step {n}: old {:?} {}  new {:?} {}", o, kind(&old, o), w, kind(&new, w));
        }
    }
}
