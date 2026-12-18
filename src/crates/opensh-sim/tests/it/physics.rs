//! Physics behaviour tests on synthetic classes built from the stock Type VIIC and a stock
//! cargo-ship's numbers (`notes/content/units/submarines.md`, `notes/formats/sim/README.md`).

use crate::common::viic_at;
use std::f64::consts::PI;

use glam::DVec3;

use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, model, vertical};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitId,
    UnitKind, step,
};

const HP: f64 = 745.7;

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
    // Physics behaviour: orders act at once (the crew's delays have their own tests).
    s.physics.set_crew_orders(false);
    (s, id)
}

fn sub_world(body: Body) -> (SimState, UnitId) {
    world(
        ClassParams::Submarine(viic_at(5.8, 4.8)),
        UnitKind::Submarine,
        body,
    )
}

/// Main ballast still flooded when the Barham run's crash dive began (the agent's run,
/// `notes/observed/handling/diving.md`; mission "Barham", VIIC): the crash dive key came
/// 66.1 s after the surface order from 12 m (game time 152.4 s against 86.3 s), and the
/// gauge read 6 m then and for the 20 s before (a fresh surfaced boat reads 5 m). Our
/// keel at the surfaced trim is the data's 4.8 m (gauge 5); she reads 6 m from keel 5.5 m
/// on, the [`vertical::float_depth`] of the main ballast's share the band carries there.
/// Our own surfacing has the tanks dry by 60 s
/// (`surfacing_back_at_trim_within_forty_seconds`), so simulating it does not give this
/// state: the tests set it. *Our choice*: the least water that reads 6 m.
fn barham_flood() -> f64 {
    viic_at(5.8, 4.8).depths.reference_depth(5.5) / (6.4 - 4.8)
}

/// The Barham run's start state for its crash dive: the main tanks [`barham_flood`] full,
/// floating where they put her (gauge 6 m). Call after the unit's first tick.
fn barham_residual_water(s: &mut SimState, id: UnitId) {
    let flood = barham_flood();
    s.physics.set_main_flooded(id, flood);
    let b = &mut s.bodies[id.index()];
    b.position.y = -vertical::float_depth(flood, 4.8, 6.4);
    b.vertical_speed = 0.0;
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

    // Submerged flank falls with the charge from full (no plateau, the answer to
    // twoteam/behaviour_spec_two_team.md B 1.1 (A)): the data's 7.6 kt times the battery's
    // factor at the charge left.
    run(&mut s, &[order(id, Command::Depth(50.0))], 1200.0);
    let b = s.bodies[id.index()];
    let v = b.speed;
    let rated = 7.6 * KNOT * model::battery_speed_factor(s.physics.battery(id), 1.0);
    assert!(
        (v / rated - 1.0).abs() < 0.02,
        "submerged {} kt (rated at this charge {})",
        v / KNOT,
        rated / KNOT
    );
    // Held within the depth keeping's dead band (twoteam/diving_spec_two_team.md 2.4 (A)):
    // the resistance ahead's moment (round 6) keeps her a little light of the order.
    let keel = viic_at(5.8, 4.8).keel_depth(&b);
    assert!((keel - 50.0).abs() < 0.5, "{keel}");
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
    let rated = 7.6 * model::battery_speed_factor(s.physics.battery(id), 1.0);
    assert!(
        (v - rated).abs() < 0.1,
        "{v} (rated at this charge {rated})"
    );
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Flank);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Slow))],
        1.0,
    );
    assert_eq!(s.physics.helm(id).ordered_speed, None);
}

/// Planes set pitch (`documentation/simulation/physics-review-submarine.md` item 1): history's 0.46 m/s at about
/// 4 kt through the water and 12-15°; little at 2 kt (history: almost nothing; the
/// recorded slow dive, about 0.2 m/s at 2 kn, ranks above it: an agent playing the original
/// stock game, 2026-12-12, `notes/observed/handling/sea-floor.md`). The planes' drag is part
/// of their force (twoteam/diving_spec_two_team.md 9.3 (A), round 4): from 4 kt she dives at
/// about 3.8 kt. Stopped, the planes give
/// nothing and she sinks only on the dive tank's small descent weight
/// (`dive::ordinary_tank_wanted`; the observer, 2026-12-14,
/// `notes/observed/handling/dive-sequence.md`: "stopped, she sinks only as far as the extra
/// weight carries her"; was 0 by history, a trimmed boat at rest).
#[test]
fn submerged_depth_rate_from_the_planes() {
    let rate = |kt: f64| {
        let (mut s, id) = sub_world(Body {
            position: DVec3::new(0.0, -60.0, 0.0),
            speed: kt * KNOT,
            ..Body::default()
        });
        // The engines hold the spawn speed exactly (a boat's engines otherwise answer the
        // nearest telegraph step, `stop_at_spawn_coasts_to_rest`).
        let orders = [
            order(id, Command::Speed(kt * KNOT)),
            order(id, Command::Depth(250.0)),
        ];
        run(&mut s, &orders, 60.0);
        let b = &s.bodies[id.index()];
        (-b.vertical_speed, b.pitch.to_degrees(), b.speed / KNOT)
    };
    for kt in [0.0, 2.0, 4.0, 6.0] {
        let (w, pitch, v) = rate(kt);
        println!("planes from {kt:.2} kt: {w:.3} m/s down, pitch {pitch:.1}°, diving at {v:.2} kt");
    }
    let (w4, p4, v4) = rate(4.0);
    // The planes' drag is part of their force (twoteam/diving_spec_two_team.md 9.3 (A)):
    // put over they take a little way off.
    // Round 6: about 3.3 kt (the screws' push holds the ordered speed's resistance,
    // twoteam/answers_round6_hull.md).
    assert!((3.1..4.1).contains(&v4), "{v4}");
    // The hull settles short of the stern planes' ordered 14°, the more the slower she
    // goes (twoteam/diving_spec_two_team.md 3.3 (A); history's 12-15° at 4 kt yields).
    assert!(
        (0.30..0.55).contains(&w4) && (-14.0..-6.0).contains(&p4),
        "{w4} {p4}"
    );
    assert!(rate(2.0).0 < 0.15);
    let stopped = rate(0.0);
    // Stopped she sinks on the dive tank's depth keeping alone (twoteam/diving_spec_two_team.md
    // 3.5 (A); about 0.2 m/s from 60 m towards 250 m, was under 0.12 m/s).
    assert!(
        (0.0..0.25).contains(&stopped.0) && stopped.1.abs() < 0.5,
        "{stopped:?}"
    );
}

#[test]
fn acceleration_time_is_plausible() {
    for (name, params, kind, max) in [
        (
            "VIIC",
            ClassParams::Submarine(viic_at(5.8, 4.8)),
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
        // VIIC: the observer's runs (2026-12-12, `notes/observed/handling/handling-response.md`): 15 kn (88 %) 18 s
        // after the key in a calm sea, 2.7 s of it the crew's (off here).
        // Cargo: the constant-power law from rest with no added mass (twoteam/
        // answers_round9_boat.md confB B 1.13 (A)), 92 s.
        let range = if name == "VIIC" {
            12.0..25.0
        } else {
            60.0..900.0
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
    // The observer's runs (2026-12-12, `notes/observed/handling/handling-response.md`): still 2 kn 150 s after all
    // stop (the surfaced low-speed drag, `model::SURFACED_LOW_SPEED_DRAG`).
    assert!((200.0..600.0).contains(&t), "{t}");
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

/// [`viic_at`] with the stock VIIC `.sim`'s rudder (`Rudders.drag` and `prop_fact` 0.05),
/// whose drag takes way off in a turn (twoteam/answers_round7_dive.md r6dive DIV 9.4 (A)).
fn viic_with_rudder() -> opensh_sim::physics::SubmarineParams {
    let mut p = viic_at(5.8, 4.8);
    p.ship.rudder_drag = 0.05;
    p.ship.rudder_prop_fact = 0.05;
    p
}

/// Hard over from a steady straight run at `telegraph`: (seconds to the reciprocal heading,
/// steady turning diameter, steady speed in the turn / approach speed).
fn hard_over_trial(telegraph: EngineOrder) -> (f64, f64, f64) {
    let (mut s, id) = world(
        ClassParams::Submarine(viic_with_rudder()),
        UnitKind::Submarine,
        Body::default(),
    );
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
/// The turn comes from the rudder's force against the sections' sideways resistance and the
/// yaw inertia alone (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A; A? for the figures)),
/// nothing fitted: with the stock rudder's drag 285 m, 73 s, × 0.71 of the speed from flank;
/// 276 m, 184 s, × 0.67 from slow (the specification outranks the trials).
#[test]
fn turning_matches_the_viic_trials() {
    let (t_flank, d_flank, loss_flank) = hard_over_trial(EngineOrder::Flank);
    let (t_slow, d_slow, loss_slow) = hard_over_trial(EngineOrder::Slow);
    println!(
        "VIIC hard over: flank {d_flank:.0} m, reciprocal {t_flank:.0} s, speed x{loss_flank:.2}; \
         slow {d_slow:.0} m, reciprocal {t_slow:.0} s, speed x{loss_slow:.2}"
    );
    assert!((d_flank - 285.0).abs() < 10.0, "{d_flank}");
    assert!((d_slow - 276.0).abs() < 10.0, "{d_slow}");
    assert!((t_flank - 73.0).abs() < 5.0, "{t_flank}");
    assert!((t_slow - 184.0).abs() < 10.0, "{t_slow}");
    // Within about a fifth of the trials' circles and their time from flank.
    assert!((d_flank / 270.0 - 1.0).abs() < 0.2 && (d_slow / 230.0 - 1.0).abs() < 0.25);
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
    let p = viic_at(5.8, 4.8);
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

    // Surface: blow, rise bow up, ride low on the exhaust blow, then float at the trim.
    step(&mut s, &[order(id, Command::Depth(0.0))], &mut events);
    let mut t = 0.0;
    let mut highest = f64::MIN;
    let mut bow_up: f64 = 0.0;
    while s.bodies[id.index()].depth() > model::SURFACED_TOLERANCE {
        step(&mut s, &[], &mut events);
        bow_up = bow_up.max(s.bodies[id.index()].pitch);
        t += 0.05;
        assert!(t < 900.0);
    }
    for _ in 0..(240 * 20) {
        step(&mut s, &[], &mut events);
        highest = highest.max(s.bodies[id.index()].position.y);
    }
    let b = &s.bodies[id.index()];
    println!(
        "VIIC surfacing from 50 m: {t:.0} s, bow up {:.1}°, overshoot {highest:.2} m, \
         after 4 min y {:.3} m",
        bow_up.to_degrees(),
        b.position.y
    );
    assert!(bow_up > 0.05);
    assert!(b.position.y.abs() < 0.05, "{}", b.position.y);
    assert!(highest < vertical::AWASH_DEPTH);
    assert!(b.pitch.abs() < 0.01);
}

#[test]
fn crash_dive() {
    let (mut s, id) = sub_world(Body {
        speed: 12.0 * KNOT,
        ..Body::default()
    });
    // The limits come from the Barham run's crash dive: start as she was then, surfaced
    // with water still in the main tanks (gauge 6 m).
    run(&mut s, &[], 0.05);
    barham_residual_water(&mut s, id);
    // From the alarm: the crew's delay counts (the manual's 27 s is from the order).
    s.physics.set_crew_orders(true);
    let mut events = Vec::new();
    step(&mut s, &[order(id, Command::CrashDive)], &mut events);
    // The indicators show the crash dive at once (flank, the data's crash depth).
    let level = vertical::crash_level(&viic_at(5.8, 4.8).depths);
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Flank);
    assert_eq!(s.physics.helm(id).ordered_depth, level);
    assert!(!s.physics.crash_diving(id));
    for _ in 0..3 * TICKS_PER_SECOND {
        step(&mut s, &[], &mut events);
    }
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Flank);
    assert_eq!(s.physics.helm(id).ordered_depth, level);
    let p = viic_at(5.8, 4.8);
    let mut t = 3.05;
    let mut periscope = None;
    let mut min_pitch: f64 = 0.0;
    while p.keel_depth(&s.bodies[id.index()]) < level - 1.0 {
        step(&mut s, &[], &mut events);
        t += 0.05;
        min_pitch = min_pitch.min(s.bodies[id.index()].pitch);
        if periscope.is_none() && p.keel_depth(&s.bodies[id.index()]) >= p.depths.periscope {
            periscope = Some(t);
        }
        assert!(t < 600.0);
    }
    println!(
        "VIIC crash dive from 12 kt: periscope depth after {:.0} s, level - 1 m after {t:.0} s, \
         pitch {:.1}°",
        periscope.unwrap(),
        min_pitch.to_degrees()
    );
    // Observed (2026-12-12): periscope depth about 20 s after the order from 10 kt
    // (`notes/observed/handling/diving.md`; the manual gives 27 s); fully under about 25 s (the
    // observer's runs, `notes/observed/handling/handling-response.md`).
    assert!((16.0..27.0).contains(&periscope.unwrap()));
    // 14° is the angle ordered, not a cap (twoteam/diving_spec_two_team.md 3.3 (A)); the bow
    // planes push at their own place along the hull (round 6), so their moment carries the
    // hull past it in a crash dive (about 19° here, 16° on the stock VIIC's data).
    assert!(
        min_pitch < 0.0 && min_pitch.to_degrees() > -20.5,
        "{}",
        min_pitch.to_degrees()
    );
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
        s.bodies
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
    body.position.y = -viic_at(5.8, 4.8).depths.reference_depth(30.0);
    let (mut s, id) = sub_world(body);
    run(&mut s, &[], 300.0);
    assert!((viic_at(5.8, 4.8).keel_depth(&s.bodies[id.index()]) - 30.0).abs() < 1e-6);
}

/// A boat spawned dived at 1 kt (the GWX academy's torpedo course, `Speed=1`) shows Stop
/// with her screws stopped (twoteam/answers_round9_boat.md stopcreep DIV 4.1 / B 1.13 (A)):
/// she keeps the start's way as momentum and coasts to rest
/// against the resistance ahead alone, `m·du/dt = −k·u·(1 + u)` (twoteam/diving_spec_two_team.md
/// 4.1, 9.4 (A), round 6), so from `u₀` to `u₁` she takes `(m/k)·ln[(u₀/(1+u₀))/(u₁/(1+u₁))]`.
/// A boat at rest at Stop stays at rest and reads 0 kt.
#[test]
fn stop_at_spawn_coasts_to_rest() {
    let p = viic_at(5.8, 4.8);
    let mut body = Body {
        speed: 1.0 * KNOT,
        ..Body::default()
    };
    body.position.y = -p.depths.reference_depth(30.0);
    let (mut s, id) = sub_world(body);
    let k = vertical::ahead_coefficients(&p)[1];
    let m = vertical::moving_mass(&p, p.reserve());
    let law = |u0: f64, u1: f64| m / k * ((u0 / (1.0 + u0)) / (u1 / (1.0 + u1))).ln();
    let readout_zero = law(KNOT, 0.5 * KNOT);
    let rest = law(KNOT, model::REST_SPEED);
    run(&mut s, &[], 1.0);
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Stop);
    assert_eq!(s.physics.shaft_rpm(id), 0.0);
    run(&mut s, &[], readout_zero * 1.05);
    let v = s.bodies[id.index()].speed / KNOT;
    println!("1 kt at Stop: reads 0 kt by the law's {readout_zero:.0} s, at rest by {rest:.0} s");
    assert!(v < 0.5, "{v:.3} kt after {readout_zero:.0} s");
    run(&mut s, &[], rest * 1.05 - readout_zero * 1.05);
    assert_eq!(s.bodies[id.index()].speed, 0.0);
    run(&mut s, &[], 60.0);
    assert_eq!(s.bodies[id.index()].speed, 0.0);
    assert_eq!(s.physics.shaft_rpm(id), 0.0);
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
    // 80 nm at 4 kt = 20 h; at flank the drain is r³(1 + r) = 2 against 0.269 at 4 kt
    // (twoteam/behaviour_spec_two_team.md 1.2 (A)): ~2.7 h.
    println!("battery after 1 h submerged at flank: {charge:.2}");
    assert!((0.55..0.75).contains(&charge), "{charge}");
}

/// The drain law (twoteam/behaviour_spec_two_team.md 1.2 (A; A? for the figures)): the
/// data's 80 nm at 4 kt (20 h) exactly, about 2.7 h at flank, about 310 h at 1½ kt in stock
/// and about 112 h there with the packs' 22 kW floor (the spec's A? figures, about 480 h and
/// 100 h, take the revolutions in proportion to the speed; ours hold the speed against the
/// submerged hull's `k·u·(1 + u)`, as `battery_energy` does), nothing with the motors stopped;
/// recharge from empty: half in 2 h, 80 % in about 4 h, full in about 5½ h (the charge law
/// gives 2.2 / 3.8 / 5.5 h). (Simulated per telegraph step in `tests/battery.rs`.)
#[test]
fn battery_endurance_and_recharge() {
    let p = viic_at(5.8, 4.8);
    let hours_with = |kt: f64, floor: f64| {
        let top = p.electric.max_speed;
        let r = model::motor_revolutions(kt * KNOT, top);
        let drain = model::battery_drain(
            &p.range_submerged,
            p.electric.power,
            top,
            p.screw_count,
            r,
            floor,
        );
        1.0 / drain / 3600.0
    };
    let hours = |kt: f64| hours_with(kt, 0.0);
    for kt in [0.0, 1.0, 1.5, 2.0, 3.0, 4.0, 7.6] {
        println!(
            "battery at {kt} kt: {:.1} h, with 22 kW {:.1} h",
            hours(kt),
            hours_with(kt, 22_000.0)
        );
    }
    assert!((280.0..340.0).contains(&hours(1.5)), "{}", hours(1.5));
    assert!(
        (100.0..125.0).contains(&hours_with(1.5, 22_000.0)),
        "{}",
        hours_with(1.5, 22_000.0)
    );
    assert!(
        (hours_with(4.0, 22_000.0) - 20.0).abs() < 0.01,
        "the floor does not bite at 4 kt"
    );
    // The charge law at r₀ = ∛(P_d / P_e) over the battery's energy (twoteam/
    // behaviour_spec_two_team.md 1.3 (A), round 6: about 24½ % in the first hour, half after
    // 2.2 h, 80 % after 3.8 h, full after 5.5 h).
    let energy = model::battery_energy(&p.range_submerged, p.electric.power, p.electric.max_speed);
    let r0 = (p.ship.propulsion.power / p.electric.power).cbrt();
    let mut soc: f64 = 0.0;
    let (mut t, mut t50, mut t80): (f64, Option<f64>, Option<f64>) = (0.0, None, None);
    while soc < 1.0 - 1e-6 {
        soc = (soc + 0.05 * model::charge_power(p.electric.power, r0, soc) / energy).min(1.0);
        t += 0.05;
        if t50.is_none() && soc >= 0.5 {
            t50 = Some(t / 3600.0);
        }
        if t80.is_none() && soc >= 0.8 {
            t80 = Some(t / 3600.0);
        }
    }
    let (t50, t80, full) = (t50.unwrap(), t80.unwrap(), t / 3600.0);
    println!("recharge: half after {t50:.2} h, 80 % after {t80:.2} h, full after {full:.2} h");
    assert!((hours(4.0) - 20.0).abs() < 0.01);
    assert!((2.6..2.9).contains(&hours(7.6)), "{}", hours(7.6));
    assert!(hours(0.0).is_infinite(), "stopped motors draw nothing");
    assert!((t50 - 2.2).abs() < 0.1, "{t50}");
    assert!((3.6..4.0).contains(&t80), "{t80}");
    assert!((5.3..5.7).contains(&full), "{full}");
}

/// Crash stop (`documentation/simulation/physics-review-ships.md`, "Surge"): flank, then full astern. Turbines wait
/// 30 s at stop and give half thrust astern; the steam merchant reverses in 10 s with 0.8.
#[test]
fn crash_stop_by_machinery() {
    let destroyer = ShipParams {
        unit_type: 4,
        hull: HullDims {
            length: 106.0,
            beam: 10.7,
            draught: 3.2,
        },
        mass: 2_100.0e3,
        propulsion: Propulsion {
            max_speed: 36.0 * KNOT,
            power: 40_000.0 * HP,
            rpm: 350.0,
        },
        ..ShipParams::default()
    };
    let merchant = ShipParams {
        unit_type: 102,
        ..cargo()
    };
    let mut results = Vec::new();
    for (name, p) in [("destroyer", destroyer), ("cargo", merchant)] {
        let (v0, length) = (p.propulsion.max_speed, p.hull.length);
        let (mut s, id) = world(
            ClassParams::Ship(p),
            UnitKind::Ship,
            Body {
                speed: v0,
                ..Body::default()
            },
        );
        let mut events = Vec::new();
        step(
            &mut s,
            &[order(id, Command::Telegraph(EngineOrder::FullAstern))],
            &mut events,
        );
        let mut t = 0.05;
        while s.bodies[id.index()].speed > 0.0 {
            step(&mut s, &[], &mut events);
            t += 0.05;
            assert!(t < 1800.0);
        }
        let reach = -s.bodies[id.index()].position.z;
        println!(
            "{name} crash stop from {:.0} kt: {t:.0} s, {reach:.0} m ({:.1} L)",
            v0 / KNOT,
            reach / length
        );
        results.push(reach / length);
    }
    // Both stop within a plausible 3-12 ship lengths (the destroyer 3.0 L, the cargo 5.6 L
    // under the ships' resistance from their power with no added mass, twoteam/
    // answers_round9_boat.md confB B 1.13 (A)).
    assert!(
        results.iter().all(|l| (2.5..15.0).contains(l)),
        "{results:?}"
    );
}

/// Heel in a hard-over turn from flank (`documentation/simulation/physics-review-ships.md`: destroyer 6–15° at 30 kt,
/// merchant under 3°): the lever `KG − T/2` against the type's GM band.
#[test]
fn heel_in_a_hard_over_turn() {
    let fletcher = ShipParams {
        unit_type: 4,
        hull: HullDims {
            length: 115.0,
            beam: 14.0,
            draught: 4.9,
        },
        mass: 2_325.0e3,
        gc_height: 3.0,
        propulsion: Propulsion {
            max_speed: 30.0 * KNOT,
            power: 60_000.0 * HP,
            rpm: 400.0,
        },
        ..ShipParams::default()
    };
    let merchant = ShipParams {
        unit_type: 102,
        gc_height: 6.5,
        ..cargo()
    };
    let mut heels = Vec::new();
    for (name, p) in [("destroyer", fletcher), ("cargo", merchant)] {
        let v0 = p.propulsion.max_speed;
        let (mut s, id) = world(
            ClassParams::Ship(p),
            UnitKind::Ship,
            Body {
                speed: v0,
                ..Body::default()
            },
        );
        let mut events = Vec::new();
        step(&mut s, &[order(id, Command::Rudder(0.6))], &mut events);
        let (mut most_in, mut most_out) = (0.0f64, 0.0f64);
        for _ in 0..(120 * 20) {
            step(&mut s, &[], &mut events);
            let roll = s.bodies[id.index()].roll.to_degrees();
            most_in = most_in.max(roll);
            most_out = most_out.max(-roll);
        }
        println!("{name}: heel outward {most_out:.1}°, inward {most_in:.1}°");
        heels.push((most_out, most_in));
    }
    // The review's band caps the destroyer's GM at 0.10 B (1.4 m, the data's 3.8 m is
    // above it): about 4°, under the review's 6–15° (which assumes GM 0.6–1.2 m).
    assert!((3.0..=15.0).contains(&heels[0].0), "{heels:?}");
    assert!(heels[0].1 > 0.0, "brief inward heel: {heels:?}");
    assert!(heels[1].0 < 3.0, "{heels:?}");
}

/// A boat at keel depth `keel` and `kt` knots with the snorkel ordered up, run `seconds`;
/// returns the state and the share of the time the diesels ran on it.
fn snorkel_run(keel: f64, kt: f64, seconds: f64, sea: Option<f64>) -> (SimState, UnitId, f64) {
    let (mut s, id) = sub_world(Body {
        position: DVec3::new(0.0, -viic_at(5.8, 4.8).depths.reference_depth(keel), 0.0),
        speed: kt * KNOT,
        ..Body::default()
    });
    if let Some(wind) = sea {
        s.sea = opensh_sim::sea::Sea::new(
            opensh_ocean::SeaState::wind(wind, opensh_sim::sea::wind_direction(90.0)),
            7,
            opensh_sim::sea::WaveConfig::default(),
        );
    }
    s.realism.limited_batteries = true;
    let mut events = Vec::new();
    step(
        &mut s,
        &[
            order(id, Command::Depth(keel)),
            order(id, Command::Speed(kt * KNOT)),
            order(id, Command::Snorkel(true)),
        ],
        &mut events,
    );
    let ticks = (seconds * TICKS_PER_SECOND as f64) as usize;
    let mut on = 0;
    for _ in 0..ticks {
        step(&mut s, &[], &mut events);
        if s.physics.snorkelling(id) {
            on += 1;
        }
    }
    (s, id, on as f64 / ticks as f64)
}

#[test]
fn snorkel_needs_depth_and_charges() {
    // At the class's snorkel depth (10 m) and 4 kt: diesels on, the battery charges.
    let (mut s, id, share) = snorkel_run(10.0, 4.0, 60.0, None);
    assert!(share > 0.99, "{share}");
    s.physics.set_battery(id, 0.5);
    let mut events = Vec::new();
    for _ in 0..(600 * 20) {
        step(&mut s, &[], &mut events);
    }
    let soc = s.physics.battery(id);
    assert!(soc > 0.5, "charging on the snorkel: {soc}");
    let snap = opensh_sim::Snapshot::capture(&s);
    assert!(
        snap.player
            .as_ref()
            .is_some_and(|p| p.snorkelling && p.snorkel_ordered)
    );
    // Too deep (13 m, the head under the calm sea): no. Fast (7.5 kt): yes, stock has no snorkel speed limit
    // (twoteam/diving_spec_two_team.md 6.2 (A)).
    assert_eq!(snorkel_run(13.0, 4.0, 30.0, None).2, 0.0);
    assert!(snorkel_run(10.0, 7.5, 5.0, None).2 > 0.99);
}

/// Stock: flank on the snorkel is the diesels' full power through the submerged hull
/// (twoteam/diving_spec_two_team.md 6.2, 9.4 (A); `physics::snorkel_top_speed`: the
/// diesels' 3200 hp against the submerged resistance `k·u·(1 + u)` the motors' 750 hp at
/// 7.6 kn imply, 12.7 kn on the VIIC).
#[test]
fn snorkel_flank_is_the_diesels_full_power() {
    let (mut s, id, _) = snorkel_run(10.0, 4.0, 5.0, None);
    let mut events = Vec::new();
    step(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        &mut events,
    );
    for _ in 0..(300 * 20) {
        step(&mut s, &[], &mut events);
    }
    let kt = s.bodies[id.index()].speed / KNOT;
    let top = opensh_sim::physics::snorkel_top_speed(&viic_at(5.8, 4.8)) / KNOT;
    println!("snorkel flank {kt:.2} kt (top {top:.2})");
    assert!(s.physics.snorkelling(id), "still snorkelling at {kt:.2} kt");
    assert!((top - 12.7).abs() < 0.1, "{top}");
    assert!((kt / top - 1.0).abs() < 0.03, "{kt}");
}

/// No head valve: the waves at the head play no part, the diesels run on in a high sea
/// (twoteam/diving_spec_two_team.md 6.1 (A?)).
#[test]
fn snorkel_runs_on_in_a_high_sea() {
    let share = snorkel_run(10.0, 4.0, 120.0, Some(16.0)).2;
    println!("snorkelling in 16 m/s: {share:.4}");
    assert!(share > 0.99, "{share}");
}

/// One second of a dive trace: (time s, keel m, vertical speed m/s, pitch °).
type Sample = (f64, f64, f64, f64);

/// Runs until `done` (at most `limit` s), sampling every tick; returns the samples.
fn trace(
    s: &mut SimState,
    id: UnitId,
    limit: f64,
    mut done: impl FnMut(&Body) -> bool,
) -> Vec<Sample> {
    let p = viic_at(5.8, 4.8);
    let mut events = Vec::new();
    let mut out = Vec::new();
    let mut t = 0.0;
    while t < limit {
        step(s, &[], &mut events);
        t += 1.0 / TICKS_PER_SECOND as f64;
        let b = s.bodies[id.index()];
        out.push((t, p.keel_depth(&b), b.vertical_speed, b.pitch.to_degrees()));
        if done(&b) {
            break;
        }
    }
    out
}

fn print_trace(name: &str, samples: &[Sample]) {
    for (t, keel, w, pitch) in samples.iter().step_by(4 * TICKS_PER_SECOND as usize) {
        println!("{name}: t {t:5.0} s keel {keel:6.2} m w {w:5.2} m/s pitch {pitch:5.1}°");
    }
}

/// The user's playtest: crash dive from flank on the surface, catch her at 60 m, then
/// periscope depth. The hull stays within the stern planes' ordered angle
/// (`vertical::ORDERED_PITCH` either way, the angle building at no more than 3°/s), the
/// boat is under in history's time and she comes up to periscope depth without broaching.
#[test]
fn crash_dive_and_periscope_return_angles() {
    let (mut s, id) = sub_world(Body {
        speed: 17.0 * KNOT,
        ..Body::default()
    });
    // Its periscope-depth time is the Barham run's: start as she was then, surfaced with
    // water still in the main tanks (gauge 6 m).
    run(&mut s, &[], 0.05);
    barham_residual_water(&mut s, id);
    s.physics.set_crew_orders(true);
    let p = viic_at(5.8, 4.8);
    let mut events = Vec::new();
    step(&mut s, &[order(id, Command::CrashDive)], &mut events);
    let dive = trace(&mut s, id, 300.0, |b| p.keel_depth(b) >= 40.0);
    step(&mut s, &[order(id, Command::Depth(60.0))], &mut events);
    let catch = trace(&mut s, id, 300.0, |b| {
        (p.keel_depth(b) - 60.0).abs() < 0.3 && b.vertical_speed.abs() < 0.02
    });
    let deepest = catch.iter().map(|x| x.1).fold(0.0, f64::max);
    step(
        &mut s,
        &[order(id, Command::Depth(p.depths.periscope))],
        &mut events,
    );
    let rise = trace(&mut s, id, 400.0, |_| false);
    print_trace("crash dive", &dive);
    print_trace("catch at 60 m", &catch);
    print_trace("to periscope depth", &rise);

    let periscope = dive.iter().find(|x| x.1 >= p.depths.periscope).unwrap().0;
    let deepest_dive = dive.iter().chain(&catch).map(|x| x.3).fold(0.0, f64::min);
    let steepest_rise = rise.iter().map(|x| x.3).fold(0.0, f64::max);
    let at_depth = rise
        .iter()
        .find(|x| (x.1 - p.depths.periscope).abs() < 1.0)
        .unwrap()
        .0;
    let highest = rise.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let rate = dive
        .iter()
        .chain(&catch)
        .chain(&rise)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1].3 - w[0].3).abs() * TICKS_PER_SECOND as f64)
        .fold(0.0, f64::max);
    println!(
        "crash dive: periscope depth after {periscope:.0} s, down {deepest_dive:.1}°; \
         deepest {deepest:.2} m; 60 m to periscope depth {at_depth:.0} s, up {steepest_rise:.1}°, highest keel \
         {highest:.2} m; fastest pitch change {rate:.2}°/s"
    );
    // Observed (2026-12-12): about 20 s to periscope depth, 11-12° down
    // (`notes/observed/handling/diving.md`; history 25-35 s, the manual's 27 s).
    assert!((16.0..24.0).contains(&periscope), "{periscope}");
    // The planes take the 60 m order 6.5 s after the crew's answer (observed, `orders::PLANES_DELAY`);
    // the crash dive's full dive tank and the planes' forces carry her about 4½ m past
    // (twoteam/diving_spec_two_team.md 3.1, 3.2 (A), round 4; was under 2 m with the path
    // caps).
    // Round 6 (nothing halved in the pitch inertia, the planes at their model places): about
    // 7 m past.
    assert!(deepest < 68.0, "caught at {deepest:.2} m");
    assert!((-20.5..-10.0).contains(&deepest_dive), "{deepest_dive}");
    // Observed (2026-12-12): bow up 11-13° coming up (history 5-10°), easing off near the
    // depth; no broach.
    // Round 6: the resistance ahead's moment helps the stern planes in a rise
    // (twoteam/diving_spec_two_team.md 3.3 (A)); about 14½°.
    assert!((10.0..15.5).contains(&steepest_rise), "{steepest_rise}");
    assert!(at_depth < 200.0, "{at_depth}");
    assert!(highest > p.depths.periscope - 1.0, "{highest}");
    let last = rise.last().unwrap();
    assert!((last.1 - p.depths.periscope).abs() < 0.5 && last.3.abs() < 0.5);
    let near = rise
        .iter()
        .find(|x| x.1 < p.depths.periscope + 2.0)
        .unwrap();
    // Eased off from the observed 12.5° to under a third of it 2 m from the depth.
    assert!(near.3 < 4.0, "still {:.1}° up 2 m from the depth", near.3);
    assert!(rate <= 3.0, "{rate}");
}

/// The crash dive goes all the way to the class's crash depth (70 m on the gauge) and
/// settles there: the planes come back towards level from about 60 m while she keeps
/// sinking (the observer, 2026-12-13).
#[test]
fn crash_dive_levels_off_at_crash_depth() {
    let (mut s, id) = sub_world(Body {
        speed: 17.0 * KNOT,
        ..Body::default()
    });
    let p = viic_at(5.8, 4.8);
    let mut events = Vec::new();
    step(&mut s, &[order(id, Command::CrashDive)], &mut events);
    // The bow planes (° dive) as the keel passes 41, 57 and 60 m.
    let mut bow_at = [f64::NAN; 3];
    let mut samples = Vec::new();
    for _ in 0..400 * TICKS_PER_SECOND {
        step(&mut s, &[], &mut events);
        let b = s.bodies[id.index()];
        let keel = p.keel_depth(&b);
        for (at, depth) in bow_at.iter_mut().zip([41.0, 57.0, 60.0]) {
            if at.is_nan() && keel >= depth {
                *at = -s.physics.planes(id)[0].to_degrees();
            }
        }
        samples.push((keel, b.pitch.to_degrees()));
    }
    let deepest = samples.iter().map(|x| x.0).fold(0.0, f64::max);
    let last = samples.last().unwrap();
    println!(
        "crash dive to 70 m: bow planes at 41 / 57 / 60 m {bow_at:.1?}° dive, deepest \
         {deepest:.2} m, ends {:.2} m",
        last.0
    );
    assert_eq!(vertical::crash_level(&p.depths), p.depths.crash);
    // At 60 m, sinking faster than a sixteenth of the 10 m left a second, the bow planes
    // already rise (twoteam/diving_spec_two_team.md 3.2 (A); observed level, kept in the
    // note).
    assert!(
        bow_at[0] > 25.0 && bow_at[1] < 15.0 && bow_at[2] < 3.0,
        "{bow_at:?}"
    );
    assert!(deepest < p.depths.crash + 1.5, "{deepest}");
    assert!((last.0 - p.depths.crash).abs() < 0.5, "{}", last.0);
}

/// A normal dive from the surface stays within the normal angle, and the boat floats
/// nearly level until the tanks are full (2° rising to 10°, history).
#[test]
fn normal_dive_angles() {
    let (mut s, id) = sub_world(Body {
        speed: 17.0 * KNOT,
        ..Body::default()
    });
    let mut events = Vec::new();
    step(&mut s, &[order(id, Command::Depth(80.0))], &mut events);
    let samples = trace(&mut s, id, 300.0, |b| {
        viic_at(5.8, 4.8).keel_depth(b) >= 79.0
    });
    let afloat = samples
        .iter()
        .filter(|x| viic_at(5.8, 4.8).depths.reference_depth(x.1) < vertical::AWASH_DEPTH)
        .map(|x| x.3)
        .fold(0.0, f64::min);
    let deepest = samples.iter().map(|x| x.3).fold(0.0, f64::min);
    println!("normal dive from 17 kt: afloat {afloat:.1}°, under {deepest:.1}°");
    assert!(afloat >= -10.0 - 1e-6, "{afloat}");
    // 14° is ordered, not a cap (3.3 (A)); the bow planes' moment at their own place
    // (round 6) carries her a little past it.
    assert!(deepest >= -17.0, "{deepest}");
}

fn acknowledged(events: &[opensh_sim::SimEvent]) -> Vec<Command> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            opensh_sim::SimEventKind::OrderAcknowledged { command, .. } => Some(command),
            _ => None,
        })
        .collect()
}

/// The player's orders show on the order indicators at once and go to the crew, who
/// acknowledge them at once (the observer's runs, 2026-12-12: every order in the log at once)
/// and carry them out after the station's delay; a repeated order does not restart the
/// crew; AI boats act at once.
#[test]
fn crew_carries_out_orders_after_a_delay() {
    use opensh_sim::physics::orders;
    let (mut s, id) = sub_world(Body::default());
    s.physics.set_crew_orders(true);
    let mut events = Vec::new();
    let full = Command::Telegraph(EngineOrder::Full);
    step(
        &mut s,
        &[order(id, full), order(id, Command::Rudder(0.3))],
        &mut events,
    );
    // The indicators and the crew's reply at once; the machinery waits.
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Full);
    assert_eq!(s.physics.ordered_rudder(id), Some(0.3));
    assert_eq!(acknowledged(&events).len(), 2);
    assert_eq!(s.physics.answered(id).telegraph, EngineOrder::Stop);
    assert_eq!(s.physics.throttle(id), 0.0);
    assert_eq!(s.physics.helm(id).rudder, 0.0);
    assert_eq!(s.physics.pending_orders(id).count(), 2);
    let mut helm_at = None;
    let mut engines_at = None;
    let mut t = 1.0 / TICKS_PER_SECOND as f64;
    while engines_at.is_none() || helm_at.is_none() {
        // The same telegraph order again half-way: the engine room is already answering
        // (acknowledged again, the delay not restarted).
        let again = if (t - 1.5).abs() < 1e-6 {
            vec![order(id, full)]
        } else {
            vec![]
        };
        let before = events.len();
        step(&mut s, &again, &mut events);
        t += 1.0 / TICKS_PER_SECOND as f64;
        if !again.is_empty() {
            assert_eq!(acknowledged(&events[before..]).len(), 1);
        }
        if helm_at.is_none() && s.physics.helm(id).rudder != 0.0 {
            helm_at = Some(t);
        }
        if engines_at.is_none() && s.physics.answered(id).telegraph == EngineOrder::Full {
            engines_at = Some(t);
        }
        assert!(t < 10.0);
    }
    println!("carried out: helm {helm_at:?} s, engines {engines_at:?} s");
    let (h, e) = (helm_at.unwrap(), engines_at.unwrap());
    assert!((h - orders::ACK_HELM).abs() < 0.1, "{h}");
    assert!((e - orders::ACK_ENGINES).abs() < 0.1, "{e}");
    assert_eq!(s.physics.answered(id).telegraph, EngineOrder::Full);
    assert_eq!(s.physics.pending_orders(id).count(), 0);
    // The rudder then goes over at the steering rate, not at once.
    assert!(s.physics.helm(id).rudder < 0.3);

    // Switched off (tools, an AI boat): at once, no acknowledgement.
    s.physics.set_crew_orders(false);
    let before = events.len();
    step(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Slow))],
        &mut events,
    );
    assert_eq!(s.physics.helm(id).telegraph, EngineOrder::Slow);
    assert!(acknowledged(&events[before..]).is_empty());
}

// ---------------------------------------------------------------------------------------
// Observed curves of the stock Type VIIC (observed by an agent playing the original stock
// game (2026-12-12); `notes/observed/handling/orders.md`, `notes/observed/handling/diving.md`). Times are
// from the key press, so the crew's delays count. The gauges show whole knots, metres and
// degrees, hence the tolerances.

/// The recorded crash dive from 10 kt (`notes/observed/handling/diving.md`: gauge 6, 6, 7, 8,
/// 13 m at about 5 s steps) is the same with the deck gun and flak manned: nothing holds
/// the dive for the deck (the observer, 2026-12-14: "same with or without guns manned").
#[test]
fn the_recorded_crash_dive_with_and_without_guns_manned() {
    use opensh_sim::guns::{GunCommand, GunParams, GunStation};
    let times = [0.1, 5.2, 10.3, 15.3, 20.6];
    let observed = [6.0, 6.0, 7.0, 8.0, 13.0];
    let mut runs = Vec::new();
    for guns in [false, true] {
        let (mut s, id) = sub_world(Body {
            speed: 10.0 * KNOT,
            ..Body::default()
        });
        s.physics.set_crew_orders(true);
        if guns {
            s.guns.set_mounts(
                id,
                vec![
                    std::sync::Arc::new(GunParams::stand_in_deck_gun()),
                    std::sync::Arc::new(GunParams::stand_in_flak()),
                ],
            );
        }
        let man: Vec<Order> = [GunStation::Deck, GunStation::Flak]
            .into_iter()
            .filter(|_| guns)
            .map(|station| {
                order(
                    id,
                    Command::Guns(GunCommand::Man {
                        station,
                        manned: true,
                    }),
                )
            })
            .chain([order(id, Command::Speed(10.0 * KNOT))])
            .collect();
        run(&mut s, &man, 2.0);
        assert_eq!(
            opensh_sim::guns::station_views(&s, id)
                .iter()
                .filter(|v| v.manned)
                .count(),
            if guns { 2 } else { 0 }
        );
        s.bodies[id.index()].speed = 10.0 * KNOT;
        barham_residual_water(&mut s, id);
        let keel = |s: &SimState| viic_at(5.8, 4.8).keel_depth(&s.bodies[id.index()]);
        let crash = sample_at(&mut s, &[order(id, Command::CrashDive)], &times, keel);
        check_series(
            if guns {
                "crash dive from 10 kt, guns manned, m"
            } else {
                "crash dive from 10 kt, m"
            },
            &times,
            &observed,
            &crash,
            // Round 4's force model (twoteam/diving_spec_two_team.md 3.1, 9.4 (A)) goes
            // under about 5 m behind this run from 20 s on (was within 3.5 m); the gap is
            // kept in `notes/observed/handling/diving.md` and asked.
            6.5,
        );
        runs.push(crash);
    }
    for (a, b) in runs[0].iter().zip(&runs[1]) {
        assert!((a - b).abs() < 0.05, "guns change the dive: {a:.2} {b:.2}");
    }
}

/// Runs `s` with the crew's delays on, sampling `f` at each of `times` (s after the
/// orders, which go in at t = 0).
fn sample_at<T>(
    s: &mut SimState,
    orders: &[Order],
    times: &[f64],
    mut f: impl FnMut(&SimState) -> T,
) -> Vec<T> {
    let mut events = Vec::new();
    let mut out = Vec::new();
    let mut t = 0.0;
    step(s, orders, &mut events);
    t += 1.0 / TICKS_PER_SECOND as f64;
    for &at in times {
        while t + 1e-9 < at {
            step(s, &[], &mut events);
            t += 1.0 / TICKS_PER_SECOND as f64;
        }
        out.push(f(s));
    }
    out
}

/// Prints observed against modelled and checks each within `tol`.
fn check_series(name: &str, times: &[f64], observed: &[f64], model: &[f64], tol: f64) {
    let mut worst: f64 = 0.0;
    for ((t, o), m) in times.iter().zip(observed).zip(model) {
        println!("{name}: t {t:6.1} s observed {o:6.1} model {m:6.2}");
        worst = worst.max((m - o).abs());
    }
    println!("{name}: worst difference {worst:.2} (tolerance {tol})");
    for ((t, o), m) in times.iter().zip(observed).zip(model) {
        assert!(
            (m - o).abs() <= tol,
            "{name} at {t} s: observed {o}, model {m:.2}"
        );
    }
}

/// Ahead flank from 1 kt surfaced in a seaway (`notes/observed/handling/orders.md`): nothing for 2.2 s, the
/// telegraph answered by 3.2 s, 3 kt at 4.3 s, then about a knot a second to 10 kt, 13 kt at
/// 16.5 s, and 14-16 kt (mean 15.1) from 47 s on, the depth gauge swinging 4-6 m. The same
/// boat in a calm sea is 1-2 kt faster from 6 s on and makes the data's 17 kt
/// ([`observed_flank_from_rest_calm`]). No rule takes way in waves
/// (twoteam/behaviour_spec_two_team.md 1.12 (A)): the hull's own forces do, each section's
/// resistance by its own keel below the local wave surface and the screws out of the water
/// (1.12, round 9), so the model in the head sea ([`SEAWAY_WIND`]) holds 14.9-16.1 kt (16.8
/// kt before the sections met the waves); the series is printed and checked one way: never
/// more than a knot slower than observed.
#[test]
fn observed_flank_acceleration_surfaced() {
    let (mut s, id) = sub_world(Body {
        speed: 1.0 * KNOT,
        ..Body::default()
    });
    s.sea = opensh_sim::sea::Sea::new(
        opensh_ocean::SeaState::wind(SEAWAY_WIND, opensh_sim::sea::wind_direction(180.0)),
        7,
        opensh_sim::sea::WaveConfig::default(),
    );
    s.physics.set_crew_orders(true);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        0.0,
    );
    // Drop the stop order's answer: the boat coasts at 1 kt with the engines stopped.
    s.physics.set_crew_orders(false);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        0.0,
    );
    s.bodies[id.index()].speed = 1.0 * KNOT;
    s.physics.set_crew_orders(true);
    let times = [
        1.1, 2.2, 3.2, 4.3, 5.3, 6.4, 7.5, 8.6, 9.7, 10.8, 11.9, 13.0, 14.1, 15.3, 16.5,
    ];
    let observed = [
        1.0, 1.0, 1.0, 3.0, 5.0, 6.0, 8.0, 9.0, 10.0, 10.0, 11.0, 11.0, 12.0, 12.0, 13.0,
    ];
    let mut telegraph = Vec::new();
    let model = sample_at(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        &times,
        |s| {
            telegraph.push((
                s.physics.helm(id).telegraph,
                s.physics.answered(id).telegraph,
            ));
            s.bodies[id.index()].speed / KNOT
        },
    );
    check_not_slower("flank surfaced, kt", &times, &observed, &model, 1.0);
    // The ordered telegraph shows flank from the key; the engine room answers between
    // 2.2 and 3.2 s (observed).
    assert!(telegraph.iter().all(|t| t.0 == EngineOrder::Flank));
    assert_eq!(telegraph[1].1, EngineOrder::Stop, "answered before 2.2 s");
    assert_eq!(telegraph[2].1, EngineOrder::Flank, "not answered by 3.2 s");
    // Every 15.1 s from 16.5 s on: the observed boat swung by a knot about its mean.
    let times: Vec<f64> = (1..16).map(|i| 15.1 * i as f64).collect();
    let observed = [
        14.0, 15.0, 15.0, 15.0, 16.0, 15.0, 16.0, 16.0, 15.0, 16.0, 14.0, 14.0, 15.0, 15.0, 15.0,
    ];
    let later = sample_at(&mut s, &[], &times, |s| s.bodies[id.index()].speed / KNOT);
    let shown: Vec<f64> = times.iter().map(|t| t + 16.5).collect();
    check_not_slower("flank in a seaway, kt", &shown, &observed, &later, 1.0);
    assert!(later.iter().all(|&v| v <= 17.0 + 1e-9));
}

/// Prints observed against modelled and checks the model is never more than `tol` slower.
fn check_not_slower(name: &str, times: &[f64], observed: &[f64], model: &[f64], tol: f64) {
    for ((t, o), m) in times.iter().zip(observed).zip(model) {
        println!("{name}: t {t:6.1} s observed {o:6.1} model {m:6.2}");
        assert!(*m >= o - tol, "{name} at {t} s: observed {o}, model {m:.2}");
    }
}

/// Wind (m/s) of the head sea in [`observed_flank_acceleration_surfaced`] (once fitted to a
/// wave speed loss of our own, since removed).
const SEAWAY_WIND: f64 = 11.2;

/// Ahead flank from a complete standstill, surfaced in a calm sea (`notes/observed/handling/orders.md`): 0 kt to
/// 2.2 s, 1 kt at 3.2 s, about 2 kt/s to 10 kt, 13 kt at 12.8 s, 15 kt at 18.1 s, 16 kt at
/// 31.5 s and the data's 17 kt from 41.5 s to 203 s.
#[test]
fn observed_flank_from_rest_calm() {
    let (mut s, id) = sub_world(Body::default());
    s.physics.set_crew_orders(true);
    let times = [
        1.1, 2.2, 3.2, 4.3, 5.4, 6.4, 7.5, 8.5, 9.6, 10.7, 11.7, 12.8, 13.9, 14.9, 16.0, 17.1,
        18.1, 19.2, 20.3, 21.3, 31.5, 41.5, 51.6, 61.7, 71.8, 81.9, 92.0, 102.0, 112.1, 122.2,
        132.3, 142.3, 152.4, 162.5, 172.6, 182.6, 192.7, 202.8,
    ];
    let mut observed = vec![
        0.0, 0.0, 1.0, 3.0, 5.0, 7.0, 8.0, 10.0, 10.0, 11.0, 12.0, 13.0, 13.0, 13.0, 14.0, 14.0,
        15.0, 15.0, 15.0, 15.0, 16.0,
    ];
    observed.resize(times.len(), 17.0);
    let mut answered = Vec::new();
    let model = sample_at(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        &times,
        |s| {
            answered.push(s.physics.answered(id).telegraph);
            s.bodies[id.index()].speed / KNOT
        },
    );
    check_series("flank from rest, kt", &times, &observed, &model, 1.0);
    assert_eq!(answered[1], EngineOrder::Stop, "answered before 2.2 s");
    assert_eq!(answered[2], EngineOrder::Flank, "not answered by 3.2 s");
    assert!(model.iter().all(|&v| v <= 17.0 + 1e-9));
}

/// Hard to port at flank, then amidships (`notes/observed/handling/orders.md`): the readout still at the old angle
/// at 2.6-2.7 s, then about 10°/s, hard over at 40°.
#[test]
fn observed_rudder_timing() {
    let (mut s, id) = sub_world(Body {
        speed: 15.0 * KNOT,
        ..Body::default()
    });
    s.physics.set_crew_orders(true);
    let deg = |s: &SimState| -s.physics.helm(id).rudder.to_degrees();
    // The observer's runs (2026-12-12, `notes/observed/handling/handling-response.md`) put the first movement at
    // 4-5 s (`orders::ACK_HELM` 4 s) where the agent saw 2.7 s: the agent's series is
    // checked for the rate, shifted by the difference.
    let shift = opensh_sim::physics::orders::ACK_HELM - 2.7;
    let times = [0.7, 1.4, 2.0, 2.7, 3.3, 4.0, 4.7, 5.3, 6.0, 6.6, 7.3, 7.9].map(|t| t + shift);
    let observed = [
        0.0, 0.0, 0.0, 0.0, 6.0, 12.0, 19.0, 25.0, 32.0, 38.0, 40.0, 40.0,
    ];
    let port = sample_at(
        &mut s,
        &[order(id, Command::Rudder(-model::MAX_RUDDER))],
        &times,
        deg,
    );
    check_series("hard to port, °", &times, &observed, &port, 2.0);
    run(&mut s, &[], 10.0);
    let times = [0.7, 1.4, 2.0, 2.6, 3.3, 4.0, 4.7, 5.4, 6.1, 6.8, 7.5].map(|t| t + shift);
    let observed = [
        40.0, 40.0, 40.0, 40.0, 35.0, 28.0, 21.0, 15.0, 8.0, 1.0, 0.0,
    ];
    let mid = sample_at(&mut s, &[order(id, Command::Rudder(0.0))], &times, deg);
    check_series("amidships, °", &times, &observed, &mid, 2.0);
}

/// Surfacing from periscope depth at 4 kt with all stop (`notes/observed/handling/orders.md`): 12, 12, 9, 6 m at
/// 0-30 s, then riding at 6 m for at least 30 s. The gauge reads the keel (surfaced in calm
/// water the draught, 4.5 m, shown 5): the freshly surfaced boat of the original rides
/// about 1-1.5 m lower than that for a minute or more (the observer, 2026-12-13: the datum;
/// `documentation/simulation/depth.md`, "Depth datum"), ours 0.4 m (the exhaust share).
#[test]
fn observed_surfacing_from_periscope_depth() {
    let p = viic_at(5.8, 4.8);
    let (mut s, id) = sub_world(Body {
        position: DVec3::new(0.0, -p.depths.reference_depth(12.0), 0.0),
        speed: 4.0 * KNOT,
        ..Body::default()
    });
    s.physics.set_crew_orders(true);
    let times = [10.2, 20.3, 30.4, 40.4, 50.5, 60.6];
    let observed = [12.0, 9.0, 6.0, 6.0, 6.0, 6.0];
    let model = sample_at(
        &mut s,
        &[
            order(id, Command::Telegraph(EngineOrder::Stop)),
            order(id, Command::Depth(0.0)),
        ],
        &times,
        |s| p.keel_depth(&s.bodies[id.index()]),
    );
    check_series(
        "surfacing from periscope depth, m",
        &times,
        &observed,
        &model,
        // The depth order now acts after the planes' 7.2 s dead time (2 s sooner than
        // before, the observer's runs): the model is up about 2 s early.
        2.5,
    );
}

/// The recorded surfacing (the agent's run, `notes/observed/handling/diving.md`): from 12 m
/// at 4 kt, surface and ahead full; the gauge read 12, 11, 8, 7, 6, 6, 6 m every 10 s. She
/// is back at her normal waterline within about 30-40 s of the order and stays there,
/// anything left under about 0.5 m (the observer, 2026-12-13,
/// `notes/observed/handling/surfacing.md`). Checked: the keel rounded as the gauge shows it
/// within 1 m of each reading from 40 s on, and within 0.5 m of the trim from 110 s on (the
/// specification's blow rates), at Full and stopped.
#[test]
fn surfacing_back_at_trim_within_forty_seconds() {
    let observed = [12.0, 11.0, 8.0, 7.0, 6.0, 6.0, 6.0];
    for telegraph in [EngineOrder::Full, EngineOrder::Stop] {
        let p = viic_at(5.8, 4.8);
        let (mut s, id) = sub_world(Body {
            position: DVec3::new(0.0, -p.depths.reference_depth(12.0), 0.0),
            speed: 4.0 * KNOT,
            ..Body::default()
        });
        s.physics.set_crew_orders(true);
        let times: Vec<f64> = (1..=26).map(|i| 5.0 * i as f64).collect();
        let run = sample_at(
            &mut s,
            &[
                order(id, Command::Depth(0.0)),
                order(id, Command::Telegraph(telegraph)),
            ],
            &times,
            |s| {
                let b = &s.bodies[id.index()];
                (b.depth(), p.keel_depth(b), s.physics.main_flooded(id))
            },
        );
        for (t, (d, k, f)) in times.iter().zip(&run) {
            println!(
                "surfacing at {telegraph:?}: t {t:5.1} s gauge {:2.0} m (keel {k:5.2}), below \
                 the trim {d:5.2} m, tanks {f:.2}",
                k.round()
            );
        }
        if telegraph == EngineOrder::Full {
            // From 40 s the gauge within a metre of the 6 m read; before, while she is still
            // coming up, within the 3 m of `observed_crash_dive_and_periscope_depth` (ours
            // is up a few seconds early on the specification's planes).
            for (i, o) in observed.iter().enumerate().skip(1) {
                let keel = run[2 * i - 1].1;
                let tol = if i >= 4 { 1.0 } else { 3.0 };
                assert!(
                    (keel.round() - o).abs() <= tol,
                    "at {} s: keel {keel:.2}, observed {o}",
                    10 * i
                );
            }
        }
        // The observer's 30-40 s back at the waterline yields to the specification's ordinary
        // blow (twoteam/diving_spec_two_team.md 5.1 (A): air at 12 atm, about 700 l/s near
        // the surface, stopped while the diesels' exhaust gives more than 300 l/s, which
        // blows 800 l/s at their full throttle) and the reserve's band (4.1 (A): she rides
        // her tanks' share of the band between the two draughts, 1.6 m on a VIIC): she rides
        // about 1 m low at 40 s at Full and is within 0.5 m of her waterline by about 120 s
        // (recorded in `notes/observed/handling/surfacing.md`, "Specification used").
        for (t, (d, _, _)) in times.iter().zip(&run) {
            if *t >= 125.0 {
                assert!(*d <= 0.5, "{telegraph:?}: {d:.2} m low at {t} s");
            }
        }
    }
}

/// The agent's run (`notes/observed/handling/diving.md`): surface and ahead full from 12 m at 4 kt (12, 11, 8, 7,
/// 6, 6, 6 m every 10 s), then a crash dive surfaced at 10 kt, then periscope depth from
/// 58 m. The crash dive starts as the recording's boat was, riding low on the water still in
/// her tanks ([`barham_flood`]).
#[test]
fn observed_crash_dive_and_periscope_depth() {
    let p = viic_at(5.8, 4.8);
    let (mut s, id) = sub_world(Body {
        position: DVec3::new(0.0, -p.depths.reference_depth(12.0), 0.0),
        speed: 4.0 * KNOT,
        ..Body::default()
    });
    s.physics.set_crew_orders(true);
    let keel = |s: &SimState| viic_at(5.8, 4.8).keel_depth(&s.bodies[id.index()]);
    let times = [10.1, 20.3, 30.5, 40.5, 50.6, 60.7];
    let observed = [11.0, 8.0, 7.0, 6.0, 6.0, 6.0];
    let up = sample_at(
        &mut s,
        &[
            order(id, Command::Depth(0.0)),
            order(id, Command::Telegraph(EngineOrder::Full)),
        ],
        &times,
        keel,
    );
    // 3 m: with the specification's planes (twoteam/diving_spec_two_team.md 3.2, 1.5)
    // she reaches the surfaced draught about 2.8 m ahead of the record at 20 s (was 2.5).
    check_series(
        "surface and ahead full from 12 m, m",
        &times,
        &observed,
        &up,
        3.0,
    );
    // The crash dive 66.1 s after the surface order (game time 152.4 s against 86.3 s,
    // the run's `times.txt`), at the observed 10 kt, as she was then: gauge 6 m, water
    // still in the tanks (ours are dry by now, [`BARHAM_FLOOD`]).
    run(&mut s, &[], 66.1 - 60.7);
    s.bodies[id.index()].speed = 10.0 * KNOT;
    barham_residual_water(&mut s, id);
    let times = [
        0.1, 5.2, 10.3, 15.3, 20.6, 25.8, 30.9, 36.0, 41.2, 46.2, 51.3, 56.3, 61.4,
    ];
    let observed = [
        6.0, 6.0, 7.0, 8.0, 13.0, 18.0, 24.0, 29.0, 35.0, 41.0, 47.0, 53.0, 58.0,
    ];
    let mut speeds = Vec::new();
    let mut pitch: f64 = 0.0;
    let crash = sample_at(&mut s, &[order(id, Command::CrashDive)], &times, |s| {
        speeds.push(s.bodies[id.index()].speed / KNOT);
        pitch = pitch.min(s.bodies[id.index()].pitch);
        keel(s)
    });
    // The flood time is fitted to the clean crash dives (`notes/observed/handling/diving.md`,
    // "Crash dives from speed"); from the recorded start state this run is within about
    // 2 m (ours a little deep from 15 s on).
    // Round 4's force model goes under about 5 m behind from 20 s on (was within 3.5 m;
    // twoteam/diving_spec_two_team.md 3.1, 9.4 (A); the gap kept in the note and asked).
    check_series("crash dive from 10 kt, m", &times, &observed, &crash, 6.5);
    let obs_speed = [
        10.0, 10.0, 10.0, 9.0, 7.0, 6.0, 6.0, 6.0, 7.0, 7.0, 7.0, 7.0, 7.0,
    ];
    // The model starts on the diesels at the telegraph's Ahead Full, so she gains about a
    // knot until the crash dive is answered (the recording's boat, riding low, held 10).
    for (t, (o, m)) in times.iter().zip(obs_speed.iter().zip(&speeds)) {
        println!("crash dive from 10 kt: t {t:5.1} s observed {o:4.1} kt model {m:5.2} kt");
    }
    let last = *speeds.last().unwrap();
    assert!(speeds[0] >= 9.5 && (7.0..8.2).contains(&last), "{last}");
    // The recording bleeds way from 15 s (9, 7, 6, 6 kn at 15-31 s); with the engines' line
    // at the submerged draught + 1.5 m (twoteam/diving_spec_two_team.md 4.1 (A), which
    // wins over the observation) the diesels drive about 5 s longer and the way goes
    // later: not asserted, printed above (an open question for the analysis team). Once
    // on the motors she makes the recording's speed again.
    // The planes' drag is part of their force (twoteam/diving_spec_two_team.md 9.3 (A),
    // round 4): full over in the crash dive they take about 2 kn more way off than the
    // recording shows at 31-36 s (kept in the note and asked).
    for (o, m) in obs_speed[6..8].iter().zip(&speeds[6..8]) {
        assert!((m - o).abs() <= 2.0, "observed {o} kn, model {m:.2} kn");
    }
    println!("crash dive: hull {:.1}°", pitch.to_degrees());
    assert!(pitch >= -vertical::ORDERED_PITCH - 1e-9);

    let times = [
        0.1, 5.2, 10.2, 15.3, 20.5, 25.6, 30.6, 35.7, 40.7, 45.8, 50.8, 56.2, 61.3, 66.5, 71.6,
        76.8, 82.1, 87.2, 92.4,
    ];
    let observed = [
        58.0, 62.0, 64.0, 65.0, 62.0, 58.0, 52.0, 46.0, 40.0, 34.0, 28.0, 22.0, 19.0, 16.0, 15.0,
        14.0, 14.0, 13.0, 13.0,
    ];
    let mut up: f64 = 0.0;
    let rise = sample_at(
        &mut s,
        &[order(id, Command::Depth(p.depths.periscope))],
        &times,
        |s| {
            up = up.max(s.bodies[id.index()].pitch);
            keel(s)
        },
    );
    // Her crash dive was levelling off at 58 m (1.0 m/s); until the planes take the new
    // order the planesmen go on levelling her off for the crash depth, so she sinks on 7 m
    // (62, 64, 65 m) and turns. Ours is 2 m deeper at the order and turns at about 67 m
    // (within 2.7 m throughout). The hold at 13 m against the data's 12 m is within the
    // gauge's rounding of an unknown offset (open in `notes/observed/handling/diving.md`).
    // Round 4's force model (twoteam/diving_spec_two_team.md 3.1, 3.3, 9.4 (A)) turns at
    // about 64 m but climbs about 6 s behind, up to 8.4 m off at 30-50 s (was within 5 m);
    // round 6's hull (twoteam/answers_round6_hull.md) turns at about 67 m and is up to 9.6 m
    // off at 30-45 s; kept in the note and asked.
    check_series(
        "crash dive, then periscope depth, m",
        &times,
        &observed,
        &rise,
        10.0,
    );
    // 14° is ordered, not a cap; the resistance ahead's moment helps the stern planes in a
    // rise (twoteam/diving_spec_two_team.md 3.3 (A), round 6).
    assert!(up.to_degrees() <= 15.5, "{}", up.to_degrees());
}

/// From periscope depth at flank (7.6 kt; the crash dive's flank still rung): dive deep,
/// hold the depth at 139 m, 5.1 s later surface (`notes/observed/handling/diving.md`). Steady 1.2 m/s down and up;
/// the boat goes on down for about 10 s after the hold order and turns round in about 20 s.
#[test]
fn observed_dive_deep_and_surface() {
    let p = viic_at(5.8, 4.8);
    let (mut s, id) = sub_world(Body {
        position: DVec3::new(0.0, -p.depths.reference_depth(13.0), 0.0),
        speed: 7.6 * KNOT,
        ..Body::default()
    });
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        1.0,
    );
    s.physics.set_crew_orders(true);
    let keel = |s: &SimState| viic_at(5.8, 4.8).keel_depth(&s.bodies[id.index()]);
    let times = [
        5.3, 10.4, 15.6, 21.0, 26.2, 31.5, 36.7, 41.8, 47.0, 52.1, 57.3, 62.3, 67.4, 72.5, 77.8,
        82.8, 88.0, 93.1, 98.1, 103.2, 108.2, 113.3, 118.4, 123.6,
    ];
    let observed = [
        13.0, 12.0, 14.0, 17.0, 22.0, 28.0, 34.0, 40.0, 46.0, 53.0, 59.0, 65.0, 71.0, 77.0, 84.0,
        90.0, 96.0, 102.0, 108.0, 114.0, 120.0, 127.0, 133.0, 139.0,
    ];
    let dive = sample_at(
        &mut s,
        &[order(id, Command::Depth(p.depths.max))],
        &times,
        keel,
    );
    check_series(
        "dive from periscope depth, m",
        &times,
        &observed,
        &dive,
        // The planes' dead time is fitted to the observer's maintain-depth runs (7.2 s from
        // the key, `notes/observed/handling/handling-response.md`); this agent's dive started about 2 s later.
        // Round 4's force model sinks about 5 m behind at 80 s (was within 4.5 m;
        // twoteam/diving_spec_two_team.md 3.1, 9.4 (A); kept in the note and asked). Round
        // 6's hull starts down about 5 s later and then sinks at the recorded 1.2 m/s, about
        // 8 m behind from 60 s on.
        8.5,
    );
    // The hold order ("current depth 139 m") 0.1 s after the last sample.
    // The model's dive runs a few metres ahead (above), so the rest is compared as depth
    // changes from where it then is.
    run(&mut s, &[], 0.1);
    let at = keel(&s);
    let hold = sample_at(&mut s, &[order(id, Command::Depth(at))], &[5.0], |s| {
        keel(s) - at + 139.0
    });
    check_series("hold at 139 m, m", &[5.0], &[145.0], &hold, 3.0);
    let offset = keel(&s) - hold[0];

    let times = [
        0.0, 5.1, 10.2, 15.4, 20.4, 25.5, 30.5, 35.6, 40.6, 45.7, 50.7, 55.8, 60.8, 65.9, 70.9,
        76.0, 81.1, 86.1, 91.2, 96.3, 101.3, 106.4, 111.4, 116.5, 121.7,
    ];
    let observed = [
        145.0, 151.0, 157.0, 160.0, 160.0, 157.0, 152.0, 146.0, 140.0, 134.0, 127.0, 121.0, 115.0,
        109.0, 103.0, 96.0, 90.0, 84.0, 77.0, 71.0, 65.0, 59.0, 52.0, 46.0, 39.0,
    ];
    let mut up: f64 = 0.0;
    let surface = sample_at(&mut s, &[order(id, Command::Depth(0.0))], &times, |s| {
        up = up.max(s.bodies[id.index()].pitch);
        keel(s) - offset
    });
    // Round 4's force model (twoteam/diving_spec_two_team.md 3.1, 3.3, 9.4 (A)) turns about
    // 6 s later and 5 m deeper than the recording and then climbs a little slower (1.18
    // against 1.24 m/s), ending about 18 m behind (was within 4 m with the path caps);
    // kept in `notes/observed/handling/diving.md` and asked. Round 6's hull
    // (twoteam/answers_round6_hull.md) turns about 10 s later and 9 m deeper and then climbs
    // at the recorded 1.2 m/s, about 20 m behind.
    check_series("surfacing from 145 m, m", &times, &observed, &surface, 21.5);
    // 14° is ordered, not a cap; the resistance ahead's moment helps the stern planes in a
    // rise (twoteam/diving_spec_two_team.md 3.3 (A), round 6).
    assert!(up.to_degrees() <= 15.5, "{}", up.to_degrees());
}

/// An ordered speed is held (within 0.1 kt after 120 s), submerged and surfaced, at low
/// speeds as well as high: the constant-power start and the throttle rate change only how
/// fast the speed is reached, not where it settles.
#[test]
fn ordered_speed_is_held_at_low_and_high_speeds() {
    for (kt, depth) in [
        (1.0, 60.0),
        (2.0, 60.0),
        (4.0, 60.0),
        (7.0, 60.0),
        (2.0, 0.0),
        (3.0, 0.0),
        (10.0, 0.0),
        (15.0, 0.0),
    ] {
        // From the ordered speed itself after 120 s; from rest the approach is slow at low
        // speeds (quadratic drag: the thrust for 2 kt surfaced is small), so give it 15 min.
        for (start, settle) in [(0.0, 900.0), (kt, 120.0)] {
            let (mut s, id) = sub_world(Body {
                position: DVec3::new(0.0, -depth, 0.0),
                speed: start * KNOT,
                ..Body::default()
            });
            run(&mut s, &[order(id, Command::Speed(kt * KNOT))], settle);
            for _ in 0..6 {
                run(&mut s, &[], 10.0);
                let v = s.bodies[id.index()].speed / KNOT;
                assert!(
                    (v - kt).abs() < 0.1,
                    "ordered {kt} kt at {depth} m from {start} kt: {v:.3} kt"
                );
            }
        }
    }
}

/// Heading change (rad) after `seconds` with the rudder hard over, from `kt` knots
/// (surfaced, or at 30 m keel) with the telegraph at `telegraph`.
fn swing(kt: f64, telegraph: EngineOrder, submerged: bool, seconds: f64) -> (f64, f64) {
    let depth = if submerged {
        viic_at(5.8, 4.8).depths.reference_depth(30.0)
    } else {
        0.0
    };
    let (mut s, id) = world(
        ClassParams::Submarine(viic_with_rudder()),
        UnitKind::Submarine,
        Body {
            speed: kt * KNOT,
            position: DVec3::new(0.0, -depth, 0.0),
            ..Body::default()
        },
    );
    let mut orders = vec![
        order(id, Command::Telegraph(telegraph)),
        order(id, Command::Rudder(model::MAX_RUDDER)),
    ];
    if submerged {
        orders.push(order(id, Command::Depth(30.0)));
    }
    run(&mut s, &orders, seconds);
    let b = s.bodies[id.index()];
    (b.heading.min(2.0 * PI - b.heading), b.speed / KNOT)
}

/// The observer's helm (2026-12-12): the rudder sits in the screws' wash. Kicking the screws
/// with the rudder over swings a boat at rest or barely moving at once; drifting on stopped
/// screws she barely answers.
#[test]
fn kicking_the_screws_swings_her() {
    for submerged in [false, true] {
        let (kicked, v_kick) = swing(0.0, EngineOrder::Flank, submerged, 10.0);
        let (drift, v_drift) = swing(1.0, EngineOrder::Stop, submerged, 10.0);
        let (still, _) = swing(0.0, EngineOrder::Stop, submerged, 10.0);
        println!(
            "{}: 10 s hard over, kicked from rest {:.1}° ({v_kick:.1} kt), drifting at 1 kt on \
             stopped screws {:.2}° ({v_drift:.1} kt), at rest {:.2}°",
            if submerged { "30 m" } else { "surfaced" },
            kicked.to_degrees(),
            drift.to_degrees(),
            still.to_degrees()
        );
        // The rudder's law (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A)): `c(1 + |c|)`
        // is near linear at a knot and the screws' wash × `prop_fact` 0.05 is small, so she
        // swings about a degree in 10 s drifting and 5-13° kicked (the observer's "barely
        // answers" kept in `notes/observed/handling/handling-response.md`).
        assert!(kicked > 4.0 * drift && kicked > 2.0_f64.to_radians());
        assert!(drift < 1.5_f64.to_radians() && still == 0.0);
    }
}

/// Astern the rudder turns her the other way: the rudder's law takes the speed ahead, negative
/// astern (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A); astern A?). The screws' race
/// passes the rudder only ahead, so backing while she still runs ahead turns her less than
/// the screws ahead at that speed (the lift alone at her falling speed, no wash).
#[test]
fn astern_rudder_is_weak() {
    let rate = |kt: f64, telegraph| {
        let (mut s, id) = world(
            ClassParams::Submarine(viic_with_rudder()),
            UnitKind::Submarine,
            Body {
                speed: kt * KNOT,
                ..Body::default()
            },
        );
        run(
            &mut s,
            &[
                order(id, Command::Telegraph(telegraph)),
                order(id, Command::Rudder(model::MAX_RUDDER)),
            ],
            8.0,
        );
        let b = s.bodies[id.index()];
        (b.turn_rate, b.speed / KNOT)
    };
    let (ahead, _) = rate(6.8, EngineOrder::Slow);
    let (astern, v_astern) = rate(-4.4, EngineOrder::SlowAstern);
    let (backing, v_backing) = rate(6.8, EngineOrder::FullAstern);
    println!(
        "turn rate hard over: ahead slow {:.2}°/s, astern slow {:.2}°/s ({v_astern:.1} kt), \
         backing from 6.8 kt {:.2}°/s ({v_backing:.1} kt)",
        ahead.to_degrees(),
        astern.to_degrees(),
        backing.to_degrees()
    );
    // Astern: turning the other way (the flow comes from aft).
    assert!(astern < 0.0);
    // Backing while running ahead: weaker than ahead at that speed.
    assert!(backing < ahead);
}

/// The stern planes sit in the screws' wash, the bow planes do not: at 1 kt a boat with
/// her screws turning pitches to a depth order almost at once; drifting on stopped screws
/// she barely answers the planes.
#[test]
fn stern_planes_answer_the_screws() {
    let pitch = |telegraph| {
        let (mut s, id) = sub_world(Body {
            speed: 1.0 * KNOT,
            position: DVec3::new(0.0, -viic_at(5.8, 4.8).depths.reference_depth(30.0), 0.0),
            ..Body::default()
        });
        run(
            &mut s,
            &[
                order(id, Command::Telegraph(telegraph)),
                order(id, Command::Depth(60.0)),
            ],
            5.0,
        );
        let b = s.bodies[id.index()];
        (-b.pitch.to_degrees(), b.speed / KNOT)
    };
    let (turning, v_turning) = pitch(EngineOrder::Standard);
    let (stopped, v_stopped) = pitch(EngineOrder::Stop);
    println!(
        "5 s after a dive order at 1 kt: screws at standard {turning:.1}° down \
         ({v_turning:.1} kt), stopped {stopped:.2}° ({v_stopped:.1} kt)"
    );
    // The screws' wash on the stern planes is thrust × `prop_fact` (0.05 on the VIIC) ×
    // sin δ (twoteam/diving_spec_two_team.md 3.1 (A), round 4): at 1 kt it pitches her
    // several times as fast as the bare planes, about ½° in 5 s (more than 3° with the
    // wash fitted before). Round 6's pitch inertia (the whole mass, nothing halved,
    // twoteam/answers_round6_hull.md) halves it: about ¼°.
    assert!(
        turning > 0.15 && turning > 3.0 * stopped,
        "{turning} {stopped}"
    );
}

/// What the plant does at one moment ([`changeover_series`]).
#[derive(Debug, Clone, Copy)]
struct Plant {
    diesels: bool,
    motors: bool,
    diesel_power: f64,
    shaft_rpm: f64,
    kn: f64,
}

fn plant(s: &SimState, id: UnitId) -> Plant {
    Plant {
        diesels: s.physics.diesels_running(id),
        motors: s.physics.motors_engaged(id),
        diesel_power: s.physics.diesel_power(id),
        shaft_rpm: s.physics.shaft_rpm(id),
        kn: s.bodies[id.index()].speed / KNOT,
    }
}

/// Runs `s` until her keel passes the engines' line (down when `down`;
/// `SubmarineParams::engines_line`, twoteam/diving_spec_two_team.md 4.1 (A)), then samples
/// the plant at `times` after the crossing.
fn changeover_series(s: &mut SimState, id: UnitId, down: bool, times: &[f64]) -> Vec<Plant> {
    let mut events = Vec::new();
    let below = |s: &SimState| {
        let ClassParams::Submarine(p) = &s.class_of(id).params else {
            return false;
        };
        p.depths.keel_depth(s.bodies[id.index()].depth()) > p.engines_line()
    };
    let mut t = 0.0;
    while below(s) != down {
        step(s, &[], &mut events);
        t += 1.0 / TICKS_PER_SECOND as f64;
        assert!(t < 120.0, "never crossed SurfaceDepth");
    }
    let mut out = Vec::new();
    let mut t = 0.0;
    for &at in times {
        while t + 1e-9 < at {
            step(s, &[], &mut events);
            t += 1.0 / TICKS_PER_SECOND as f64;
        }
        out.push(plant(s, id));
    }
    out
}

/// Diving from the surface (the observer, 2026-12-14, `notes/observed/handling/dive-sequence.md`;
/// the times *estimates*), the clock from the keel passing `SurfaceDepth` (data, 5.8 m):
/// the diesels at full power, fading to none by 4 s, the shafts a second behind and almost
/// still by 8 s; nothing engaged from 8 to 13 s; the motors at 13 s at the telegraph's
/// setting and the shafts at the motors' revolutions by 16 s (`eng_rpm` 480 / 290).
#[test]
fn changeover_diving_fades_waits_and_engages_the_motors() {
    let (mut s, id) = sub_world(Body::default());
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Standard))],
        90.0,
    );
    let flank = plant(&s, id);
    run(&mut s, &[order(id, Command::Depth(40.0))], 0.05);
    let times = [0.05, 4.0, 7.5, 8.1, 12.9, 13.1, 16.0];
    let tl = changeover_series(&mut s, id, true, &times);
    for (t, p) in times.iter().zip(&tl) {
        println!("dive at standard, {t:4.1} s after SurfaceDepth: {p:?}");
    }
    let share = s.physics.throttle(id);
    let [at0, at4, at7, at8, at12, at13, at16] = tl[..] else {
        unreachable!()
    };
    assert!(at0.diesels && at0.diesel_power > 0.98, "{at0:?}");
    assert!((at0.shaft_rpm - flank.shaft_rpm).abs() < 0.05 * flank.shaft_rpm);
    assert!(flank.shaft_rpm > 0.7 * 480.0);
    assert!(at4.diesels && at4.diesel_power < 1e-9 && at4.shaft_rpm < 0.4 * at0.shaft_rpm);
    assert!(
        at7.diesels && at7.shaft_rpm < 0.03 * at0.shaft_rpm,
        "{at7:?}"
    );
    for p in [at8, at12] {
        assert!(!p.diesels && !p.motors && p.shaft_rpm < 3.0, "{p:?}");
    }
    assert!(at13.motors && !at13.diesels);
    assert!(
        at16.shaft_rpm > 0.9 * share * 290.0 && at16.shaft_rpm < 1.01 * 290.0,
        "{at16:?}"
    );
    // She coasts and bleeds speed while nothing drives her.
    assert!(at12.kn < at0.kn - 1.0, "{at0:?} {at12:?}");
}

/// Surfacing (the observer, 2026-12-14): no wait; the motors drive until she counts as
/// fully surfaced 8 s after the keel rises past `SurfaceDepth`, then the diesels at once at
/// full power, the shafts at the diesels' revolutions about 3 s later.
#[test]
fn changeover_surfacing_has_no_pause() {
    let p = viic_at(5.8, 4.8);
    let (mut s, id) = sub_world(Body {
        position: DVec3::new(0.0, -p.depths.reference_depth(20.0), 0.0),
        speed: 7.0 * KNOT,
        ..Body::default()
    });
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        30.0,
    );
    assert!(s.physics.motors_engaged(id));
    run(&mut s, &[order(id, Command::Depth(0.0))], 0.05);
    let times: Vec<f64> = (0..=240).map(|i| 0.05 * f64::from(i)).collect();
    let tl = changeover_series(&mut s, id, false, &times);
    for (t, p) in times.iter().zip(&tl) {
        // Always one plant engaged, never a pause.
        assert!(p.diesels != p.motors, "{t:.2} s: {p:?}");
        if *t < 7.9 {
            assert!(p.motors, "{t:.2} s: motors until fully surfaced");
        }
    }
    let up = times
        .iter()
        .zip(&tl)
        .find(|(_, p)| p.diesels)
        .map(|(t, _)| *t)
        .expect("diesels");
    assert!(
        (up - 8.0).abs() < 0.15,
        "diesels {up:.2} s after SurfaceDepth"
    );
    let i = times.iter().position(|t| *t >= up).unwrap();
    assert!(tl[i].diesel_power == 1.0);
    let three = times.iter().position(|t| *t >= up + 3.0).unwrap();
    assert!(tl[three].shaft_rpm > 0.9 * 480.0, "{:?}", tl[three]);
}

/// A screw out of the water gives no push (the observer, 2026-12-14): a boat whose screws
/// sit above the water loses her way at flank.
#[test]
fn screws_out_of_the_water_give_no_push() {
    let speed_after = |screws: [f64; 2]| {
        let mut params = viic_at(5.8, 4.8);
        params.screws = Some(screws);
        params.screw_radius = Some(0.8);
        let (mut s, id) = world(
            ClassParams::Submarine(params),
            UnitKind::Submarine,
            Body {
                speed: 15.0 * KNOT,
                ..Body::default()
            },
        );
        run(
            &mut s,
            &[order(id, Command::Telegraph(EngineOrder::Flank))],
            60.0,
        );
        s.bodies[id.index()].speed / KNOT
    };
    let under = speed_after([28.0, -2.0]);
    let out = speed_after([28.0, 2.0]);
    println!("flank 60 s: screws under {under:.1} kn, out of the water {out:.1} kn");
    assert!(under > 16.0 && out < 8.0, "{under} {out}");
}

/// Speed lost in a hard turn at flank. Observed (`OpenSHData` wake/turn_flank, an agent
/// playing the original stock game, 2026-12-13): a VIIC at 17 kn, rudder 40° hard over,
/// reads 14 kn after 10 s and 12 kn from 20 s on. The way is lost to the rudder's drag, the
/// sideways flow and the side-by-side sections ([`viic_with_rudder`]), the turn itself driven by
/// the rudder's force (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A)): 13.0 / 12.1 / 12.0 kn.
#[test]
fn hard_turn_at_flank_loses_speed() {
    let (mut s, id) = world(
        ClassParams::Submarine(viic_with_rudder()),
        UnitKind::Submarine,
        Body::default(),
    );
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        1200.0,
    );
    let kn = |s: &SimState| s.bodies[id.index()].speed / KNOT;
    run(
        &mut s,
        &[order(id, Command::Rudder(-40f64.to_radians()))],
        10.0,
    );
    let at10 = kn(&s);
    run(&mut s, &[], 10.0);
    let at20 = kn(&s);
    run(&mut s, &[], 40.0);
    let at60 = kn(&s);
    println!("hard turn from flank: {at10:.1} / {at20:.1} / {at60:.1} kn at 10 / 20 / 60 s");
    assert!((at10 - 14.0).abs() < 1.5, "{at10}");
    assert!((at20 - 12.0).abs() < 1.5, "{at20}");
    assert!((at60 - 12.0).abs() < 1.0, "{at60}");
}

/// One periscope-depth run of [`viic_at`] in a sea of `wind` m/s at `telegraph`: ordered
/// down from the surface at the start; every 10 s (keel m, hull pitch °, trim water kg).
fn periscope_run(wind: f64, telegraph: EngineOrder, seconds: f64) -> Vec<(f64, f64, f64, f64)> {
    let (mut s, id) = sub_world(Body::default());
    if wind > 0.0 {
        s.set_sea_state(opensh_ocean::SeaState::wind(wind, glam::DVec2::X));
    }
    let p = viic_at(5.8, 4.8);
    let mut events = Vec::new();
    step(
        &mut s,
        &[
            order(id, Command::Telegraph(telegraph)),
            order(id, Command::Depth(p.depths.periscope)),
        ],
        &mut events,
    );
    let mut out = Vec::new();
    let ticks = (seconds * TICKS_PER_SECOND as f64) as usize;
    for k in 1..=ticks {
        step(&mut s, &[], &mut events);
        if k % (10 * TICKS_PER_SECOND as usize) == 0 {
            let b = s.bodies[id.index()];
            out.push((
                k as f64 / TICKS_PER_SECOND as f64,
                p.keel_depth(&b),
                b.pitch.to_degrees(),
                s.physics.trim_water(id),
            ));
        }
    }
    out
}

/// A boat ordered to periscope depth holds it level, in a calm sea and in a seaway: no
/// suction of the waves pulls her up and nobody trims for one (twoteam/diving_spec_two_team.md
/// 10.3 (A?)).
#[test]
fn periscope_depth_is_held_level_in_a_seaway() {
    let depth = viic_at(5.8, 4.8).depths.periscope;
    for wind in [0.0, 8.0, 14.0] {
        for t in [
            EngineOrder::Stop,
            EngineOrder::Slow,
            EngineOrder::Standard,
            EngineOrder::Flank,
        ] {
            let r = periscope_run(wind, t, 600.0);
            let line: Vec<String> = r
                .iter()
                .filter(|x| [60.0, 90.0, 120.0, 180.0, 300.0, 600.0].contains(&x.0))
                .map(|x| format!("{:.0} s {:.1} m {:.2}° {:.0} kg", x.0, x.1, x.2, x.3))
                .collect();
            println!("{wind} m/s {t:?}: {}", line.join(" | "));
            let deepest = r.iter().map(|x| x.1).fold(0.0, f64::max);
            // The bow planes ease her in with no fixed end distance
            // (twoteam/diving_spec_two_team.md 3.2 (A)): 1.3 m past at Standard, 2.0 m at
            // Flank from the surface (was under 1 m with the helmsman's braking).
            assert!(
                deepest < depth + 2.5,
                "{wind} {t:?}: down to {deepest:.1} m"
            );
            // Stopped in a 14 m/s sea she may not get there (nor does she sink past the
            // depth); under way she gets there and holds it level from a minute after she
            // arrives.
            if t == EngineOrder::Stop && wind > 10.0 {
                continue;
            }
            // Stopped, the dive tank's dead band leaves her up to about 0.7 m off the depth
            // (twoteam/diving_spec_two_team.md 3.5 (A), round 4).
            let near = if t == EngineOrder::Stop { 0.8 } else { 0.3 };
            let arrived = r
                .iter()
                .find(|x| (x.1 - depth).abs() < near)
                .unwrap_or_else(|| panic!("{wind} {t:?}: never at {depth} m"))
                .0;
            assert!(arrived <= 240.0, "{wind} {t:?}: at depth after {arrived} s");
            // Stopped she holds it on the dive tank's slow pumps alone and swings about it
            // (twoteam/diving_spec_two_team.md 3.5 (A)).
            let band = if t == EngineOrder::Stop { 0.8 } else { 0.3 };
            for x in r.iter().filter(|x| x.0 >= arrived + 60.0) {
                assert!((x.1 - depth).abs() < band, "{wind} {t:?}: {x:?}");
                assert!(x.2.abs() < 0.3, "{wind} {t:?}: pitch {x:?}");
            }
        }
    }
}
