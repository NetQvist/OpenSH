//! Effects pass (`documentation/rendering/effects/README.md`, "Effects"): the frame's particles
//! (explosions, spray, smoke, flames) as camera-facing billboards, drawn after the forward
//! pass into the resolved HDR image, before exposure and bloom (so fire makes them react).
//!
//! No depth attachment: each fragment reads the scene depth (the forward pass keeps it
//! when particles are drawn) and fades against it ("soft particles", T. Lorach, NVIDIA
//! 2007), which also hides particles behind geometry. Premultiplied alpha; a particle's
//! occlusion share makes it anything from "over" to additive.

use super::{PassContext, particle_attachments, particle_targets, uniform_entry};
use crate::effects::particles::ParticleRaw;
use crate::effects::sprites::{SPRITE_LAYERS, SPRITE_SIZE, particle_sprites};
use crate::gpu::EffectsUniforms;
use crate::mipmap;
use crate::renderer::FrameStats;
use crate::scene::ColorSpace;

#[derive(Debug)]
pub(crate) struct EffectsPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// The same, also writing the reactive mask (temporal anti-aliasing).
    reactive: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sprite_texture: wgpu::Texture,
    sprites: wgpu::TextureView,
    sampler: wgpu::Sampler,
    instances: wgpu::Buffer,
    /// Particles written for this frame.
    count: u32,
}

impl EffectsPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let (layout, pipeline, reactive) = effects_pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects uniforms"),
            size: std::mem::size_of::<EffectsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("effects sprites"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let (sprite_texture, sprites) = upload_sprites(device, queue);
        Self {
            layout,
            pipeline,
            reactive,
            uniforms,
            sprite_texture,
            sprites,
            sampler,
            instances: create_instances(device, 256),
            count: 0,
        }
    }

    /// Uploads this frame's particles (sorted back to front) and uniforms; an empty list
    /// turns the pass off for the frame.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        particles: &[ParticleRaw],
        uniforms: &EffectsUniforms,
    ) {
        self.count = particles.len() as u32;
        if particles.is_empty() {
            return;
        }
        let needed = std::mem::size_of_val(particles) as u64;
        if needed > self.instances.size() {
            self.instances = create_instances(device, (particles.len() as u64).next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(particles));
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
    }

    /// Replaces sprite layer `layer` with `pixels` (`SPRITE_SIZE`² RGBA8, from
    /// `sprites::sprite_from_texture`), or restores the procedural one.
    pub fn set_sprite(&mut self, queue: &wgpu::Queue, layer: u32, pixels: Option<&[u8]>) {
        let procedural;
        let data = match pixels {
            Some(p) => p,
            None => {
                procedural = particle_sprites();
                let bytes = (SPRITE_SIZE * SPRITE_SIZE * 4) as usize;
                &procedural[layer as usize * bytes..(layer as usize + 1) * bytes]
            }
        };
        write_layer(queue, &self.sprite_texture, layer, data);
    }

    /// Remakes the layout and pipeline for an MSAA count (the depth it reads).
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.pipeline, self.reactive) =
            effects_pipeline(device, frame_layout, samples);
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
            label: Some("effects"),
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
                    resource: wgpu::BindingResource::TextureView(&self.sprites),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("effects"),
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
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
        stats.draw_calls += 1;
        stats.effect_particles = self.count;
    }
}

fn create_instances(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("effect particles"),
        size: capacity * std::mem::size_of::<ParticleRaw>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The procedural sprite array with full mips (linear RGBA8).
fn upload_sprites(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView) {
    let n = SPRITE_SIZE;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("effect sprites"),
        size: wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: SPRITE_LAYERS,
        },
        mip_level_count: mipmap::mip_count(n, n),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
    });
    let all = particle_sprites();
    let layer_bytes = (n * n * 4) as usize;
    for layer in 0..SPRITE_LAYERS {
        let pixels = &all[layer as usize * layer_bytes..(layer as usize + 1) * layer_bytes];
        write_layer(queue, &texture, layer, pixels);
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

/// Writes one sprite layer with its mip chain.
fn write_layer(queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32, pixels: &[u8]) {
    let n = SPRITE_SIZE;
    let mips = mipmap::generate(n, n, pixels, ColorSpace::Linear);
    let levels = std::iter::once((n, n, pixels)).chain(
        mips.iter()
            .map(|m| (m.width, m.height, m.pixels.as_slice())),
    );
    for (level, (w, h, data)) in levels.enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// The effects pass's depth-reading layout and pipeline for an MSAA count.
fn effects_pipeline(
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
        label: Some("effects"),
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
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            super::sampler_entry(3),
        ],
    });
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("effects.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("effects.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("effects"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    let make = |entry, reactive| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("effects"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(ParticleRaw::layout())],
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
