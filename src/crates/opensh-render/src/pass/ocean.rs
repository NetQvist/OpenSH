//! Ocean pass (`documentation/rendering/ocean.md`, "Ocean"): the sea surface from the caller's
//! wave grids, drawn inside the forward pass after opaque and masked geometry and before
//! the sky and blended geometry (same MSAA targets and depth buffer).
//!
//! Geometry: a camera-centred polar grid (`ocean::polar_grid`), displaced in the vertex
//! shader by the summed cascades at a mip level that matches the local vertex spacing.
//! Shading (`shaders/ocean.wgsl`): per-pixel normals and foam from the filtered grids, sky
//! reflection and aerial perspective from the atmosphere model, a sun glint whose
//! roughness carries the unresolved slope variance, sun shadows, water body colour.

use glam::DVec2;
use wgpu::util::DeviceExt;

use super::{DEPTH_FORMAT, HDR_FORMAT, uniform_entry};
use crate::camera::Camera;
use crate::effects::sprites::{FOAM_SIZE, foam_pattern};
use crate::effects::wake::{WakeFoamLayers, WakeUniforms, foam_frame_stats};
use crate::gpu::OceanUniforms;
use crate::mipmap;
use crate::ocean::{
    CREST_STRENGTH, DETAIL_TURN, DETAIL_WEIGHT, FoamRamp, MAP_RADIUS, MAX_OCEAN_CASCADES,
    MID_WEIGHT, OceanBlend, OceanFrame, OceanInputError, OceanSet, OceanSettings, OceanTexels,
    OceanUploader, VARIANCE_LEVELS, WaterLook, body_scale, cascade_offset, detail_offset,
    foam_streaks, micro_slope_variance, mip_levels, polar_grid,
};
use crate::renderer::FrameStats;
use crate::scene::{ColorSpace, Lighting, SceneError, TextureData};

mod grids;
mod hull_map;
use grids::{BlendPipeline, GpuGrids};
use hull_map::HullMapBuilder;

/// The camera-centred grid on the GPU.
#[derive(Debug)]
struct GridMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// `(segments, max_distance)` it was built for.
    built_for: (u32, f32),
}

/// The wave grids on the GPU (two 2D-array textures, one layer per cascade, full mips, and
/// the sets they are blended from) and the ocean's bind group over them.
#[derive(Debug)]
struct OceanTextures {
    grids: GpuGrids,
    bind_group: wgpu::BindGroup,
}

/// The sea's own motion for the motion vectors (`documentation/rendering/temporal.md`,
/// "Motion vectors"; `ocean.wgsl` `vs_motion`).
#[derive(Debug)]
struct SeaMotion {
    /// Group 3 (the motion vectors' uniforms, the previous displacement, the depth) and the
    /// pipeline layout, for single-sampled and multisampled depth.
    layouts: [(wgpu::BindGroupLayout, wgpu::PipelineLayout); 2],
    /// The pipeline for the MSAA count in use, made on first use.
    pipeline: Option<wgpu::RenderPipeline>,
    samples: u32,
    /// The grids changed since the previous frame and that frame's are kept: draw it.
    moving: bool,
    /// The main view drew the sea: the next call starts a new frame.
    frame_done: bool,
    /// The sea was blended in this frame and in the previous one.
    blended: bool,
    blended_before: bool,
}

/// What the last [`OceanPass::set_blend`] set, for the per-frame uniforms.
#[derive(Debug, Clone, Copy)]
struct OceanState {
    origin: DVec2,
    sea_level: f32,
    count: usize,
    resolution: u32,
    patches: [f64; MAX_OCEAN_CASCADES],
    unresolved: [[f32; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
    height_std: f32,
    micro: f32,
    foam: FoamRamp,
    coverage: f32,
    /// Strength of the foam streaks along the wind (`ocean::foam_streaks`).
    streaks: f32,
}

#[derive(Debug)]
pub(crate) struct OceanPass {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// `F32` (`Rgba32Float`) when the adapter filters it, else `F16`.
    texels: OceanTexels,
    /// The buffers of dropped grid sets, for the next ones (`ocean::set::SetPool`).
    set_pool: crate::ocean::set::SetPool,
    /// The sets' upload buffers (`ocean::set::Staging`).
    staging: crate::ocean::set::StagingRing,
    settings: OceanSettings,
    mesh: Option<GridMesh>,
    textures: Option<OceanTextures>,
    blend_pipeline: BlendPipeline,
    state: Option<OceanState>,
    /// The two grid sets shown and their weights; also the CPU copy of the wave heights
    /// (is the camera under water?).
    blend: Option<OceanBlend>,
    /// The foam ramp's Jacobians of a blend.
    foam_scratch: Vec<f32>,
    /// Wakes for the shader (`effects::wake`); count 0 skips every wake term.
    wake_buffer: wgpu::Buffer,
    /// Whether the wake buffer holds wakes (so clearing it is written once).
    wakes_written: bool,
    /// Foam pattern of wakes: the procedural one or one set by the caller.
    foam: wgpu::TextureView,
    /// The layers the foam pattern plays in (sizes, rates, drifts; the data's).
    foam_layers: WakeFoamLayers,
    /// Mean and standard deviation of the foam pattern (`wake::foam_frame_stats`).
    foam_stats: [f32; 2],
    /// Water colours and reflectance.
    look: WaterLook,
    /// Hulls in the water (`crate::hullwater`): height, foam and aerated water round the
    /// hulls, `MAP_SIZE²` texels built on the GPU, and where it lies.
    hull_map_builder: HullMapBuilder,
    hull_map_view: wgpu::TextureView,
    hull_map_uniforms: wgpu::Buffer,
    /// Whether the map in use holds hulls (so clearing it is written once).
    hull_map_written: bool,
    /// [`body_scale`] for the last lighting it was computed for.
    body_scale: Option<(Lighting, glam::Vec3, f32, f32)>,
    motion: SeaMotion,
    /// The field's height scale by position (the weather's fronts; uniform by default).
    sea_scale: std::sync::Arc<opensh_core::sea_scale::SeaScale>,
}

impl OceanPass {
    /// Remakes the sea's pipeline for an MSAA count.
    pub fn set_samples(&mut self, device: &wgpu::Device, samples: u32) {
        self.pipeline = ocean_pipeline(device, &self.pipeline_layout, &self.module, samples);
        self.motion.pipeline = None;
        self.motion.samples = samples;
    }

    pub fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame_layout: &wgpu::BindGroupLayout,
        reflection_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let texels = if device
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE)
        {
            OceanTexels::F32
        } else {
            OceanTexels::F16
        };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let array = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean"),
            entries: &[
                uniform_entry(0, both),
                array(1, both),
                array(2, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: both,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
                // The wake foam frames (an array: the data's animation, or one frame).
                array(5, wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    visibility: both,
                    ..super::texture_entry(6, true)
                },
                uniform_entry(7, both),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ocean.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("atmosphere.wgsl", "ocean.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout), Some(reflection_layout)],
            immediate_size: 0,
        });
        let pipeline = ocean_pipeline(device, &pipeline_layout, &module, samples);
        let motion_layouts = [false, true].map(|multisampled| {
            let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ocean motion"),
                entries: &[
                    uniform_entry(0, both),
                    array(1, wgpu::ShaderStages::VERTEX),
                    wgpu::BindGroupLayoutEntry {
                        binding: if multisampled { 3 } else { 2 },
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled,
                        },
                        count: None,
                    },
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ocean motion"),
                bind_group_layouts: &[Some(frame_layout), Some(&layout), None, Some(&group)],
                immediate_size: 0,
            });
            (group, pipeline_layout)
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ocean uniforms"),
            size: std::mem::size_of::<OceanUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ocean"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let wake_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wakes"),
            size: std::mem::size_of::<WakeUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let procedural = procedural_foam();
        let foam_stats = foam_frame_stats(std::slice::from_ref(&procedural));
        let foam = upload_foam(device, queue, &[procedural]);
        let (hull_map, hull_map_view) = hull_map_texture(device);
        let hull_map_builder = HullMapBuilder::new(device, &hull_map);
        let hull_map_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hull map"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&hull_map_uniforms, 0, bytemuck::bytes_of(&[0.0f32; 4]));
        Self {
            layout,
            pipeline_layout,
            module,
            pipeline,
            uniforms,
            sampler,
            texels,
            set_pool: Default::default(),
            staging: Default::default(),
            settings: OceanSettings::default(),
            mesh: None,
            textures: None,
            blend_pipeline: BlendPipeline::new(device, texels),
            state: None,
            blend: None,
            foam_scratch: Vec::new(),
            wake_buffer,
            wakes_written: false,
            foam,
            foam_layers: WakeFoamLayers::default(),
            foam_stats,
            look: WaterLook::default(),
            body_scale: None,
            sea_scale: std::sync::Arc::default(),
            hull_map_builder,
            hull_map_view,
            hull_map_uniforms,
            hull_map_written: false,
            motion: SeaMotion {
                layouts: motion_layouts,
                pipeline: None,
                samples,
                moving: false,
                frame_done: false,
                blended: false,
                blended_before: false,
            },
        }
    }

    /// Writes this frame's hull map relative to `camera` (`None`: no hulls; the shader then
    /// skips the map; written once after hulls were shown).
    pub fn write_hull_map(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        map: Option<&crate::hullwater::MapLayout>,
        camera: glam::Vec3,
    ) {
        let Some(map) = map else {
            if self.hull_map_written {
                queue.write_buffer(&self.hull_map_uniforms, 0, bytemuck::bytes_of(&[0.0f32; 4]));
                self.hull_map_written = false;
            }
            return;
        };
        // Built on the GPU ([`Self::record_hull_map`]), every mip level (the ocean's
        // vertices read the level of their spacing).
        self.hull_map_builder.write(queue, &map.uniforms());
        // The corner of texel (0, 0) relative to the camera, the texel size, on.
        let corner =
            map.origin - glam::Vec2::splat(0.5 * map.texel) - glam::Vec2::new(camera.x, camera.z);
        queue.write_buffer(
            &self.hull_map_uniforms,
            0,
            bytemuck::bytes_of(&[corner.x, corner.y, map.texel, 1.0]),
        );
        self.hull_map_written = true;
    }

    /// Records the build of the hull map last written by [`Self::write_hull_map`] (before
    /// the forward pass reads it; nothing when no map was written since).
    pub fn record_hull_map(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.hull_map_builder.record(encoder);
    }

    pub fn look(&self) -> WaterLook {
        self.look
    }

    pub fn set_look(&mut self, look: WaterLook) {
        self.look = look.sanitized();
    }

    /// Sets the field's height scale by position (`opensh_core::sea_scale`): the drawn
    /// sea's heights, displacements and slopes are scaled by it where the weather's fronts
    /// give another sea than the field's.
    pub fn set_sea_scale(&mut self, scale: std::sync::Arc<opensh_core::sea_scale::SeaScale>) {
        self.sea_scale = scale;
    }

    /// The wave-length levels and amplitudes at world `p`
    /// (`opensh_core::sea_scale::length_levels` of the scale there).
    fn levels_at(&self, p: DVec2) -> [(f64, f64); 2] {
        opensh_core::sea_scale::length_levels(self.sea_scale.at(p))
    }

    /// The wake uniforms' foam rows: the layers, the foam's hue and its colour from below,
    /// and the foam pattern's mean and spread (in the first size ratio's place, always 1,
    /// and the last row's free slot; `ocean.wgsl`, `wake_lace`).
    fn foam_uniform(&self) -> [[f32; 4]; 6] {
        let [mut a, b, c, d] = self.foam_layers.uniform();
        a[0] = self.foam_stats[1];
        let hue = self.look.wake_chroma();
        let under = self.look.wake_under_linear();
        [
            a,
            b,
            c,
            d,
            [hue.x, hue.y, hue.z, self.look.wake_over_body()],
            [under.x, under.y, under.z, self.foam_stats[0]],
        ]
    }

    /// Sets the layers the wake foam plays in (invalid values keep the current ones).
    pub fn set_foam_layers(&mut self, layers: WakeFoamLayers) {
        if layers.is_valid() {
            self.foam_layers = layers;
        }
    }

    /// Writes this frame's wakes (`count` = 0: none; written once after wakes were shown)
    /// with the foam layers.
    pub fn write_wakes(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        wakes: &WakeUniforms,
        count: u32,
    ) {
        if count == 0 && !self.wakes_written {
            return;
        }
        if count == 0 {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(&[0.0f32; 4]));
        } else {
            queue.write_buffer(&self.wake_buffer, 0, bytemuck::bytes_of(wakes));
            queue.write_buffer(
                &self.wake_buffer,
                std::mem::offset_of!(WakeUniforms, foam) as u64,
                bytemuck::bytes_of(&self.foam_uniform()),
            );
        }
        self.wakes_written = count > 0;
    }

    /// Replaces the wake foam pattern with the frames of its animation (empty: the
    /// procedural pattern, one frame). The frames share one size (any size); they tile
    /// about every 9 m in the world and play in up to four layers at the data's rates
    /// (`ocean.wgsl`, `foam_layer`); the mean of RGB times alpha is the pattern.
    pub fn set_foam_frames(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frames: &[TextureData],
    ) -> Result<(), SceneError> {
        for t in frames {
            t.validate()?;
            if (t.width, t.height, t.color_space)
                != (frames[0].width, frames[0].height, frames[0].color_space)
            {
                // (Every frame must match the first: one array.)
                return Err(SceneError::TextureSize {
                    label: format!("{} (foam frames differ from {})", t.label, frames[0].label),
                    width: t.width,
                    height: t.height,
                    len: t.pixels.len(),
                });
            }
        }
        let frames = &frames[..frames.len().min(MAX_FOAM_FRAMES)];
        (self.foam, self.foam_stats) = if frames.is_empty() {
            let procedural = procedural_foam();
            let stats = foam_frame_stats(std::slice::from_ref(&procedural));
            (upload_foam(device, queue, &[procedural]), stats)
        } else {
            (upload_foam(device, queue, frames), foam_frame_stats(frames))
        };
        if let Some(t) = &mut self.textures {
            t.bind_group = Self::bind_group(
                device,
                &self.layout,
                (&self.uniforms, &self.wake_buffer),
                (&t.grids.displacement, &t.grids.derivatives, &self.foam),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
            );
        }
        Ok(())
    }

    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        (uniforms, wakes): (&wgpu::Buffer, &wgpu::Buffer),
        (displacement, derivatives, foam): (
            &wgpu::TextureView,
            &wgpu::TextureView,
            &wgpu::TextureView,
        ),
        (hull_map, hull_uniforms): (&wgpu::TextureView, &wgpu::Buffer),
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ocean"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(displacement),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(derivatives),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wakes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(foam),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(hull_map),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: hull_uniforms.as_entire_binding(),
                },
            ],
        })
    }

    pub fn settings(&self) -> OceanSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: OceanSettings) {
        self.settings = settings.sanitized();
    }

    /// Texel format of the wave grids on the GPU.
    pub fn texture_format(&self) -> wgpu::TextureFormat {
        self.texels.format()
    }

    /// Texel format the grid sets must be packed in ([`OceanSet::build`]).
    pub fn texels(&self) -> OceanTexels {
        self.texels
    }

    /// What builds grid sets for this pass on another thread.
    pub fn uploader(&self, device: &wgpu::Device) -> OceanUploader {
        OceanUploader::new(
            device.clone(),
            self.texels,
            std::sync::Arc::clone(&self.set_pool),
            std::sync::Arc::clone(&self.staging),
        )
    }

    /// After a submission: maps the sets' used upload buffers again
    /// (`ocean::set::Staging::remap`).
    pub fn after_submit(&self) {
        crate::ocean::set::Staging::remap(&self.staging);
    }

    /// Shows one frame's grids (prepared at once on this thread), or with `None` turns the
    /// ocean off. On an error the previous state is kept.
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        frame: Option<&OceanFrame<'_>>,
    ) -> Result<(), OceanInputError> {
        let Some(frame) = frame else {
            return self.set_blend(None);
        };
        let set = std::sync::Arc::new(OceanSet::build(frame, &self.uploader(device), None)?);
        self.set_blend(Some(OceanBlend::single(set, frame.origin, frame.sea_level)))
    }

    /// Shows the blend of two prepared grid sets, or with `None` turns the ocean off. Only
    /// the statistics are worked out here; the sets go to the GPU and are blended when a
    /// frame draws the sea ([`Self::record_blend`]). On an error the previous state is kept.
    pub fn set_blend(&mut self, blend: Option<OceanBlend>) -> Result<(), OceanInputError> {
        let Some(blend) = blend else {
            self.state = None;
            self.blend = None;
            return Ok(());
        };
        blend.validate()?;
        if blend.a.texels() != self.texels || blend.b.texels() != self.texels {
            return Err(OceanInputError::BadValue("texels"));
        }
        let s = blend.stats(&mut self.foam_scratch);
        self.state = Some(OceanState {
            origin: blend.origin,
            sea_level: blend.sea_level,
            count: blend.b.count,
            resolution: blend.b.resolution,
            patches: s.patches,
            unresolved: s.unresolved,
            height_std: s.height_variance.max(0.0).sqrt(),
            micro: micro_slope_variance(s.wind_speed, s.grid_slope_variance),
            foam: s.foam,
            coverage: s.coverage,
            streaks: foam_streaks(s.wind_speed),
        });
        self.blend = Some(blend);
        Ok(())
    }

    /// Puts the shown blend into the textures the ocean samples (a view that draws the
    /// sea calls it before the forward pass): records the blend of its sets' buffers into
    /// `encoder`; nothing when the textures already hold it. With `motion` (the view
    /// draws motion vectors) a new blend keeps the previous frame's displacement for
    /// [`Self::draw_motion`]; `main`: the main view, the frame's last (the secondary view
    /// draws first).
    pub fn record_blend(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        motion: bool,
        main: bool,
    ) {
        let m = &mut self.motion;
        if std::mem::take(&mut m.frame_done) {
            m.blended_before = std::mem::take(&mut m.blended);
            m.moving = false;
        }
        m.frame_done = main;
        let Some(blend) = self.blend.as_ref() else {
            return;
        };
        let (n, layers) = (blend.b.resolution, blend.b.count as u32);
        if self
            .textures
            .as_ref()
            .is_none_or(|t| (t.grids.resolution, t.grids.layers) != (n, layers))
        {
            let grids = GpuGrids::new(device, &self.blend_pipeline, self.texels, n, layers);
            let bind_group = Self::bind_group(
                device,
                &self.layout,
                (&self.uniforms, &self.wake_buffer),
                (&grids.displacement, &grids.derivatives, &self.foam),
                (&self.hull_map_view, &self.hull_map_uniforms),
                &self.sampler,
            );
            self.textures = Some(OceanTextures { grids, bind_group });
        }
        let t = self.textures.as_mut().expect("made above");
        let m = &mut self.motion;
        // The previous frame's sea is worth keeping only if it was shown in that frame.
        let keep = motion && m.blended_before;
        if t.grids
            .show(device, queue, encoder, &self.blend_pipeline, blend, keep)
        {
            m.moving = true;
        }
        m.blended = true;
        if motion && m.pipeline.is_none() {
            let multisampled = m.samples > 1;
            m.pipeline = Some(motion_pipeline(
                device,
                &m.layouts[usize::from(multisampled)].1,
                &self.module,
                multisampled,
            ));
        }
    }

    /// Draws the sea's own motion into the open motion vectors pass (after the camera's
    /// motion; `pass::velocity`): nothing unless the sea changed since the previous frame
    /// and that frame's displacement is kept ([`Self::record_blend`] with `motion`).
    /// Sets bind groups 1 and 3; group 0 is the frame's, as set by the caller.
    pub fn draw_motion(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        uniforms: &wgpu::Buffer,
        depth: &wgpu::TextureView,
    ) {
        let m = &self.motion;
        let (Some(mesh), Some(textures), Some(pipeline), true) =
            (&self.mesh, &self.textures, &m.pipeline, m.moving)
        else {
            return;
        };
        let Some((_, previous)) = &textures.grids.previous else {
            return;
        };
        let multisampled = m.samples > 1;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ocean motion"),
            layout: &m.layouts[usize::from(multisampled)].0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(previous),
                },
                wgpu::BindGroupEntry {
                    binding: if multisampled { 3 } else { 2 },
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &textures.bind_group, &[]);
        pass.set_bind_group(3, &group, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }

    /// Writes this frame's uniforms (camera offsets reduced in `f64`; the water look scaled
    /// to `lighting`, the frame's clear-sky light before the weather) and builds the grid
    /// mesh when the settings changed. Returns whether the ocean is drawn.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        camera: &Camera,
        lighting: &Lighting,
        glow: glam::Vec3,
        deck: f32,
    ) -> bool {
        let Some(state) = self.state else {
            return false;
        };
        let s = self.settings;
        let key = (s.segments, s.max_distance);
        if self.mesh.as_ref().is_none_or(|m| m.built_for != key) {
            let (vertices, indices) = polar_grid(s.segments, s.max_distance);
            self.mesh = Some(GridMesh {
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ocean grid"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ocean grid"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count: indices.len() as u32,
                built_for: key,
            });
        }
        let camera_world =
            state.origin + DVec2::new(f64::from(camera.position.x), f64::from(camera.position.z));
        let n = state.resolution;
        let k = match self.body_scale {
            Some((l, g, d, k)) if l == *lighting && g == glow && d.to_bits() == deck.to_bits() => k,
            _ => {
                let k = body_scale(lighting, glow, deck);
                self.body_scale = Some((*lighting, glow, deck, k));
                k
            }
        };
        let (light, dark) = self.look.relative_body();
        let (light, dark) = (light * k, dark * k);
        let smallest = state.count - 1;
        let [dx, dz] = detail_offset(camera_world, state.patches[smallest], n);
        let (sin_t, cos_t) = DETAIL_TURN.sin_cos();
        let mut u = OceanUniforms {
            cascades: [[0.0; 4]; MAX_OCEAN_CASCADES],
            slope_variance: [[0.0; 4]; 4 * MAX_OCEAN_CASCADES],
            params: [
                state.count as f32,
                n as f32,
                mip_levels(n) as f32,
                state.sea_level,
            ],
            surface: [
                if s.curvature {
                    (0.5 / MAP_RADIUS) as f32
                } else {
                    0.0
                },
                s.segments as f32,
                s.foam,
                state.height_std,
            ],
            micro: [
                state.micro,
                state.foam.threshold,
                state.coverage,
                state.foam.edge,
            ],
            look: [
                [light.x, light.y, light.z, DETAIL_WEIGHT],
                [dark.x, dark.y, dark.z, CREST_STRENGTH],
                [
                    self.look.reflect_min,
                    self.look.reflect_max,
                    self.look.fresnel_power,
                    MID_WEIGHT,
                ],
                [dx, dz, cos_t as f32, sin_t as f32],
            ],
            wind: [state.foam.axis[0], state.foam.axis[1], state.streaks, 0.0],
            scale: sea_scale_params(&self.sea_scale, camera_world),
            scale_grid: sea_scale_grid(&self.sea_scale),
            levels: level_offsets(&state.patches[..state.count], camera_world, n),
        };
        for i in 0..state.count {
            let patch = state.patches[i];
            let [ox, oz] = cascade_offset(camera_world, patch, n);
            u.cascades[i] = [(1.0 / patch) as f32, ox, oz, (patch / f64::from(n)) as f32];
            for (k, chunk) in state.unresolved[i].chunks_exact(4).enumerate() {
                u.slope_variance[4 * i + k] = [chunk[0], chunk[1], chunk[2], chunk[3]];
            }
        }
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        true
    }

    /// Local `y` of the sea surface (waves included) above local `(x, z)`, if a sea is set.
    pub fn surface_height(&self, x: f32, z: f32) -> Option<f32> {
        let state = self.state.as_ref()?;
        let world = state.origin + DVec2::new(f64::from(x), f64::from(z));
        let blend = self.blend.as_ref()?;
        let h: f64 = self
            .levels_at(world)
            .iter()
            .filter(|(_, a)| *a != 0.0)
            .map(|&(l, a)| f64::from(blend.height_at(world / l)) * a)
            .sum();
        Some(state.sea_level + h as f32)
    }

    /// Displacement `(Dx, h, Dz)` of the surface point whose undisplaced reference point is
    /// world `(x, z)`, if a sea is set (the crest spray, `effects::spray`).
    pub(crate) fn displacement_at(&self, world: DVec2) -> Option<[f32; 3]> {
        let blend = self.blend.as_ref()?;
        let mut out = [0.0f32; 3];
        for (l, a) in self.levels_at(world) {
            if a != 0.0 {
                let d = blend.displacement_at(world / l);
                for (o, v) in out.iter_mut().zip(d) {
                    *o += v * a as f32;
                }
            }
        }
        Some(out)
    }

    /// Standard deviation of the sea's height (m), if a sea is set.
    pub(crate) fn height_std(&self) -> Option<f32> {
        self.state.as_ref().map(|s| s.height_std)
    }

    /// World `(x, z)` of the render frame's origin the sea was set with, if a sea is set.
    pub fn origin(&self) -> Option<DVec2> {
        self.state.as_ref().map(|s| s.origin)
    }

    /// Local `y` of the mean sea surface, if a sea is set.
    pub fn sea_level(&self) -> Option<f32> {
        self.state.as_ref().map(|s| s.sea_level)
    }

    /// Draws the surface into the open forward pass (after [`Self::prepare`] returned true);
    /// `reflection` is the reflection pass's picture for this view (group 2,
    /// `pass::reflection`).
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        reflection: &wgpu::BindGroup,
        stats: &mut FrameStats,
    ) {
        let (Some(mesh), Some(textures)) = (&self.mesh, &self.textures) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &textures.bind_group, &[]);
        pass.set_bind_group(2, reflection, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        stats.draw_calls += 1;
        stats.ocean_triangles = u64::from(mesh.index_count / 3);
        stats.triangles += stats.ocean_triangles;
    }
}

/// Most foam frames kept (the data names twelve).
pub(crate) const MAX_FOAM_FRAMES: usize = 16;

/// The procedural foam pattern as one frame.
fn procedural_foam() -> TextureData {
    TextureData {
        label: "wake foam (procedural)".into(),
        width: FOAM_SIZE,
        height: FOAM_SIZE,
        pixels: foam_pattern(),
        color_space: ColorSpace::Linear,
    }
}

/// Uploads the wake foam frames (one size, checked by the caller) as the layers of an array
/// with their mip chains (`Rgba8Unorm`, or `…Srgb` for sRGB data).
fn upload_foam(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    frames: &[TextureData],
) -> wgpu::TextureView {
    let t = &frames[0];
    let format = match t.color_space {
        ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&t.label),
        size: wgpu::Extent3d {
            width: t.width,
            height: t.height,
            depth_or_array_layers: frames.len() as u32,
        },
        mip_level_count: mipmap::mip_count(t.width, t.height),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (layer, t) in frames.iter().enumerate() {
        let mips = mipmap::generate(t.width, t.height, &t.pixels, t.color_space);
        let levels = std::iter::once((t.width, t.height, t.pixels.as_slice())).chain(
            mips.iter()
                .map(|m| (m.width, m.height, m.pixels.as_slice())),
        );
        for (level, (w, h, data)) in levels.enumerate() {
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
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// The hull map's texture (`Rgba16Float`, filterable everywhere, a full mip chain): height,
/// foam, aerated.
fn hull_map_texture(device: &wgpu::Device) -> (wgpu::Texture, wgpu::TextureView) {
    let n = crate::hullwater::MAP_SIZE as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hull map"),
        size: wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        mip_level_count: crate::hullwater::MAP_LEVELS as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// The sea's motion vectors pipeline (`ocean.wgsl` `vs_motion`; into the motion vectors
/// and, untouched, the temporal mask and the sun's visibility; the depth test in the
/// shader).
fn motion_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    multisampled: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ocean motion"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_motion"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(if multisampled {
                "fs_motion_ms"
            } else {
                "fs_motion"
            }),
            compilation_options: Default::default(),
            targets: &[
                Some(crate::temporal::MOTION_FORMAT.into()),
                Some(wgpu::ColorTargetState {
                    format: crate::temporal::MASK_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                }),
                Some(wgpu::ColorTargetState {
                    format: crate::temporal::SUN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                }),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The sea's pipeline for an MSAA count.
fn ocean_pipeline(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ocean"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            // Both sides: the underside is seen from below the surface.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(HDR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The shader's scale parameters: the camera's position in the lattice (cells from the
/// block's first corner, worked out in `f64`), 1 / cell size, corners per side.
fn sea_scale_params(scale: &opensh_core::sea_scale::SeaScale, camera_world: DVec2) -> [f32; 4] {
    let q = scale.lattice_position(camera_world);
    [
        q.x as f32,
        q.y as f32,
        (1.0 / opensh_core::sea_scale::SPACING_M) as f32,
        opensh_core::sea_scale::SIDE as f32,
    ]
}

/// The scale block's values packed four to a `vec4`.
fn sea_scale_grid(scale: &opensh_core::sea_scale::SeaScale) -> [[f32; 4]; SCALE_VEC4S] {
    let mut out = [[1.0; 4]; SCALE_VEC4S];
    for (k, v) in scale.values().iter().enumerate() {
        out[k / 4][k % 4] = *v;
    }
    out
}

/// `vec4`s holding the scale block (`opensh_core::sea_scale::SIDE`² values).
pub(crate) const SCALE_VEC4S: usize =
    opensh_core::sea_scale::SIDE * opensh_core::sea_scale::SIDE / 4;

/// Wave-length levels in the uniform (`opensh_core::sea_scale::LEVEL_RANGE`, both ends).
const LEVEL_COUNT: usize =
    (opensh_core::sea_scale::LEVEL_RANGE.1 - opensh_core::sea_scale::LEVEL_RANGE.0 + 1) as usize;

/// `vec4`s holding the levels' offsets (three per level).
pub(crate) const LEVEL_VEC4S: usize = 3 * LEVEL_COUNT;

/// The shader's rows for level `k` (`OceanUniforms::levels`): the camera's texture offset
/// in each cascade sampled at `p / length` and in the turned copy, worked out in `f64`
/// from the camera's world position divided by the length (so each level is anchored to
/// the world as the field is), and 1 / length.
fn level_offsets_at(patches: &[f64], camera_world: DVec2, n: u32, k: i32) -> [[f32; 4]; 3] {
    let l = opensh_core::sea_scale::level_length(k);
    let at = camera_world / l;
    let mut rows = [[0.0f32; 4]; 3];
    for (c, &patch) in patches.iter().enumerate().take(MAX_OCEAN_CASCADES) {
        let [ox, oz] = cascade_offset(at, patch, n);
        rows[c / 2][2 * (c % 2)] = ox;
        rows[c / 2][2 * (c % 2) + 1] = oz;
    }
    if let Some(&smallest) = patches.last() {
        let [dx, dz] = detail_offset(at, smallest, n);
        rows[2] = [dx, dz, (1.0 / l) as f32, 0.0];
    }
    rows
}

/// [`level_offsets_at`] for every level, lowest first.
fn level_offsets(patches: &[f64], camera_world: DVec2, n: u32) -> [[f32; 4]; LEVEL_VEC4S] {
    let mut out = [[0.0f32; 4]; LEVEL_VEC4S];
    let (lo, hi) = opensh_core::sea_scale::LEVEL_RANGE;
    for (i, k) in (lo..=hi).enumerate() {
        out[3 * i..3 * i + 3].copy_from_slice(&level_offsets_at(patches, camera_world, n, k));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_zero_is_the_field_and_levels_are_anchored_to_the_world() {
        let patches = [500.0, 120.0, 37.5];
        let camera = DVec2::new(2_512_345.25, -701_234.5);
        // Level 0: the cascades' own offsets and the turned copy's, to the bit.
        let rows = level_offsets_at(&patches, camera, 256, 0);
        for (c, &patch) in patches.iter().enumerate() {
            let o = cascade_offset(camera, patch, 256);
            assert_eq!(&rows[c / 2][2 * (c % 2)..2 * (c % 2) + 2], &o[..]);
        }
        let d = detail_offset(camera, 37.5, 256);
        assert_eq!(rows[2], [d[0], d[1], 1.0, 0.0]);
        // A level samples the field at world p / length: moving the camera by a whole
        // patch times the length leaves its offset unchanged.
        let k = 3;
        let l = opensh_core::sea_scale::level_length(k);
        let a = level_offsets_at(&patches, camera, 256, k);
        let b = level_offsets_at(&patches, camera + DVec2::new(500.0 * l, 0.0), 256, k);
        assert!((a[0][0] - b[0][0]).abs() < 1e-5, "{a:?} {b:?}");
        assert!((a[2][2] - (1.0 / l) as f32).abs() < 1e-7);
        // Every level is in the table, lowest first.
        let all = level_offsets(&patches, camera, 256);
        let i = 3 * (k - opensh_core::sea_scale::LEVEL_RANGE.0) as usize;
        assert_eq!(&all[i..i + 3], &a[..]);
    }
}
