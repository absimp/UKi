//! Sprite frames: entering a frame of a part's timeline, and the rules that settle parts on frames.
use super::*;

impl Engine {
    /// Go to a frame; children that stay keep their mask, visibility and colour.
    /// True when pieces were rebuilt (another frame, or a stale clip swapped).
    pub(crate) fn enter_frame_keeping(&self, n: &mut RigNode, f: u16) -> bool {
        self.enter_frame(n, f, true)
    }

    /// `keep_inner`: a child that stays the same clip keeps its whole subtree (else only its mask, shown state, colour).
    pub(crate) fn enter_frame(&self, n: &mut RigNode, f: u16, keep_inner: bool) -> bool {
        // Flash's gotoAndStop past the last frame stops on the last one
        let count = n.sprite.and_then(|i| self.pack.sprites.get(i as usize)).map_or(0, |d| d.frames.len()) as u16;
        let f = if count > 0 { f.clamp(1, count) } else { f };
        if n.sprite.is_none() {
            return false;
        }
        if n.props.frame == f {
            return self.fix_stale_clips(n, f);
        }
        let old: Vec<RigNode> = n.children.clone();
        uki_format::goto(n, f, &self.pack.sprites);
        for c in n.children.iter_mut() {
            if let Some(o) = old.iter().find(|o| o.id == c.id) {
                // the same clip as before keeps what was set inside it (its frame, nested clips, colours); the new frame places it
                if keep_inner && o.sprite.is_some() && o.sprite == c.sprite {
                    let t = c.props.transform;
                    let d = c.depth;
                    *c = o.clone();
                    c.props.transform = t;
                    c.depth = d;
                    continue;
                }
                if keep_inner {
                    self.carry_state(o, c);
                } else {
                    c.props.mask = o.props.mask.clone();
                    c.props.is_mask = o.props.is_mask;
                    c.props.visible = o.props.visible;
                    c.props.tint = o.props.tint.or(c.props.tint);
                }
            }
        }
        true
    }

    /// Already on frame `f`, but a recording made over another item may have left a child clip of another
    /// symbol in a slot (a sleeve option recorded on the default vest brings that vest's chest clip): the
    /// timeline's clip takes the slot, with the old one's state.
    pub(crate) fn fix_stale_clips(&self, n: &mut RigNode, f: u16) -> bool {
        let Some(slots) = n.sprite.and_then(|i| self.pack.sprites.get(i as usize)).and_then(|d| d.frames.get(f as usize - 1)) else { return false };
        let mut fixed = false;
        for c in n.children.iter_mut() {
            if c.sprite.is_none() {
                continue;
            }
            let Some(slot) = slots.iter().find(|s| s.id == c.id) else { continue };
            let uki_format::SlotArt::Sprite(i) = slot.art else { continue };
            if c.sprite == Some(i) {
                continue;
            }
            let mut fresh = uki_format::instantiate(slot, &self.pack.sprites);
            fresh.depth = c.depth;
            self.carry_state(c, &mut fresh);
            *c = fresh;
            fixed = true;
        }
        fixed
    }

    /// A rebuilt piece takes what was set on the piece of the same name before, at every depth: its frame
    /// (when the new clip has it), mask, shown state and colour.
    pub(crate) fn carry_state(&self, o: &RigNode, c: &mut RigNode) {
        c.props.mask = o.props.mask.clone();
        c.props.is_mask = o.props.is_mask;
        c.props.visible = o.props.visible;
        c.props.tint = o.props.tint.or(c.props.tint);
        if c.sprite.is_some() && o.props.frame >= 1 && o.props.frame != c.props.frame {
            let frames = c.sprite.and_then(|i| self.pack.sprites.get(i as usize)).map_or(0, |d| d.frames.len());
            if (o.props.frame as usize) <= frames {
                uki_format::goto(c, o.props.frame, &self.pack.sprites);
            }
        }
        uki_format::keep_held(o, c, &self.pack.sprites);
        for k in c.children.iter_mut() {
            if let Some(ok) = o.children.iter().find(|x| x.id == k.id) {
                self.carry_state(ok, k);
            }
        }
    }
}
