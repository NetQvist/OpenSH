//! The ground textures with their CPU half done on a worker
//! ([`crate::terrain::PreparedTerrainLook`]).

use super::*;

impl Renderer {
    /// [`Self::set_terrain_look`] with the layers prepared already
    /// ([`TerrainLook::prepare`]): only the GPU writes are left.
    pub fn set_prepared_terrain_look(&mut self, look: &crate::terrain::PreparedTerrainLook) {
        self.terrain
            .set_prepared_look(&self.ctx.device, &self.ctx.queue, look);
    }
}
