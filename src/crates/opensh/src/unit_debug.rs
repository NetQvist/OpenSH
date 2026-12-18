//! The units' debug views (`documentation/game/debug.md`): labels over the units in the
//! 3D views, the unit list and the map reveal, with their keys and the `[Debug]` settings.
//! This module holds their state; `window/unit_debug.rs` wires them into the game and
//! `opensh_hud::unit_debug`, `opensh_map` (`reveal`) and `opensh_player::unit_debug` draw
//! them. The views read the simulation's read-only `opensh_sim::debug_view::DebugView`,
//! which the simulation thread publishes only while one of them is on; they give no order.

use std::sync::Arc;

use opensh_player::unit_debug::Detail;
use opensh_sim::debug_view::DebugView;
use opensh_ui::settings::{DebugLabels, DebugOptions};
use winit::keyboard::KeyCode;

/// The debug views' state.
#[derive(Debug, Clone, Default)]
pub struct UnitDebugState {
    /// The keys work (`--debug`, or `[Debug] Enabled`).
    pub enabled: bool,
    /// The labels in the 3D views.
    pub labels: Detail,
    /// The unit list.
    pub list: bool,
    /// The map reveal.
    pub reveal: bool,
    /// The labels' and the list's range (m).
    pub range: f64,
    /// The newest debug view from the simulation (while one of the views is on).
    pub view: Option<Arc<DebugView>>,
    /// The camera's eye at the last frame (mission frame): the list's ranges without a
    /// player's boat.
    pub eye: Option<glam::DVec3>,
    /// What the simulation thread was last told ([`Self::wants_view`]).
    asked: bool,
}

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyResult {
    /// Not a debug view's key.
    Pass,
    /// A view was switched.
    Switched,
}

/// The labels of a settings entry.
pub fn detail_of(l: DebugLabels) -> Detail {
    match l {
        DebugLabels::Off => Detail::Off,
        DebugLabels::Compact => Detail::Compact,
        DebugLabels::Detailed => Detail::Detailed,
    }
}

impl UnitDebugState {
    /// The state of a game run with `--debug` (`debug_flag`) and `options` from the
    /// settings file: the keys work with either; the views start as the file says.
    pub fn new(debug_flag: bool, options: &DebugOptions) -> Self {
        let mut s = Self {
            range: 20_000.0,
            ..Self::default()
        };
        s.apply(debug_flag, options);
        s
    }

    /// Takes the settings file's `options` (at a game's start or when they change).
    pub fn apply(&mut self, debug_flag: bool, options: &DebugOptions) {
        self.enabled = debug_flag || options.enabled;
        self.range = f64::from(options.range_km.max(1)) * 1000.0;
        if self.enabled {
            self.labels = detail_of(options.labels);
            self.list = options.list;
            self.reveal = options.map_reveal;
        } else {
            self.labels = Detail::Off;
            self.list = false;
            self.reveal = false;
        }
    }

    /// One of the views is on: the simulation publishes its debug view.
    pub fn wants_view(&self) -> bool {
        self.labels != Detail::Off || self.list || self.reveal
    }

    /// The simulation thread's flag when it changed since it was last sent (then marked
    /// sent); `None` when unchanged.
    pub fn take_request(&mut self) -> Option<bool> {
        let want = self.wants_view();
        (want != self.asked).then(|| {
            self.asked = want;
            if !want {
                self.view = None;
            }
            want
        })
    }

    /// A key press (`shift`, `ctrl` held): Ctrl+F10 steps the labels (off, compact,
    /// detailed), Ctrl+Shift+F10 the unit list, Ctrl+Shift+F9 the map reveal.
    pub fn key(&mut self, code: KeyCode, shift: bool, ctrl: bool) -> KeyResult {
        if !self.enabled || !ctrl {
            return KeyResult::Pass;
        }
        match (code, shift) {
            (KeyCode::F10, false) => self.labels = self.labels.next(),
            (KeyCode::F10, true) => self.list = !self.list,
            (KeyCode::F9, true) => self.reveal = !self.reveal,
            _ => return KeyResult::Pass,
        }
        KeyResult::Switched
    }

    /// The view for the map reveal, while it is on.
    pub fn reveal_view(&self) -> Option<Arc<DebugView>> {
        self.reveal.then(|| self.view.clone()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_need_the_debug_flag_or_the_setting_and_ask_the_simulation_once() {
        let off = DebugOptions::default();
        let mut s = UnitDebugState::new(false, &off);
        assert_eq!(s.key(KeyCode::F10, false, true), KeyResult::Pass);
        assert!(!s.wants_view());
        let mut s = UnitDebugState::new(true, &off);
        assert_eq!(s.range, 20_000.0);
        assert_eq!(s.take_request(), None);
        assert_eq!(s.key(KeyCode::F10, false, true), KeyResult::Switched);
        assert_eq!(s.labels, Detail::Compact);
        assert_eq!(s.take_request(), Some(true));
        assert_eq!(s.take_request(), None);
        s.key(KeyCode::F9, true, true);
        assert!(s.reveal);
        s.key(KeyCode::F10, false, true);
        s.key(KeyCode::F10, false, true);
        assert_eq!(s.labels, Detail::Off);
        // The reveal still wants the view.
        assert_eq!(s.take_request(), None);
        s.key(KeyCode::F9, true, true);
        assert_eq!(s.take_request(), Some(false));
        // F9 alone and Ctrl+F9 (the weather panel's) are not ours.
        assert_eq!(s.key(KeyCode::F9, false, true), KeyResult::Pass);
        assert_eq!(s.key(KeyCode::F10, false, false), KeyResult::Pass);
        // The settings file turns them on at the start.
        let on = DebugOptions {
            enabled: true,
            labels: DebugLabels::Detailed,
            list: true,
            map_reveal: false,
            range_km: 5,
        };
        let s = UnitDebugState::new(false, &on);
        assert_eq!(
            (s.labels, s.list, s.range),
            (Detail::Detailed, true, 5000.0)
        );
    }
}
