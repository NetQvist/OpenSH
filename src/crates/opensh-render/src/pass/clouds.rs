//! Volumetric clouds pass (`documentation/rendering/clouds.md`): the main view's cloud layer
//! ray-marched at half resolution (`shaders/clouds.wgsl` `fs_march`), then blended with the
//! reprojected previous result (`fs_resolve`) into one of two history pictures, which the sky
//! pass composites over the sky (`sky.wgsl` `sky_clouded`). Recorded before the forward
//! pass. The tiling noise volumes are made once on the GPU (`shaders/cloud_noise.wgsl`).
//!
//! A frame with the same inputs as the last (a still re-rendered: headless screenshots)
//! keeps the last picture, so it is drawn alike; a frame without a usable history (the
//! first, after a cut or a resize) marches with more steps and filters the result.

use glam::{DVec3, Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{sampler_entry, texture_entry, uniform_entry};
use crate::camera::Camera;
use crate::weather::{CloudVolume, WeatherUniforms};

/// The march's picture: rgb the clouds' light, a their transmittance.
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// r the share hidden weighted by the air in front, g the mean distance (km).
const AUX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// Edge of the base noise volume and of the detail noise volume (texels).
const BASE_NOISE_SIZE: u32 = 64;
const DETAIL_NOISE_SIZE: u32 = 32;
/// View march steps with a history to blend into, and without one. *Our fit* (cost and
/// noise at 1920 × 1080).
const STEPS: u32 = 40;
const STEPS_FRESH: u32 = 96;
/// Share of a new frame in the accumulated picture. *Our fit*.
const HISTORY_BLEND: f32 = 0.12;
/// One repeat of the base and of the detail noise (m), rounded to whole repeats per cloud
/// map tile so the noise tiles with the map. *Our fit*.
const BASE_NOISE_M: f32 = 3200.0;
const DETAIL_NOISE_M: f32 = 800.0;
/// Thickness of the data's clear-weather layer as a sheet at the base (m). *Our fit*.
const THIN_LAYER_M: f32 = 250.0;
/// A camera turn or move beyond these between frames is a cut (no history).
const CUT_COS: f32 = 0.85;
const CUT_MOVE_M: f64 = 1000.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct CloudsUniforms {
    prev_view_proj: [[f32; 4]; 4],
    prev_cam: [f32; 4],
    size: [f32; 4],
    layer: [f32; 4],
    light_dir: [f32; 4],
    light: [f32; 4],
    shape: [f32; 4],
}

/// Group 1 uniform of the sky pass (`sky.wgsl` `SkyClouds`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyCloudsUniforms {
    on: [f32; 4],
}

/// What the main view's clouds need of the frame being prepared.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CloudsInput<'a> {
    pub camera: &'a Camera,
    pub aspect: f32,
    /// The render origin (world, m).
    pub origin: DVec3,
    /// The 3D image's size.
    pub size: (u32, u32),
    pub weather: &'a WeatherUniforms,
    pub volume: &'a CloudVolume,
    /// The data's cloud layer (`WeatherUniforms::layer`, set after the weather's uniforms):
    /// the volume's coverage under the data's sky.
    pub layer: [f32; 4],
    /// The data's sky block of the frame (`data_sky::DataSkyUniforms`): the volume's fog
    /// under the data's sky (the clouds fog, the tables' `FogColor`) and hue; only part of
    /// the picture's key (the march reads the frame's own block).
    pub data_sky: crate::data_sky::DataSkyUniforms,
}

/// What the pass does this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    /// Not drawn: the sky shows the flat deck.
    Off,
    /// The same inputs as the last frame: its picture is kept.
    Keep,
    /// March and resolve.
    March,
}

/// The previous marched frame's view.
#[derive(Debug, Clone, Copy)]
struct PrevView {
    rotation_view_proj: Mat4,
    world_eye: DVec3,
    forward: Vec3,
}

#[derive(Debug)]
struct Targets {
    /// The 3D image's size (the pictures are half of it, rounded up).
    size: (u32, u32),
    raw: [wgpu::TextureView; 2],
    /// Per history picture: what reads it as the history and writes the other.
    resolve: [wgpu::BindGroup; 2],
    /// Per history picture: the sky pass's group reading it.
    sky: [wgpu::BindGroup; 2],
    /// Per history picture: colour and aux views (the resolve's attachments).
    history: [[wgpu::TextureView; 2]; 2],
}

#[derive(Debug)]
pub(crate) struct CloudsPass {
    /// Compute shaders are available (else the sky keeps the flat deck).
    available: bool,
    resolve_layout: wgpu::BindGroupLayout,
    march: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    march_group: wgpu::BindGroup,
    /// The noise volumes' compute work until it has run.
    noise_work: Option<(
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
        wgpu::BindGroup,
    )>,
    uniforms: wgpu::Buffer,
    history_sampler: wgpu::Sampler,
    sky_layout: wgpu::BindGroupLayout,
    sky_off: wgpu::BindGroup,
    targets: Option<Targets>,
    /// The history picture holding the latest result.
    current: usize,
    /// A result exists in `current`.
    has_result: bool,
    prev: Option<PrevView>,
    /// The last marched frame's inputs.
    key: Vec<u8>,
    frame: u32,
    run: Run,
}

impl CloudsPass {
    /// `sky_layout`: the sky pipeline's group 1 (`ForwardPass::sky_clouds_layout`).
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        sky_layout: &wgpu::BindGroupLayout,
        compute: bool,
    ) -> Self {
        let (march_layout, resolve_layout) = march_layouts(device);
        let (march, resolve) =
            march_pipelines(device, frame_layout, (&march_layout, &resolve_layout));
        let (base, detail) = noise_volumes(device);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds uniforms"),
            size: std::mem::size_of::<CloudsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let march_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds march"),
            layout: &march_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&base),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&detail),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&noise_sampler),
                },
            ],
        });
        let noise_work = compute.then(|| noise_work(device, &base, &detail));
        let history_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds history"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let blank = |label| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            t.create_view(&Default::default())
        };
        let sky_off = sky_group(
            device,
            sky_layout,
            [0.0; 4],
            (&blank("clouds off"), &blank("clouds off aux")),
            &history_sampler,
        );
        Self {
            available: compute,
            resolve_layout,
            march,
            resolve,
            march_group,
            noise_work,
            uniforms,
            history_sampler,
            sky_layout: sky_layout.clone(),
            sky_off,
            targets: None,
            current: 0,
            has_result: false,
            prev: None,
            key: Vec::new(),
            frame: 0,
            run: Run::Off,
        }
    }

    /// Drops the picture and its history: the next frame marches afresh (the data's cloud
    /// textures or the cloud dome changed; they are not in the frame's inputs).
    pub fn invalidate(&mut self) {
        self.has_result = false;
        self.prev = None;
    }

    /// Decides this frame's work and writes its uniforms; `None`: no volumetric clouds
    /// (the history is dropped).
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        input: Option<CloudsInput<'_>>,
    ) {
        let Some(input) = input.filter(|i| self.available && i.weather.cloud_map[3] > 0.5) else {
            self.run = Run::Off;
            self.prev = None;
            self.has_result = false;
            return;
        };
        let half = (input.size.0.div_ceil(2), input.size.1.div_ceil(2));
        if self.targets.as_ref().is_none_or(|t| t.size != input.size) {
            self.targets = Some(self.make_targets(device, input.size));
            self.has_result = false;
            self.prev = None;
        }
        let camera = input.camera;
        let world_eye = input.origin + camera.position.as_dvec3();
        let rotation_view_proj =
            camera.projection(input.aspect) * Mat4::from_quat(camera.rotation.inverse());
        let key = frame_key(&input, world_eye);
        if self.has_result && key == self.key {
            self.run = Run::Keep;
            return;
        }
        let forward = camera.forward();
        let history = self.has_result
            && self.prev.is_some_and(|p| {
                p.forward.dot(forward) > CUT_COS && p.world_eye.distance(world_eye) < CUT_MOVE_M
            });
        let prev = self.prev.filter(|_| history);
        let prev_cam = prev.map_or(Vec3::ZERO, |p| (p.world_eye - world_eye).as_vec3());
        let v = input.volume;
        let tile = 1.0 / input.weather.cloud_map[2].max(1e-9);
        let repeats = |m: f32| (tile / m).round().max(1.0);
        self.frame = self.frame.wrapping_add(1);
        let u = CloudsUniforms {
            prev_view_proj: prev
                .map_or(Mat4::IDENTITY, |p| p.rotation_view_proj)
                .to_cols_array_2d(),
            prev_cam: prev_cam.extend(if history { 1.0 } else { 0.0 }).to_array(),
            size: [
                half.0 as f32,
                half.1 as f32,
                1.0 / half.0 as f32,
                1.0 / half.1 as f32,
            ],
            layer: [
                input.weather.clouds[1],
                v.thickness_m.max(1.0),
                v.extinction,
                (self.frame % 1024) as f32,
            ],
            light_dir: v
                .light_dir
                .extend(if history { STEPS } else { STEPS_FRESH } as f32)
                .to_array(),
            light: v.light.extend(HISTORY_BLEND).to_array(),
            shape: [
                repeats(BASE_NOISE_M),
                repeats(DETAIL_NOISE_M),
                THIN_LAYER_M,
                input.weather.clouds[3],
            ],
        };
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        self.prev = Some(PrevView {
            rotation_view_proj,
            world_eye,
            forward,
        });
        self.key = key;
        self.run = Run::March;
    }

    /// Records the noise (once), the march and the resolve when this frame needs them.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, frame_group: &wgpu::BindGroup) {
        if self.run != Run::March {
            return;
        }
        let Some(t) = &self.targets else { return };
        if let Some((base, detail, group)) = self.noise_work.take() {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("cloud noise"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &group, &[]);
            pass.set_pipeline(&base);
            let n = BASE_NOISE_SIZE.div_ceil(4);
            pass.dispatch_workgroups(n, n, n);
            pass.set_pipeline(&detail);
            let n = DETAIL_NOISE_SIZE.div_ceil(4);
            pass.dispatch_workgroups(n, n, n);
        }
        fn attachments(
            views: &[wgpu::TextureView; 2],
        ) -> Vec<Option<wgpu::RenderPassColorAttachment<'_>>> {
            views
                .iter()
                .map(|view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                })
                .collect()
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds march"),
                color_attachments: &attachments(&t.raw),
                ..Default::default()
            });
            pass.set_pipeline(&self.march);
            pass.set_bind_group(0, frame_group, &[]);
            pass.set_bind_group(1, &self.march_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let next = 1 - self.current;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds resolve"),
                color_attachments: &attachments(&t.history[next]),
                ..Default::default()
            });
            pass.set_pipeline(&self.resolve);
            pass.set_bind_group(0, frame_group, &[]);
            pass.set_bind_group(1, &t.resolve[self.current], &[]);
            pass.draw(0..3, 0..1);
        }
        self.current = next;
        self.has_result = true;
    }

    /// The sky pass's group 1: the latest clouds picture for the main view when drawn this
    /// frame, else the flat deck's.
    pub fn sky_group(&self, main: bool) -> &wgpu::BindGroup {
        match (
            &self.targets,
            main && self.run != Run::Off && self.has_result,
        ) {
            (Some(t), true) => &t.sky[self.current],
            _ => &self.sky_off,
        }
    }

    fn make_targets(&self, device: &wgpu::Device, size: (u32, u32)) -> Targets {
        let (w, h) = (size.0.div_ceil(2), size.1.div_ceil(2));
        let picture = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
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
                .create_view(&Default::default())
        };
        let raw = [
            picture("clouds march", COLOR_FORMAT),
            picture("clouds march aux", AUX_FORMAT),
        ];
        let history = [0, 1].map(|_| {
            [
                picture("clouds", COLOR_FORMAT),
                picture("clouds aux", AUX_FORMAT),
            ]
        });
        fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(v)
        }
        let resolve = [0, 1].map(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("clouds resolve"),
                layout: &self.resolve_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: view(&raw[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: view(&raw[1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: view(&history[i][0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: view(&history[i][1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::Sampler(&self.history_sampler),
                    },
                ],
            })
        });
        // (Both pictures span the 3D image in texture coordinates.)
        let on = [1.0, 1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0];
        let sky = [0, 1].map(|i| {
            sky_group(
                device,
                &self.sky_layout,
                on,
                (&history[i][0], &history[i][1]),
                &self.history_sampler,
            )
        });
        Targets {
            size,
            raw,
            resolve,
            sky,
            history,
        }
    }
}

/// A sky pass group: its uniform and the picture it reads.
fn sky_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    on: [f32; 4],
    (color, aux): (&wgpu::TextureView, &wgpu::TextureView),
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky clouds"),
        contents: bytemuck::bytes_of(&SkyCloudsUniforms { on }),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky clouds"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(color),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(aux),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// The compute pipelines and group that fill the noise volumes.
fn noise_work(
    device: &wgpu::Device,
    base: &wgpu::TextureView,
    detail: &wgpu::TextureView,
) -> (
    wgpu::ComputePipeline,
    wgpu::ComputePipeline,
    wgpu::BindGroup,
) {
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: wgpu::TextureFormat::Rgba8Unorm,
            view_dimension: wgpu::TextureViewDimension::D3,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cloud noise"),
        entries: &[storage(0), storage(1)],
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloud_noise.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/cloud_noise.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cloud noise"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let make = |entry| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud noise"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cloud noise"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(base),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(detail),
            },
        ],
    });
    (make("cs_base"), make("cs_detail"), group)
}

/// The inputs that decide the clouds' picture, as bytes (equal bytes: the same picture).
fn frame_key(input: &CloudsInput<'_>, world_eye: DVec3) -> Vec<u8> {
    let c = input.camera;
    let mut key = Vec::with_capacity(
        256 + std::mem::size_of::<WeatherUniforms>()
            + std::mem::size_of::<crate::data_sky::DataSkyUniforms>(),
    );
    key.extend_from_slice(bytemuck::bytes_of(&world_eye.to_array()));
    key.extend_from_slice(bytemuck::bytes_of(&c.rotation.to_array()));
    key.extend_from_slice(bytemuck::bytes_of(&[
        c.fov_y,
        input.aspect,
        c.position.y,
        input.size.0 as f32,
        input.size.1 as f32,
    ]));
    key.extend_from_slice(bytemuck::bytes_of(input.weather));
    let v = input.volume;
    key.extend_from_slice(bytemuck::bytes_of(&[
        v.light_dir.x,
        v.light_dir.y,
        v.light_dir.z,
        v.light.x,
        v.light.y,
        v.light.z,
        v.thickness_m,
        v.extinction,
    ]));
    key.extend_from_slice(bytemuck::bytes_of(&input.layer));
    key.extend_from_slice(bytemuck::bytes_of(&input.data_sky));
    key
}

/// The march and resolve passes' bind group layouts.
fn march_layouts(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let volume_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: fragment,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        },
        count: None,
    };
    let march_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("clouds march"),
        entries: &[
            uniform_entry(0, fragment),
            volume_entry(1),
            volume_entry(2),
            sampler_entry(3),
        ],
    });
    let resolve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("clouds resolve"),
        entries: &[
            uniform_entry(0, fragment),
            texture_entry(4, false),
            texture_entry(5, false),
            texture_entry(6, true),
            texture_entry(7, true),
            sampler_entry(8),
        ],
    });
    (march_layout, resolve_layout)
}

/// The march and resolve pipelines.
fn march_pipelines(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    (march_layout, resolve_layout): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("clouds.wgsl"),
        source: wgpu::ShaderSource::Wgsl(with_frame!("clouds.wgsl").into()),
    });
    let pipeline = |label, layout: &wgpu::BindGroupLayout, entry| {
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(frame_layout), Some(layout)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into()), Some(AUX_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let march = pipeline("clouds march", march_layout, "fs_march");
    let resolve = pipeline("clouds resolve", resolve_layout, "fs_resolve");
    (march, resolve)
}

/// The base and detail noise volumes' views (filled by the noise work).
fn noise_volumes(device: &wgpu::Device) -> (wgpu::TextureView, wgpu::TextureView) {
    let volume = |label, size| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let base = volume("cloud noise base", BASE_NOISE_SIZE).create_view(&Default::default());
    let detail = volume("cloud noise detail", DETAIL_NOISE_SIZE).create_view(&Default::default());
    (base, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniforms_are_whole_vec4s() {
        assert_eq!(std::mem::size_of::<CloudsUniforms>() % 16, 0);
        assert_eq!(std::mem::size_of::<CloudsUniforms>(), 4 * 16 + 6 * 16);
    }
}
