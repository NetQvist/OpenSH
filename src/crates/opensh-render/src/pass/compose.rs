//! Compose pass (`documentation/rendering/graphics.md`): the tonemapped 3D image, drawn at
//! the render scale into [`SOURCE_FORMAT`], to the output: FXAA, scaling, display gamma, the
//! 2D interface layer and the overlay at the output's resolution. Only frames whose
//! [`GraphicsSettings::needs_compose`] run it; the others tonemap straight to the output.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use super::{is_srgb, sampler_entry, texture_entry, uniform_entry};
use crate::graphics::{GraphicsSettings, PostAa};

/// The tonemapped image between the two passes: display-encoded values (the tonemap pass
/// encodes for a non-sRGB target), so FXAA and the scaling filter work on perceptual values.
pub(crate) const SOURCE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// `Params` uniform in `compose.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ComposeUniforms {
    size: [f32; 4],
    mode: [f32; 4],
    layers: [f32; 4],
}

/// What the compose pass reads besides its source.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComposeInputs<'a> {
    /// The 2D interface layer and its size ((0, 0) = none).
    pub ui: (&'a wgpu::TextureView, (u32, u32)),
    /// The overlay and its size ((0, 0) = none).
    pub overlay: (&'a wgpu::TextureView, (u32, u32)),
    /// Linear clamp sampler.
    pub sampler: &'a wgpu::Sampler,
}

/// The source texture of one size.
#[derive(Debug)]
struct Source {
    size: (u32, u32),
    view: wgpu::TextureView,
}

/// Layout, shader, uniforms, the source texture and one pipeline per output format.
#[derive(Debug)]
pub(crate) struct ComposePass {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    buffer: wgpu::Buffer,
    source: Option<Source>,
    /// Reads the source, the interface layer and the overlay; `None` after any of them
    /// changed ([`Self::invalidate`]).
    bind_group: Option<wgpu::BindGroup>,
}

impl ComposePass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compose"),
            entries: &[
                texture_entry(0, true),
                sampler_entry(1),
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                texture_entry(3, false),
                texture_entry(4, false),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compose.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/compose.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compose"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("compose uniforms"),
            size: std::mem::size_of::<ComposeUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            module,
            pipeline_layout,
            pipelines: HashMap::new(),
            buffer,
            source: None,
            bind_group: None,
        }
    }

    /// Forgets the bind group (the interface layer or overlay texture was recreated).
    pub fn invalidate(&mut self) {
        self.bind_group = None;
    }

    /// The source texture for a 3D image of `size` (recreated when the size changes).
    pub fn source(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &wgpu::TextureView {
        if self.source.as_ref().is_none_or(|s| s.size != size) {
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("compose source"),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: SOURCE_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default());
            self.source = Some(Source { size, view });
            self.bind_group = None;
        }
        &self.source.as_ref().expect("created above").view
    }

    /// Writes the uniforms and makes the pipeline for `format` and the bind group; call
    /// after [`Self::source`] and before [`Self::record`].
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        settings: &GraphicsSettings,
        output: (u32, u32, wgpu::TextureFormat),
        inputs: &ComposeInputs<'_>,
    ) {
        let (width, height, format) = output;
        let Some(source) = &self.source else {
            return;
        };
        let (sw, sh) = source.size;
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        let (ui_view, ui_size) = inputs.ui;
        let (overlay_view, overlay_size) = inputs.overlay;
        let uniforms = ComposeUniforms {
            size: [sw as f32, sh as f32, width as f32, height as f32],
            mode: [
                flag(settings.post_aa == PostAa::Fxaa),
                1.0 / settings.gamma,
                flag(sw > width || sh > height),
                settings.sharpen,
            ],
            layers: [
                overlay_size.0 as f32,
                overlay_size.1 as f32,
                ui_size.0 as f32,
                ui_size.1 as f32,
            ],
        };
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&uniforms));
        if self.bind_group.is_none() {
            let entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(inputs.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(ui_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(overlay_view),
                },
            ];
            self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("compose"),
                layout: &self.layout,
                entries: &entries,
            }));
        }
        self.pipelines.entry(format).or_insert_with(|| {
            let encode = if is_srgb(format) { 0.0 } else { 1.0 };
            let constants = [("ENCODE_SRGB", encode)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("compose"),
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

    /// Records the pass into `output` ([`Self::prepare`] ran for its format).
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let (Some(pipeline), Some(bind_group)) = (self.pipelines.get(&format), &self.bind_group)
        else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("compose"),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
