//! effectcheck <pack> [out dir]: the effect list draws what the game's switches draw: each effect alone at several frames,
//! mirrored, and all together, as pictures (0 pixels off); then every effect at every place (something is drawn there, its
//! middle close to the place's). With an out dir: a sheet per place.
use uki_engine::{CanvasSpec, Character, EffectUse, Engine, RenderOptions};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let opt = RenderOptions { scale: 1.0, padding: 0, threads: 0, focus: None, canvas: Some(CanvasSpec { width: 400, height: 800, x: 200.0, y: 770.0 }) };
    let pic = |c: &Character| e.render(c, &opt).rgba;
    let base = e.default_character();
    let off = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
    let mut bad = 0;
    let plain = pic(&base);
    let mut check = |name: String, old: Character| {
        let mut new = old.clone();
        e.effects_from_switches(&mut new);
        let (p, q) = (pic(&old), pic(&new));
        let (d, shown) = (off(&p, &q), off(&p, &plain));
        // and back: the same switches
        let mut back = new.clone();
        e.effects_to_switches(&mut back);
        let same = e.switch_tabs().iter().all(|t| back.options.get(t).copied().unwrap_or(0) == old.options.get(t).copied().unwrap_or(0));
        if d > 0 || shown == 0 || !same { bad += 1; println!("FAIL {name}: {d} pixels off, {shown} drawn, switches back {same}"); }
    };
    let defs = &e.pack().stack.effects;
    let (mut all, mut n) = (base.clone(), 0);
    for d in defs {
        *all.options.entry(d.option.clone()).or_insert(0) |= 1 << d.bit;
        for f in [None, Some(0), Some(1), Some(d.frames as i32 / 2), Some(d.frames as i32 - 1)] {
            let mut c = base.clone();
            c.options.insert(d.option.clone(), 1 << d.bit);
            if let Some(f) = f { if d.input.is_empty() { continue; } c.sliders.insert(d.input.clone(), f); }
            // (a clip may have empty frames)
            if off(&pic(&c), &plain) == 0 && f.is_some() { continue; }
            n += 1;
            check(format!("{} frame {f:?}", d.id), c);
        }
    }
    check("all together".into(), all.clone());
    for (t, f) in defs.iter().filter_map(|d| d.flip.clone()) { all.settings.entry(t).or_default().insert(f, 1); }
    check("all mirrored".into(), all.clone());
    println!("{n} effects and frames against the switches");
    // every effect at every place, both sides
    let mut m = 0;
    for p in &e.pack().stack.effect_places {
        for (i, d) in defs.iter().enumerate() {
            for sides in [1, 2, 0] {
                let mut c = base.clone();
                c.effects = vec![EffectUse { effect: d.id.clone(), place: Some(p.name.clone()), sides: Some(sides), ..Default::default() }];
                m += 1;
                let tree = e.build(&c);
                let want = if sides == 0 { 2 } else { 1 };
                let mut found = 0;
                for s in 0..2 {
                    let path = format!("{}/effect0_{s}", if s == 1 { p.other.as_ref().unwrap_or(&p.parent) } else { &p.parent });
                    let (b, _) = e.node_bounds_debug(&tree, &path);
                    if b[0] >= b[2] { continue; }
                    let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                    // (the box counts pieces the frame hides, so the middle can be a little off)
                    if (x - p.x * if s == 1 { -1.0 } else { 1.0 }).abs() < 3.0 && (y - p.y).abs() < 3.0 { found += 1; } else { println!("  {} at {} side {s}: middle {x:.1},{y:.1} for {},{}", d.id, p.name, p.x, p.y); }
                }
                if found != want { bad += 1; println!("FAIL {} at {} sides {sides}: {found} of {want}", d.id, p.name); }
                if let (Some(dir), true, 0) = (a.get(2), d.id.contains("anger"), sides) { std::fs::write(format!("{dir}/place_{}.png", p.name), e.render(&c, &opt).to_png()).unwrap(); }
            }
            let _ = i;
        }
    }
    println!("{m} effects at places");
    println!("{}", if bad > 0 { "FAILED" } else { "all ok" });
    std::process::exit((bad > 0) as i32);
}
