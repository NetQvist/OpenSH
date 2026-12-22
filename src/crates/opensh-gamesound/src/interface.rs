//! The interface sounds (`documentation/game/sound.md`, "Interface sounds"): which sound
//! table records the menus and instruments use, and when the looping ones run. Pure; the
//! playing is [`crate::audio::GameAudio::ui_sound`] and
//! [`crate::audio::GameAudio::update_interface`].
//!
//! The names are the sound table's own records (all three data sets carry them). A dial's
//! turning sound is not here: the dial's `SndList` in `data/Menu/cfg/Dials.cfg` names it.

use opensh_sim::sensors::periscope::PeriscopeView;

/// A button click (the front end and the in-game pages).
pub const CLICK: &str = "Menu.Click";
/// A check box switched on.
pub const CHECK_ON: &str = "Menu.Check_ON";
/// A check box switched off.
pub const CHECK_OFF: &str = "Menu.Check_OFF";
/// The periscope mast moving (a loop, played while it rises or sinks).
pub const PERISCOPE_MOVE: &str = "Menu.Periscope.Move";
/// The stopwatch's tick (a loop, played while the stopwatch runs).
pub const STOPWATCH_TICK: &str = "Menu.Periscope.Chrono";
/// The echo sounder's ping, heard aboard as the depth under the keel is asked.
pub const ECHO_SOUNDER: &str = "Menu.Echolot_ping";
/// The clock in the boat's rooms (a loop).
pub const ROOM_CLOCK: &str = "Interior.Clock";

/// A mast moves while it is not at the extension ordered (share of its travel).
const MOVING_EPSILON: f64 = 1e-4;

/// The sound-table name of a check box's click.
pub fn check(on: bool) -> &'static str {
    if on { CHECK_ON } else { CHECK_OFF }
}

/// Whether either periscope mast is travelling to its ordered extension.
pub fn periscope_moving(views: &[PeriscopeView]) -> bool {
    views
        .iter()
        .any(|v| (v.extension - v.ordered).abs() > MOVING_EPSILON)
}

/// What the interface sounds follow each frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InterfaceFrame {
    /// A periscope mast is moving (`periscope_moving`).
    pub periscope_moving: bool,
    /// The stopwatch runs and is on show.
    pub stopwatch_running: bool,
    /// The sound is live (not paused, a mission running).
    pub live: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mast_moves_until_it_reaches_the_order() {
        let at = |extension, ordered| PeriscopeView {
            extension,
            ordered,
            ..Default::default()
        };
        assert!(!periscope_moving(&[at(0.0, 0.0), at(1.0, 1.0)]));
        assert!(periscope_moving(&[at(0.0, 0.0), at(0.4, 1.0)]));
        assert!(periscope_moving(&[at(0.7, 0.0), at(0.0, 0.0)]));
        assert_eq!(check(true), CHECK_ON);
        assert_eq!(check(false), CHECK_OFF);
    }
}
