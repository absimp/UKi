//! Count shapes with bitmap fills and bitmap tags per SWF: bitmapfills <dir>
use uki_swf::{Fill, Character, Movie};
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "swf")).collect();
    files.sort();
    let (mut ts, mut tb) = (0, 0);
    for p in files {
        let Ok(m) = Movie::load_file(&p) else { continue };
        let mut shapes = 0;
        let mut bitmaps = 0;
        for c in m.characters.values() {
            match c {
                Character::Shape(s) => {
                    if s.layers.iter().any(|l| l.fills.iter().any(|f| matches!(f.fill, Fill::Bitmap { .. }))) {
                        shapes += 1;
                    }
                }
                Character::Bitmap(_) => bitmaps += 1,
                _ => {}
            }
        }
        // which sprites (by instance name / class) place a bitmap-filled shape
        let bm: std::collections::HashSet<u16> = m.characters.iter().filter_map(|(id, c)| match c {
            Character::Shape(s) if s.layers.iter().any(|l| l.fills.iter().any(|f| matches!(f.fill, Fill::Bitmap { .. }))) => Some(*id),
            _ => None,
        }).collect();
        let classes: std::collections::HashMap<u16, &String> = m.classes.iter().map(|(k, v)| (*v, k)).collect();
        for (id, c) in &m.characters {
            if let Character::Sprite(sp) = c {
                let names: Vec<String> = sp.frames.iter().flat_map(|f| &f.places).filter(|p| p.character.is_some_and(|c| bm.contains(&c))).map(|p| p.name.clone().unwrap_or_default()).collect();
                if !names.is_empty() {
                    println!("   sprite {id} class {:?}: {} places {:?}", classes.get(id), names.len(), &names[..names.len().min(4)]);
                }
            }
        }
        if shapes > 0 {
            println!("{:30} {shapes} bitmap-filled shapes, {bitmaps} lossless bitmaps", p.file_name().unwrap().to_string_lossy());
        }
        ts += shapes;
        tb += bitmaps;
    }
    println!("total {ts} shapes, {tb} bitmaps");
}
