//! Sun glare pass (`documentation/rendering/sky.md`, "Sky from the data"): the data's sun
//! halo round the sun (`shaders/glare.wgsl`), added to the resolved HDR image after the
//! particles, before exposure and bloom; hidden by the share of the sun's disc covered in
//! the scene depth (the forward pass keeps its depth while the halo is drawn).

use super::{HDR_FORMAT, PassContext, sampler_entry, uniform_entry};
use crate::renderer::FrameStats;

/// Group 1 uniform of the pass: the output size.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GlareUniforms {
    viewport: [f32; 4],
}

#[derive(Debug)]
pub(crate) struct GlarePass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    halo: Option<wgpu::TextureView>,
    sampler: wgpu::Sampler,
    /// The halo is drawn this frame.
    on: bool,
}

impl GlarePass {
    pub fn new(device: &wgpu::Device, frame_layout: &wgpu::BindGroupLayout, samples: u32) -> Self {
        let (layout, pipeline) = glare_pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glare uniforms"),
            size: std::mem::size_of::<GlareUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("halo sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            layout,
            pipeline,
            uniforms,
            halo: None,
            sampler,
            on: false,
        }
    }

    /// Uploads the halo texture (`None`: no halo).
    pub fn set_halo(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        halo: Option<&crate::scene::TextureData>,
    ) {
        self.halo = halo.map(|t| {
            let format = match t.color_space {
                crate::scene::ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
                crate::scene::ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
            };
            let texture = wgpu::util::DeviceExt::create_texture_with_data(
                device,
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("sun halo"),
                    size: wgpu::Extent3d {
                        width: t.width,
                        height: t.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &t.pixels,
            );
            texture.create_view(&Default::default())
        });
    }

    /// Remakes the layout and pipeline for an MSAA count (the depth it reads).
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.pipeline) = glare_pipeline(device, frame_layout, samples);
    }

    /// Whether the halo is drawn this frame (`on`: the frame's data sky has a halo), with
    /// the output size.
    pub fn prepare(&mut self, queue: &crate::frame_queue::FrameQueue, on: bool, size: (u32, u32)) {
        self.on = on && self.halo.is_some();
        if self.on {
            let u = GlareUniforms {
                viewport: [size.0 as f32, size.1 as f32, 0.0, 0.0],
            };
            queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        }
    }

    /// The halo is drawn this frame (the forward pass keeps its depth).
    pub fn active(&self) -> bool {
        self.on
    }

    pub fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        stats: &mut FrameStats,
    ) {
        let (true, Some(halo)) = (self.on, self.halo.as_ref()) else {
            return;
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glare"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cx.targets.depth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(halo),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sun glare"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &cx.targets.hdr,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.draw(0..4, 0..1);
        stats.draw_calls += 1;
    }
}

fn glare_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let multisampled = samples > 1;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("glare"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            sampler_entry(3),
        ],
    });
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("glare.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("glare.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("glare"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    let additive = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("glare"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: HDR_FORMAT,
                blend: Some(wgpu::BlendState {
                    color: additive,
                    alpha: additive,
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    (layout, pipeline)
}
