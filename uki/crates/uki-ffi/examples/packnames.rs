//! Dev: dump the pack's info and its Kisekae code table: `packnames <pack> <out dir>` -> info.json, code_tables.json
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki_engine::Engine::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    std::fs::write(format!("{}/info.json", a[2]), serde_json::to_string_pretty(&uki::pack_info(&e)).unwrap()).unwrap();
    std::fs::write(format!("{}/code_tables.json", a[2]), &e.pack().code_tables).unwrap();
}
