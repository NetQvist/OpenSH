//! Tonemap pass: bloom mix, exposure (manual × auto), ACES, the 2D interface layer
//! ([`super::ui2d`]), the 2D overlay and (for non-sRGB outputs) the sRGB encode, into the
//! output texture.

use std::collections::HashMap;

use super::{PassContext, is_srgb, sampler_entry, texture_entry, uniform_entry};
use crate::gpu::TonemapUniforms;

/// What the tonemap pass reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TonemapInputs<'a> {
    /// The resolved HDR image.
    pub hdr: &'a wgpu::TextureView,
    /// The bloom chain's level 0 (`None` when bloom is off).
    pub bloom: Option<&'a wgpu::TextureView>,
    /// The 2D overlay.
    pub overlay: &'a wgpu::TextureView,
    /// The 2D interface layer (linear, premultiplied).
    pub ui: &'a wgpu::TextureView,
    /// Stands in for the bloom when it is off (unread; any float texture fits).
    pub bloom_fallback: &'a wgpu::TextureView,
    /// Linear clamp sampler for the bloom lookup.
    pub sampler: &'a wgpu::Sampler,
    /// The auto-exposure state (`vec4<f32>`, read as a uniform).
    pub exposure_state: &'a wgpu::Buffer,
    /// The droplet normal map (`crate::storm`) and its repeat sampler.
    pub droplets: (&'a wgpu::TextureView, &'a wgpu::Sampler),
}

/// The tonemap layout, shader and uniform buffer, with one pipeline per output format
/// (created on first use).
#[derive(Debug)]
pub(crate) struct TonemapPass {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// By output format and whether the pass encodes to sRGB itself.
    pipelines: HashMap<(wgpu::TextureFormat, bool), wgpu::RenderPipeline>,
    buffer: wgpu::Buffer,
}

/// Whether the tonemap writing `format` encodes to sRGB itself: non-sRGB formats, except
/// an HDR window surface's [`crate::pass::HDR_OUTPUT_FORMAT`] (linear scRGB), unless it is
/// the compose pass's source (`compose_source`).
pub(crate) fn encodes(format: wgpu::TextureFormat, compose_source: bool) -> bool {
    !is_srgb(format) && (compose_source || format != super::HDR_OUTPUT_FORMAT)
}

impl TonemapPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap"),
            entries: &[
                texture_entry(0, false),
                uniform_entry(1, wgpu::ShaderStages::FRAGMENT),
                texture_entry(2, false),
                texture_entry(3, true),
                sampler_entry(4),
                uniform_entry(5, wgpu::ShaderStages::FRAGMENT),
                texture_entry(6, false),
                texture_entry(7, true),
                sampler_entry(8),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tonemap.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/tonemap.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tonemap uniforms"),
            size: std::mem::size_of::<TonemapUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            module,
            pipeline_layout,
            pipelines: HashMap::new(),
            buffer,
        }
    }

    /// Uploads the per-frame uniforms.
    pub fn write_uniforms(
        &self,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &TonemapUniforms,
    ) {
        queue.write_uniform(&self.buffer, 0, bytemuck::bytes_of(uniforms));
    }

    /// Creates the pipeline for an output format on first use (`encode`: the pass encodes
    /// to sRGB, [`encodes`]); call before [`Self::record`].
    pub fn prepare(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, encode: bool) {
        self.pipelines.entry((format, encode)).or_insert_with(|| {
            let constants = [("ENCODE_SRGB", if encode { 1.0 } else { 0.0 })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tonemap"),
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
        });
    }

    /// The bind group reading the pass inputs.
    pub fn bind_group(&self, device: &wgpu::Device, inputs: &TonemapInputs<'_>) -> wgpu::BindGroup {
        let TonemapInputs {
            hdr,
            bloom,
            overlay,
            ui,
            bloom_fallback,
            sampler,
            exposure_state,
            droplets,
        } = *inputs;
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(overlay),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(bloom.unwrap_or(bloom_fallback)),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: exposure_state.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(ui),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(droplets.0),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(droplets.1),
                },
            ],
        })
    }

    /// Records the pass into `output`; [`Self::prepare`] must have run for `format`.
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        output: &wgpu::TextureView,
        (format, encode): (wgpu::TextureFormat, bool),
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipelines[&(format, encode)]);
        pass.set_bind_group(0, &cx.targets.tonemap_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
