//! Temporal pass (`documentation/rendering/temporal.md`; `shaders/taa.wgsl`): temporal
//! anti-aliasing and upscaling of the tonemapped 3D image into the view's history at the
//! output size. The main view's compose pass then reads that history; the secondary view
//! writes its picture in the same pass (a second target).

use std::collections::HashMap;

use super::{is_srgb, sampler_entry, texture_entry, uniform_entry};
use crate::temporal::{HISTORY_FORMAT, TaaUniforms};

/// What the temporal pass reads and writes in one frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TaaTargets<'a> {
    /// The tonemapped image at the render size.
    pub current: &'a wgpu::TextureView,
    /// Motion vectors at the render size.
    pub motion: &'a wgpu::TextureView,
    /// The temporal mask at the render size.
    pub mask: &'a wgpu::TextureView,
    /// The previous output.
    pub history: &'a wgpu::TextureView,
    /// This frame's output (the next frame's history).
    pub output: &'a wgpu::TextureView,
    /// A picture written beside the output, and its format.
    pub picture: Option<(&'a wgpu::TextureView, wgpu::TextureFormat)>,
}

#[derive(Debug)]
pub(crate) struct TaaPass {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// By the picture's format (`None`: the output only).
    pipelines: HashMap<Option<wgpu::TextureFormat>, wgpu::RenderPipeline>,
    uniforms: wgpu::Buffer,
}

impl TaaPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("temporal"),
            entries: &[
                texture_entry(0, true),
                texture_entry(1, true),
                texture_entry(2, true),
                sampler_entry(3),
                uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
                texture_entry(5, true),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taa.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/taa.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("temporal"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        Self {
            layout,
            module,
            pipeline_layout,
            pipelines: HashMap::new(),
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("temporal uniforms"),
                size: std::mem::size_of::<TaaUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    /// Uploads the uniforms and makes the pipeline for a picture format on first use.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &TaaUniforms,
        picture: Option<wgpu::TextureFormat>,
    ) {
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        self.pipelines.entry(picture).or_insert_with(|| {
            let encoded = picture.is_none_or(|f| !is_srgb(f));
            let constants = [("SECOND_ENCODED", if encoded { 1.0 } else { 0.0 })];
            let mut targets = vec![Some(HISTORY_FORMAT.into())];
            if let Some(f) = picture {
                targets.push(Some(f.into()));
            }
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("temporal"),
                layout: Some(&self.pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some(if picture.is_some() {
                        "fs_two"
                    } else {
                        "fs_main"
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    /// Records the pass ([`Self::prepare`] ran for the picture's format).
    pub fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        t: &TaaTargets<'_>,
        sampler: &wgpu::Sampler,
    ) {
        let Some(pipeline) = self.pipelines.get(&t.picture.map(|p| p.1)) else {
            return;
        };
        let view = |binding, v| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(v),
        };
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("temporal"),
            layout: &self.layout,
            entries: &[
                view(0, t.current),
                view(1, t.motion),
                view(2, t.history),
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.uniforms.as_entire_binding(),
                },
                view(5, t.mask),
            ],
        });
        let attachment = |v| {
            Some(wgpu::RenderPassColorAttachment {
                view: v,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut attachments = vec![attachment(t.output)];
        if let Some((p, _)) = t.picture {
            attachments.push(attachment(p));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("temporal"),
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
