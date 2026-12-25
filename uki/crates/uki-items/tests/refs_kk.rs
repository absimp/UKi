//! The built-in add-on pack holds none of the base pack's outlines, only references to them (skipped without a pack).
//! When this fails after new items: `uki-pack refs <base.ukpack> uki/addons/UKiAddons`.
use std::path::{Path, PathBuf};

#[test]
fn built_in_pack_refers_to_the_base() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("UKI_PACK").map(PathBuf::from).unwrap_or_else(|| here.join("../../../data/kkl.ukpack"));
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("refs_kk: SKIPPED, no pack at {} (set UKI_PACK)", path.display());
        return;
    };
    let base = uki_format::Pack::from_bytes(&bytes).expect("pack");
    let stored = uki_items::AddOn::from_folder(&here.join("../../addons/UKiAddons")).unwrap();
    let mut full = stored.clone();
    assert_eq!(full.fill_refs(&base), Vec::<String>::new());
    assert!(full.files.iter().filter(|(k, _)| k.ends_with(".svg")).all(|(_, d)| !d.windows(4).any(|w| w == b"d=\"{")));
    let mut again = full.clone();
    let n = again.take_refs(&base, base.shapes.len());
    assert!(n.refs > 1000, "{n:?}");
    let copied: Vec<&String> = stored.files.iter().filter(|(k, d)| again.files[*k] != **d).map(|x| x.0).collect();
    assert!(copied.is_empty(), "outlines of the base pack are copied into {copied:?}");
    // and what is written goes back to the very same files
    again.fill_refs(&base);
    assert_eq!(again, full);
}
