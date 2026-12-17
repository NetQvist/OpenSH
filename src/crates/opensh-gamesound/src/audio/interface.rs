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
    /// The listener is in one of the boat's rooms: the clock ticks.
    pub(super) room_clock: bool,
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

    /// The listener is in one of the boat's rooms (the clock's loop plays) or not.
    pub fn set_room_clock(&mut self, inside: bool) {
        self.interface.room_clock = inside;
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
