//! Precipitation pass (`documentation/rendering/weather.md`, "Weather and night"): rain streaks
//! and snow flakes around the camera (`shaders/precip.wgsl`), generated on the GPU from the
//! instance index (no per-frame buffers), drawn into the resolved HDR image after the
//! effects, before exposure and bloom. Reads the scene depth like the effects pass (the
//! forward pass keeps it while particles are drawn).

use super::{PassContext, particle_attachments, particle_targets, uniform_entry};
use crate::gpu::EffectsUniforms;
use crate::renderer::FrameStats;

#[derive(Debug)]
pub(crate) struct PrecipPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// The same, also writing the reactive mask (temporal anti-aliasing).
    reactive: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    /// Drops or flakes to draw this frame.
    count: u32,
}

impl PrecipPass {
    pub fn new(device: &wgpu::Device, frame_layout: &wgpu::BindGroupLayout, samples: u32) -> Self {
        let (layout, pipeline, reactive) = precip_pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("precipitation uniforms"),
            size: std::mem::size_of::<EffectsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline,
            reactive,
            uniforms,
            count: 0,
        }
    }

    /// Sets this frame's particle count (0 turns the pass off) and uniforms; `uniforms`'
    /// `viewport.w` must hold the focal length in pixels.
    pub fn prepare(&mut self, queue: &wgpu::Queue, count: u32, uniforms: &EffectsUniforms) {
        self.count = count;
        if count > 0 {
            queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        }
    }

    /// Remakes the layout and pipeline for an MSAA count (the depth it reads).
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.pipeline, self.reactive) =
            precip_pipeline(device, frame_layout, samples);
    }

    /// Particles to draw this frame (the forward pass keeps its depth when > 0).
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        reactive: Option<&wgpu::TextureView>,
        stats: &mut FrameStats,
    ) {
        if self.count == 0 {
            return;
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("precipitation"),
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
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("precipitation"),
            color_attachments: &particle_attachments(&cx.targets.hdr, reactive),
            ..Default::default()
        });
        pass.set_pipeline(if reactive.is_some() {
            &self.reactive
        } else {
            &self.pipeline
        });
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.draw(0..4, 0..self.count);
        stats.draw_calls += 1;
        stats.precipitation_particles = self.count;
    }
}

/// The precipitation pass's depth-reading layout and pipeline for an MSAA count.
fn precip_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> (
    wgpu::BindGroupLayout,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let multisampled = samples > 1;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("precipitation"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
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
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("precip.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("precip.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("precipitation"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    let make = |entry, reactive| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("precipitation"),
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
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &particle_targets(reactive),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    (layout, make("fs_main", false), make("fs_reactive", true))
}
