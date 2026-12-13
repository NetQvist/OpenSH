//! What the crew's standard orders stand for in numbers: "hard over" and "periscope depth".
//! Shared by the keys that give the orders and the reports that repeat them.

use crate::snapshot::PlayerView;

/// Rudder angle of "hard to port/starboard" in degrees: the observed hard over (observed by
/// an agent playing the original stock game (2026-12-12)); the class's rudder limit belongs
/// to the physics module.
pub const HARD_RUDDER_DEG: f64 = 40.0;

/// Keel depth of "periscope depth" in metres when the boat's class gives none (the
/// class's `PeriscopeDepth` is 10.5–15 m in the data).
pub const PERISCOPE_DEPTH: f64 = 11.0;

/// The player's periscope depth (keel depth, metres): the class's, or [`PERISCOPE_DEPTH`]
/// when it gives none (not a submarine).
pub fn periscope_depth(p: &PlayerView) -> f64 {
    if p.depths.periscope > 0.0 {
        p.depths.periscope
    } else {
        PERISCOPE_DEPTH
    }
}
