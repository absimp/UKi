//! piecesdbg <pack> <tab> <option> <slot>: the shown frame's exported pieces (name, tint) and the built node's children
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let ti = p.tabs.iter().position(|t| t.name == a[2] || p.names.tabs.get(&t.name) == Some(&a[2])).unwrap();
    let o: u32 = a[3].parse().unwrap();
    let e = uki_engine::Engine::new(p.clone());
    let mut ch = e.default_character();
    ch.options.insert(p.tabs[ti].name.clone(), o);
    ch.worn.insert(p.tabs[ti].name.clone(), true);
    let t = e.build(&ch);
    let n = t.find(&a[4]).unwrap();
    println!("built frame {} children {:?}", n.props.frame, n.children.iter().map(|c| (&c.id, c.props.tint.map(|t| t.add), c.sprite)).collect::<Vec<_>>());
    let f = n.props.frame.max(1);
    let d = &p.sprites[n.sprite.unwrap() as usize];
    println!("frame slots {:?}", d.frames[f as usize - 1].iter().map(|x| (&x.id, x.depth, x.clip_depth, format!("{:?}", x.art), x.tint)).collect::<Vec<_>>());
    for (nm, s, _, tt) in uki_items::frame_pieces_shown(&p, ti, o, &a[4], f, Some(n)).unwrap() { println!("piece {nm} shape {s} tint {:?}", tt.map(|t| t.add)); }

    // write the frame back through SVG and show the rebuilt node
    let pieces = uki_items::frame_pieces_shown(&p, ti, o, &a[4], f, Some(n)).unwrap();
    let svg = e.pieces_svg(&pieces);
    let mut w = p.clone();
    let back = uki_items::import_slot_art(&mut w, "x.svg", svg.as_bytes()).unwrap();
    println!("imported {:?}", back.iter().map(|x| (&x.0, x.1)).collect::<Vec<_>>());
    let mut art = uki_items::SlotArtMap::new();
    art.entry(a[4].clone()).or_default().insert(f, back);
    uki_items::put_slots_item(&mut w, ti, o, &art, false, Some(o)).unwrap();
    println!("parts before {:?}
after {:?}", uki_items::item_slots(&p, ti, o).iter().map(|s| &s.path).collect::<Vec<_>>(), uki_items::item_slots(&w, ti, o).iter().map(|s| (&s.path, s.frames)).collect::<Vec<_>>());
    let e2 = uki_engine::Engine::new(w.clone());
    let t2 = e2.build(&ch);
    let n2 = t2.find(&a[4]).unwrap();
    println!("rebuilt frame {} sprite {:?} children {:?}", n2.props.frame, n2.sprite, n2.children.iter().map(|c| (&c.id, c.props.tint.map(|t| t.add), c.sprite, format!("{:?}", c.kind))).collect::<Vec<_>>());
    let d2 = &w.sprites[n2.sprite.unwrap() as usize];
    println!("rebuilt frame slots {:?}", d2.frames[f as usize - 1].iter().map(|x| (&x.id, x.depth, x.clip_depth, format!("{:?}", x.art), x.tint)).collect::<Vec<_>>());

    for (nm, sh) in [("color0_0", 0usize), ("color1_0", 1)] {
        let id = n2.children[sh].kind.clone();
        if let uki_format::NodeKind::Shape(i) = id { println!("{nm} art paints {:?}", format!("{:?}", w.shapes[i as usize].root).chars().take(300).collect::<String>()); }
    }
    let _ = svg.len();
    std::fs::write(std::env::var("OUT").unwrap_or("x.svg".into()), &svg).unwrap();

    fn dump(n: &uki_format::RigNode, path: &str, out: &mut Vec<String>) {
        out.push(format!("{path} {:?} tint {:?} vis {} frame {} mask {:?} ismask {} blend {:?}", n.kind, n.props.tint.map(|t| t.add), n.props.visible, n.props.frame, n.props.mask, n.props.is_mask, n.props.blend));
        for c in &n.children { dump(c, &format!("{path}/{}", c.id), out); }
    }
    let (mut x, mut y) = (Vec::new(), Vec::new());
    dump(n, "", &mut x); dump(n2, "", &mut y);
    println!("--- original"); for l in x.iter().filter(|l| l.contains("#") || l.contains("mask Some") || l.contains("color0_1")) { println!("{l}"); }
    println!("--- rebuilt"); for l in y.iter().filter(|l| l.contains("#") || l.contains("mask Some") || l.contains("color0_1")) { println!("{l}"); }

    let opt = uki_engine::RenderOptions { scale: 2.0, padding: 0, threads: 0, focus: Some(uki_engine::Focus { node: a[4].clone(), size: 120.0, dx: 0.0, dy: 0.0 }), canvas: None };
    let (ra, rb) = (e.render(&ch, &opt), e2.render(&ch, &opt));
    let off = ra.rgba.chunks_exact(4).zip(rb.rgba.chunks_exact(4)).filter(|(p, q)| (0..4).any(|k| (p[k] as i32 - q[k] as i32).abs() > 40)).count();
    println!("render off {off}");
    let d = std::env::var("SHOTS").unwrap();
    std::fs::write(format!("{d}/pd_a.png"), ra.to_png()).unwrap();
    std::fs::write(format!("{d}/pd_b.png"), rb.to_png()).unwrap();

    let mut c3 = ch.clone();
    c3.alphas.push((a[4].clone(), 0.0));
    let rc = e2.render(&c3, &opt);
    let other = a[4].replace("skirt1", "skirt0");
    let mut c4 = ch.clone();
    c4.alphas.push((other.clone(), 0.0));
    let rd = e2.render(&c4, &opt);
    std::fs::write(format!("{d}/pd_c.png"), rc.to_png()).unwrap();
    std::fs::write(format!("{d}/pd_d.png"), rd.to_png()).unwrap();
}
