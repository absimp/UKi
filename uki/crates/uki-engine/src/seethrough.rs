//! See-through items without layers: the picture with an item worn and with it taken off, mixed by its opacity.
//! The picture without it shows whatever it hides (skin, a bra under a top), and the item fades as a whole (no lines
//! where its own pieces overlap). Several items: every worn / off combination, weighted, so the mix is exact.
use super::*;

/// At most this many see-through items in one picture (2^n renders).
pub const MAX_SEE_THROUGH: usize = 4;

/// The character with one item off: a tab, or `<family>:<n>` (the n-th worn copy of an accessory family, from 0).
fn take_off(ch: &mut Character, item: &str) {
    if let Some((fam, n)) = item.rsplit_once(':').and_then(|(f, n)| Some((f, n.parse::<usize>().ok()?))) {
        if let Some(k) = ch.copies.iter().enumerate().filter(|(_, c)| c.family == fam).map(|(k, _)| k).nth(n) {
            ch.copies[k].family = String::new(); // marked; removed below so the other numbers stay put
        }
        return;
    }
    ch.worn.insert(item.to_string(), false);
}

impl Engine {
    /// Render with items see-through: `items` = (tab or `<family>:<n>`, opacity 0..1). At most `MAX_SEE_THROUGH`
    /// items (later ones are drawn as worn). Same options and framing as `render`.
    pub fn render_see_through(&self, ch: &Character, opt: &RenderOptions, items: &[(String, f32)]) -> Image {
        let items: Vec<(String, f32)> = items.iter().filter(|(_, a)| *a < 1.0).take(MAX_SEE_THROUGH).map(|(n, a)| (n.clone(), a.clamp(0.0, 1.0))).collect();
        let full = self.render(ch, opt);
        if items.is_empty() {
            return full;
        }
        // every combination in the frame of the dressed picture
        let frame = RenderOptions { scale: opt.scale, padding: opt.padding, threads: opt.threads, focus: None, canvas: Some(CanvasSpec { width: full.width, height: full.height, x: full.origin.0, y: full.origin.1 }) };
        let (w, h) = (full.width, full.height);
        let mut acc = vec![0f32; (w * h * 4) as usize];
        // every worn / off combination with its weight (bit set = item taken off)
        let mut combos: Vec<(u32, f32, Character)> = Vec::new();
        for mask in 0u32..(1 << items.len()) {
            let mut weight = 1.0;
            let mut c = ch.clone();
            for (i, (name, a)) in items.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    weight *= 1.0 - a;
                    take_off(&mut c, name);
                } else {
                    weight *= a;
                }
            }
            if weight <= 0.0 {
                continue;
            }
            c.copies.retain(|x| !x.family.is_empty());
            combos.push((mask, weight, c));
        }
        // the combinations at once, one thread each (bands are fixed: the same pixels as one at a time)
        let multi = opt.threads != 1 && std::thread::available_parallelism().map(|n| n.get() > 1).unwrap_or(false);
        let one = RenderOptions { threads: if multi { 1 } else { opt.threads }, ..frame };
        let todo: Vec<&(u32, f32, Character)> = combos.iter().filter(|(m, ..)| *m != 0).collect();
        let imgs = crate::layers::par_map(&todo, multi, |(_, _, c)| self.render(c, &one));
        let mut drawn = imgs.iter();
        for (mask, weight, _) in &combos {
            let px = if *mask == 0 { full.canvas.pixmap.data() } else { drawn.next().expect("one picture per combination").canvas.pixmap.data() };
            for (a, p) in acc.iter_mut().zip(px) {
                *a += weight * *p as f32;
            }
        }
        // premultiplied mix, back to a canvas
        let mut canvas = uki_render::Canvas::new(w, h);
        canvas.antialias = full.canvas.antialias;
        for (d, a) in canvas.pixmap.data_mut().iter_mut().zip(&acc) {
            *d = a.round().clamp(0.0, 255.0) as u8;
        }
        // premultiplied colour can never exceed alpha
        for p in canvas.pixmap.data_mut().chunks_exact_mut(4) {
            let al = p[3];
            for v in &mut p[..3] {
                *v = (*v).min(al);
            }
        }
        Image { width: w, height: h, rgba: canvas.to_rgba(), origin: full.origin, canvas }
    }
}
