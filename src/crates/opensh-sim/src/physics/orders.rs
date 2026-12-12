//! Crew-executed orders (`documentation/simulation.md`, "Physics", order execution).
//!
//! A submarine is commanded, not driven: the player's helm, telegraph, depth and snorkel
//! orders go to the crew, who repeat them back and carry them out after a short delay
//! (`ACK_*`), slower with a thin or tired crew at the station (`crew::efficiency`). Once
//! acknowledged an order is carried out at the machinery's own rates, which the physics
//! already limits: rudder put over at the steering rate, engines following the telegraph at
//! the throttle rate, planes turning the hull at [`super::vertical::PITCH_RATE`], vents
//! and tanks at their flood and blow times. AI units act at once (their own reaction time is
//! the AI's business).
//!
//! No data key gives these delays (the `.sim` and `.cfg` have no response or delay
//! values; `notes/formats/sim.md`); the original's order acknowledgement voice clips
//! (`notes/content/sound-and-voice.md`) show that orders are repeated back. Values are the
//! user's observation of the original (orders feel crew-executed, not instant) and guesses
//! from history (`notes/history/submarine-hydrodynamics.md` §4, the dive sequence).

use crate::command::Command;
use crate::crew::System;
use crate::state::UnitId;

/// Repeat-back delay of a helm order (course or rudder) at a normal crew (s). *Guess*: the
/// helmsman stands next to the captain in the command room and repeats the order before
/// putting the wheel over.
pub const ACK_HELM: f64 = 1.5;
/// Delay of a telegraph or speed order: telegraph rung, answered by the engine room (s).
/// *Guess* (history: the engine room answered the telegraph within seconds; the engines
/// then follow at the throttle rate).
pub const ACK_ENGINES: f64 = 3.0;
/// Delay of a depth order: the chief repeats it and the planesmen set the planes (s).
/// *Guess.*
pub const ACK_DEPTH: f64 = 2.0;
/// Delay of a crash dive: the alarm, then the vents open (s). *Guess* (history: alarm,
/// diesels declutched, vents opened, planes hard down; the boat is under in about 30 s from
/// the alarm, which [`super::vertical::FLOOD_TIME`] keeps).
pub const ACK_CRASH: f64 = 1.0;
/// Delay of raising or lowering the snorkel mast (s). *Guess.*
pub const ACK_SNORKEL: f64 = 5.0;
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

/// An order given to the crew and not yet carried out.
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::EngineOrder;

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
