//! Adding a node's subtree to a model under construction, and the meshes it needs.

use super::*;

impl ModelBuilder<'_> {
    /// Adds node `id` and its subtree. The root hangs on `parent` with `root_local` (default:
    /// its own transform). Returns the root's node index.
    pub(super) fn add_subtree(
        &mut self,
        scene: &Arc<Scene>,
        path: &str,
        id: ObjectId,
        parent: Option<usize>,
        root_local: Option<Mat4>,
    ) -> Option<usize> {
        let node = scene.node(id)?;
        let local =
            root_local.unwrap_or_else(|| frame::local_transform(node.translation, node.rotation));
        let world = match parent {
            Some(p) => self.worlds[p] * local,
            None => local,
        };
        let name = scene.name(id).unwrap_or("").to_string();
        let index = self.model.nodes.len();
        self.model.nodes.push(ModelNode {
            name: name.clone(),
            parent,
            local,
        });
        self.worlds.push(world);
        self.sources
            .insert((opensh_vfs::normalise(path), id), index);
        for c in scene
            .controllers_of(id)
            .filter(|c| c.class == anim::DRIVER_CLASS)
        {
            if let Some((clip, driver)) = driver_of(c) {
                self.pending.push(PendingClip {
                    path: path.to_string(),
                    name: clip,
                    roots: vec![index],
                    driver: Some(driver),
                });
            }
        }
        if let Some(graph) = scene
            .controllers_of(id)
            .filter(|c| c.class == crate::crew::STATE_CONTROLLER_CLASS)
            .find_map(graph_name)
        {
            self.model.graphs.push((index, graph));
        }
        if let Some(socket) = CrewSocket::from_scene(index, &name, &mut scene.controllers_of(id)) {
            self.model.crew_sockets.push(socket);
        }
        // The visible flag hides the node's own mesh only, not its subtree: ships keep their
        // superstructure under hidden fore/aft hull halves (`notes/formats/dat/unit-assembly.md`, "Assembling a unit").
        let visible = node.visible;
        // Equipment slots (`cfg#…`) are mount points even when they carry a mesh: some mod
        // hulls give the slot node a placeholder mesh (`notes/formats/dat/unit-assembly.md`, "Assembling a unit").
        if node.mesh.is_none() || is_slot_name(&name) {
            self.model.mount_points.push(MountPoint {
                name: name.clone(),
                node: index,
                transform: world,
            });
        }
        if !node.mesh.is_none()
            && visible
            && is_drawable(scene, node, &name)
            && let Some(mesh) = scene.mesh(node.mesh)
        {
            let built = self.mesh_for(scene, path, node, mesh);
            if !built.indices.is_empty() {
                if let Some(base) = self
                    .morph_bases
                    .get(&(opensh_vfs::normalise(path), node.id))
                    .cloned()
                {
                    let key = format!("{}#{:?}", opensh_vfs::normalise(path), node.mesh);
                    let own = self
                        .cache
                        .morph_data(key, || {
                            let track = crate::morph::own_track(scene, node.mesh)?;
                            base.decode_data(&track)
                        })
                        .map(|data| Arc::new(base.with(&name, data)));
                    self.model.morphs.push(crate::morph::PartMorph {
                        node: index,
                        mesh: built.clone(),
                        base,
                        own,
                    });
                }
                self.model.parts.push(Part {
                    name,
                    node: index,
                    transform: world,
                    mesh: built,
                });
            }
        }
        let children: Vec<ObjectId> = scene.children(id).map(|n| n.id).collect();
        for child in children {
            self.add_subtree(scene, path, child, Some(index), None);
        }
        // A node of a gun with a crew manager: the crew figures placed on it; a gun root:
        // its manager.
        if let Some(m) = anim::gun_crew_manager(self, scene, path, id, index) {
            self.model.ext_managers.push(m);
        }
        Some(index)
    }

    pub(super) fn mesh_for(
        &mut self,
        scene: &Scene,
        path: &str,
        node: &Node,
        mesh: &Mesh,
    ) -> Arc<MeshAsset> {
        let key = (opensh_vfs::normalise(path), node.id);
        if let Some(m) = self.meshes.get(&key) {
            return m.clone();
        }
        let mut slots: Vec<usize> = node
            .materials
            .iter()
            .map(|&id| self.material_index(scene, path, id))
            .collect();
        // Light-map UV channel: the channel of the first light map among the node's materials.
        let mut light_channel = node.materials.iter().find_map(|&id| {
            scene
                .texture_maps_of(id)
                .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
                .map(|t| t.channel)
        });
        // A mesh without that UV channel (some mod meshes, a few stock gauge parts;
        // `interior.md`, "Materials") cannot place the light map: sampling the atlas with the
        // base UVs smears unrelated patches over it. Its light-mapped materials take the
        // material's mean baked level instead.
        if let Some(ch) = light_channel
            && !mesh.uv_channels.iter().any(|c| u32::from(c.channel) == ch)
        {
            light_channel = None;
            for (slot, &id) in slots.iter_mut().zip(&node.materials) {
                *slot = self.unmapped_material(scene, id, *slot);
            }
        }
        // Faces whose material index is past the node's list take the listed material at
        // the index modulo the list's length ([`wrap_slots`], applied below; one material:
        // that one). Only a node without materials draws its faces in the neutral grey
        // (`notes/formats/dat/unit-assembly.md`, "Face material indices out of range").
        let fallback = match slots.first() {
            Some(&first) => first,
            None => self.fallback_material(),
        };
        // A node with an `AnimatedTexture` draws its materials as animated variants, when
        // its mesh's UVs lie on one tile (a whole picture is not shifted; `texanim`).
        let animation = scene
            .controllers_of(node.id)
            .find_map(TextureAnimation::from_controller)
            .filter(|a| a.steps_on_mesh(mesh, light_channel));
        let (slots, fallback) = match animation {
            Some(a) => {
                let slots: Vec<usize> = slots
                    .iter()
                    .map(|&i| self.animated_material(i, a))
                    .collect();
                // The neutral grey of a node without materials stays still.
                let fallback = slots.first().copied().unwrap_or(fallback);
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        // A node with `CityLightsR` (OAE's city blocks) lights the windows of its
        // light-mapped materials.
        let city = scene
            .controllers_of(node.id)
            .find_map(crate::statetex::CityLights::from_controller);
        let (slots, fallback) = match city {
            Some(c) => {
                let slots: Vec<usize> = slots.iter().map(|&i| self.city_material(i, c)).collect();
                let fallback = slots.first().copied().unwrap_or(fallback);
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        // A node with `Caustics` shows the under-water light on its materials.
        let caustics = scene
            .controllers_of(node.id)
            .find_map(crate::caustics::Caustics::from_controller);
        let (slots, fallback) = match caustics {
            Some(c) => {
                let slots: Vec<usize> =
                    slots.iter().map(|&i| self.caustic_material(i, c)).collect();
                let fallback = slots.first().copied().unwrap_or(fallback);
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        let slots = wrap_slots(&slots, mesh);
        let mut built = build_mesh(mesh, &slots, fallback, light_channel);
        // An emblem slot without an emblem: its faces are not drawn (the slot's material
        // and its variants: they keep its name).
        if self.bare_emblem_slot {
            let materials = &self.model.materials;
            built.submeshes.retain(|s| {
                materials
                    .get(s.material)
                    .is_none_or(|m| !(m.base_texture.is_none() && is_emblem_slot(&m.name)))
            });
        }
        let built = Arc::new(built);
        // A morphing mesh (`MeshAnimation`, `SynchroMesh`) keeps what its tracks decode
        // against.
        if scene
            .controllers_of(node.id)
            .any(|c| crate::morph::is_morph_class(&c.class))
            && let Some(base) = crate::morph::MorphBase::new(mesh, &slots, fallback, light_channel)
        {
            self.morph_bases.insert(key.clone(), Arc::new(base));
        }
        self.meshes.insert(key, built.clone());
        built
    }
}

/// The node's material slots `slots` for every face material index its mesh uses: an index
/// past the list takes the listed material at the index modulo the list's length (a node
/// with one material: that one, at any index). Without materials the list stays empty and
/// every face takes the neutral grey.
pub(super) fn wrap_slots(slots: &[usize], mesh: &Mesh) -> Vec<usize> {
    let used = mesh
        .faces
        .iter()
        .map(|f| usize::from(f.material) + 1)
        .max()
        .unwrap_or(0);
    if slots.is_empty() || used <= slots.len() {
        return slots.to_vec();
    }
    (0..used).map(|i| slots[i % slots.len()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::scene::Face;

    /// A mesh of one triangle per face material index in `materials`.
    fn faces(materials: &[u8]) -> Mesh {
        Mesh {
            id: ObjectId(1),
            unknown8: 0,
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            faces: materials
                .iter()
                .map(|&material| Face {
                    positions: [0, 2, 1],
                    uvs: [0, 0, 0],
                    material,
                })
                .collect(),
            uvs: vec![[0.0, 0.0]],
            uv_channels: vec![],
            normals: None,
        }
    }

    #[test]
    fn an_index_past_the_list_wraps_round_it() {
        // Three materials, a face at index 4: the second (4 mod 3 = 1).
        let mesh = faces(&[0, 4]);
        let slots = wrap_slots(&[10, 11, 12], &mesh);
        assert_eq!(slots, [10, 11, 12, 10, 11]);
        let built = build_mesh(&mesh, &slots, 99, None);
        let drawn: Vec<usize> = built.submeshes.iter().map(|s| s.material).collect();
        assert_eq!(drawn, [10, 11], "no face in the neutral grey");
    }

    #[test]
    fn one_material_takes_every_index_and_none_stays_grey() {
        let mesh = faces(&[0, 1, 255]);
        let slots = wrap_slots(&[7], &mesh);
        assert!(slots.len() == 256 && slots.iter().all(|&s| s == 7));
        // Indices within the list keep it as it is.
        assert_eq!(wrap_slots(&[3, 4, 5], &faces(&[0, 2])), [3, 4, 5]);
        // A node without materials: the fallback (grey) draws its faces.
        let empty = wrap_slots(&[], &mesh);
        assert!(empty.is_empty());
        assert_eq!(build_mesh(&mesh, &empty, 9, None).submeshes[0].material, 9);
    }
}
