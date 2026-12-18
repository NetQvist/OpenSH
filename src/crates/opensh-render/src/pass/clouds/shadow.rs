//! The volumetric clouds' Beer shadow map (`documentation/rendering/clouds.md`, "Shadows and
//! light shafts"): the layer's transmittance along the light's rays, marched with the view
//! march's own density (`clouds_march.wgsl` `fs_shadow`) over a square round the main
//! camera, then scaled to the weather's light level (`cloud_shadow.wgsl`). A ray is named by
//! where it meets the sea, so every point under the layer finds its texel whatever the
//! light's height (`weather.wgsl` `wx_volume_shadow_at`): the clouds' shadows on the sea,
//! the ships and the land, and the light shafts in the fog's sun lobe.
//!
//! The map is anchored to the world on its texel grid (it does not swim as the camera
//! moves) and marched again every few frames, or at once when its inputs jump.

use glam::{DVec2, DVec3, Vec3};

use super::{CloudsInput, CloudsUniforms, Shared, Slow};
use crate::pass::{texture_entry, uniform_entry};

/// The map's edge (texels) and the square it covers round the camera (m): 78 m a texel,
/// under the 600 m the layer's coverage is read at. *Our fit*.
pub(crate) const SIZE: u32 = 512;
pub(crate) const EXTENT_M: f64 = 40_000.0;
/// The lowest light (its direction's height) the map is marched for; below it the mean
/// shadow stands in (as the flat lookups, `weather.wgsl` `wx_cloud_shadow`).
const MIN_LIGHT_HEIGHT: f32 = 0.03;
/// Frames between marches while the inputs only creep (the clouds' drift, the boat's way).
const EVERY: u32 = 8;
/// The share of the layer's optical depth that shadows direct light (`weather.wgsl`
/// `WX_SHADOW_DEPTH`; a test keeps them equal).
pub(super) const SHADOW_DEPTH: f32 = 0.6;

/// What the map in the texture was marched for.
#[derive(Debug, Clone, Copy)]
struct State {
    /// The map's centre (world x, z).
    centre: DVec2,
    eye: DVec3,
    slow: Slow,
}

#[derive(Debug)]
pub(super) struct ShadowMap {
    raw: wgpu::TextureView,
    mean: wgpu::TextureView,
    map: wgpu::Texture,
    map_view: wgpu::TextureView,
    march: wgpu::RenderPipeline,
    mean_pipeline: wgpu::RenderPipeline,
    final_pipeline: wgpu::RenderPipeline,
    mean_group: wgpu::BindGroup,
    final_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    march_group: wgpu::BindGroup,
    state: Option<State>,
    /// Frames since the last march.
    since: u32,
    /// This frame marches.
    update: bool,
}

impl ShadowMap {
    /// `module`: the clouds' shader module (`fs_shadow`).
    pub fn new(
        device: &wgpu::Device,
        shared: &Shared,
        module: &wgpu::ShaderModule,
        frame_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let target = |label, size, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let one = wgpu::TextureFormat::R16Float;
        let raw = target("cloud shadow march", SIZE, one).create_view(&Default::default());
        let mean = target("cloud shadow mean", 1, one).create_view(&Default::default());
        let blank = target("cloud shadow blank", 1, one).create_view(&Default::default());
        let map = target("cloud shadow", SIZE, wgpu::TextureFormat::Rg16Float);
        let march = super::pipeline(
            device,
            module,
            (frame_layout, &shared.march_layout),
            ("cloud shadow march", "fs_shadow"),
            &[Some(one.into())],
        );
        let (uniforms, march_group) = shared.march_group(device, "cloud shadow march");
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud shadow"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                texture_entry(1, false),
                texture_entry(2, false),
            ],
        });
        let finish = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloud_shadow.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../shaders/cloud_shadow.wgsl").into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cloud shadow"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cloud shadow"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &finish,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &finish,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud shadow"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = |mean_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cloud shadow"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&raw),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(mean_view),
                    },
                ],
            })
        };
        Self {
            mean_group: group(&blank),
            final_group: group(&mean),
            mean_pipeline: pipeline("fs_mean", one),
            final_pipeline: pipeline("fs_final", wgpu::TextureFormat::Rg16Float),
            raw,
            mean,
            map_view: map.create_view(&Default::default()),
            map,
            march,
            params,
            uniforms,
            march_group,
            state: None,
            since: 0,
            update: false,
        }
    }

    /// The map as the frame group binds it.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.map_view
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.map
    }

    /// A map is drawn (or will be by this frame's march).
    pub fn drawn(&self) -> bool {
        self.state.is_some()
    }

    /// This frame marches the map.
    pub fn updates(&self) -> bool {
        self.update
    }

    /// No map (its texture is not read).
    pub fn off(&mut self) {
        self.state = None;
        self.update = false;
    }

    /// Decides whether the main frame of `input` marches the map, and writes its uniforms.
    pub fn plan(&mut self, queue: &crate::frame_queue::FrameQueue, input: &CloudsInput<'_>) {
        let v = input.volume;
        if v.light_dir.y <= MIN_LIGHT_HEIGHT || v.light.max_element() <= 0.0 {
            self.off();
            return;
        }
        let eye = input.world_eye();
        let texel = EXTENT_M / f64::from(SIZE);
        let centre = (DVec2::new(eye.x, eye.z) / texel).round() * texel;
        let slow = Slow::of(input);
        self.since = self.since.saturating_add(1);
        let now = match &self.state {
            None => true,
            Some(s) => {
                s.slow.jumped(&slow)
                    || s.eye.distance(eye) > 2.0 * texel
                    || (self.since >= EVERY && (s.slow != slow || s.eye != eye))
            }
        };
        self.update = now;
        if !now {
            return;
        }
        self.state = Some(State { centre, eye, slow });
        self.since = 0;
        queue.write_uniform(
            &self.uniforms,
            0,
            bytemuck::bytes_of(&CloudsUniforms::of(input)),
        );
        let params = [
            input.weather.cloud_map2[2],
            input.layer[3],
            SHADOW_DEPTH,
            0.0,
        ];
        queue.write_uniform(&self.params, 0, bytemuck::bytes_of(&params));
    }

    /// The frame's shadow block for a render origin at `origin` (the map's centre in the
    /// frame, 1 / its extent, 1 = drawn) and the direction to the light it was marched for.
    pub fn uniform(&self, origin: DVec3) -> ([f32; 4], Vec3) {
        match &self.state {
            Some(s) => (
                [
                    (s.centre.x - origin.x) as f32,
                    (s.centre.y - origin.z) as f32,
                    (1.0 / EXTENT_M) as f32,
                    1.0,
                ],
                s.slow.light_dir,
            ),
            None => ([0.0; 4], Vec3::Y),
        }
    }

    /// Records the march and the finish when this frame needs them.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, frame_group: &wgpu::BindGroup) {
        if !std::mem::take(&mut self.update) {
            return;
        }
        let pass = |encoder: &mut wgpu::CommandEncoder,
                    view: &wgpu::TextureView,
                    pipeline: &wgpu::RenderPipeline,
                    groups: &[&wgpu::BindGroup]| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cloud shadow"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            for (i, g) in groups.iter().enumerate() {
                pass.set_bind_group(i as u32, *g, &[]);
            }
            pass.draw(0..3, 0..1);
        };
        pass(
            encoder,
            &self.raw,
            &self.march,
            &[frame_group, &self.march_group],
        );
        pass(
            encoder,
            &self.mean,
            &self.mean_pipeline,
            &[&self.mean_group],
        );
        pass(
            encoder,
            &self.map_view,
            &self.final_pipeline,
            &[&self.final_group],
        );
    }
}
