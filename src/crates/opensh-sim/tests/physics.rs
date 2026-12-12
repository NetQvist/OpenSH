//! Physics behaviour tests on synthetic classes built from the stock Type VIIC and a stock
//! cargo-ship's numbers (`notes/content/submarines.md`, `notes/formats/sim.md`).

use std::f64::consts::PI;

use opensh_sim::physics::{
    Depths, Endurance, HullDims, KNOT, NAUTICAL_MILE, Propulsion, ShipParams, SubmarineParams,
    model,
};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitId,
    UnitKind, step,
};

const HP: f64 = 745.7;

/// Stock Type VIIC: cfg 17.0 / 7.6 kt, 67.4 × 5.3 m; `.sim` 761 / 865 t, 3200 / 750 hp,
/// draught 4.8 m; `[Properties]` depths.
fn viic() -> SubmarineParams {
    SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.4,
                beam: 5.3,
                draught: 4.8,
            },
            mass: 761.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                rpm: 480.0,
            },
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            power: 750.0 * HP,
            rpm: 290.0,
        },
        submerged_mass: 865.0e3,
        depths: Depths {
            surface: 5.8,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 300.0,
            torpedo_launch: 20.0,
        },
        range_surfaced: Endurance {
            range: 6500.0 * NAUTICAL_MILE,
            speed: 12.0 * KNOT,
        },
        range_submerged: Endurance {
            range: 80.0 * NAUTICAL_MILE,
            speed: 4.0 * KNOT,
        },
        ..SubmarineParams::default()
    }
}

/// A stock-like C2 cargo ship: 16.5 kt, 140 × 19 m, 14 225 t, 10 000 hp.
fn cargo() -> ShipParams {
    ShipParams {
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
    }
}

fn world(params: ClassParams, kind: UnitKind, body: Body) -> (SimState, UnitId) {
    let mut s = SimState::new(7);
    let class = s.add_class(UnitClass {
        name: "test".into(),
        model: String::new(),
        params,
    });
    let id = s.spawn("u", kind, Side::Axis, class, true, body);
    (s, id)
}

fn sub_world(body: Body) -> (SimState, UnitId) {
    world(ClassParams::Submarine(viic()), UnitKind::Submarine, body)
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64) {
    let mut events = Vec::new();
    step(s, orders, &mut events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        step(s, &[], &mut events);
    }
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

#[test]
fn flank_reaches_data_speed_surfaced_and_submerged() {
    let (mut s, id) = sub_world(Body::default());
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        1200.0,
    );
    let v = s.bodies[id.index()].speed;
    assert!(
        (v / (17.0 * KNOT) - 1.0).abs() < 0.02,
        "surfaced {} kt",
        v / KNOT
    );

    run(&mut s, &[order(id, Command::Depth(50.0))], 1200.0);
    let b = s.bodies[id.index()];
    let v = b.speed;
    assert!(
        (v / (7.6 * KNOT) - 1.0).abs() < 0.02,
        "submerged {} kt",
        v / KNOT
    );
    assert!((viic().keel_depth(&b) - 50.0).abs() < 0.1);
}

#[test]
fn telegraph_steps_give_their_fraction() {
    for (t, f) in [
        (EngineOrder::Slow, 0.40),
        (EngineOrder::Standard, 0.80),
        (EngineOrder::SlowAstern, -0.26),
    ] {
        let (mut s, id) = world(ClassParams::Ship(cargo()), UnitKind::Ship, Body::default());
        run(&mut s, &[order(id, Command::Telegraph(t))], 3600.0);
        let v = s.bodies[id.index()].speed / (16.5 * KNOT);
        if f > 0.0 {
            assert!((v - f).abs() < 0.02 * f.abs(), "{t:?}: {v}");
        } else {
            // Astern thrust is 0.8 of ahead at the same rpm (steam merchant): slower.
            println!("{t:?}: {v:.3} of flank (rpm fraction {f})");
            assert!(
                v < 0.0 && v.abs() < f.abs() && v.abs() > 0.8 * f.abs(),
                "{t:?}: {v}"
            );
        }
    }
}

#[test]
fn speed_order_holds_an_exact_speed() {
    let (mut s, id) = sub_world(Body::default());
    run(&mut s, &[order(id, Command::Speed(10.0 * KNOT))], 1200.0);
    let v = s.bodies[id.index()].speed / KNOT;
    let helm = s.physics.helm(id);
    println!(
        "VIIC ordered 10 kt surfaced: {v:.3} kt, telegraph {:?}",
        helm.telegraph
    );
    assert!((v - 10.0).abs() < 0.05, "{v}");
    // 10 / 17 = 0.59 of flank: the nearest step is one third (0.57).
    assert_eq!(helm.telegraph, EngineOrder::OneThird);
    assert_eq!(helm.ordered_speed, Some(10.0 * KNOT));

    // Submerged the same order is a fraction of the electric maximum.
    run(
        &mut s,
        &[
            order(id, Command::Depth(40.0)),
            order(id, Command::Speed(3.0 * KNOT)),
        ],
        1200.0,
    );
    let v = s.bodies[id.index()].speed / KNOT;
    assert!((v - 3.0).abs() < 0.05, "submerged {v}");
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Slow);

    // More than the plant gives: flank. A telegraph order cancels the speed.
    run(&mut s, &[order(id, Command::Speed(30.0 * KNOT))], 1200.0);
    let v = s.bodies[id.index()].speed / KNOT;
    assert!((v - 7.6).abs() < 0.1, "{v}");
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Flank);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Slow))],
        1.0,
    );
    assert_eq!(s.physics.helm(id).ordered_speed, None);
}

/// History gives about 0.46 m/s depth change once submerged, speed not stated
/// (`notes/history/uboat-performance.md`); the model gives that at 3 kt and 0.54 m/s at the
/// 4 kt economical submerged speed (decision in `documentation/simulation.md`).
#[test]
fn submerged_depth_rate_matches_history_at_slow_speed() {
    let at = |kt: f64| model::max_vertical_speed(kt * KNOT, false);
    println!(
        "vertical speed: 3 kt {:.2}, 4 kt {:.2}, standard 6.1 kt {:.2} m/s",
        at(3.0),
        at(4.0),
        at(0.8 * 7.6)
    );
    assert!((at(3.0) - 0.46).abs() < 0.02);
    assert!((at(4.0) - 0.54).abs() < 0.02);
}

#[test]
fn acceleration_time_is_plausible() {
    for (name, params, kind, max) in [
        (
            "VIIC",
            ClassParams::Submarine(viic()),
            UnitKind::Submarine,
            17.0 * KNOT,
        ),
        (
            "cargo",
            ClassParams::Ship(cargo()),
            UnitKind::Ship,
            16.5 * KNOT,
        ),
    ] {
        let (mut s, id) = world(params, kind, Body::default());
        let mut events = Vec::new();
        step(
            &mut s,
            &[order(id, Command::Telegraph(EngineOrder::Flank))],
            &mut events,
        );
        let mut t = 0.0;
        while s.bodies[id.index()].speed < 0.9 * max {
            step(&mut s, &[], &mut events);
            t += 0.05;
            assert!(t < 3600.0);
        }
        println!("{name}: 90 % of flank after {t:.0} s");
        let range = if name == "VIIC" {
            30.0..150.0
        } else {
            120.0..900.0
        };
        assert!(range.contains(&t), "{name}: {t} s");
    }
}

#[test]
fn stopping_from_flank() {
    let (mut s, id) = sub_world(Body {
        speed: 17.0 * KNOT,
        ..Body::default()
    });
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        1.0,
    );
    let mut t = 1.0;
    let mut events = Vec::new();
    while s.bodies[id.index()].speed > 0.25 {
        step(&mut s, &[], &mut events);
        t += 0.05;
        assert!(s.bodies[id.index()].speed >= 0.0);
        assert!(t < 1800.0, "still {} m/s", s.bodies[id.index()].speed);
    }
    println!("VIIC flank to 0.5 kt with engines stopped: {t:.0} s");
    // The low-speed drag ∝ κ (physics-review-ships.md): about 16 min, not 5.
    assert!(t > 600.0, "{t}");
    run(&mut s, &[], 3600.0);
    assert!(s.bodies[id.index()].speed < 0.01);
}

#[test]
fn turning_circle_of_a_viic_at_flank() {
    let (mut s, id) = sub_world(Body {
        speed: 17.0 * KNOT,
        ..Body::default()
    });
    run(
        &mut s,
        &[
            order(id, Command::Telegraph(EngineOrder::Flank)),
            order(id, Command::Rudder(model::MAX_RUDDER)),
        ],
        120.0,
    );
    // One full revolution after the transient.
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut turned = 0.0;
    let mut events = Vec::new();
    while turned < 2.0 * PI {
        step(&mut s, &[], &mut events);
        let b = s.bodies[id.index()];
        turned += b.turn_rate * 0.05;
        min_x = min_x.min(b.position.x);
        max_x = max_x.max(b.position.x);
    }
    let diameter = max_x - min_x;
    let b = s.bodies[id.index()];
    println!(
        "VIIC turning circle at flank, hard over: {diameter:.0} m (model {:.0} m at {:.1} kt), \
         {:.1}°/s, roll {:.2}°",
        model::turning_diameter_at(67.4, model::MAX_RUDDER, b.speed),
        b.speed / KNOT,
        b.turn_rate.to_degrees(),
        b.roll.to_degrees()
    );
    assert!((200.0..400.0).contains(&diameter), "{diameter}");
    assert!(b.roll < 0.0, "heels outward on the surface");
}

/// Hard over from a steady straight run at `telegraph`: (seconds to the reciprocal heading,
/// steady turning diameter, steady speed in the turn / approach speed).
fn hard_over_trial(telegraph: EngineOrder) -> (f64, f64, f64) {
    let (mut s, id) = sub_world(Body::default());
    run(&mut s, &[order(id, Command::Telegraph(telegraph))], 900.0);
    let approach = s.bodies[id.index()].speed;
    let mut events = Vec::new();
    step(
        &mut s,
        &[order(id, Command::Rudder(model::MAX_RUDDER))],
        &mut events,
    );
    let mut turned = s.bodies[id.index()].turn_rate * 0.05;
    let mut t = 0.05;
    while turned < PI {
        step(&mut s, &[], &mut events);
        turned += s.bodies[id.index()].turn_rate * 0.05;
        t += 0.05;
        assert!(t < 900.0);
    }
    run(&mut s, &[], 600.0);
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut rev = 0.0;
    while rev < 2.0 * PI {
        step(&mut s, &[], &mut events);
        let b = s.bodies[id.index()];
        rev += b.turn_rate * 0.05;
        min_x = min_x.min(b.position.x);
        max_x = max_x.max(b.position.x);
    }
    (t, max_x - min_x, s.bodies[id.index()].speed / approach)
}

/// History (`notes/history/uboat-performance.md`, trim A, 32°): circle 270 m at full (AK)
/// and 230 m at slow (KF); reciprocal heading after 1 min 10 s (AK) and 2 min 23 s (KF).
#[test]
fn turning_matches_the_viic_trials() {
    let (t_flank, d_flank, loss_flank) = hard_over_trial(EngineOrder::Flank);
    let (t_slow, d_slow, loss_slow) = hard_over_trial(EngineOrder::Slow);
    println!(
        "VIIC hard over: flank {d_flank:.0} m, reciprocal {t_flank:.0} s, speed x{loss_flank:.2}; \
         slow {d_slow:.0} m, reciprocal {t_slow:.0} s, speed x{loss_slow:.2}"
    );
    assert!((d_flank - 270.0).abs() < 10.0, "{d_flank}");
    assert!((d_slow - 230.0).abs() < 10.0, "{d_slow}");
    assert!((t_flank - 70.0).abs() < 7.0, "{t_flank}");
    assert!((t_slow - 143.0).abs() < 15.0, "{t_slow}");
    assert!(loss_flank < 0.85 && loss_slow < 0.85);
}

#[test]
fn course_change_without_overshoot() {
    for (ship, speed, target) in [
        (false, 17.0, 90.0_f64),
        (false, 5.0, 270.0),
        (false, 17.0, 10.0),
        (true, 16.5, 135.0),
        (true, 16.5, 2.0),
    ] {
        let body = Body {
            speed: speed * KNOT,
            ..Body::default()
        };
        let (mut s, id) = if ship {
            world(ClassParams::Ship(cargo()), UnitKind::Ship, body)
        } else {
            sub_world(body)
        };
        let target = target.to_radians();
        let mut events = Vec::new();
        step(
            &mut s,
            &[
                order(id, Command::Telegraph(EngineOrder::Flank)),
                order(id, Command::Course(target)),
            ],
            &mut events,
        );
        let start = model::angle_diff(target, 0.0).signum();
        let mut settled = None;
        for i in 0..(600 * 20) {
            step(&mut s, &[], &mut events);
            let err = model::angle_diff(target, s.bodies[id.index()].heading);
            assert!(
                err * start > -0.5_f64.to_radians(),
                "overshoot {:.2}° at {speed} kt",
                -err.to_degrees()
            );
            if settled.is_none() && err.abs() < 0.5_f64.to_radians() {
                settled = Some(i as f64 * 0.05);
            }
        }
        let err = model::angle_diff(target, s.bodies[id.index()].heading);
        println!(
            "{} course {:.0}° at {speed} kt: within 0.5° after {:.0} s",
            if ship { "cargo" } else { "VIIC" },
            target.to_degrees(),
            settled.unwrap()
        );
        assert!(err.abs() < 0.05_f64.to_radians());
        assert!(s.physics.helm(id).rudder.abs() < 0.01);
    }
}

#[test]
fn dive_to_50_m_and_surface() {
    let (mut s, id) = sub_world(Body::default());
    let mut events = Vec::new();
    step(
        &mut s,
        &[
            order(id, Command::Telegraph(EngineOrder::Standard)),
            order(id, Command::Depth(50.0)),
        ],
        &mut events,
    );
    let p = viic();
    let mut t = 0.05;
    let mut periscope = None;
    let mut deepest: f64 = 0.0;
    while (p.keel_depth(&s.bodies[id.index()]) - 50.0).abs() > 1.0 {
        step(&mut s, &[], &mut events);
        t += 0.05;
        let keel = p.keel_depth(&s.bodies[id.index()]);
        if periscope.is_none() && keel >= p.depths.periscope {
            periscope = Some(t);
        }
        assert!(t < 600.0);
    }
    for _ in 0..(120 * 20) {
        step(&mut s, &[], &mut events);
        deepest = deepest.max(p.keel_depth(&s.bodies[id.index()]));
    }
    println!(
        "VIIC dive at standard: periscope depth after {:.0} s, 50 m after {t:.0} s, \
         deepest {deepest:.2} m",
        periscope.unwrap()
    );
    assert!((45.0..180.0).contains(&t), "{t}");
    assert!(deepest < 50.5, "overshoot {deepest}");

    // Surface: back to sea level, never above it.
    step(&mut s, &[order(id, Command::Depth(0.0))], &mut events);
    let mut t = 0.0;
    while s.bodies[id.index()].depth() > 0.0 {
        step(&mut s, &[], &mut events);
        assert!(s.bodies[id.index()].position.y <= 0.0);
        t += 0.05;
        assert!(t < 900.0);
    }
    println!("VIIC surfacing from 50 m: {t:.0} s");
    run(&mut s, &[], 60.0);
    assert_eq!(s.bodies[id.index()].position.y, 0.0);
    assert!(s.bodies[id.index()].pitch.abs() < 0.01);
}

#[test]
fn crash_dive() {
    let (mut s, id) = sub_world(Body {
        speed: 12.0 * KNOT,
        ..Body::default()
    });
    let mut events = Vec::new();
    step(&mut s, &[order(id, Command::CrashDive)], &mut events);
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Flank);
    assert_eq!(s.physics.helm(id).ordered_depth, 70.0);
    let p = viic();
    let mut t = 0.05;
    let mut periscope = None;
    let mut min_pitch: f64 = 0.0;
    while p.keel_depth(&s.bodies[id.index()]) < 69.0 {
        step(&mut s, &[], &mut events);
        t += 0.05;
        min_pitch = min_pitch.min(s.bodies[id.index()].pitch);
        if periscope.is_none() && p.keel_depth(&s.bodies[id.index()]) >= p.depths.periscope {
            periscope = Some(t);
        }
        assert!(t < 600.0);
    }
    println!(
        "VIIC crash dive from 12 kt: periscope depth after {:.0} s, 69 m after {t:.0} s, \
         pitch {:.1}°",
        periscope.unwrap(),
        min_pitch.to_degrees()
    );
    assert!((15.0..35.0).contains(&periscope.unwrap()));
    assert!(min_pitch < 0.0 && min_pitch > -model::MAX_PITCH - 1e-9);
}

#[test]
fn deterministic_bit_for_bit() {
    let script = |s: &mut SimState, id: UnitId| {
        let mut events = Vec::new();
        for tick in 0..(30 * 60 * 20) {
            let orders: Vec<Order> = match tick {
                0 => vec![order(id, Command::Telegraph(EngineOrder::Full))],
                2000 => vec![order(id, Command::Course(2.0))],
                9000 => vec![order(id, Command::Depth(40.0))],
                15000 => vec![order(id, Command::Rudder(-0.3))],
                20000 => vec![order(id, Command::CrashDive)],
                25000 => vec![order(id, Command::Speed(2.0))],
                30000 => vec![order(id, Command::Depth(0.0))],
                _ => Vec::new(),
            };
            step(s, &orders, &mut events);
        }
    };
    let bodies = || {
        let (mut s, id) = sub_world(Body::default());
        script(&mut s, id);
        s.bodies.clone()
    };
    let a = bodies();
    let b = bodies();
    let bits = |b: &Body| {
        [
            b.position.x,
            b.position.y,
            b.position.z,
            b.heading,
            b.speed,
            b.vertical_speed,
            b.turn_rate,
            b.pitch,
            b.roll,
        ]
        .map(f64::to_bits)
    };
    assert_eq!(
        a.iter().map(bits).collect::<Vec<_>>(),
        b.iter().map(bits).collect::<Vec<_>>()
    );
}

#[test]
fn spawn_state_is_kept() {
    // A merchant spawned at 8 kt keeps its speed; a boat spawned at 30 m keeps its depth.
    let (mut s, id) = world(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        Body {
            speed: 8.0 * KNOT,
            heading: 1.0,
            ..Body::default()
        },
    );
    run(&mut s, &[], 600.0);
    let b = s.bodies[id.index()];
    assert!((b.speed / KNOT - 8.0).abs() < 0.6, "{}", b.speed / KNOT);
    assert!((b.heading - 1.0).abs() < 1e-12);

    let mut body = Body::default();
    body.position.y = -(30.0 - 5.8);
    let (mut s, id) = sub_world(body);
    run(&mut s, &[], 300.0);
    assert!((viic().keel_depth(&s.bodies[id.index()]) - 30.0).abs() < 1e-6);
}

#[test]
fn battery_drains_submerged() {
    let mut body = Body::default();
    body.position.y = -40.0;
    let (mut s, id) = sub_world(body);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        3600.0,
    );
    let charge = s.physics.battery(id);
    // 80 nm at 4 kt = 20 h; at 7.6 kt the drain is (7.6/4)³ ≈ 6.9 times faster: ~2.9 h.
    println!("battery after 1 h submerged at flank: {charge:.2}");
    assert!((0.55..0.75).contains(&charge), "{charge}");
}
