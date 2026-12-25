//! Stacking again from a restore point (`Pristine`) gives the same pack as stacking onto a fresh copy: add-on A,
//! then B in its place, then none. B overrides the default hair (which writes into the base rig) and changes a
//! colour, so every part `restore` puts back is exercised. Skipped without the real pack.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uki_format::PackHeader;
use uki_items::{load_stack, template, AddOn, Pristine};

fn addon(id: &str, items: String, fix: &Path) -> AddOn {
    let mut files = BTreeMap::new();
    files.insert("items.json".to_string(), items.into_bytes());
    for f in ["cone.svg", "ball.svg"] {
        files.insert(f.to_string(), std::fs::read(fix.join(f)).unwrap());
    }
    AddOn { header: PackHeader { id: id.into(), version: "1".into(), needs: vec!["kk".into()], ..Default::default() }, files }
}

#[test]
fn restack_matches_fresh() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("restack: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let fix = here.join("tests/fixture");
    let skirt = base.tabs.iter().position(|t| t.name == "Skirt").unwrap();
    let hair = base.tabs.iter().position(|t| t.name == "Hair").unwrap();
    let s0 = template(&base, skirt).kinds[0].slots.iter().find(|s| s.path.ends_with("skirt0")).unwrap().path.clone();
    let h0 = template(&base, hair).kinds[0].slots[0].path.clone();
    let hd = base.tabs[hair].default;
    let a = || addon("t.a", format!(r#"{{ "add": [
        {{ "id": "five", "based_on": "kk:Skirt/5", "slots": {{ "{s0}": {{ "1": "cone.svg" }} }} }},
        {{ "id": "bob", "tab": "Hair", "slots": {{ "{h0}": {{ "1": "ball.svg" }} }} }}
    ] }}"#), &fix);
    let b = || addon("t.b", format!(r#"{{ "add": [
        {{ "id": "short", "based_on": "kk:Skirt/9", "scratch": true, "slots": {{ "{s0}": {{ "1": "ball.svg" }} }} }}
    ], "override": [
        {{ "item": "kk:Hair/{hd}", "based_on": "kk:Hair/{hd}", "slots": {{ "{h0}": {{ "1": "cone.svg" }} }} }}
    ], "change": [
        {{ "item": "kk:Hair/3", "colors": ["FF0000", "00FF00"], "label": "Red hair" }}
    ] }}"#), &fix);

    let pristine = Pristine::of(&base);
    let (fresh_b, rb) = load_stack(base.clone(), vec![b()], None);
    assert!(rb.errors.is_empty() && rb.loaded == ["t.b"], "{rb:?}");
    assert!(fresh_b.base != base.base, "the default hair's override writes into the base rig");

    let (p, ra) = load_stack(base.clone(), vec![a()], None);
    assert!(ra.errors.is_empty(), "{ra:?}");
    let mut p = p;
    pristine.restore(&mut p, &ra.tabs);
    assert!(p == base, "restore after A gives the base back");
    let (mut p, rb2) = load_stack(p, vec![b()], None);
    assert!(p == fresh_b, "A then B = B on a fresh copy");
    pristine.restore(&mut p, &rb2.tabs);
    assert!(p == base, "restore after B gives the base back");
}
