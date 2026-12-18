//! Homing torpedoes dropped by aircraft (a data set's `Tuning::air_homing`; OAE). From the
//! rule's first day an aircraft releasing its first stick of depth charges on a boat also
//! drops one homing torpedo at the stick's point of impact. It searches for
//! `AirHoming::search` seconds, closing on the boat as fast as it hears her: a boat at
//! [`HEAR_FULL_SPEED`] or more is heard all the time, a slower one less, a stopped one not
//! at all (the pack's rule: slower boats are hit less). Within [`HIT_RANGE`] of the hull
//! it hits for `AirHoming::hull_share` of the boat's hull hit points
//! (`damage::collision_hit`: no critical roll). Model: `documentation/simulation/aircraft.md`.

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};
use crate::time::{DT, Tick};

/// Running speed of the torpedo (m/s; *historical*: the aircraft homing torpedoes of
/// 1943 ran at about 12 kn).
pub const HOMING_SPEED: f64 = 6.2;
/// A boat this fast (m/s through the water) or faster is heard all the time; slower, the
/// torpedo closes at the share speed / this. *Guess* (about 6 kn).
pub const HEAR_FULL_SPEED: f64 = 3.0;
/// Distance from the hull at which it hits (m). *Guess.*
pub const HIT_RANGE: f64 = 5.0;
/// Depth it enters the water at and searches from (m). *Guess.*
pub const ENTRY_DEPTH: f64 = 10.0;

/// A homing torpedo in the water.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HomingRun {
    /// The aircraft that dropped it.
    pub aircraft: UnitId,
    /// The boat it was dropped on.
    pub target: UnitId,
    /// Where it is (mission frame).
    pub position: DVec3,
    /// Its search ends at this tick.
    pub until: Tick,
    /// Its charge on the damage model's scale when the data gives the torpedo a damage
    /// record (`air::torpedo`); `None`: the rule's share of the hull.
    pub charge: Option<f64>,
}

impl Default for HomingRun {
    fn default() -> Self {
        Self {
            aircraft: UnitId(0),
            target: UnitId(0),
            position: DVec3::ZERO,
            until: Tick(0),
            charge: None,
        }
    }
}

/// Drops a homing torpedo on `target` at `point` (on the water) if the data set has the
/// rule and its date has come.
pub(super) fn drop(
    state: &mut SimState,
    aircraft: UnitId,
    target: UnitId,
    point: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let Some(rule) = state.tuning.air_homing else {
        return;
    };
    if state.air.date < rule.from {
        return;
    }
    launch(state, aircraft, target, point, rule.search, None, events);
}

/// Puts a homing torpedo in the water at `point`, hunting `target` for `search` seconds,
/// with its own `charge` (a data torpedo's, `air::torpedo`) or the rule's share.
pub(super) fn launch(
    state: &mut SimState,
    aircraft: UnitId,
    target: UnitId,
    point: DVec3,
    search: f64,
    charge: Option<f64>,
    events: &mut Vec<SimEvent>,
) {
    let until = Tick(state.tick.0 + (search.max(0.0) / DT).round() as u64);
    state.air.homing.push(HomingRun {
        aircraft,
        target,
        position: DVec3::new(point.x, -ENTRY_DEPTH, point.z),
        until,
        charge,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::HomingTorpedoDropped { aircraft, target },
    });
}

/// How well the torpedo hears a boat moving at `speed` (m/s): 0..1.
pub fn hearing(speed: f64) -> f64 {
    (speed.abs() / HEAR_FULL_SPEED).clamp(0.0, 1.0)
}

/// Runs the homing torpedoes one tick.
pub(super) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.air.homing.is_empty() {
        return;
    }
    let share = state.tuning.air_homing.map_or(0.0, |r| r.hull_share);
    let mut runs = std::mem::take(&mut state.air.homing);
    let mut hits = Vec::new();
    runs.retain_mut(|run| {
        let t = run.target.index();
        if state.tick > run.until || !state.units.get(t).is_some_and(|u| u.alive) {
            return false;
        }
        let boat = state.bodies[t];
        let to = boat.position - run.position;
        let step = HOMING_SPEED * hearing(boat.speed) * DT;
        if to.length() > step {
            run.position += to.normalize_or_zero() * step;
        } else {
            run.position = boat.position;
        }
        run.position.y = run.position.y.min(0.0);
        let near = crate::damage::distance_to_hull(state, run.target, run.position)
            .is_some_and(|d| d <= HIT_RANGE);
        if near {
            hits.push(*run);
        }
        !near
    });
    state.air.homing = runs;
    for (k, run) in hits.into_iter().enumerate() {
        let charge = run
            .charge
            .unwrap_or_else(|| share.max(0.0) * state.damage.hull_hit_points(run.target));
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::HomingTorpedoHit {
                target: run.target,
                position: run.position,
            },
        });
        crate::damage::collision_hit(
            state,
            run.target,
            run.position,
            charge,
            crate::rng::Stream::HomingHit.salt() + k as u64,
            events,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_boats_are_heard_less() {
        assert_eq!(hearing(0.0), 0.0);
        assert!((hearing(1.5) - 0.5).abs() < 1e-12);
        assert_eq!(hearing(8.0), 1.0);
    }
}
