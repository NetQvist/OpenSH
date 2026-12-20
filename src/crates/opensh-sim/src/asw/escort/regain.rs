//! Regaining a lost boat near where the ship reckons it is
//! (twoteam/ai_escorts_spec_two_team.md 2.6 (A), "Regaining near the old spot"; part of
//! [`super`]): the sensors' rate on it is raised while the hunt remembers it.

use super::*;

/// Regaining near the old spot (twoteam/ai_escorts_spec_two_team.md 2.6 (A), "The shape";
/// answers_round9_sensors confA1 AI 2.6 (A)): a lost boat within this of where the ship
/// reckons it is (m, in three dimensions) ...
pub const REGAIN_RADIUS: f64 = 150.0;
/// ... is found up to this many times faster on the spot ...
pub const REGAIN_SPEEDUP: f64 = 10.0;
/// ... in full for this long after the last detection (s), the extra part then falling in
/// inverse proportion to the time ...
pub const REGAIN_FULL: f64 = 200.0;
/// ... until this many times [`REGAIN_FULL`] (about 33 minutes).
pub const REGAIN_TIME_CAP: f64 = 10.0;

/// The factor on a sensor's rate for a lost boat `distance` m (three-dimensional) from where
/// the ship reckons it is, `since` s after its last detection (2.6 (A), "The shape"): with
/// q = (distance ÷ [`REGAIN_RADIUS`])² and T = `since` ÷ [`REGAIN_FULL`] held between 1 and
/// [`REGAIN_TIME_CAP`], q + [`REGAIN_SPEEDUP`] × (1 − q) ÷ T: ×10 on the spot, ×7.75 at
/// 75 m, ×1 from 150 m in the first 200 s; on the spot ×5 at 400 s, ×2 at 1000 s, ×1 from
/// 2000 s.
pub fn regain_multiplier(distance: f64, since: f64) -> f64 {
    if distance.is_nan() || since.is_nan() || distance >= REGAIN_RADIUS || since < 0.0 {
        return 1.0;
    }
    let q = (distance.max(0.0) / REGAIN_RADIUS).powi(2);
    let t = (since / REGAIN_FULL).clamp(1.0, REGAIN_TIME_CAP);
    q + REGAIN_SPEEDUP * (1.0 - q) / t
}

/// What a hunting ship remembers of a boat for [`regain_multiplier`]: the boat (`None`: a
/// datum from an alarm, any hostile boat), where it reckons it is now and how long ago it
/// was last detected (s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Memory {
    target: Option<UnitId>,
    datum: DVec3,
    /// The remembered depth (m; `None`: unknown, the distance taken level).
    depth: Option<f64>,
    since: f64,
    /// One of the ship's sensors holds the hunted boat (within the 3 s grace of 2.8): no
    /// regain, the held rates apply.
    held: bool,
}

impl Memory {
    /// The factor on the rate at which the ship finds boat `t` at `position`: only for a
    /// contact none of its sensors holds, in place of the plain rate (2.6 (A), "The shape").
    pub(crate) fn factor(&self, t: UnitId, position: DVec3) -> f64 {
        if self.held || self.target.is_some_and(|m| m != t) {
            return 1.0;
        }
        let d = match self.depth {
            Some(depth) => (position - DVec3::new(self.datum.x, -depth, self.datum.z)).length(),
            None => horizontal_hypot(position - self.datum),
        };
        regain_multiplier(d, self.since)
    }
}

/// Unit `id`'s memory of a hunted boat (`None` while it hunts nothing).
pub(crate) fn memory(state: &SimState, id: UnitId) -> Option<Memory> {
    let row = state.asw.rows.get(id.index())?;
    if row.mode == EscortMode::Patrol {
        return None;
    }
    let at = row.fix_at?;
    let held = row.target.is_some_and(|t| holds_any(state, id, t));
    Some(Memory {
        target: row.target,
        datum: row.reckoned(state.tick, &Tactics::in_force(state)).0,
        depth: row.depth,
        since: age(state.tick, at),
        held,
    })
}

/// Whether one of unit `id`'s own sensors holds boat `t` (eyes, radar, hydrophone, sonar;
/// each within the 3 s grace of 2.8 (A)).
pub(crate) fn holds_any(state: &SimState, id: UnitId, t: UnitId) -> bool {
    let a = &state.sensors.acoustic;
    state.sensors.holds(id, t)
        || crate::asw::radar::fix(state, id, t).is_some()
        || a.hydrophone_fix(id, t).is_some()
        || a.sonar_fix(id, t).is_some()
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

/// Whether unit `id` has a contact of boat `boat` (twoteam/ai_escorts_spec_two_team.md 2.2,
/// "The chosen target" (A)): one of its own sensors holds her, or it remembers her (2.9) or
/// took her from another unit (2.11): its hunt's contact (a hunt of an alarm's datum, which
/// names no boat, counts for any hostile boat: the alarm's contact is its attacker, *our
/// reading*), or the boat its row last knew, within the data's lost-contact time.
pub(crate) fn has_contact(state: &SimState, id: UnitId, boat: UnitId) -> bool {
    if holds_any(state, id, boat) || state.sensors.intercept.fix(id, boat).is_some() {
        return true;
    }
    let Some(row) = state.asw.rows.get(id.index()) else {
        return false;
    };
    if row.mode != EscortMode::Patrol && row.target.is_none_or(|t| t == boat) {
        return true;
    }
    row.target == Some(boat)
        && row
            .fix_at
            .is_some_and(|at| age(state.tick, at) <= state.asw.config.lost_contact_time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regaining_falls_with_the_square_of_the_distance_and_inversely_with_time() {
        // 2.6 (A), "The shape": ×10 on the spot, ×7.75 at 75 m, ×1 at 150 m in the first
        // 200 s; on the spot ×5 at 400 s, ×2 at 1000 s, ×1 from 2000 s.
        let f = regain_multiplier;
        assert!((f(0.0, 60.0) - 10.0).abs() < 1e-12);
        assert!((f(75.0, 199.0) - 7.75).abs() < 1e-12);
        assert_eq!(f(150.0, 60.0), 1.0);
        assert!((f(0.0, 400.0) - 5.0).abs() < 1e-12);
        assert!((f(0.0, 1000.0) - 2.0).abs() < 1e-12);
        assert!((f(0.0, 2000.0) - 1.0).abs() < 1e-12);
        assert!((f(0.0, 5000.0) - 1.0).abs() < 1e-12);
    }
}
