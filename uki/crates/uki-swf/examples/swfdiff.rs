//! Compare the exported symbols of two SWF files (e.g. Kisekae 174 vs KKL) by content.
//!   swfdiff <a.swf> <b.swf> [-v]
//! Symbols are matched by class name and fingerprinted deeply (shapes, bitmaps, and sprites with
//! their children's fingerprints instead of ids, since ids may shift between builds).
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use uki_swf::{Character, Movie};

fn fingerprint(m: &Movie, id: u16, memo: &mut HashMap<u16, u64>, names: bool) -> u64 {
    if let Some(&h) = memo.get(&id) {
        return h;
    }
    memo.insert(id, 0); // cycle guard
    let mut h = DefaultHasher::new();
    match m.characters.get(&id) {
        Some(Character::Shape(s)) => format!("{s:?}").hash(&mut h),
        Some(Character::Bitmap(b)) => (b.width, b.height, &b.rgba).hash(&mut h),
        Some(Character::Sprite(sp)) => {
            for f in &sp.frames {
                if names {
                    f.label.hash(&mut h);
                }
                f.removes.hash(&mut h);
                for p in &f.places {
                    let child = p.character.map(|c| fingerprint(m, c, memo, names));
                    let name = if names { p.name.clone() } else { None };
                    (p.depth, p.is_move, child, &name, p.clip_depth, p.has_filters, p.visible).hash(&mut h);
                    format!("{:?}{:?}{:?}", p.matrix, p.color, p.blend).hash(&mut h);
                }
            }
        }
        _ => 1u8.hash(&mut h),
    }
    let v = h.finish();
    memo.insert(id, v);
    v
}

fn symbols(m: &Movie, names: bool) -> HashMap<String, u64> {
    let mut memo = HashMap::new();
    m.classes.iter().map(|(n, &id)| (n.clone(), fingerprint(m, id, &mut memo, names))).collect()
}

/// fingerprints of all raw shapes and bitmaps (the drawn art itself, wherever it is used)
fn leaves(m: &Movie) -> std::collections::HashSet<u64> {
    let mut memo = HashMap::new();
    m.characters.iter().filter(|(_, c)| matches!(c, Character::Shape(_) | Character::Bitmap(_))).map(|(&id, _)| fingerprint(m, id, &mut memo, true)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.iter().any(|a| a == "-v");
    let (ma, mb) = (Movie::load_file(args[0].as_ref()).unwrap(), Movie::load_file(args[1].as_ref()).unwrap());
    let (la, lb) = (leaves(&ma), leaves(&mb));
    let (na, nb) = (symbols(&ma, false), symbols(&mb, false));
    let looks = na.keys().filter(|k| nb.get(*k).is_some_and(|v| *v != na[*k])).count();
    println!("shapes: {} in a, {} of them unchanged in b, {} new in b; symbols that look different (names ignored): {}", la.len(), la.intersection(&lb).count(), lb.difference(&la).count(), looks);
    let (a, b) = (symbols(&ma, true), symbols(&mb, true));
    let mut only_a: Vec<&String> = a.keys().filter(|k| !b.contains_key(*k)).collect();
    let mut only_b: Vec<&String> = b.keys().filter(|k| !a.contains_key(*k)).collect();
    let mut changed: Vec<&String> = a.keys().filter(|k| b.get(*k).is_some_and(|v| *v != a[*k])).collect();
    only_a.sort();
    only_b.sort();
    changed.sort();
    println!("{} symbols in a, {} in b: {} same, {} changed, {} only in a, {} only in b", a.len(), b.len(), a.len() - only_a.len() - changed.len(), changed.len(), only_a.len(), only_b.len());
    if verbose {
        for n in &changed {
            println!("  changed {n}");
        }
        for n in &only_a {
            println!("  only a  {n}");
        }
        for n in &only_b {
            println!("  only b  {n}");
        }
    }
}
