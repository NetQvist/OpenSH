//! Precipitation pass (`documentation/rendering/weather.md`, "Weather and night"): rain streaks
//! and snow flakes around the camera (`shaders/precip.wgsl`), generated on the GPU from the
//! instance index (no per-frame buffers), then the rain's splashes on near decks and the
//! lightning's sprites (`crate::storm`), drawn into the resolved HDR image after the
//! effects, before exposure and bloom. Reads the scene depth like the effects pass (the
//! forward pass keeps it while particles are drawn).

use super::{PassContext, particle_attachments, particle_targets, sampler_entry, uniform_entry};
use crate::gpu::EffectsUniforms;
use crate::renderer::FrameStats;
use crate::scene::{ColorSpace, TextureData};
use crate::storm::StormUniforms;

#[derive(Debug)]
pub(crate) struct PrecipPass {
    layout: wgpu::BindGroupLayout,
    pipelines: Pipelines,
    uniforms: wgpu::Buffer,
    /// The storm's draws: lightning sprites and rain splashes (`crate::storm`).
    storm: wgpu::Buffer,
    /// The lightning textures (a 2D array; one transparent layer until set) and sampler.
    flash_textures: wgpu::TextureView,
    flash_sampler: wgpu::Sampler,
    /// Drops or flakes to draw this frame.
    count: u32,
    /// Rain splashes and lightning sprites to draw this frame.
    splashes: u32,
    flashes: u32,
}

/// The pass's pipelines: rain and snow, rain splashes, lightning sprites; each also
/// writing the reactive mask (temporal anti-aliasing).
#[derive(Debug)]
struct Pipelines {
    precip: [wgpu::RenderPipeline; 2],
    splash: [wgpu::RenderPipeline; 2],
    flash: [wgpu::RenderPipeline; 2],
}

impl PrecipPass {
    pub fn new(
        ctx: &crate::context::GpuContext,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let device = &ctx.device;
        let (layout, pipelines) = precip_pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("precipitation uniforms"),
            size: std::mem::size_of::<EffectsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let storm = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("storm uniforms"),
            size: std::mem::size_of::<StormUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipelines,
            uniforms,
            storm,
            flash_textures: flash_array(ctx, &[]),
            flash_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("lightning"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            count: 0,
            splashes: 0,
            flashes: 0,
        }
    }

    /// Sets the lightning textures (layers of a 2D array, resampled to one square edge).
    pub fn set_flash_textures(
        &mut self,
        ctx: &crate::context::GpuContext,
        textures: &[TextureData],
    ) {
        self.flash_textures = flash_array(ctx, textures);
    }

    /// Sets this frame's particle count, rain splashes and lightning sprites (all 0 turns
    /// the pass off) and uniforms; `uniforms`' `viewport.w` must hold the focal length in
    /// pixels.
    pub fn prepare(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        count: u32,
        uniforms: &EffectsUniforms,
        storm: &StormUniforms,
    ) {
        self.count = count;
        self.splashes = storm.counts[1] as u32;
        self.flashes = storm.counts[0] as u32;
        if self.total() > 0 {
            queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
            queue.write_uniform(&self.storm, 0, bytemuck::bytes_of(storm));
        }
    }

    /// Remakes the layout and pipeline for an MSAA count (the depth it reads).
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.pipelines) = precip_pipeline(device, frame_layout, samples);
    }

    /// Particles, splashes and sprites to draw this frame (the forward pass keeps its depth
    /// when > 0).
    pub fn count(&self) -> u32 {
        self.total()
    }

    fn total(&self) -> u32 {
        self.count + self.splashes + self.flashes
    }

    pub fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        reactive: Option<&wgpu::TextureView>,
        stats: &mut FrameStats,
    ) {
        if self.total() == 0 {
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.storm.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.flash_textures),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.flash_sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("precipitation"),
            color_attachments: &particle_attachments(&cx.targets.hdr, reactive),
            ..Default::default()
        });
        let k = usize::from(reactive.is_some());
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        for (n, pipelines) in [
            (self.count, &self.pipelines.precip),
            (self.splashes, &self.pipelines.splash),
            (self.flashes, &self.pipelines.flash),
        ] {
            if n > 0 {
                pass.set_pipeline(&pipelines[k]);
                pass.draw(0..4, 0..n);
                stats.draw_calls += 1;
            }
        }
        stats.precipitation_particles = self.count;
    }
}

/// The lightning texture array (one transparent layer without textures).
fn flash_array(ctx: &crate::context::GpuContext, textures: &[TextureData]) -> wgpu::TextureView {
    let list = &textures[..textures.len().min(crate::storm::MAX_FLASH_TEXTURES)];
    if list.is_empty() {
        return crate::renderer::upload_array(ctx, "lightning", 1, &[vec![0; 4]], ColorSpace::Srgb);
    }
    let edge = list
        .iter()
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(1)
        .next_power_of_two()
        .min(MAX_FLASH_TEXTURE_SIZE);
    let layers: Vec<Vec<u8>> = list
        .iter()
        .map(|t| crate::terrain::resample(t, edge, edge))
        .collect();
    crate::renderer::upload_array(ctx, "lightning", edge, &layers, list[0].color_space)
}

/// Largest edge of a lightning texture layer (the data's bolts are 256 × 512).
const MAX_FLASH_TEXTURE_SIZE: u32 = 512;

/// The precipitation pass's depth-reading layout and pipelines for an MSAA count.
fn precip_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> (wgpu::BindGroupLayout, Pipelines) {
    let multisampled = samples > 1;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("precipitation"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                // The splashes find their surface in the vertex stage.
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled,
                },
                count: None,
            },
            uniform_entry(2, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            sampler_entry(4),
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
    let make = |vs: &str, fs: &str, reactive: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("precipitation"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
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
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &particle_targets(reactive),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let pair =
        |vs: &str, fs: &str, fs_reactive: &str| [make(vs, fs, false), make(vs, fs_reactive, true)];
    (
        layout,
        Pipelines {
            precip: pair("vs_main", "fs_main", "fs_reactive"),
            splash: pair("vs_splash", "fs_splash", "fs_splash_reactive"),
            flash: pair("vs_flash", "fs_flash", "fs_flash_reactive"),
        },
    )
}
