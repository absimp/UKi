//! The art files of a Kisekae install, as the game itself loads them.
use std::collections::HashMap;
use std::path::Path;

/// Files KKL loads (its `Main.loadName` + `loadItemName`). KKL's folder also holds older copies it
/// never loads (mune28 next to mune31, hand1_45 next to hand1_45_1, ...); they share class names
/// with the loaded ones, so loading them would pick the wrong art.
const KKL_FILES: &[&str] = &[
    "tail2", "hane1", "bura21", "mune31", "dou63", "hand0_10_1", "hand1_45_1", "ashi31_1", "head63", "peni7", "mune_m32", "ysyatu30", "hairEx17_1", "belt15", "background13", "mob5",
    "character7", "mark13_1", "ribon22_1", "sideburn3", "hairBack3", "bangs2", "horn", "bodyDress11", "mouth4", "hair", "breastOption2", "hat3", "megane3", "eye", "hukidashi6", "flag0",
    "chair20", "charaSet11", "allCharaSet5", "allHukuSet6",
];

/// The art files `load` reads, as (file name, size, content hash), sorted: the identity of an install. A recipe is
/// only right for the install it was recorded on (`install.json` next to the recipe).
pub fn stamp(folder: &str) -> Result<Vec<(String, u64, String)>, String> {
    let dir = Path::new(folder).join("k_kisekae2_swf");
    let kkl = Path::new(folder).join("kkl.exe").exists();
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).map_err(|_| format!("{} is not a Kisekae folder: it has no k_kisekae2_swf folder", folder))?.flatten() {
        let p = e.path();
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if p.extension().is_none_or(|x| x != "swf") || (kkl && !KKL_FILES.contains(&stem)) {
            continue;
        }
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut h = 0xcbf29ce484222325u64;
        for b in &bytes {
            h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
        out.push((format!("{stem}.swf"), bytes.len() as u64, format!("{h:016x}")));
    }
    out.sort();
    Ok(out)
}

/// every art file of `folder/k_kisekae2_swf` by name; for KKL (kkl.exe next to it) only the files KKL loads
pub fn load(folder: &str) -> HashMap<String, uki_swf::Movie> {
    let kkl = Path::new(folder).join("kkl.exe").exists();
    let mut movies = HashMap::new();
    for e in std::fs::read_dir(Path::new(folder).join("k_kisekae2_swf")).expect("k_kisekae2_swf folder not found").flatten() {
        let p = e.path();
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if p.extension().is_none_or(|x| x != "swf") || (kkl && !KKL_FILES.contains(&stem)) {
            continue;
        }
        match uki_swf::Movie::load_file(&p) {
            Ok(m) => {
                movies.insert(m.name.clone(), m);
            }
            Err(e) => eprintln!("skipping {}: {e}", p.display()),
        }
    }
    movies
}
