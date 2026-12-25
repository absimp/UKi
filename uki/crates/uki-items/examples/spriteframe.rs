//! spriteframe <pack> <sprite name or index> <frame>: the frame's slots (id, depth, clip depth, art), nested sprites
//! with their frame counts
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let i = a[2].parse::<usize>().ok().unwrap_or_else(|| p.sprites.iter().position(|d| d.name == a[2]).unwrap());
    let f: usize = a[3].parse().unwrap();
    let d = &p.sprites[i];
    println!("{} ({} frames)", d.name, d.frames.len());
    for s in &d.frames[f - 1] {
        let extra = match s.art { uki_format::SlotArt::Sprite(j) => format!(" -> {} ({} frames)", p.sprites[j as usize].name, p.sprites[j as usize].frames.len()), _ => String::new() };
        println!("  {} depth {} clip {} {:?}{extra}", s.id, s.depth, s.clip_depth, s.art);
    }
}
