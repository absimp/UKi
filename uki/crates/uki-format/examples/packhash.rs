//! packhash <pack> [field [out.json]]: a hash per top-level field of a pack, to see where two packs differ;
//! with a field, a hash per element of it (or the field as JSON into a file).
use std::hash::{Hash, Hasher};

fn hash(v: &serde_json::Value) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.to_string().hash(&mut h);
    h.finish()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).expect("read pack")).expect("pack");
    let v = serde_json::to_value(&pack).expect("json");
    let fields = v.as_object().expect("object");
    match a.get(2) {
        None => {
            for (k, f) in fields {
                println!("{k}\t{:016x}\t{}", hash(f), f.as_array().map_or(1, |x| x.len()));
            }
        }
        Some(k) => {
            let f = &fields[k.as_str()];
            match a.get(3) {
                Some(out) => std::fs::write(out, serde_json::to_string_pretty(f).unwrap()).expect("write"),
                None => {
                    for (i, e) in f.as_array().map(|x| x.as_slice()).unwrap_or(std::slice::from_ref(f)).iter().enumerate() {
                        println!("{i}\t{:016x}", hash(e));
                    }
                }
            }
        }
    }
}
