//! Crew-executed orders (`documentation/simulation/physics.md`, "Physics", order execution).
//!
//! A submarine is commanded, not driven: the player's helm, telegraph, depth and snorkel
//! orders show on the order indicators at once (the ordered telegraph, course, depth and
//! rudder: `PhysicsState::helm`, `PhysicsState::ordered_rudder`) and go to the crew, who
//! repeat them back at once (`SimEventKind::OrderAcknowledged` in the tick the order arrives:
//! the owner's runs on the stock game at 1×, default realism, Type VIIC, 2026-12-12, every
//! order acknowledged at once in the log) but set the machinery going only after a delay
//! (`ACK_*`), slower with a thin or tired crew at the station (`crew::efficiency`); until
//! then the answering telegraph needle and the machinery follow the previous order
//! (`PhysicsState::answered`). Once carried out an order works at the machinery's own
//! rates, which the physics already limits: rudder put over at the steering rate, engines
//! following the telegraph at the throttle rate (the motors' power ramp), planes turning the
//! hull at [`super::vertical::PITCH_RATE`], vents and tanks at their flood and blow times.
//! AI units act at once (their own reaction time is the AI's business).
//!
//! No data key gives these delays (the `.sim` and `.cfg` have no response or delay
//! values; `notes/formats/sim/README.md`); the original's order acknowledgement voice clips
//! (`notes/content/presentation/sound-and-voice.md`) show that orders are repeated back. The delays are
//! observed (`notes/observed/handling/handling-response.md`, `notes/observed/handling/orders.md`, `notes/observed/handling/diving.md`): the rudder
//! starts to move 4-5 s after the key, the telegraph needle and the speed about 2.7 s after
//! it; depth orders and the crash dive take the telegraph's delay, and a depth order reaches
//! the planes [`PLANES_DELAY`] later (the depth curves). Where nothing is observed (the
//! snorkel) the crew acts at once.

use crate::command::{Command, EngineOrder};
use crate::crew::System;
use crate::state::UnitId;

/// Delay of a helm order (course or rudder) before the rudder moves, at a normal crew (s).
/// The owner's runs on the stock game at 1×, default realism, Type VIIC, 2026-12-12
/// (`notes/observed/handling/handling-response.md`): nothing on the rudder readout for 4-5 s after
/// the key, then about 10°/s to the full 40° about 8 s after it, surfaced and submerged (the
/// agent's earlier run, `notes/observed/handling/orders.md`, saw the first movement at 2.7 s; the owner's runs win;
/// was 2.75 s).
pub const ACK_HELM: f64 = 4.0;
/// Delay of a telegraph or speed order: telegraph rung, answered by the engine room (s).
/// Observed (2026-12-12): ahead flank, the message and the swinging needle between 2.2 and
/// 3.2 s after the key, the needle at flank at 4.3 s (was a 3 s *guess*).
pub const ACK_ENGINES: f64 = 2.7;
/// Delay before a depth order is carried out (s): none. The planes then stay where they
/// are for [`PLANES_DELAY`] (the dead time of a depth order is all there), so a boat in a
/// dive does not steer on towards the old depth meanwhile. The owner's runs on the stock
/// game at 1×, default realism, Type VIIC, 2026-12-12 (`notes/observed/handling/handling-response.md`):
/// the order shows in the log at once. Was 2.7 s steering for the old depth, then 6.5 s.
pub const ACK_DEPTH: f64 = 0.0;
/// After a depth order given submerged the planes stay where they are this long before the
/// planesmen steer for the new depth (s); then they turn at their own rates
/// ([`super::dive::STERN_PLANE_RATE`], [`super::dive::BOW_PLANE_RATE`]). On the surface the
/// vents open and the planes swing at once (the owner, 2026-12-13,
/// `notes/observed/handling/dive-sequence.md`); with the tower still out
/// [`super::dive::TOWER_OUT_DELAY_SHARE`] of it.
/// *Tuning* to the owner's runs on the stock game at 1×, default realism, Type VIIC,
/// 2026-12-12 (`notes/observed/handling/handling-response.md`): after "maintain depth" pressed at
/// 42 m in a 1.2 m/s dive the boat goes on down for about 20 s and 17 m (15 m from 23 m,
/// 9 m from 10 m), and after "dive" the depth barely changes for 10-15 s; and to the
/// agent's dive from periscope depth (`notes/observed/handling/diving.md`). Was 6.5 s steering for the old depth
/// (the agent's curves, `notes/observed/handling/diving.md`).
pub const PLANES_DELAY: f64 = 7.2;
/// The planes' delay after an order to surface given submerged (s). *Tuning* to the
/// owner's run surfacing from 145 m in a 1.2 m/s dive (`notes/observed/handling/handling-response.md`: 15 m
/// further; 7.2 s gave 19 m, 2026-12-13); the blow waits longer ([`BLOW_DELAY`]).
pub const SURFACE_PLANES_DELAY: f64 = 5.0;
/// An order to surface given submerged blows the main tanks only after this long (s).
/// *Tuning* to the agent's surfacing from periscope depth stopped (`notes/observed/handling/orders.md`: 12 m at
/// 10 s, 9 m at 20 s), where the blow, not the planes, lifts her; the owner (2026-12-12):
/// stopped at periscope depth the gauge does not move for about 10 s.
pub const BLOW_DELAY: f64 = 7.2;
/// A depth order given while the planes still wait for the previous one keeps them
/// waiting at least this long (s). *Tuning* to the agent's run (`notes/observed/handling/diving.md`): surface
/// ordered 5.1 s after "maintain depth" at 139 m, the boat sank to 160 m. Was 4.4 s before
/// the planes had their own rates (2026-12-13).
pub const PLANES_REORDER_DELAY: f64 = 4.0;
/// Delay of a crash dive: the alarm, then the vents open and the planes go hard down at
/// once (s). Observed (2026-12-12): the message within 5 s, and the depth curve fits the
/// helm's delay with [`super::vertical::FLOOD_TIME`] (was a 1 s *guess*).
/// Blowing ballast answers as fast (*guess*: the same emergency drill).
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
            Command::Depth(_) | Command::CrashDive | Command::BlowBallast => Some(Station::Diving),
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
        Command::CrashDive | Command::BlowBallast => ACK_CRASH,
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
    /// The crew's reply (`SimEventKind::OrderAcknowledged`) has been given: at once, in the
    /// tick the order arrives; the machinery waits for [`remaining`](Self::remaining).
    pub logged: bool,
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
