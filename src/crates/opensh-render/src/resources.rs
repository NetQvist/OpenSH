//! GPU-side resources owned by the renderer: uploaded meshes, textures and materials, and
//! the sky's look-up tables.

use wgpu::util::DeviceExt;

use crate::batch::PassKind;
use crate::context::GpuContext;

pub(crate) use crate::mesh_pool::GpuMesh;

#[derive(Debug)]
pub(crate) struct GpuTexture {
    pub view: wgpu::TextureView,
}

/// What makes two uploaded textures the same: their pixels (a hash), size, colour space and
/// the mip filter their alpha asks for. Scenes built apart (a unit and the room it is seen
/// from, the crews of the rooms and the deck) often bring the same image; it is uploaded once
/// (`documentation/architecture.md`, "Memory").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TextureKey {
    hash: u64,
    width: u32,
    height: u32,
    color_space: crate::scene::ColorSpace,
    alpha: crate::mipmap::AlphaUse,
}

impl TextureKey {
    /// The key of `t` uploaded with mips filtered for `alpha`.
    pub fn of(t: &crate::scene::TextureData, alpha: crate::mipmap::AlphaUse) -> Self {
        use std::hash::Hasher;
        let mut h = std::hash::DefaultHasher::new();
        h.write(&t.pixels);
        Self {
            hash: h.finish(),
            width: t.width,
            height: t.height,
            color_space: t.color_space,
            alpha,
        }
    }
}

/// The uploaded textures, each image once: adding one with the key of a texture still held
/// returns that texture's handle with one more reference, and removing a handle drops one
/// reference (the texture goes with the last; materials keep their views alive anyway).
#[derive(Debug, Default)]
pub(crate) struct TextureTable {
    slots: crate::handle::Slots<crate::renderer::TextureKind, SharedTexture>,
    by_key: std::collections::HashMap<TextureKey, crate::renderer::TextureHandle>,
}

#[derive(Debug)]
struct SharedTexture {
    texture: GpuTexture,
    key: Option<TextureKey>,
    refs: u32,
}

impl TextureTable {
    /// The handle of the texture held under `key`, with one more reference.
    pub fn share(&mut self, key: &TextureKey) -> Option<crate::renderer::TextureHandle> {
        let h = *self.by_key.get(key)?;
        let shared = self.slots.get_mut(h)?;
        shared.refs += 1;
        Some(h)
    }

    /// Stores a new texture (shared by later adds of the same `key`).
    pub fn insert(
        &mut self,
        texture: GpuTexture,
        key: Option<TextureKey>,
    ) -> crate::renderer::TextureHandle {
        let h = self.slots.insert(SharedTexture {
            texture,
            key,
            refs: 1,
        });
        if let Some(k) = key {
            self.by_key.insert(k, h);
        }
        h
    }

    /// The texture, if the handle is live.
    pub fn get(&self, h: crate::renderer::TextureHandle) -> Option<&GpuTexture> {
        self.slots.get(h).map(|s| &s.texture)
    }

    /// Drops one reference; `false` for a stale handle.
    pub fn remove(&mut self, h: crate::renderer::TextureHandle) -> bool {
        let Some(shared) = self.slots.get_mut(h) else {
            return false;
        };
        if shared.refs > 1 {
            shared.refs -= 1;
            return true;
        }
        if let Some(gone) = self.slots.remove(h)
            && let Some(k) = gone.key
        {
            self.by_key.remove(&k);
        }
        true
    }

    /// Distinct textures held.
    pub fn len(&self) -> usize {
        self.slots.len()
    }
}

/// What makes two uploaded meshes the same: their interleaved vertices and indices (a
/// hash over the bytes) and their counts. Units built apart bring the same equipment's
/// meshes (a gun or a mast on many classes, `documentation/rendering/frame.md`, "Shared
/// geometry"); a mesh the scene marks shared ([`crate::SceneDesc::shared_meshes`]) is
/// uploaded once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MeshKey {
    hash: u64,
    vertices: u32,
    indices: u32,
}

impl MeshKey {
    pub fn of(vertices: &[crate::gpu::Vertex], indices: &[u32]) -> Self {
        use std::hash::Hasher;
        let mut h = std::hash::DefaultHasher::new();
        h.write(bytemuck::cast_slice(vertices));
        h.write(bytemuck::cast_slice(indices));
        Self {
            hash: h.finish(),
            vertices: vertices.len() as u32,
            indices: indices.len() as u32,
        }
    }
}

/// The meshes uploaded as shared ([`MeshKey`]): adding one with the key of a mesh still
/// held returns that mesh's handle with one more reference; the mesh is freed with its
/// last reference. Meshes not shared are not here.
#[derive(Debug, Default)]
pub(crate) struct MeshShares {
    by_key: std::collections::HashMap<MeshKey, crate::renderer::MeshHandle>,
    refs: std::collections::HashMap<crate::renderer::MeshHandle, (MeshKey, u32)>,
}

impl MeshShares {
    /// The handle of the mesh held under `key`, with one more reference.
    pub fn share(&mut self, key: &MeshKey) -> Option<crate::renderer::MeshHandle> {
        let h = *self.by_key.get(key)?;
        self.refs.get_mut(&h)?.1 += 1;
        Some(h)
    }

    /// Records a new shared mesh.
    pub fn insert(&mut self, key: MeshKey, h: crate::renderer::MeshHandle) {
        self.by_key.insert(key, h);
        self.refs.insert(h, (key, 1));
    }

    /// Whether `h` is a shared mesh (never rewritten or morphed).
    pub fn contains(&self, h: crate::renderer::MeshHandle) -> bool {
        self.refs.contains_key(&h)
    }

    /// Drops one reference of a shared mesh: `true` when others still hold it (the mesh
    /// stays); `false` when it was the last or `h` is not shared (free it).
    pub fn release(&mut self, h: crate::renderer::MeshHandle) -> bool {
        let Some((key, refs)) = self.refs.get_mut(&h) else {
            return false;
        };
        if *refs > 1 {
            *refs -= 1;
            return true;
        }
        let key = *key;
        self.refs.remove(&h);
        self.by_key.remove(&key);
        false
    }
}

#[derive(Debug)]
pub(crate) struct GpuMaterial {
    pub bind_group: wgpu::BindGroup,
    pub pass: PassKind,
    pub double_sided: bool,
    /// What the bind group reads, kept to rebuild it with new samplers (anisotropy).
    pub uniforms: wgpu::Buffer,
    /// Base colour and light map textures with their address modes.
    pub textures: [(wgpu::TextureView, crate::scene::AddressMode); 2],
}

/// The sky's look-up tables on the GPU (built once on the CPU, `sky::luts`).
#[derive(Debug)]
pub(crate) struct SkyLuts {
    pub transmittance: wgpu::TextureView,
    pub multi_scattering: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

impl SkyLuts {
    pub fn new(ctx: &GpuContext) -> Self {
        let luts = crate::sky::luts();
        let upload = |label: &str, lut: &crate::sky::Lut| {
            ctx.device
                .create_texture_with_data(
                    &ctx.queue,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width: lut.width,
                            height: lut.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba16Float,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &lut.to_rgba16f(),
                )
                .create_view(&Default::default())
        };
        Self {
            transmittance: upload("sky transmittance", &luts.transmittance),
            multi_scattering: upload("sky multiple scattering", &luts.multi_scattering),
            sampler: ctx.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("sky lut"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}
