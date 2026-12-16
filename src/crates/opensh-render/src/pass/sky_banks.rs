//! Sky banks pass (`documentation/rendering/sky-banks.md`): the data's cloud banks' puffs
//! (`crate::sky_banks`) drawn as camera-facing sprites in the sky's rotation-only view, at a
//! quarter of the 3D image's resolution, summed order-free into one picture: rgb the
//! opacity-weighted colour, a the summed opacity (`shaders/sky_banks.wgsl`). The sky pass
//! lights it like the cloud deck and puts it in front of the sky and the deck
//! (`sky.wgsl` `sky_banked`), so the world stands in front of it. Recorded before the
//! forward pass, main view only.

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{sampler_entry, texture_entry, uniform_entry};
use crate::camera::Camera;
use crate::mipmap;
use crate::scene::{ColorSpace, TextureData};
use crate::sky_banks::{Puff, SkyBank, SkyBanks, puffs};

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
    /// The view's right and up axes (world).
    right: [f32; 4],
    up: [f32; 4],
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
}

#[derive(Debug)]
struct Target {
    size: (u32, u32),
    view: wgpu::TextureView,
    sky: wgpu::BindGroup,
}

#[derive(Debug)]
pub(crate) struct SkyBanksPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sky_layout: wgpu::BindGroupLayout,
    sky_off: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    /// The puffs' textures' group, when banks are set.
    group: Option<wgpu::BindGroup>,
    banks: Vec<SkyBank>,
    instances: wgpu::Buffer,
    capacity: usize,
    count: u32,
    target: Option<Target>,
    scratch: Vec<Puff>,
    raw: Vec<PuffRaw>,
    /// Drawn this frame.
    run: bool,
}

impl SkyBanksPass {
    /// `sky_layout`: the sky pipeline's group 2 (`ForwardPass::sky_banks_layout`).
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
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky banks"),
            size: std::mem::size_of::<BanksUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            sky_layout: sky_layout.clone(),
            sky_off,
            sampler,
            uniforms,
            group: None,
            banks: Vec::new(),
            instances: instances(device, 1),
            capacity: 1,
            count: 0,
            target: None,
            scratch: Vec::new(),
            raw: Vec::new(),
            run: false,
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
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky banks"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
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
        }));
        self.banks = banks.banks.clone();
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
        let Some(input) = input.filter(|_| self.group.is_some()) else {
            return;
        };
        if self.target.as_ref().is_none_or(|t| t.size != input.size) {
            self.target = Some(self.make_target(device, input.size));
        }
        puffs(&self.banks, input.time, input.tint, &mut self.scratch);
        self.raw.clear();
        self.raw.extend(self.scratch.iter().map(|p| PuffRaw {
            position_size: p.position.extend(p.size).to_array(),
            colour_opacity: p.colour.extend(p.opacity).to_array(),
            turn_layer: [p.rotation, f32::from(p.texture), 0.0, 0.0],
        }));
        if self.raw.len() > self.capacity {
            self.capacity = self.raw.len().next_power_of_two();
            self.instances = instances(device, self.capacity);
        }
        self.count = self.raw.len() as u32;
        if self.count > 0 {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.raw));
        }
        let camera = input.camera;
        let u = BanksUniforms {
            view_proj: (camera.projection(input.aspect)
                * Mat4::from_quat(camera.rotation.inverse()))
            .to_cols_array_2d(),
            right: (camera.rotation * Vec3::X).extend(0.0).to_array(),
            up: (camera.rotation * Vec3::Y).extend(0.0).to_array(),
        };
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        self.run = true;
    }

    /// Records the puffs into the picture when drawn this frame.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder) {
        let (true, Some(t), Some(group)) = (self.run, &self.target, &self.group) else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sky banks"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
    }

    /// The sky pass's group 2: the banks' picture for the main view when drawn this frame.
    pub fn sky_group(&self, main: bool) -> &wgpu::BindGroup {
        match (&self.target, main && self.run) {
            (Some(t), true) => &t.sky,
            _ => &self.sky_off,
        }
    }

    fn make_target(&self, device: &wgpu::Device, size: (u32, u32)) -> Target {
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sky banks"),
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
            .create_view(&Default::default());
        let on = [1.0, 1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0];
        let sky = sky_group(device, &self.sky_layout, on, &view, &self.sampler);
        Target { size, view, sky }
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
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky banks on"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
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

/// The sky pass's group 2 layout (`sky.wgsl` `sky_banks`).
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
        assert_eq!(std::mem::size_of::<BanksUniforms>(), 96);
    }
}
