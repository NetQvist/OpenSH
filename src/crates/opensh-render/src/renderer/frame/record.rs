use super::*;

#[cfg(test)]
mod tests;

impl Renderer {
    /// Records the pass sequence (the frame graph); `post.finish` is the output of the
    /// compose pass when it runs (then `out` is its source), `post.picture` the secondary
    /// view's picture written by the temporal pass (then `out` is its source).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        (out, post): (FrameOutput<'_>, Post<'_>),
        view: Option<ViewTargets<'_>>,
        passes: &Passes,
        temporal: &crate::temporal::TemporalView,
        stats: &mut FrameStats,
    ) {
        let timed = view.is_none() && self.gpu_timer.begin(&self.ctx.device);
        let early = self.record_early_passes(encoder, batches, view, passes, timed, stats);
        self.record_scene_passes(
            encoder,
            batches,
            (out, post),
            view,
            (passes, early.is_some(), timed),
            temporal,
            stats,
        );
        self.early_commands = early;
    }

    /// The shadow cascades and the reflection (stamps 0 to 2); in a window frame they go into an
    /// encoder of their own, which is returned.
    fn record_early_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        view: Option<ViewTargets<'_>>,
        passes: &Passes,
        timed: bool,
        stats: &mut FrameStats,
    ) -> Option<wgpu::CommandEncoder> {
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
        early
    }

    /// The passes from the forward pass to the compose pass (stamps 2 to 10).
    #[allow(clippy::too_many_arguments)]
    fn record_scene_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        (out, post): (FrameOutput<'_>, Post<'_>),
        view: Option<ViewTargets<'_>>,
        (passes, split, timed): (&Passes, bool, bool),
        temporal: &crate::temporal::TemporalView,
        stats: &mut FrameStats,
    ) {
        self.record_forward_pass(encoder, batches, view, (passes, post, split, timed), stats);
        self.record_effect_passes(
            encoder,
            batches,
            (out, post),
            view,
            (passes, timed),
            temporal,
            stats,
        );
        self.record_finish_passes(encoder, (out, post), timed, temporal);
    }

    /// The forward pass (stamps 2 and 3): the clouds and sky banks first in the main view.
    fn record_forward_pass(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        view: Option<ViewTargets<'_>>,
        (passes, post, split, timed): (&Passes, Post<'_>, bool, bool),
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

        let timer = &self.gpu_timer;
        let mark = |encoder: &mut wgpu::CommandEncoder, i: u32| {
            if timed {
                timer.mark(encoder, i);
            }
        };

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
        self.clouds.record(encoder, cx.frame_bind_group, main);
        if main {
            self.sky_banks.record(encoder);
        }
        self.forward.record(
            device,
            encoder,
            &cx,
            &batches.contact,
            passes.clear,
            passes
                .sky
                .then(|| (self.clouds.sky_group(main), self.sky_banks.sky_group(main))),
            passes.terrain.then_some(&self.terrain),
            passes
                .ocean
                .then_some((&self.ocean, (reflection, self.sky_banks.sea_group(main)))),
            self.effects_pass.count() > 0
                || self.sun_shafts.active()
                || self.room_water.active()
                || self.precip.count() > 0
                || self.glare.active()
                || post.motion
                || (self.capture && main),
            main,
            stats,
        );
        mark(encoder, 3);
    }

    /// The motion vectors, effects, precipitation, glare, exposure, bloom, UI and tonemap
    /// passes (stamps 4 to 9).
    #[allow(clippy::too_many_arguments)]
    fn record_effect_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        batches: &crate::batch::Batches,
        (out, post): (FrameOutput<'_>, Post<'_>),
        view: Option<ViewTargets<'_>>,
        (passes, timed): (&Passes, bool),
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

        let timer = &self.gpu_timer;
        let mark = |encoder: &mut wgpu::CommandEncoder, i: u32| {
            if timed {
                timer.mark(encoder, i);
            }
        };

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
        // The particles' own motion and the reactive mask, with the motion vectors.
        let particle_motion = targets.filter(|_| temporal.sun().is_some()).map(|t| {
            crate::pass::effects::MotionTargets {
                mask: &t.mask,
                motion: &t.motion,
            }
        });
        if particle_motion.is_some() {
            // The particles' clock (`prepare_particles`): the ships' when set.
            let time = if self.ships.is_empty() {
                self.effects.time
            } else {
                self.ships.time
            };
            self.effects_pass
                .prepare_motion(&self.ctx.queue, main, time, self.velocity.uniforms());
        }
        let reactive = targets.filter(|_| post.temporal).map(|t| &t.mask);
        // Sun shafts under water (`pass::sun_shafts`): part of the water's light, before the
        // particles in front of it.
        if main {
            self.sun_shafts.record(device, encoder, &cx, stats);
            // Flood water in a room (`pass::room_water`): the room's own surfaces under it.
            self.room_water.record(device, encoder, &cx, stats);
        }
        self.effects_pass.record(
            device,
            encoder,
            &cx,
            self.exposure_pass.state(),
            particle_motion,
            stats,
        );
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
    }

    /// The temporal pass, then the compose pass, and the last stamp (10).
    fn record_finish_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        (out, post): (FrameOutput<'_>, Post<'_>),
        timed: bool,
        temporal: &crate::temporal::TemporalView,
    ) {
        let device = &self.ctx.device;
        let targets = post.motion.then(|| temporal.targets()).flatten();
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
        if timed {
            self.gpu_timer.mark(encoder, 10);
            self.gpu_timer.resolve(encoder);
        }
    }
}
