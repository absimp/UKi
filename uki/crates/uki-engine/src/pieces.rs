//! Rules that set one property of single pieces: tints, masks, chest pieces, slider sums and places.
use super::*;

impl Engine {
    pub(crate) fn tint_unbound(&self, n: &mut RigNode, path: &str, ch: &Character) {
        let prefix = format!("{path}/");
        let opt = |t: &uki_format::Tab| ch.options.get(&t.name).copied().unwrap_or(t.default) as usize;
        // the first tab whose current option binds a colour under this piece
        let Some(t) = self.bindings_under(path).iter().map(|&(ti, oi)| (&self.pack.tabs[ti], oi)).find(|(t, oi)| opt(t) == *oi).map(|(t, _)| t) else { return };
        let own = &t.bindings[opt(t)];
        // a shadow piece's shade: from this holder's bindings, else from any shadow binding of the option
        let shade = own.iter().filter(|b| b.path.starts_with(&prefix)).find_map(|b| b.shade).or_else(|| {
            own.iter().filter(|b| b.path.rsplit('/').next().is_some_and(|n| n.starts_with("kage"))).find_map(|b| b.shade)
        });
        let Some(colors) = ch.colors.get(&t.name) else { return };
        for c in n.children.iter_mut().filter(|c| c.props.tint.is_none()) {
            let name = c.id.strip_prefix("main_color").or_else(|| c.id.strip_prefix("color")).map(|d| (d, false)).or_else(|| c.id.strip_prefix("kage").map(|d| (d, true)));
            let Some((d, kage)) = name else { continue };
            let Some(j) = d.split('_').next().and_then(|d| d.parse::<usize>().ok()) else { continue };
            // a slot the option does not define is never coloured (the game's colour check fails for it)
            if t.slot_count.get(opt(t)).is_some_and(|n| j >= *n as usize) {
                continue;
            }
            let Some(Some(col)) = colors.get(j) else { continue };
            let rgb = match shade.and_then(|s| self.pack.shades.get(s as usize)).filter(|_| kage) {
                Some(s) => s.apply(*col),
                None => [col.0, col.1, col.2],
            };
            let mut tint = Tint::IDENTITY;
            for i in 0..3 {
                tint.mult[i] = 0.0;
                tint.add[i] = rgb[i] as f32;
            }
            c.props.tint = Some(tint);
        }
    }
}
