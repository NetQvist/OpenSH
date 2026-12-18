//! Volumetric clouds pass (`documentation/rendering/clouds.md`): the cloud layer ray-marched
//! for a view (`shaders/clouds_march.wgsl` `fs_march`) and built up over frames from the
//! reprojected previous result (`fs_resolve`) into a half-resolution picture, which the sky
//! pass composites over the sky (`sky.wgsl` `sky_clouded`). Recorded before the forward
//! pass. Three such views ([`view::CloudView`]): the main view, the secondary view, and a
//! panorama round the main camera that the sea's reflection reads; and the Beer shadow map
//! marched towards the light ([`shadow::ShadowMap`]) for the clouds' shadows and the fog's
//! light shafts. The panorama and the shadow map are bound in the frame group
//! (`weather.wgsl` `wx_volume_*`, [`CloudsPass::volume_views`]). The tiling noise volumes are
//! made once on the GPU (`shaders/cloud_noise.wgsl`), the jitter's blue noise once on the
//! CPU ([`blue_noise`]).
//!
//! A frame with the same inputs as the last (a still re-rendered: headless screenshots)
//! keeps the last picture, so it is drawn alike; a frame without a usable history (the
//! first, after a cut, a resize or a jump of the weather) marches every pixel with more
//! steps and filters the result.

use glam::{DVec2, DVec3, Vec3};
use wgpu::util::DeviceExt;

use super::{sampler_entry, texture_entry, uniform_entry};
use crate::camera::Camera;
use crate::weather::{CloudVolume, WeatherUniforms};

mod blue_noise;
mod noise;
mod pano;
mod shadow;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use shadow::EXTENT_M as SHADOW_EXTENT_M;
use shadow::ShadowMap;
use view::{CloudView, Projection, ViewPlan};

/// The march's picture: rgb the clouds' light, a their transmittance.
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// r the share hidden weighted by the air in front, g the mean distance (km).
const AUX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// View march steps: every pixel with a history to blend into, every pixel without one, and
/// one pixel of each 2 × 2 block. *Our fit* (cost and noise at 1920 × 1080).
const STEPS: u32 = 40;
const STEPS_FRESH: u32 = 96;
const STEPS_QUARTER: u32 = 48;
/// Share of a new frame in the accumulated picture when every pixel is marched, and of a
/// pixel's new value when one pixel of each block is. *Our fit*.
const HISTORY_BLEND: f32 = 0.12;
const QUARTER_BLEND: f32 = 0.4;
/// One repeat of the base and of the detail noise (m), rounded to whole repeats per cloud
/// map tile so the noise tiles with the map. *Our fit*.
const BASE_NOISE_M: f32 = 3200.0;
const DETAIL_NOISE_M: f32 = 170.0;
/// Thickness of the data's clear-weather layer as a sheet at the base (m). *Our fit*.
const THIN_LAYER_M: f32 = 250.0;
/// A camera turn or move beyond these between frames is a cut (no history).
const CUT_COS: f32 = 0.85;
const CUT_MOVE_M: f64 = 1000.0;
/// A camera turn (1°) or move beyond these between frames marches every pixel of the
/// picture again, as before the block march: its history then only smooths. *Our fit*
/// (ghosting through sparse clouds in a fast turn; `gpu_clouds_fast_turn_marches_in_full`).
const FAST_TURN_COS: f32 = 0.999_85;
const FAST_MOVE_M: f64 = 30.0;
/// The narrowest picture marched by blocks (pixels): a small secondary view marches every
/// pixel (the blocks would show, and it costs little).
const QUARTER_MIN_WIDTH: u32 = 400;
/// The panorama's size (bearing × height, `weather.wgsl` `wx_pano_uv`) and its march steps
/// by blocks and afresh. *Our fit*.
const PANO_SIZE: (u32, u32) = (512, 128);
const PANO_STEPS: u32 = 32;
const PANO_STEPS_FRESH: u32 = 64;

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
    jitter: [f32; 4],
    storm: [f32; 4],
}

impl CloudsUniforms {
    /// The layer, light and shape of `input`; the view's own fields zero.
    fn of(input: &CloudsInput<'_>) -> Self {
        let v = input.volume;
        let tile = 1.0 / input.weather.cloud_map[2].max(1e-9);
        let repeats = |m: f32| (tile / m).round().max(1.0);
        Self {
            prev_view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            prev_cam: [0.0; 4],
            size: [1.0, 1.0, 1.0, 0.0],
            layer: [
                input.weather.clouds[1],
                v.thickness_m.max(1.0),
                v.extinction,
                0.0,
            ],
            light_dir: v.light_dir.extend(STEPS as f32).to_array(),
            light: v.light.extend(HISTORY_BLEND).to_array(),
            shape: [
                repeats(BASE_NOISE_M),
                repeats(DETAIL_NOISE_M),
                THIN_LAYER_M,
                input.weather.clouds[3],
            ],
            jitter: [0.0; 4],
            storm: [v.storm, 0.0, 0.0, 0.0],
        }
    }
}

/// Group 1 uniform of the sky pass (`sky.wgsl` `SkyClouds`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyCloudsUniforms {
    on: [f32; 4],
}

/// What a view's clouds need of the frame being prepared.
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
    /// under the data's sky (the clouds fog, the tables' `FogColor`) and colour; only part
    /// of the picture's key (the march reads the frame's own block).
    pub data_sky: crate::data_sky::DataSkyUniforms,
    /// The view's camera is under water: its own picture is not marched (the shadow map
    /// and the panorama are).
    pub under_water: bool,
}

impl CloudsInput<'_> {
    fn world_eye(&self) -> DVec3 {
        self.origin + self.camera.position.as_dvec3()
    }
}

/// The inputs that change slowly in play: a jump of one of them between frames (a new
/// weather set, a clock stepped) is a cut for everything built up over frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slow {
    clouds: [f32; 4],
    layer: [f32; 4],
    light_dir: Vec3,
    light: f32,
    /// The cloud map's offset (tiles) and a tile's length (m).
    offset: DVec2,
    tile: f64,
    thickness: f32,
    storm: f32,
}

impl Slow {
    fn of(input: &CloudsInput<'_>) -> Self {
        let w = input.weather;
        Self {
            clouds: w.clouds,
            layer: input.layer,
            light_dir: input.volume.light_dir,
            light: input.volume.light.max_element(),
            offset: DVec2::new(f64::from(w.cloud_map[0]), f64::from(w.cloud_map[1])),
            tile: 1.0 / f64::from(w.cloud_map[2].max(1e-9)),
            thickness: input.volume.thickness_m,
            storm: input.volume.storm,
        }
    }

    /// Whether `now` is a jump from `self`: more cover, base, depth, light or drift between
    /// two frames than play gives.
    fn jumped(&self, now: &Self) -> bool {
        let rel = |a: f32, b: f32, tol: f32| (a - b).abs() > tol * a.abs().max(b.abs()).max(1e-6);
        let wrapped = |d: f64| {
            let d = d.abs() % 1.0;
            d.min(1.0 - d)
        };
        let drift = DVec2::new(
            wrapped(self.offset.x - now.offset.x),
            wrapped(self.offset.y - now.offset.y),
        )
        .length()
            * self.tile;
        (self.clouds[0] - now.clouds[0]).abs() > 0.02
            || (self.clouds[1] - now.clouds[1]).abs() > 20.0
            || rel(self.clouds[2], now.clouds[2], 0.05)
            || (self.clouds[3] - now.clouds[3]).abs() > 0.02
            || (self.layer[0] - now.layer[0]).abs() > 0.5
            || (self.layer[1] - now.layer[1]).abs() > 0.02
            || rel(self.layer[2], now.layer[2], 0.05)
            || (self.layer[3] - now.layer[3]).abs() > 0.5
            || self.light_dir.dot(now.light_dir) < 0.9998
            || rel(self.light, now.light, 0.1)
            || rel(self.tile as f32, now.tile as f32, 0.01)
            || rel(self.thickness, now.thickness, 0.05)
            || (self.storm - now.storm).abs() > 0.02
            || drift > 500.0
    }
}

/// What the views and the shadow map share: layouts, pipelines, the noise and samplers.
#[derive(Debug)]
struct Shared {
    march_layout: wgpu::BindGroupLayout,
    resolve_layout: wgpu::BindGroupLayout,
    march: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    base: wgpu::TextureView,
    detail: wgpu::TextureView,
    blue: wgpu::TextureView,
    noise_sampler: wgpu::Sampler,
    history_sampler: wgpu::Sampler,
    sky_layout: wgpu::BindGroupLayout,
}

impl Shared {
    /// A uniform buffer for a march and its group 1 (the noise volumes with it).
    fn march_group(&self, device: &wgpu::Device, label: &str) -> (wgpu::Buffer, wgpu::BindGroup) {
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<CloudsUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(v)
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.march_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: view(&self.base),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: view(&self.detail),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: view(&self.blue),
                },
            ],
        });
        (uniforms, group)
    }
}

#[derive(Debug)]
pub(crate) struct CloudsPass {
    /// Compute shaders are available (else the sky keeps the flat deck).
    available: bool,
    shared: Shared,
    /// The noise volumes' compute work until it has run.
    noise_work: Option<noise::NoiseWork>,
    /// The blue-noise volume until its values are written (before the first march).
    blue_noise: Option<wgpu::Texture>,
    main: CloudView,
    secondary: CloudView,
    /// The clouds round the main camera, for the sea's reflection.
    pano: CloudView,
    /// The panorama as the frame group binds it (the latest result, with mip levels).
    pano_out: pano::PanoOut,
    shadow: ShadowMap,
    sky_off: wgpu::BindGroup,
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clouds.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                with_frame!("clouds.wgsl", "clouds_march.wgsl").into(),
            ),
        });
        let targets = [Some(COLOR_FORMAT.into()), Some(AUX_FORMAT.into())];
        let march = pipeline(
            device,
            &module,
            (frame_layout, &march_layout),
            ("clouds march", "fs_march"),
            &targets,
        );
        let resolve = pipeline(
            device,
            &module,
            (frame_layout, &resolve_layout),
            ("clouds resolve", "fs_resolve"),
            &targets,
        );
        let (base, detail) = noise::noise_volumes(device);
        let blue = blue_noise::texture(device);
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let noise_work = compute.then(|| noise::noise_work(device, &base, &detail));
        let history_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds history"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shared = Shared {
            march_layout,
            resolve_layout,
            march,
            resolve,
            base,
            detail,
            blue: blue.create_view(&Default::default()),
            noise_sampler,
            history_sampler,
            sky_layout: sky_layout.clone(),
        };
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
            &shared.history_sampler,
        );
        Self {
            available: compute,
            main: CloudView::new(device, &shared, Projection::Camera),
            secondary: CloudView::new(device, &shared, Projection::Camera),
            pano: CloudView::new(device, &shared, Projection::Panorama),
            pano_out: pano::PanoOut::new(device),
            shadow: ShadowMap::new(device, &shared, &module, frame_layout),
            shared,
            noise_work,
            blue_noise: Some(blue),
            sky_off,
        }
    }

    /// The frame group's views of the shared maps: the Beer shadow map (binding 16) and the
    /// panorama (binding 17). Fixed for the pass's life.
    pub fn volume_views(&self) -> (&wgpu::TextureView, &wgpu::TextureView) {
        (self.shadow.view(), self.pano_out.view())
    }

    /// Drops the pictures and their histories: the next frame marches afresh (the data's
    /// cloud textures or the cloud dome changed; they are not in the frame's inputs).
    pub fn invalidate(&mut self) {
        self.main.drop_history();
        self.secondary.drop_history();
        self.pano.drop_history();
        self.shadow.off();
    }

    /// Decides this frame's work for the view (`main`: the main view, with the shadow map
    /// and the panorama; else the secondary view, drawn before the main frame) and writes
    /// its uniforms; `None`: no volumetric clouds in this view (its history is dropped).
    /// Returns the frame's block of the shared maps (`gpu::FrameUniforms::cloud_volume`):
    /// the main frame's as it will be drawn, the secondary view's as the last main frame
    /// left them.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        main: bool,
        input: Option<CloudsInput<'_>>,
    ) -> [[f32; 4]; 2] {
        let input = input.filter(|i| self.available && i.weather.cloud_map[3] > 0.5);
        let view = if main {
            &mut self.main
        } else {
            &mut self.secondary
        };
        let Some(input) = input else {
            view.off();
            if main {
                self.pano.off();
                self.shadow.off();
            } else {
                // No secondary view's clouds: its pictures are not kept.
                view.release();
            }
            return [[0.0; 4]; 2];
        };
        if let Some(t) = self.blue_noise.take() {
            blue_noise::fill(queue, &t);
        }
        let half = (input.size.0.div_ceil(2), input.size.1.div_ceil(2));
        if input.under_water {
            view.off();
        } else {
            view.prepare(
                &self.shared,
                device,
                queue,
                &input,
                ViewPlan {
                    size: half,
                    steps: (STEPS_FRESH, STEPS, STEPS_QUARTER),
                    blocks: half.0 >= QUARTER_MIN_WIDTH,
                },
            );
        }
        if main {
            self.pano.prepare(
                &self.shared,
                device,
                queue,
                &input,
                ViewPlan {
                    size: PANO_SIZE,
                    steps: (PANO_STEPS_FRESH, PANO_STEPS_FRESH, PANO_STEPS),
                    blocks: true,
                },
            );
            self.shadow.plan(queue, &input);
        }
        let (shadow, light) = self.shadow.uniform(input.origin);
        let pano = if main || self.pano.has_result() {
            1.0
        } else {
            0.0
        };
        [shadow, light.extend(pano).to_array()]
    }

    /// Records the noise (once) and this frame's marches for the view: with the main view
    /// the shadow map and the panorama too.
    pub fn record(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame_group: &wgpu::BindGroup,
        main: bool,
    ) {
        let work = if main {
            self.main.marches() || self.pano.marches() || self.shadow.updates()
        } else {
            self.secondary.marches()
        };
        if !work {
            return;
        }
        if let Some(work) = self.noise_work.take() {
            noise::record(encoder, &work);
        }
        if !main {
            self.secondary.record(&self.shared, encoder, frame_group);
            return;
        }
        self.shadow.record(encoder, frame_group);
        if self.pano.record(&self.shared, encoder, frame_group)
            && let Some(latest) = self.pano.color_texture()
        {
            self.pano_out.update(encoder, latest);
        }
        self.main.record(&self.shared, encoder, frame_group);
    }

    /// The sky pass's group 1: the view's latest clouds picture when drawn this frame, else
    /// the flat deck's.
    pub fn sky_group(&self, main: bool) -> &wgpu::BindGroup {
        let view = if main { &self.main } else { &self.secondary };
        view.sky_group().unwrap_or(&self.sky_off)
    }

    /// The shared maps' textures for tests and tools: the Beer shadow map (`Rg16Float`,
    /// [`shadow::SIZE`] square), the panorama and the main view's picture (`Rgba16Float`)
    /// with their sizes.
    pub fn debug_textures(&self) -> CloudTextures<'_> {
        CloudTextures {
            shadow: (self.shadow.texture(), (shadow::SIZE, shadow::SIZE)),
            shadow_on: self.shadow.drawn(),
            pano: (self.pano_out.texture(), PANO_SIZE),
            picture: self.main.color_texture().zip(self.main.size()),
        }
    }
}

/// [`CloudsPass::debug_textures`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct CloudTextures<'a> {
    pub shadow: (&'a wgpu::Texture, (u32, u32)),
    pub shadow_on: bool,
    pub pano: (&'a wgpu::Texture, (u32, u32)),
    pub picture: Option<(&'a wgpu::Texture, (u32, u32))>,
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
            // The blue-noise volume (read texel by texel).
            volume_entry(9),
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

/// A full-screen pipeline of the clouds module: `entry` over the frame group and `group`.
fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    (frame_layout, group): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
    (label, entry): (&str, &str),
    targets: &[Option<wgpu::ColorTargetState>],
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(frame_layout), Some(group)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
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
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}
