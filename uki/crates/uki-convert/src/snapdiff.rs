//! Snapshot diff -> recipe ops (same format as the C# recorder's Diff in tools/UKi.RecipeGen/Tree.cs):
//!  set      - change a node's properties
//!  replace  - the node now shows something else (whole new subtree)
//!  children - new child list for a clip: kept children by id, new ones inline
//! Parts hidden in both snapshots are not compared.
use serde_json::{json, Map, Value};

const PROPS: [&str; 7] = ["f", "v", "bl", "cd", "mask", "t", "cx"];

fn same_identity(a: &Value, b: &Value) -> bool {
    a["k"] == b["k"] && a.get("m") == b.get("m") && a.get("c") == b.get("c")
}

fn near(a: &Value, b: &Value) -> bool {
    match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p.as_f64().unwrap_or(0.0) - q.as_f64().unwrap_or(0.0)).abs() <= 1e-3),
        _ => a == b,
    }
}

fn same_props(a: &Value, b: &Value) -> bool {
    PROPS.iter().all(|p| near(a.get(*p).unwrap_or(&Value::Null), b.get(*p).unwrap_or(&Value::Null)))
        && a.get("isMask").and_then(|v| v.as_bool()).unwrap_or(false) == b.get("isMask").and_then(|v| v.as_bool()).unwrap_or(false)
}

fn kids(n: &Value) -> &[Value] {
    n.get("ch").and_then(|c| c.as_array()).map(|v| v.as_slice()).unwrap_or(&[])
}

/// ops that turn snapshot `a` into `b`
pub fn diff(a: &Value, b: &Value) -> Vec<Value> {
    let mut ops = Vec::new();
    compare(a, b, "", &mut ops);
    ops
}

fn hidden(n: &Value) -> bool {
    n.get("v") == Some(&Value::Bool(false))
}

fn compare(a: &Value, b: &Value, path: &str, ops: &mut Vec<Value>) {
    // hidden before and after: nothing inside is drawn (KKL leaves stale frames in hidden parts that
    // even reloading the code does not reset)
    if hidden(a) && hidden(b) {
        return;
    }
    // shown now, hidden before: what was inside was never recorded (the skip above), so take all of
    // it (a side-burn's spare copy in front of the shoulder holds the option's art, ours the base's)
    if !same_identity(a, b) || (hidden(a) && !kids(b).is_empty()) {
        ops.push(json!({"op": "replace", "path": path, "node": b}));
        return;
    }
    if !same_props(a, b) {
        let mut op = Map::new();
        op.insert("op".into(), json!("set"));
        op.insert("path".into(), json!(path));
        for p in PROPS {
            op.insert(p.into(), b.get(p).cloned().unwrap_or(Value::Null));
        }
        if b.get("isMask").and_then(|v| v.as_bool()).unwrap_or(false) {
            op.insert("isMask".into(), json!(true));
        }
        ops.push(Value::Object(op));
    }
    let (ak, bk) = (kids(a), kids(b));
    let by_id = |id: &Value| ak.iter().find(|c| c["id"] == *id);
    let changed = ak.len() != bk.len() || ak.iter().zip(bk).any(|(x, y)| x["id"] != y["id"]) || bk.iter().any(|c| by_id(&c["id"]).is_some_and(|ac| !same_identity(ac, c)));
    if changed {
        let list: Vec<Value> = bk
            .iter()
            .map(|c| match by_id(&c["id"]) {
                Some(ac) if same_identity(ac, c) => json!({"keep": c["id"]}),
                _ => json!({"new": c}),
            })
            .collect();
        ops.push(json!({"op": "children", "path": path, "list": list}));
    }
    for c in bk {
        if let Some(ac) = by_id(&c["id"]).filter(|ac| same_identity(ac, c)) {
            let id = c["id"].as_str().unwrap_or("");
            let p = if path.is_empty() { id.to_string() } else { format!("{path}/{id}") };
            compare(ac, c, &p, ops);
        }
    }
}

fn find_mut<'a>(tree: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    let mut n = tree;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        n = n.get_mut("ch")?.as_array_mut()?.iter_mut().find(|c| c["id"] == seg)?;
    }
    Some(n)
}

/// Apply recorded ops to a snapshot the way the engine does with an option's edits: a `set` leaves
/// alone the properties it did not change against `base` (the frame is always set).
pub fn apply_kept(tree: &mut Value, base: &Value, ops: &[Value]) {
    let mut base = base.clone();
    for op in ops {
        let path = op["path"].as_str().unwrap_or("");
        match op["op"].as_str() {
            Some("set") => {
                let old = find_mut(&mut base, path).map(|n| n.clone());
                let Some(n) = find_mut(tree, path) else { continue };
                for p in PROPS.iter().chain(["isMask"].iter()) {
                    let new = op.get(*p).cloned().unwrap_or(Value::Null);
                    let unchanged = *p != "f" && old.as_ref().is_some_and(|o| near(o.get(*p).unwrap_or(&Value::Null), &new));
                    if !unchanged {
                        n[*p] = new;
                    }
                }
            }
            Some("replace") => {
                if let Some(n) = find_mut(tree, path) {
                    let id = n["id"].clone();
                    *n = op["node"].clone();
                    n["id"] = id;
                }
            }
            Some("children") => {
                let Some(n) = find_mut(tree, path) else { continue };
                let old: Vec<Value> = kids(n).to_vec();
                let list: Vec<Value> = op["list"].as_array().into_iter().flatten().filter_map(|c| match c.get("keep") {
                    Some(id) => old.iter().find(|o| o["id"] == *id).cloned(),
                    None => c.get("new").cloned(),
                }).collect();
                n["ch"] = Value::Array(list);
            }
            _ => {}
        }
    }
}

/// paths of nodes whose own properties or child list differ between `a` and `b`
pub fn changed_paths(a: &Value, b: &Value) -> Vec<String> {
    diff(a, b).iter().filter_map(|op| op["path"].as_str().map(String::from)).collect()
}
