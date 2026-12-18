//! Orders: the only way to steer units (player and AI alike; ADR 0016).

use crate::state::UnitId;
pub use crate::tdc::TdcCommand;

/// A radio report the boat sends (the graphs' `Send_contact_report`, `Send_patrol_report`,
/// `Report_weather`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RadioReport {
    /// A contact report.
    Contact,
    /// A patrol (status) report.
    Patrol,
    /// A weather report.
    Weather,
}

/// Engine telegraph positions.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum EngineOrder {
    /// Emergency astern (the data's `BackEmergency`, the most astern power).
    EmergencyAstern,
    /// Full astern.
    FullAstern,
    /// Half astern.
    HalfAstern,
    /// Slow astern.
    SlowAstern,
    /// All stop.
    #[default]
    Stop,
    /// Ahead slow.
    Slow,
    /// Ahead one third.
    OneThird,
    /// Ahead standard.
    Standard,
    /// Ahead full.
    Full,
    /// Ahead flank.
    Flank,
}

/// One command for one unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// Set the engine telegraph.
    Telegraph(EngineOrder),
    /// Hold an exact speed through the water (m/s, negative = astern); the engines are set
    /// to the matching fraction of the current plant's maximum (clamped to the telegraph
    /// range) and the telegraph shows the nearest step. A `Telegraph` order cancels it.
    Speed(f64),
    /// Steer to a compass course (radians); the helmsman uses the rudder.
    Course(f64),
    /// Hold the rudder at an angle (radians, positive = starboard); cancels a course.
    Rudder(f64),
    /// Go to and hold a keel depth in metres (0 = surfaced).
    Depth(f64),
    /// Emergency dive to the class's crash depth.
    CrashDive,
    /// Blow ballast: surface at once on HP air, coming up at the full angle (an emergency
    /// surfacing; an ordinary one is `Depth(0.0)`).
    BlowBallast,
    /// Fire a torpedo tube.
    Fire {
        /// Tube index (0-based, bow tubes first).
        tube: u8,
        /// Course the torpedo turns to after leaving the tube (compass radians).
        course: f64,
        /// Running depth in metres.
        depth: f64,
        /// Speed setting index into the torpedo class's speed table.
        speed_setting: u8,
    },
    /// A TDC order: target data, torpedo settings, tube selection, fire along the
    /// solution (`tdc`).
    Tdc(TdcCommand),
    /// Raise the snorkel and run the diesels submerged (true), or lower it (false). Works
    /// at most 1 m below the class's snorkel depth and at most 6 kt; the head valve shuts in
    /// waves (`physics`, "Snorkel").
    Snorkel(bool),
    /// Rig for silent running (true) or secure from it (false): less radiated noise;
    /// rigging also slows the engines to ahead slow if faster (`sensors::acoustic`).
    SilentRunning(bool),
    /// Send one active sonar ping along a true bearing (compass radians); needs a sonar.
    SonarPing {
        /// Direction of the beam.
        bearing: f64,
    },
    /// One sounding of the echo sounder (the navigator's "Depth under keel"): it pings,
    /// and the ping betrays the boat to the hydrophones in hearing range (the stock manual,
    /// p. 31); every boat has one.
    EchoSounding,
    /// A crew order on the crew page (man a compartment, send men to rest, move men);
    /// a refusal is kept in the crew's `last_refusal()` (`crew`).
    Crew(crate::crew::CrewCommand),
    /// A gun order: man a station, target, fire at will or hold, ammunition (`guns`).
    Guns(crate::guns::GunCommand),
    /// A weapons-page order: the "Auto Loading" switch, moving torpedoes
    /// (`weapons::stores`).
    Weapons(crate::weapons::WeaponsCommand),
    /// Raise or lower a periscope to a share of its travel (0 lowered, 1 fully raised;
    /// `sensors::periscope`). A damaged periscope stays down.
    Periscope {
        /// Which periscope.
        scope: crate::sensors::periscope::Scope,
        /// Share of the travel to go to, 0..=1.
        extension: f64,
    },
    /// A radar order: on/off, sweep, focus (`sensors::radar`); nothing without a radar.
    Radar(crate::sensors::radar::RadarCommand),
    /// Switch the radar warning receiver on (true) or off (`sensors::warning`).
    RadarWarning(bool),
    /// Launch one sonar decoy astern (`sensors::decoy`); a refusal is an event.
    LaunchDecoy,
    /// Raise (`up`) or take in a deck fitting: the radio aerial, the hatches, the flag,
    /// the crew on deck (`fittings`); a refusal is an event.
    Fitting {
        /// Which.
        fitting: crate::fittings::Fitting,
        /// Raise, open, muster (else lower, close, send below).
        up: bool,
    },
    /// The radio man sends a report to headquarters (the game sends it; here it only moves
    /// the fittings whose graphs react to it: OAE's aerial, `fittings`).
    Report(RadioReport),
    /// The diesels' propulsion mode (the chief's "Standard propulsion" / "Recharging
    /// batteries", the data's `Propulsion_standard` / `Propulsion_recharge`): `recharge`
    /// one diesel charges the battery while surfaced or snorkelling, else none does
    /// (`physics`). Surfacing again puts the boat back on recharge.
    Propulsion {
        /// Recharge mode (else standard).
        recharge: bool,
    },
    /// A debug order from the game's debug panel: weather held, clock moved (`debug`).
    /// Addressed to the player's boat; acts on the whole scenario.
    Debug(crate::debug::DebugCommand),
    /// Hold every crew's fatigue (true: it neither builds nor recovers) or let it run
    /// again (`crew::CrewState::fatigue_held`). The game sends it where its data set's rule
    /// says (GWX: above ×32 time compression); the simulation itself never reads the
    /// compression. Addressed to the player's boat; acts on every crew.
    HoldFatigue(bool),
}

/// A command addressed to a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    /// The unit that obeys.
    pub unit: UnitId,
    /// What to do.
    pub command: Command,
}
