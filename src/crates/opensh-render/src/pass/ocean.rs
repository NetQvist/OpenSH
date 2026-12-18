//! Ocean pass (`documentation/rendering/ocean/README.md`, "Ocean"): the sea surface from the caller's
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

/// The sea shader with the frame, weather and atmosphere includes (kept here: the macro's
/// paths are relative to the file that expands it).
const SHADER_SOURCE: &str = with_frame!("atmosphere.wgsl", "ocean.wgsl");

mod blend;
mod build;
mod draw;
mod foam;
mod foam_history;
mod foam_tex;
pub(crate) mod linger;
pub(crate) use foam_tex::*;
mod pipelines;
use pipelines::*;
mod scale;
pub(crate) use scale::*;
#[cfg(test)]
mod tests;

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
    /// The data's whitecap foam constants (`EnvSim.SeaFoam`).
    whitecap: crate::ocean::WhitecapFoam,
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
    /// The foam rows last written to the wake buffer (`None`: never): the whitecaps seen
    /// from below read their colour there with or without wakes.
    foam_written: Option<[[f32; 4]; 6]>,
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
    /// The whitecaps' foam level round the camera, rising and fading at the data's rates,
    /// and the lingering foam (`linger`).
    foam_history: foam_history::FoamHistory,
    /// The lingering foam is kept and drawn (`GraphicsSettings::lingering_foam`).
    lingering: bool,
    /// The splashes feeding the lingering foam this frame (`linger::foam_sources`).
    linger_sources: Vec<[f32; 4]>,
}

impl OceanPass {
    /// Remakes the sea's pipeline for an MSAA count.
    pub fn set_samples(&mut self, device: &wgpu::Device, samples: u32) {
        self.pipeline = ocean_pipeline(device, &self.pipeline_layout, &self.module, samples);
        self.motion.pipeline = None;
        self.motion.samples = samples;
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

    /// Records the step of the whitecaps' foam history and the lingering foam
    /// (`foam_history`, `linger`) at the effects' time into `encoder`: once a frame, after
    /// the main view's [`Self::record_blend`], [`Self::write_wakes`] and
    /// [`Self::record_hull_map`] and before the forward pass; `camera` the main view's
    /// position (render frame), `splashes` whether the effects' splashes feed the
    /// lingering foam (the sea's effects on). Nothing without the sea, or when the data's
    /// foam neither rises nor fades over time and no foam lingers.
    pub fn record_foam(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        effects: &crate::effects::EffectsState,
        camera: glam::Vec3,
        splashes: bool,
    ) {
        let w = self.whitecap;
        if self.state.is_none() || !(w.lingers() || self.lingering) {
            return;
        }
        let mut sources = std::mem::take(&mut self.linger_sources);
        if splashes {
            linger::foam_sources(&effects.points, &effects.data, camera, &mut sources);
        } else {
            sources.clear();
        }
        let input = self.lingering.then_some(foam_history::LingerInput {
            wind: effects.wind,
            sources: &sources,
        });
        let stepped =
            self.foam_history
                .record(queue, encoder, effects.time, (w.rise, w.fall), input);
        self.linger_sources = sources;
        if stepped && self.lingering {
            // The drift this step moved the lingering channels by (the view's uniforms were
            // written before it).
            let [ox, oz] = self.foam_history.drift_offset();
            queue.write_buffer(
                &self.uniforms,
                (std::mem::offset_of!(OceanUniforms, whitecap) + 3 * 16) as u64,
                bytemuck::bytes_of(&[ox, oz, 0.0f32, 0.0]),
            );
        }
    }

    /// Keeps and draws the lingering foam or not (`linger`; on by default).
    pub fn set_lingering(&mut self, on: bool) {
        if on != self.lingering && !on {
            self.foam_history.reset();
        }
        self.lingering = on;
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
        foam_history: &wgpu::TextureView,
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
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(foam_history),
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

    /// The data's whitecap foam constants in use.
    pub fn whitecap(&self) -> crate::ocean::WhitecapFoam {
        self.whitecap
    }

    pub fn set_whitecap(&mut self, whitecap: crate::ocean::WhitecapFoam) {
        self.whitecap = whitecap.sanitized();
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
}
