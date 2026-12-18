//! The game's hooks for the units' debug views (`crate::unit_debug`,
//! `documentation/game/debug.md`): their keys, the simulation thread's debug flag, the
//! labels placed for each frame's camera, the unit list over the HUD and the map reveal.

use std::collections::HashMap;

use glam::DVec3;
use opensh_hud::unit_debug::{
    LabelUnit, PlacedLabel, Projector, UnitInput, draw_banner, draw_labels, draw_unit_list,
    label_scale, label_units, layout, list_lines, list_rows,
};
use opensh_player::unit_debug::Detail;
use opensh_render::overlay::OverlayCanvas;
use opensh_sim::pose::UnitPose;

use super::*;
use crate::unit_debug::KeyResult;

/// The labels placed for one frame's camera.
#[derive(Debug, Clone)]
pub(super) struct LabelFrame {
    units: Vec<LabelUnit>,
    placed: Vec<PlacedLabel>,
    proj: Projector,
}

/// The list's text scale for a window `height` high (the debug panel's).
pub(super) fn text_scale(height: u32) -> u32 {
    if height >= 1000 { 2 } else { 1 }
}

impl Game {
    /// The debug views' keys (Ctrl+F10, Ctrl+Shift+F10, Ctrl+Shift+F9); true if taken.
    pub(super) fn unit_debug_key(&mut self, code: KeyCode) -> bool {
        match self.unit_debug.key(code, self.input.shift, self.input.ctrl) {
            KeyResult::Pass => false,
            KeyResult::Switched => {
                self.sync_unit_debug();
                true
            }
        }
    }

    /// Takes the settings file's `[Debug]` entries (the game's start, the options).
    pub(super) fn apply_debug_options(&mut self, options: &opensh_ui::settings::DebugOptions) {
        let flag = self.debug.enabled;
        self.unit_debug.apply(flag, options);
        self.sync_unit_debug();
    }

    /// Tells the simulation thread whether to publish its debug view, and the map whether
    /// to reveal.
    pub(super) fn sync_unit_debug(&mut self) {
        if let Some(on) = self.unit_debug.take_request() {
            self.link.sim.send(SimControl::DebugView(on));
        }
        if self.unit_debug.labels == Detail::Off {
            self.unit_labels = None;
        }
        self.map.set_reveal(self.unit_debug.reveal_view());
        self.hud.dirty = true;
    }

    /// The debug view of a publish (while asked for).
    pub(super) fn take_debug_view(&mut self, view: Option<Arc<opensh_sim::debug_view::DebugView>>) {
        if let Some(v) = view
            && self.unit_debug.wants_view()
        {
            self.unit_debug.view = Some(v);
            self.map.set_reveal(self.unit_debug.reveal_view());
        }
    }

    /// Places the labels for this frame's camera (none while they are off, no view has come
    /// yet, or a map or screen covers the 3D view); the HUD layer is drawn again each frame
    /// while they show, so they follow the camera.
    pub(super) fn place_unit_labels(
        &mut self,
        snap: &Snapshot,
        poses: &[UnitPose],
        frame: &crate::view::ViewFrame,
        (w, h): (u32, u32),
    ) {
        self.unit_labels = None;
        let eye = frame.origin + frame.camera.position.as_dvec3();
        self.unit_debug.eye = Some(eye);
        let detail = self.unit_debug.labels;
        let covered = self.map.is_open() || self.crew.open || self.input.hide_interface;
        let Some(view) = self.unit_debug.view.as_deref() else {
            return;
        };
        if detail == Detail::Off || covered {
            return;
        }
        let at: HashMap<opensh_sim::UnitId, DVec3> =
            poses.iter().map(|p| (p.id, p.position)).collect();
        let input = UnitInput {
            snap,
            view,
            position_of: &|id| at.get(&id).copied(),
            from: eye,
            range: self.unit_debug.range,
        };
        let units = label_units(&input, detail);
        let proj = Projector::new(&frame.camera, frame.origin, (w, h));
        let placed = layout(&units, &proj, label_scale(h));
        self.unit_labels = Some(LabelFrame {
            units,
            placed,
            proj,
        });
        self.hud.dirty = true;
    }

    /// Whether a debug view draws on the overlay now.
    pub(super) fn unit_debug_shown(&self) -> bool {
        self.unit_labels.is_some()
            || (self.unit_debug.list && self.unit_debug.view.is_some())
            || (self.map.is_open() && self.map.reveals())
    }

    /// Draws the labels and the unit list over `c`; the list starts at `top` (below the
    /// weather panel).
    pub(super) fn draw_unit_debug(&self, c: &mut OverlayCanvas, snap: &Snapshot, top: i32) {
        let scale = text_scale(c.height());
        if let Some(f) = &self.unit_labels {
            draw_labels(c, &f.units, &f.placed, &f.proj, label_scale(c.height()));
        }
        let s = scale as i32;
        let mut top = top + 4 * s;
        if self.map.is_open() && self.map.reveals() {
            top = draw_banner(c, (8 * s, top), scale) + 2 * s;
        }
        let Some(view) = self.unit_debug.view.as_deref() else {
            return;
        };
        if !self.unit_debug.list {
            return;
        }
        let from = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map(|u| u.position)
            .or(self.unit_debug.eye)
            .unwrap_or(DVec3::ZERO);
        let positions: HashMap<opensh_sim::UnitId, DVec3> = self
            .link
            .interp
            .poses()
            .iter()
            .map(|p| (p.id, p.position))
            .collect();
        let input = UnitInput {
            snap,
            view,
            position_of: &|id| positions.get(&id).copied(),
            from,
            range: self.unit_debug.range,
        };
        let rows = list_rows(c.height(), top, scale);
        draw_unit_list(c, &list_lines(&input, rows), (8 * s, top), scale);
    }
}
