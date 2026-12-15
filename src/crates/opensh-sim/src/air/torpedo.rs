//! Aircraft torpedoes that run straight (the data's `T` pylons, [`super::data::AirTorpedo`];
//! GWX's torpedo bombers). A torpedo bomber flies its run at [`DROP_HEIGHT`] and drops the
//! torpedo when its point of entry lies within [`AIR_TORPEDO_DROP`] of the target, on the
//! course that meets the target at [`AIR_TORPEDO_SPEED`] (the run's across error turned
//! into an angle). In the water it runs at [`AIR_TORPEDO_DEPTH`] along that course for
//! the torpedo's range; the first ship or surfaced boat whose hull it meets takes a contact
//! explosion of its damage record's effect (rolled between `MinEF` and `MaxEF`, on the
//! damage model's scale, `damage::EffectScale`). A homing torpedo enters the water as the
//! homing runs of [`super::homing`]. Model: `documentation/simulation/aircraft.md`.

use glam::DVec3;
use opensh_core::angle::{heading_vector, horizontal};

use super::data::{AIR_TORPEDO_DEPTH, AIR_TORPEDO_DROP, AIR_TORPEDO_SPEED, AirTorpedo};
use super::{FallingStore, flight};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::rng::{Stream, unit_random};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::DT;

/// Height of a torpedo run (m; *historical*: aerial torpedoes were dropped from about
/// 15–50 m).
pub const DROP_HEIGHT: f64 = 30.0;
/// Nearest dropping range (m): closer, the torpedo has no room to settle and arm, and the
/// run is flown again. *Historical* (a few hundred metres).
pub const MIN_DROP: f64 = 300.0;
/// Largest angle between the aircraft's heading and the torpedo's course at the drop
/// (radians; the torpedo's gyro turns it). *Guess.*
pub const AIM_LIMIT: f64 = 0.52;
/// Salt offset of the effect roll within the bomb run's stream.
const EFFECT_SALT: u64 = 0x7000;

/// A straight-running aircraft torpedo in the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TorpedoRun {
    /// The aircraft that dropped it.
    pub aircraft: UnitId,
    /// The unit it was aimed at.
    pub target: Option<UnitId>,
    /// Where it is (mission frame, `y` its running depth below the sea).
    pub position: DVec3,
    /// Its course (radians, compass).
    pub heading: f64,
    /// Distance it still runs (m).
    pub left: f64,
    /// Its damage record.
    pub damage: AmmoDamage,
}

/// What the dropping check of a run says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drop {
    /// Not yet within the dropping range.
    Wait,
    /// Too close to drop: fly the run again.
    Missed,
    /// Drop now: the torpedo's course to meet the target, and the range at the drop.
    Release {
        /// Course (radians, compass).
        course: f64,
        /// Range from the point of entry to the target (m).
        range: f64,
    },
}

/// Whether to drop a torpedo entering the water at `entry` on a target at `target`
/// moving at `velocity` (m/s): within [`AIR_TORPEDO_DROP`] plus the run's along error,
/// beyond [`MIN_DROP`].
pub fn drop_course(entry: DVec3, target: DVec3, velocity: DVec3, along_error: f64) -> Drop {
    let range = horizontal(target - entry);
    if range > AIR_TORPEDO_DROP + along_error {
        Drop::Wait
    } else if range < MIN_DROP {
        Drop::Missed
    } else {
        Drop::Release {
            course: intercept_course(entry, target, velocity, AIR_TORPEDO_SPEED),
            range,
        }
    }
}

/// The course from `from` that meets a target at `target` moving at `velocity` running at
/// `speed` (the bearing of the target when it cannot be caught).
pub fn intercept_course(from: DVec3, target: DVec3, velocity: DVec3, speed: f64) -> f64 {
    let d = DVec3::new(target.x - from.x, 0.0, target.z - from.z);
    let v = DVec3::new(velocity.x, 0.0, velocity.z);
    let a = v.length_squared() - speed * speed;
    let b = 2.0 * d.dot(v);
    let c = d.length_squared();
    let t = if a.abs() < 1e-9 {
        (b.abs() > 1e-9).then(|| -c / b)
    } else {
        let disc = b * b - 4.0 * a * c;
        (disc >= 0.0)
            .then(|| {
                let r = disc.sqrt();
                [(-b - r) / (2.0 * a), (-b + r) / (2.0 * a)]
                    .into_iter()
                    .filter(|t| *t > 0.0)
                    .min_by(f64::total_cmp)
            })
            .flatten()
    };
    let aim = t
        .filter(|t| t.is_finite())
        .map_or(target, |t| target + v * t);
    flight::bearing(from, aim)
}

/// A torpedo store reaches the water at `point`: a straight one starts its run, a homing
/// one its hunt for the boat it was dropped on ([`super::homing::launch`]).
pub(super) fn enter(
    state: &mut SimState,
    store: &FallingStore,
    torpedo: AirTorpedo,
    point: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let charge = effect_charge(state, store.aircraft, &torpedo.damage, 0);
    if torpedo.homing {
        if let Some(t) = store
            .target
            .filter(|t| state.units[t.index()].kind == UnitKind::Submarine)
        {
            let search = torpedo.range / super::homing::HOMING_SPEED;
            super::homing::launch(
                state,
                store.aircraft,
                t,
                point,
                search,
                Some(charge),
                events,
            );
        }
        return;
    }
    state.air.torpedoes.push(TorpedoRun {
        aircraft: store.aircraft,
        target: store.target,
        position: DVec3::new(point.x, -AIR_TORPEDO_DEPTH, point.z),
        heading: store.aim,
        left: torpedo.range,
        damage: torpedo.damage,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AirTorpedoDropped {
            aircraft: store.aircraft,
            target: store.target,
        },
    });
}

/// A torpedo's charge on the damage model's scale: its record's effect rolled between
/// `MinEF` and `MaxEF`.
fn effect_charge(state: &SimState, aircraft: UnitId, damage: &AmmoDamage, salt: u64) -> f64 {
    let u = unit_random(
        state.seed,
        state.tick,
        aircraft,
        Stream::BombRun.salt() + EFFECT_SALT + salt,
    );
    let effect = damage.min_effect + u * (damage.max_effect - damage.min_effect).max(0.0);
    state.damage.scale.charge(effect)
}

/// Runs the straight torpedoes one tick: on along their course; the first hull met takes
/// the explosion ([`TorpedoRun`]); spent ones sink.
pub(super) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.air.torpedoes.is_empty() {
        return;
    }
    let mut runs = std::mem::take(&mut state.air.torpedoes);
    let mut hits = Vec::new();
    runs.retain_mut(|run| {
        let step = AIR_TORPEDO_SPEED * DT;
        run.position += heading_vector(run.heading) * step;
        run.left -= step;
        let surface = DVec3::new(run.position.x, 0.0, run.position.z);
        if let Some(target) = super::struck_hull(state, surface) {
            hits.push((*run, target));
            return false;
        }
        run.left > 0.0
    });
    state.air.torpedoes = runs;
    for (k, (run, target)) in hits.into_iter().enumerate() {
        let strength = effect_charge(state, run.aircraft, &run.damage, 1 + k as u64);
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::AirTorpedoHit {
                aircraft: run.aircraft,
                target,
                position: run.position,
            },
        });
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion {
                position: run.position,
                strength,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_course_meets_a_crossing_target() {
        let from = DVec3::ZERO;
        // A target 1000 m north crossing east at 5 m/s.
        let target = DVec3::new(0.0, 0.0, -1000.0);
        let v = DVec3::new(5.0, 0.0, 0.0);
        let c = intercept_course(from, target, v, AIR_TORPEDO_SPEED);
        // Leads to the east of north.
        assert!(c > 0.1 && c < 0.5, "{c}");
        // A stopped target: straight at it.
        let c = intercept_course(from, target, DVec3::ZERO, AIR_TORPEDO_SPEED);
        assert!(c.abs() < 1e-9 || (c - std::f64::consts::TAU).abs() < 1e-9);
    }

    #[test]
    fn drops_inside_the_window_only() {
        let at = |m: f64| drop_course(DVec3::ZERO, DVec3::new(0.0, 0.0, -m), DVec3::ZERO, 0.0);
        assert_eq!(at(1500.0), Drop::Wait);
        assert!(matches!(at(900.0), Drop::Release { .. }));
        assert_eq!(at(200.0), Drop::Missed);
    }
}
