//! clipcheck <pack> <tab> <option> @<args file>|<Tab=option ...>: the editor's whole-part round trip for the tab's
//! item clips (`Stack::item_clips`). Every frame is exported through SVG and written back at once; the character's
//! picture must not change, and each frame must come out with its own drawing.
use uki_engine::{Engine, RenderOptions};

#[allow(dead_code)]
#[path = "../../uki-engine/examples/render.rs"]
mod render;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = pack.tabs.iter().position(|t| t.name == a[2] || pack.names.tabs.get(&t.name) == Some(&a[2])).expect("tab");
    let o: u32 = a[3].parse().unwrap();
    let e = Engine::new(pack.clone());
    let args: Vec<String> = match a.get(4).and_then(|x| x.strip_prefix('@')) {
        Some(f) => std::fs::read_to_string(f).unwrap().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        None => a[4..].to_vec(),
    };
    let (ch, _, _) = render::character(&e, &args);
    let tree = e.build(&ch);
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 2, focus: None, canvas: Some(uki_engine::CanvasSpec { width: 600, height: 480, x: 300.0, y: 440.0 }) };
    let before = e.render(&ch, &opt);
    for s in uki_items::item_slots(&pack, ti, o) {
        let shown = uki_engine::shown_frame(&tree, &s.path);
        let node = tree.find(&s.path);
        println!("{} ({} frames) shown frame {:?} node sprite {:?}", s.path, s.frames, shown, node.and_then(|n| n.sprite));
        let mut work = pack.clone();
        let mut frames: std::collections::BTreeMap<u16, Vec<(String, u32, uki_format::Affine)>> = Default::default();
        let mut hashes: Vec<(u16, usize)> = Vec::new();
        let mut errs = 0;
        for f in 1..=s.frames as u16 {
            let pieces = match uki_items::frame_pieces_shown(&pack, ti, o, &s.path, f, node) {
                Ok(p) => p,
                Err(x) => { if errs < 3 { println!("   frame {f}: export {x}"); } errs += 1; continue; }
            };
            let svg = e.pieces_svg(&pieces);
            hashes.push((f, svg.len()));
            match uki_items::import_slot_art(&mut work, "check.svg", svg.as_bytes()) {
                Ok(back) => { frames.insert(f, back); }
                Err(x) => { if errs < 3 { println!("   frame {f}: import {x}"); } errs += 1; }
            }
        }
        let sizes: std::collections::BTreeSet<usize> = hashes.iter().map(|x| x.1).collect();
        println!("   {} frames exported, {} different SVG sizes, {errs} errors", frames.len(), sizes.len());
        let mut art = uki_items::SlotArtMap::new();
        art.insert(s.path.clone(), frames);
        match uki_items::put_slots_item(&mut work, ti, o, &art, false, Some(o)) {
            Err(x) => println!("   write back: {x}"),
            Ok(_) => {
                let e2 = Engine::new(work);
                let after = e2.render(&ch, &opt);
                let off = before.rgba.chunks_exact(4).zip(after.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
                let t2 = e2.build(&ch);
                println!("   written back: {off} px off, node sprite now {:?} (was {:?})", t2.find(&s.path).and_then(|n| n.sprite), node.and_then(|n| n.sprite));
            }
        }
    }
}
