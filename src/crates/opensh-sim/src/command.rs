//! Orders: the only way to steer units (player and AI alike; ADR 0016).

use crate::state::UnitId;
pub use crate::tdc::TdcCommand;

/// Engine telegraph positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineOrder {
    /// Full astern.
    FullAstern,
    /// Half astern.
    HalfAstern,
    /// Slow astern.
    SlowAstern,
    /// All stop.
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
}

/// A command addressed to a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    /// The unit that obeys.
    pub unit: UnitId,
    /// What to do.
    pub command: Command,
}
