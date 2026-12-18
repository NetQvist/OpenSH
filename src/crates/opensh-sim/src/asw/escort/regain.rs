//! Regaining a lost boat near where the ship reckons it is
//! (twoteam/ai_escorts_spec_two_team.md 2.6 (A), "Regaining near the old spot"; part of
//! [`super`]): the sensors' rate on it is raised while the hunt remembers it.

use super::*;

/// Regaining near the old spot (twoteam/ai_escorts_spec_two_team.md 2.6 (A)): a lost boat
/// within this of where the ship reckons it is (m) ...
pub const REGAIN_RADIUS: f64 = 150.0;
/// ... is found up to this many times faster, the closer the better ...
pub const REGAIN_SPEEDUP: f64 = 10.0;
/// ... in full for this long after the loss (s; "about 3 minutes") ...
pub const REGAIN_FULL: f64 = 180.0;
/// ... fading to nothing by this (s; "by about half an hour").
pub const REGAIN_FADE: f64 = 1800.0;

/// The factor on a sensor's rate for a lost boat `distance` m from where the ship reckons
/// it is, `since` s after the loss (2.6 (A)): 1 + ([`REGAIN_SPEEDUP`] − 1) × (1 −
/// distance / [`REGAIN_RADIUS`]) × the time's weight, 1 up to [`REGAIN_FULL`] and falling
/// evenly to 0 at [`REGAIN_FADE`]. The straight lines in distance and time are *our
/// reading* (A?: "the closer the better", "fades").
pub fn regain_multiplier(distance: f64, since: f64) -> f64 {
    if distance.is_nan() || since.is_nan() || distance >= REGAIN_RADIUS || since < 0.0 {
        return 1.0;
    }
    let near = 1.0 - distance.max(0.0) / REGAIN_RADIUS;
    let time = if since <= REGAIN_FULL {
        1.0
    } else {
        (1.0 - (since - REGAIN_FULL) / (REGAIN_FADE - REGAIN_FULL)).max(0.0)
    };
    1.0 + (REGAIN_SPEEDUP - 1.0) * near * time
}

/// What a hunting ship remembers of a boat for [`regain_multiplier`]: the boat (`None`: a
/// datum from an alarm, any hostile boat), where it reckons it is now and how long ago it
/// was last detected (s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Memory {
    target: Option<UnitId>,
    datum: DVec3,
    since: f64,
}

impl Memory {
    /// The factor on the rate at which the ship finds boat `t` at `position`.
    pub(crate) fn factor(&self, t: UnitId, position: DVec3) -> f64 {
        if self.target.is_some_and(|m| m != t) {
            return 1.0;
        }
        regain_multiplier(horizontal_hypot(position - self.datum), self.since)
    }
}

/// Unit `id`'s memory of a hunted boat (`None` while it hunts nothing).
pub(crate) fn memory(state: &SimState, id: UnitId) -> Option<Memory> {
    let row = state.asw.rows.get(id.index())?;
    if row.mode == EscortMode::Patrol {
        return None;
    }
    let at = row.fix_at?;
    Some(Memory {
        target: row.target,
        datum: row.reckoned(state.tick).0,
        since: age(state.tick, at),
    })
}

/// The factor on `observer`'s rate for finding hostile boat `target` again near where it
/// reckons the boat is (2.6 (A); 1 for anything else).
pub(crate) fn regain_factor(state: &SimState, observer: UnitId, target: UnitId) -> f64 {
    let Some(t) = state.units.get(target.index()) else {
        return 1.0;
    };
    if t.kind != UnitKind::Submarine || !hostile(state.units[observer.index()].side, t.side) {
        return 1.0;
    }
    memory(state, observer).map_or(1.0, |m| {
        m.factor(target, state.bodies[target.index()].position)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regaining_is_fastest_close_and_soon_and_fades_by_half_an_hour() {
        // 2.6 (A): up to ten times at the spot, nothing from 150 m or after 30 minutes.
        assert!((regain_multiplier(0.0, 60.0) - REGAIN_SPEEDUP).abs() < 1e-12);
        assert!((regain_multiplier(75.0, 60.0) - 5.5).abs() < 1e-12);
        assert_eq!(regain_multiplier(150.0, 60.0), 1.0);
        assert!(regain_multiplier(0.0, 990.0) > 1.0 && regain_multiplier(0.0, 990.0) < 10.0);
        assert_eq!(regain_multiplier(0.0, REGAIN_FADE), 1.0);
    }
}
