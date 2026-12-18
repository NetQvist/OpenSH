//! The volumetric clouds' tiling noise volumes (`shaders/cloud_noise.wgsl`): made once on
//! the GPU by compute, before the first march.

/// Edge of the base noise volume and of the detail noise volume (texels).
pub(super) const BASE_NOISE_SIZE: u32 = 128;
pub(super) const DETAIL_NOISE_SIZE: u32 = 32;

/// The compute pipelines (base, detail) and their group.
pub(super) type NoiseWork = (
    wgpu::ComputePipeline,
    wgpu::ComputePipeline,
    wgpu::BindGroup,
);

/// Records the compute work that fills the volumes.
pub(super) fn record(encoder: &mut wgpu::CommandEncoder, (base, detail, group): &NoiseWork) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("cloud noise"),
        timestamp_writes: None,
    });
    pass.set_bind_group(0, group, &[]);
    pass.set_pipeline(base);
    let n = BASE_NOISE_SIZE.div_ceil(4);
    pass.dispatch_workgroups(n, n, n);
    pass.set_pipeline(detail);
    let n = DETAIL_NOISE_SIZE.div_ceil(4);
    pass.dispatch_workgroups(n, n, n);
}

/// The compute pipelines and group that fill the noise volumes.
pub(super) fn noise_work(
    device: &wgpu::Device,
    base: &wgpu::TextureView,
    detail: &wgpu::TextureView,
) -> NoiseWork {
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: wgpu::TextureFormat::Rgba8Unorm,
            view_dimension: wgpu::TextureViewDimension::D3,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cloud noise"),
        entries: &[storage(0), storage(1)],
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloud_noise.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/cloud_noise.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cloud noise"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let make = |entry| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud noise"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cloud noise"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(base),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(detail),
            },
        ],
    });
    (make("cs_base"), make("cs_detail"), group)
}

/// The base and detail noise volumes' views (filled by the noise work).
pub(super) fn noise_volumes(device: &wgpu::Device) -> (wgpu::TextureView, wgpu::TextureView) {
    let volume = |label, size| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let base = volume("cloud noise base", BASE_NOISE_SIZE).create_view(&Default::default());
    let detail = volume("cloud noise detail", DETAIL_NOISE_SIZE).create_view(&Default::default());
    (base, detail)
}
