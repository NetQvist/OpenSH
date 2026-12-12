//! Crew-executed orders (`documentation/simulation.md`, "Physics", order execution).
//!
//! A submarine is commanded, not driven: the player's helm, telegraph, depth and snorkel
//! orders show on the order indicators at once (the ordered telegraph, course, depth and
//! rudder: `PhysicsState::helm`, `PhysicsState::ordered_rudder`) and go to the crew, who
//! repeat them back and set the machinery going after a short delay (`ACK_*`), slower with
//! a thin or tired crew at the station (`crew::efficiency`); until then the answering
//! telegraph needle and the machinery follow the previous order (`PhysicsState::answered`).
//! Once acknowledged an order is carried out at the machinery's own rates, which the physics
//! already limits: rudder put over at the steering rate, engines following the telegraph at
//! the throttle rate, planes turning the hull at [`super::vertical::PITCH_RATE`], vents
//! and tanks at their flood and blow times. AI units act at once (their own reaction time is
//! the AI's business).
//!
//! No data key gives these delays (the `.sim` and `.cfg` have no response or delay
//! values; `notes/formats/sim.md`); the original's order acknowledgement voice clips
//! (`notes/content/sound-and-voice.md`) show that orders are repeated back. Helm and
//! telegraph delays are observed (2026-12-12, `notes/observed/orders.md`): the order's
//! message line appears and the rudder or telegraph starts to move about 2.7 s after the
//! key, the same for both; depth orders and the crash dive take the same delay (their
//! messages appear within 5 s), and a depth order reaches the planes [`PLANES_DELAY`]
//! later (the depth curves, `notes/observed/diving.md`). Where nothing is observed (the
//! snorkel) the crew answers at once.

use crate::command::{Command, EngineOrder};
use crate::crew::System;
use crate::state::UnitId;

/// Repeat-back delay of a helm order (course or rudder) at a normal crew (s). Observed
/// (2026-12-12): hard to port and amidships, the readout starts to move 2.7-2.8 s after the
/// key, with the message line (was a 1.5 s *guess*).
pub const ACK_HELM: f64 = 2.75;
/// Delay of a telegraph or speed order: telegraph rung, answered by the engine room (s).
/// Observed (2026-12-12): ahead flank, the message and the swinging needle between 2.2 and
/// 3.2 s after the key, the needle at flank at 4.3 s (was a 3 s *guess*).
pub const ACK_ENGINES: f64 = 2.7;
/// Delay of a depth order's answer: the chief repeats it (s). Observed (2026-12-12): the
/// message line within 5 s, taken as the helm's 2.7 s; the planes follow after
/// [`PLANES_DELAY`] (was a 2 s *guess*).
pub const ACK_DEPTH: f64 = 2.7;
/// After a depth order is acknowledged the planesmen keep steering for the old depth this
/// long before the boat answers (s). Observed (2026-12-12): the order's message appears
/// within 5 s, but the depth rate does not change until about 9-10 s after the key (a
/// boat diving at 1.2 m/s ordered to hold goes on sinking at that rate for 10 s and more;
/// the dive from periscope depth starts about 9 s after the key; `notes/observed/diving.md`).
pub const PLANES_DELAY: f64 = 6.5;
/// Delay of a crash dive: the alarm, then the vents open and the planes go hard down at
/// once (s). Observed (2026-12-12): the message within 5 s, and the depth curve fits the
/// helm's delay with [`super::vertical::FLOOD_TIME`] (was a 1 s *guess*).
pub const ACK_CRASH: f64 = 2.7;
/// Delay of raising or lowering the snorkel mast (s). Not observed: at once (was a 5 s
/// *guess*; the mast's own travel is not modelled).
pub const ACK_SNORKEL: f64 = 0.0;
/// The crew's efficiency is taken no lower than this when scaling a delay (an unmanned
/// station still answers, four times slower) ... *Guess.*
pub const EFFICIENCY_FLOOR: f64 = 0.25;
/// ... and no higher than this (a well-rested, skilled crew answers a fifth quicker).
/// *Guess* (the crew model's best factor).
pub const EFFICIENCY_CEIL: f64 = 1.25;

/// The station that carries out an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Station {
    /// Telegraph and ordered speed: the engine room.
    Engines,
    /// Course and rudder: the helmsman.
    Helm,
    /// Depth orders and the crash dive: the chief and the planesmen.
    Diving,
    /// The snorkel mast.
    Snorkel,
}

impl Station {
    /// The station of a command, or `None` for commands that are not physics orders.
    pub fn of(command: &Command) -> Option<Station> {
        match command {
            Command::Telegraph(_) | Command::Speed(_) => Some(Station::Engines),
            Command::Course(_) | Command::Rudder(_) => Some(Station::Helm),
            Command::Depth(_) | Command::CrashDive => Some(Station::Diving),
            Command::Snorkel(_) => Some(Station::Snorkel),
            _ => None,
        }
    }

    /// The crew system whose efficiency sets the delay.
    pub fn system(self) -> System {
        match self {
            Station::Engines => System::Propulsion,
            Station::Helm => System::Steering,
            Station::Diving | Station::Snorkel => System::Diving,
        }
    }
}

/// Delay (s) before `command` is acknowledged and carried out by a crew at `efficiency`
/// (1 = normal): the base delay over the clamped efficiency.
pub fn delay(command: &Command, efficiency: f64) -> f64 {
    let base = match command {
        Command::CrashDive => ACK_CRASH,
        c => match Station::of(c) {
            Some(Station::Engines) => ACK_ENGINES,
            Some(Station::Helm) => ACK_HELM,
            Some(Station::Diving) => ACK_DEPTH,
            Some(Station::Snorkel) => ACK_SNORKEL,
            None => 0.0,
        },
    };
    let eff = if efficiency.is_finite() {
        efficiency.clamp(EFFICIENCY_FLOOR, EFFICIENCY_CEIL)
    } else {
        EFFICIENCY_FLOOR
    };
    base / eff
}

/// What the order indicators show for a waiting order (`None`: the order leaves it).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shown {
    /// Ordered telegraph (a speed order shows its nearest step; a crash dive flank).
    pub telegraph: Option<EngineOrder>,
    /// Ordered course (radians).
    pub course: Option<f64>,
    /// Ordered depth (metres; a crash dive its crash depth).
    pub depth: Option<f64>,
}

/// An order given to the crew and not yet acknowledged (the indicators show it already).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingOrder {
    /// The unit.
    pub unit: UnitId,
    /// The order.
    pub command: Command,
    /// The station carrying it out.
    pub station: Station,
    /// Seconds until the crew acknowledges and carries it out.
    pub remaining: f64,
    /// What the order indicators show for it meanwhile.
    pub shown: Shown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_by_station_and_crew() {
        let t = Command::Telegraph(EngineOrder::Full);
        assert_eq!(delay(&t, 1.0), ACK_ENGINES);
        assert_eq!(delay(&Command::CrashDive, 1.0), ACK_CRASH);
        assert_eq!(delay(&Command::Course(1.0), 1.0), ACK_HELM);
        // A thin crew is slower, an unmanned station four times slower, a good one quicker.
        assert!(delay(&t, 0.5) > delay(&t, 1.0));
        assert_eq!(delay(&t, 0.0), ACK_ENGINES / EFFICIENCY_FLOOR);
        assert!(delay(&t, 2.0) < ACK_ENGINES);
        assert_eq!(Station::of(&Command::SilentRunning(true)), None);
    }
}
