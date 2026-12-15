//! Adapter from engine assets (`opensh-assets`, layer 2) to the renderer's engine-neutral
//! [`SceneDesc`]. The renderer core never depends on asset types; only this module does.
//!
//! Each submesh of a part becomes its own [`MeshData`] (vertices compacted to the ones it
//! uses), because a draw instance has one material. Meshes and textures shared between
//! parts (`Arc` identity) are converted once.
//!
//! A room's or a unit's data stores repeated pieces (the hanging food, cans, valve wheels;
//! a hull's fittings) as meshes of their own with the same vertices;
//! [`SceneImporter::sharing_geometry`] also converts those once (by content), so their
//! draws become one instanced draw, and marks them shared with equal meshes of other
//! scenes ([`SceneDesc::shared_meshes`]: the same equipment on many classes is uploaded
//! once). Meshes something rewrites (morphs, posed crew) are kept apart
//! ([`SceneImporter::keep_own`], [`SceneImporter::add_mesh_unshared`])
//! (`documentation/rendering/frame.md`, "Shared geometry").
//!
//! [`SceneImporter::add_model`] returns a [`ModelInstances`] map (part → scene instances), so a
//! caller can move parts later (animation) by rewriting instance transforms of the uploaded
//! scene, without uploading meshes again.
//!
//! [`CrewInstances`] does the same for crew figures (`opensh_assets::crew`): every figure's
//! parts become instances, its body and face meshes of its own; each frame the figures'
//! instances get their transforms and the posed body and face are written into those
//! meshes ([`crate::Renderer::write_mesh`]).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use glam::Mat4;
use glam::Vec3;
use opensh_assets::crew::{CrewFigure, CrewSet, FaceState};
use opensh_assets::{AlphaMode as AssetAlpha, MaterialAsset, MeshAsset, Model, TextureAsset};

use crate::renderer::{DrawInstance, MeshHandle, Renderer};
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
    /// With [`Self::sharing_geometry`]: the content hash of the scene meshes added by
    /// [`Self::add_model`] → those meshes.
    by_content: Option<HashMap<u64, Vec<usize>>>,
    /// Mesh assets converted on their own, never shared ([`Self::keep_own`]).
    own: std::collections::HashSet<*const MeshAsset>,
    /// Scene meshes shared by content (in `by_content`): shared with other scenes too.
    shared: Vec<usize>,
}

impl SceneImporter {
    /// An empty importer (default lighting).
    pub fn new() -> Self {
        Self::default()
    }

    /// An importer that also converts meshes with the same content once (equal vertices
    /// and triangles under different mesh assets), so their draws are instanced, and marks
    /// them shared with other scenes ([`SceneDesc::shared_meshes`]). Meshes written after
    /// the upload must be kept apart: [`Self::keep_own`] (morphs) or
    /// [`Self::add_mesh_unshared`] (posed crew).
    pub fn sharing_geometry() -> Self {
        Self {
            by_content: Some(HashMap::new()),
            ..Self::default()
        }
    }

    /// Adds every part of `model` placed at `world`; returns where its parts went.
    pub fn add_model(&mut self, model: &Model, world: Mat4) -> ModelInstances {
        // Materials are per model (indices into model.materials).
        let materials: Vec<usize> = model.materials.iter().map(|m| self.material(m)).collect();
        let mut parts = Vec::with_capacity(model.parts.len());
        for part in &model.parts {
            let first = self.scene.instances.len();
            for (i, sub) in part.mesh.submeshes.iter().enumerate() {
                let Some(&material) = materials.get(sub.material) else {
                    tracing::warn!(
                        part = %part.name,
                        submesh = i,
                        material = sub.material,
                        materials = materials.len(),
                        "submesh references a missing material; skipped"
                    );
                    continue;
                };
                let Some(mesh) = self.submesh(&part.mesh, i, &part.name) else {
                    continue;
                };
                self.scene
                    .add_instance(mesh, material, world * part.transform);
            }
            parts.push(first..self.scene.instances.len());
        }
        ModelInstances { world, parts }
    }

    /// Converts `mesh` (by [`Self::add_model`] and the like) into scene meshes of its own,
    /// not shared by content in the scene or with other scenes: a mesh the morph pass
    /// writes. Call before adding the model.
    pub fn keep_own(&mut self, mesh: &Arc<MeshAsset>) {
        self.own.insert(Arc::as_ptr(mesh));
    }

    /// Number of scene materials added so far.
    pub fn material_count(&self) -> usize {
        self.scene.materials.len()
    }

    /// The finished scene.
    pub fn finish(mut self) -> SceneDesc {
        if !self.shared.is_empty() {
            let mut shared = vec![false; self.scene.meshes.len()];
            for i in self.shared {
                shared[i] = true;
            }
            self.scene.shared_meshes = shared;
        }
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
            animation: m.animation,
            caustics: m.caustics,
            uv_offset: m.uv_offset,
            emissive_untinted: m.emissive_untinted,
            city_lights: m.city_lights,
            ..MaterialDesc::default()
        })
    }

    /// Adds a mesh without an instance (one scene mesh per submesh, each shared mesh
    /// converted once); returns the scene mesh index of each submesh.
    pub fn add_mesh_asset(&mut self, mesh: &Arc<MeshAsset>, label: &str) -> Vec<usize> {
        (0..mesh.submeshes.len())
            .filter_map(|i| self.submesh(mesh, i, label))
            .collect()
    }

    /// Adds a mesh of its own (never shared, so it can be rewritten): per submesh that
    /// has triangles, (submesh index, scene mesh index).
    pub fn add_mesh_unshared(&mut self, mesh: &MeshAsset, label: &str) -> Vec<(usize, usize)> {
        (0..mesh.submeshes.len())
            .filter_map(|i| {
                let data = submesh_data(mesh, i, label)?;
                Some((i, self.scene.add_mesh(data)))
            })
            .collect()
    }

    /// The scene mesh that submesh `index` of `mesh` became (shared meshes only, as
    /// [`Self::add_model`] adds them); `None` when it was not added.
    pub fn scene_mesh(&self, mesh: &Arc<MeshAsset>, index: usize) -> Option<usize> {
        self.meshes.get(&(Arc::as_ptr(mesh), index)).copied()
    }

    fn submesh(&mut self, mesh: &Arc<MeshAsset>, index: usize, label: &str) -> Option<usize> {
        let key = (Arc::as_ptr(mesh), index);
        if let Some(&i) = self.meshes.get(&key) {
            return Some(i);
        }
        let out = submesh_data(mesh, index, label)?;
        let by_content = match &mut self.by_content {
            Some(b) if !self.own.contains(&key.0) => Some(b),
            _ => None,
        };
        let i = match by_content {
            Some(by_content) => {
                let same = by_content.entry(content_hash(&out)).or_default();
                let found = same
                    .iter()
                    .copied()
                    .find(|&j| same_geometry(&self.scene.meshes[j], &out));
                found.unwrap_or_else(|| {
                    let j = self.scene.add_mesh(out);
                    same.push(j);
                    self.shared.push(j);
                    j
                })
            }
            None => self.scene.add_mesh(out),
        };
        self.meshes.insert(key, i);
        Some(i)
    }
}

/// A hash of a mesh's vertices and triangles (not its label).
fn content_hash(m: &MeshData) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let floats = m
        .positions
        .iter()
        .chain(&m.normals)
        .flat_map(|v| v.to_array())
        .chain(
            m.uv0
                .iter()
                .chain(m.uv1.iter().flatten())
                .flat_map(|v| v.to_array()),
        );
    for f in floats {
        f.to_bits().hash(&mut h);
    }
    m.uv1.is_some().hash(&mut h);
    m.indices.hash(&mut h);
    h.finish()
}

/// Equal vertices (bit for bit) and triangles.
fn same_geometry(a: &MeshData, b: &MeshData) -> bool {
    let bits = |v: &[glam::Vec3], w: &[glam::Vec3]| {
        v.len() == w.len()
            && v.iter()
                .zip(w)
                .all(|(x, y)| x.to_array().map(f32::to_bits) == y.to_array().map(f32::to_bits))
    };
    let bits2 = |v: &[glam::Vec2], w: &[glam::Vec2]| {
        v.len() == w.len()
            && v.iter()
                .zip(w)
                .all(|(x, y)| x.to_array().map(f32::to_bits) == y.to_array().map(f32::to_bits))
    };
    a.indices == b.indices
        && bits(&a.positions, &b.positions)
        && bits(&a.normals, &b.normals)
        && bits2(&a.uv0, &b.uv0)
        && match (&a.uv1, &b.uv1) {
            (None, None) => true,
            (Some(x), Some(y)) => bits2(x, y),
            _ => false,
        }
}

/// The vertices and triangles of submesh `index` of `mesh`, compacted to the vertices it
/// uses (vertex order: first use); `None` without triangles.
pub fn submesh_data(mesh: &MeshAsset, index: usize, label: &str) -> Option<MeshData> {
    submesh_parts(mesh, index, label).map(|(_, data)| data)
}

/// [`submesh_data`] with its vertex order: per compacted vertex its vertex in `mesh`.
fn submesh_parts(mesh: &MeshAsset, index: usize, label: &str) -> Option<(Vec<u32>, MeshData)> {
    let sub = *mesh.submeshes.get(index)?;
    let first = (sub.first_index as usize).min(mesh.indices.len());
    let end = (sub.first_index as usize)
        .saturating_add(sub.index_count as usize)
        .min(mesh.indices.len());
    let range = first..end;
    if range.len() != sub.index_count as usize {
        tracing::warn!(
            label,
            index,
            "submesh index range exceeds the index buffer; clipped"
        );
    }
    let vertex_count = mesh
        .positions
        .len()
        .min(mesh.normals.len())
        .min(mesh.uv0.len())
        .min(mesh.uv1.as_ref().map_or(usize::MAX, Vec::len));
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut order = Vec::new();
    let mut out = MeshData {
        label: format!("{label}#{index}"),
        positions: Vec::new(),
        normals: Vec::new(),
        uv0: Vec::new(),
        uv1: mesh.uv1.as_ref().map(|_| Vec::new()),
        indices: Vec::with_capacity(range.len()),
    };
    for tri in mesh.indices[range].chunks_exact(3) {
        if tri.iter().any(|&v| v as usize >= vertex_count) {
            tracing::warn!(
                label,
                index,
                "triangle references a missing vertex; dropped"
            );
            continue;
        }
        for &v in tri {
            let next = out.positions.len() as u32;
            let new = *remap.entry(v).or_insert_with(|| {
                order.push(v);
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
    }
    if out.indices.is_empty() {
        return None;
    }
    Some((order, out))
}

/// The GPU frames of a vertex morph ([`crate::Renderer::add_morph`]): per frame the
/// quantisation and per stored position the packed position and octahedron normal.
pub fn morph_desc(data: &opensh_assets::morph::MorphData) -> crate::MorphDesc {
    let positions = data.frames.first().map_or(0, |f| f.positions.len());
    let mut words = Vec::with_capacity(data.frames.len() * positions * 2);
    let mut headers = Vec::with_capacity(data.frames.len());
    for f in &data.frames {
        let (o, st) = (f.offset, f.step);
        headers.push([o.x, o.y, o.z, 0.0, st.x, st.y, st.z, 0.0]);
        for (p, n) in f.positions.iter().zip(&f.normals) {
            words.push(u32::from(p[0]) | (u32::from(p[1]) << 16));
            let code = u32::from(n[0] as u8) | (u32::from(n[1] as u8) << 8);
            words.push(u32::from(p[2]) | (code << 16));
        }
    }
    crate::MorphDesc {
        positions: positions as u32,
        headers,
        words,
        bounds: crate::bounds::Aabb::new(data.bounds.0, data.bounds.1),
    }
}

/// The vertex map of submesh `index` of a morphing mesh: per vertex of its scene mesh (the
/// order [`submesh_data`] gives) the stored position, through `remap` (built vertex →
/// stored position, `opensh_assets::morph::MeshMorph::remap`). `None` without triangles or
/// when `remap` does not fit the mesh.
pub fn morph_vertex_map(mesh: &MeshAsset, index: usize, remap: &[u32]) -> Option<Vec<u32>> {
    if remap.len() != mesh.positions.len() {
        return None;
    }
    // Compact a copy whose positions are the built vertex indices and read them back.
    let tagged = MeshAsset {
        positions: (0..mesh.positions.len())
            .map(|i| Vec3::new(i as f32, 0.0, 0.0))
            .collect(),
        ..mesh.clone()
    };
    let data = submesh_data(&tagged, index, "morph")?;
    data.positions
        .iter()
        .map(|p| remap.get(p.x as usize).copied())
        .collect()
}

/// Crew figures in an uploaded scene: per figure its parts' instances (scene order) and its
/// own body and face meshes, rewritten as the figure moves. Build with
/// [`CrewInstances::add`] before the upload, [`CrewInstances::bind`] the uploaded meshes,
/// then each frame [`CrewInstances::update`] the instances and [`CrewInstances::flush`] the
/// meshes.
#[derive(Debug, Clone, Default)]
pub struct CrewInstances {
    /// Per figure (in [`CrewSet::figures`] order): where its parts went.
    figures: Vec<ModelInstances>,
    /// Per figure: its animated meshes.
    meshes: Vec<FigureMeshes>,
    /// The vertices of the mesh being written (kept between writes).
    scratch: Vec<crate::gpu::Vertex>,
}

/// A figure's own meshes: the body (posed from the baked clips, blended in cross-fades)
/// and the face (expressions, blinks, mouth).
#[derive(Debug, Clone, Default)]
struct FigureMeshes {
    body: Dynamic,
    face: Dynamic,
    /// Placed (not hidden) at the last update.
    visible: bool,
    /// What was last written: the body pose (clip, frame, fade weight bits, the next
    /// frame and its weight bits between baked frames) and the face.
    body_key: Option<BodyKey>,
    face_key: Option<FaceState>,
}

/// A written body pose: clip, baked frame, fade weight bits, and between baked frames the
/// next frame with its weight bits.
type BodyKey = (usize, usize, u32, Option<(usize, u32)>);

/// One animated mesh: per written submesh (index into the mesh asset's submeshes) its
/// scene mesh and vertex order ([`submesh_parts`]: per scene vertex its vertex in the
/// mesh asset, the same for every pose), and after the upload its handle.
#[derive(Debug, Clone, Default)]
struct Dynamic {
    submeshes: Vec<(usize, usize)>,
    orders: Vec<Vec<u32>>,
    handles: Vec<MeshHandle>,
}

/// A posed mesh's vertex attributes, in the mesh asset's vertex order (the topology,
/// submeshes and uvs of the mesh the [`Dynamic`] was added with).
#[derive(Debug, Clone, Copy)]
struct Posed<'a> {
    positions: &'a [Vec3],
    normals: &'a [Vec3],
    uv0: &'a [glam::Vec2],
    uv1: Option<&'a [glam::Vec2]>,
}

impl<'a> Posed<'a> {
    fn of(mesh: &'a MeshAsset) -> Self {
        Posed {
            positions: &mesh.positions,
            normals: &mesh.normals,
            uv0: &mesh.uv0,
            uv1: mesh.uv1.as_deref(),
        }
    }

    /// The interleaved vertex of mesh vertex `v` (uv1 falls back to uv0, as
    /// `gpu::interleave`); `None` when missing or not finite (`MeshData::validate`).
    fn vertex(&self, v: u32) -> Option<crate::gpu::Vertex> {
        let v = v as usize;
        let (p, n, uv0) = (
            *self.positions.get(v)?,
            *self.normals.get(v)?,
            *self.uv0.get(v)?,
        );
        let uv1 = match self.uv1 {
            Some(uv1) => *uv1.get(v)?,
            None => uv0,
        };
        (p.is_finite() && n.is_finite()).then(|| crate::gpu::Vertex {
            position: p.to_array(),
            normal: n.to_array(),
            uv0: uv0.to_array(),
            uv1: uv1.to_array(),
        })
    }
}

impl Dynamic {
    fn add(importer: &mut SceneImporter, mesh: Option<&MeshAsset>, label: &str) -> Self {
        let mut out = Dynamic::default();
        let Some(m) = mesh else { return out };
        for i in 0..m.submeshes.len() {
            if let Some((order, data)) = submesh_parts(m, i, label) {
                out.submeshes.push((i, importer.scene.add_mesh(data)));
                out.orders.push(order);
            }
        }
        out
    }

    fn bind(&mut self, meshes: &[MeshHandle]) {
        self.handles = self
            .submeshes
            .iter()
            .filter_map(|&(_, i)| meshes.get(i).copied())
            .collect();
        if self.handles.len() != self.submeshes.len() {
            self.handles.clear();
        }
    }

    /// Points a part's instances at these meshes (when the counts agree).
    fn attach(&self, range: Option<&Range<usize>>, instances: &mut [DrawInstance]) {
        let Some(range) = range else { return };
        if self.handles.is_empty() || range.len() != self.handles.len() {
            return;
        }
        for (i, h) in range.clone().zip(&self.handles) {
            if let Some(d) = instances.get_mut(i) {
                d.mesh = *h;
            }
        }
    }

    /// Rewrites the meshes from a posed mesh (same topology as when added): each
    /// submesh's vertices gathered in its kept order into `scratch`, as
    /// [`submesh_data`] and [`Renderer::write_mesh`] would write them, without
    /// compacting the submesh again.
    fn write(
        &self,
        renderer: &mut Renderer,
        mesh: Posed<'_>,
        scratch: &mut Vec<crate::gpu::Vertex>,
        label: &str,
    ) {
        for ((&(sub, _), &h), order) in self.submeshes.iter().zip(&self.handles).zip(&self.orders) {
            let written = mesh
                .gather(order, scratch)
                .is_some_and(|bounds| renderer.write_mesh_vertices(h, scratch, bounds));
            if !written {
                tracing::debug!(label, sub, "crew mesh write refused");
            }
        }
    }
}

impl Posed<'_> {
    /// The vertices of a submesh in its kept order (`order`, [`submesh_parts`]) into
    /// `out`, interleaved, and their bounds; `None` when a vertex is missing or not
    /// finite.
    fn gather(
        &self,
        order: &[u32],
        out: &mut Vec<crate::gpu::Vertex>,
    ) -> Option<crate::bounds::Aabb> {
        out.clear();
        for &v in order {
            out.push(self.vertex(v)?);
        }
        Some(crate::bounds::Aabb::from_points(
            out.iter().map(|v| Vec3::from_array(v.position)),
        ))
    }
}

impl CrewInstances {
    /// Adds every figure of `crew` (its parts as instances, at rest) and its own body and
    /// face meshes (meshes only) to `importer`.
    pub fn add(importer: &mut SceneImporter, crew: &CrewSet) -> Self {
        let figures = crew
            .figures
            .iter()
            .map(|f| importer.add_model(&f.figure.model, Mat4::IDENTITY))
            .collect();
        let meshes = crew
            .figures
            .iter()
            .map(|f| {
                let rest = f
                    .figure
                    .body
                    .and_then(|_| f.clips.iter().find_map(|(c, _)| c.rest.clone()))
                    .map(|r| r.mesh.clone());
                let face = f
                    .figure
                    .face
                    .as_ref()
                    .filter(|_| f.figure.head.is_some())
                    .map(|rig| rig.mesh(&FaceState::default()));
                FigureMeshes {
                    body: Dynamic::add(importer, rest.as_deref(), "crew body"),
                    face: Dynamic::add(importer, face.as_ref(), "crew face"),
                    ..FigureMeshes::default()
                }
            })
            .collect();
        CrewInstances {
            figures,
            meshes,
            scratch: Vec::new(),
        }
    }

    /// Number of scene instances the figures use.
    pub fn instance_count(&self) -> usize {
        self.figures
            .iter()
            .flat_map(|m| m.parts.iter())
            .map(|r| r.len())
            .sum()
    }

    /// Takes the uploaded scene's mesh handles (`UploadedScene::meshes`, scene order).
    pub fn bind(&mut self, meshes: &[MeshHandle]) {
        for m in &mut self.meshes {
            m.body.bind(meshes);
            m.face.bind(meshes);
            m.body_key = None;
            m.face_key = None;
        }
    }

    /// Writes the figures' current poses ([`CrewSet::update`]) into the uploaded instances:
    /// `place` gives a figure's socket in the world (`None`: hidden, the instances are
    /// scaled to nothing); the body and head take the figure's own meshes
    /// ([`CrewInstances::flush`] writes them).
    pub fn update(
        &mut self,
        crew: &CrewSet,
        place: impl Fn(&CrewFigure) -> Option<Mat4>,
        instances: &mut [DrawInstance],
    ) {
        for ((f, map), own) in crew
            .figures
            .iter()
            .zip(&mut self.figures)
            .zip(&mut self.meshes)
        {
            let at = place(f);
            own.visible = at.is_some();
            map.world = at.unwrap_or(Mat4::from_scale(Vec3::ZERO));
            map.update(f.part_transforms(), instances);
            if !own.visible {
                continue;
            }
            if let Some(body) = f.figure.body
                && f.body_pose().is_some()
            {
                own.body.attach(map.parts.get(body), instances);
            }
            if let Some(head) = f.figure.head {
                own.face.attach(map.parts.get(head), instances);
            }
        }
    }

    /// Rewrites the bodies and faces of the visible figures whose pose or face changed
    /// since the last write. Returns the number of meshes written.
    pub fn flush(&mut self, crew: &CrewSet, renderer: &mut Renderer) -> usize {
        let mut written = 0;
        for (f, own) in crew.figures.iter().zip(&mut self.meshes) {
            if !own.visible {
                continue;
            }
            if !own.body.handles.is_empty()
                && let Some(pose) = f.body_pose()
            {
                let w = pose.from.map_or(1.0f32, |(_, w)| w);
                let between = pose.between.map(|(n, b)| (n, b.to_bits()));
                let key = (pose.key.0, pose.key.1, w.to_bits(), between);
                if own.body_key != Some(key)
                    && let Some(rest) = pose.to.0.rest.as_deref()
                    && let Some((positions, normals)) = pose.posed()
                {
                    let posed = Posed {
                        positions: &positions,
                        normals: &normals,
                        ..Posed::of(&rest.mesh)
                    };
                    own.body
                        .write(renderer, posed, &mut self.scratch, "crew body");
                    own.body_key = Some(key);
                    written += own.body.handles.len();
                }
            }
            if !own.face.handles.is_empty()
                && let (Some(rig), Some(state)) = (&f.figure.face, f.face_state())
                && own.face_key.as_ref() != Some(state)
            {
                let mesh = rig.mesh(state);
                own.face
                    .write(renderer, Posed::of(&mesh), &mut self.scratch, "crew face");
                own.face_key = Some(state.clone());
                written += own.face.handles.len();
            }
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3, Vec4};
    use opensh_assets::{Part, Submesh};

    /// A posed mesh written through the kept vertex order gives the vertices and bounds
    /// that compacting it again and interleaving it gives (`submesh_data`, `write_mesh`).
    #[test]
    fn kept_vertex_order_writes_what_compacting_writes() {
        let mesh = MeshAsset {
            positions: (0..6).map(|i| Vec3::new(i as f32, 1.0, -2.0)).collect(),
            normals: vec![Vec3::Y; 6],
            uv0: (0..6).map(|i| Vec2::new(0.1 * i as f32, 0.5)).collect(),
            uv1: Some((0..6).map(|i| Vec2::new(0.5, 0.2 * i as f32)).collect()),
            // Shared and out-of-order vertices, a triangle naming a missing vertex.
            indices: vec![4, 1, 2, 2, 1, 0, 5, 3, 2, 9, 0, 1],
            submeshes: vec![
                Submesh {
                    material: 0,
                    first_index: 0,
                    index_count: 6,
                },
                Submesh {
                    material: 1,
                    first_index: 6,
                    index_count: 6,
                },
            ],
            bounds: (Vec3::ZERO, Vec3::ONE),
        };
        let mut posed = mesh.clone();
        for (i, p) in posed.positions.iter_mut().enumerate() {
            *p += Vec3::new(0.25, -0.5 * i as f32, 3.0);
        }
        for n in &mut posed.normals {
            *n = Vec3::new(0.6, 0.8, 0.0);
        }
        let mut scratch = Vec::new();
        for sub in 0..2 {
            let (order, _) = submesh_parts(&mesh, sub, "t").expect("submesh");
            let bounds = Posed::of(&posed)
                .gather(&order, &mut scratch)
                .expect("gathered");
            let data = submesh_data(&posed, sub, "t").expect("submesh");
            let want = crate::gpu::interleave(&data);
            assert_eq!(
                bytemuck::cast_slice::<_, u8>(&scratch),
                bytemuck::cast_slice::<_, u8>(&want)
            );
            assert_eq!(bounds, data.bounds());
        }
        // A position that is not finite is refused, as `MeshData::validate` refuses it.
        posed.positions[1].x = f32::NAN;
        let (order, _) = submesh_parts(&mesh, 0, "t").expect("submesh");
        assert!(Posed::of(&posed).gather(&order, &mut scratch).is_none());
    }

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

    #[test]
    fn sharing_geometry_converts_equal_meshes_once() {
        let mesh = |x: f32| {
            Arc::new(MeshAsset {
                positions: vec![Vec3::ZERO, Vec3::X * x, Vec3::Y],
                normals: vec![Vec3::Z; 3],
                uv0: vec![Vec2::ZERO; 3],
                uv1: None,
                indices: vec![0, 1, 2],
                submeshes: vec![Submesh {
                    material: 0,
                    first_index: 0,
                    index_count: 3,
                }],
                bounds: (Vec3::ZERO, Vec3::ONE),
            })
        };
        let part = |mesh| Part {
            name: "p".into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh,
        };
        // Two meshes of their own with the same vertices, and a third that differs.
        let model = Model {
            parts: vec![part(mesh(1.0)), part(mesh(1.0)), part(mesh(2.0))],
            materials: vec![MaterialAsset::fallback()],
            ..Model::default()
        };
        let meshes = |mut imp: SceneImporter| {
            imp.add_model(&model, Mat4::IDENTITY);
            let scene = imp.finish();
            let used: Vec<_> = scene.instances.iter().map(|i| i.mesh).collect();
            (scene.meshes.len(), used)
        };
        assert_eq!(meshes(SceneImporter::new()), (3, vec![0, 1, 2]));
        assert_eq!(
            meshes(SceneImporter::sharing_geometry()),
            (2, vec![0, 0, 1])
        );
        // Shared by content: shared with other scenes too; a plain importer shares none.
        let mut imp = SceneImporter::sharing_geometry();
        imp.add_model(&model, Mat4::IDENTITY);
        assert_eq!(imp.finish().shared_meshes, [true, true]);
        let mut imp = SceneImporter::new();
        imp.add_model(&model, Mat4::IDENTITY);
        assert!(imp.finish().shared_meshes.is_empty());
        // A mesh kept apart (a morph writes it) gets a mesh of its own, not shared.
        let mut imp = SceneImporter::sharing_geometry();
        imp.keep_own(&model.parts[1].mesh);
        imp.add_model(&model, Mat4::IDENTITY);
        let scene = imp.finish();
        let used: Vec<_> = scene.instances.iter().map(|i| i.mesh).collect();
        assert_eq!(used, [0, 1, 2]);
        assert_eq!(scene.shared_meshes, [true, false, true]);
    }

    #[test]
    fn bad_submesh_data_is_skipped_not_fatal() {
        let sub = |material, first_index, index_count| Submesh {
            material,
            first_index,
            index_count,
        };
        let mesh = Arc::new(MeshAsset {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Y; 3],
            uv0: vec![Vec2::ZERO; 3],
            uv1: None,
            indices: vec![0, 1, 2, 0, 1, 9],
            submeshes: vec![
                sub(0, 0, 3),   // fine
                sub(5, 0, 3),   // material beyond the model's list
                sub(0, 3, 3),   // vertex 9 does not exist
                sub(0, 3, 300), // range past the index buffer
            ],
            bounds: (Vec3::ZERO, Vec3::ONE),
        });
        let model = Model {
            parts: vec![Part {
                name: "bad".into(),
                node: 0,
                transform: Mat4::IDENTITY,
                mesh,
            }],
            materials: vec![MaterialAsset::fallback()],
            ..Model::default()
        };
        let mut imp = SceneImporter::new();
        let map = imp.add_model(&model, Mat4::IDENTITY);
        let scene = imp.finish();
        assert_eq!(map.parts, vec![0..1]);
        assert_eq!(scene.instances.len(), 1);
        scene.validate().unwrap();
    }
}
