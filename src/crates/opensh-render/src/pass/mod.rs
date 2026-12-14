//! The frame's render passes (`documentation/rendering/frame.md`, "Frame and passes"). Each pass
//! owns its bind-group layouts and pipelines and records itself from a [`PassContext`].

/// `frame.wgsl` and `weather.wgsl` followed by shader files in order (WGSL has no
/// includes).
macro_rules! with_frame {
    ($($file:literal),+) => {
        concat!(
            include_str!("../../shaders/frame.wgsl"),
            "\n",
            include_str!("../../shaders/weather.wgsl"),
            $("\n", include_str!(concat!("../../shaders/", $file))),+
        )
    };
}

pub(crate) mod bloom;
pub(crate) mod compose;
pub(crate) mod effects;
pub(crate) mod exposure;
pub(crate) mod forward;
pub(crate) mod ocean;
pub(crate) mod precip;
pub(crate) mod reflection;
pub(crate) mod shadow;
pub(crate) mod taa;
pub(crate) mod terrain;
pub(crate) mod tonemap;
pub(crate) mod ui2d;
pub(crate) mod ui2d_mips;
pub(crate) mod velocity;

use crate::batch::Batch;
use crate::handle::Slots;
use crate::renderer::{MaterialKind, MeshKind};
use crate::resources::{GpuMaterial, GpuMesh};
use crate::targets::FrameTargets;

/// HDR scene colour format.
pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// An HDR window surface's format: linear scRGB (1 = 80 nits; `WindowSurface::set_hdr`).
pub(crate) const HDR_OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Depth format (reverse-Z, `Greater`).
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Shadow map format (orthographic, standard depth: 0 nearest the sun, `Less`).
pub(crate) const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// What every pass may read while recording one frame.
#[derive(Debug)]
pub(crate) struct PassContext<'a> {
    pub targets: &'a FrameTargets,
    /// The view's draws.
    pub batches: &'a [Batch],
    /// Each shadow cascade's caster draws (culled against its volume).
    pub shadow_batches: &'a [Vec<Batch>],
    pub meshes: &'a Slots<MeshKind, GpuMesh>,
    pub materials: &'a Slots<MaterialKind, GpuMaterial>,
    pub instances: &'a wgpu::Buffer,
    pub frame_bind_group: &'a wgpu::BindGroup,
}

/// `true` for `*Srgb` formats (the hardware encodes on write).
pub(crate) fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format.remove_srgb_suffix() != format
}

pub(super) fn uniform_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(super) fn texture_entry(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub(super) fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
