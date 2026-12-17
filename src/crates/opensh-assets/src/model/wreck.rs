//! Mounting a gun's wreck model beside the gun (`unit::add_library_wreck`).

use super::*;

impl ModelBuilder<'_> {
    /// Adds the subtree of library node `node` of `path` on mount point `mount` as the wreck
    /// of the gun just mounted there, and returns its root node. Only its meshes are kept:
    /// the camera dummies, crew graphs and clips the wreck file carries are dropped (they
    /// would stand in for the intact gun's).
    pub(crate) fn mount_wreck(
        &mut self,
        path: &str,
        node: ObjectId,
        mount: usize,
    ) -> Option<usize> {
        let nodes = self.model.nodes.len();
        let pending = self.pending.len();
        self.mount_node(path, node, mount).ok()?;
        if self.model.nodes.len() == nodes {
            return None;
        }
        self.model.mount_points.retain(|m| m.node < nodes);
        self.model.graphs.retain(|(n, _)| *n < nodes);
        self.model.crew_sockets.retain(|c| c.node < nodes);
        self.pending.truncate(pending);
        Some(nodes)
    }

    /// Records `wreck` as the wreck model of the gun mount added last.
    pub(crate) fn set_last_wreck(&mut self, wreck: usize) {
        if let Some(t) = self.model.turrets.last_mut() {
            t.wreck = Some(wreck);
        }
    }
}
