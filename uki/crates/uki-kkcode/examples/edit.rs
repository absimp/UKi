//! Edit fields of a code: edit <code_tables.json> <code.txt> Tab._field=value ... (value: JSON; `_visible` sets slot 0)
//! Prints the new code (e.g. a reference with the clothes off).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = uki_kkcode::Tables::from_json(&serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap());
    let mut st = uki_kkcode::import(std::fs::read_to_string(&a[2]).unwrap().trim(), &t).unwrap();
    for kv in &a[3..] {
        let (k, v) = kv.split_once('=').unwrap();
        let (tab, field) = k.split_once('.').unwrap();
        let v: serde_json::Value = serde_json::from_str(v).unwrap();
        let e = st.entry(tab.to_string()).or_insert(serde_json::json!({}));
        if field == "_visible" {
            e["_visible"][0] = v;
        } else {
            e[field] = v;
        }
    }
    println!("{}", uki_kkcode::export(&st, &t));
}
