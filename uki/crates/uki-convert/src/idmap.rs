//! Translates character ids between two builds of the same SWF (e.g. Kisekae 174 -> KKL), so a recipe
//! recorded on one build can take its art from the other. Ids shift between builds, so a shape is found
//! by where it sits (class name -> frame -> depth -> ...); if that place is gone, by identical artwork.
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use uki_swf::{Character, Movie, Sprite};

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    /// found at the same place, same artwork
    pub same: usize,
    /// found at the same place, artwork redrawn (the new build's art is used)
    pub redrawn: usize,
    /// place gone, found by identical artwork elsewhere
    pub by_art: usize,
    pub lost: usize,
}

/// first (shortest) place of every character: class name, then (frame, depth) steps
pub fn places(m: &Movie) -> HashMap<u16, Vec<(String, u32, u16)>> {
    let mut first: HashMap<u16, Vec<(String, u32, u16)>> = HashMap::new();
    let mut queue: VecDeque<(u16, Vec<(String, u32, u16)>)> = VecDeque::new();
    let mut classes: Vec<(&String, &u16)> = m.classes.iter().collect();
    classes.sort();
    let walk = |sp: &Sprite, path: Vec<(String, u32, u16)>, queue: &mut VecDeque<_>, first: &mut HashMap<u16, _>| {
        for (fi, f) in sp.frames.iter().enumerate() {
            for p in &f.places {
                if let Some(c) = p.character {
                    let mut q = path.clone();
                    q.push((String::new(), fi as u32, p.depth));
                    if !first.contains_key(&c) {
                        first.insert(c, q.clone());
                        queue.push_back((c, q));
                    }
                }
            }
        }
    };
    let run = |queue: &mut VecDeque<(u16, Vec<(String, u32, u16)>)>, first: &mut HashMap<u16, _>| {
        while let Some((id, path)) = queue.pop_front() {
            if let Some(Character::Sprite(sp)) = m.characters.get(&id) {
                walk(sp, path, queue, first);
            }
        }
    };
    // stable names first; timeline symbols ("x_fla.name_123") get renumbered between builds, so they
    // only start a walk for what the stable ones don't reach, under their name without the number
    for pass in [false, true] {
        for (name, &id) in &classes {
            if name.contains("_fla.") == pass && !first.contains_key(&id) {
                let path = vec![(if pass { fla_name(name).to_string() } else { (*name).clone() }, 0, 0)];
                first.insert(id, path.clone());
                queue.push_back((id, path));
            }
        }
        if !pass {
            walk(&m.root, vec![("<root>".into(), 0, 0)], &mut queue, &mut first);
        }
        run(&mut queue, &mut first);
    }
    first
}

/// "dou63_fla.ueSen_669" -> "dou63_fla.ueSen"
fn fla_name(n: &str) -> &str {
    match n.rsplit_once('_') {
        Some((a, b)) if !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) => a,
        _ => n,
    }
}

/// the character at a place (following the same steps in this build)
pub fn at(m: &Movie, path: &[(String, u32, u16)]) -> Option<u16> {
    let (head, rest) = path.split_first()?;
    let mut id = if head.0 == "<root>" {
        None
    } else if let Some(&i) = m.classes.get(&head.0) {
        Some(i)
    } else {
        // a timeline symbol: same name without its number, if that is unique
        let mut found = m.classes.iter().filter(|(n, _)| n.contains("_fla.") && fla_name(n) == head.0);
        let (_, &i) = found.next()?;
        if found.next().is_some() {
            return None;
        }
        Some(i)
    };
    for &(_, fi, depth) in rest {
        let sp = match id {
            None => &m.root,
            Some(i) => match m.characters.get(&i)? {
                Character::Sprite(sp) => sp,
                _ => return None,
            },
        };
        id = Some(sp.frames.get(fi as usize)?.places.iter().find(|p| p.depth == depth && p.character.is_some())?.character?);
    }
    id
}

fn art_hash(c: &Character) -> Option<u64> {
    let mut h = DefaultHasher::new();
    match c {
        Character::Shape(s) => format!("{s:?}").hash(&mut h),
        Character::Bitmap(b) => (b.width, b.height, &b.rgba).hash(&mut h),
        _ => return None,
    }
    Some(h.finish())
}

/// old shape/bitmap id -> new id
pub fn build(old: &Movie, new: &Movie, stats: &mut Stats) -> HashMap<u16, u16> {
    let old_places = places(old);
    let mut by_art: HashMap<u64, Vec<u16>> = HashMap::new();
    for (&id, c) in &new.characters {
        if let Some(h) = art_hash(c) {
            by_art.entry(h).or_default().push(id);
        }
    }
    let mut map = HashMap::new();
    for (&id, c) in &old.characters {
        let Some(h) = art_hash(c) else { continue };
        let placed = old_places.get(&id).and_then(|p| at(new, p)).filter(|n| new.characters.get(n).and_then(art_hash).is_some());
        if let Some(ids) = by_art.get(&h) {
            // identical art exists: prefer the one at the same place, then the same id
            let n = placed.filter(|n| ids.contains(n)).or(ids.contains(&id).then_some(id)).unwrap_or(*ids.iter().min().unwrap());
            if Some(n) == placed {
                stats.same += 1;
            } else {
                stats.by_art += 1;
            }
            map.insert(id, n);
        } else if let Some(n) = placed {
            stats.redrawn += 1;
            map.insert(id, n);
        } else {
            stats.lost += 1;
        }
    }
    map
}
