//! `seam_fix` of the SVG export: on when left out, off with `layers`. Needs the pack (skipped without it).
use uki_engine::Engine;

#[test]
fn seam_fix_defaults() {
    let pack = std::env::var("UKI_PACK").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/kkl.ukpack").into());
    let Ok(bytes) = std::fs::read(&pack) else {
        eprintln!("SKIPPED, no pack at {pack}");
        return;
    };
    let engine = Engine::from_bytes(&bytes).expect("pack");
    let svg = |o: &str| uki::render_svg(&engine, r#"{"worn": {"Jacket": true, "Shirt": true}}"#, o).expect("svg");
    let fixed = |t: &str| t.contains("<path display=\"none\"") || t.contains("clip-path=\"url(#v");
    assert!(fixed(&svg("{}")));
    assert!(!fixed(&svg(r#"{"seam_fix": false}"#)));
    assert!(!fixed(&svg(r#"{"layers": true}"#)));
    assert!(!fixed(&svg(r#"{"layers": ["Jacket"]}"#)));
    assert!(fixed(&svg(r#"{"layers": true, "seam_fix": true}"#)));
}
