//! GPU-side resources owned by the renderer: uploaded meshes, textures and materials, and
//! the sky's look-up tables.

use wgpu::util::DeviceExt;

use crate::batch::PassKind;
use crate::bounds::Aabb;
use crate::context::GpuContext;

#[derive(Debug)]
pub(crate) struct GpuMesh {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Object-space bounds (for the shadow casters' extent).
    pub bounds: Aabb,
}

#[derive(Debug)]
pub(crate) struct GpuTexture {
    pub view: wgpu::TextureView,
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
