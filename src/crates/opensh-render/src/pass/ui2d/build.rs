use super::*;

impl Ui2dPass {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui2d.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SOURCE.into()),
        });
        let (screen_layout, texture_layout, edge_layout) = bind_layouts(device);
        let screen_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui2d screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen_buffer.as_entire_binding(),
            }],
        });

        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui2d quads"),
            bind_group_layouts: &[Some(&screen_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let quad_pipeline = quad_pipeline(device, &module, &quad_layout);
        let edge_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui2d edges"),
            bind_group_layouts: &[Some(&edge_layout)],
            immediate_size: 0,
        });
        let full = |label, entry, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&edge_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let band_pipeline = full("ui2d edge bands", "fs_band", EDGE_FORMAT);
        let blur_pipeline = full("ui2d edge blur", "fs_blur", EDGE_FORMAT);
        let sides_pipeline = full("ui2d sides", "fs_sides", LAYER_FORMAT);

        let (blank, no_field) = blank_group(device, queue, &texture_layout);
        let placeholder = make_texture(
            device,
            "ui2d layer placeholder",
            (1, 1),
            LAYER_FORMAT,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let limits = device.limits();
        Self {
            screen_buffer,
            screen_group,
            texture_layout,
            edge_layout,
            quad_pipeline,
            band_pipeline,
            blur_pipeline,
            sides_pipeline,
            mips: super::super::ui2d_mips::UiMips::new(device),
            textures: Slots::default(),
            blank,
            no_field,
            placeholder,
            layer: None,
            instances: Self::instance_buffer(device, 256),
            edge_buffer: Self::edge_buffer(device, 4),
            steps: Vec::new(),
            quads: Vec::new(),
            edges: Vec::new(),
            active: false,
            dirty: false,
            max_edge_len: limits.max_texture_dimension_2d,
            base: None,
            top: Vec::new(),
            top_size: (0, 0),
            options: [0.0, 0.0],
        }
    }

    pub(super) fn instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d quads"),
            size: capacity * std::mem::size_of::<QuadRaw>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(super) fn edge_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d edges"),
            size: capacity * EDGE_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
}

/// The bind group layouts of the screen uniform, the textured quads and the edge passes.
fn bind_layouts(
    device: &wgpu::Device,
) -> (
    wgpu::BindGroupLayout,
    wgpu::BindGroupLayout,
    wgpu::BindGroupLayout,
) {
    let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui2d screen"),
        entries: &[uniform_entry(
            0,
            wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        )],
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui2d texture"),
        entries: &[
            texture_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            texture_entry(1, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            uniform_entry(2, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
        ],
    });
    let edge_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ui2d edges"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<EdgeParams>() as u64
                    ),
                },
                count: None,
            },
            texture_entry(2, wgpu::ShaderStages::FRAGMENT),
        ],
    });
    (screen_layout, texture_layout, edge_layout)
}

/// The pipeline of the textured quads into the layer.
fn quad_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    quad_layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
        5 => Uint32
    ];
    let premultiplied = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ui2d quads"),
        layout: Some(quad_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_quad"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<QuadRaw>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_quad"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: LAYER_FORMAT,
                blend: Some(premultiplied),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The one-texel blank texture's bind group (with its empty field table).
fn blank_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture_layout: &wgpu::BindGroupLayout,
) -> (wgpu::BindGroup, FieldBinding) {
    let blank_texture = make_texture(
        device,
        "ui2d blank",
        (1, 1),
        wgpu::TextureFormat::Rgba8UnormSrgb,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    queue.write_texture(
        blank_texture.as_image_copy(),
        &[0; 4],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        blank_texture.size(),
    );
    let no_field = FieldBinding::new(device, queue, (1, 1), &[0; 4], &[]);
    let blank = texture_group(
        device,
        texture_layout,
        "ui2d blank",
        &blank_texture.create_view(&Default::default()),
        &no_field,
    );
    (blank, no_field)
}
