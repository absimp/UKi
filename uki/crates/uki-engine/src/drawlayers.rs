//! Layered draw lists: `render_layers` as drawing commands, one list per layer, for a graphics card. With them a
//! see-through mix (items at any opacity, what they hide showing through) is drawing commands too, so a GPU caller
//! builds the layers once and redraws only the mix when an opacity changes.
use std::collections::{HashMap, HashSet};

use super::*;
use crate::drawlist::{DrawCmd, DrawList, Recorder};

/// One layer as commands (as `Layer`, without the crop: commands are in the whole frame).
pub struct DrawLayer {
    /// the item whose pieces these are; None = body
    pub owner: Option<String>,
    /// pieces these items hide while worn (see `Layer::under`); empty = a normal layer
    pub under: Vec<String>,
    pub blend: Blend,
    pub cmds: Vec<DrawCmd>,
}

/// All layers of one picture, bottom first, in one `width` x `height` frame.
pub struct DrawLayers {
    pub width: u32,
    pub height: u32,
    pub origin: (f32, f32),
    pub layers: Vec<DrawLayer>,
}

/// At most this many items between 0 and 1 are mixed exactly (2^n pictures); more: each item's layers fade alone.
pub const MAX_EXACT_MIX: usize = 6;

impl Engine {
    /// `render_layers` as draw lists (same plan, frame and items).
    pub fn layer_draw_lists(&self, ch: &Character, opt: &RenderOptions, items: &[String]) -> DrawLayers {
        let plan = self.layer_plan(ch, opt, items);
        let (w, h) = (plan.width as f32, plan.height as f32);
        let worlds: Vec<HashMap<String, Affine>> = plan.trees.iter().map(|t| plan.world(t)).collect();
        let mut layers = Vec::new();
        for r in &plan.runs {
            let t = &plan.trees[r.tree];
            let keep = layers::keep_of(t, &r.shapes);
            let mut cmds = Vec::new();
            let mut rec = Recorder { engine: self, root: t, world: &worlds[r.tree], out: &mut cmds, w, h, only: Some(&keep) };
            rec.node(t, &plan.root_placement, &Tint::IDENTITY);
            if cmds.is_empty() {
                continue;
            }
            layers.push(DrawLayer { owner: r.owner.clone(), under: r.under.clone(), blend: r.blend, cmds });
        }
        DrawLayers { width: plan.width, height: plan.height, origin: plan.origin, layers }
    }
}

impl DrawLayers {
    /// The picture with items see-through (as the editor's mix): `alpha` = item -> opacity 0..1 (items not listed: 1).
    /// Returns draw lists with weights; the picture is the weighted sum of their (premultiplied) pixels. Up to
    /// `MAX_EXACT_MIX` items between 0 and 1: every worn / off combination (exact: an item fades as a whole and shows
    /// what it hides). More: one list, each item's layers faded on their own.
    pub fn mix(&self, alpha: &HashMap<String, f32>) -> Vec<(DrawList, f32)> {
        let a = |o: &str| alpha.get(o).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        let mut owners: Vec<&str> = Vec::new();
        for l in &self.layers {
            if let Some(o) = &l.owner {
                if !owners.contains(&o.as_str()) {
                    owners.push(o);
                }
            }
        }
        let partial: Vec<&str> = owners.iter().copied().filter(|o| a(o) > 0.0 && a(o) < 1.0).collect();
        let full: HashSet<&str> = owners.iter().copied().filter(|o| a(o) >= 1.0).collect();
        let list = |cmds: Vec<DrawCmd>| DrawList { width: self.width, height: self.height, origin: self.origin, cmds };
        let draw = |on: &HashSet<&str>| {
            let mut cmds = Vec::new();
            for l in &self.layers {
                if l.owner.as_deref().is_some_and(|o| !on.contains(o)) {
                    continue;
                }
                if !l.under.is_empty() && l.under.iter().all(|t| on.contains(t.as_str()) || !owners.contains(&t.as_str())) {
                    continue;
                }
                cmds.extend_from_slice(&l.cmds);
            }
            cmds
        };
        if partial.is_empty() {
            return vec![(list(draw(&full)), 1.0)];
        }
        if partial.len() > MAX_EXACT_MIX {
            let mut cmds = Vec::new();
            for l in &self.layers {
                if !l.under.is_empty() && !l.under.iter().any(|t| a(t) < 1.0) {
                    continue;
                }
                let la = l.owner.as_deref().map(a).unwrap_or(1.0);
                if la <= 0.0 {
                    continue;
                }
                if la < 1.0 {
                    cmds.push(DrawCmd::LayerPush { blend: Blend::Normal, alpha: la });
                    cmds.extend_from_slice(&l.cmds);
                    cmds.push(DrawCmd::LayerPop);
                } else {
                    cmds.extend_from_slice(&l.cmds);
                }
            }
            return vec![(list(cmds), 1.0)];
        }
        let mut out = Vec::new();
        for m in 0u32..(1 << partial.len()) {
            let mut on = full.clone();
            let mut w = 1.0;
            for (i, o) in partial.iter().enumerate() {
                if m & (1 << i) != 0 {
                    on.insert(o);
                    w *= a(o);
                } else {
                    w *= 1.0 - a(o);
                }
            }
            if w > 0.0 {
                out.push((list(draw(&on)), w));
            }
        }
        out
    }
}
