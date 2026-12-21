//! The frame's render passes (`documentation/rendering/frame.md`, "Frame and passes"). Each pass
//! owns its bind-group layouts and pipelines and records itself from a [`PassContext`].

/// `common.wgsl` (the helpers several shaders share) followed by shader files in order (WGSL
/// has no includes). For stand-alone shaders without the frame bindings; `with_frame!` already
/// carries `common.wgsl`, so a shader never gets it twice.
macro_rules! with_common {
    ($($file:literal),+) => {
        concat!(
            include_str!("../../shaders/common.wgsl"),
            $("\n", include_str!(concat!("../../shaders/", $file))),+
        )
    };
}

/// `common.wgsl`, `frame.wgsl` and `weather.wgsl` followed by shader files in order.
macro_rules! with_frame {
    ($($file:literal),+) => {
        concat!(
            include_str!("../../shaders/common.wgsl"),
            "\n",
            include_str!("../../shaders/frame.wgsl"),
            "\n",
            include_str!("../../shaders/weather.wgsl"),
            $("\n", include_str!(concat!("../../shaders/", $file))),+
        )
    };
}

pub(crate) mod bloom;
pub(crate) mod capture;
pub(crate) mod clouds;
pub(crate) mod compose;
mod contact;
pub(crate) mod effects;
pub(crate) mod exposure;
pub(crate) mod forward;
pub(crate) mod glare;
pub(crate) mod ocean;
pub(crate) mod precip;
pub(crate) mod reflection;
pub(crate) mod room_water;
pub(crate) mod shadow;
pub(crate) mod sky_banks;
pub(crate) mod sun_shafts;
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

/// The colour targets of a particle pass (effects, precipitation): premultiplied over the
/// HDR image and, when `reactive` (temporal anti-aliasing), the coverage into the temporal
/// mask's g kept at its largest (the reactive mask, `documentation/rendering/temporal.md`).
pub(super) fn particle_targets(reactive: bool) -> Vec<Option<wgpu::ColorTargetState>> {
    let mut targets = vec![Some(wgpu::ColorTargetState {
        format: HDR_FORMAT,
        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    if reactive {
        let max = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        targets.push(Some(wgpu::ColorTargetState {
            format: crate::temporal::MASK_FORMAT,
            blend: Some(wgpu::BlendState {
                color: max,
                alpha: max,
            }),
            write_mask: wgpu::ColorWrites::GREEN,
        }));
    }
    targets
}

/// A particle pass's colour attachments: the HDR image, and the temporal mask when given.
pub(super) fn particle_attachments<'a>(
    hdr: &'a wgpu::TextureView,
    reactive: Option<&'a wgpu::TextureView>,
) -> Vec<Option<wgpu::RenderPassColorAttachment<'a>>> {
    let load = |view| {
        Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })
    };
    std::iter::once(hdr).chain(reactive).map(load).collect()
}

pub(super) fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
