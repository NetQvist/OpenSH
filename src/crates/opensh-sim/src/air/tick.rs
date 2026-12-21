//! The aircraft's tick: carriers, take-off, radar rounds, sighting reports.

use super::*;

/// Runs every aircraft and the falling stores (after physics, before weapons).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let n = state.units.len();
    for i in 0..n {
        if !state.air.rows.get(i).is_some_and(|r| r.aircraft) {
            continue;
        }
        let id = UnitId(i as u32);
        if state.air.rows[i].mode == AirMode::Landed {
            continue;
        }
        if state.air.rows[i].mode == AirMode::Down {
            fall(state, id, events);
            continue;
        }
        if !state.units[i].alive {
            continue;
        }
        follow_carrier(state, i);
        if !state.air.rows[i].started {
            start(state, id);
        }
        radar_sweep(state, id);
        if (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            think(state, id, events);
        }
        if state.air.rows[i].mode == AirMode::Landed {
            continue;
        }
        let goal = goal(state, id, events);
        let p = state.air.rows[i].params.clone().expect("aircraft row");
        let attacking = state.air.rows[i].mode == AirMode::Attack;
        let breaking_away = attacking && state.air.rows[i].phase == AttackPhase::Breakaway;
        // An attack dive (not a level bomber) may sink as fast as it flies: the line to the
        // aim point below the target is steep at first.
        let diving = attacking && !breaking_away && !p.level_bomber;
        // Measured to where the aircraft takes the target to be (a dived boat's reckoned
        // datum), the point the goal steers at, so the dive starts as far out of that point
        // as `think::goal` begins it.
        let (tp, tv) = target_track(state, id);
        let target_at = state.air.rows[i]
            .target
            .map(|_| horizontal(tp - state.bodies[i].position));
        let dive_start = think::dive_start_on(state, id, &p, tp, tv);
        // The floor acts on the aircraft, never on the aim point
        // (`documentation/rendering/forests.md`): while it attacks the larger of 50 m and
        // `min_height`, once it has left the attack (its last store gone) `min_height` alone.
        let floor = if attacking {
            p.min_height.max(super::ATTACK_HEIGHT_FLOOR)
        } else {
            p.min_height
        };
        let body = &mut state.bodies[i];
        let before = body.position;
        let mut climb = if breaking_away {
            (body.speed * PULL_OUT_ANGLE.tan()).max(flight::CLIMB_RATE)
        } else {
            flight::CLIMB_RATE
        };
        // Within half the reach the dive steers with the elevator, looking at the target
        // (at most 3 km ahead); an aircraft still in a steep dive (its last store
        // gone) keeps steering with it until it has pulled out.
        let in_dive = body.vertical_speed < -flight::DESCENT_RATE;
        let sink = if diving || in_dive {
            body.speed.max(flight::DESCENT_RATE)
        } else {
            flight::DESCENT_RATE
        };
        let steering = (diving && target_at.is_some_and(|d| d <= dive_start)) || in_dive;
        let mut look = target_at.unwrap_or(flight::DIVE_LOOK_MAX);
        let mut goal = goal;
        // The pull-up: when its height less twice its sink rate falls below
        // 1.1 x the floor it climbs to the floor, unless the aim lies higher; below 0.9 x
        // the floor its look-ahead is capped, 100 m there growing to 1 km at sea level.
        let ahead = body.position.y - 2.0 * (-body.vertical_speed).max(0.0);
        if ahead < PULL_UP_SHARE * floor {
            goal.height = goal.height.max(floor);
            let low = LOOK_CAP_SHARE * floor;
            if body.position.y < low && low > 0.0 {
                let share = (body.position.y / low).clamp(0.0, 1.0);
                look = look.min(LOOK_CAP_SEA - (LOOK_CAP_SEA - LOOK_CAP_LOW) * share);
            }
            // Climbs are weakened when slow: scaled down below 75 % of top speed, none at
            // 45 % or less.
            climb *= climb_share(body.speed, p.max_speed);
        }
        let elevator = &mut state.air.rows[i].elevator;
        if !steering {
            *elevator = 0.0;
        }
        let dive = steering.then_some((look, elevator));
        let body = &mut state.bodies[i];
        flight::fly_with(
            body,
            &goal,
            (p.min_speed, p.max_speed),
            (climb, sink),
            dive,
            DT,
        );
        let flown = (body.position - before).length();
        let burn = (body.speed / p.cruise_speed.max(1.0)).powi(2).max(1.0);
        let r = &mut state.air.rows[i];
        r.fuel -= flown * burn;
        if r.mode == AirMode::Attack && r.phase == AttackPhase::Run {
            release(state, id, events);
        }
        // Flown into the sea.
        let body = &state.bodies[i];
        if body.position.y < parts::CRASH_HEIGHT
            && body.vertical_speed < 0.0
            && state.air.rows[i].mode != AirMode::Landed
        {
            bring_down(state, id, None, events);
            continue;
        }
        if state.air.rows[i].fuel <= 0.0 {
            land(state, id, events, true);
        }
    }
    drop_stores(state, events);
    homing::update(state, events);
    torpedo::update(state, events);
}

/// The pull-up starts when the height two seconds ahead at the present sink rate falls below
/// this share of the floor (`documentation/open-values/escorts-aircraft.md`; 1.1).
pub const PULL_UP_SHARE: f64 = 1.1;
/// Below this share of the floor the look-ahead is capped (`documentation/simulation/aircraft.md`;
/// 0.9).
pub const LOOK_CAP_SHARE: f64 = 0.9;
/// The capped look-ahead just below [`LOOK_CAP_SHARE`] of the floor (m; 100 m) ...
pub const LOOK_CAP_LOW: f64 = 100.0;
/// ... growing in a straight line to this at sea level (m; 1 km).
pub const LOOK_CAP_SEA: f64 = 1000.0;
/// A climb is scaled down below this share of the top speed
/// (`documentation/open-values/escorts-aircraft.md`; 75 %) ...
pub const CLIMB_FULL_SPEED: f64 = 0.75;
/// ... and none is made at this share or less (`documentation/open-values/escorts-aircraft.md`; 45
/// %).
pub const CLIMB_NONE_SPEED: f64 = 0.45;

/// The share (0..1) of its climb an aircraft at `speed` with top speed `max_speed` makes
/// (`documentation/simulation/aircraft.md`; the straight line between the two shares is *ours*).
pub fn climb_share(speed: f64, max_speed: f64) -> f64 {
    let v = speed / max_speed.max(1.0);
    ((v - CLIMB_NONE_SPEED) / (CLIMB_FULL_SPEED - CLIMB_NONE_SPEED)).clamp(0.0, 1.0)
}

/// A carrier's aircraft: its base is where the carrier is now (kept where she was last
/// afloat once she is gone).
pub(super) fn follow_carrier(state: &mut SimState, i: usize) {
    let Some(c) = state.air.rows[i].carrier.map(|c| c as usize) else {
        return;
    };
    if state.units.get(c).is_some_and(|u| u.alive && !u.removed) {
        let p = state.bodies[c].position;
        state.air.rows[i].base = Some(DVec3::new(p.x, 0.0, p.z));
    }
}

/// Base and fuel at the first tick.
pub(super) fn start(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let body = state.bodies[i];
    let side = state.units[i].side;
    let p = state.air.rows[i].params.clone().expect("aircraft row");
    let full = 2.0 * p.radius;
    let base = state.air.rows[i].base.or_else(|| {
        state
            .air
            .bases
            .iter()
            .filter(|(s, _)| *s == side)
            .map(|(_, b)| *b)
            .min_by(|a, b| {
                a.distance(body.position)
                    .total_cmp(&b.distance(body.position))
            })
    });
    let base = base.unwrap_or_else(|| {
        let back = -body.forward() * UNKNOWN_BASE_SHARE * p.radius;
        DVec3::new(body.position.x + back.x, 0.0, body.position.z + back.z)
    });
    let r = &mut state.air.rows[i];
    r.base = Some(base);
    let out = horizontal(base - body.position);
    r.fuel = (full - out).max(0.2 * full);
    r.started = true;
    if state.bodies[i].speed <= 0.0 {
        state.bodies[i].speed = r.speed;
    }
}

/// The aircraft's radar at its detection rounds (`sensors::detect::Rounds`): the enemy's
/// radar rule (`sensors::radar::enemy_rate`) on every hostile boat or ship showing a seen
/// area inside the set's band, from the aircraft's height as the aerial (the weather's
/// clutter at that height), within the set's `MaxRange` and beyond its `MinSurface`, with no
/// radar horizon. A round's chance is `1 − e^(−rate·L)`, ×200 on a contact the radar already
/// holds (at least 50 a second) or its eyes hold (`sensors::detect::look_chance`); a contact
/// not caught again is kept the 3 s grace after its last detection
/// (`sensors::detect::CONTACT_GRACE`), then dropped.
pub(super) fn radar_sweep(state: &mut SimState, id: UnitId) {
    use crate::sensors::detect::{self, CONTACT_GRACE, Known};
    let i = id.index();
    let tick = state.tick;
    // A contact not caught again within the grace is dropped, between rounds too.
    state.air.rows[i]
        .radar_tracks
        .retain(|k| tick.0.saturating_sub(k.last_seen.0) as f64 * DT < CONTACT_GRACE);
    // Between rounds nothing more (and no copy of the set every tick).
    let Some(round) = state.sensors.rounds.round(id, tick) else {
        return;
    };
    let Some(set) = state.air.rows[i].radar.clone() else {
        return;
    };
    let me = state.bodies[i].position;
    let side = state.units[i].side;
    let aerial = me.y.max(1.0);
    let family = state.sensors.radar.family;
    // The weather's clutter at the aircraft (`sensors::clutter`) and the sea under it.
    let clutter = crate::sensors::clutter::at_unit(state, id, me);
    let band = crate::sensors::warning::Band::of_enemy_set(&set);
    let sea = crate::weather::local_sea::unit_sea_state(state, id)
        .unwrap_or(state.sensors.environment.sea_state);
    let waves = detect::wave_figure_of(sea);
    let low = crate::sensors::radar::enemy_band_low(state, &set);
    let mut scratch = std::mem::take(&mut state.scratch.air);
    let seen = &mut scratch.seen;
    seen.clear();
    for t in state.live_ids() {
        let info = &state.units[t.index()];
        if !info.alive
            || !matches!(info.kind, UnitKind::Submarine | UnitKind::Ship)
            || !hostile(side, info.side)
        {
            continue;
        }
        let Some(area) = crate::sensors::radar::enemy_echo(state, t, me, low) else {
            continue;
        };
        let range = horizontal(state.bodies[t.index()].position - me);
        let look = crate::sensors::radar::EnemyRadarLook {
            range,
            area: clutter.through(band, area, range, aerial),
            waves,
            clutter: clutter.range_factor(band),
        };
        let rate = crate::sensors::radar::enemy_rate(&family, &set, &look);
        if rate > 0.0 {
            seen.push((t, rate, state.sensors.holds(id, t)));
        }
    }
    let seed = state.seed;
    let row = &mut state.air.rows[i];
    for &(t, rate, eyes) in seen.iter() {
        let known = if row.radar_tracks.iter().any(|k| k.target == t) {
            Known::Own
        } else if eyes {
            Known::Helped
        } else {
            Known::No
        };
        let chance = detect::look_chance(rate, known, Some(round));
        let draw = detect::draw(seed, tick, id, t, detect::RADAR);
        if draw.partial_cmp(&chance) != Some(std::cmp::Ordering::Less) {
            continue;
        }
        match row.radar_tracks.iter_mut().find(|k| k.target == t) {
            Some(k) => k.last_seen = tick,
            None => row.radar_tracks.push(RadarTrack {
                target: t,
                last_seen: tick,
            }),
        }
    }
    state.scratch.air = scratch;
}

/// Whether the aircraft has its target in sight or on radar now.
pub(super) fn holds(state: &SimState, id: UnitId, target: UnitId) -> bool {
    state.sensors.holds(id, target) || state.air.radar_holds(id, target)
}

/// An aircraft holding hostile submarines (surfaced or at periscope depth: what it can
/// see) passes the nearest to its side's escorts within [`SPOT_CALL_RANGE`]: those on
/// patrol run to it (`asw::escort::report_sighting`). Its own attack goes on as before.
pub(super) fn report_boats(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let me = state.bodies[i].position;
    let side = state.units[i].side;
    let nearest = state
        .ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Submarine && hostile(side, u.side)
        })
        .filter(|&t| holds(state, id, t))
        .map(|t| {
            (
                state.bodies[t.index()].position,
                horizontal(state.bodies[t.index()].position - me),
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((at, _)) = nearest {
        crate::asw::escort::report_sighting(state, side, at, SPOT_CALL_RANGE);
    }
}

/// Sends `AircraftAttacking` for the current attack once the boat could know of it: its
/// crew holds the aircraft by eye (or any sensor of `sensors`), or `observable` (stores
/// falling). Before that the attack runs unannounced.
pub(super) fn announce(
    state: &mut SimState,
    id: UnitId,
    target: UnitId,
    observable: bool,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    if state.air.rows[i].announced || !(observable || state.sensors.holds(target, id)) {
        return;
    }
    state.air.rows[i].announced = true;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AircraftAttacking {
            aircraft: id,
            target,
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
    use crate::sensors::radar::{EnemyRadarLook, enemy_echo, enemy_rate};

    /// A surfaced boat (Axis) at the origin and a patrol aircraft (Allies) `range` m north
    /// at 300 m with an ASV set of 12 km and 0.3 m².
    fn world(seed: u64, range: f64) -> (SimState, UnitId, UnitId) {
        let mut state = SimState::new(seed);
        let boat = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams {
                ship: ShipParams {
                    hull: HullDims {
                        length: 67.1,
                        beam: 6.2,
                        draught: 4.8,
                    },
                    mass: 761.0e3,
                    propulsion: Propulsion {
                        max_speed: 17.0 * KNOT,
                        ..Propulsion::default()
                    },
                    ..ShipParams::default()
                },
                submerged_mass: 865.0e3,
                ..SubmarineParams::default()
            }),
        });
        let plane = state.add_class(UnitClass {
            name: "plane".into(),
            model: String::new(),
            params: ClassParams::Aircraft(AircraftParams::stand_in_patrol()),
        });
        let b = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            Body::default(),
        );
        let p = state.spawn(
            "plane",
            UnitKind::Aircraft,
            Side::Allies,
            plane,
            false,
            Body {
                position: DVec3::new(0.0, 300.0, -range),
                heading: std::f64::consts::PI,
                speed: 60.0,
                ..Body::default()
            },
        );
        state.air.set_radar(
            p,
            Some(RadarSet {
                name: "ASVMarkIII".into(),
                max_range: 12_000.0,
                min_surface: 0.3,
            }),
        );
        (state, b, p)
    }

    /// One tick of the aircraft's radar alone: the rounds, then its look.
    fn tick(state: &mut SimState, plane: UnitId) {
        crate::sensors::begin_rounds(state);
        radar_sweep(state, plane);
        state.tick = state.tick.next();
    }

    #[test]
    fn a_surfaced_boat_is_gained_at_the_rules_rate_and_lost_after_the_grace() {
        let range = 10_000.0;
        // The rule's rate on her from the aircraft (no clutter, a calm sea).
        let (state, boat, plane) = world(0, range);
        let set = state.air.rows[plane.index()].radar.clone().unwrap();
        let from = state.bodies[plane.index()].position;
        let area = enemy_echo(&state, boat, from, 0.0).expect("a surfaced boat shows");
        let rate = enemy_rate(
            &state.sensors.radar.family,
            &set,
            &EnemyRadarLook {
                range,
                area,
                waves: crate::sensors::detect::wave_figure_of(state.sensors.environment.sea_state),
                clutter: 1.0,
            },
        );
        assert!(rate > 0.0 && rate < 1.0, "{rate}");
        // The mean time to the first detection over many seeds: 1 / rate, plus about half a
        // round (0.7–1.3 s) for the round that ends at the catch.
        let seeds = 400;
        let mut total = 0.0;
        for seed in 0..seeds {
            let (mut state, boat, plane) = world(seed, range);
            let mut t = None;
            for _ in 0..(600 * 20) {
                tick(&mut state, plane);
                if state.air.radar_holds(plane, boat) {
                    t = Some(state.tick.seconds());
                    break;
                }
            }
            total += t.expect("gained within ten minutes");
        }
        let mean = total / f64::from(seeds as u32);
        let expected = 1.0 / rate + 0.5;
        eprintln!("rate {rate:.4}/s: mean {mean:.1} s, expected {expected:.1} s");
        assert!(
            (mean / expected - 1.0).abs() < 0.15,
            "mean {mean:.1} s, expected {expected:.1} s"
        );
        // Held, she is renewed at every round (×200); dived deep she shows nothing, and the
        // contact goes 3 s after its last detection.
        let (mut state, boat, plane) = world(1, range);
        while !state.air.radar_holds(plane, boat) {
            tick(&mut state, plane);
        }
        for _ in 0..(30 * 20) {
            tick(&mut state, plane);
            assert!(state.air.radar_holds(plane, boat));
        }
        state.bodies[boat.index()].position.y = -60.0;
        let last = state.air.rows[plane.index()].radar_tracks[0].last_seen;
        let mut gone = None;
        for _ in 0..(10 * 20) {
            tick(&mut state, plane);
            if !state.air.radar_holds(plane, boat) {
                gone = Some((state.tick.0 - 1 - last.0) as f64 * DT);
                break;
            }
        }
        let gone = gone.expect("the contact is dropped");
        assert!((gone - 3.0).abs() < 1e-9, "{gone}");
    }

    #[test]
    fn no_radar_horizon_and_nothing_beyond_the_range_or_the_smallest_echo() {
        // 11.9 km at 300 m is beyond the old radar horizon to a 2.5 m hull (about 78 km is
        // not, but the boat at 11.9 km is well inside); beyond 12 km nothing.
        let (state, boat, plane) = world(0, 11_900.0);
        let set = state.air.rows[plane.index()].radar.clone().unwrap();
        let family = state.sensors.radar.family;
        let from = state.bodies[plane.index()].position;
        let area = enemy_echo(&state, boat, from, 0.0).unwrap();
        let look = |range: f64, area: f64| EnemyRadarLook {
            range,
            area,
            waves: 0.0,
            clutter: 1.0,
        };
        assert!(enemy_rate(&family, &set, &look(11_900.0, area)) > 0.0);
        assert_eq!(enemy_rate(&family, &set, &look(12_100.0, area)), 0.0);
        // At or below the set's smallest echo: no chance.
        assert_eq!(enemy_rate(&family, &set, &look(1000.0, 0.3)), 0.0);
        // Nearer is faster.
        assert!(
            enemy_rate(&family, &set, &look(2000.0, area))
                > enemy_rate(&family, &set, &look(8000.0, area))
        );
        // A deep boat shows nothing.
        let (mut state, boat, plane) = world(0, 5000.0);
        state.bodies[boat.index()].position.y = -60.0;
        let from = state.bodies[plane.index()].position;
        assert_eq!(enemy_echo(&state, boat, from, 0.0), None);
    }
}
