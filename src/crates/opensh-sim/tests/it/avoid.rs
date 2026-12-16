//! AI collision avoidance (`avoid`): a 15-ship convoy with 4 weaving escorts runs 2 hours,
//! including a 40° turn, without a collision.

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint, ZigLeg, ZigZag};
use opensh_sim::asw;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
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
