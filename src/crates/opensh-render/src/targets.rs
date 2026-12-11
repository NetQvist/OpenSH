//! The size-dependent transient render targets of a frame.

use crate::pass::{DEPTH_FORMAT, HDR_FORMAT};

/// Size-dependent render targets.
#[derive(Debug)]
pub(crate) struct FrameTargets {
    pub width: u32,
    pub height: u32,
    pub hdr_msaa: Option<wgpu::TextureView>,
    pub hdr: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// Bloom mip chain; `None` when bloom is off.
    pub bloom: Option<BloomChain>,
    /// Auto-exposure input (the resolved HDR image); `None` without compute shaders.
    pub exposure_bind_group: Option<wgpu::BindGroup>,
    pub tonemap_bind_group: wgpu::BindGroup,
}

/// The bloom chain of one output size.
#[derive(Debug)]
pub(crate) struct BloomChain {
    /// One view per level (level 0 is half the output size).
    pub views: Vec<wgpu::TextureView>,
    /// Source bind groups: 0 = the resolved HDR image, k = level k − 1.
    pub sources: Vec<wgpu::BindGroup>,
}

impl FrameTargets {
    /// Creates the targets for a `width`×`height` output. `bloom` builds the chain from the
    /// resolved HDR view when `levels > 0`; `exposure` builds the auto-exposure bind group
    /// from the HDR view; `tonemap_bind_group` builds the final bind group from the HDR view
    /// and the chain's level 0.
    pub fn new(
        device: &wgpu::Device,
        (width, height): (u32, u32),
        samples: u32,
        levels: u32,
        bloom: impl FnOnce(&wgpu::TextureView) -> BloomChain,
        exposure: impl FnOnce(&wgpu::TextureView) -> Option<wgpu::BindGroup>,
        tonemap_bind_group: impl FnOnce(
            &wgpu::TextureView,
            Option<&wgpu::TextureView>,
        ) -> wgpu::BindGroup,
    ) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let make = |label, format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let hdr = make(
            "hdr",
            HDR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let hdr_msaa = (samples > 1).then(|| {
            make(
                "hdr msaa",
                HDR_FORMAT,
                samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        // Also sampled by the effects pass (soft particles).
        let depth = make(
            "depth",
            DEPTH_FORMAT,
            samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let bloom = (levels > 0).then(|| bloom(&hdr));
        let exposure_bind_group = exposure(&hdr);
        let tonemap_bind_group = tonemap_bind_group(&hdr, bloom.as_ref().map(|b| &b.views[0]));
        Self {
            width,
            height,
            hdr_msaa,
            hdr,
            depth,
            bloom,
            exposure_bind_group,
            tonemap_bind_group,
        }
    }
}
