//! Sprites whose frame labels match a regex-free substring: labels <swf> <substring>
//! Prints "sprite <id> frames <n>: <frame>=<label> ..." (frames 1-based; a label holds until the next one).
use uki_swf::Character;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = uki_swf::Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    let mut ids: Vec<_> = movie.characters.keys().copied().collect();
    ids.sort();
    for id in ids {
        let Some(Character::Sprite(s)) = movie.characters.get(&id) else { continue };
        let labels: Vec<String> = s.frames.iter().enumerate().filter_map(|(i, f)| f.label.as_ref().map(|l| format!("{}={l}", i + 1))).collect();
        if labels.iter().any(|l| l.contains(&a[2])) {
            println!("sprite {id} frames {}: {}", s.frames.len(), labels.join(" "));
        }
    }
}
