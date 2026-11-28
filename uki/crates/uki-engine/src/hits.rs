//! Hit boxes.
use super::*;

impl Engine {
    /// The named hit boxes of the node at `path`, in the tree's coordinates.
    pub(crate) fn hit_boxes(&self, tree: &RigNode, path: &str) -> Vec<(String, [f32; 4])> {
        let Some(n) = tree.find(path) else { return Vec::new() };
        let Some(def) = n.sprite.and_then(|i| self.pack.sprites.get(i as usize)) else { return Vec::new() };
        let w = world_of(tree, path);
        def.hits.iter().map(|h| (h.name.clone(), box_in(h, &w))).collect()
    }
}
