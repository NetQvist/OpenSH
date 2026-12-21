//! AI collision avoidance (`avoid`): a 15-ship convoy with 4 weaving escorts runs 2 hours,
//! including a 40° turn, without a collision; coast routing on synthetic sea floors (a
//! peninsula, an island, a lagoon, a narrow inlet): an AI ship reaches or gives up her
//! waypoint, never stops for good, never shuttles ahead and astern (nor back into an inlet
//! she backed out of), never grounds; a route ending on land ends stopped at its shore.

use std::sync::Arc;

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint, ZigLeg, ZigZag};
use opensh_sim::asw;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::seabed::SeabedSource;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step};

const HP: f64 = 745.7;

fn cargo() -> UnitClass {
    UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            unit_type: 102,
            hull: HullDims {
                length: 140.0,
                beam: 19.0,
                draught: 8.5,
            },
            mass: 14_225.0e3,
            propulsion: Propulsion {
                max_speed: 16.5 * KNOT,
                power: 10_000.0 * HP,
                rpm: 100.0,
            },
            ..ShipParams::default()
        }),
    }
}

/// The convoy's path from its reference point: north 12 km, 40° to starboard 15 km, north.
fn path(offset: DVec3) -> Vec<DVec3> {
    let turn = 40f64.to_radians();
    let a = DVec3::new(0.0, 0.0, -12_000.0);
    let b = a + DVec3::new(turn.sin(), 0.0, -turn.cos()) * 15_000.0;
    let c = b + DVec3::new(0.0, 0.0, -30_000.0);
    [a, b, c].into_iter().map(|p| p + offset).collect()
}

#[test]
#[ignore = "slow: two simulated hours of 22 ships"]
fn stress_avoid_convoy_with_weaving_escorts_runs_two_hours_without_collision() {
    let mut state = SimState::new(11);
    let merchant = state.add_class(cargo());
    let escort = state.add_class(asw::stand_in_escort_class());
    let speed = 9.0 * KNOT;
    let mut ships = Vec::new();
    let spawn = |state: &mut SimState, class, offset: DVec3, speed: f64, zig: Option<ZigZag>| {
        let id = state.spawn(
            "u",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: offset,
                speed,
                ..Body::default()
            },
        );
        let mut route = Route::new(
            path(offset)
                .into_iter()
                .map(|p| Waypoint::new(p, speed))
                .collect(),
            speed,
        );
        route.zigzag = zig;
        state.ai.set_route(id, route);
        id
    };
    for col in 0..5 {
        for row in 0..3 {
            let offset = DVec3::new((col as f64 - 2.0) * 900.0, 0.0, row as f64 * 550.0);
            ships.push(spawn(&mut state, merchant, offset, speed, None));
        }
    }
    // Escorts weave 60° either side every 5 minutes at 16 kt: ahead, both flanks, astern.
    let weave = |first: f64| ZigZag {
        legs: vec![
            ZigLeg {
                offset: first.to_radians(),
                seconds: 300.0,
            },
            ZigLeg {
                offset: -first.to_radians(),
                seconds: 300.0,
            },
        ],
    };
    for (x, z, first) in [
        (0.0, -1500.0, 60.0),
        (-3000.0, 500.0, 60.0),
        (3000.0, 500.0, -60.0),
        (0.0, 2500.0, 60.0),
    ] {
        ships.push(spawn(
            &mut state,
            escort,
            DVec3::new(x, 0.0, z),
            16.0 * KNOT,
            Some(weave(first)),
        ));
    }
    let mut events = Vec::new();
    let mut closest = f64::INFINITY;
    let mut avoiding_ticks = 0u64;
    for t in 0..(2 * 3600 * 20) {
        step(&mut state, &[], &mut events);
        if t % 20 == 0 {
            for (k, a) in ships.iter().enumerate() {
                for b in &ships[k + 1..] {
                    let d = (state.bodies[a.index()].position - state.bodies[b.index()].position)
                        .length();
                    closest = closest.min(d);
                }
            }
        }
        avoiding_ticks += ships.iter().filter(|id| state.avoid.active(**id)).count() as u64;
    }
    let collisions: Vec<(UnitId, UnitId, f64)> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Collision { a, b, speed } => Some((a, b, speed)),
            _ => None,
        })
        .collect();
    let lead = state.bodies[ships[0].index()].position;
    println!(
        "convoy 2 h: {} collisions, closest centres {closest:.0} m, avoiding {:.1} unit-min, \
         lead ship at ({:.0}, {:.0})",
        collisions.len(),
        avoiding_ticks as f64 / 20.0 / 60.0,
        lead.x,
        lead.z
    );
    assert!(collisions.is_empty(), "{collisions:?}");
    // The convoy made way along its path (about 33 km in 2 h at 9 kt).
    assert!(lead.z < -25_000.0, "{lead}");
}

/// A destroyer-sized hull (the stand-in hull at Hunt-class length and speed).
fn destroyer() -> UnitClass {
    let mut class = asw::stand_in_escort_class();
    if let ClassParams::Ship(p) = &mut class.params {
        p.hull.length = 85.3;
        p.hull.beam = 10.2;
        p.mass = 1050.0e3;
        p.propulsion.max_speed = 27.0 * KNOT;
        p.propulsion.power = 19_000.0 * HP;
    }
    class
}

/// Two escorts close together both turn for a new datum 2 km off (the soak's stock 1943
/// hunt): one sprinting from 9 kt, swinging across the other's bow, the other turning the
/// same way at listening speed. They must not collide. Returns the closest centres (m) and
/// the collisions.
fn two_escorts_turn(gap: DVec3, a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> (f64, usize) {
    let mut state = SimState::new(3);
    let class = state.add_class(destroyer());
    let spawn =
        |state: &mut SimState, at: DVec3, (heading, speed, course, want): (f64, f64, f64, f64)| {
            let id = state.spawn(
                "escort",
                UnitKind::Ship,
                Side::Allies,
                class,
                false,
                Body {
                    position: at,
                    heading: heading.to_radians(),
                    speed,
                    ..Body::default()
                },
            );
            let c = course.to_radians();
            let far = at + DVec3::new(c.sin(), 0.0, -c.cos()) * 30_000.0;
            state
                .ai
                .set_route(id, Route::new(vec![Waypoint::new(far, want)], want));
            id
        };
    let first = spawn(&mut state, DVec3::ZERO, a);
    let second = spawn(&mut state, gap, b);
    let mut events = Vec::new();
    let mut closest = f64::INFINITY;
    for _ in 0..20 * 180 {
        step(&mut state, &[], &mut events);
        let d = state.bodies[first.index()].position - state.bodies[second.index()].position;
        closest = closest.min(d.with_y(0.0).length());
    }
    let hits = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::Collision { .. }))
        .count();
    (closest, hits)
}

#[test]
fn escorts_turning_together_keep_clear() {
    // As in the soak: 390 m apart, the sprinter heading 8° at 9 kt for 252° at 27 kt, the
    // other heading 48° at 15 kt for 238° at 5 kt; and variations of the gap.
    let mut worst = f64::INFINITY;
    for (gx, gz) in [
        (-381.0, -99.0),
        (-300.0, 0.0),
        (-250.0, -150.0),
        (-450.0, 50.0),
        (-200.0, 100.0),
    ] {
        let (closest, hits) = two_escorts_turn(
            DVec3::new(gx, 0.0, gz),
            (8.0, 4.6, 252.0, 14.0),
            (48.0, 7.6, 238.0, 2.64),
        );
        println!("gap ({gx}, {gz}): closest {closest:.0} m, {hits} collisions");
        assert_eq!(hits, 0, "gap ({gx}, {gz})");
        worst = worst.min(closest);
    }
    println!("closest of all {worst:.0} m");
}

/// A synthetic sea floor: `depth(x, z)` in metres (negative: land).
#[derive(Debug, Clone, Copy)]
struct Chart(fn(f64, f64) -> f64);

impl SeabedSource for Chart {
    fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
        Some((self.0)(x, z))
    }
}

/// The floor `d` metres out from the shore (negative: inland): 10 m above the sea on land,
/// sloping down 1 in 5 to 60 m, so the cargo ship's 8.5 m keel (plus the shoal margin's
/// metre) needs about 100 m off the shore.
fn shore(d: f64) -> f64 {
    if d <= 0.0 {
        -10.0
    } else {
        (-10.0 + 0.2 * d).min(60.0)
    }
}

/// A peninsula from the west: land x < 1500 m, −3000 < z < −2000 m.
fn peninsula(x: f64, z: f64) -> f64 {
    let dx = (x - 1500.0).max(0.0);
    let dz = (-3000.0 - z).max(z + 2000.0).max(0.0);
    shore(dx.hypot(dz))
}

/// An island of 1 km radius round (0, −3000).
fn island(x: f64, z: f64) -> f64 {
    shore(x.hypot(z + 3000.0) - 1000.0)
}

/// A ring of land from 800 to 1300 m round (0, −6000), deep water inside.
fn lagoon(x: f64, z: f64) -> f64 {
    let r = x.hypot(z + 6000.0);
    shore((800.0 - r).max(r - 1300.0))
}

/// The open sea south of z = 0 and an inlet 500 m wide running 2.5 km north into the land.
fn inlet(x: f64, z: f64) -> f64 {
    let in_inlet = x.abs() < 250.0 && z > -2500.0;
    let d = if z > 0.0 || in_inlet {
        // Out from the nearest shore of the water.
        let sea = if z > 0.0 { z } else { 0.0 };
        let channel = if in_inlet {
            (250.0 - x.abs()).min(z + 2500.0)
        } else {
            0.0
        };
        let open = if z > 0.0 && x.abs() >= 250.0 {
            z
        } else {
            f64::INFINITY
        };
        sea.max(channel).min(open)
    } else {
        // Inland: minus the distance to the water.
        let to_sea = -z;
        let to_channel = (x.abs() - 250.0).max(0.0).hypot((-2500.0 - z).max(0.0));
        -to_sea.min(to_channel)
    };
    shore(d)
}

/// What a coast run saw.
#[derive(Debug, Default)]
struct CoastRun {
    /// Waypoints reached, and the index steered for at the end.
    reached: u32,
    next: usize,
    /// Seconds into the run the helmsman first steered past waypoint 0.
    passed_first: Option<f64>,
    /// The longest time she lay stopped (s).
    longest_stop: f64,
    /// Changes between going ahead and going astern.
    reversals: u32,
    /// The shallowest water under her midships (m) and the floor contacts.
    shallowest: f64,
    contacts: usize,
    /// Seconds she backed off astern.
    astern: f64,
    /// Her route has ended, and her speed at the end (m/s).
    finished: bool,
    end_speed: f64,
}

/// The cargo ship spawned at `at` heading `heading`° at `speed` m/s on `chart`, sailing the
/// `waypoints` at 10 kt, run for `minutes`.
fn coast_run(
    chart: fn(f64, f64) -> f64,
    at: DVec3,
    heading: f64,
    speed: f64,
    waypoints: &[DVec3],
    minutes: f64,
) -> CoastRun {
    let mut state = SimState::new(5);
    let class = state.add_class(cargo());
    let id = state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body {
            position: at,
            heading: heading.to_radians(),
            speed,
            ..Body::default()
        },
    );
    state.set_seabed(Some(Arc::new(Chart(chart))));
    let leg = 10.0 * KNOT;
    state.ai.set_route(
        id,
        Route::new(
            waypoints.iter().map(|&p| Waypoint::new(p, leg)).collect(),
            leg,
        ),
    );
    let mut run = CoastRun {
        shallowest: f64::INFINITY,
        ..CoastRun::default()
    };
    let mut events = Vec::new();
    let (mut stopped, mut going) = (0.0, 0.0f64);
    let ticks = (minutes * 60.0 * 20.0) as u64;
    for t in 0..ticks {
        step(&mut state, &[], &mut events);
        let b = state.bodies[id.index()];
        let h = state.ai.helmsman(id).expect("her helmsman");
        if run.passed_first.is_none() && (h.next > 0 || h.finished) {
            run.passed_first = Some(t as f64 / 20.0);
        }
        if b.speed.abs() < 0.3 {
            stopped += 0.05;
            run.longest_stop = run.longest_stop.max(stopped);
        } else {
            stopped = 0.0;
            let dir = b.speed.signum();
            if going != 0.0 && dir != going {
                run.reversals += 1;
            }
            going = dir;
        }
        if state.avoid.backing(id) {
            run.astern += 0.05;
        }
        run.shallowest = run.shallowest.min(chart(b.position.x, b.position.z));
    }
    let h = state.ai.helmsman(id).unwrap();
    run.reached = h.reached;
    run.next = h.next;
    run.finished = h.finished;
    run.end_speed = state.bodies[id.index()].speed;
    run.contacts = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::SeabedContact { unit, .. } if unit == id))
        .count();
    let b = state.bodies[id.index()];
    println!(
        "{run:?}, at ({:.0}, {:.0}) {:.2} m/s, damage {:.3}",
        b.position.x,
        b.position.z,
        b.speed,
        state.damage.integrity(id)
    );
    assert_eq!(state.damage.integrity(id), 1.0);
    run
}

/// Never stopped for good, never shuttling, never aground.
fn assert_kept_going(run: &CoastRun) {
    assert_eq!(run.contacts, 0, "{run:?}");
    assert!(run.shallowest > 9.0, "{run:?}");
    assert!(run.longest_stop < 240.0, "{run:?}");
    assert!(run.reversals <= 2, "{run:?}");
}

/// A peninsula between the ship and her waypoint 8 km north: she rounds its tip and
/// reaches the waypoint.
#[test]
fn coast_a_ship_rounds_a_peninsula_to_her_waypoint() {
    let run = coast_run(
        peninsula,
        DVec3::ZERO,
        0.0,
        10.0 * KNOT,
        &[DVec3::new(0.0, 0.0, -8000.0)],
        60.0,
    );
    assert_kept_going(&run);
    assert_eq!(run.reached, 1, "{run:?}");
}

/// A waypoint on an island: once the shore blocks her she takes the next waypoint at once
/// (well before the progress timer) and reaches it round the island.
#[test]
fn coast_a_waypoint_on_land_is_given_up() {
    let run = coast_run(
        island,
        DVec3::ZERO,
        0.0,
        10.0 * KNOT,
        &[DVec3::new(0.0, 0.0, -3000.0), DVec3::new(0.0, 0.0, -9000.0)],
        50.0,
    );
    assert_kept_going(&run);
    let passed = run.passed_first.expect("waypoint 0 given up");
    assert!(
        passed < opensh_sim::ai::COAST_PROGRESS_TIME / 2.0,
        "{run:?}"
    );
    assert_eq!((run.reached, run.next), (1, 2), "{run:?}");
}

/// A route that holds its course at its end, its last waypoint on an island: given up once
/// the shore blocks her, the route ends there and she stops, rather than hold the course
/// into the land and run along the shore for good.
#[test]
fn coast_a_held_route_ending_on_land_ends_stopped() {
    let run = coast_run(
        island,
        DVec3::ZERO,
        0.0,
        10.0 * KNOT,
        &[DVec3::new(0.0, 0.0, -3000.0)],
        30.0,
    );
    assert_eq!(run.contacts, 0, "{run:?}");
    assert!(run.shallowest > 9.0, "{run:?}");
    assert!(run.finished, "{run:?}");
    assert!(run.end_speed.abs() < 0.3, "{run:?}");
}

/// A waypoint in a lagoon closed by a ring of land: she follows the ring, comes no nearer
/// and gives the waypoint up after the progress timer, then reaches the next one.
#[test]
fn coast_a_waypoint_past_closed_water_is_given_up_after_the_timer() {
    let run = coast_run(
        lagoon,
        DVec3::ZERO,
        0.0,
        10.0 * KNOT,
        &[
            DVec3::new(0.0, 0.0, -6000.0),
            DVec3::new(0.0, 0.0, -12_000.0),
        ],
        70.0,
    );
    assert_kept_going(&run);
    let passed = run.passed_first.expect("waypoint 0 given up");
    assert!(passed >= opensh_sim::ai::COAST_PROGRESS_TIME, "{run:?}");
    assert_eq!((run.reached, run.next), (1, 2), "{run:?}");
}

/// A ship stopped at the head of an inlet too narrow to turn in, her waypoint out at sea
/// astern (the first one, inland, given up): she backs out of the inlet astern, then turns
/// and reaches it, rather than stop for good.
#[test]
fn coast_a_ship_backs_out_of_an_inlet_too_narrow_to_turn_in() {
    let run = coast_run(
        inlet,
        DVec3::new(0.0, 0.0, -2000.0),
        0.0,
        0.0,
        &[DVec3::new(0.0, 0.0, -8000.0), DVec3::new(0.0, 0.0, 6000.0)],
        80.0,
    );
    assert_kept_going(&run);
    assert!(run.astern > 60.0, "{run:?}");
    assert_eq!(run.reached, 1, "{run:?}");
}

/// The inlet's land a band 3 km wide (−3000 < z < 0), with the open sea beyond it too.
fn isthmus(x: f64, z: f64) -> f64 {
    inlet(x, z).max(shore(-3000.0 - z))
}

/// Bound at 10 kt up the inlet for a waypoint beyond the land, she runs in until her turn no
/// longer fits, backs out, and then keeps out of it (no going back in, though the way up
/// it looks clear again from its mouth); the waypoint she comes no nearer is given up, and
/// she turns about and reaches the next one out at sea.
#[test]
fn coast_a_ship_keeps_out_of_an_inlet_she_backed_out_of() {
    let run = coast_run(
        isthmus,
        DVec3::new(0.0, 0.0, 1500.0),
        0.0,
        10.0 * KNOT,
        &[DVec3::new(0.0, 0.0, -8000.0), DVec3::new(0.0, 0.0, 9000.0)],
        90.0,
    );
    assert_kept_going(&run);
    assert!(run.astern > 60.0, "{run:?}");
    assert_eq!((run.reached, run.next), (1, 2), "{run:?}");
}
