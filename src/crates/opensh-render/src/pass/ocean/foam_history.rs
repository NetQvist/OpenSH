//! The whitecaps' foam history (`documentation/rendering/ocean/shading.md`, "Foam rise and fade"):
//! a world-anchored map round the camera of the foam level the folds leave, so whitecap
//! foam builds at the data's `SeaFoam.IncreaseSpeed` and fades at its `DecreaseSpeed` (a
//! level a second; `ocean::WhitecapFoam::rise`, `fall`) instead of coming and going with
//! the folds at once. A compute pass (`ocean.wgsl` `foam_history_step`) steps the map once
//! a frame on the effects clock: each texel moves its level towards the fold's foam there
//! (`whitecap_fold`) by at most those rates. The sea shader adds the difference between the
//! kept level and the fold's own (`foam_lag`), so the near sea's foam lingers where a crest
//! has passed and grows in where one breaks; beyond the map the foam is the folds' alone.
//!
//! The map's other two channels hold the lingering foam (`linger`,
//! `documentation/rendering/ocean/lingering-foam.md`): what crests, wakes, splashes and
//! sinkings leave on the water, fading, moved with the water's drift (an offset within a
//! texel, whole texels shifted by the step).
//!
//! Two textures: the frame's map (sampled by the sea) and the one before (copied from it
//! before each step). The map recentres in whole texels when the camera has moved an
//! eighth of it, the step shifting the old levels with it.

use glam::{DVec2, Vec3};

use super::linger::{self, Drift, MAX_SOURCES};

/// Texels per side of the map.
pub(super) const SIZE: u32 = 512;
/// Texel size (m): half the finest texel the folds are read at (`ocean::WHITECAP_TEXEL`),
/// so the map holds what the near sea's whitecaps show. The map reaches 512 m round the
/// camera (*our choice*: whitecaps further off cover a few pixels).
pub(super) const TEXEL_M: f64 = 2.0;
/// Texels the camera may move from the map's centre before the map recentres.
const RECENTRE: i64 = SIZE as i64 / 8;
/// Longest step (s) of the effects clock that still carries the levels on: a longer jump
/// (a time jump, a pause of the drawing) starts the map afresh from the folds.
const MAX_STEP_S: f64 = 2.0;
/// Workgroup side of the step.
const GROUP: u32 = 8;
/// The texture format (filterable and writable as storage everywhere).
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// `FoamHistory` uniform in `ocean.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct StepUniforms {
    /// xy: corner of texel (0, 0) relative to the camera (m), z: texel size (m), w:
    /// texels per side.
    corner: [f32; 4],
    /// xy: the shift (texels) from the map before to this one, z: most level gained this
    /// step, w: most level lost.
    step: [f32; 4],
    /// x: 1 = start afresh from the folds, y: 1 = keep the lingering foam, zw: the
    /// lingering channels' drift offset (m) from the texels.
    flags: [f32; 4],
    /// The lingering channels: xy their shift (texels) from the map before, z the share of
    /// a whitecap's lingering foam kept this step, w of the others'.
    linger: [f32; 4],
    /// x: splashes in `sources`, y: share of a whitecap's foam that lingers, z: of a
    /// wake's, splash's or sinking's.
    counts: [f32; 4],
    /// The splashes: x, z relative to the camera (m), radius (m), amount (0 … 1).
    sources: [[f32; 4]; MAX_SOURCES],
}

/// What feeds the lingering foam this step (`linger`).
#[derive(Debug, Clone, Copy)]
pub(super) struct LingerInput<'a> {
    /// The wind (render frame, m/s): the water drifts with it.
    pub wind: Vec3,
    /// The splashes (`linger::foam_sources`).
    pub sources: &'a [[f32; 4]],
}

#[derive(Debug)]
pub(super) struct FoamHistory {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    previous: wgpu::Texture,
    current: wgpu::Texture,
    previous_view: wgpu::TextureView,
    /// The frame's map, as the sea samples it.
    pub(super) view: wgpu::TextureView,
    /// The step's bind group over the sea's grids (made with them, [`Self::bind`]).
    bind_group: Option<wgpu::BindGroup>,
    /// World texel `(x, z)` of the map's texel (0, 0) as last stepped (`None`: no map yet).
    corner: Option<[i64; 2]>,
    /// Where the next step puts it (set when a view is prepared).
    next: Option<[i64; 2]>,
    /// The camera (world `x`, `z`) of the view prepared last (the frame's main view).
    camera: DVec2,
    /// The effects clock at the last step.
    last_time: Option<f64>,
    /// The lingering channels' drift with the water.
    drift: Drift,
}

impl FoamHistory {
    pub(super) fn new(device: &wgpu::Device, module: &wgpu::ShaderModule) -> Self {
        let compute = wgpu::ShaderStages::COMPUTE;
        let array = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foam history"),
            entries: &[
                super::uniform_entry(0, compute),
                array(1),
                array(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: compute,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // The wakes, the hull map and its placement (the lingering foam's sources).
                super::uniform_entry(4, compute),
                wgpu::BindGroupLayoutEntry {
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    ..super::super::texture_entry(6, true)
                },
                super::uniform_entry(7, compute),
                super::uniform_entry(9, compute),
                wgpu::BindGroupLayoutEntry {
                    visibility: compute,
                    ..super::super::texture_entry(10, false)
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: compute,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foam history"),
            bind_group_layouts: &[None, Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("foam history"),
            layout: Some(&pipeline_layout),
            module,
            entry_point: Some("foam_history_step"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("foam history"),
            size: std::mem::size_of::<StepUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let previous = texture("foam history before");
        let current = texture("foam history");
        Self {
            layout,
            pipeline,
            uniforms,
            previous_view: previous.create_view(&Default::default()),
            view: current.create_view(&Default::default()),
            previous,
            current,
            bind_group: None,
            corner: None,
            next: None,
            camera: DVec2::ZERO,
            last_time: None,
            drift: Drift::default(),
        }
    }

    /// Makes the step's bind group over the sea's uniforms, grids and sampler, the wakes
    /// and the hull map (whenever the grid textures are made).
    pub(super) fn bind(
        &mut self,
        device: &wgpu::Device,
        (ocean_uniforms, wakes): (&wgpu::Buffer, &wgpu::Buffer),
        (displacement, derivatives): (&wgpu::TextureView, &wgpu::TextureView),
        (hull_map, hull_uniforms): (&wgpu::TextureView, &wgpu::Buffer),
        sampler: &wgpu::Sampler,
    ) {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foam history"),
            layout: &self.layout,
            entries: &[
                entry(0, ocean_uniforms.as_entire_binding()),
                entry(1, wgpu::BindingResource::TextureView(displacement)),
                entry(2, wgpu::BindingResource::TextureView(derivatives)),
                entry(3, wgpu::BindingResource::Sampler(sampler)),
                entry(4, wakes.as_entire_binding()),
                entry(6, wgpu::BindingResource::TextureView(hull_map)),
                entry(7, hull_uniforms.as_entire_binding()),
                entry(9, self.uniforms.as_entire_binding()),
                entry(10, wgpu::BindingResource::TextureView(&self.previous_view)),
                entry(11, wgpu::BindingResource::TextureView(&self.view)),
            ],
        }));
    }

    /// The lingering channels' drift offset (m, x and z) from the map's texels.
    pub(super) fn drift_offset(&self) -> [f32; 2] {
        [self.drift.offset.x as f32, self.drift.offset.y as f32]
    }

    /// Places the map for a view whose camera stands at world `camera`: returns the corner
    /// of its texel (0, 0) relative to the camera (m) and 1 / the map's side (1/m) for the
    /// sea's uniforms.
    pub(super) fn place(&mut self, camera: DVec2) -> [f32; 3] {
        let want = wanted_corner(camera);
        let next = match self.next {
            Some(c) if (c[0] - want[0]).abs().max((c[1] - want[1]).abs()) <= RECENTRE => c,
            _ => want,
        };
        self.next = Some(next);
        self.camera = camera;
        let rel = corner_metres(next) - camera;
        [
            rel.x as f32,
            rel.y as f32,
            (1.0 / (f64::from(SIZE) * TEXEL_M)) as f32,
        ]
    }

    /// Records this frame's step at effects time `time` (s) with the foam's `rise` and
    /// `fall` (level a second; 0: at once) and the lingering foam's input (`None`: none
    /// kept) into `encoder`, after the grids of the frame were blended and the frame's
    /// wakes and hull map written; nothing before a view placed the map or the grids exist.
    /// Returns whether it stepped.
    pub(super) fn record(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        time: f64,
        (rise, fall): (f32, f32),
        linger: Option<LingerInput<'_>>,
    ) -> bool {
        let (Some(group), Some(next)) = (&self.bind_group, self.next) else {
            return false;
        };
        let dt = self.last_time.map(|t| time - t);
        if dt == Some(0.0) {
            // Paused, or a second step in one frame: the map stays.
            return false;
        }
        let shift = self.corner.map(|c| [next[0] - c[0], next[1] - c[1]]);
        let fresh = !matches!(dt, Some(d) if d > 0.0 && d <= MAX_STEP_S)
            || shift.is_none_or(|s| s[0].abs().max(s[1].abs()) >= i64::from(SIZE));
        let [sx, sz] = shift.filter(|_| !fresh).unwrap_or([0, 0]);
        let dt = dt.unwrap_or(0.0).max(0.0) as f32;
        let most = |rate: f32| if rate > 0.0 { rate * dt } else { 1.0e6 };
        let rel = corner_metres(next) - self.camera;
        // The lingering channels move with the water's drift (whole texels shifted here, the
        // rest kept as their offset); a fresh map starts them empty.
        let mut sources = [[0.0f32; 4]; MAX_SOURCES];
        let (mut lshift, mut count) = ([sx, sz], 0);
        if let Some(l) = &linger {
            if fresh {
                self.drift = Drift::default();
            } else {
                let v = DVec2::new(f64::from(l.wind.x), f64::from(l.wind.z))
                    * f64::from(linger::WIND_DRIFT);
                let [kx, kz] = self.drift.advance(v, f64::from(dt), TEXEL_M);
                lshift = [sx - kx, sz - kz];
            }
            count = l.sources.len().min(MAX_SOURCES);
            sources[..count].copy_from_slice(&l.sources[..count]);
        }
        let o = self.drift.offset;
        let u = StepUniforms {
            corner: [rel.x as f32, rel.y as f32, TEXEL_M as f32, SIZE as f32],
            step: [sx as f32, sz as f32, most(rise), most(fall)],
            flags: [
                f32::from(u8::from(fresh)),
                f32::from(u8::from(linger.is_some())),
                o.x as f32,
                o.y as f32,
            ],
            linger: [
                lshift[0] as f32,
                lshift[1] as f32,
                linger::keep_factor(dt, linger::WHITECAP_KEEP_S),
                linger::keep_factor(dt, linger::EVENT_KEEP_S),
            ],
            counts: [
                count as f32,
                linger::WHITECAP_CAPTURE,
                linger::EVENT_CAPTURE,
                0.0,
            ],
            sources,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
        encoder.copy_texture_to_texture(
            self.current.as_image_copy(),
            self.previous.as_image_copy(),
            self.current.size(),
        );
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("foam history"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, group, &[]);
        let groups = SIZE.div_ceil(GROUP);
        pass.dispatch_workgroups(groups, groups, 1);
        drop(pass);
        self.corner = Some(next);
        self.last_time = Some(time);
        true
    }

    /// Forgets the map (the foam no longer lingers): the next step starts afresh.
    pub(super) fn reset(&mut self) {
        self.corner = None;
        self.next = None;
        self.last_time = None;
        self.drift = Drift::default();
    }
}

/// The map's corner (world texel) that centres it on world `camera`.
fn wanted_corner(camera: DVec2) -> [i64; 2] {
    let half = i64::from(SIZE / 2);
    let t = |v: f64| (v / TEXEL_M).floor() as i64 - half;
    [t(camera.x), t(camera.y)]
}

/// World position (m) of a world texel's corner.
fn corner_metres(c: [i64; 2]) -> DVec2 {
    DVec2::new(c[0] as f64 * TEXEL_M, c[1] as f64 * TEXEL_M)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_centres_on_the_camera() {
        let c = wanted_corner(DVec2::new(1000.0, -1000.0));
        assert_eq!(c, [500 - 256, -500 - 256]);
        let m = corner_metres(c);
        // The camera stands at the map's centre.
        let centre = m + DVec2::splat(f64::from(SIZE) * TEXEL_M / 2.0);
        assert!((centre - DVec2::new(1000.0, -1000.0)).length() < TEXEL_M * 1.5);
    }
}
