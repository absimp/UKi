//! Print a pack sprite's frames: spritedump <pack> <sprite index>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let engine = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    if let Some(i) = a[2].strip_prefix("shape:") {
        let art = &engine.pack().shapes[i.parse::<usize>().unwrap()];
        println!("shape {i}: {} paths, bounds {:?}", art.paths.len(), art.bounds());
        return;
    }
    let d = match a[2].parse::<usize>() { Ok(i) => &engine.pack().sprites[i], Err(_) => engine.pack().sprites.iter().find(|d| d.name == a[2]).unwrap() };
    println!("{} frames {}", d.name, d.frames.len());
    for (i, f) in d.frames.iter().enumerate() {
        println!("frame {}: {}", i + 1, f.iter().map(|s| format!("{}@{} {:?}", s.id, s.depth, s.art)).collect::<Vec<_>>().join(", "));
    }
}
