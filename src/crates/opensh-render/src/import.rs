//! Adapter from engine assets (`opensh-assets`, layer 2) to the renderer's engine-neutral
//! [`SceneDesc`]. The renderer core never depends on asset types; only this module does.
//!
//! Each submesh of a part becomes its own [`MeshData`] (vertices compacted to the ones it
//! uses), because a draw instance has one material. Meshes and textures shared between
//! parts (`Arc` identity) are converted once.
//!
//! [`SceneImporter::add_model`] returns a [`ModelInstances`] map (part → scene instances), so a
//! caller can move parts later (animation) by rewriting instance transforms of the uploaded
//! scene, without uploading meshes again.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use glam::Mat4;
use opensh_assets::{AlphaMode as AssetAlpha, MaterialAsset, MeshAsset, Model, TextureAsset};

use crate::renderer::DrawInstance;
use crate::scene::{
    AddressMode, AlphaMode, ColorSpace, InstanceDesc, MaterialDesc, MeshData, SceneDesc,
    TextureData, TextureRef,
};

/// Where one model's parts ended up among a scene's instances (scene order, which
/// [`crate::UploadedScene::instances`] keeps).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelInstances {
    /// The model's placement in the world.
    pub world: Mat4,
    /// Per part (in `Model::parts` order): its instances, one per submesh.
    pub parts: Vec<Range<usize>>,
}

impl ModelInstances {
    /// Writes new part transforms into uploaded draw instances (out-of-range indices are
    /// ignored).
    pub fn update<I: IntoIterator<Item = Mat4>>(
        &self,
        part_transforms: I,
        instances: &mut [DrawInstance],
    ) {
        for (range, t) in self.parts.iter().zip(part_transforms) {
            let world = self.world * t;
            for i in range.clone() {
                if let Some(d) = instances.get_mut(i) {
                    d.transform = world;
                }
            }
        }
    }

    /// Like [`ModelInstances::update`], for a scene description before upload.
    pub fn update_desc<I: IntoIterator<Item = Mat4>>(
        &self,
        part_transforms: I,
        instances: &mut [InstanceDesc],
    ) {
        for (range, t) in self.parts.iter().zip(part_transforms) {
            let world = self.world * t;
            for i in range.clone() {
                if let Some(d) = instances.get_mut(i) {
                    d.transform = world;
                }
            }
        }
    }
}

/// Builds a scene from models placed at world transforms.
#[derive(Debug, Default)]
pub struct SceneImporter {
    scene: SceneDesc,
    textures: HashMap<*const TextureAsset, usize>,
    /// (mesh pointer, submesh index) → scene mesh.
    meshes: HashMap<(*const MeshAsset, usize), usize>,
}

impl SceneImporter {
    /// An empty importer (default lighting).
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds every part of `model` placed at `world`; returns where its parts went.
    pub fn add_model(&mut self, model: &Model, world: Mat4) -> ModelInstances {
        // Materials are per model (indices into model.materials).
        let materials: Vec<usize> = model.materials.iter().map(|m| self.material(m)).collect();
        let mut parts = Vec::with_capacity(model.parts.len());
        for part in &model.parts {
            let first = self.scene.instances.len();
            for (i, sub) in part.mesh.submeshes.iter().enumerate() {
                let mesh = self.submesh(&part.mesh, i, &part.name);
                let material = materials[sub.material];
                self.scene
                    .add_instance(mesh, material, world * part.transform);
            }
            parts.push(first..self.scene.instances.len());
        }
        ModelInstances { world, parts }
    }

    /// The finished scene.
    pub fn finish(self) -> SceneDesc {
        self.scene
    }

    fn texture(&mut self, t: &Arc<TextureAsset>) -> usize {
        let key = Arc::as_ptr(t);
        if let Some(&i) = self.textures.get(&key) {
            return i;
        }
        let i = self.scene.add_texture(TextureData {
            label: t.name.clone(),
            width: t.width,
            height: t.height,
            pixels: t.rgba.clone(),
            color_space: ColorSpace::Srgb,
        });
        self.textures.insert(key, i);
        i
    }

    fn material(&mut self, m: &MaterialAsset) -> usize {
        let address = if m.clamp {
            AddressMode::ClampToEdge
        } else {
            AddressMode::Repeat
        };
        let base_color_texture = m.base_texture.as_ref().map(|t| TextureRef {
            texture: self.texture(t),
            address,
        });
        let light_map = m.light_map.as_ref().map(|t| TextureRef {
            texture: self.texture(t),
            address: AddressMode::Repeat,
        });
        let alpha_mode = match m.alpha {
            AssetAlpha::Opaque => AlphaMode::Opaque,
            AssetAlpha::Mask(cutoff) => AlphaMode::Mask { cutoff },
            AssetAlpha::Blend => AlphaMode::Blend,
        };
        self.scene.add_material(MaterialDesc {
            label: m.name.clone(),
            base_color_factor: m.base_color,
            base_color_texture,
            light_map,
            // Cut-out geometry (foliage, nets, propeller discs) is single-layer: show both sides.
            double_sided: matches!(alpha_mode, AlphaMode::Mask { .. }),
            alpha_mode,
            emissive: m.emissive,
            ..MaterialDesc::default()
        })
    }

    fn submesh(&mut self, mesh: &Arc<MeshAsset>, index: usize, label: &str) -> usize {
        let key = (Arc::as_ptr(mesh), index);
        if let Some(&i) = self.meshes.get(&key) {
            return i;
        }
        let sub = mesh.submeshes[index];
        let range = sub.first_index as usize..(sub.first_index + sub.index_count) as usize;
        let mut remap: HashMap<u32, u32> = HashMap::new();
        let mut out = MeshData {
            label: format!("{label}#{index}"),
            positions: Vec::new(),
            normals: Vec::new(),
            uv0: Vec::new(),
            uv1: mesh.uv1.as_ref().map(|_| Vec::new()),
            indices: Vec::with_capacity(range.len()),
        };
        for &v in &mesh.indices[range] {
            let next = out.positions.len() as u32;
            let new = *remap.entry(v).or_insert_with(|| {
                let v = v as usize;
                out.positions.push(mesh.positions[v]);
                out.normals.push(mesh.normals[v]);
                out.uv0.push(mesh.uv0[v]);
                if let (Some(dst), Some(src)) = (out.uv1.as_mut(), mesh.uv1.as_ref()) {
                    dst.push(src[v]);
                }
                next
            });
            out.indices.push(new);
        }
        let i = self.scene.add_mesh(out);
        self.meshes.insert(key, i);
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3, Vec4};
    use opensh_assets::{Part, Submesh};

    #[test]
    fn splits_submeshes_and_shares_meshes() {
        let mesh = Arc::new(MeshAsset {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
            normals: vec![Vec3::Y; 4],
            uv0: vec![Vec2::ZERO; 4],
            uv1: None,
            indices: vec![0, 1, 2, 0, 2, 3],
            submeshes: vec![
                Submesh {
                    material: 0,
                    first_index: 0,
                    index_count: 3,
                },
                Submesh {
                    material: 1,
                    first_index: 3,
                    index_count: 3,
                },
            ],
            bounds: (Vec3::ZERO, Vec3::ONE),
        });
        let part = |name: &str| Part {
            name: name.into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh: mesh.clone(),
        };
        let mut grey = MaterialAsset::fallback();
        grey.base_color = Vec4::splat(0.5);
        let model = Model {
            parts: vec![part("a"), part("b")],
            materials: vec![grey.clone(), grey],
            ..Model::default()
        };
        let mut imp = SceneImporter::new();
        let world = Mat4::from_translation(Vec3::X);
        let map = imp.add_model(&model, world);
        let mut scene = imp.finish();
        assert_eq!(map.parts, [0..2, 2..4]);
        // Moving part "b" rewrites only its two instances, with the model's placement.
        let moved = Mat4::from_translation(Vec3::Y);
        map.update_desc([Mat4::IDENTITY, moved], &mut scene.instances);
        assert_eq!(scene.instances[1].transform, world);
        assert_eq!(scene.instances[3].transform, world * moved);
        assert_eq!(
            scene.meshes.len(),
            2,
            "shared mesh converted once per submesh"
        );
        assert_eq!(scene.instances.len(), 4);
        assert_eq!(scene.meshes[1].indices, [0, 1, 2]);
        assert_eq!(scene.meshes[1].positions, [Vec3::ZERO, Vec3::Y, Vec3::Z]);
        scene.validate().unwrap();
    }
}
