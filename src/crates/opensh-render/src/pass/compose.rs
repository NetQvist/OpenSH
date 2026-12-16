//! Compose pass (`documentation/rendering/graphics.md`): the tonemapped 3D image, drawn at
//! the render scale into [`SOURCE_FORMAT`] (or the temporal pass's output at the output
//! size), to the output: FXAA, scaling, motion blur, sharpening, display gamma, the 2D
//! interface layer and the overlay at the output's resolution, and the scRGB scale of an
//! HDR output. Only frames whose [`GraphicsSettings::needs_compose`] run it; the others
//! tonemap straight to the output.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use super::{sampler_entry, texture_entry, uniform_entry};
use crate::graphics::{GraphicsSettings, PostAa};

/// The tonemapped image between the two passes: display-encoded values (the tonemap pass
/// encodes for a non-sRGB target), so FXAA and the scaling filter work on perceptual values.
pub(crate) const SOURCE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The source for an HDR output: encoded values above 1 (up to the HDR peak).
pub(crate) const HDR_SOURCE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Longest motion blur streak, in parts of the image's width and height.
const MAX_BLUR: f32 = 0.05;

/// `Params` uniform in `compose.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ComposeUniforms {
    size: [f32; 4],
    mode: [f32; 4],
    layers: [f32; 4],
    motion: [f32; 4],
    hdr: [f32; 4],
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
    /// The temporal pass's output at the output size, read instead of the source.
    pub temporal: Option<&'a wgpu::TextureView>,
    /// Motion vectors for the motion blur.
    pub motion: Option<&'a wgpu::TextureView>,
    /// HDR output: (the HDR peak in paper-white units, paper white / 80 nits); `None` for
    /// standard range.
    pub hdr: Option<(f32, f32)>,
}

/// The source texture of one size.
#[derive(Debug)]
struct Source {
    size: (u32, u32),
    format: wgpu::TextureFormat,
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
    /// changed ([`Self::invalidate`]). Made every frame while the temporal output or the
    /// motion vectors are read (their textures alternate or follow the render size).
    bind_group: Option<wgpu::BindGroup>,
    /// The bind group reads per-frame inputs (the next frame makes its own).
    bound_per_frame: bool,
    /// Stands in for the motion vectors when there are none.
    no_motion: wgpu::TextureView,
}

/// The uniforms of one compose pass, drawn from a source of the first size to an output
/// of the second.
fn uniforms(
    settings: &GraphicsSettings,
    (sw, sh): (u32, u32),
    (width, height): (u32, u32),
    inputs: &ComposeInputs<'_>,
) -> ComposeUniforms {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let (_, ui_size) = inputs.ui;
    let (_, overlay_size) = inputs.overlay;
    ComposeUniforms {
        size: [sw as f32, sh as f32, width as f32, height as f32],
        mode: [
            flag(settings.post_aa == PostAa::Fxaa && inputs.temporal.is_none()),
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
        motion: [
            if inputs.motion.is_some() {
                settings.motion_blur
            } else {
                0.0
            },
            MAX_BLUR,
            0.0,
            0.0,
        ],
        hdr: match inputs.hdr {
            Some((peak, scale)) => [
                1.0,
                scale,
                opensh_core::color::linear_to_srgb_unclamped(peak),
                0.0,
            ],
            None => [0.0, 1.0, 1.0, 0.0],
        },
    }
}

/// The compose pipeline for an output `format`.
fn make_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let encode = super::tonemap::encodes(format, false);
    let constants = [("ENCODE_SRGB", if encode { 1.0 } else { 0.0 })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("compose"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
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
                texture_entry(5, true),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("compose.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_common!("compose.wgsl").into()),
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
        let no_motion = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("no motion"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: crate::temporal::MOTION_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        Self {
            layout,
            module,
            pipeline_layout,
            pipelines: HashMap::new(),
            buffer,
            source: None,
            bind_group: None,
            bound_per_frame: false,
            no_motion,
        }
    }

    /// Forgets the bind group (the interface layer or overlay texture was recreated).
    pub fn invalidate(&mut self) {
        self.bind_group = None;
    }

    /// The source texture for a 3D image of `size` in `format` ([`SOURCE_FORMAT`], or
    /// [`HDR_SOURCE_FORMAT`] for an HDR output; recreated when either changes).
    pub fn source(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) -> &wgpu::TextureView {
        if self
            .source
            .as_ref()
            .is_none_or(|s| s.size != size || s.format != format)
        {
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
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default());
            self.source = Some(Source { size, format, view });
            self.bind_group = None;
        }
        &self.source.as_ref().expect("created above").view
    }

    /// Writes the uniforms and makes the pipeline for `format` and the bind group; call
    /// after [`Self::source`] and before [`Self::record`].
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        settings: &GraphicsSettings,
        output: (u32, u32, wgpu::TextureFormat),
        inputs: &ComposeInputs<'_>,
    ) {
        let (width, height, format) = output;
        let Some(source) = &self.source else {
            return;
        };
        // The temporal output is already at the output size.
        let (sw, sh) = if inputs.temporal.is_some() {
            (width, height)
        } else {
            source.size
        };
        let (ui_view, _) = inputs.ui;
        let (overlay_view, _) = inputs.overlay;
        let uniforms = uniforms(settings, (sw, sh), (width, height), inputs);
        queue.write_uniform(&self.buffer, 0, bytemuck::bytes_of(&uniforms));
        let per_frame = inputs.temporal.is_some() || inputs.motion.is_some();
        if self.bind_group.is_none() || per_frame || self.bound_per_frame {
            let entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        inputs.temporal.unwrap_or(&source.view),
                    ),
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
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(
                        inputs.motion.unwrap_or(&self.no_motion),
                    ),
                },
            ];
            self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("compose"),
                layout: &self.layout,
                entries: &entries,
            }));
            self.bound_per_frame = per_frame;
        }
        self.pipelines
            .entry(format)
            .or_insert_with(|| make_pipeline(device, &self.pipeline_layout, &self.module, format));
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
