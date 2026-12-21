//! The interface sounds in the mix: button clicks and dial turns (one-shots), the
//! periscope's travel and the stopwatch's tick (loops held while they go on) and the
//! room clock ([`crate::interface`]).

use super::*;
use crate::interface::{self, InterfaceFrame};

/// The loops of the instruments.
#[derive(Debug, Default)]
pub(super) struct InterfaceVoices {
    moving: Option<VoiceId>,
    stopwatch: Option<VoiceId>,
    /// The listener's distance (metres) to the room's clock; `None`: none is heard.
    pub(super) room_clock: Option<f32>,
}

impl InterfaceVoices {
    pub(super) fn clear(&mut self) {
        self.moving = None;
        self.stopwatch = None;
    }
}

/// Seconds a loop takes to stop (*ours*: not clipped).
const LOOP_FADE: f32 = 0.1;

impl GameAudio {
    /// Plays an interface sound of the table (a click, a dial's turn) once, at the
    /// listener. Not held back by the time compression: the interface always answers.
    pub fn ui_sound(&mut self, name: &str) {
        if self.audio.bank().id(name).is_none() {
            tracing::debug!("interface sound {name}: not in the table");
            return;
        }
        let params = PlayParams {
            exterior: Some(false),
            ..PlayParams::default()
        };
        self.play(name, params);
    }

    /// The listener's distance in metres to the clock of the room (the clock's loop plays,
    /// by the table's radii), or `None` when none is heard (not in a room, or the room has
    /// no clock).
    pub fn set_room_clock(&mut self, distance: Option<f32>) {
        self.interface.room_clock = distance.filter(|d| d.is_finite());
    }

    /// The volume of the clock's bed at `distance` metres, by the table's radii (`None`:
    /// the record is missing or the clock is out of earshot).
    pub(super) fn room_clock_volume(&self) -> Option<f32> {
        let d = self.interface.room_clock?;
        let def = self.audio.bank().get(interface::ROOM_CLOCK)?;
        let g = opensh_audio::spatial::distance_gain(
            d,
            def.min_radius,
            def.max_radius,
            opensh_audio::spatial::ROLLOFF_AIR,
        );
        (g > 0.0).then_some(g)
    }

    /// Starts and stops the instruments' loops: the periscope's travel, the stopwatch.
    pub fn update_interface(&mut self, frame: &InterfaceFrame) {
        let want_move = frame.live && frame.periscope_moving;
        let want_tick = frame.live && frame.stopwatch_running;
        self.interface.moving =
            self.hold_loop(self.interface.moving, want_move, interface::PERISCOPE_MOVE);
        self.interface.stopwatch = self.hold_loop(
            self.interface.stopwatch,
            want_tick,
            interface::STOPWATCH_TICK,
        );
    }

    /// Keeps a looping table sound playing while `want`; returns the voice now held.
    fn hold_loop(&mut self, held: Option<VoiceId>, want: bool, name: &str) -> Option<VoiceId> {
        // A voice that ended (the mixer's limit took it) starts again.
        let held = held.filter(|v| self.audio.is_playing(*v));
        match (held, want) {
            (None, true) => {
                let params = PlayParams {
                    looping: Some(true),
                    exterior: Some(false),
                    ..PlayParams::default()
                };
                self.play(name, params)
            }
            (Some(v), false) => {
                self.audio.stop(v, LOOP_FADE);
                None
            }
            (held, _) => held,
        }
    }
}
