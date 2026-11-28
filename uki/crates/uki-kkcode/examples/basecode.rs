//! The fresh reset character (tables' base state) as a full code: pasting it resets every code field.
//! Usage: basecode <code_tables.json> > base.txt
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = uki_kkcode::Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap());
    println!("{}", uki_kkcode::export(&t.base, &t));
}
