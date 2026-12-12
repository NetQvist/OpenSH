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
    /// Interleaved vertices and object-space bounds per mesh.
    pub(crate) vertices: Vec<(Vec<Vertex>, Aabb)>,
    pub(crate) bounds: Aabb,
    // Progress.
    pub(crate) textures: Vec<TextureHandle>,
    pub(crate) meshes: Vec<MeshHandle>,
    pub(crate) materials: Vec<MaterialHandle>,
}

impl SceneUpload {
    /// Validates `desc` and does the CPU work of the upload (the expensive part for
    /// texture-heavy scenes). Sums over [`SceneUpload::total_items`] steps remain for the GPU.
    pub fn prepare(desc: SceneDesc) -> Result<Self, SceneError> {
        desc.validate()?;
        let mips = desc
            .textures
            .iter()
            .zip(desc.texture_alpha_uses())
            .map(|(t, alpha)| {
                mipmap::generate_with(t.width, t.height, &t.pixels, t.color_space, alpha)
            })
            .collect();
        let vertices = desc
            .meshes
            .iter()
            .map(|m| (interleave(m), m.bounds()))
            .collect();
        let bounds = desc.bounds();
        Ok(Self {
            desc,
            mips,
            vertices,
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
