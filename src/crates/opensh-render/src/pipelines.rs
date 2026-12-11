//! Bind-group layouts and render pipelines of the frame (`documentation/rendering.md`,
//! "Frame and passes").

use std::collections::HashMap;

use crate::batch::{PassKind, PipelineKey};
use crate::gpu::{InstanceRaw, Vertex};

/// HDR scene colour format.
pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Depth format (reverse-Z, `Greater`).
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Shadow map format (orthographic, standard depth: 0 nearest the sun, `Less`).
pub(crate) const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// `frame.wgsl` followed by a pass shader (WGSL has no includes).
macro_rules! with_frame {
    ($file:literal) => {
        concat!(
            include_str!("../shaders/frame.wgsl"),
            "\n",
            include_str!(concat!("../shaders/", $file))
        )
    };
}

/// `true` for `*Srgb` formats (the hardware encodes on write).
pub(crate) fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format.remove_srgb_suffix() != format
}

/// Layouts shared by all pipelines of a pass, plus the pipelines.
#[derive(Debug)]
pub(crate) struct Pipelines {
    pub frame_layout: wgpu::BindGroupLayout,
    pub material_layout: wgpu::BindGroupLayout,
    pub tonemap_layout: wgpu::BindGroupLayout,
    /// Shadow pass group 0: one cascade's matrix (dynamic offset).
    pub cascade_layout: wgpu::BindGroupLayout,
    /// Bloom passes group 0: the source level and a linear sampler.
    pub bloom_layout: wgpu::BindGroupLayout,
    /// Bloom: first downsample (Karis average), other downsamples, additive upsample.
    bloom_down_first: wgpu::RenderPipeline,
    bloom_down: wgpu::RenderPipeline,
    bloom_up: wgpu::RenderPipeline,
    forward: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Shadow casters by (pass, double-sided); opaque and mask only.
    shadow: HashMap<PipelineKey, wgpu::RenderPipeline>,
    sky: wgpu::RenderPipeline,
    tonemap: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    tonemap_module: wgpu::ShaderModule,
    tonemap_pipeline_layout: wgpu::PipelineLayout,
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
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

fn texture_entry(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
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

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                texture_entry(3, true),
                texture_entry(4, true),
                sampler_entry(5),
            ],
        });
        let cascade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow cascade"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                texture_entry(1, true),
                sampler_entry(2),
                texture_entry(3, true),
                sampler_entry(4),
            ],
        });
        let tonemap_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap"),
            entries: &[
                texture_entry(0, false),
                uniform_entry(1, wgpu::ShaderStages::FRAGMENT),
                texture_entry(2, false),
                texture_entry(3, true),
                sampler_entry(4),
            ],
        });
        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom source"),
            entries: &[texture_entry(0, true), sampler_entry(1)],
        });

        let forward_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forward.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("forward.wgsl").into()),
        });
        let forward_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forward"),
            bind_group_layouts: &[Some(&frame_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let mut forward = HashMap::new();
        for pass in [PassKind::Opaque, PassKind::Mask, PassKind::Blend] {
            for double_sided in [false, true] {
                let key = PipelineKey { pass, double_sided };
                let p = forward_pipeline(device, &forward_layout, &forward_module, key, samples);
                forward.insert(key, p);
            }
        }

        let shadow = shadow_pipelines(device, &cascade_layout, &material_layout);
        let sky = sky_pipeline(device, &frame_layout, samples);
        let [bloom_down_first, bloom_down, bloom_up] = bloom_pipelines(device, &bloom_layout);

        let tonemap_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tonemap.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/tonemap.wgsl").into()),
        });
        let tonemap_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("tonemap"),
                bind_group_layouts: &[Some(&tonemap_layout)],
                immediate_size: 0,
            });
        Self {
            frame_layout,
            material_layout,
            tonemap_layout,
            cascade_layout,
            bloom_layout,
            bloom_down_first,
            bloom_down,
            bloom_up,
            forward,
            shadow,
            sky,
            tonemap: HashMap::new(),
            tonemap_module,
            tonemap_pipeline_layout,
        }
    }

    pub fn forward(&self, key: PipelineKey) -> &wgpu::RenderPipeline {
        &self.forward[&key]
    }

    /// Shadow caster pipeline; `None` for blended materials (they cast no shadow).
    pub fn shadow(&self, key: PipelineKey) -> Option<&wgpu::RenderPipeline> {
        self.shadow.get(&key)
    }

    pub fn sky(&self) -> &wgpu::RenderPipeline {
        &self.sky
    }

    /// Bloom downsample; `first` reads the full-resolution HDR image (Karis average).
    pub fn bloom_down(&self, first: bool) -> &wgpu::RenderPipeline {
        if first {
            &self.bloom_down_first
        } else {
            &self.bloom_down
        }
    }

    pub fn bloom_up(&self) -> &wgpu::RenderPipeline {
        &self.bloom_up
    }

    /// Tonemap pipeline for an output format, created on first use.
    pub fn tonemap(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> &wgpu::RenderPipeline {
        self.tonemap.entry(format).or_insert_with(|| {
            let encode = if crate::pipelines::is_srgb(format) {
                0.0
            } else {
                1.0
            };
            let constants = [("ENCODE_SRGB", encode)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tonemap"),
                layout: Some(&self.tonemap_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.tonemap_module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.tonemap_module,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}

fn forward_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    key: PipelineKey,
    samples: u32,
) -> wgpu::RenderPipeline {
    let alpha_mode = match key.pass {
        PassKind::Opaque => 0.0,
        PassKind::Mask => 1.0,
        PassKind::Blend => 2.0,
    };
    let a2c = key.pass == PassKind::Mask && samples > 1;
    let constants = [
        ("ALPHA_MODE", alpha_mode),
        ("ALPHA_TO_COVERAGE", if a2c { 1.0 } else { 0.0 }),
    ];
    let blend =
        (key.pass == PassKind::Blend).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("forward {key:?}")),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: (!key.double_sided).then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(key.pass != PassKind::Blend),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            alpha_to_coverage_enabled: a2c,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: HDR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn shadow_pipelines(
    device: &wgpu::Device,
    cascade_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
) -> HashMap<PipelineKey, wgpu::RenderPipeline> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/shadow.wgsl").into()),
    });
    let opaque_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow opaque"),
        bind_group_layouts: &[Some(cascade_layout)],
        immediate_size: 0,
    });
    let mask_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow mask"),
        bind_group_layouts: &[Some(cascade_layout), Some(material_layout)],
        immediate_size: 0,
    });
    let mut pipelines = HashMap::new();
    for pass in [PassKind::Opaque, PassKind::Mask] {
        for double_sided in [false, true] {
            let key = PipelineKey { pass, double_sided };
            let mask = pass == PassKind::Mask;
            let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("shadow {key:?}")),
                layout: Some(if mask { &mask_layout } else { &opaque_layout }),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: (!double_sided).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: SHADOW_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    // Receivers are offset along their normal in forward.wgsl; a small slope
                    // bias here covers the rest.
                    bias: wgpu::DepthBiasState {
                        constant: 0,
                        slope_scale: 1.0,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: mask.then_some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_mask"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            });
            pipelines.insert(key, p);
        }
    }
    pipelines
}

fn sky_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sky.wgsl"),
        source: wgpu::ShaderSource::Wgsl(with_frame!("sky.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: &[Some(frame_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            // Only where nothing was drawn (cleared depth 0 = far plane).
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(HDR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Bloom pipelines: [first downsample, downsample, upsample (additive)].
fn bloom_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> [wgpu::RenderPipeline; 3] {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("bloom.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/bloom.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("bloom"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let make = |label: &str, entry: &str, karis: bool, blend: Option<wgpu::BlendState>| {
        let constants = [("KARIS", if karis { 1.0 } else { 0.0 })];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let add = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::REPLACE,
    };
    [
        make("bloom down (first)", "fs_down", true, None),
        make("bloom down", "fs_down", false, None),
        make("bloom up", "fs_up", false, Some(add)),
    ]
}
