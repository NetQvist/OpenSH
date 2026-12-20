//! Homing torpedoes dropped by aircraft, a pack option (`pack_air_homing_torpedoes`, off in
//! every profile unless set; the data set's rule `Tuning::air_homing`, OAE's profile). With
//! the switch on and from the rule's first day, an aircraft releasing its first stick of
//! depth charges on a boat also drops one homing torpedo at the stick's point of impact.
//! While its search lasts (`AirHoming::search`), at every check
//! ([`crate::tunables::Tunable::AirHomingCheckInterval`]) it reaches the boat with the
//! chance [`ARRIVAL_CHANCE`]; once there it hits when a draw of 0 to 15 times the boat's
//! own speed in knots reaches [`HIT_THRESHOLD`], else it misses and is spent: a stopped
//! boat is never hit, a slow one seldom. A hit costs `AirHoming::hull_share` of the boat's
//! hull hit points (`damage::collision_hit`: no critical roll). Model:
//! `documentation/simulation/aircraft.md`.

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::fidelity::Switch;
use crate::physics::KNOT;
use crate::rng::{Stream, unit_random};
use crate::state::{SimState, UnitId};
use crate::time::{DT, Tick};
use crate::tunables::Tunable;

/// Running speed of a data torpedo that homes (m/s; *historical*: the aircraft homing
/// torpedoes of 1943 ran at about 12 kn): its range over this is its search (`torpedo`).
pub const HOMING_SPEED: f64 = 6.2;
/// Seconds between two checks of a torpedo's search, the default of
/// [`Tunable::AirHomingCheckInterval`]. *Guess.*
pub const CHECK_INTERVAL: f64 = 1.0;
/// The chance at each check that the torpedo reaches the boat (*reference*: 1/64).
pub const ARRIVAL_CHANCE: f64 = 1.0 / 64.0;
/// The hit draw takes the whole numbers 0 to this less one (*reference*: 0 to 15).
pub const HIT_DRAW_SPAN: u32 = 16;
/// A torpedo that reaches the boat hits when the draw times her speed in knots reaches
/// this (*reference*: 28).
pub const HIT_THRESHOLD: f64 = 28.0;

/// A homing torpedo in the water.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HomingRun {
    /// The aircraft that dropped it.
    pub aircraft: UnitId,
    /// The boat it was dropped on.
    pub target: UnitId,
    /// Where it entered the water (mission frame).
    pub position: DVec3,
    /// Its search ends at this tick.
    pub until: Tick,
    /// Its charge on the damage model's scale when the data gives the torpedo a damage
    /// record (`air::torpedo`); `None`: the rule's share of the hull.
    pub charge: Option<f64>,
    /// Its next check (a run loaded without one checks at once).
    pub next: Tick,
}

impl Default for HomingRun {
    fn default() -> Self {
        Self {
            aircraft: UnitId(0),
            target: UnitId(0),
            position: DVec3::ZERO,
            until: Tick(0),
            charge: None,
            next: Tick(0),
        }
    }
}

/// Whether the pack option is on, the data set has the rule and its first day has come by
/// `date` (`YYYYMMDD`): then an aircraft drops a homing torpedo with its first stick.
pub fn drops_on(state: &SimState, date: u32) -> bool {
    state.fidelity.on(Switch::PackAirHomingTorpedoes)
        && state.tuning.air_homing.is_some_and(|r| date >= r.from)
}

/// Drops a homing torpedo on `target` at `point` (on the water) when [`drops_on`] the
/// scenario's date.
pub(super) fn drop(
    state: &mut SimState,
    aircraft: UnitId,
    target: UnitId,
    point: DVec3,
    events: &mut Vec<SimEvent>,
) {
    if !drops_on(state, state.air.date) {
        return;
    }
    let Some(rule) = state.tuning.air_homing else {
        return;
    };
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
    let next = Tick(state.tick.0 + check_ticks(state));
    state.air.homing.push(HomingRun {
        aircraft,
        target,
        position: DVec3::new(point.x, 0.0, point.z),
        until,
        charge,
        next,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::HomingTorpedoDropped { aircraft, target },
    });
}

/// The ticks between two checks (at least one).
fn check_ticks(state: &SimState) -> u64 {
    ((state.tunables.get(Tunable::AirHomingCheckInterval) / DT).round() as u64).max(1)
}

/// Whether a torpedo that reached a boat making `speed` m/s hits, for the even draw `u`
/// (0..1): the draw's whole number 0 to 15 times her knots reaches [`HIT_THRESHOLD`].
pub fn hits(speed: f64, u: f64) -> bool {
    let draw = (u.clamp(0.0, 1.0) * f64::from(HIT_DRAW_SPAN))
        .floor()
        .min(f64::from(HIT_DRAW_SPAN - 1));
    draw * (speed.abs() / KNOT) >= HIT_THRESHOLD
}

/// What a check of a run comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    /// It goes on searching.
    Searching,
    /// It reached the boat and missed: spent.
    Missed,
    /// It reached the boat and hit.
    Hit,
}

/// One check of `run` at `tick` on a boat making `speed` m/s.
fn check(seed: u64, tick: Tick, run: &HomingRun, speed: f64) -> Check {
    // The homing stream, clear of the hit's own salts (`update`: + the hit's index).
    let salt = Stream::HomingHit.salt() + 0x8000 + (u64::from(run.target.0) << 1);
    if unit_random(seed, tick, run.aircraft, salt) >= ARRIVAL_CHANCE {
        return Check::Searching;
    }
    if hits(speed, unit_random(seed, tick, run.aircraft, salt + 1)) {
        Check::Hit
    } else {
        Check::Missed
    }
}

/// Runs the homing torpedoes one tick (saved runs go on whatever the switch says).
pub(super) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.air.homing.is_empty() {
        return;
    }
    let share = state.tuning.air_homing.map_or(0.0, |r| r.hull_share);
    let tick = state.tick;
    let every = check_ticks(state);
    let mut runs = std::mem::take(&mut state.air.homing);
    let mut hit = Vec::new();
    runs.retain_mut(|run| {
        let t = run.target.index();
        if tick > run.until || !state.units.get(t).is_some_and(|u| u.alive) {
            return false;
        }
        if tick < run.next {
            return true;
        }
        run.next = Tick(tick.0 + every);
        match check(state.seed, tick, run, state.bodies[t].speed) {
            Check::Searching => true,
            Check::Missed => false,
            Check::Hit => {
                hit.push(*run);
                false
            }
        }
    });
    state.air.homing = runs;
    for (k, run) in hit.into_iter().enumerate() {
        let charge = run
            .charge
            .unwrap_or_else(|| share.max(0.0) * state.damage.hull_hit_points(run.target));
        let position = state.bodies[run.target.index()].position;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::HomingTorpedoHit {
                target: run.target,
                position,
            },
        });
        crate::damage::collision_hit(
            state,
            run.target,
            position,
            charge,
            Stream::HomingHit.salt() + k as u64,
            events,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tuning::AirHoming;

    fn rule() -> AirHoming {
        AirHoming {
            from: 19_430_601,
            search: 600.0,
            hull_share: 0.75,
        }
    }

    #[test]
    fn no_drop_without_the_switch_or_before_the_rules_first_day() {
        let mut state = SimState::new(1);
        state.tuning.air_homing = Some(rule());
        // The switch is off in every profile unless set.
        assert!(!drops_on(&state, 19_440_101));
        state.fidelity.set(Switch::PackAirHomingTorpedoes, true);
        assert!(!drops_on(&state, 19_430_531));
        assert!(drops_on(&state, 19_430_601));
        assert!(drops_on(&state, 19_440_101));
        // A data set without the rule drops none, switch or not.
        state.tuning.air_homing = None;
        assert!(!drops_on(&state, 19_440_101));
    }

    #[test]
    fn the_hit_needs_the_draw_times_the_boats_knots_to_reach_28() {
        let draw = |k: u32| (f64::from(k) + 0.5) / 16.0;
        let share = |knots: f64| (0..16).filter(|&k| hits(knots * KNOT, draw(k))).count();
        // Stopped: never. At 2 kn only the draws 14 and 15; at 8 kn 4 to 15.
        assert_eq!(share(0.0), 0);
        assert_eq!(share(2.0), 2);
        assert!(!hits(2.0 * KNOT, draw(13)) && hits(2.0 * KNOT, draw(14)));
        assert_eq!(share(8.0), 12);
        assert!(!hits(8.0 * KNOT, draw(3)) && hits(8.0 * KNOT, draw(4)));
        // The draw 0 never hits, however fast.
        assert!(!hits(30.0 * KNOT, 0.0));
    }

    #[test]
    fn a_run_reaches_the_boat_about_once_in_64_checks() {
        let run = HomingRun {
            aircraft: UnitId(3),
            target: UnitId(1),
            ..HomingRun::default()
        };
        let n = 64_000;
        let reached = (0..n)
            .filter(|&k| check(7, Tick(k), &run, 0.0) != Check::Searching)
            .count();
        let share = reached as f64 / n as f64;
        assert!((share - ARRIVAL_CHANCE).abs() < 0.003, "{share}");
        // A stopped boat is reached but never hit.
        assert!((0..n).all(|k| check(7, Tick(k), &run, 0.0) != Check::Hit));
    }

    #[test]
    fn a_search_checks_at_the_interval_and_ends_on_its_day() {
        let mut state = SimState::new(5);
        state.tuning.air_homing = Some(rule());
        let mut events = Vec::new();
        launch(
            &mut state,
            UnitId(0),
            UnitId(0),
            DVec3::new(10.0, 0.0, 20.0),
            600.0,
            None,
            &mut events,
        );
        let run = state.air.homing[0];
        assert_eq!(run.until, Tick(12_000));
        assert_eq!(run.next, Tick(20));
        assert_eq!(run.position, DVec3::new(10.0, 0.0, 20.0));
        assert!(matches!(
            events[0].kind,
            SimEventKind::HomingTorpedoDropped { .. }
        ));
    }
}
