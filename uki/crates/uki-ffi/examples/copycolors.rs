//! copycolors <pack>: each accessory family's default colours for its first options (what the editor's pickers show)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let info = uki::pack_info(&e);
    let (mut set, mut all) = (0, 0);
    for f in info["accessories"].as_array().unwrap() {
        let d = f["default_colors"].as_array().unwrap();
        for o in d { all += 1; if o.as_array().unwrap().iter().any(|c| !c.is_null()) { set += 1; } }
        println!("{} ({} items): {:?}", f["name"], d.len(), d.iter().take(3).collect::<Vec<_>>());
    }
    println!("{set} of {all} copy items have a default colour");
}
