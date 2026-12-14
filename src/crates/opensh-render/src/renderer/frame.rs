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
        // The main view draws its 3D image at the render scale into the compose pass's
        // source when the display settings need that pass; the compose pass then writes
        // `out` (`documentation/rendering/graphics.md`).
        let mut finish = None;
        let source;
        let mut out = out;
        if view.is_none() {
            let ((w3, h3), compose) = self.main_view_size(width, height);
            self.ensure_targets(w3, h3);
            if compose {
                source = self.prepare_compose((w3, h3), (width, height, out.format));
                finish = Some(out);
                out = FrameOutput {
                    view: &source,
                    format: crate::pass::compose::SOURCE_FORMAT,
                    width: w3,
                    height: h3,
                };
            }
        }
        // The working lists live in `self` between frames; taken out while the steps run.
        let mut scratch = std::mem::take(&mut self.scratch);
        let result = self.encode_with(encoder, frame, out, finish, view, &mut scratch);
        self.scratch = scratch;
        let stats = result?;
        self.stats = FrameStats {
            cpu_micros: start.elapsed().as_micros() as u64,
            ..stats
        };
        Ok(())
    }

    /// [`Self::encode_frame`] after the checks: prepares the frame, then records the passes.
    fn encode_with(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        out: FrameOutput<'_>,
        finish: Option<FrameOutput<'_>>,
        view: Option<ViewTargets<'_>>,
        scratch: &mut FrameScratch,
    ) -> Result<FrameStats, RenderError> {
        let main = view.is_none();
        if main && self.world_hidden {
            return Ok(self.encode_hidden(encoder, frame, (out, finish)));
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
                .prepare(device, queue, &camera, &frame.lighting, glow);
        // The sea's grids of this frame's time, blended on the GPU (only when it is drawn).
        if ocean {
            self.ocean.record_blend(device, queue, encoder);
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
        let auto_exposure = self.write_post_uniforms(frame, view, bloom_levels, lighting.exposure);
        self.upload_instances(scratch);
        self.tonemap.prepare(&self.ctx.device, out.format);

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
            (out, finish),
            view,
            &passes,
            &mut stats,
        );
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
        (out, finish): (FrameOutput<'_>, Option<FrameOutput<'_>>),
    ) -> FrameStats {
        let mut stats = FrameStats::default();
        let exposure = frame.lighting.exposure;
        self.write_post_uniforms(frame, None, 0, exposure);
        self.tonemap.prepare(&self.ctx.device, out.format);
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
        self.tonemap.record(encoder, &cx, out.view, out.format);
        if let Some(f) = finish {
            self.compose.record(encoder, f.view, f.format);
        }
        stats
    }

    /// Records the pass sequence (the frame graph); `finish` is the output of the compose
    /// pass when it runs (then `out` is its source).
    fn record_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        (out, finish): (FrameOutput<'_>, Option<FrameOutput<'_>>),
        view: Option<ViewTargets<'_>>,
        passes: &Passes,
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
        mark(encoder, 2);
        let slot = if main {
            ReflectionSlot::Main
        } else {
            ReflectionSlot::Secondary
        };
        let reflection = self
            .reflection
            .ocean_bind_group(slot, passes.reflection.is_some());
        self.forward.record(
            encoder,
            &cx,
            passes.clear,
            passes.sky,
            passes.terrain.then_some(&self.terrain),
            passes.ocean.then_some((&self.ocean, reflection)),
            self.effects_pass.count() > 0 || self.precip.count() > 0,
            stats,
        );
        mark(encoder, 3);
        self.effects_pass.record(device, encoder, &cx, stats);
        mark(encoder, 4);
        self.precip.record(device, encoder, &cx, stats);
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
        self.tonemap.record(encoder, &cx, out.view, out.format);
        if let Some(f) = finish {
            self.compose.record(encoder, f.view, f.format);
        }
        mark(encoder, 9);
        if timed {
            self.gpu_timer.resolve(encoder);
        }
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
