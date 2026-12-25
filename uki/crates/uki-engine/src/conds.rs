//! Rule conditions: does a condition on tabs, settings, sliders or the tree hold for this character.
use super::*;

impl Engine {
    pub(crate) fn cond_holds(&self, c: &uki_format::OrderCond, ch: &Character) -> bool {
        self.cond_in(c, ch, None)
    }

    /// A condition, with the rig at hand (`exists`, `frame_of` read it; without it they never hold).
    pub(crate) fn cond_in(&self, c: &uki_format::OrderCond, ch: &Character, tree: Option<&RigNode>) -> bool {
        let v = if !c.all.is_empty() {
            c.all.iter().all(|x| self.cond_in(x, ch, tree))
        } else if !c.any.is_empty() {
            c.any.iter().any(|x| self.cond_in(x, ch, tree))
        } else if let Some(p) = &c.exists {
            tree.is_some_and(|t| t.find(p).is_some())
        } else if let Some(p) = &c.label_of {
            tree.and_then(|t| t.find(p)).is_some_and(|n| {
                let label = n.sprite.and_then(|i| self.pack.sprites.get(i as usize)).and_then(|d| d.labels.get(n.props.frame.max(1) as usize - 1)).map_or("", |s| s.as_str());
                c.label_in.iter().any(|x| !x.is_empty() && label.starts_with(x.as_str()))
            })
        } else if let Some(p) = &c.frame_of {
            tree.and_then(|t| t.find(p)).is_some_and(|n| c.table.as_ref().and_then(|tb| tb.get(n.props.frame.max(1) as usize)) == Some(&c.eq))
        } else {
            self.cond_leaf(c, ch)
        };
        v != c.not
    }

    /// A slider's current value: the character's (computed sliders are set into it while building), else the pack's
    /// default for the slider or input.
    pub(crate) fn slider_now(&self, ch: &Character, s: &str) -> Option<i32> {
        ch.sliders.get(s).copied().or_else(|| self.slider_default(s))
    }

    /// The pack's default of a slider or a number input.
    pub(crate) fn slider_default(&self, s: &str) -> Option<i32> {
        self.slider_named(&*s).map(|x| x.default).or_else(|| self.input_named(&*s).map(|x| x.default))
    }

    pub(crate) fn cond_leaf(&self, c: &uki_format::OrderCond, ch: &Character) -> bool {
        let tab = |n: &str| self.tab_named(&*n);
        let opt = |n: &str| self.rule_option(ch, n).unwrap_or(0) as usize;
        let own = |n: &str| ch.options.get(n).copied().or_else(|| tab(n).map(|t| t.default)).unwrap_or(0) as usize;
        if let Some(w) = &c.worn {
            return tab(w).is_some_and(|t| ch.worn.get(w).copied().unwrap_or(own(w) != t.default as usize || t.worn));
        }
        if let Some(s) = &c.slider {
            let v = self.slider_now(ch, s);
            return v.is_some_and(|v| (v as i32) <= c.le);
        }
        let Some(n) = &c.tab else { return false };
        if let Some(f) = &c.field {
            // unset: the setting's declared default (KKL's own), else 0
            let def = tab(n).and_then(|t| t.settings.iter().find(|s| &s.field == f)).map_or(0, |s| s.default);
            return ch.settings.get(n).and_then(|s| s.get(f)).copied().unwrap_or(def) == c.eq;
        }
        if let Some(t) = &c.table {
            return t.get(opt(n)) == Some(&c.eq);
        }
        if let (Some(t), Some(i)) = (&c.table2, &c.index_tab) {
            return t.get(opt(n)).and_then(|r| r.get(opt(i))) == Some(&c.eq);
        }
        false
    }
}
