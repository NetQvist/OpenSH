//! Adding scene files, nodes and mounts to a model under construction.

use super::*;

impl ModelBuilder<'_> {
    /// Reads and decodes the textures the materials of the scene file at `path` name (base
    /// textures and light maps) on up to all cores ahead of [`Self::add_file`], which then
    /// finds them decoded: for a file with many large textures (a boat's room). Hold the
    /// result until the model is built. Nothing with [`Self::set_geometry_only`].
    pub fn prefetch_textures(&mut self, path: &str) -> Result<Vec<Arc<TextureAsset>>, AssetError> {
        if self.geometry_only {
            return Ok(Vec::new());
        }
        let scene = self.scene(path)?;
        let mut ids: Vec<ObjectId> = scene
            .nodes
            .iter()
            .flat_map(|n| n.materials.iter().copied())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let request = |t| texture_request(&scene, path, t);
        let mut requests = Vec::new();
        for id in ids {
            let Some(m) = scene.material(id) else {
                continue;
            };
            if let Some(t) = m.texture.as_ref().filter(|t| !t.name.trim().is_empty()) {
                requests.push(request(t));
            }
            if let Some(map) = scene
                .texture_maps_of(id)
                .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            {
                requests.push(request(&map.texture));
            }
        }
        Ok(self.cache.textures.prefetch(self.vfs, &requests))
    }

    /// Adds every root of a scene file, each with its own transform under `base`.
    pub fn add_file(&mut self, path: &str, base: Mat4) -> Result<(), AssetError> {
        if self.host.is_none() {
            self.host = Some(opensh_vfs::normalise(path));
        }
        self.add_roots(path, |_, local| (None, base * local))
    }

    /// Adds every root of a scene file hanging on mount point `mount` (index into
    /// [`ModelBuilder::mount_points`]), its own transform **replaced** by the mount point's
    /// (mounting a `data/objects/...` link, `notes/formats/dat/unit-assembly.md` "Assembling a unit").
    pub fn mount_file(&mut self, path: &str, mount: usize) -> Result<(), AssetError> {
        let parent = self.mount_node_index(mount);
        self.add_roots(path, |_, _| (parent, Mat4::IDENTITY))
    }

    /// Adds the subtree of node `node` of a scene file on mount point `mount`, the root's own
    /// transform replaced by the mount point's (mounting a library object).
    pub fn mount_node(
        &mut self,
        path: &str,
        node: ObjectId,
        mount: usize,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        let parent = self.mount_node_index(mount);
        self.add_subtree(&scene, path, node, parent, Some(Mat4::IDENTITY));
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file as a root with the local transform
    /// `local` (a library object on its own: a pennant).
    pub fn add_node(&mut self, path: &str, node: ObjectId, local: Mat4) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        self.add_subtree(&scene, path, node, None, Some(local));
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file under model node `parent` with the
    /// local transform `local` (a placement, record type 11, of a library node).
    pub(crate) fn place_node(
        &mut self,
        path: &str,
        node: ObjectId,
        parent: usize,
        local: Mat4,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        // Placed crew figures name their bump maps (`_B` files) as `selfillu` maps, as the
        // crew kit's do (`crew::kit`): no light maps.
        self.no_bump_light_maps = true;
        self.add_subtree(&scene, path, node, Some(parent), Some(local));
        self.no_bump_light_maps = false;
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file under model node `parent`, its root
    /// at `local` from the parent (deck cargo on its node, `unit` module).
    pub(crate) fn hang_node(
        &mut self,
        path: &str,
        node: ObjectId,
        parent: usize,
        local: Mat4,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        self.add_subtree(&scene, path, node, Some(parent), Some(local));
        Ok(())
    }

    pub(super) fn mount_node_index(&self, mount: usize) -> Option<usize> {
        let node = self.model.mount_points.get(mount).map(|m| m.node);
        if node.is_none() {
            tracing::warn!("mount point {mount} does not exist; mounting at the model origin");
        }
        node
    }

    /// Adds all roots of a file; `place(node, local)` gives the root's parent and local
    /// transform. Clips of the file that no `ExtAnimCtl` names are bound over these roots.
    pub(super) fn add_roots(
        &mut self,
        path: &str,
        place: impl Fn(&Node, Mat4) -> (Option<usize>, Mat4),
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        let roots: Vec<ObjectId> = scene.roots().map(|n| n.id).collect();
        let mut added = Vec::new();
        for id in roots {
            let Some(node) = scene.node(id) else { continue };
            let (parent, local) = place(
                node,
                frame::local_transform(node.translation, node.rotation),
            );
            if let Some(i) = self.add_subtree(&scene, path, id, parent, Some(local)) {
                added.push(i);
            }
        }
        self.bind_free_clips(&scene, path, added)
    }

    /// Queues the clips of `scene` that no `ExtAnimCtl` of the file names, over `roots`.
    pub(super) fn bind_free_clips(
        &mut self,
        scene: &Scene,
        path: &str,
        roots: Vec<usize>,
    ) -> Result<(), AssetError> {
        if roots.is_empty()
            || !scene
                .controllers
                .iter()
                .any(|c| c.class == controllers::ANIMATION_OBJECT_CLASS)
        {
            return Ok(());
        }
        let named: Vec<String> = scene
            .controllers
            .iter()
            .filter(|c| c.class == anim::DRIVER_CLASS)
            .filter_map(|c| driver_of(c).map(|(name, _)| name.to_lowercase()))
            .collect();
        let clips = self.cache.clips(self.vfs, path)?;
        for clip in clips
            .iter()
            .filter(|c| !named.contains(&c.name.to_lowercase()))
        {
            self.pending.push(PendingClip {
                path: path.to_string(),
                name: clip.name.clone(),
                roots: roots.clone(),
                driver: None,
            });
        }
        Ok(())
    }
}
