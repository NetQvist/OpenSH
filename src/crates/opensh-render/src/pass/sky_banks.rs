//! Sky banks pass (`documentation/rendering/sky-banks.md`): the data's cloud banks' puffs
//! (`crate::sky_banks`) drawn as flat-lying sprites in the sky's rotation-only view, at a
//! quarter of the 3D image's resolution, summed order-free into one picture: rgb the
//! opacity-weighted colour, a the summed opacity (`shaders/sky_banks.wgsl`). The sky pass
//! lights it like the cloud deck and puts it in front of the sky and the deck
//! (`sky.wgsl` `sky_banked`), so the world stands in front of it. The banks the data
//! reflects are drawn a second time mirrored at the horizon into a picture of their own,
//! which the sea reads along its reflected rays (the ocean's group 3, `ocean.wgsl`
//! `reflected_banks`). Recorded before the forward pass, main view only; a bank whose
//! sphere (`SphereRadius`) misses a view is not placed for it.

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{sampler_entry, texture_entry, uniform_entry};
use crate::camera::Camera;
use crate::mipmap;
use crate::scene::{ColorSpace, TextureData};
use crate::sky_banks::{Puff, SkyBank, SkyBanks, bank_in_view, puffs};

/// The summed picture: rgb opacity × colour, a opacity.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The picture's resolution against the 3D image's (*our choice*: the puffs are soft and
/// overlap by the hundred overhead; a quarter keeps that overdraw cheap).
const DOWNSCALE: u32 = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BanksUniforms {
    /// The sky's view and projection (rotation only, the viewer at the origin).
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PuffRaw {
    position_size: [f32; 4],
    colour_opacity: [f32; 4],
    /// x the turn (radians), y the texture layer.
    turn_layer: [f32; 4],
}

/// Group 2 uniform of the sky pass (`sky.wgsl` `SkyBanksOn`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyBanksUniforms {
    on: [f32; 4],
}

/// Group 3 uniform of the sea (`ocean.wgsl` `SeaBanks`): the mirrored banks' picture.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SeaBanksUniforms {
    /// The mirrored picture's view (the sky's, after the mirror `y → −y`): an upward
    /// reflected direction lands where the picture holds the banks it sees.
    view_proj: [[f32; 4]; 4],
    /// x: 1 = drawn.
    on: [f32; 4],
}

/// What the main view's banks need of the frame being prepared.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BanksInput<'a> {
    pub camera: &'a Camera,
    pub aspect: f32,
    /// The 3D image's size.
    pub size: (u32, u32),
    /// The effects' clock (s).
    pub time: f64,
    /// The wake's colour (linear; the tables' `ShipWakeAboveWaterColor`).
    pub tint: Vec3,
    /// The sea is drawn: the banks the data reflects are drawn mirrored for it.
    pub sea: bool,
    /// The cloud banks are drawn (the clouds' setting is not Off); the aurora banks are
    /// drawn either way.
    pub clouds: bool,
}

#[derive(Debug)]
struct Target {
    size: (u32, u32),
    view: wgpu::TextureView,
    sky: wgpu::BindGroup,
    /// The mirrored banks' picture, its uniform and the sea's group 3 reading it.
    mirror_view: wgpu::TextureView,
    sea_uniforms: wgpu::Buffer,
    sea: wgpu::BindGroup,
}

#[derive(Debug)]
pub(crate) struct SkyBanksPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sky_layout: wgpu::BindGroupLayout,
    sky_off: wgpu::BindGroup,
    /// The sea's group 3 without the mirrored picture.
    sea_off: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    /// The mirrored draw's view.
    mirror_uniforms: wgpu::Buffer,
    /// The puffs' textures' groups (the view's, the mirrored view's), when banks are set.
    group: Option<(wgpu::BindGroup, wgpu::BindGroup)>,
    banks: Vec<SkyBank>,
    instances: wgpu::Buffer,
    capacity: usize,
    /// The view's puffs first, then the mirrored ones.
    count: u32,
    mirror_count: u32,
    target: Option<Target>,
    scratch: Vec<Puff>,
    raw: Vec<PuffRaw>,
    /// Drawn this frame; the mirrored picture too.
    run: bool,
    run_mirror: bool,
}

impl SkyBanksPass {
    /// `sky_layout`: the sky pipeline's group 2 (`ForwardPass::sky_banks_layout`), also the
    /// sea's group 3.
    pub fn new(device: &wgpu::Device, sky_layout: &wgpu::BindGroupLayout) -> Self {
        let vertex_fragment = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky banks"),
            entries: &[
                uniform_entry(0, vertex_fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                sampler_entry(2),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky_banks.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/sky_banks.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky banks"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky banks"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PuffRaw>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Float32x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: add,
                        alpha: add,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky banks"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let blank = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sky banks off"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let sky_off = sky_group(device, sky_layout, [0.0; 4], &blank, &sampler);
        let sea_off_uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sea banks off"),
            contents: bytemuck::bytes_of(&SeaBanksUniforms {
                view_proj: [[0.0; 4]; 4],
                on: [0.0; 4],
            }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sea_off = picture_group(device, sky_layout, &sea_off_uniforms, &blank, &sampler);
        let banks_uniforms = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<BanksUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let uniforms = banks_uniforms("sky banks");
        let mirror_uniforms = banks_uniforms("sky banks mirrored");
        Self {
            pipeline,
            layout,
            sky_layout: sky_layout.clone(),
            sky_off,
            sea_off,
            sampler,
            uniforms,
            mirror_uniforms,
            group: None,
            banks: Vec::new(),
            instances: instances(device, 1),
            capacity: 1,
            count: 0,
            mirror_count: 0,
            target: None,
            scratch: Vec::new(),
            raw: Vec::new(),
            run: false,
            run_mirror: false,
        }
    }

    /// Sets the data set's banks (`None`: none), uploading their textures.
    pub fn set(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, banks: Option<&SkyBanks>) {
        self.banks.clear();
        self.group = None;
        let Some(banks) = banks.filter(|b| !b.banks.is_empty() && !b.textures.is_empty()) else {
            return;
        };
        let first = &banks.textures[0];
        let (w, h) = (first.width.max(1), first.height.max(1));
        let layers = banks.textures.len() as u32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky bank puffs"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: layers,
            },
            mip_level_count: mipmap::mip_count(w, h),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        });
        for (layer, t) in banks.textures.iter().enumerate() {
            let pixels = resized(t, w, h);
            let mips = mipmap::generate(w, h, &pixels, ColorSpace::Srgb);
            let levels = std::iter::once((w, h, pixels.as_slice())).chain(
                mips.iter()
                    .map(|m| (m.width, m.height, m.pixels.as_slice())),
            );
            for (level, (lw, lh, data)) in levels.enumerate() {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: level as u32,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer as u32,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(lw * 4),
                        rows_per_image: Some(lh),
                    },
                    wgpu::Extent3d {
                        width: lw,
                        height: lh,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let group = |uniforms: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sky banks"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        self.group = Some((group(&self.uniforms), group(&self.mirror_uniforms)));
        self.banks = banks.banks.clone();
    }

    /// Gives the aurora banks this frame's strength (`crate::sky_banks::set_aurora`).
    pub fn set_aurora(&mut self, light: f32, opacity: f32) {
        crate::sky_banks::set_aurora(&mut self.banks, light, opacity);
    }

    /// Whether a data set's banks are set.
    pub fn has_banks(&self) -> bool {
        self.group.is_some()
    }

    /// Places this frame's puffs and writes them; `None`: not drawn.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        input: Option<BanksInput<'_>>,
    ) {
        self.run = false;
        self.run_mirror = false;
        // Clouds off and no aurora bank: nothing to draw, as with no banks.
        let Some(input) = input.filter(|i| {
            self.group.is_some() && (i.clouds || self.banks.iter().any(|b| b.aurora.is_some()))
        }) else {
            return;
        };
        if self.target.as_ref().is_none_or(|t| t.size != input.size) {
            self.target = Some(self.make_target(device, input.size));
        }
        let camera = input.camera;
        let view_proj =
            camera.projection(input.aspect) * Mat4::from_quat(camera.rotation.inverse());
        // The mirror at the horizon: a puff at `p` drawn where the sky's view shows the
        // direction `(p.x, −p.y, p.z)`, below the horizon where the flat sea reflects it.
        let mirror_proj = view_proj * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        let seen: Vec<(bool, bool)> = self
            .banks
            .iter()
            .map(|b| {
                let shown = input.clouds || b.aurora.is_some();
                (
                    shown && bank_in_view(b, view_proj),
                    shown && input.sea && b.reflected && bank_in_view(b, mirror_proj),
                )
            })
            .collect();
        puffs(
            &self.banks,
            |i| seen[i].0 || seen[i].1,
            input.time,
            input.tint,
            &mut self.scratch,
        );
        let raw = |p: &Puff| PuffRaw {
            position_size: p.position.extend(p.size).to_array(),
            colour_opacity: p.colour.extend(p.opacity).to_array(),
            turn_layer: [p.rotation, f32::from(p.texture), 0.0, 0.0],
        };
        self.raw.clear();
        let by_view = |p: &&Puff| seen[usize::from(p.bank)].0;
        self.raw
            .extend(self.scratch.iter().filter(by_view).map(raw));
        self.count = self.raw.len() as u32;
        let mirrored = |p: &&Puff| seen[usize::from(p.bank)].1;
        self.raw
            .extend(self.scratch.iter().filter(mirrored).map(raw));
        self.mirror_count = self.raw.len() as u32 - self.count;
        if self.raw.len() > self.capacity {
            self.capacity = self.raw.len().next_power_of_two();
            self.instances = instances(device, self.capacity);
        }
        if !self.raw.is_empty() {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.raw));
        }
        let u = BanksUniforms {
            view_proj: view_proj.to_cols_array_2d(),
        };
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        self.run = true;
        // The mirrored picture whenever the sea is drawn and a bank is reflected (the sea
        // reads it as the reflected sky's banks; none in view: a clear picture).
        if input.sea && self.banks.iter().any(|b| b.reflected) {
            let m = BanksUniforms {
                view_proj: mirror_proj.to_cols_array_2d(),
            };
            queue.write_uniform(&self.mirror_uniforms, 0, bytemuck::bytes_of(&m));
            if let Some(t) = &self.target {
                let sea = SeaBanksUniforms {
                    view_proj: mirror_proj.to_cols_array_2d(),
                    on: [1.0, 0.0, 0.0, 0.0],
                };
                queue.write_uniform(&t.sea_uniforms, 0, bytemuck::bytes_of(&sea));
            }
            self.run_mirror = true;
        }
    }

    /// Records the puffs into the picture when drawn this frame, and the mirrored ones
    /// into the sea's picture.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder) {
        let (true, Some(t), Some((group, mirror_group))) = (self.run, &self.target, &self.group)
        else {
            return;
        };
        self.record_picture(encoder, &t.view, group, 0..self.count, "sky banks");
        if self.run_mirror {
            let end = self.count + self.mirror_count;
            let label = "sky banks mirrored";
            self.record_picture(
                encoder,
                &t.mirror_view,
                mirror_group,
                self.count..end,
                label,
            );
        }
    }

    fn record_picture(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        group: &wgpu::BindGroup,
        puffs: std::ops::Range<u32>,
        label: &str,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if puffs.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, puffs);
    }

    /// The sky pass's group 2: the banks' picture for the main view when drawn this frame.
    pub fn sky_group(&self, main: bool) -> &wgpu::BindGroup {
        match (&self.target, main && self.run) {
            (Some(t), true) => &t.sky,
            _ => &self.sky_off,
        }
    }

    /// The sea's group 3: the mirrored banks' picture for the main view when drawn this
    /// frame.
    pub fn sea_group(&self, main: bool) -> &wgpu::BindGroup {
        match (&self.target, main && self.run_mirror) {
            (Some(t), true) => &t.sea,
            _ => &self.sea_off,
        }
    }

    fn make_target(&self, device: &wgpu::Device, size: (u32, u32)) -> Target {
        let picture = |label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0.div_ceil(DOWNSCALE).max(1),
                        height: size.1.div_ceil(DOWNSCALE).max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let view = picture("sky banks");
        let on = [1.0, 1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0];
        let sky = sky_group(device, &self.sky_layout, on, &view, &self.sampler);
        let mirror_view = picture("sky banks mirrored");
        let sea_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sea banks"),
            size: std::mem::size_of::<SeaBanksUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sea = picture_group(
            device,
            &self.sky_layout,
            &sea_uniforms,
            &mirror_view,
            &self.sampler,
        );
        Target {
            size,
            view,
            sky,
            mirror_view,
            sea_uniforms,
            sea,
        }
    }
}

fn instances(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sky bank puffs"),
        size: (capacity.max(1) * std::mem::size_of::<PuffRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// `t`'s pixels at `w` × `h` (nearest texel; the packs' puff textures share one size).
fn resized(t: &TextureData, w: u32, h: u32) -> Vec<u8> {
    if t.width == w && t.height == h {
        return t.pixels.clone();
    }
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let sy = (y * t.height / h).min(t.height - 1);
        for x in 0..w {
            let sx = (x * t.width / w).min(t.width - 1);
            let i = ((sy * t.width + sx) * 4) as usize;
            out.extend_from_slice(&t.pixels[i..i + 4]);
        }
    }
    out
}

/// A sky pass group 2: its uniform and the picture it reads.
fn sky_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    on: [f32; 4],
    picture: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky banks on"),
        contents: bytemuck::bytes_of(&SkyBanksUniforms { on }),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    picture_group(device, layout, &buffer, picture, sampler)
}

/// A group of the sky's group 2 layout (the sky pass's, or the sea's group 3): a uniform
/// and the picture it reads.
fn picture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    picture: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky banks on"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(picture),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// The sky pass's group 2 layout (`sky.wgsl` `sky_banks`), also the sea's group 3
/// (`ocean.wgsl` `sea_banks`).
pub(crate) fn sky_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky banks on"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
            texture_entry(1, true),
            sampler_entry(2),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_records_are_whole_vec4s() {
        assert_eq!(std::mem::size_of::<PuffRaw>(), 48);
        assert_eq!(std::mem::size_of::<BanksUniforms>(), 64);
        // `ocean.wgsl` `SeaBanks`: a mat4x4 and a vec4.
        assert_eq!(std::mem::size_of::<SeaBanksUniforms>(), 80);
    }
}
