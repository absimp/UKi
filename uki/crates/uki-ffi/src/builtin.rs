//! Built-in add-on packs (UKiAddons: preset patterns), baked in at build time from `uki/addons/` and stacked onto
//! every pack `uki_load` opens (`uki_load_bare` skips them). Add art by dropping files into that folder and
//! rebuilding.
use uki_engine::Engine;
use uki_format::Pack;

include!(concat!(env!("OUT_DIR"), "/builtin_addons.rs"));

/// The built-in add-ons, read from the baked files (a broken one is left out).
pub fn addons() -> Vec<uki_items::AddOn> {
    let mut out = Vec::new();
    for (_, files) in ADDONS {
        let Some((_, head)) = files.iter().find(|(n, _)| *n == "pack.json") else { continue };
        let Ok(header) = serde_json::from_slice(head) else { continue };
        let files = files.iter().filter(|(n, _)| *n != "pack.json").map(|(n, b)| (n.to_string(), b.to_vec())).collect();
        out.push(uki_items::AddOn { header, files });
    }
    out
}

/// A pack with the built-in add-ons stacked on (those it already holds are skipped).
pub fn engine_with_builtins(bytes: &[u8]) -> Result<Engine, String> {
    let pack = Pack::from_bytes(bytes)?;
    let have: Vec<String> = pack.stack.loaded.iter().map(|h| h.id.clone()).collect();
    let add: Vec<_> = addons().into_iter().filter(|a| !have.contains(&a.header.id)).collect();
    if add.is_empty() {
        return Ok(Engine::new(pack));
    }
    let (pack, _) = uki_items::load_stack(pack, add, None);
    Ok(Engine::new(pack))
}
