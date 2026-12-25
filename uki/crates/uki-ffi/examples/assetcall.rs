//! assetcall <pack> <addon folder|-> <request.json|-> : one asset request (`uki::asset`), answer on stdout.
//! For scripts that need frame_svg / item_slots / place / pose_symbols without the editor.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut pack = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    if a[2] != "-" {
        let add = uki_items::AddOn::from_folder(std::path::Path::new(&a[2])).unwrap();
        pack = uki_items::load_stack(pack, vec![add], None).0;
    }
    let req = if a[3] == "-" { let mut s = String::new(); std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).unwrap(); s } else { std::fs::read_to_string(&a[3]).unwrap() };
    let mut h = uki::Handle::new(uki_engine::Engine::new(pack));
    for line in req.lines().filter(|l| !l.trim().is_empty()) {
        match uki::asset(&mut h, line) { Ok(r) => println!("{r}"), Err(e) => println!("{{\"error\":{:?}}}", e) }
    }
}
