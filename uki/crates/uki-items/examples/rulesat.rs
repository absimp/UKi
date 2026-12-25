//! rulesat <pack> <text>: option-set rules whose path holds the text (stage, path, field, tab, expr)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    for r in p.option_sets.iter().filter(|r| r.path.contains(&a[2])) {
        println!("stage {} path {} field {} tab {} expr {:?}", r.stage, r.path, r.field, r.tab, r.expr.as_deref().map(|x| &x[..x.len().min(100)]));
    }
}
