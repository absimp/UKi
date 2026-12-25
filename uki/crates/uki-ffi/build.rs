//! Bakes the built-in add-on packs (`uki/addons/<pack>/`, loose form: pack.json, items.json, art) into the library,
//! so every wrapper stacks them on load without extra files (`builtin::ADDONS`).
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = String::from("/// Built-in add-ons: (pack folder, [(path inside the pack, bytes)]).\npub static ADDONS: &[(&str, &[(&str, &[u8])])] = &[\n");
    if let Ok(dirs) = std::fs::read_dir(&root) {
        let mut dirs: Vec<_> = dirs.flatten().map(|d| d.path()).filter(|p| p.join("pack.json").is_file()).collect();
        dirs.sort();
        for d in dirs {
            let mut files = Vec::new();
            walk(&d, &d, &mut files);
            files.sort();
            code += &format!("    ({:?}, &[\n", d.file_name().unwrap().to_string_lossy());
            for (rel, abs) in files {
                println!("cargo:rerun-if-changed={}", abs.display());
                code += &format!("        ({rel:?}, include_bytes!({:?})),\n", abs.display().to_string());
            }
            code += "    ]),\n";
        }
    }
    code += "];\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("builtin_addons.rs"), code).unwrap();
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, std::path::PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            println!("cargo:rerun-if-changed={}", p.display());
            walk(base, &p, out);
        } else {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace(char::from(92u8), "/");
            out.push((rel, p));
        }
    }
}
