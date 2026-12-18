//! Recording a frame: the CPU preparation (`prepare`) and then the passes in order.

use super::*;

mod record;

/// The light of a frame: the weather's lighting and uniforms, the shadow cascades.
struct FrameLight {
    weather_lighting: Lighting,
    weather_uniforms: WeatherUniforms,
    cascades: Vec<crate::shadow::Cascade>,
    shadow_instances: u32,
}

/// The HDR output's extended tone curve (peak, scale) when `on`.
fn hdr_curve(on: bool, g: &GraphicsSettings) -> Option<(f32, f32)> {
    on.then(|| {
        (
            HDR_PEAK_NITS / g.paper_white,
            g.paper_white / SCRGB_WHITE_NITS,
        )
    })
}

/// The frame's HDR parameters for the shaders; `composed`: the compose pass finishes the
/// picture.
fn hdr_frame_of(hdr: Option<(f32, f32)>, composed: bool) -> [f32; 4] {
    match hdr {
        Some((peak, scale)) => [1.0, peak, if composed { 1.0 } else { scale }, 0.0],
        None => [0.0, 1.0, 1.0, 0.0],
    }
}

impl Renderer {
    pub(super) fn ensure_targets(&mut self, width: u32, height: u32) {
        let levels = self.bloom_levels(width, height);
        if let Some(t) = &self.targets
            && (t.width, t.height) == (width, height)
            && t.bloom.as_ref().map_or(0, |b| b.views.len() as u32) == levels
        {
            return;
        }
        let device = &self.ctx.device;
        self.targets = Some(FrameTargets::new(
            device,
            (width, height),
            self.samples,
            levels,
            |hdr| {
                self.bloom_pass
                    .chain(device, hdr, width, height, levels, &self.linear_clamp)
            },
            |hdr| self.exposure_pass.bind_group(device, hdr),
            |hdr, bloom| self.tonemap_bind_group(hdr, bloom),
        ));
    }

    /// Records the whole frame into `encoder`, ending in `output`: CPU preparation, then
    /// the pass sequence. `view` is `Some` for a secondary view: its own targets, always
    /// outdoors, no shadows, exposure metering, bloom or interface.
    pub(super) fn encode_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        out: FrameOutput<'_>,
        view: Option<ViewTargets<'_>>,
    ) -> Result<(), RenderError> {
        let (width, height) = (out.width, out.height);
        if width == 0 || height == 0 || width > MAX_OUTPUT_SIZE || height > MAX_OUTPUT_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        let start = Instant::now();
        let main = view.is_none();
        let g = self.graphics;
        let shown = !(main && self.world_hidden);
        // Animated textures at the world clock (no work without any).
        self.write_texture_animations();
        // The meshes whose morphs changed since the last frame (their vertices moved). The
        // secondary view is drawn just before the main frame: it looks without taking.
        self.morphed = if main {
            self.morphs.take_posed()
        } else {
            self.morphs.posed().clone()
        };
        // Motion vectors and the temporal history (`documentation/rendering/temporal.md`);
        // each view has its own history.
        let motion = g.motion_vectors() && shown;
        let temporal_on = g.temporal() && shown;
        let mut temporal = std::mem::take(if main {
            &mut self.temporal
        } else {
            &mut self.secondary_temporal
        });
        if !shown {
            temporal.reset();
        }
        // An HDR window surface (`graphics.md`, "HDR output"): the extended tone curve and
        // linear scRGB at paper white.
        let hdr = hdr_curve(main && out.format == crate::pass::HDR_OUTPUT_FORMAT, &g);
        // The main view draws its 3D image at the render scale into the compose pass's
        // source when the display settings need that pass; the compose pass then writes
        // `out` (`documentation/rendering/graphics.md`). A secondary view with temporal
        // anti-aliasing tonemaps into its temporal source; the temporal pass writes its
        // picture.
        let mut post = Post {
            finish: None,
            picture: None,
            motion,
            temporal: temporal_on,
            encode: false,
        };
        let source;
        let mut out = out;
        if main {
            let (composed, (w3, h3)) = self.prepare_main_view(
                &mut temporal,
                (width, height, out.format),
                (motion, temporal_on),
                hdr,
            );
            if let Some(composed) = composed {
                source = composed;
                post.finish = Some(out);
                out = FrameOutput {
                    view: &source,
                    format: if hdr.is_some() {
                        crate::pass::compose::HDR_SOURCE_FORMAT
                    } else {
                        crate::pass::compose::SOURCE_FORMAT
                    },
                    width: w3,
                    height: h3,
                };
            }
        } else if motion {
            temporal.ensure_targets(
                &self.ctx.device,
                (width, height),
                (width, height),
                temporal_on,
                temporal_on.then_some(crate::pass::compose::SOURCE_FORMAT),
            );
            if temporal_on && let Some(src) = temporal.targets().and_then(|t| t.source.clone()) {
                source = src;
                post.picture = Some(out);
                out = FrameOutput {
                    view: &source,
                    format: crate::pass::compose::SOURCE_FORMAT,
                    width,
                    height,
                };
            }
        }
        post.encode = crate::pass::tonemap::encodes(
            out.format,
            post.finish.is_some() || post.picture.is_some(),
        );
        self.hdr_frame = hdr_frame_of(hdr, post.finish.is_some());
        // The working lists live in `self` between frames; taken out while the steps run.
        let mut scratch = std::mem::take(&mut self.scratch);
        // No particles built (a room, effects off): no spray at the lens.
        scratch.particles.lens_spray = 0.0;
        let result = self.encode_with(encoder, frame, out, post, view, &mut scratch, &mut temporal);
        self.scratch = scratch;
        *(if main {
            &mut self.temporal
        } else {
            &mut self.secondary_temporal
        }) = temporal;
        let stats = result?;
        self.stats = FrameStats {
            cpu_micros: start.elapsed().as_micros() as u64,
            ..stats
        };
        Ok(())
    }

    /// [`Self::encode_frame`] after the checks: prepares the frame, then records the passes.
    #[allow(clippy::too_many_arguments)]
    fn encode_with(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        out: FrameOutput<'_>,
        post: Post<'_>,
        view: Option<ViewTargets<'_>>,
        scratch: &mut FrameScratch,
        temporal: &mut crate::temporal::TemporalView,
    ) -> Result<FrameStats, RenderError> {
        let main = view.is_none();
        if main && self.world_hidden {
            return Ok(self.encode_hidden(encoder, frame, (out, post)));
        }
        let (width, height) = (out.width, out.height);
        let camera = frame.camera;
        let cull = crate::cull::ViewCull::new(&camera, width, height, self.cull);
        let casters = self.prepare_draws(frame, &cull, scratch)?;
        let aspect = width as f32 / height as f32;
        let indoor = main && self.interior.is_some();
        let FrameLight {
            weather_lighting,
            weather_uniforms,
            cascades,
            shadow_instances,
        } = self.prepare_light(frame, (aspect, casters), (main, indoor), scratch);
        let lighting = &weather_lighting;
        let mut moving = std::mem::take(&mut self.moving);
        let temporal_frame =
            self.begin_temporal(temporal, frame, &post, (width, height), &mut moving);
        let bloom_levels = match view {
            Some(v) => v.targets.bloom.as_ref(),
            None => self.targets.as_ref().and_then(|t| t.bloom.as_ref()),
        }
        .map_or(0, |b| b.views.len() as u32);

        // Upload per-frame data.
        let (ocean, terrain) = self.prepare_sea_and_terrain(
            encoder,
            frame,
            (&camera, aspect),
            (main, indoor),
            (post.motion, &weather_uniforms),
        );
        let (wakes, reflection_slot) = self.prepare_effects(
            encoder,
            (&camera, width, height),
            (main, indoor, ocean),
            (lighting, &cascades, weather_uniforms),
            scratch,
        );
        self.prepare_sky_layers(
            &camera,
            (width, height),
            (main, indoor, ocean),
            lighting,
            &weather_uniforms,
        );
        // The sky just above the horizon (all azimuths) and how much the sun can glitter
        // (its height, the clouds' mean transmittance): the meter's ceiling. Unlike the halo
        // (`apply_data_sky`), the transmittance stays with the clouds off: the sea's sun light
        // keeps the weather's level then (`weather.wgsl` `wx_cloud_shadow`), so the glitter
        // drawn is dimmed by it too.
        let metering = (
            weather_uniforms.night_sky[3],
            crate::exposure::glitter_weight(
                lighting.direction_to_sun.normalize_or_zero().y,
                weather_uniforms.cloud_map2[2],
            ),
            Some(aspect),
        );
        self.storm.frame_spray = scratch.particles.lens_spray;
        let auto_exposure =
            self.write_post_uniforms(frame, view, bloom_levels, lighting.exposure, metering);
        self.upload_instances(scratch);
        self.tonemap
            .prepare(&self.ctx.device, out.format, post.encode);
        if let Some(t) = &temporal_frame {
            self.prepare_temporal_passes(t, &post, &moving);
        }
        self.moving = moving;

        let (clear, sky) = match lighting.background {
            Background::Color(c) => (c, false),
            Background::Sky(_) => (glam::Vec3::ZERO, true),
        };
        let mut stats = FrameStats {
            wakes,
            culled_instances: (frame.instances.len() - scratch.batches.batches_instances()) as u32,
            shadow_instances,
            ..Default::default()
        };
        let passes = Passes {
            reflection: reflection_slot,
            cascades: cascades.len(),
            clear,
            sky,
            terrain,
            ocean,
            auto_exposure: auto_exposure && main,
        };
        self.record_passes(
            encoder,
            &scratch.batches,
            (out, post),
            view,
            &passes,
            temporal,
            &mut stats,
        );
        if post.temporal {
            temporal.finish();
        }
        Ok(stats)
    }

    /// The effects of the frame: wakes into the ocean's uniforms, particles into the effects
    /// pass (none indoors), then the frame uniforms. Returns the number of wakes drawn and the
    /// reflection's slot when it is drawn.
    fn prepare_effects(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        (camera, width, height): (&Camera, u32, u32),
        (main, indoor, ocean): (bool, bool, bool),
        (lighting, cascades, weather_uniforms): (
            &Lighting,
            &[crate::shadow::Cascade],
            WeatherUniforms,
        ),
        scratch: &mut FrameScratch,
    ) -> (u32, Option<ReflectionSlot>) {
        // Effects: wakes into the ocean's uniforms, particles into the effects pass. None
        // indoors.
        let mut fx = self.effects_settings;
        if indoor {
            fx.particles = false;
            fx.wakes = false;
        }
        let v = FrameView {
            camera,
            width,
            height,
            indoor,
            ocean,
            lighting,
            fx,
        };
        let slot = if main {
            ReflectionSlot::Main
        } else {
            ReflectionSlot::Secondary
        };
        let reflection = if ocean {
            self.prepare_reflection(camera, (width, height), slot, scratch)
        } else {
            None
        };
        let mut sea = self.prepare_sea_effects(&v, scratch, encoder);
        if main && ocean {
            // The foam history and the lingering foam (after the frame's wakes and hull map).
            self.ocean.record_foam(
                &self.ctx.queue,
                encoder,
                &self.effects,
                camera.position,
                fx.wakes,
            );
        }
        self.prepare_particles(&v, &mut sea, scratch);
        self.write_frame_uniforms(
            &v,
            cascades,
            weather_uniforms,
            &sea.ships,
            reflection.as_ref(),
            scratch,
        );
        (sea.wakes, reflection.is_some().then_some(slot))
    }

    /// The jitter and the motion vectors' inputs (`documentation/rendering/temporal.md`) of a
    /// frame drawn at `(width, height)`; `moving` takes the instances that moved.
    fn begin_temporal(
        &mut self,
        temporal: &mut crate::temporal::TemporalView,
        frame: &FrameDesc<'_>,
        post: &Post<'_>,
        (width, height): (u32, u32),
        moving: &mut Vec<(MeshHandle, crate::temporal::MovingRaw)>,
    ) -> Option<crate::temporal::TemporalFrame> {
        // The jitter and the motion vectors' inputs (`documentation/rendering/temporal.md`).
        let output_size = post
            .finish
            .or(post.picture)
            .map_or((width, height), |f| (f.width, f.height));
        let peak = if self.hdr_frame[0] > 0.5 {
            opensh_core::color::linear_to_srgb_unclamped(self.hdr_frame[1])
        } else {
            1.0
        };
        let temporal_frame = post.motion.then(|| {
            temporal.begin(
                &frame.camera,
                self.render_origin,
                ((width, height), output_size),
                post.temporal,
                peak,
                frame.instances,
                &self.morphed,
                moving,
            )
        });
        self.jittered = temporal_frame.filter(|_| post.temporal).map(|t| t.jittered);
        // Upscaling: the textures sample the level the output's size would (as FSR 2
        // advises), so the history gathers their detail.
        self.lod_bias = if post.temporal && output_size.1 > height {
            (height as f32 / output_size.1 as f32).log2()
        } else {
            0.0
        };
        temporal_frame
    }

    /// The main view's volumetric clouds (`documentation/rendering/clouds.md`) and the data's
    /// cloud banks (`documentation/rendering/sky-banks.md`), prepared for this view.
    fn prepare_sky_layers(
        &mut self,
        camera: &Camera,
        (width, height): (u32, u32),
        (main, indoor, ocean): (bool, bool, bool),
        lighting: &Lighting,
        weather_uniforms: &WeatherUniforms,
    ) {
        let aspect = width as f32 / height as f32;
        let volumetric = main
            && !indoor
            && !self.camera_under_water
            && matches!(lighting.background, Background::Sky(_))
            && self.weather.settings.clouds == crate::weather::CloudQuality::Volumetric;
        let volume = self.weather.volume;
        self.clouds.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            volumetric.then_some(crate::pass::clouds::CloudsInput {
                camera,
                aspect,
                origin: self.render_origin,
                size: (width, height),
                weather: weather_uniforms,
                volume: &volume,
                layer: self.cloud_layer_uniform(indoor),
                data_sky: self.data_sky.uniforms(self.weather.sky_horizon, 1.0),
            }),
        );
        // The data's cloud banks (`documentation/rendering/sky-banks.md`): with any clouds.
        let banks = main
            && !indoor
            && !self.camera_under_water
            && matches!(lighting.background, Background::Sky(_))
            && self.weather.settings.clouds.on();
        let wake = opensh_core::color::srgb_to_linear_rgb_clamped(self.ocean.look().wake);
        self.sky_banks.prepare(
            &self.ctx.device,
            &self.ctx.queue,
            banks.then_some(crate::pass::sky_banks::BanksInput {
                camera,
                aspect,
                size: (width, height),
                time: self.effects.time,
                tint: wake,
                // The banks the data reflects, mirrored for the sea (`ocean.wgsl`).
                sea: ocean,
            }),
        );
    }

    /// The velocity and temporal passes' uniforms for the frame's temporal state.
    fn prepare_temporal_passes(
        &mut self,
        t: &crate::temporal::TemporalFrame,
        post: &Post<'_>,
        moving: &[(MeshHandle, crate::temporal::MovingRaw)],
    ) {
        self.velocity
            .prepare(&self.ctx.device, &self.ctx.queue, &t.velocity, moving);
        if post.temporal {
            self.taa.prepare(
                &self.ctx.device,
                &self.ctx.queue,
                &t.taa,
                post.picture.map(|p| p.format),
            );
        }
    }

    /// The sea (its grids of this frame's time, blended on the GPU) and the terrain for the
    /// view; whether each is drawn.
    fn prepare_sea_and_terrain(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        (camera, aspect): (&Camera, f32),
        (main, indoor): (bool, bool),
        (motion, weather_uniforms): (bool, &WeatherUniforms),
    ) -> (bool, bool) {
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;
        // The night and twilight glow (direction-less, on top of the clear sky) for the water
        // body's scale to the horizon.
        let glow = glam::Vec3::from_slice(&weather_uniforms.night_sky[..3])
            + glam::Vec3::from_slice(&weather_uniforms.moon_sky[..3]);
        self.ocean.set_lingering(self.graphics.lingering_foam);
        let ocean = !indoor
            && self
                .ocean
                .prepare(device, queue, camera, &frame.lighting, glow, {
                    // The overcast deck's share of the sky (its cover × the overcast texture's).
                    weather_uniforms.clouds[0] * weather_uniforms.clouds[3]
                });
        // The sea's grids of this frame's time, blended on the GPU (only when it is drawn).
        if ocean {
            self.ocean
                .record_blend(device, queue, encoder, motion, main);
        }
        let terrain = !indoor && self.terrain.prepare(device, queue, camera, aspect);
        (ocean, terrain)
    }

    /// The light under the weather and by the moon (the block for weather.wgsl) and the sun's
    /// shadow cascades for the view, with the shadow instances.
    fn prepare_light(
        &mut self,
        frame: &FrameDesc<'_>,
        (aspect, casters): (f32, Aabb),
        (main, indoor): (bool, bool),
        scratch: &mut FrameScratch,
    ) -> FrameLight {
        let camera = frame.camera;
        let (weather_lighting, weather_uniforms) = if indoor {
            (frame.lighting, WeatherUniforms::off())
        } else {
            self.weather.prepare(&frame.lighting)
        };
        let lighting = &weather_lighting;
        let cascades = if main && !indoor && lighting.sun_color.max_element() > 0.0 {
            fit_cascades(
                &camera,
                aspect,
                lighting.direction_to_sun,
                &self.shadow.settings(),
                casters,
            )
        } else {
            Vec::new()
        };
        let shadow_instances = self.prepare_shadow_draws(&cascades, scratch);
        FrameLight {
            weather_lighting,
            weather_uniforms,
            cascades,
            shadow_instances,
        }
    }

    /// The main view's targets at the render scale (and their temporal history): the compose
    /// pass's source picture, when the display settings need that pass, and the render size.
    fn prepare_main_view(
        &mut self,
        temporal: &mut crate::temporal::TemporalView,
        (width, height, format): (u32, u32, wgpu::TextureFormat),
        (motion, temporal_on): (bool, bool),
        hdr: Option<(f32, f32)>,
    ) -> (Option<wgpu::TextureView>, (u32, u32)) {
        let g = self.graphics;
        let ((w3, h3), compose) = self.main_view_size(width, height);
        self.ensure_targets(w3, h3);
        if motion {
            temporal.ensure_targets(
                &self.ctx.device,
                (w3, h3),
                (width, height),
                temporal_on,
                None,
            );
        }
        let source = compose.then(|| {
            let write = temporal_on
                .then(|| temporal.histories().map(|(_, w)| w.clone()))
                .flatten();
            let motion_view = (motion && g.motion_blur > 0.0)
                .then(|| temporal.targets().map(|t| t.motion.clone()))
                .flatten();
            self.prepare_compose(
                (w3, h3),
                (width, height, format),
                write.as_ref(),
                motion_view.as_ref(),
                hdr,
            )
        });
        (source, (w3, h3))
    }

    /// A main frame whose 3D scene a full-screen page hides ([`Self::set_world_hidden`]):
    /// the HDR image cleared to black, then the interface layer, the tonemap (which lays
    /// the layer and overlay over it) and the compose pass. No 3D preparation (draw lists,
    /// shadows, sea, effects) and no exposure metering (the adapted value is kept).
    fn encode_hidden(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        (out, post): (FrameOutput<'_>, Post<'_>),
    ) -> FrameStats {
        let mut stats = FrameStats::default();
        let exposure = frame.lighting.exposure;
        self.storm.frame_spray = 0.0;
        self.write_post_uniforms(frame, None, 0, exposure, (0.0, 0.0, None));
        self.tonemap
            .prepare(&self.ctx.device, out.format, post.encode);
        let targets = self
            .targets
            .as_ref()
            .expect("targets created by encode_frame");
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hidden scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.hdr,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        self.ui.record(encoder, &mut stats);
        let cx = PassContext {
            targets,
            batches: &[],
            shadow_batches: &[],
            meshes: &self.meshes,
            materials: &self.materials,
            instances: &self.instance_buffer,
            frame_bind_group: &self.frame_bind_group,
        };
        self.tonemap
            .record(encoder, &cx, out.view, (out.format, post.encode));
        if let Some(f) = post.finish {
            self.compose.record(encoder, f.view, f.format);
        }
        stats
    }
}

/// Where a frame is drawn: the output view, its format and size.
#[derive(Debug, Clone, Copy)]
pub(super) struct FrameOutput<'a> {
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
}

/// Paper white of scRGB's 1.0 (nits).
const SCRGB_WHITE_NITS: f32 = 80.0;
/// The brightest an HDR output's tone curve reaches (nits; displays' peaks are not queried).
const HDR_PEAK_NITS: f32 = 1000.0;

/// The steps after the tonemap of a frame.
#[derive(Debug, Clone, Copy)]
struct Post<'a> {
    /// The compose pass's output (then the tonemap writes its source).
    finish: Option<FrameOutput<'a>>,
    /// The secondary view's picture, written by the temporal pass.
    picture: Option<FrameOutput<'a>>,
    /// The motion vectors pass runs.
    motion: bool,
    /// The temporal pass runs (jittered frame).
    temporal: bool,
    /// The tonemap encodes to sRGB itself.
    encode: bool,
}

/// What the passes of a frame draw, decided by the preparation.
#[derive(Debug, Clone, Copy)]
struct Passes {
    /// The reflection pass runs into this view's picture.
    reflection: Option<ReflectionSlot>,
    /// Shadow cascades to render.
    cascades: usize,
    /// Background colour (when there is no sky).
    clear: glam::Vec3,
    sky: bool,
    terrain: bool,
    ocean: bool,
    /// The auto-exposure passes run (main view only).
    auto_exposure: bool,
}
