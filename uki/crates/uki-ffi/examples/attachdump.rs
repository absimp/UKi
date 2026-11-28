//! attachdump <pack>: every accessory family's attach points and the rig node each side mounts on (for the docs).
use uki_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    for f in &e.pack().accessories {
        println!("{} (default {})", f.name, f.default_attach);
        for p in &f.attach {
            let mut parents: Vec<String> = p.mounts.iter().map(|m| format!("{}:{}", m.side, m.parent)).collect();
            parents.sort();
            parents.dedup();
            println!("  {:>3} {}", p.value, parents.join("  "));
        }
    }
}
