//! Incremental scene upload: the CPU half ([`SceneUpload::prepare`], callable on a worker
//! thread, no GPU needed) and the progress state that
//! [`crate::Renderer::step_scene_upload`] advances within a time budget.

use std::time::Duration;

use crate::bounds::Aabb;
use crate::gpu::{Vertex, interleave};
use crate::mipmap::{self, MipLevel};
use crate::renderer::{MaterialHandle, MeshHandle, TextureHandle};
use crate::scene::{SceneDesc, SceneError};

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
    use crate::scene::{ColorSpace, TextureData};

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
