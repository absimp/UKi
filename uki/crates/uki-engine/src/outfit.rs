//! Outfit cache: what depends only on the outfit (options, worn switches, settings) is worked out once per outfit and
//! kept, so frames that change only sliders, frames or colours (a pose) skip it: the tree with the tabs' and settings'
//! edits, and the rule conditions that read only the outfit. Conditions on the tree or on sliders are still checked
//! every build. The tree is kept only when the pack's "inputs" rules (run before those edits) neither read nor write
//! the tree, so running them after the edits changes nothing; otherwise every build starts from the base.
//! `UKI_NO_OUTFIT_CACHE=1` switches the cache off; `UKI_OUTFIT_CHECK=1` builds every character both ways and panics
//! where they differ (development check).
use super::*;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Per rule: which of its `when` conditions read only the outfit.
pub(crate) struct RuleSplit {
    pub(crate) outfit: Vec<Vec<usize>>,
    pub(crate) live: Vec<Vec<usize>>,
}

/// Whether a condition reads only options, worn switches and settings.
fn outfit_only(c: &uki_format::OrderCond) -> bool {
    if !c.all.is_empty() {
        return c.all.iter().all(outfit_only);
    }
    if !c.any.is_empty() {
        return c.any.iter().all(outfit_only);
    }
    c.exists.is_none() && c.label_of.is_none() && c.frame_of.is_none() && c.slider.is_none()
}

impl RuleSplit {
    pub(crate) fn new(pack: &Pack) -> RuleSplit {
        let (mut outfit, mut live) = (Vec::new(), Vec::new());
        for r in &pack.option_sets {
            let (o, l): (Vec<usize>, Vec<usize>) = (0..r.when.len()).partition(|&i| outfit_only(&r.when[i]));
            outfit.push(o);
            live.push(l);
        }
        RuleSplit { outfit, live }
    }
}

/// The last few outfits (newest first, several characters on screen): per rule, whether its outfit conditions hold;
/// the dressed tree.
#[derive(Default)]
pub(crate) struct OutfitCache(Mutex<Vec<(u64, Arc<Vec<bool>>)>>, Mutex<Vec<(u64, Arc<RigNode>)>>);

const KEEP: usize = 4;

/// The entry for `k`, moved to the front; else `make`'s, added in front (the oldest past `KEEP` dropped).
fn lookup<T>(list: &Mutex<Vec<(u64, Arc<T>)>>, k: u64, make: impl FnOnce() -> T) -> Arc<T> {
    {
        let mut l = list.lock().unwrap();
        if let Some(i) = l.iter().position(|(ck, _)| *ck == k) {
            let e = l.remove(i);
            let v = e.1.clone();
            l.insert(0, e);
            return v;
        }
    }
    let v = Arc::new(make());
    let mut l = list.lock().unwrap();
    l.insert(0, (k, v.clone()));
    l.truncate(KEEP);
    v
}

/// Formula calls that read only the character (no tree), and the expression's own maths.
const TREE_FREE_CALLS: &[&str] = &["var", "opt", "worn", "set", "slider", "meter", "meter0", "opt0", "base", "has", "tag", "int", "floor", "ceil", "round", "abs", "min", "max", "sign"];

fn tree_free_expr(e: &uki_format::expr::Expr) -> bool {
    use uki_format::expr::Expr::*;
    match e {
        Num(_) | Name(_) => true,
        Call(n, a) => TREE_FREE_CALLS.contains(&n.as_str()) && a.iter().all(tree_free_expr),
        Index(_, a) => a.iter().all(tree_free_expr),
        Neg(x) | Not(x) => tree_free_expr(x),
        Bin(_, a, b) => tree_free_expr(a) && tree_free_expr(b),
        Cond(a, b, c) => tree_free_expr(a) && tree_free_expr(b) && tree_free_expr(c),
    }
}

fn tree_free_cond(c: &uki_format::OrderCond) -> bool {
    c.all.iter().all(tree_free_cond) && c.any.iter().all(tree_free_cond) && c.exists.is_none() && c.label_of.is_none() && c.frame_of.is_none()
}

/// Whether every rule run at `point` only sets numbers and sliders and reads nothing of the tree.
pub(crate) fn point_tree_free(pack: &Pack, formulas: &[(Option<uki_format::expr::Expr>, Option<uki_format::expr::Expr>)], point: &str) -> bool {
    let stages = pack.stages.get(point).cloned().unwrap_or_default();
    pack.option_sets.iter().zip(formulas).filter(|(r, _)| stages.contains(&r.stage)).all(|(r, (v, w))| {
        ["var:", "num:", "var+:", "slider:"].iter().any(|p| r.field.starts_with(p))
            && r.when.iter().all(tree_free_cond)
            && v.iter().chain(w).all(tree_free_expr)
    })
}

fn key(ch: &Character) -> u64 {
    // order-free: the maps' own order changes between equal characters
    fn h(x: impl Hash) -> u64 {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        x.hash(&mut s);
        s.finish()
    }
    let mut k = 0u64;
    for (t, o) in &ch.options {
        k = k.wrapping_add(h((0u8, t, o)));
    }
    for (t, w) in &ch.worn {
        k = k.wrapping_add(h((1u8, t, w)));
    }
    for (t, m) in &ch.settings {
        for (f, v) in m {
            k = k.wrapping_add(h((2u8, t, f, v)));
        }
    }
    k
}

impl Engine {
    /// The base with this outfit's tab and setting edits (`dress`), when the pack allows keeping it.
    pub(crate) fn dressed_tree(&self, ch: &Character) -> Option<Arc<RigNode>> {
        if !self.inputs_tree_free || crate::env("UKI_NO_OUTFIT_CACHE").is_some() || BYPASS.with(|b| b.get()) {
            return None;
        }
        Some(lookup(&self.outfit_cache.1, key(ch), || {
            let mut t = self.pack.base.clone();
            self.dress(&mut t, ch);
            t
        }))
    }

    /// Per rule: its outfit conditions hold for this character. None when the cache is off.
    pub(crate) fn outfit_rules(&self, ch: &Character) -> Option<Arc<Vec<bool>>> {
        if crate::env("UKI_NO_OUTFIT_CACHE").is_some() || BYPASS.with(|b| b.get()) {
            return None;
        }
        Some(lookup(&self.outfit_cache.0, key(ch), || {
            self.pack.option_sets.iter().zip(&self.rule_split.outfit).map(|(r, idx)| idx.iter().all(|&i| self.cond_in(&r.when[i], ch, None))).collect()
        }))
    }
}

thread_local! { static BYPASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Runs `f` with the cache off on this thread (the check's full build).
pub(crate) fn without_cache<T>(f: impl FnOnce() -> T) -> T {
    BYPASS.with(|b| b.set(true));
    let v = f();
    BYPASS.with(|b| b.set(false));
    v
}
