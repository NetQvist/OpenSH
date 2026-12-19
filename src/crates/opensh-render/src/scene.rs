//! Engine-neutral, GPU-agnostic scene description (`documentation/rendering/frame.md`, "Scene
//! API").
//!
//! Everything here is plain CPU data in the engine frame: right-handed, +Y up,
//! metres, counter-clockwise front faces. Texture coordinates have (0, 0) at the top-left
//! texel of the image (rows stored top to bottom). The renderer knows nothing about the
//! original game's conventions; `opensh-assets` converts into these types.

use glam::{Mat4, Vec2, Vec3, Vec4};
use thiserror::Error;

use crate::bounds::Aabb;
use crate::mipmap::AlphaUse;
use crate::sky::SkyDesc;

/// Invalid CPU-side input (mesh, texture, material or instance).
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SceneError {
    /// A per-vertex attribute has a different length than `positions`.
    #[error("mesh {label:?}: attribute {attribute} has {len} entries, expected {expected}")]
    AttributeLength {
        /// Mesh label.
        label: String,
        /// Attribute name (`normals`, `uv0`, `uv1`).
        attribute: &'static str,
        /// Entries found.
        len: usize,
        /// Entries expected (vertex count).
        expected: usize,
    },
    /// The index count is not a multiple of three (triangle lists only).
    #[error("mesh {label:?}: {count} indices is not a multiple of 3")]
    IndexCount {
        /// Mesh label.
        label: String,
        /// Index count.
        count: usize,
    },
    /// An index points past the vertex array.
    #[error("mesh {label:?}: index {index} at position {at} out of range ({vertices} vertices)")]
    IndexOutOfRange {
        /// Mesh label.
        label: String,
        /// The bad index value.
        index: u32,
        /// Position in the index array.
        at: usize,
        /// Vertex count.
        vertices: usize,
    },
    /// The mesh has no triangles.
    #[error("mesh {label:?}: empty")]
    EmptyMesh {
        /// Mesh label.
        label: String,
    },
    /// A position or normal is NaN or infinite.
    #[error("mesh {label:?}: non-finite value in {attribute} at vertex {vertex}")]
    NonFinite {
        /// Mesh label.
        label: String,
        /// Attribute name.
        attribute: &'static str,
        /// Vertex index.
        vertex: usize,
    },
    /// Texture pixel buffer does not match `width * height * 4`, or a dimension is zero or
    /// too large.
    #[error("texture {label:?}: {width}x{height} with {len} bytes is invalid")]
    TextureSize {
        /// Texture label.
        label: String,
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// Bytes provided.
        len: usize,
    },
    /// A scene-local index (mesh, material or texture) is out of range.
    #[error("{what} index {index} out of range ({count} available)")]
    BadIndex {
        /// Which list (`mesh`, `material`, `texture`).
        what: &'static str,
        /// The bad index.
        index: usize,
        /// Length of the list.
        count: usize,
    },
}

/// Triangle-list mesh with one vertex stream per attribute (engine frame).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshData {
    /// Debug label.
    pub label: String,
    /// Vertex positions in metres (object space).
    pub positions: Vec<Vec3>,
    /// Unit vertex normals (object space).
    pub normals: Vec<Vec3>,
    /// Texture coordinates for the base-colour texture; (0, 0) is the image's top-left.
    pub uv0: Vec<Vec2>,
    /// Optional second channel, used by light maps. When absent, `uv0` is used.
    pub uv1: Option<Vec<Vec2>>,
    /// Triangle list, counter-clockwise front faces.
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Number of vertices.
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Checks attribute lengths, index range and finiteness.
    pub fn validate(&self) -> Result<(), SceneError> {
        let n = self.positions.len();
        let label = || self.label.clone();
        let check_len = |attribute, len| {
            if len == n {
                Ok(())
            } else {
                Err(SceneError::AttributeLength {
                    label: label(),
                    attribute,
                    len,
                    expected: n,
                })
            }
        };
        check_len("normals", self.normals.len())?;
        check_len("uv0", self.uv0.len())?;
        if let Some(uv1) = &self.uv1 {
            check_len("uv1", uv1.len())?;
        }
        if self.indices.is_empty() {
            return Err(SceneError::EmptyMesh { label: label() });
        }
        if !self.indices.len().is_multiple_of(3) {
            return Err(SceneError::IndexCount {
                label: label(),
                count: self.indices.len(),
            });
        }
        if let Some((at, &index)) = self
            .indices
            .iter()
            .enumerate()
            .find(|&(_, &i)| i as usize >= n)
        {
            return Err(SceneError::IndexOutOfRange {
                label: label(),
                index,
                at,
                vertices: n,
            });
        }
        for (attribute, values) in [("positions", &self.positions), ("normals", &self.normals)] {
            if let Some(vertex) = values.iter().position(|v| !v.is_finite()) {
                return Err(SceneError::NonFinite {
                    label: label(),
                    attribute,
                    vertex,
                });
            }
        }
        Ok(())
    }

    /// Object-space bounding box (empty box for a mesh without vertices).
    pub fn bounds(&self) -> Aabb {
        Aabb::from_points(self.positions.iter().copied())
    }
}

/// How texel values are interpreted (`opensh_gfx::ColorSpace`).
pub use opensh_gfx::ColorSpace;

/// RGBA8 texture image, rows top to bottom. Mipmaps are generated on upload.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextureData {
    /// Debug label.
    pub label: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, first row at the top.
    pub pixels: Vec<u8>,
    /// Interpretation of the RGB channels (alpha is always linear).
    pub color_space: ColorSpace,
}

/// Largest accepted texture edge in pixels.
pub const MAX_TEXTURE_SIZE: u32 = 8192;

impl TextureData {
    /// Checks dimensions and buffer length.
    pub fn validate(&self) -> Result<(), SceneError> {
        let ok = self.width > 0
            && self.height > 0
            && self.width <= MAX_TEXTURE_SIZE
            && self.height <= MAX_TEXTURE_SIZE
            && self.pixels.len() == self.width as usize * self.height as usize * 4;
        if ok {
            Ok(())
        } else {
            Err(SceneError::TextureSize {
                label: self.label.clone(),
                width: self.width,
                height: self.height,
                len: self.pixels.len(),
            })
        }
    }
}

/// Sampler address mode for a texture binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AddressMode {
    /// Tile.
    #[default]
    Repeat,
    /// Clamp to the edge texel.
    ClampToEdge,
}

/// A texture used by a material, with its sampler address mode. `T` is a scene-local index
/// (`usize`, in [`SceneDesc`]) or an uploaded [`crate::TextureHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureRef<T> {
    /// The texture.
    pub texture: T,
    /// Address mode in U and V.
    pub address: AddressMode,
}

impl<T> TextureRef<T> {
    /// A texture with repeat addressing.
    pub fn repeat(texture: T) -> Self {
        Self {
            texture,
            address: AddressMode::Repeat,
        }
    }

    /// A texture with clamp-to-edge addressing.
    pub fn clamp(texture: T) -> Self {
        Self {
            texture,
            address: AddressMode::ClampToEdge,
        }
    }
}

/// How alpha is used.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AlphaMode {
    /// Alpha ignored.
    #[default]
    Opaque,
    /// Cut-out: fragments with alpha below `cutoff` are discarded.
    Mask {
        /// Alpha threshold in 0..=1.
        cutoff: f32,
    },
    /// Alpha blending (v1: premultiplied "over", sorted back to front per instance, no depth
    /// write; no order-independent transparency yet).
    Blend,
}

/// Material description. `T` is the texture reference type (see [`TextureRef`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialDesc<T> {
    /// Debug label.
    pub label: String,
    /// Linear RGBA factor multiplied with the base-colour texture.
    pub base_color_factor: Vec4,
    /// Optional base-colour texture (sampled with `uv0`).
    pub base_color_texture: Option<TextureRef<T>>,
    /// Optional light map, multiplied with the lit result's diffuse part (sampled with
    /// `uv1`).
    pub light_map: Option<TextureRef<T>>,
    /// Linear crew normal map. Shares the secondary texture slot with baked lighting.
    pub crew_normal: Option<TextureRef<T>>,
    /// The animated head uses softer relief than clothing.
    pub crew_face: bool,
    /// Alpha handling.
    pub alpha_mode: AlphaMode,
    /// Perceptual roughness 0..=1.
    pub roughness: f32,
    /// Metalness 0..=1.
    pub metallic: f32,
    /// Render both faces (no back-face culling; back faces get a flipped normal).
    pub double_sided: bool,
    /// Self-lit colour (linear RGB) multiplied by the base colour and added unlit: lamp
    /// glass and light glows. In interior frames it is tinted by
    /// [`crate::InteriorFrame::glow`].
    pub emissive: Vec3,
    /// Flip-book over a sheet of tiles, stepped by the world clock
    /// ([`crate::Renderer::set_material_clock`]; `documentation/rendering/texture-animation.md`).
    pub animation: Option<opensh_assets::TextureAnimation>,
    /// The data's under-water light pattern on this material (`Caustics`; the picture
    /// is [`crate::Renderer::set_caustics_texture`]; `documentation/rendering/under-water/surfaces-and-caustics.md`,
    /// "Caustics").
    pub caustics: Option<opensh_assets::caustics::Caustics>,
    /// Offset of the base texture's UVs (texture widths; a still tile of an atlas: the
    /// cracked gauge glass, `documentation/rendering/state-materials.md`).
    pub uv_offset: Vec2,
    /// The emissive colour is the material's own: not tinted by
    /// [`crate::InteriorFrame::glow`] (an indicator bulb's colour).
    pub emissive_untinted: bool,
    /// The light map is a picture of lit windows (`CityLights`): it is not multiplied onto
    /// the diffuse light but added, glowing as the daylight fades
    /// (`documentation/rendering/state-materials.md`).
    pub city_lights: Option<opensh_assets::statetex::CityLights>,
}

impl<T> Default for MaterialDesc<T> {
    fn default() -> Self {
        Self {
            label: String::new(),
            base_color_factor: Vec4::ONE,
            base_color_texture: None,
            light_map: None,
            crew_normal: None,
            crew_face: false,
            alpha_mode: AlphaMode::Opaque,
            roughness: 0.6,
            metallic: 0.0,
            double_sided: false,
            emissive: Vec3::ZERO,
            animation: None,
            caustics: None,
            uv_offset: Vec2::ZERO,
            emissive_untinted: false,
            city_lights: None,
        }
    }
}

impl<T> MaterialDesc<T> {
    /// Converts the texture references with `f` (e.g. scene index → uploaded handle).
    pub fn try_map_textures<U, E>(
        self,
        mut f: impl FnMut(T) -> Result<U, E>,
    ) -> Result<MaterialDesc<U>, E> {
        let mut map = |r: Option<TextureRef<T>>| -> Result<Option<TextureRef<U>>, E> {
            r.map(|r| {
                Ok(TextureRef {
                    texture: f(r.texture)?,
                    address: r.address,
                })
            })
            .transpose()
        };
        Ok(MaterialDesc {
            base_color_texture: map(self.base_color_texture)?,
            light_map: map(self.light_map)?,
            crew_normal: map(self.crew_normal)?,
            crew_face: self.crew_face,
            label: self.label,
            base_color_factor: self.base_color_factor,
            alpha_mode: self.alpha_mode,
            roughness: self.roughness,
            metallic: self.metallic,
            double_sided: self.double_sided,
            emissive: self.emissive,
            animation: self.animation,
            caustics: self.caustics,
            uv_offset: self.uv_offset,
            emissive_untinted: self.emissive_untinted,
            city_lights: self.city_lights,
        })
    }
}

/// Scene lighting, v1: one directional sun plus a hemispheric ambient term. Values are
/// relative linear-RGB radiometric units (1.0 = "bright white" before exposure); physical
/// units are not used yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    /// Unit direction from the scene towards the sun (engine frame).
    pub direction_to_sun: Vec3,
    /// Sun irradiance colour × intensity (linear RGB).
    pub sun_color: Vec3,
    /// Ambient radiance from above (linear RGB).
    pub sky_color: Vec3,
    /// Ambient radiance from below (linear RGB).
    pub ground_color: Vec3,
    /// What empty pixels show.
    pub background: Background,
    /// Art-directed fill light on outdoor objects: the share of the direct sun's irradiance
    /// (after the clouds) that the ambient on a vertical surface is raised to at least, so a
    /// hull turned away from the sun keeps its paint readable as in the original (0 =
    /// physical only; `documentation/rendering/lighting.md`, "Fill light"). The renderer
    /// turns it into the frame's ambient multiplier ([`crate::weather::object_fill`]).
    pub ambient_fill: f32,
    /// Art-directed share of the direct sun on outdoor objects (1 = physical, the default):
    /// the sun's direct light on models is scaled by it, the sky, the sea and the land keep
    /// the full sun (`documentation/rendering/lighting.md`, "Fill light").
    pub object_sun: f32,
    /// Exposure multiplier applied before tonemapping; with auto-exposure
    /// ([`crate::ExposureSettings`]) a manual adjustment on top of the metered exposure.
    pub exposure: f32,
}

impl Default for Lighting {
    /// A late-morning sun from the upper left behind the default camera.
    fn default() -> Self {
        Self {
            direction_to_sun: Vec3::new(-0.45, 0.75, 0.5).normalize(),
            sun_color: Vec3::new(3.2, 3.0, 2.7),
            sky_color: Vec3::new(0.32, 0.40, 0.52),
            ground_color: Vec3::new(0.12, 0.11, 0.10),
            background: Background::Color(Vec3::new(0.35, 0.45, 0.60)),
            ambient_fill: 0.0,
            object_sun: 1.0,
            exposure: 1.0,
        }
    }
}

/// What the pixels no geometry covers show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Background {
    /// A constant colour (linear RGB, HDR). The cheap path.
    Color(Vec3),
    /// The physically based sky ([`crate::sky`]), lit by the same sun direction.
    Sky(SkyDesc),
}

/// One placed object in a [`SceneDesc`], referencing scene-local indices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceDesc {
    /// Index into [`SceneDesc::meshes`].
    pub mesh: usize,
    /// Index into [`SceneDesc::materials`].
    pub material: usize,
    /// Object → world transform.
    pub transform: Mat4,
}

/// A self-contained, GPU-agnostic scene: resources plus placements. Build it anywhere (no
/// GPU needed), then upload with [`crate::Renderer::upload_scene`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneDesc {
    /// Meshes.
    pub meshes: Vec<MeshData>,
    /// Textures.
    pub textures: Vec<TextureData>,
    /// Materials referencing `textures` by index.
    pub materials: Vec<MaterialDesc<usize>>,
    /// Placed objects.
    pub instances: Vec<InstanceDesc>,
    /// Lighting.
    pub lighting: Lighting,
    /// Per mesh (scene order): whether its upload may be one GPU mesh with equal meshes of
    /// other scenes (equal vertices and triangles; [`crate::Renderer::upload_scene`]). Only
    /// for meshes never rewritten (no `write_mesh`, no morph bound); a missing entry is
    /// `false`.
    pub shared_meshes: Vec<bool>,
}

impl SceneDesc {
    /// Whether mesh `i` may be shared with other scenes ([`Self::shared_meshes`]).
    pub fn mesh_shared(&self, i: usize) -> bool {
        self.shared_meshes.get(i).copied().unwrap_or(false)
    }

    /// Adds a mesh and returns its index.
    pub fn add_mesh(&mut self, mesh: MeshData) -> usize {
        self.meshes.push(mesh);
        self.meshes.len() - 1
    }

    /// Adds a texture and returns its index.
    pub fn add_texture(&mut self, texture: TextureData) -> usize {
        self.textures.push(texture);
        self.textures.len() - 1
    }

    /// Adds a material and returns its index.
    pub fn add_material(&mut self, material: MaterialDesc<usize>) -> usize {
        self.materials.push(material);
        self.materials.len() - 1
    }

    /// Places `mesh` with `material` at `transform`.
    pub fn add_instance(&mut self, mesh: usize, material: usize, transform: Mat4) {
        self.instances.push(InstanceDesc {
            mesh,
            material,
            transform,
        });
    }

    /// What each texture's alpha means, from the materials that use it (decides its mip
    /// filter, [`crate::mipmap::generate_with`]): coverage when a masked or blended
    /// material takes it as base colour, or when no material uses it; otherwise (base
    /// colour of opaque materials only, light maps) the alpha is no coverage — model
    /// textures of opaque materials carry a gloss mask there — and is filtered on its own.
    /// Out-of-range texture references are ignored (see [`SceneDesc::validate`]).
    pub fn texture_alpha_uses(&self) -> Vec<AlphaUse> {
        let mut used = vec![false; self.textures.len()];
        let mut coverage = vec![false; self.textures.len()];
        for m in &self.materials {
            if let Some(r) = &m.base_color_texture
                && let Some(u) = used.get_mut(r.texture)
            {
                *u = true;
                coverage[r.texture] |= m.alpha_mode != AlphaMode::Opaque;
            }
            if let Some(u) = m
                .light_map
                .as_ref()
                .or(m.crew_normal.as_ref())
                .and_then(|r| used.get_mut(r.texture))
            {
                *u = true;
            }
        }
        used.iter()
            .zip(&coverage)
            .map(|(&used, &coverage)| {
                if coverage || !used {
                    AlphaUse::Coverage
                } else {
                    AlphaUse::Independent
                }
            })
            .collect()
    }

    /// Validates every resource and every cross-reference.
    pub fn validate(&self) -> Result<(), SceneError> {
        for m in &self.meshes {
            m.validate()?;
        }
        for t in &self.textures {
            t.validate()?;
        }
        let check = |what, index: usize, count: usize| {
            if index < count {
                Ok(())
            } else {
                Err(SceneError::BadIndex { what, index, count })
            }
        };
        for m in &self.materials {
            for r in [&m.base_color_texture, &m.light_map, &m.crew_normal]
                .into_iter()
                .flatten()
            {
                check("texture", r.texture, self.textures.len())?;
            }
        }
        for i in &self.instances {
            check("mesh", i.mesh, self.meshes.len())?;
            check("material", i.material, self.materials.len())?;
        }
        Ok(())
    }

    /// World-space bounding box of all instances (empty if there are none). Uses the
    /// transformed object-space boxes, so it may be slightly larger than the exact hull.
    pub fn bounds(&self) -> Aabb {
        let mesh_bounds: Vec<Aabb> = self.meshes.iter().map(MeshData::bounds).collect();
        self.instances
            .iter()
            .filter_map(|i| mesh_bounds.get(i.mesh).map(|b| b.transformed(i.transform)))
            .fold(Aabb::EMPTY, Aabb::union)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_alpha_use_follows_the_materials() {
        let tex = |label: &str| TextureData {
            label: label.into(),
            width: 1,
            height: 1,
            pixels: vec![0; 4],
            color_space: ColorSpace::Srgb,
        };
        let mut s = SceneDesc::default();
        let gloss = s.add_texture(tex("hull, gloss in alpha"));
        let cut = s.add_texture(tex("railing, cut-out"));
        let shared = s.add_texture(tex("opaque and masked"));
        let light = s.add_texture(tex("light map"));
        let unused = s.add_texture(tex("unused"));
        let mat = |t: usize, alpha_mode| MaterialDesc {
            base_color_texture: Some(TextureRef::repeat(t)),
            alpha_mode,
            ..MaterialDesc::default()
        };
        s.add_material(MaterialDesc {
            light_map: Some(TextureRef::repeat(light)),
            ..mat(gloss, AlphaMode::Opaque)
        });
        s.add_material(mat(cut, AlphaMode::Mask { cutoff: 0.5 }));
        s.add_material(mat(shared, AlphaMode::Opaque));
        s.add_material(mat(shared, AlphaMode::Blend));
        let uses = s.texture_alpha_uses();
        assert_eq!(uses[gloss], AlphaUse::Independent);
        assert_eq!(uses[cut], AlphaUse::Coverage);
        assert_eq!(uses[shared], AlphaUse::Coverage);
        assert_eq!(uses[light], AlphaUse::Independent);
        assert_eq!(uses[unused], AlphaUse::Coverage);
    }

    fn triangle() -> MeshData {
        MeshData {
            label: "tri".into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uv0: vec![Vec2::ZERO; 3],
            uv1: None,
            indices: vec![0, 1, 2],
        }
    }

    #[test]
    fn valid_mesh_passes() {
        assert_eq!(triangle().validate(), Ok(()));
    }

    #[test]
    fn mesh_errors() {
        let mut m = triangle();
        m.normals.pop();
        assert!(matches!(
            m.validate(),
            Err(SceneError::AttributeLength {
                attribute: "normals",
                ..
            })
        ));
        let mut m = triangle();
        m.indices.push(0);
        assert!(matches!(m.validate(), Err(SceneError::IndexCount { .. })));
        let mut m = triangle();
        m.indices[2] = 3;
        assert!(matches!(
            m.validate(),
            Err(SceneError::IndexOutOfRange {
                index: 3,
                at: 2,
                ..
            })
        ));
        let mut m = triangle();
        m.positions[1].x = f32::NAN;
        assert!(matches!(m.validate(), Err(SceneError::NonFinite { .. })));
        let mut m = triangle();
        m.uv1 = Some(vec![Vec2::ZERO; 2]);
        assert!(matches!(
            m.validate(),
            Err(SceneError::AttributeLength {
                attribute: "uv1",
                ..
            })
        ));
        let mut m = triangle();
        m.indices.clear();
        assert!(matches!(m.validate(), Err(SceneError::EmptyMesh { .. })));
    }

    #[test]
    fn texture_size_checked() {
        let t = TextureData {
            width: 2,
            height: 2,
            pixels: vec![0; 16],
            ..Default::default()
        };
        assert_eq!(t.validate(), Ok(()));
        let bad = TextureData {
            pixels: vec![0; 15],
            ..t.clone()
        };
        assert!(bad.validate().is_err());
        let zero = TextureData {
            width: 0,
            pixels: vec![],
            ..t
        };
        assert!(zero.validate().is_err());
    }

    #[test]
    fn scene_references_checked_and_bounds() {
        let mut s = SceneDesc::default();
        let m = s.add_mesh(triangle());
        let mat = s.add_material(MaterialDesc {
            base_color_texture: Some(TextureRef::repeat(0)),
            ..Default::default()
        });
        s.add_instance(m, mat, Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)));
        assert!(matches!(
            s.validate(),
            Err(SceneError::BadIndex {
                what: "texture",
                ..
            })
        ));
        s.materials[0].base_color_texture = None;
        assert_eq!(s.validate(), Ok(()));
        let b = s.bounds();
        assert_eq!(b.min, Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(b.max, Vec3::new(11.0, 1.0, 0.0));
    }
}
