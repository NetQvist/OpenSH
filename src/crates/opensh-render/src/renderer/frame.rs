//! Recording a frame: the CPU preparation (`prepare`) and then the passes in order.

use super::*;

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
        let hdr = (main && out.format == crate::pass::HDR_OUTPUT_FORMAT).then(|| {
            (
                HDR_PEAK_NITS / g.paper_white,
                g.paper_white / SCRGB_WHITE_NITS,
            )
        });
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
            if compose {
                let write = temporal_on
                    .then(|| temporal.histories().map(|(_, w)| w.clone()))
                    .flatten();
                let motion_view = (motion && g.motion_blur > 0.0)
                    .then(|| temporal.targets().map(|t| t.motion.clone()))
                    .flatten();
                source = self.prepare_compose(
                    (w3, h3),
                    (width, height, out.format),
                    write.as_ref(),
                    motion_view.as_ref(),
                    hdr,
                );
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
        self.hdr_frame = match hdr {
            Some((peak, scale)) => [
                1.0,
                peak,
                if post.finish.is_some() { 1.0 } else { scale },
                0.0,
            ],
            None => [0.0, 1.0, 1.0, 0.0],
        };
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
        // The light under the weather and by the moon; the block for weather.wgsl.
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
        let mut moving = std::mem::take(&mut self.moving);
        let temporal_frame = post.motion.then(|| {
            temporal.begin(
                &camera,
                self.render_origin,
                ((width, height), output_size),
                post.temporal,
                peak,
                frame.instances,
                &self.morphed,
                &mut moving,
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
        let bloom_levels = match view {
            Some(v) => v.targets.bloom.as_ref(),
            None => self.targets.as_ref().and_then(|t| t.bloom.as_ref()),
        }
        .map_or(0, |b| b.views.len() as u32);

        // Upload per-frame data.
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;
        // The night and twilight glow (direction-less, on top of the clear sky) for the water
        // body's scale to the horizon.
        let glow = glam::Vec3::from_slice(&weather_uniforms.night_sky[..3])
            + glam::Vec3::from_slice(&weather_uniforms.moon_sky[..3]);
        let ocean = !indoor
            && self
                .ocean
                .prepare(device, queue, &camera, &frame.lighting, glow, {
                    // The overcast deck's share of the sky (its cover × the overcast texture's).
                    weather_uniforms.clouds[0] * weather_uniforms.clouds[3]
                });
        // The sea's grids of this frame's time, blended on the GPU (only when it is drawn).
        if ocean {
            self.ocean
                .record_blend(device, queue, encoder, post.motion, main);
        }
        let terrain = !indoor && self.terrain.prepare(device, queue, &camera, aspect);
        // Effects: wakes into the ocean's uniforms, particles into the effects pass. None
        // indoors.
        let mut fx = self.effects_settings;
        if indoor {
            fx.particles = false;
            fx.wakes = false;
        }
        let v = FrameView {
            camera: &camera,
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
            self.prepare_reflection(&camera, (width, height), slot, scratch)
        } else {
            None
        };
        let mut sea = self.prepare_sea_effects(&v, scratch, encoder);
        self.prepare_particles(&v, &mut sea, scratch);
        self.write_frame_uniforms(
            &v,
            &cascades,
            weather_uniforms,
            &sea.ships,
            reflection.as_ref(),
            scratch,
        );
        // The main view's volumetric clouds (`documentation/rendering/clouds.md`).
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
                camera: &camera,
                aspect,
                origin: self.render_origin,
                size: (width, height),
                weather: &weather_uniforms,
                volume: &volume,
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
                camera: &camera,
                aspect,
                size: (width, height),
                time: self.effects.time,
                tint: wake,
            }),
        );
        // The sky just above the horizon (all azimuths) and how much the sun can glitter
        // (its height, the clouds' mean transmittance): the meter's ceiling.
        let metering = (
            weather_uniforms.night_sky[3],
            crate::exposure::glitter_weight(
                lighting.direction_to_sun.normalize_or_zero().y,
                weather_uniforms.cloud_map2[2],
            ),
        );
        self.storm.frame_spray = scratch.particles.lens_spray;
        let auto_exposure =
            self.write_post_uniforms(frame, view, bloom_levels, lighting.exposure, metering);
        self.upload_instances(scratch);
        self.tonemap
            .prepare(&self.ctx.device, out.format, post.encode);
        if let Some(t) = &temporal_frame {
            self.velocity
                .prepare(&self.ctx.device, &self.ctx.queue, &t.velocity, &moving);
            if post.temporal {
                self.taa.prepare(
                    &self.ctx.device,
                    &self.ctx.queue,
                    &t.taa,
                    post.picture.map(|p| p.format),
                );
            }
        }
        self.moving = moving;

        let (clear, sky) = match lighting.background {
            Background::Color(c) => (c, false),
            Background::Sky(_) => (glam::Vec3::ZERO, true),
        };
        let mut stats = FrameStats {
            wakes: sea.wakes,
            culled_instances: (frame.instances.len() - scratch.batches.batches_instances()) as u32,
            shadow_instances,
            ..Default::default()
        };
        let passes = Passes {
            reflection: reflection.is_some().then_some(slot),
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
        self.write_post_uniforms(frame, None, 0, exposure, (0.0, 0.0));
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

    /// Records the pass sequence (the frame graph); `post.finish` is the output of the
    /// compose pass when it runs (then `out` is its source), `post.picture` the secondary
    /// view's picture written by the temporal pass (then `out` is its source).
    #[allow(clippy::too_many_arguments)]
    fn record_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        (out, post): (FrameOutput<'_>, Post<'_>),
        view: Option<ViewTargets<'_>>,
        passes: &Passes,
        temporal: &crate::temporal::TemporalView,
        stats: &mut FrameStats,
    ) {
        let main = view.is_none();
        let device = &self.ctx.device;
        let cx = PassContext {
            targets: match view {
                Some(v) => v.targets,
                None => self.targets.as_ref().expect("targets created above"),
            },
            batches: &batches.batches,
            shadow_batches: &batches.shadow,
            meshes: &self.meshes,
            materials: &self.materials,
            instances: &self.instance_buffer,
            frame_bind_group: &self.frame_bind_group,
        };

        // GPU timing (`gpu_timer::PASSES`): a stamp before the first pass and after each.
        let timed = main && self.gpu_timer.begin(device);
        let timer = &self.gpu_timer;
        let mark = |encoder: &mut wgpu::CommandEncoder, i: u32| {
            if timed {
                timer.mark(encoder, i);
            }
        };

        // The shadow cascades and the reflection read nothing the frame's other passes
        // write: in a window frame they go into an encoder of their own, finished on a
        // worker while the caller finishes the rest (`Self::take_early_commands`,
        // `documentation/rendering/frame-survey.md`, proposal A (2)).
        let mut early =
            (main && self.split_finish && (passes.cascades > 0 || passes.reflection.is_some()))
                .then(|| {
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("shadows and reflection"),
                    })
                });
        let split = early.is_some();
        {
            let encoder = early.as_mut().unwrap_or(&mut *encoder);
            // The frame graph: passes in order. Add a pass here and in documentation/rendering/README.md.
            mark(encoder, 0);
            self.shadow.record(encoder, &cx, passes.cascades, stats);
            mark(encoder, 1);
            if let Some(slot) = passes.reflection {
                self.reflection.record(
                    encoder,
                    &cx,
                    slot,
                    &self.reflection_frame_bind_group,
                    &batches.reflection,
                    passes.terrain.then_some(&self.terrain),
                    stats,
                );
            }
            if !split {
                mark(encoder, 2);
            }
        }
        // Split: the stamp after the reflection is the main encoder's first, after the sea's
        // blend recorded before the passes (so the forward pass's time is its own; the
        // reflection's then holds the blend).
        if split {
            mark(encoder, 2);
        }
        let slot = if main {
            ReflectionSlot::Main
        } else {
            ReflectionSlot::Secondary
        };
        let reflection = self
            .reflection
            .ocean_bind_group(slot, passes.reflection.is_some());
        if main {
            self.clouds.record(encoder, cx.frame_bind_group);
            self.sky_banks.record(encoder);
        }
        self.forward.record(
            device,
            encoder,
            &cx,
            passes.clear,
            passes
                .sky
                .then(|| (self.clouds.sky_group(main), self.sky_banks.sky_group(main))),
            passes.terrain.then_some(&self.terrain),
            passes.ocean.then_some((&self.ocean, reflection)),
            self.effects_pass.count() > 0
                || self.precip.count() > 0
                || self.glare.active()
                || post.motion,
            main,
            stats,
        );
        mark(encoder, 3);
        // Motion vectors (`documentation/rendering/temporal.md`) right after the forward
        // pass: the particles then write their coverage into the temporal mask (the
        // reactive mask) under temporal anti-aliasing.
        let targets = post.motion.then(|| temporal.targets()).flatten();
        if let (Some(t), Some(sun)) = (targets, temporal.sun()) {
            let into = crate::pass::velocity::VelocityTargets {
                motion: &t.motion,
                mask: &t.mask,
                sun,
            };
            self.velocity.record(
                device,
                encoder,
                (cx.frame_bind_group, &cx.targets.depth),
                into,
                passes.ocean.then_some(&self.ocean),
                &self.meshes,
                &|m| {
                    self.morphed
                        .contains(&m)
                        .then(|| self.morphs.previous(m))
                        .flatten()
                },
                &self.moving,
            );
        }
        let reactive = targets.filter(|_| post.temporal).map(|t| &t.mask);
        self.effects_pass
            .record(device, encoder, &cx, reactive, stats);
        mark(encoder, 4);
        self.precip.record(device, encoder, &cx, reactive, stats);
        self.glare.record(device, encoder, &cx, stats);
        mark(encoder, 5);
        self.exposure_pass
            .record(encoder, &cx, passes.auto_exposure, stats);
        mark(encoder, 6);
        self.bloom_pass.record(encoder, &cx, stats);
        mark(encoder, 7);
        if main {
            self.ui.record(encoder, stats);
        }
        mark(encoder, 8);
        self.tonemap
            .record(encoder, &cx, out.view, (out.format, post.encode));
        mark(encoder, 9);
        // The temporal pass, then the compose pass (`documentation/rendering/temporal.md`).
        if post.temporal
            && let (Some(t), Some((read, write))) = (targets, temporal.histories())
        {
            let targets = crate::pass::taa::TaaTargets {
                current: out.view,
                motion: &t.motion,
                mask: &t.mask,
                history: read,
                output: write,
                picture: post.picture.map(|p| (p.view, p.format)),
            };
            self.taa
                .record(device, encoder, &targets, &self.linear_clamp);
        }
        if let Some(f) = post.finish {
            self.compose.record(encoder, f.view, f.format);
        }
        mark(encoder, 10);
        if timed {
            self.gpu_timer.resolve(encoder);
        }
        self.early_commands = early;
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
