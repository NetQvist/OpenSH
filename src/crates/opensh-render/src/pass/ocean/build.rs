use super::*;

impl OceanPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame_layout: &wgpu::BindGroupLayout,
        reflection_layout: &wgpu::BindGroupLayout,
        banks_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let texels = if device
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE)
        {
            OceanTexels::F32
        } else {
            OceanTexels::F16
        };
        let layout = bind_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ocean.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SOURCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(&layout),
                Some(reflection_layout),
                Some(banks_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = ocean_pipeline(device, &pipeline_layout, &module, samples);
        let motion_layouts = motion_layouts(device, frame_layout, &layout);
        let foam_history = foam_history::FoamHistory::new(device, &module);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ocean uniforms"),
            size: std::mem::size_of::<OceanUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ocean"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let wake_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wakes"),
            size: std::mem::size_of::<WakeUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let procedural = procedural_foam();
        let foam_stats = foam_frame_stats(std::slice::from_ref(&procedural));
        let foam = upload_foam(device, queue, &[procedural]);
        let (hull_map, hull_map_view) = hull_map_texture(device);
        let hull_map_builder = HullMapBuilder::new(device, &hull_map);
        let hull_map_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hull map"),
            size: std::mem::size_of::<crate::hullwater::HullMapPlacement>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &hull_map_uniforms,
            0,
            bytemuck::bytes_of(&crate::hullwater::HullMapPlacement::default()),
        );
        Self {
            layout,
            pipeline_layout,
            module,
            pipeline,
            uniforms,
            sampler,
            texels,
            set_pool: Default::default(),
            staging: Default::default(),
            settings: OceanSettings::default(),
            whitecap: Default::default(),
            mesh: None,
            textures: None,
            blend_pipeline: BlendPipeline::new(device, texels),
            state: None,
            blend: None,
            foam_scratch: Vec::new(),
            wake_buffer,
            wakes_written: false,
            foam_written: None,
            foam,
            foam_layers: WakeFoamLayers::default(),
            foam_stats,
            look: WaterLook::default(),
            body_scale: None,
            sea_scale: std::sync::Arc::default(),
            hull_map_builder,
            hull_map_view,
            hull_map_uniforms,
            hull_map_written: false,
            foam_history,
            lingering: true,
            linger_sources: Vec::new(),
            motion: SeaMotion {
                layouts: motion_layouts,
                pipeline: None,
                samples,
                moving: false,
                frame_done: false,
                blended: false,
                blended_before: false,
            },
        }
    }
}

const BOTH: wgpu::ShaderStages = wgpu::ShaderStages::VERTEX.union(wgpu::ShaderStages::FRAGMENT);

/// A filterable array texture entry.
fn array_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

/// The sea pass's bind group layout.
fn bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let both = BOTH;
    let array = array_entry;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ocean"),
        entries: &[
            uniform_entry(0, both),
            array(1, both),
            array(2, wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: both,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
            // The wake foam frames (an array: the data's animation, or one frame).
            array(5, wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                visibility: both,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                ..super::super::texture_entry(6, true)
            },
            uniform_entry(7, both),
            // The whitecaps' foam history round the camera (`foam_history`).
            super::super::texture_entry(8, true),
        ],
    })
}

/// The motion-vector pass's bind group and pipeline layouts, without and with multisampling.
fn motion_layouts(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    layout: &wgpu::BindGroupLayout,
) -> [(wgpu::BindGroupLayout, wgpu::PipelineLayout); 2] {
    let both = BOTH;
    let array = array_entry;
    [false, true].map(|multisampled| {
        let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean motion"),
            entries: &[
                uniform_entry(0, both),
                array(1, wgpu::ShaderStages::VERTEX),
                wgpu::BindGroupLayoutEntry {
                    binding: if multisampled { 3 } else { 2 },
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean motion"),
            bind_group_layouts: &[Some(frame_layout), Some(layout), None, Some(&group)],
            immediate_size: 0,
        });
        (group, pipeline_layout)
    })
}
