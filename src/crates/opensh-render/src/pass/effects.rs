//! Effects pass (`documentation/rendering/effects/README.md`, "Effects"): the frame's particles
//! (explosions, spray, smoke, flames) as camera-facing billboards, drawn after the forward
//! pass into the resolved HDR image, before exposure and bloom (so fire makes them react).
//!
//! No depth attachment: each fragment reads the scene depth (the forward pass keeps it
//! when particles are drawn) and fades against it ("soft particles", T. Lorach, NVIDIA
//! 2007), which also hides particles behind geometry. Premultiplied alpha; a particle's
//! occlusion share makes it anything from "over" to additive.
//!
//! With motion vectors on (`documentation/rendering/temporal.md`) the same draw also writes
//! the particles' own motion where they own the pixel and the reactive mask (a second and
//! third target, no extra pass).

use bytemuck::{Pod, Zeroable};

use super::{PassContext, particle_attachments, particle_targets, uniform_entry};
use crate::effects::particles::ParticleRaw;
use crate::effects::sprites::{SPRITE_LAYERS, SPRITE_SIZE, particle_sprites};
use crate::gpu::EffectsUniforms;
use crate::mipmap;
use crate::renderer::FrameStats;
use crate::scene::ColorSpace;
use crate::temporal::{MOTION_FORMAT, VelocityUniforms};

/// The coverage from which a particle owns its pixel: it writes its own motion there, and
/// the reactive mask keeps only [`OWNED_REACTIVE`] (*our choice*: half covered, the
/// particle is most of what the pixel shows).
pub(crate) const OWN_COVERAGE: f32 = 0.5;
/// The reactive mask of a pixel a particle owns: its motion is right, but its look still
/// changes from frame to frame (it grows, fades, turns, its light changes), so the new
/// frame keeps a share (0.9 × this, against 0.1 for still surfaces; *our choice*, see the
/// burst's figures in `temporal.md`).
pub(crate) const OWNED_REACTIVE: f32 = 0.25;
/// Longest time between a view's two frames that still gives the particles their own
/// motion (s); after a longer gap (the world hidden, a stall) they have none.
const MAX_STEP: f64 = 0.25;

/// `Motion` uniform in `effects.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct ParticleMotionUniforms {
    pub current: [[f32; 4]; 4],
    pub reproject: [[f32; 4]; 4],
    pub params: [f32; 4],
}

impl ParticleMotionUniforms {
    /// From the view's motion vector uniforms and the seconds since its previous frame.
    pub fn new(velocity: &VelocityUniforms, step: f32) -> Self {
        Self {
            current: velocity.current,
            reproject: velocity.reproject,
            params: [step, OWN_COVERAGE, OWNED_REACTIVE, 0.0],
        }
    }
}

/// What a particle pass writes besides the HDR image while motion vectors are on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MotionTargets<'a> {
    /// The temporal mask (its g: the reactive mask).
    pub mask: &'a wgpu::TextureView,
    /// The motion vectors.
    pub motion: &'a wgpu::TextureView,
}

#[derive(Debug)]
pub(crate) struct EffectsPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// The same, also writing the particles' own motion and the reactive mask (motion
    /// vectors on).
    motion: wgpu::RenderPipeline,
    motion_layout: wgpu::BindGroupLayout,
    motion_uniforms: wgpu::Buffer,
    /// Each view's (main, secondary) particle clock at its previous frame.
    clocks: [Option<f64>; 2],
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
        let motion_layout = motion_layout(device);
        let (layout, pipeline, motion) =
            effects_pipeline(device, frame_layout, &motion_layout, samples);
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
            motion,
            motion_uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("effects motion uniforms"),
                size: std::mem::size_of::<ParticleMotionUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            motion_layout,
            clocks: [None; 2],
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
        (self.layout, self.pipeline, self.motion) =
            effects_pipeline(device, frame_layout, &self.motion_layout, samples);
    }

    /// The particles' own motion for a view's frame (`main`: the main view, else the
    /// secondary) at particle clock `time` (s): the view's motion vector uniforms and the
    /// time since the view's previous frame (none on its first, after a gap longer than
    /// [`MAX_STEP`], or while the clock stands still).
    pub fn prepare_motion(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        main: bool,
        time: f64,
        velocity: &VelocityUniforms,
    ) {
        let clock = &mut self.clocks[usize::from(!main)];
        let step = clock
            .map(|before| time - before)
            .filter(|s| (0.0..=MAX_STEP).contains(s))
            .unwrap_or(0.0);
        *clock = Some(time);
        let u = ParticleMotionUniforms::new(velocity, step as f32);
        queue.write_uniform(&self.motion_uniforms, 0, bytemuck::bytes_of(&u));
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
        exposure_state: &wgpu::Buffer,
        motion: Option<MotionTargets<'_>>,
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
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: exposure_state.as_entire_binding(),
                },
            ],
        });
        let mut attachments = particle_attachments(&cx.targets.hdr, motion.map(|m| m.mask));
        attachments.extend(motion.map(|m| {
            Some(wgpu::RenderPassColorAttachment {
                view: m.motion,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })
        }));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("effects"),
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        if motion.is_some() {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("effects motion"),
                layout: &self.motion_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.motion_uniforms.as_entire_binding(),
                }],
            });
            pass.set_pipeline(&self.motion);
            pass.set_bind_group(2, &group, &[]);
        } else {
            pass.set_pipeline(&self.pipeline);
        }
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

/// The layout of the motion pipeline's group 2 (its `Motion` uniform).
fn motion_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("effects motion"),
        entries: &[uniform_entry(
            0,
            wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        )],
    })
}

/// The motion pipeline's targets: the HDR image, the temporal mask's g over-blended (a
/// pixel a particle owns takes its value, a faint particle adds its coverage over what is
/// there) and the motion vectors replaced where the fragment's alpha is 1 (the particle
/// owns the pixel), kept where it is 0.
fn motion_targets() -> Vec<Option<wgpu::ColorTargetState>> {
    let mut targets = particle_targets(false);
    let over = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    targets.push(Some(wgpu::ColorTargetState {
        format: crate::temporal::MASK_FORMAT,
        blend: Some(wgpu::BlendState {
            color: over,
            alpha: over,
        }),
        write_mask: wgpu::ColorWrites::GREEN,
    }));
    targets.push(Some(wgpu::ColorTargetState {
        format: MOTION_FORMAT,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: over,
        }),
        write_mask: wgpu::ColorWrites::ALL,
    }));
    targets
}

/// The effects pass's depth-reading layout and pipelines (plain, and with the motion
/// targets) for an MSAA count.
fn effects_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    motion_layout: &wgpu::BindGroupLayout,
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
            uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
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
    let motion_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("effects (motion)"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout), Some(motion_layout)],
        immediate_size: 0,
    });
    let make = |(vs, fs), layout, targets: &[Option<wgpu::ColorTargetState>]| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("effects"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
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
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let plain = make(
        ("vs_main", "fs_main"),
        &pipeline_layout,
        &particle_targets(false),
    );
    let motion = make(
        ("vs_motion", "fs_motion"),
        &motion_pipeline_layout,
        &motion_targets(),
    );
    (layout, plain, motion)
}
