//! Drawing one frame.

use super::*;

impl App {
    pub(super) fn redraw_requested(&mut self, event_loop: &ActiveEventLoop) {
        let moved = self.step();
        let animating = self.step_animation();
        let at_sea = match self.step_sea() {
            Ok(on) => on,
            Err(e) => {
                self.fail(event_loop, e);
                return;
            }
        };
        let Some(run) = self.running.as_mut() else {
            return;
        };
        if moved {
            run.update_title();
        }
        if self.ui.dirty {
            let size = run.window.inner_size();
            if size.width > 0 && size.height > 0 {
                let image = self.ui.draw(size.width, size.height);
                self.renderer.set_overlay(Some(&image));
            }
        }
        let now = Instant::now();
        let delta_time = self
            .last_frame
            .map(|t| now.duration_since(t).as_secs_f32().min(MAX_STEP));
        self.last_frame = Some(now);
        let instances: &[DrawInstance] = if self.sea.needs_prepare() {
            self.sea.instances()
        } else {
            &run.scene.instances
        };
        // The weather's clock (falling rain, drifting clouds) and the animated textures'
        // run with the sea's.
        self.renderer.set_material_clock(self.sea.clock);
        if let Some(mut w) = self.renderer.weather() {
            w.time_s = self.sea.clock;
            self.renderer.set_weather(Some(&w));
        }
        let frame = FrameDesc {
            lighting: self.sun.lighting(),
            delta_time,
            instances,
            ..run.scene.frame(run.camera())
        };
        let view = (
            frame.camera,
            frame.lighting,
            self.renderer.exposure_settings(),
        );
        if self.last_view.as_ref() != Some(&view) || animating {
            self.settle_until = Some(now + Duration::from_secs_f32(SETTLE_SECONDS));
            self.last_view = Some(view);
        }
        let settling = self.settle_until.is_some_and(|t| now < t);
        if let Err(e) = self.renderer.render_to_surface(&mut run.surface, &frame) {
            self.fail(event_loop, e.into());
            return;
        }
        self.frames += 1;
        let more = match self.exit_after {
            Some(n) if self.frames >= n => {
                println!("presented {} frames", self.frames);
                event_loop.exit();
                false
            }
            Some(_) => true,
            None => {
                animating
                    || at_sea
                    || settling
                    || (run.mode == Mode::Fly && any_moving(&self.input.keys))
            }
        };
        if more {
            run.window.request_redraw();
            self.quiet_more = true;
        } else {
            self.input.last_step = None;
        }
    }
}
