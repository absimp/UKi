//! spriteframes <pack> <path>...: the sprite behind each node (default character): its name and how many pieces
//! each frame holds.
use uki_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let mut ch = e.default_character();
    for (var, into) in [("OPTS", 0), ("SLIDERS", 1)] {
        for kv in std::env::var(var).unwrap_or_default().split(',').filter(|x| !x.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            if into == 0 { ch.options.insert(k.into(), v.parse().unwrap()); } else { ch.sliders.insert(k.into(), v.parse().unwrap()); }
        }
    }
    let tree = e.build(&ch);
    for p in &a[2..] {
        let Some(n) = tree.find(p) else { println!("{p}: not in tree"); continue };
        match n.sprite.and_then(|s| e.pack().sprites.get(s as usize)) {
            Some(s) => {
                println!("{p}: sprite {} '{}', {} frames, pieces per frame {:?}", n.sprite.unwrap(), s.name, s.frames.len(), s.frames.iter().map(|f| f.len()).collect::<Vec<_>>());
                // per frame: each piece's alpha (colour transform) when it carries one
                let al: Vec<String> = s.frames.iter().map(|f| f.iter().map(|x| format!("{:.2}", x.tint.map_or(1.0, |t| t.mult[3]))).collect::<Vec<_>>().join("/")).collect();
                println!("   alpha per frame: {}", al.join(" "));
            }
            None => println!("{p}: no sprite, {} children", n.children.len()),
        }
    }
}
