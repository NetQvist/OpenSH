//! Incremental scene upload: the CPU half ([`SceneUpload::prepare`], callable on a worker
//! thread, no GPU needed) and the progress state that
//! [`crate::Renderer::step_scene_upload`] advances within a time budget; and the checked
//! texture upload ([`upload_texture_guarded`]): out of GPU memory, a texture comes up with
//! fewer mip levels or as a placeholder, with one warning (`documentation/rendering/gpu.md`,
//! "Errors and device loss").

use std::time::Duration;

use crate::bounds::Aabb;
use crate::context::GpuContext;
use crate::gpu::{Vertex, interleave};
use crate::mipmap::{self, MipLevel};
use crate::renderer::{MaterialHandle, MeshHandle, TextureHandle};
use crate::scene::{ColorSpace, SceneDesc, SceneError, TextureData};

/// A scene prepared for budgeted upload. Holds the description plus everything the GPU
/// needs that is pure CPU work (mip chains, interleaved vertices, bounds), so the render
/// thread only copies bytes. `Send`; build it on the worker that builds the scene.
#[derive(Debug)]
pub struct SceneUpload {
    pub(crate) desc: SceneDesc,
    /// Mip levels 1.. per texture.
    pub(crate) mips: Vec<Vec<MipLevel>>,
    /// Per texture: what it is shared under ([`crate::resources::TextureKey`]).
    pub(crate) keys: Vec<crate::resources::TextureKey>,
    /// Interleaved vertices and object-space bounds per mesh.
    pub(crate) vertices: Vec<(Vec<Vertex>, Aabb)>,
    /// Per mesh: what it is shared under between scenes
    /// ([`SceneDesc::shared_meshes`], [`crate::resources::MeshKey`]); `None`: its own.
    pub(crate) mesh_keys: Vec<Option<crate::resources::MeshKey>>,
    pub(crate) bounds: Aabb,
    // Progress.
    pub(crate) textures: Vec<TextureHandle>,
    pub(crate) meshes: Vec<MeshHandle>,
    pub(crate) materials: Vec<MaterialHandle>,
}

/// Texels from which [`mip_chains`] spreads a scene's textures over several threads (below
/// it the threads cost more than they save). *Our choice.*
const PARALLEL_MIP_TEXELS: usize = 2 << 20;

/// The mip chains of `desc`'s textures (levels 1..), in texture order; a texture-heavy
/// scene's on up to all cores, each worker taking the next texture (the chains are the same
/// either way).
fn mip_chains(desc: &SceneDesc, alphas: &[mipmap::AlphaUse]) -> Vec<Vec<MipLevel>> {
    let one = |i: usize| {
        let t = &desc.textures[i];
        mipmap::generate_with(t.width, t.height, &t.pixels, t.color_space, alphas[i])
    };
    let n = desc.textures.len();
    let texels: usize = desc.textures.iter().map(|t| t.pixels.len() / 4).sum();
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(n);
    if threads <= 1 || texels < PARALLEL_MIP_TEXELS {
        return (0..n).map(one).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, Vec<MipLevel>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= n {
                            break out;
                        }
                        out.push((i, one(i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, m)| m).collect()
}

impl SceneUpload {
    /// Validates `desc` and does the CPU work of the upload (the expensive part for
    /// texture-heavy scenes). Sums over [`SceneUpload::total_items`] steps remain for the GPU.
    pub fn prepare(desc: SceneDesc) -> Result<Self, SceneError> {
        desc.validate()?;
        let alphas = desc.texture_alpha_uses();
        let mips = mip_chains(&desc, &alphas);
        let keys = desc
            .textures
            .iter()
            .zip(alphas)
            .map(|(t, alpha)| crate::resources::TextureKey::of(t, alpha))
            .collect();
        let vertices: Vec<(Vec<Vertex>, Aabb)> = desc
            .meshes
            .iter()
            .map(|m| (interleave(m), m.bounds()))
            .collect();
        let mesh_keys = vertices
            .iter()
            .zip(&desc.meshes)
            .enumerate()
            .map(|(i, ((v, _), m))| {
                desc.mesh_shared(i)
                    .then(|| crate::resources::MeshKey::of(v, &m.indices))
            })
            .collect();
        let bounds = desc.bounds();
        Ok(Self {
            desc,
            mips,
            keys,
            vertices,
            mesh_keys,
            bounds,
            textures: Vec::new(),
            meshes: Vec::new(),
            materials: Vec::new(),
        })
    }

    /// Number of resources (textures, meshes, materials) the upload creates.
    pub fn total_items(&self) -> usize {
        self.desc.textures.len() + self.desc.meshes.len() + self.desc.materials.len()
    }

    /// Resources uploaded so far.
    pub fn done_items(&self) -> usize {
        self.textures.len() + self.meshes.len() + self.materials.len()
    }

    /// Whether every resource is uploaded (the next step returns the scene).
    pub fn is_complete(&self) -> bool {
        self.done_items() == self.total_items()
    }

    /// Fraction uploaded, 0 to 1 (1 for an empty scene).
    pub fn progress(&self) -> f32 {
        match self.total_items() {
            0 => 1.0,
            n => self.done_items() as f32 / n as f32,
        }
    }
}

/// How a checked texture allocation ended ([`upload_texture_guarded`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Allocated {
    /// The whole mip chain.
    Full,
    /// Without this many of the largest levels (the next level is the base).
    Lowered(u32),
    /// Not even the smallest level fitted: the placeholder stands in.
    Placeholder,
}

/// Tries a texture of `levels` mip levels, the full chain first, then without the largest
/// level, the next and so on down to the smallest alone; `alloc` gets the levels dropped and
/// returns `None` when the GPU is out of memory. The first allocation that succeeds, or
/// `None` and [`Allocated::Placeholder`].
pub(crate) fn allocate_lowering<T>(
    levels: u32,
    mut alloc: impl FnMut(u32) -> Option<T>,
) -> (Option<T>, Allocated) {
    for dropped in 0..levels.max(1) {
        if let Some(t) = alloc(dropped) {
            let how = match dropped {
                0 => Allocated::Full,
                n => Allocated::Lowered(n),
            };
            return (Some(t), how);
        }
    }
    (None, Allocated::Placeholder)
}

/// The one warning for a texture that did not get its whole chain; `None` when it did.
pub(crate) fn allocation_warning(
    label: &str,
    width: u32,
    height: u32,
    how: Allocated,
) -> Option<String> {
    match how {
        Allocated::Full => None,
        Allocated::Lowered(n) => Some(format!(
            "out of GPU memory: texture {label:?} ({width}x{height}) loaded at {}x{}",
            (width >> n).max(1),
            (height >> n).max(1)
        )),
        Allocated::Placeholder => Some(format!(
            "out of GPU memory: texture {label:?} ({width}x{height}) replaced by a placeholder"
        )),
    }
}

/// Uploads a texture with its mip levels 1.. (`mips`), the allocation checked for running
/// out of GPU memory: on failure with fewer levels ([`allocate_lowering`]), else as
/// [`GpuContext::placeholder`], with one warning; never a panic.
pub(crate) fn upload_texture_guarded(
    ctx: &GpuContext,
    t: &TextureData,
    mips: &[MipLevel],
) -> wgpu::TextureView {
    upload_texture_checked(ctx, t, mips).0
}

/// [`upload_texture_guarded`], also returning how the allocation ended.
pub(crate) fn upload_texture_checked(
    ctx: &GpuContext,
    t: &TextureData,
    mips: &[MipLevel],
) -> (wgpu::TextureView, Allocated) {
    let format = match t.color_space {
        ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    // Level 0 is the texture itself, level i the chain's mip i.
    let level = |i: u32| -> (u32, u32, &[u8]) {
        match i.checked_sub(1).and_then(|m| mips.get(m as usize)) {
            Some(m) => (m.width, m.height, &m.pixels),
            None => (t.width, t.height, &t.pixels),
        }
    };
    // Only the levels there are pixels for (a full chain normally).
    let levels = mipmap::mip_count(t.width, t.height).min(mips.len() as u32 + 1);
    let (texture, mut how) = allocate_lowering(levels, |dropped| {
        let (width, height, _) = level(dropped);
        try_create_texture(
            ctx,
            &wgpu::TextureDescriptor {
                label: Some(&t.label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels - dropped,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
        )
    });
    let view = texture.and_then(|texture| {
        let dropped = match how {
            Allocated::Lowered(n) => n,
            _ => 0,
        };
        let written = write_levels(ctx, &texture, (dropped..levels).map(level));
        written.then(|| texture.create_view(&wgpu::TextureViewDescriptor::default()))
    });
    let view = view.unwrap_or_else(|| {
        how = Allocated::Placeholder;
        ctx.placeholder(t.color_space)
    });
    if let Some(w) = allocation_warning(&t.label, t.width, t.height, how) {
        tracing::warn!("{w}");
    }
    (view, how)
}

/// Creates a texture inside an out-of-memory error scope; `None` when the GPU had no
/// memory for it (or a test injected the failure, `GpuHealth::inject_out_of_memory`).
fn try_create_texture(
    ctx: &GpuContext,
    desc: &wgpu::TextureDescriptor<'_>,
) -> Option<wgpu::Texture> {
    if ctx.health.take_injected_failure() {
        return None;
    }
    let scope = ctx.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let texture = ctx.device.create_texture(desc);
    match crate::context::block_on(scope.pop()) {
        None => Some(texture),
        Some(_) => {
            texture.destroy();
            None
        }
    }
}

/// Writes the levels `(width, height, pixels)` into `texture` from its level 0, inside an
/// out-of-memory error scope (the writes stage their bytes in GPU-visible memory); `false`
/// when that memory ran out.
fn write_levels<'a>(
    ctx: &GpuContext,
    texture: &wgpu::Texture,
    levels: impl Iterator<Item = (u32, u32, &'a [u8])>,
) -> bool {
    let scope = ctx.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    for (i, (width, height, data)) in levels.enumerate() {
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: i as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
    crate::context::block_on(scope.pop()).is_none()
}

/// What one [`crate::Renderer::step_scene_upload`] call did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UploadStep {
    /// Resources created by this step.
    pub items: usize,
    /// Wall time the step took.
    pub elapsed: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_allocation_failure_gives_a_placeholder_and_one_warning() {
        let mut tries = Vec::new();
        let (got, how) = allocate_lowering(5, |dropped| {
            tries.push(dropped);
            None::<()>
        });
        assert_eq!((got, how), (None, Allocated::Placeholder));
        // Every smaller chain was tried once, down to the smallest level alone.
        assert_eq!(tries, [0, 1, 2, 3, 4]);
        let warnings: Vec<String> = allocation_warning("hull", 16, 8, how).into_iter().collect();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("placeholder"), "{warnings:?}");
    }

    #[test]
    fn allocation_failure_retries_with_a_lower_mip_level() {
        let (got, how) = allocate_lowering(5, |dropped| (dropped >= 2).then_some(dropped));
        assert_eq!((got, how), (Some(2), Allocated::Lowered(2)));
        let w = allocation_warning("hull", 16, 8, how).expect("one warning");
        assert!(w.ends_with("loaded at 4x2"), "{w}");
        let (got, how) = allocate_lowering(5, Some);
        assert_eq!((got, how), (Some(0), Allocated::Full));
        assert_eq!(allocation_warning("hull", 16, 8, how), None);
        // A texture of one level still gets its one try.
        assert_eq!(allocate_lowering(0, Some).1, Allocated::Full);
    }

    /// The checked upload on a GPU, the failures injected: a lower level, then the
    /// placeholder; no panic.
    #[test]
    fn gpu_allocation_failure_is_caught() {
        let ctx = match GpuContext::new(crate::ContextOptions::default()) {
            Ok(c) => c,
            Err(crate::RenderError::NoAdapter(why)) => {
                eprintln!("skipping GPU test: {why}");
                return;
            }
            Err(e) => panic!("context setup failed: {e}"),
        };
        let t = TextureData {
            label: "checked".into(),
            width: 8,
            height: 4,
            pixels: vec![200; 8 * 4 * 4],
            color_space: ColorSpace::Srgb,
        };
        let mips = mipmap::generate_with(
            t.width,
            t.height,
            &t.pixels,
            t.color_space,
            mipmap::AlphaUse::Coverage,
        );
        let scope = ctx.device.push_error_scope(wgpu::ErrorFilter::Validation);
        assert_eq!(upload_texture_checked(&ctx, &t, &mips).1, Allocated::Full);
        ctx.health.inject_out_of_memory(2);
        assert_eq!(
            upload_texture_checked(&ctx, &t, &mips).1,
            Allocated::Lowered(2)
        );
        ctx.health.inject_out_of_memory(u32::MAX);
        assert_eq!(
            upload_texture_checked(&ctx, &t, &mips).1,
            Allocated::Placeholder
        );
        let error = crate::context::block_on(scope.pop());
        assert!(error.is_none(), "{error:?}");
        assert_eq!(ctx.health.errors(), 0);
    }

    #[test]
    fn mip_chains_on_threads_match_one_by_one() {
        // Five 1024² textures: over the threshold, so the chains are made on threads.
        let textures: Vec<TextureData> = (0..5u32)
            .map(|k| TextureData {
                label: format!("t{k}"),
                width: 1024,
                height: 1024,
                pixels: (0..1024 * 1024 * 4u32)
                    .map(|i| (i.wrapping_mul(2_654_435_761).wrapping_add(k) >> 13) as u8)
                    .collect(),
                color_space: if k % 2 == 0 {
                    ColorSpace::Srgb
                } else {
                    ColorSpace::Linear
                },
            })
            .collect();
        let desc = SceneDesc {
            textures,
            ..SceneDesc::default()
        };
        let alphas = desc.texture_alpha_uses();
        let serial: Vec<Vec<MipLevel>> = desc
            .textures
            .iter()
            .zip(&alphas)
            .map(|(t, &a)| mipmap::generate_with(t.width, t.height, &t.pixels, t.color_space, a))
            .collect();
        assert_eq!(mip_chains(&desc, &alphas), serial);
    }
}
