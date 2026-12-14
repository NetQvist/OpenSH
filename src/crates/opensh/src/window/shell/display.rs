//! The display settings in the window (`documentation/game/settings.md`, "Graphics"):
//! window mode and resolution, vertical sync, the frame cap, the renderer's graphics
//! options and the outside cameras' field of view; what the monitor and GPU offer the
//! Graphics page.

use super::*;
use opensh_ui::screens::graphics::DisplayCaps;
use opensh_ui::settings::{FullScreenMode, VideoSettings};
use winit::event_loop::ControlFlow;
use winit::monitor::MonitorHandle;

impl Shell {
    /// The full-screen mode the settings ask for on `monitor` (`None`: windowed). Exclusive
    /// takes the monitor's mode of the chosen resolution (else of its own size, else the
    /// largest) with the highest refresh rate; without a monitor, borderless.
    pub(in crate::window) fn fullscreen_for(
        v: &VideoSettings,
        monitor: Option<MonitorHandle>,
    ) -> Option<Fullscreen> {
        if !v.full_screen {
            return None;
        }
        if v.graphics.full_screen_mode == FullScreenMode::Borderless {
            return Some(Fullscreen::Borderless(None));
        }
        let Some(monitor) = monitor else {
            return Some(Fullscreen::Borderless(None));
        };
        let size = |m: &winit::monitor::VideoModeHandle| (m.size().width, m.size().height);
        let wanted = v
            .resolution
            .unwrap_or_else(|| (monitor.size().width, monitor.size().height));
        let modes: Vec<_> = monitor.video_modes().collect();
        let best = modes
            .iter()
            .filter(|m| size(m) == wanted)
            .max_by_key(|m| (m.refresh_rate_millihertz(), m.bit_depth()))
            .or_else(|| {
                modes.iter().max_by_key(|m| {
                    let (w, h) = size(m);
                    (u64::from(w) * u64::from(h), m.refresh_rate_millihertz())
                })
            });
        match best {
            Some(m) => Some(Fullscreen::Exclusive(m.clone())),
            None => Some(Fullscreen::Borderless(None)),
        }
    }

    /// Applies new video settings to the window, the surface, the renderer and the running
    /// game, against the ones in use (`self.settings`): everything at once, the MSAA count
    /// too (unless `--msaa` was given).
    pub(in crate::window) fn apply_display(&mut self, new: &VideoSettings) {
        let old = self.settings.video.clone();
        crate::graphics::apply(&mut self.renderer, &new.graphics, !self.args.msaa_given);
        if let Some(g) = self.game.as_mut() {
            g.view.outside_fov = crate::graphics::outside_fov(&new.graphics);
        }
        self.frame_interval = crate::graphics::frame_interval(&new.graphics);
        let Some(run) = self.running.as_mut() else {
            return;
        };
        run.surface
            .set_vsync_mode(&self.renderer, crate::graphics::vsync(new));
        run.surface.set_hdr(&self.renderer, new.graphics.hdr);
        let w = &run.window;
        let mode_changed = new.full_screen != old.full_screen
            || (new.full_screen
                && (new.graphics.full_screen_mode != old.graphics.full_screen_mode
                    || (new.graphics.full_screen_mode == FullScreenMode::Exclusive
                        && new.resolution != old.resolution)));
        // Quiet mode never goes full screen (`opensh_core::quiet`).
        if mode_changed && !self.quiet {
            w.set_fullscreen(Self::fullscreen_for(new, w.current_monitor()));
        }
        if !new.full_screen
            && let Some((width, height)) = new.resolution
            && (mode_changed || new.resolution != old.resolution)
        {
            let _ = w.request_inner_size(PhysicalSize::new(width, height));
        }
    }

    /// What the monitor and GPU offer the Graphics page.
    pub(in crate::window) fn display_caps(&self) -> DisplayCaps {
        let mut resolutions: Vec<(u32, u32)> = self
            .window()
            .and_then(Window::current_monitor)
            .map(|m| {
                m.video_modes()
                    .map(|v| (v.size().width, v.size().height))
                    .filter(|&(w, h)| w >= 800 && h >= 600)
                    .collect()
            })
            .unwrap_or_default();
        resolutions.sort_by_key(|&(w, h)| (u64::from(w) * u64::from(h), w));
        resolutions.dedup();
        DisplayCaps {
            resolutions,
            msaa: self.renderer.msaa_supported(),
            msaa_running: self.renderer.msaa_samples(),
            adaptive_vsync: self
                .running
                .as_ref()
                .is_some_and(|r| r.surface.supports_adaptive_vsync()),
            hdr: self
                .running
                .as_ref()
                .is_some_and(|r| r.surface.supports_hdr()),
        }
    }

    /// Asks for the next frame, or under the frame cap waits until it is due.
    pub(in crate::window) fn pace_frames(&mut self, event_loop: &ActiveEventLoop) {
        let Some(w) = self.window() else {
            return;
        };
        if let (Some(_), Some(due)) = (self.frame_interval, self.next_frame)
            && Instant::now() < due
        {
            event_loop.set_control_flow(ControlFlow::WaitUntil(due));
            return;
        }
        if self.quiet {
            // An invisible window gets no redraw events (Windows sends no paint message to
            // it): draw here, then come straight back. The swap chain still presents, so
            // vertical sync paces the frames as in a visible window.
            event_loop.set_control_flow(ControlFlow::Poll);
            if let Err(e) = self.redraw(event_loop) {
                self.error = Some(e);
                event_loop.exit();
            }
            return;
        }
        event_loop.set_control_flow(ControlFlow::Wait);
        w.request_redraw();
    }

    /// Notes a frame drawn at `now` for the frame cap: the next one is due an interval
    /// after the last due time (steady pacing), or after `now` when it fell behind.
    pub(in crate::window) fn frame_drawn(&mut self, now: Instant) {
        self.next_frame = self.frame_interval.map(|step| match self.next_frame {
            Some(due) if due + step > now => due + step,
            _ => now + step,
        });
    }
}
