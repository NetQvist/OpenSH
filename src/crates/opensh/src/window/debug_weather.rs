//! The game's hooks for the debug panel of weather and time (`crate::debug_weather`):
//! its keys, the mission clock following the simulation's clock shift, and drawing.

use super::*;
use crate::debug_weather::{KeyResult, PanelContext};

impl Game {
    /// The debug panel's keys (Ctrl+F9 and, while it is open, its own); true if taken.
    pub(super) fn debug_panel_key(&mut self, code: KeyCode) -> bool {
        if !self.debug.enabled {
            return false;
        }
        let Some(snap) = self.link.latest() else {
            return false;
        };
        let label = self.info.clock_label();
        let ctx = PanelContext::of(&snap, &self.info, &label);
        match self
            .debug
            .key(code, self.input.shift, self.input.ctrl, &ctx)
        {
            KeyResult::Pass => return false,
            KeyResult::Taken => {}
            KeyResult::Order(c) => self.send_command(opensh_sim::Command::Debug(c)),
        }
        self.hud.dirty = true;
        true
    }

    /// The mission clock (HUD, log, sun and moon) follows the simulation's clock shift.
    pub(super) fn follow_debug_clock(&mut self, snap: &Snapshot) {
        if self.debug.follow_clock(&mut self.info, snap.clock_shift_s) {
            self.scene.sky.sun().set_info(self.info);
            self.hud.dirty = true;
        }
    }

    /// Draws the open debug panel over `c`; returns the y below it (0 when closed).
    pub(super) fn draw_debug_panel(
        &self,
        c: &mut opensh_render::overlay::OverlayCanvas,
        snap: &Snapshot,
    ) -> i32 {
        if !self.debug.open {
            return 0;
        }
        let label = self.info.clock_label();
        let ctx = PanelContext::of(snap, &self.info, &label);
        let scale = if c.height() >= 1000 { 2 } else { 1 };
        self.debug.draw(c, &ctx, scale)
    }

    /// `image` (the text HUD's) with the open debug panel and the units' debug views
    /// blended over it.
    pub(super) fn with_debug_panel(
        &self,
        mut image: opensh_render::RgbaImage,
        snap: &Snapshot,
    ) -> opensh_render::RgbaImage {
        if !self.debug.open && !self.unit_debug_shown() {
            return image;
        }
        let mut c = opensh_render::overlay::OverlayCanvas::new(image.width, image.height);
        let top = self.draw_debug_panel(&mut c, snap);
        self.draw_unit_debug(&mut c, snap, top);
        // Outside what the canvas drew every pixel is transparent: blend its rectangle only.
        let Some(r) = c.drawn() else {
            return image;
        };
        let w = image.width as usize;
        for y in r.y as usize..(r.y + r.height) as usize {
            let row = (y * w + r.x as usize) * 4..(y * w + (r.x + r.width) as usize) * 4;
            for (d, s) in image.pixels[row.clone()]
                .chunks_exact_mut(4)
                .zip(c.image().pixels[row].chunks_exact(4))
            {
                let a = u32::from(s[3]);
                if a == 0 {
                    continue;
                }
                for (dc, sc) in d.iter_mut().zip(s).take(3) {
                    *dc = ((u32::from(*sc) * a + u32::from(*dc) * (255 - a)) / 255) as u8;
                }
                d[3] = d[3].max(s[3]);
            }
        }
        image
    }
}
