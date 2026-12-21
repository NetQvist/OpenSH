//! Running torpedoes as the target's lookouts see them (for the AI's evasion; pure apart
//! from reading the state). Model: `documentation/simulation/weapons/pistols-and-sightings.md`, "Weapons" (Wakes).
//!
//! The noticing-time rule (twoteam/ai_escorts_spec_two_team.md 6.2 (A);
//! twoteam/behaviour_spec_two_team.md 2.9 (A)): a ship watches every torpedo closing on her
//! (faster than [`CLOSING_MIN`]) at any distance up to the visibility, which counts as at
//! least [`VIS_MIN`] and at most [`VIS_MAX`]; there is no shortest sighting distance and no
//! near-miss distance. The average time to notice one is [`NOTICE_TIME`] × (distance ÷
//! visibility) ÷ light × (1 + sea figure), light 0..1, the sea figure the sea's mean rise
//! or fall in metres where the ship is (`sensors::detect::wave_figure`, the one figure the
//! escorts' sensors and the pistols take too; about ×2 at 15 m/s of wind) (about 15 s at
//! 300 m in clear daylight and a calm sea); a ship already holding contacts has her lookouts alert and takes only
//! [`ALERT_TIME`] of that time (2.5 times as fast). The light
//! is the sky's own sunlight from the mission's light table (`daylight::night_light`; no
//! moon, and star shells, fires and searchlights do not count), held at [`LIGHT_FLOOR`] at
//! night. Only the `T_I` family is ever seen
//! (`TorpedoFamily::visible_track`, 6.2 (A)); other types are never seen and never dodged.
//! A torpedo closing at a steady speed from beyond the visibility is therefore first seen at
//! the distance where the rate summed over its run reaches the ship's fixed draw for it
//! ([`sight_distance`]). What the AI does with a sighting (hard over away from it at full
//! speed, 6.3 (A)) is the AI's choice; a dodge lasts while the torpedo still runs and
//! closes on the ship ([`still_closing`], *reference*).
//!
//! An enemy ship's lookouts look at its detection rounds (twoteam/ai_escorts_spec_two_team.md
//! 2.1 (A); `sensors::detect::Rounds`): a torpedo counts as seen while it lay within the
//! sighting distance at the ship's latest round (its place then taken back along the
//! present courses and speeds), and as new at the round where it first did.
//!
//! A torpedo already seen is seen again at once on the following rounds (its time × 0.01,
//! 6.2 (A)): the pair's fixed draw keeps it seen while it closes, which comes to the same.

use glam::{DVec2, DVec3};

use crate::rng::unit_random;
use crate::sensors::SensorEnvironment;
use crate::state::{SimState, UnitId, UnitKind};
use crate::tdc::solve::{direction, plane};
use crate::time::Tick;

/// The visibility counts as at most this for torpedo sighting (m;
/// twoteam/ai_escorts_spec_two_team.md 6.2 (A): 600 m; behaviour_spec 2.9 (A): "never
/// beyond about 600 m") ...
pub const VIS_MAX: f64 = 600.0;
/// ... and at least this (m; 6.2 (A): 10 m).
pub const VIS_MIN: f64 = 10.0;
/// The average time to notice a torpedo at the visibility distance in full light and a calm
/// sea (s; 6.2 (A): 30 s × (distance ÷ visibility) ÷ light × (1 + sea figure), the sea
/// figure in metres, [`sea_factor`]).
pub const NOTICE_TIME: f64 = 30.0;
/// Only torpedoes closing faster than this are watched (m/s; 6.2 (A): "about 0.1 m/s").
pub const CLOSING_MIN: f64 = 0.1;
/// A ship already holding contacts notices torpedoes in this share of the time (her
/// lookouts are alert): twoteam/ai_escorts_spec_two_team.md 6.2 (A), "× 0.4" on the time,
/// so 2.5 times as fast.
pub const ALERT_TIME: f64 = 0.4;
/// The daylight is held at least at this for torpedo sighting (and at most 1), so the time
/// at night is enormous but not endless (twoteam/ai_escorts_spec_two_team.md 6.2 (A):
/// 0.0001 of full daylight; a torpedo at 300 m in 600 m visibility in a calm takes about
/// 150 000 s on average at the floor, so on a dark night it is effectively never seen).
pub const LIGHT_FLOOR: f64 = 0.0001;
/// Extra distance (m) beyond half the hull length within which a passing track counts as a
/// threat.
pub const THREAT_MARGIN: f64 = 30.0;
/// Salt of the lookouts' draws (ASCII "WAKE").
const SIGHT_SALT: u64 = 0x5741_4B45_0000_0000;

/// A running torpedo an observer's lookouts see.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeSighting {
    /// The torpedo.
    pub torpedo: UnitId,
    /// Its position (mission frame).
    pub position: DVec3,
    /// Its heading (compass radians).
    pub heading: f64,
    /// Distance from the observer (m).
    pub distance: f64,
    /// Closest approach to the observer on the present courses and speeds (m).
    pub closest: f64,
    /// Seconds to the closest approach (0 if it is already past).
    pub time_to_closest: f64,
    /// The track passes within the observer's half length plus [`THREAT_MARGIN`] and is
    /// still approaching.
    pub threat: bool,
    /// The lookouts see it for the first time this tick (it came within their sighting
    /// distance during the tick).
    pub first: bool,
}

/// The visibility as torpedo sighting counts it (m): the weather's, within
/// [`VIS_MIN`]..[`VIS_MAX`].
pub fn sight_visibility(env: &SensorEnvironment) -> f64 {
    env.visibility.clamp(VIS_MIN, VIS_MAX)
}

/// The light torpedo sighting counts (0..1): the scene's daylight (`SensorEnvironment::daylight`,
/// sky and sun or moon only), at least [`LIGHT_FLOOR`].
pub fn sight_light(env: &SensorEnvironment) -> f64 {
    env.daylight.clamp(LIGHT_FLOOR, 1.0)
}

/// The time factor of the sea in torpedo sighting: 1 + the sea figure (the sea's mean rise
/// or fall, m; `sensors::detect::wave_figure`) of `env`'s sea state.
pub fn sea_factor(env: &SensorEnvironment) -> f64 {
    1.0 + crate::sensors::detect::wave_figure_of(env.sea_state)
}

/// The rate (per s) at which lookouts notice a torpedo `distance` away (6.2 (A)): 1 /
/// ([`NOTICE_TIME`] × (distance ÷ visibility) ÷ light × [`sea_factor`]) within the
/// visibility, none beyond it; light the daylight at least [`LIGHT_FLOOR`]; × `share`
/// (1 / [`ALERT_TIME`] while the ship holds contacts).
pub fn notice_rate(env: &SensorEnvironment, distance: f64, share: f64) -> f64 {
    let vis = sight_visibility(env);
    let light = sight_light(env);
    if distance > vis {
        return 0.0;
    }
    let time = NOTICE_TIME * (distance.max(1e-3) / vis) / light * sea_factor(env);
    share / time
}

/// The distance (m) at which lookouts first see a torpedo closing at `closing` m/s from
/// beyond the visibility, for an exponential draw `e` (−ln of a uniform draw): where the
/// noticing rate of [`notice_rate`] summed over the run reaches `e`, `vis` ×
/// exp(−`e` × [`NOTICE_TIME`] × [`sea_factor`] × `closing` ÷ (light × `share` × `vis`)).
/// The light is [`sight_light`].
pub fn sight_distance(env: &SensorEnvironment, closing: f64, share: f64, e: f64) -> f64 {
    let vis = sight_visibility(env);
    let light = sight_light(env);
    if share <= 0.0 {
        return 0.0;
    }
    let k = NOTICE_TIME * sea_factor(env) * closing.max(0.0) / (light * share * vis);
    vis * (-e.max(0.0) * k).exp()
}

/// How far `observer`'s lookouts see `torpedo` closing at `closing` m/s (m; 0 when they do
/// not see it at all): [`sight_distance`] for the pair's fixed draw, the rate × 1 /
/// [`ALERT_TIME`] while the ship holds contacts.
fn sight_range(state: &SimState, observer: UnitId, torpedo: UnitId, closing: f64) -> f64 {
    // The lookouts read the sky's own sunlight (`daylight::night_light`): no moon, no
    // ambient glow, so a torpedo at night is all but unseen.
    // The sea where the ship is (the modelled sea's, as the escorts' sensors read it).
    let mut env = state.sensors.environment;
    env.daylight = crate::sensors::daylight::night_light(state);
    if let Some(s) = crate::weather::local_sea::unit_sea_state(state, observer) {
        env.sea_state = s;
    }
    let env = &env;
    let key = Tick(u64::from(torpedo.0));
    let u = unit_random(state.seed, key, observer, SIGHT_SALT);
    let e = -(1.0 - u).max(1e-12).ln();
    let share = if crate::asw::busy_with_contacts(state, observer) {
        1.0 / ALERT_TIME
    } else {
        1.0
    };
    sight_distance(env, closing, share, e)
}

/// Closest approach of a point at `rel` moving at `vel` relative to the origin:
/// (distance, time ≥ 0).
pub fn closest_approach(rel: DVec2, vel: DVec2) -> (f64, f64) {
    let v2 = vel.length_squared();
    let t = if v2 > 0.0 {
        (-rel.dot(vel) / v2).max(0.0)
    } else {
        0.0
    };
    ((rel + vel * t).length(), t)
}

/// The running torpedoes `observer` sees now (the `T_I` family only): those closing on a live ship or
/// surfaced submarine within its lookouts' sighting distance ([`sight_distance`]), nearest
/// first. Empty for other observers.
pub fn sighted_torpedoes(state: &SimState, observer: UnitId) -> Vec<WakeSighting> {
    let mut out: Vec<WakeSighting> = sightings(state, observer).collect();
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out
}

/// [`sighted_torpedoes`] into `out` (cleared first), looking only at `running` (the
/// running torpedoes lookouts can see, [`fill_running`], taken this tick with nothing
/// changed since).
pub(crate) fn sighted_among(
    state: &SimState,
    observer: UnitId,
    running: &[UnitId],
    out: &mut Vec<WakeSighting>,
) {
    out.clear();
    out.extend(sightings_of(state, observer, running.iter().copied()));
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
}

/// The nearest wake `observer` sees heading for its hull ([`sighted_torpedoes`]'s first
/// threat), without building the list; looking only at `running` ([`sighted_among`]).
pub(crate) fn nearest_threat_among(
    state: &SimState,
    observer: UnitId,
    running: &[UnitId],
) -> Option<WakeSighting> {
    sightings_of(state, observer, running.iter().copied())
        .filter(|w| w.threat)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

/// Fills `out` with the running torpedoes lookouts can see at all, in id order: the only
/// units [`sighted_torpedoes`] can give (a torpedo alive is never removed, so the live
/// rows hold them all).
pub(crate) fn fill_running(state: &SimState, out: &mut Vec<UnitId>) {
    out.clear();
    out.extend(state.live_ids().filter(|&t| running(state, t)));
}

/// A running torpedo of a type lookouts can see ([`fill_running`]).
fn running(state: &SimState, t: UnitId) -> bool {
    let u = &state.units[t.index()];
    u.alive
        && u.kind == UnitKind::Torpedo
        && state.weapons.run(t).is_some()
        && visible_track(state, t)
}

/// [`sighted_torpedoes`] in id order.
fn sightings(state: &SimState, observer: UnitId) -> impl Iterator<Item = WakeSighting> + '_ {
    sightings_of(
        state,
        observer,
        state.live_ids().filter(move |&t| running(state, t)),
    )
}

/// [`sightings`] among `torpedoes` (running ones a lookout can see, in id order).
fn sightings_of<'a>(
    state: &'a SimState,
    observer: UnitId,
    torpedoes: impl Iterator<Item = UnitId> + 'a,
) -> impl Iterator<Item = WakeSighting> + 'a {
    let watch = state.units.get(observer.index()).is_some_and(|info| {
        info.alive
            && match info.kind {
                UnitKind::Ship => true,
                UnitKind::Submarine => state.bodies[observer.index()].depth() < 1.0,
                _ => false,
            }
    });
    let own = state
        .bodies
        .get(observer.index())
        .copied()
        .unwrap_or_default();
    let half = state.weapons.hull(observer).map_or(0.0, |h| h.length / 2.0);
    let look = lookout_clock(state, observer);
    torpedoes.filter(move |_| watch).filter_map(move |t| {
        let b = state.bodies[t.index()];
        let rel = plane(b.position) - plane(own.position);
        let distance = rel.length();
        let vel = direction(b.heading) * b.speed - direction(own.heading) * own.speed;
        // Closing speed (m/s): only torpedoes closing on the ship are watched.
        let closing = if distance > 1e-6 {
            -rel.dot(vel) / distance
        } else {
            0.0
        };
        if closing <= CLOSING_MIN || distance > VIS_MAX {
            return None;
        }
        // The draw's distance for the torpedo's own speed (steady over its run).
        let range = sight_range(state, observer, t, b.speed.abs().max(closing));
        // Where the torpedo was `ago` seconds back on the present courses and speeds
        // (`None`: it was not yet running then).
        let travelled = state.weapons.run(t).map_or(0.0, |r| r.travelled);
        let back =
            |ago: f64| (travelled >= b.speed.abs() * ago).then(|| (rel - vel * ago).length());
        // An enemy ship's lookouts look at their rounds: the torpedo counts as seen
        // while it was within the distance at the latest round, and as new at the
        // round where it came within it.
        let (seen_at, before) = match look {
            LookoutClock::EveryTick => (Some(distance), back(crate::time::DT)),
            LookoutClock::Rounds { since, ended } => {
                (back(since), ended.and_then(|l| back(since + l)))
            }
        };
        if seen_at.is_none_or(|d| d > range) {
            return None;
        }
        let first = match look {
            LookoutClock::Rounds { ended: None, .. } => false,
            _ => before.is_none_or(|d| d > range),
        };
        let (closest, time) = closest_approach(rel, vel);
        Some(WakeSighting {
            torpedo: t,
            position: b.position,
            heading: b.heading,
            distance,
            closest,
            time_to_closest: time,
            threat: time > 0.0 && closest <= half + THREAT_MARGIN,
            first,
        })
    })
}

/// Whether `torpedo` still runs and closes on `observer` (faster than [`CLOSING_MIN`]): a
/// dodge of it lasts while it does and ends once it has passed or stopped. No sighting draw:
/// a torpedo already seen is seen again at once.
pub(crate) fn still_closing(state: &SimState, observer: UnitId, torpedo: UnitId) -> bool {
    let (Some(o), Some(t)) = (
        state.units.get(observer.index()),
        state.units.get(torpedo.index()),
    ) else {
        return false;
    };
    if !o.alive || !t.alive || t.kind != UnitKind::Torpedo || state.weapons.run(torpedo).is_none() {
        return false;
    }
    let (own, b) = (
        state.bodies[observer.index()],
        state.bodies[torpedo.index()],
    );
    let rel = plane(b.position) - plane(own.position);
    let distance = rel.length();
    let vel = direction(b.heading) * b.speed - direction(own.heading) * own.speed;
    distance > 1e-6 && -rel.dot(vel) / distance > CLOSING_MIN
}

/// When an observer's lookouts look for torpedoes (twoteam/ai_escorts_spec_two_team.md
/// 2.1 (A): an enemy ship checks for torpedoes only at its detection rounds).
#[derive(Debug, Clone, Copy, PartialEq)]
enum LookoutClock {
    /// Every tick: the player's side, and a unit whose round clock has not started.
    EveryTick,
    /// At rounds: `since` seconds have passed since the latest round; `ended` is the
    /// length (s) of the round before it when that round is this tick (`None` between
    /// rounds).
    Rounds { since: f64, ended: Option<f64> },
}

/// The lookout clock of `observer` ([`LookoutClock`]).
fn lookout_clock(state: &SimState, observer: UnitId) -> LookoutClock {
    let rounds = &state.sensors.rounds;
    let player = state.units.get(observer.index()).is_none_or(|u| u.player);
    match rounds.latest(observer) {
        Some(at) if !player => LookoutClock::Rounds {
            since: state.tick.0.saturating_sub(at.0) as f64 * crate::time::DT,
            ended: rounds.round(observer, state.tick),
        },
        _ => LookoutClock::EveryTick,
    }
}

/// Whether lookouts can see torpedo `t` at all: only the `T_I` family
/// (`TorpedoFamily::visible_track`; twoteam/ai_escorts_spec_two_team.md 6.2 (A)).
fn visible_track(state: &SimState, t: UnitId) -> bool {
    match &state.class_of(t).params {
        crate::state::ClassParams::Torpedo(p) => p.family().visible_track(),
        _ => false,
    }
}

/// The rudder side that turns a ship away from a torpedo it sees
/// (twoteam/ai_escorts_spec_two_team.md 6.3 (A): "hard over the other way"): −1 (port)
/// when the torpedo lies to starboard of the bow, +1 (starboard) when it lies to port.
/// `heading` the ship's, `bearing` from the ship to the torpedo (compass radians).
pub fn dodge_side(heading: f64, bearing: f64) -> f64 {
    if opensh_core::angle::wrap_pi(bearing - heading) >= 0.0 {
        -1.0
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    #[test]
    fn closest_approach_of_a_crossing_track() {
        // 1000 m west, running east at 20 m/s: passes through the origin in 50 s.
        let (d, t) = closest_approach(DVec2::new(-1000.0, 0.0), DVec2::new(20.0, 0.0));
        assert!(d < 1e-9 && (t - 50.0).abs() < 1e-9);
        // Running away: closest now.
        let (d, t) = closest_approach(DVec2::new(-1000.0, 0.0), DVec2::new(-20.0, 0.0));
        assert!((d - 1000.0).abs() < 1e-9 && t == 0.0);
    }

    #[test]
    fn noticed_sooner_the_closer_and_slower_at_night_and_in_a_sea() {
        // 6.2 (A): about 15 s at 300 m in clear daylight and a calm sea.
        let day = SensorEnvironment {
            sea_state: 0.0,
            ..SensorEnvironment::default()
        };
        assert!((1.0 / notice_rate(&day, 300.0, 1.0) - 15.0).abs() < 1e-9);
        assert!(notice_rate(&day, 100.0, 1.0) > notice_rate(&day, 300.0, 1.0));
        // Beyond the capped visibility nothing; alert (holding contacts) in 0.4 of the
        // time; dark very slowly.
        assert_eq!(notice_rate(&day, 650.0, 1.0), 0.0);
        assert!(
            (1.0 / notice_rate(&day, 300.0, 1.0 / ALERT_TIME) - 15.0 * ALERT_TIME).abs() < 1e-9
        );
        let night = SensorEnvironment {
            daylight: 0.1,
            ..day
        };
        assert!(notice_rate(&night, 300.0, 1.0) < 0.15 * notice_rate(&day, 300.0, 1.0));
        // The first-sighting distance: within the visibility (fog caps it, at least 10 m),
        // shorter for a later draw, in a sea and at night; no shortest distance.
        let v = 40.0 * crate::physics::KNOT;
        let d = sight_distance(&day, v, 1.0, 1.0);
        assert!(d < VIS_MAX && d > 0.0, "{d}");
        assert!(sight_distance(&day, v, 1.0, 2.0) < d);
        let rough = SensorEnvironment {
            sea_state: 4.0,
            ..day
        };
        assert!(sight_distance(&rough, v, 1.0, 1.0) < d);
        assert!(sight_distance(&night, v, 1.0, 1.0) < d);
        let fog = SensorEnvironment {
            visibility: 5.0,
            ..day
        };
        assert!(sight_distance(&fog, v, 1.0, 0.0) <= VIS_MIN + 1e-9);
    }

    #[test]
    fn the_sea_doubles_the_time_at_fifteen_metres_a_second() {
        // The drawn sea at 15 m/s of wind (H_s 5 m, a mean rise or fall of about 1 m)
        // through its sea state: the time × about 2 (1 + the sea figure in metres), not
        // × 7.5 (1 + sea state).
        let hs = opensh_ocean::spectrum::observed_hs(15.0);
        let env = SensorEnvironment {
            sea_state: crate::sea::douglas_sea_state(hs),
            ..SensorEnvironment::default()
        };
        let f = sea_factor(&env);
        assert!((f - 2.0).abs() < 0.01, "{f}");
        let calm = SensorEnvironment {
            sea_state: 0.0,
            ..env
        };
        assert_eq!(sea_factor(&calm), 1.0);
        assert!((notice_rate(&calm, 300.0, 1.0) / notice_rate(&env, 300.0, 1.0) - f).abs() < 1e-9);
    }

    #[test]
    fn dodging_turns_away_from_the_torpedo() {
        // Heading north, a torpedo to starboard (east): rudder to port.
        assert_eq!(dodge_side(0.0, FRAC_PI_2), -1.0);
        // Heading south, a torpedo to the east (to port): rudder to starboard.
        assert_eq!(dodge_side(PI, FRAC_PI_2), 1.0);
    }
}
