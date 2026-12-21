use super::*;
use crate::physics::KNOT;

#[test]
fn submarine_matches_the_free_functions_surfaced() {
    let h = Handling::SUBMARINE;
    for kt in [2.0, 8.0, 17.0] {
        let u = kt * KNOT;
        let a = h.steady_rate(0.3, u, 67.4, false);
        let b = model::yaw_gain(u, 67.4) * 0.3;
        assert!((a - b).abs() < 1e-12, "{a} {b}");
    }
}

#[test]
fn submerged_circles_match_the_viic_trials() {
    let h = Handling::SUBMARINE;
    for (kt, history) in [(8.0, 280.0), (3.0, 205.0), (1.5, 180.0)] {
        let u = kt * KNOT;
        let d = 2.0 * u / h.steady_rate(h.max_rudder, u, 67.4, true);
        println!("submerged circle at {kt} kt: {d:.0} m (history {history} m)");
        assert!((d / history - 1.0).abs() < 0.1);
    }
}

/// The stock VIIC's raw values give the anchor exactly; another boat's scale.
#[test]
fn viic_values_derive_the_anchor() {
    let f = |x: f32| f64::from(x);
    let mut p = SubmarineParams::default();
    p.ship.hull.length = 67.4;
    p.ship.mass = 761.0 * crate::physics::params::LONG_TON;
    p.submerged_mass = 865.0 * crate::physics::params::LONG_TON;
    p.ship.propulsion.max_speed = 17.0 * KNOT;
    p.electric.max_speed = f(7.6) * KNOT;
    p.ship.rudder_drag = f(0.05);
    p.ship.rudder_prop_fact = f(0.05);
    p.ship.drag_surfaced.lr = f(0.3);
    p.ship.drag_submerged.lr = f(0.2);
    p.dive_plane_drag = [f(0.025); 2];
    p.dive_plane_prop_fact = [0.0, f(0.05)];
    p.ballast_flood_speed = 10_000.0;
    // The long tons' difference rounds in the last place.
    let anchored = |p: &SubmarineParams| {
        let h = SubmarineHandling::derive(p);
        assert!((h.flood_time - SubmarineHandling::VIIC.flood_time).abs() < 1e-9);
        SubmarineHandling {
            flood_time: SubmarineHandling::VIIC.flood_time,
            ..h
        }
    };
    assert_eq!(anchored(&p), SubmarineHandling::VIIC);
    // The museum's dive time is not used (the observer, 2026-12-13).
    p.museum_dive_time = Some(35.0);
    assert_eq!(anchored(&p), SubmarineHandling::VIIC);
    // A small boat with a weaker rudder: 49 t (metric here) of ballast at 6 000 → 8.17 × the
    // ratio.
    p.ship.rudder_drag = f(0.04);
    p.ship.hull.length = 40.9;
    p.ship.mass = 254.0e3;
    p.submerged_mass = 303.0e3;
    p.ballast_flood_speed = 6_000.0;
    let h = SubmarineHandling::derive(&p);
    assert!((h.rudder_gain - 0.8).abs() < 1e-6);
    assert!((h.flood_time - 49.0 / 6.0 * anchor::FLOOD_RATIO).abs() < 1e-9);
    assert!(h.yaw_inertia < 0.6);
    // Half the flood rate, twice the time.
    p.ballast_flood_speed = 3_000.0;
    assert!(
        (SubmarineHandling::derive(&p).flood_time - 49.0 / 3.0 * anchor::FLOOD_RATIO).abs() < 1e-9
    );
    // `prop_fact` 0 on a boat with planes = no wash term.
    p.dive_plane_prop_fact = [0.0, 0.0];
    assert_eq!(SubmarineHandling::derive(&p).stern_no_wash, 1.0);
}

/// The observer's helm (2026-12-12): flow over the rudder = hull flow + the screws' wash.
#[test]
fn rudder_flow_follows_the_screws() {
    let h = SubmarineHandling::VIIC;
    let u = 5.0;
    // Steady running: exactly the speed.
    assert_eq!(h.rudder_flow(u, u), (u, u));
    // Coasting on stopped screws: a twentieth of the rate.
    let (drive, _) = h.rudder_flow(u, 0.0);
    assert!((drive / u - NO_WASH_AUTHORITY).abs() < 1e-9);
    // Kicked from rest: bites at the kick speed, answers at once.
    let (drive, response) = h.rudder_flow(0.0, model::wash_speed(1.0, 8.75));
    assert_eq!(drive, KICK_SPEED);
    assert!(response > 8.0);
    // Slowed in a steady turn (hull slower than the wash): the hull's speed, unchanged.
    assert_eq!(h.rudder_flow(0.84 * 8.75, 8.75).0, 0.84 * 8.75);
    // Screws astern while she runs ahead: weak and reversed.
    let (drive, _) = h.rudder_flow(3.0, model::wash_speed(-0.5, 8.75));
    assert!(drive < 0.0 && drive.abs() < 0.5 * 3.0, "{drive}");
    // Going astern steadily: the flow follows her, weaker than ahead.
    let w = model::wash_speed(-0.4, 8.75);
    let (drive, _) = h.rudder_flow(-3.5, w);
    assert!(drive < 0.0 && drive.abs() < 0.5 * 3.5, "{drive}");
    // Turning: kicked from rest the steady rate is that of a boat at the kick speed.
    let kicked = h.turning(model::MAX_RUDDER, 0.0, 8.75);
    let rate = kicked.steady_rate(model::MAX_RUDDER, 0.0, 67.4, false);
    assert!(rate > 0.01 && kicked.yaw_time(0.0, 67.4) < 10.0, "{rate}");
}

/// Bow planes outside the wash and folded on the surface; stern planes in the wash.
#[test]
fn planes_flow_by_position() {
    let h = SubmarineHandling::VIIC;
    let u = 3.0;
    // Steady submerged: u² (the calibrated planes).
    assert_eq!(h.plane_flow(u, u, true), u * u);
    // Surfaced: bow planes folded, the stern planes only.
    assert_eq!(h.plane_flow(u, u, false), 0.5 * u * u);
    // No way and no screws: nothing; screws turning at no way: the stern planes bite.
    assert_eq!(h.plane_flow(0.0, 0.0, true), 0.0);
    assert!(h.plane_flow(0.0, 3.0, true) > 0.45 * 9.0);
    // Drifting on stopped screws: the bow planes and a twentieth of the stern planes.
    let drift = h.plane_flow(u, 0.0, true);
    assert!((drift / (u * u) - 0.525).abs() < 1e-9);
}

/// One horsepower in watts (the unit of the `.sim`'s `eng_power`).
const HP: f64 = 745.7;

/// A C2-like cargo ship from synthetic values (140 × 19.5 m, 14 225 t, 10 000 hp, 16.5 kt)
/// with the stock ships' rudder and `LR` lines (`Rudders.drag` 0.03, `prop_fact` 0.05,
/// `LR` 0.5).
fn cargo() -> ShipParams {
    ShipParams {
        hull: crate::physics::HullDims {
            length: 140.5,
            beam: 19.5,
            draught: 7.8,
        },
        mass: 14_225.0 * crate::physics::params::LONG_TON,
        propulsion: crate::physics::Propulsion {
            max_speed: 16.5 * KNOT,
            power: 10_000.0 * HP,
            rpm: 100.0,
        },
        unit_type: 102,
        rudder_drag: 0.03,
        rudder_prop_fact: 0.05,
        drag_surfaced: crate::physics::HydroDrag {
            lr: 0.5,
            ..Default::default()
        },
        ..ShipParams::default()
    }
}

/// A destroyer-like hull from synthetic values (115 × 14 m, 2 325 t, 60 000 hp, 36 kt) with
/// the stock ships' rudder and `LR` lines.
fn destroyer() -> ShipParams {
    ShipParams {
        hull: crate::physics::HullDims {
            length: 115.0,
            beam: 14.0,
            draught: 4.9,
        },
        mass: 2_325.0 * crate::physics::params::LONG_TON,
        propulsion: crate::physics::Propulsion {
            max_speed: 36.0 * KNOT,
            power: 60_000.0 * HP,
            rpm: 400.0,
        },
        unit_type: 4,
        ..cargo()
    }
}

/// A world with ship `p` under way at `speed` (m/s) heading north, the crew's delays off.
fn ship_world(p: ShipParams, speed: f64) -> (crate::state::SimState, crate::state::UnitId) {
    let mut s = crate::state::SimState::new(7);
    let class = s.add_class(crate::state::UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: crate::state::ClassParams::Ship(p),
    });
    let id = s.spawn(
        "ship",
        crate::state::UnitKind::Ship,
        crate::state::Side::Allies,
        class,
        false,
        crate::state::Body {
            speed,
            ..crate::state::Body::default()
        },
    );
    s.physics.set_crew_orders(false);
    (s, id)
}

/// One tick with `orders` for unit `id`.
fn tick(
    s: &mut crate::state::SimState,
    id: crate::state::UnitId,
    orders: &[crate::command::Command],
) {
    let orders: Vec<_> = orders
        .iter()
        .map(|c| crate::command::Order {
            unit: id,
            command: *c,
        })
        .collect();
    let mut events = Vec::new();
    crate::step(s, &orders, &mut events);
}

/// From flank with the rudder hard over: the transfer at 180° (the tactical diameter, m),
/// the seconds to 180°, and the speed after 120 s over the speed before.
fn hard_over(p: ShipParams) -> (f64, f64, f64) {
    use crate::command::{Command, EngineOrder};
    let v0 = p.propulsion.max_speed;
    let (mut s, id) = ship_world(p, v0);
    tick(
        &mut s,
        id,
        &[
            Command::Telegraph(EngineOrder::Flank),
            Command::Rudder(SHIP_MAX_RUDDER),
        ],
    );
    let (mut turned, mut t) = (0.0, crate::time::DT);
    let mut at_180 = None;
    let mut speed_120 = None;
    while t < 900.0 && (at_180.is_none() || speed_120.is_none()) {
        tick(&mut s, id, &[]);
        let b = s.bodies[id.index()];
        turned += b.turn_rate * crate::time::DT;
        t += crate::time::DT;
        if at_180.is_none() && turned >= PI {
            // Heading north at the start: the transfer runs along x.
            at_180 = Some((b.position.x.abs(), t));
        }
        if speed_120.is_none() && t >= 120.0 {
            speed_120 = Some(b.speed / v0);
        }
    }
    let (diameter, time) = at_180.expect("she turns through 180°");
    (diameter, time, speed_120.expect("120 s run"))
}

/// Ships turn by the rudder's force against their sections' sideways resistance: a C2-like
/// and a destroyer-like hull hard over from flank turn through 180° within a finite
/// diameter and lose way in the turn, with no turning term.
#[test]
fn ship_hulls_turn_by_their_forces_and_lose_way() {
    for (name, p) in [("cargo", cargo()), ("destroyer", destroyer())] {
        let length = p.hull.length;
        let (d, t, kept) = hard_over(p);
        println!(
            "{name}: tactical diameter {d:.0} m ({:.2} L), 180° in {t:.0} s, speed after \
             120 s {:.2} of flank",
            d / length,
            kept
        );
        assert!(
            d.is_finite() && (2.0 * length..10.0 * length).contains(&d),
            "{d}"
        );
        assert!(kept < 0.9, "{kept}");
        assert!(kept > 0.3, "{kept}");
    }
}

/// The rudder is held to ±40° and moves at 10°/s, whatever is ordered.
#[test]
fn ship_rudder_rate_and_limit_hold() {
    use crate::command::Command;
    let (mut s, id) = ship_world(cargo(), 8.0);
    tick(&mut s, id, &[Command::Rudder(60.0 * DEG)]);
    let mut most = 0.0f64;
    for i in 1..(8 * 20) {
        tick(&mut s, id, &[]);
        let rudder = s.physics.helm(id).rudder;
        most = most.max(rudder);
        let t = (i + 1) as f64 * crate::time::DT;
        let expected = (t * SHIP_RUDDER_RATE).min(SHIP_MAX_RUDDER);
        assert!(
            (rudder - expected).abs() < 1e-9,
            "{t} s: {rudder} against {expected}"
        );
    }
    assert!((most - SHIP_MAX_RUDDER).abs() < 1e-12);
    let h = Handling::for_ship(&cargo());
    assert_eq!(
        (h.max_rudder, h.rudder_rate),
        (SHIP_MAX_RUDDER, SHIP_RUDDER_RATE)
    );
}

/// The ship's helmsman checks the swing by her own response: course changes small and
/// large settle without passing the course and without swinging on.
#[test]
fn ship_helm_settles_without_endless_swing() {
    use crate::command::{Command, EngineOrder};
    for (name, p) in [("cargo", cargo()), ("destroyer", destroyer())] {
        for target in [2.0_f64, 10.0, 90.0, 170.0, -60.0] {
            let v0 = p.propulsion.max_speed;
            let (mut s, id) = ship_world(p.clone(), v0);
            let course = target.to_radians().rem_euclid(2.0 * PI);
            tick(
                &mut s,
                id,
                &[
                    Command::Telegraph(EngineOrder::Flank),
                    Command::Course(course),
                ],
            );
            let mut settled = None;
            let mut worst = 0.0f64;
            for i in 0..(600 * 20) {
                tick(&mut s, id, &[]);
                let err = model::angle_diff(course, s.bodies[id.index()].heading);
                // Past the course counts against the turn's side.
                worst = worst.max(-err * target.signum());
                if settled.is_none() && err.abs() < 0.5_f64.to_radians() {
                    settled = Some(i as f64 * crate::time::DT);
                }
            }
            let err = model::angle_diff(course, s.bodies[id.index()].heading);
            println!(
                "{name} {target}°: within 0.5° after {:.0} s, past it at most {:.3}°",
                settled.unwrap_or(f64::NAN),
                worst.to_degrees()
            );
            assert!(settled.is_some(), "{name} {target}");
            assert!(worst < 0.5_f64.to_radians(), "{name} {target}: {worst}");
            assert!(err.abs() < 0.05_f64.to_radians(), "{name} {target}: {err}");
            assert!(s.physics.helm(id).rudder.abs() < 0.01, "{name} {target}");
            assert!(
                s.bodies[id.index()].turn_rate.abs() < 1e-4,
                "{name} {target}"
            );
        }
    }
}

/// The steady turn the helmsman expects is the stepped hull's: held at a fixed speed, the
/// rudder's force and the sections' resistance step to the rate [`HullSteer::steady_rate`]
/// gives, and [`HullSteer::rudder_for_rate`] inverts it (the other way running astern).
#[test]
fn steady_turn_is_the_stepped_turn() {
    let steer = HullSteer::of_ship(&cargo());
    let sections = steer.sections();
    for (u, delta) in [(8.0, 40.0 * DEG), (4.0, 10.0 * DEG), (8.0, 2.0 * DEG)] {
        let (mut sway, mut rate) = (0.0, 0.0);
        for _ in 0..(300 * 20) {
            let normal =
                crate::physics::step::rudder_force(&steer, u, sway, rate, delta, 0.0, 1.0, 1.0);
            (sway, rate) = crate::physics::step::turn_motion(
                &steer,
                u,
                rate,
                &sections,
                sway,
                normal * delta.cos(),
                steer.mass,
            );
        }
        let steady = steer.steady_rate(delta, u);
        assert!(
            (steady - rate).abs() < 1e-6 * rate.abs().max(1e-3),
            "{u} {delta}: {steady} against {rate}"
        );
        // The rudder for that rate is the rudder.
        let back = steer.rudder_for_rate(steady, u, SHIP_MAX_RUDDER);
        assert!((back - delta).abs() < 1e-4, "{back} against {delta}");
    }
    // Astern: the rate turns the other way; the rudder for a rate goes the other way too.
    assert!(steer.steady_rate(20.0 * DEG, -3.0) < 0.0);
    let back = steer.rudder_for_rate(-steer.steady_rate(20.0 * DEG, -3.0), -3.0, SHIP_MAX_RUDDER);
    assert!((back + 20.0 * DEG).abs() < 1e-4, "{back}");
    // Beyond hard over's rate: hard over.
    assert_eq!(
        steer.rudder_for_rate(1.0, 8.0, SHIP_MAX_RUDDER),
        SHIP_MAX_RUDDER
    );
    // The yaw time is finite and positive.
    let t = steer.yaw_time(8.0);
    assert!(t > 0.0 && t < 60.0, "{t}");
}

/// The rudder's force falls with its damage (efficiency = 1 − damage, the mean of the
/// rudder zone's boxes), and out of the water to the air's share of its drag.
#[test]
fn rudder_efficiency_falls_with_damage() {
    use crate::damage::flotation::{FloatBox, FloatPlan, FloatTable, Reach, ZoneWater};
    let cfg = "[Zones List]\r\n0=Keel\r\n1=Rudders\r\n\r\n[Keel]\r\nHitPoints=120\r\n\r\n\
               [Rudders]\r\nHitPoints=10\r\n";
    let table = FloatTable::parse(cfg.as_bytes());
    let b = |zone, z: f64, afloat| FloatBox {
        zone,
        centre: glam::DVec3::new(0.0, -3.0, z),
        half: glam::DVec3::splat(1.0),
        armour: None,
        afloat,
    };
    let plan = FloatPlan {
        boxes: vec![b(0, 0.0, true), b(1, 60.0, false), b(1, 61.0, false)],
        zones: table.zones,
        hull_points: 300.0,
        reach: Reach {
            inner: 4.0,
            outer: 5.0,
            piercing: 100.0,
        },
        penetration: table.penetration,
        seam: None,
    };
    let wreck = |w: [f64; 3]| {
        w.map(|wreck| ZoneWater {
            wreck,
            ..ZoneWater::default()
        })
    };
    // Whole: full force; the hull's own wreck plays no part.
    assert_eq!(
        ship_rudder_efficiency(Some(&plan), &wreck([1.0, 0.0, 0.0])),
        1.0
    );
    // One of two rudder boxes gone: half; both half gone: half; both gone: none.
    assert_eq!(
        ship_rudder_efficiency(Some(&plan), &wreck([0.0, 1.0, 0.0])),
        0.5
    );
    assert_eq!(
        ship_rudder_efficiency(Some(&plan), &wreck([0.0, 0.5, 0.5])),
        0.5
    );
    assert_eq!(
        ship_rudder_efficiency(Some(&plan), &wreck([0.0, 1.0, 1.0])),
        0.0
    );
    // No plan: whole.
    assert_eq!(ship_rudder_efficiency(None, &[]), 1.0);
    // The force scales with the efficiency and with the rudder in the air.
    let steer = HullSteer::of_ship(&cargo());
    let force = |wet, efficiency| {
        crate::physics::step::rudder_force(
            &steer,
            8.0,
            0.0,
            0.0,
            30.0 * DEG,
            1.0e5,
            wet,
            efficiency,
        )
    };
    let whole = force(1.0, 1.0);
    assert!(whole > 0.0);
    for e in [0.75, 0.5, 0.25, 0.0] {
        assert!((force(1.0, e) - e * whole).abs() < 1e-6 * whole, "{e}");
    }
    let wash = 1.0e5 * 0.05 * (30.0 * DEG).sin();
    let air = force(RUDDER_OUT_OF_WATER, 1.0);
    assert!(((air - wash) / (whole - wash) - RUDDER_OUT_OF_WATER).abs() < 1e-9);
}

/// A negative `prop_fact` (one GWX body's −10) is no push on the rudder; the stock ships'
/// lines are the fallbacks of a ship without them.
#[test]
fn ship_steer_reads_the_data() {
    let mut p = cargo();
    p.rudder_prop_fact = -10.0;
    let s = HullSteer::of_ship(&p);
    assert_eq!(s.prop_fact, 0.0);
    assert!((s.rudder_drag - 0.03).abs() < 1e-12 && (s.lr[0] - 0.5).abs() < 1e-12);
    assert!((s.place + RUDDER_PLACE_SHARE * 140.5).abs() < 1e-9);
    let bare = HullSteer::of_ship(&ShipParams::default());
    assert_eq!((bare.rudder_drag, bare.lr), (0.03, [0.5, 0.5]));
}
