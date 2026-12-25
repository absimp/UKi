//! Converts a Kisekae install into UKi packs.

pub mod flatten;
pub mod idmap;
pub mod kkltree;
pub mod movies;
pub mod recipe;
pub mod snapdiff;
pub mod snapshot;

/// The setting edits of an item that is off in the base and drawn from its tab's `show`: they were recorded against the
/// base, where the item is hidden, so a value that hides one of its pieces counted as "not changed" there (headphones on the
/// neck stayed on the head too). What they leave alone is worked out against the worn item instead. Returns what changed.
pub fn settings_over_shown(pack: &mut uki_format::Pack) -> Vec<String> {
    use uki_format::{Keep, Op};
    let mut out = Vec::new();
    for ti in 0..pack.tabs.len() {
        let t = &pack.tabs[ti];
        if t.worn || t.show.is_empty() || t.settings.is_empty() {
            continue;
        }
        let d = t.default as usize;
        let mut worn = pack.base.clone();
        for op in &t.show {
            uki_format::apply_op_in(&mut worn, op, &pack.sprites);
        }
        let name = t.name.clone();
        for s in &mut pack.tabs[ti].settings {
            for v in &mut s.values {
                for op in v.options.get_mut(d).into_iter().flatten() {
                    let Op::Set { path, props, keep } = op else { continue };
                    let Some(n) = worn.find(path) else { continue };
                    // (only its being shown: the other values are the item's own and were recorded as such)
                    if *keep & Keep::VISIBLE != 0 && !props.visible && n.props.visible {
                        *keep &= !Keep::VISIBLE;
                        out.push(format!("{name} {}={}: hides {path}", s.field, v.value));
                    }
                }
            }
        }
    }
    out
}
