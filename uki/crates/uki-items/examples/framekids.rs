//! framekids <pack> <sprite name or index>: per frame, the nested clips (id -> sprite index, its frame count)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let i = a[2].parse::<usize>().ok().unwrap_or_else(|| p.sprites.iter().position(|d| d.name == a[2]).unwrap());
    let d = &p.sprites[i];
    println!("{} {} frames", d.name, d.frames.len());
    for (f, fr) in d.frames.iter().enumerate() {
        let v: Vec<String> = fr.iter().map(|s| match s.art { uki_format::SlotArt::Sprite(k) => format!("{}=>{}({}f '{}')", s.id, k, p.sprites[k as usize].frames.len(), p.sprites[k as usize].name), uki_format::SlotArt::Shape(k) => format!("{}:shape{}", s.id, k), _ => format!("{}:empty", s.id) }).collect();
        println!("  f{} {}", f + 1, v.join(", "));
    }
}
