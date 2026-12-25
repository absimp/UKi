//! Drawing a built tree to pixels: render options, masks, bands, bounds, trimming.
use super::*;

impl Engine {
    /// Render a character alone, cropped, on a transparent background.
    pub fn render(&self, ch: &Character, opt: &RenderOptions) -> Image {
        let tree = self.build(ch);
        // stand the character at the origin: drop the root's own position, keep its scale/flip
        let r = tree.props.transform.0;
        // drawn at `ss` pixels per output pixel, hard-edged, then averaged down (uki_render::SUPERSAMPLE)
        let ss = uki_render::supersample();
        let ssf = ss as f32;
        let placement = Affine::translate(-r[4], -r[5]).then(&Affine::scale(opt.scale * ssf, opt.scale * ssf));

        let mut world = HashMap::new();
        world_matrices(&tree, "", &placement, &mut world);

        if let Some(f) = &opt.focus {
            // centre on the node's visible bounds (its origin when it draws nothing)
            let (parent, _) = f.node.rsplit_once('/').unwrap_or(("", &f.node));
            let parent_world = world_of(&tree, parent).then(&tree.props.transform).then(&placement);
            let (nx, ny) = match find_node(&tree, &f.node) {
                Some(n) => {
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    self.bounds(n, &parent_world, &mut b);
                    if b[0] <= b[2] { ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0) } else { n.props.transform.then(&parent_world).apply(0.0, 0.0) }
                }
                None => (0.0, 0.0),
            };
            let (cx, cy) = (nx + f.dx * opt.scale * ssf, ny + f.dy * opt.scale * ssf);
            let side = (f.size * opt.scale).round().max(1.0) * ssf;
            let shift = Affine::translate(side / 2.0 - cx, side / 2.0 - cy);
            for m in world.values_mut() {
                *m = m.then(&shift);
            }
            let root_placement = placement.then(&shift);
            let canvas = downsample(self.draw_banded(&tree, &world, &root_placement, side as u32, side as u32, opt.threads, None), ss);
            let (ox, oy) = root_placement.apply(r[4], r[5]);
            let side = side as u32 / ss;
            return Image { width: side, height: side, rgba: canvas.to_rgba(), origin: (ox / ssf, oy / ssf), canvas };
        }
        if let Some(c) = opt.canvas {
            // the anchor (the root's origin) is at (0, 0) after `placement`
            let shift = Affine::translate(c.x * ssf, c.y * ssf);
            for m in world.values_mut() {
                *m = m.then(&shift);
            }
            let root_placement = placement.then(&shift);
            let canvas = downsample(self.draw_banded(&tree, &world, &root_placement, c.width.max(1) * ss, c.height.max(1) * ss, opt.threads, None), ss);
            return Image { width: c.width.max(1), height: c.height.max(1), rgba: canvas.to_rgba(), origin: (c.x, c.y), canvas };
        }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        self.bounds(&tree, &placement, &mut b);
        if b[0] > b[2] {
            b = [0.0, 0.0, 1.0, 1.0];
        }
        let b = b.map(|v| v / ssf);
        let pad = opt.padding as f32;
        let w = (b[2].ceil() - b[0].floor() + pad * 2.0).max(1.0) as u32;
        let h = (b[3].ceil() - b[1].floor() + pad * 2.0).max(1.0) as u32;
        let shift = Affine::translate((pad - b[0].floor()) * ssf, (pad - b[1].floor()) * ssf);
        for m in world.values_mut() {
            *m = m.then(&shift);
        }
        let root_placement = placement.then(&shift);

        let canvas = downsample(self.draw_banded(&tree, &world, &root_placement, w * ss, h * ss, opt.threads, None), ss);
        let (ox, oy) = root_placement.apply(r[4], r[5]);
        let (ox, oy) = (ox / ssf, oy / ssf);
        // shape bounds include parts hidden by masks: trim to the visible pixels (+ padding)
        let (canvas, x0, y0) = trim(canvas, opt.padding);
        let origin = (ox - x0 as f32, oy - y0 as f32);
        let (w, h) = (canvas.pixmap.width(), canvas.pixmap.height());
        Image { width: w, height: h, rgba: canvas.to_rgba(), origin, canvas }
    }

    /// Render in horizontal bands, one per thread; each band only rasterizes what overlaps it.
    /// `only`: draw just these nodes (shapes and their ancestors, by address in `tree`); masks still use all geometry.
    pub(crate) fn draw_banded(&self, tree: &RigNode, world: &HashMap<String, Affine>, placement: &Affine, w: u32, h: u32, threads: usize, only: Option<&std::collections::HashSet<usize>>) -> Canvas {
        let threads = if threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) } else { threads };
        let bands = h.div_ceil(BAND_ROWS);
        let workers = threads.min(bands as usize);
        if workers <= 1 {
            return self.draw_bands_rows(tree, world, placement, w, h, (0, h), only).0;
        }
        // the bands are fixed (BAND_ROWS), the threads only share them out: the same pixels on any machine
        let ctx = DrawCtx { engine: self, root: tree, world, only };
        let next = std::sync::atomic::AtomicU32::new(0);
        let mut full = Canvas::new(w, h);
        let parts: Vec<(u32, Canvas)> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..workers)
                .map(|_| {
                    s.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= bands {
                                break out;
                            }
                            let y0 = i * BAND_ROWS;
                            out.push((y0, ctx.band(tree, placement, w, y0, BAND_ROWS.min(h - y0))));
                        }
                    })
                })
                .collect();
            hs.into_iter().flat_map(|t| t.join().expect("render thread")).collect()
        });
        for (y0, part) in &parts {
            full.paste_rows(part, *y0);
        }
        full
    }

    /// The bands (BAND_ROWS each, drawn in turn on this thread) that overlap rows `rows.0..rows.1`; returns them
    /// stacked and the first one's row.
    pub(crate) fn draw_bands_rows(&self, tree: &RigNode, world: &HashMap<String, Affine>, placement: &Affine, w: u32, h: u32, rows: (u32, u32), only: Option<&std::collections::HashSet<usize>>) -> (Canvas, u32) {
        let ctx = DrawCtx { engine: self, root: tree, world, only };
        let (first, last) = (rows.0.min(h.saturating_sub(1)) / BAND_ROWS, rows.1.clamp(1, h).saturating_sub(1) / BAND_ROWS);
        let top = first * BAND_ROWS;
        let bottom = ((last + 1) * BAND_ROWS).min(h);
        let mut out = Canvas::new(w, bottom - top);
        for i in first..=last {
            let y0 = i * BAND_ROWS;
            out.paste_rows(&ctx.band(tree, placement, w, y0, BAND_ROWS.min(h - y0)), y0 - top);
        }
        (out, top)
    }

    /// Bounds (y only) of the shapes in `only` under `parent`.
    pub(crate) fn rows_of(&self, n: &RigNode, parent: &Affine, only: &std::collections::HashSet<usize>, b: &mut [f32; 4]) {
        if !n.props.visible || !only.contains(&(n as *const RigNode as usize)) {
            return;
        }
        let m = n.props.transform.then(parent);
        if let NodeKind::Shape(s) = n.kind {
            if let Some(Some(sb)) = self.shape(s).map(|x| x.bounds()).as_ref() {
                for (x, y) in [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3]), (sb[2], sb[3])] {
                    let (px, py) = m.apply(x, y);
                    b[0] = b[0].min(px);
                    b[1] = b[1].min(py);
                    b[2] = b[2].max(px);
                    b[3] = b[3].max(py);
                }
            }
        }
        for c in &n.children {
            self.rows_of(c, &m, only, b);
        }
    }

    pub(crate) fn bounds(&self, n: &RigNode, parent: &Affine, b: &mut [f32; 4]) {
        if !n.props.visible || n.props.is_mask || n.props.clip_depth > 0 {
            return;
        }
        let m = n.props.transform.then(parent);
        if let NodeKind::Shape(s) = n.kind {
            if let Some(Some(sb)) = self.shape(s).map(|x| x.bounds()).as_ref() {
                for (x, y) in [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3]), (sb[2], sb[3])] {
                    let (px, py) = m.apply(x, y);
                    b[0] = b[0].min(px);
                    b[1] = b[1].min(py);
                    b[2] = b[2].max(px);
                    b[3] = b[3].max(py);
                }
            }
        }
        for c in &n.children {
            self.bounds(c, &m, b);
        }
    }
}

/// Average each `ss` x `ss` block (premultiplied) into one pixel.
pub(crate) fn downsample(canvas: Canvas, ss: u32) -> Canvas {
    if ss <= 1 {
        return canvas;
    }
    let (w, h) = (canvas.pixmap.width(), canvas.pixmap.height());
    let (ow, oh) = (w / ss, h / ss);
    let mut out = Canvas::new(ow, oh);
    out.antialias = canvas.antialias;
    let src = canvas.pixmap.data();
    let dst = out.pixmap.data_mut();
    let n = ss * ss;
    for oy in 0..oh {
        for ox in 0..ow {
            let mut acc = [0u32; 4];
            for y in oy * ss..(oy + 1) * ss {
                let row = (y * w + ox * ss) as usize * 4;
                for p in src[row..row + ss as usize * 4].chunks_exact(4) {
                    for k in 0..4 {
                        acc[k] += p[k] as u32;
                    }
                }
            }
            let o = (oy * ow + ox) as usize * 4;
            for k in 0..4 {
                dst[o + k] = ((acc[k] + n / 2) / n) as u8;
            }
        }
    }
    out
}

pub(crate) fn trim(canvas: Canvas, pad: u32) -> (Canvas, u32, u32) {
    let (w, h) = (canvas.pixmap.width(), canvas.pixmap.height());
    let data = canvas.pixmap.data();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        let row = &data[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
        if let Some(first) = row.chunks_exact(4).position(|p| p[3] != 0) {
            let last = row.chunks_exact(4).rposition(|p| p[3] != 0).unwrap();
            x0 = x0.min(first as u32);
            x1 = x1.max(last as u32 + 1);
            y0 = y0.min(y);
            y1 = y + 1;
        }
    }
    if x0 >= x1 {
        return (canvas, 0, 0);
    }
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w), (y1 + pad).min(h));
    if (x0, y0, x1, y1) == (0, 0, w, h) {
        return (canvas, 0, 0);
    }
    let rect = uki_render::IntRect::from_xywh(x0 as i32, y0 as i32, x1 - x0, y1 - y0).unwrap();
    let pixmap = canvas.pixmap.clone_rect(rect).unwrap();
    (Canvas { pixmap, antialias: canvas.antialias }, x0, y0)
}

/// Rows per drawing band. Fixed: a band's offset changes the rasterizer's rounding a little, so the same split on
/// every machine and thread count gives the same pixels.
pub(crate) const BAND_ROWS: u32 = 64;

pub(crate) struct DrawCtx<'a> {
    engine: &'a Engine,
    root: &'a RigNode,
    /// node path -> transform into root-canvas pixels
    world: &'a HashMap<String, Affine>,
    /// draw only these nodes (by address); None = everything
    only: Option<&'a std::collections::HashSet<usize>>,
}

pub(crate) type Region = (i32, i32, u32, u32);

/// Pixel region (in the current canvas) covering `b`, clamped to the canvas; None if empty.
pub(crate) fn region(b: Option<[f32; 4]>, canvas: &Canvas) -> Option<Region> {
    let b = b?;
    let x0 = (b[0].floor() as i32 - 1).max(0);
    let y0 = (b[1].floor() as i32 - 1).max(0);
    let x1 = (b[2].ceil() as i32 + 1).min(canvas.width() as i32);
    let y1 = (b[3].ceil() as i32 + 1).min(canvas.height() as i32);
    (x1 > x0 && y1 > y0).then(|| (x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// Copy part of a mask into a mask of the region's size.
pub(crate) fn crop(mask: &Mask, full_w: u32, r: Region) -> Mask {
    let mut out = Mask::new(r.2, r.3).expect("mask");
    let src = mask.data();
    let dst = out.data_mut();
    for y in 0..r.3 as usize {
        let so = (r.1 as usize + y) * full_w as usize + r.0 as usize;
        dst[y * r.2 as usize..(y + 1) * r.2 as usize].copy_from_slice(&src[so..so + r.2 as usize]);
    }
    out
}

pub(crate) fn grow(b: &mut Option<[f32; 4]>, x: f32, y: f32) {
    match b {
        Some(v) => {
            v[0] = v[0].min(x);
            v[1] = v[1].min(y);
            v[2] = v[2].max(x);
            v[3] = v[3].max(y);
        }
        None => *b = Some([x, y, x, y]),
    }
}

impl DrawCtx<'_> {
    /// Rows `y0..y0 + bh` of the picture.
    fn band(&self, tree: &RigNode, placement: &Affine, w: u32, y0: u32, bh: u32) -> Canvas {
        let mut c = Canvas::new(w, bh);
        let shift = Affine::translate(0.0, -(y0 as f32));
        self.node(&mut c, (0, y0 as i32), tree, &placement.then(&shift), &Tint::IDENTITY, None);
        c
    }

    /// Corners of a shape's bounds under `m`.
    fn grow_shape(&self, s: u32, m: &Affine, b: &mut Option<[f32; 4]>) {
        if let Some(Some(sb)) = self.engine.shape(s).map(|x| x.bounds()).as_ref() {
            for (x, y) in [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3]), (sb[2], sb[3])] {
                let (px, py) = m.apply(x, y);
                grow(b, px, py);
            }
        }
    }

    /// `m_parent`: parent space -> current canvas pixels. `org`: current canvas origin in root-canvas pixels.
    fn node(&self, canvas: &mut Canvas, org: (i32, i32), n: &RigNode, m_parent: &Affine, parent_tint: &Tint, clip: Option<&Mask>) {
        if !n.props.visible || n.props.is_mask {
            return;
        }
        if self.only.is_some_and(|o| !o.contains(&(n as *const RigNode as usize))) {
            return;
        }
        let m = n.props.transform.then(m_parent);
        let tint = match &n.props.tint {
            Some(t) => t.then(parent_tint),
            None => *parent_tint,
        };

        // script mask: clip to another node's geometry, drawing into a small canvas around the mask
        if let Some(mask_path) = &n.props.mask {
            if let (Some(mnode), Some(mw)) = (self.root.find(mask_path), self.world.get(mask_path)) {
                let mw = mw.then(&Affine::translate(-org.0 as f32, -org.1 as f32));
                let mut mb = None;
                self.geom_bounds(mnode, &mw, true, &mut mb);
                let Some(r) = region(mb, canvas) else { return };
                let mut sub = canvas.layer_sized(r.2, r.3);
                let shift = Affine::translate(-r.0 as f32, -r.1 as f32);
                let mut mk = sub.empty_mask();
                self.add_geometry(&sub, &mut mk, mnode, &mw.then(&shift), true);
                if let Some(c) = clip {
                    intersect(&mut mk, Some(&crop(c, canvas.width(), r)));
                }
                self.content(&mut sub, (org.0 + r.0, org.1 + r.1), n, &m.then(&shift), &tint, Some(&mk));
                canvas.composite_at(&sub, r.0, r.1, n.props.blend);
                return;
            }
        }
        if n.props.blend != Blend::Normal {
            let mut cb = None;
            self.content_bounds(n, &m, &mut cb);
            let Some(r) = region(cb, canvas) else { return };
            let mut sub = canvas.layer_sized(r.2, r.3);
            let shift = Affine::translate(-r.0 as f32, -r.1 as f32);
            let sub_clip = clip.map(|c| crop(c, canvas.width(), r));
            self.content(&mut sub, (org.0 + r.0, org.1 + r.1), n, &m.then(&shift), &tint, sub_clip.as_ref());
            canvas.composite_at(&sub, r.0, r.1, n.props.blend);
            return;
        }
        self.content(canvas, org, n, &m, &tint, clip);
    }

    fn content(&self, canvas: &mut Canvas, org: (i32, i32), n: &RigNode, m: &Affine, tint: &Tint, clip: Option<&Mask>) {
        match n.kind {
            NodeKind::Shape(s) => {
                let mut b = None;
                self.grow_shape(s, m, &mut b);
                if region(b, canvas).is_none() {
                    return;
                }
                let i = s as usize;
                if let Some(sr) = self.engine.shape(i as u32) {
                let (art, prep) = (sr.art(), sr.prep());
                    canvas.draw_prepared(art, prep, m, &NoColors, Some(tint), clip);
                }
            }
            NodeKind::Group => self.children(canvas, org, &n.children, m, tint, clip),
            NodeKind::Empty => {}
        }
    }

    /// Draw siblings in order; a clip-layer child clips the following siblings up to its clip depth.
    fn children(&self, canvas: &mut Canvas, org: (i32, i32), kids: &[RigNode], m: &Affine, tint: &Tint, clip: Option<&Mask>) {
        let mut i = 0;
        while i < kids.len() {
            let c = &kids[i];
            if c.props.clip_depth <= 0 {
                self.node(canvas, org, c, m, tint, clip);
                i += 1;
                continue;
            }
            let until = c.props.clip_depth;
            let end = kids[i + 1..].iter().position(|k| k.depth > until).map(|p| i + 1 + p).unwrap_or(kids.len());
            if let Some(o) = self.only {
                if !kids[i + 1..end].iter().any(|k| o.contains(&(k as *const RigNode as usize))) {
                    i = end;
                    continue;
                }
            }
            let cm = c.props.transform.then(m);
            let mut mb = None;
            self.geom_bounds(c, &cm, true, &mut mb);
            if mb.is_none() && crate::env("UKI_EMPTY_CLIP_HIDES").is_none() {
                // an empty clip layer clips nothing (KKL: the vibrator's maskMc at frame 2 is empty and its
                // item shows)
                for k in &kids[i + 1..end] {
                    self.node(canvas, org, k, m, tint, clip);
                }
                i = end;
                continue;
            }
            if let Some(r) = region(mb, canvas) {
                let mut sub = canvas.layer_sized(r.2, r.3);
                let shift = Affine::translate(-r.0 as f32, -r.1 as f32);
                let mut mk = sub.empty_mask();
                self.add_geometry(&sub, &mut mk, c, &cm.then(&shift), true);
                if let Some(cl) = clip {
                    intersect(&mut mk, Some(&crop(cl, canvas.width(), r)));
                }
                self.children(&mut sub, (org.0 + r.0, org.1 + r.1), &kids[i + 1..end], &m.then(&shift), tint, Some(&mk));
                canvas.composite_at(&sub, r.0, r.1, Blend::Normal);
            }
            i = end;
        }
    }

    /// Bounds of fill geometry (for masks). The root's own visibility doesn't matter.
    fn geom_bounds(&self, n: &RigNode, m: &Affine, is_root: bool, b: &mut Option<[f32; 4]>) {
        if !n.props.visible && !is_root {
            return;
        }
        if let NodeKind::Shape(s) = n.kind {
            self.grow_shape(s, m, b);
        }
        for c in &n.children {
            if c.props.clip_depth > 0 {
                continue;
            }
            self.geom_bounds(c, &c.props.transform.then(m), false, b);
        }
    }

    /// Bounds of what a node draws (its own transform already in `m`).
    fn content_bounds(&self, n: &RigNode, m: &Affine, b: &mut Option<[f32; 4]>) {
        if let NodeKind::Shape(s) = n.kind {
            self.grow_shape(s, m, b);
        }
        for c in &n.children {
            if !c.props.visible || c.props.is_mask || c.props.clip_depth > 0 {
                continue;
            }
            self.content_bounds(c, &c.props.transform.then(m), b);
        }
    }

    fn add_geometry(&self, canvas: &Canvas, mask: &mut Mask, n: &RigNode, m: &Affine, is_root: bool) {
        if !n.props.visible && !is_root {
            return;
        }
        if let NodeKind::Shape(s) = n.kind {
            let i = s as usize;
            if let Some(sr) = self.engine.shape(i as u32) {
                let (art, prep) = (sr.art(), sr.prep());
                canvas.add_to_mask(mask, art, prep, m);
            }
        }
        for c in &n.children {
            if c.props.clip_depth > 0 {
                continue;
            }
            self.add_geometry(canvas, mask, c, &c.props.transform.then(m), false);
        }
    }
}

pub(crate) fn intersect(mask: &mut Mask, with: Option<&Mask>) {
    if let Some(w) = with {
        for (a, b) in mask.data_mut().iter_mut().zip(w.data()) {
            *a = ((*a as u16 * *b as u16) / 255) as u8;
        }
    }
}
