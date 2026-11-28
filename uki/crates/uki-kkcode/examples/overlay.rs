//! Load a code over another one (KKL's "textIN" of a partial code, e.g. the menu's preset groups) and print the
//! full result: overlay <code_tables.json> <base code.txt> <partial code.txt>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = uki_kkcode::Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap());
    let old = uki_kkcode::import(std::fs::read_to_string(&a[2]).unwrap().trim(), &t).unwrap();
    let p = uki_kkcode::parse(std::fs::read_to_string(&a[3]).unwrap().trim()).unwrap();
    let mut st = old.clone();
    uki_kkcode::apply(&mut st, &p, &t);
    uki_kkcode::settle(&mut st, &old, &t);
    println!("{}", uki_kkcode::export(&st, &t));
}
