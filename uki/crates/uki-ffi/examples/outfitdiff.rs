//! outfitdiff <pack> <character.json> <other.json>: which part of a character the outfit left behind changes the picture:
//! the character against the other one in its outfit, then again with each left-out entry put back.
use serde_json::{json, Value};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = uki::builtin::engine_with_builtins(&std::fs::read(&a[1]).unwrap()).unwrap();
    let read = |p: &str| -> Value { uki::saves::open(&e, &std::fs::read(p).unwrap()).unwrap()["data"].take() };
    let (x, y) = (read(&a[2]), read(&a[3]));
    let pic = |v: &Value| uki::render_rgba(&e, &v.to_string(), &json!({ "scale": 0.5, "padding": 0, "canvas": { "width": 300, "height": 260, "x": 150, "y": 240 } }).to_string()).unwrap();
    let want = pic(&x);
    let off = |v: &Value| pic(v).iter().zip(&want).filter(|(p, q)| p != q).count();
    let got = uki::saves::wear(&e, &y, &uki::saves::outfit(&e, &x).unwrap(), false).unwrap();
    let n = off(&got);
    println!("{n} bytes differ");
    for m in ["options", "worn", "settings", "colors", "sliders"] {
        for (k, val) in x[m].as_object().into_iter().flatten().filter(|(k, val)| got[m].get(*k) != Some(val)) {
            let mut g = got.clone();
            g[m][k] = val.clone();
            let o = off(&g);
            if o != n { println!("{m}.{k} = {val}: {o}"); }
        }
    }
}
