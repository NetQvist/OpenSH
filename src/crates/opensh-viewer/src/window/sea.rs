//! The sea view and the animation clock, stepped each frame.

use super::*;

impl App {
    /// Status-bar text for the sea, e.g. "sea 15 m/s | 10 kn wake | smoke (paused)".
    pub(super) fn sea_status(&self) -> String {
        let text = self.sea.settings.describe();
        if self.sea.paused && !text.is_empty() {
            format!("{text} (paused)")
        } else {
            text
        }
    }

    /// Advances the sea clock, asks the worker for grids and sets the renderer's ocean and
    /// effects. Returns true while the sea animates (keep redrawing).
    pub(super) fn step_sea(&mut self) -> Result<bool> {
        if !self.sea.needs_prepare() {
            self.sea_step = None;
            return Ok(false);
        }
        let now = Instant::now();
        if self.sea.animating() {
            let dt = self
                .sea_step
                .map_or(0.0, |t| (now - t).as_secs_f32().min(MAX_STEP));
            self.sea.clock += f64::from(dt);
            self.sea_step = Some(now);
        } else {
            self.sea_step = None;
        }
        if self.sea.settings.ocean {
            if self.sea_worker.is_none() {
                self.sea_worker = Some(SeaWorker::spawn(self.sea_seed)?);
            }
            if let Some(w) = self.sea_worker.as_mut() {
                w.update(self.sea.settings.sea_state(), self.sea.clock);
                w.wait_first(FIRST_SEA_WAIT);
            }
        }
        let Some(run) = self.running.as_ref() else {
            return Ok(false);
        };
        let grids = self.sea_worker.as_ref().and_then(SeaWorker::latest);
        self.sea.prepare(
            &mut self.renderer,
            &run.scene.instances,
            run.scene.bounds.max.y,
            grids,
        )?;
        Ok(self.sea.animating())
    }

    /// Advances a playing animation by the real time since the last step and poses the
    /// scene. Returns true while playing.
    pub(super) fn step_animation(&mut self) -> bool {
        let (Some(anim), Some(run)) = (self.anim.as_mut(), self.running.as_mut()) else {
            return false;
        };
        if !anim.playing {
            self.anim_clock = None;
            return false;
        }
        let now = Instant::now();
        let dt = self
            .anim_clock
            .map_or(0.0, |t| (now - t).as_secs_f32().min(MAX_STEP));
        self.anim_clock = Some(now);
        anim.advance(f64::from(dt));
        anim.apply(&mut run.scene.instances);
        let due = self
            .anim_status_at
            .is_none_or(|t| (now - t).as_secs_f32() >= ANIM_STATUS_PERIOD);
        if due {
            self.anim_status_at = Some(now);
            self.ui.anim = Some(anim.describe());
            self.ui.dirty = true;
        }
        true
    }
}
