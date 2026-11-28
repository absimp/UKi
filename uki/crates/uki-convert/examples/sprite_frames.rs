//! Print a sprite's timeline: sprite_frames <swf> <class|id> [frame ...]  (no frames: list classes matching)
use uki_swf::Character;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = uki_swf::Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    let id = match a[2].parse::<u16>() {
        Ok(i) => i,
        Err(_) => match movie.classes.get(&a[2]) {
            Some(i) => *i,
            None => {
                let mut v: Vec<_> = movie.classes.iter().filter(|(k, _)| k.to_lowercase().contains(&a[2].to_lowercase())).collect();
                v.sort();
                for (k, i) in v { println!("{k} = {i}"); }
                return;
            }
        },
    };
    let Some(Character::Sprite(s)) = movie.characters.get(&id) else { println!("not a sprite"); return };
    println!("sprite {id}: {} frames", s.frames.len());
    let frames: Vec<usize> = a[3..].iter().filter_map(|x| x.parse().ok()).collect();
    // replay the display list up to each wanted frame
    let mut list: std::collections::BTreeMap<u16, (u16, Option<String>, Option<uki_swf::Matrix>)> = Default::default();
    for (i, f) in s.frames.iter().enumerate() {
        for d in &f.removes { list.remove(d); }
        for p in &f.places {
            let e = list.entry(p.depth).or_insert((0, None, None));
            if let Some(c) = p.character { e.0 = c; }
            if p.name.is_some() { e.1 = p.name.clone(); }
            if p.matrix.is_some() { e.2 = p.matrix; }
        }
        if frames.contains(&(i + 1)) {
            println!("frame {}:", i + 1);
            for (d, (c, n, m)) in &list {
                let kind = match movie.characters.get(c) { Some(Character::Sprite(_)) => "sprite", Some(Character::Shape(_)) => "shape", _ => "?" };
                println!("  depth {d} char {c} ({kind}) name {:?} m {:?}", n, m.map(|m| [m.a, m.b, m.c, m.d, m.tx / 20.0, m.ty / 20.0]));
            }
        }
    }
}
