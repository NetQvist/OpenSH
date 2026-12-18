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
fn ship_types_differ() {
    let ship = |t| ShipParams {
        unit_type: t,
        ..ShipParams::default()
    };
    assert_eq!(Handling::for_ship(&ship(4)).machinery, Machinery::Turbine);
    assert_eq!(
        Handling::for_ship(&ship(102)).machinery,
        Machinery::TripleExpansion
    );
    let dd = Handling::for_ship(&ship(4));
    // Low speed: diameter 3.3 L at hard over.
    let u = 2.0;
    let r = dd.steady_rate(dd.max_rudder, u, 115.0, false);
    assert!((2.0 * u / r / 115.0 - 3.3).abs() < 1e-9);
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

#[test]
fn destroyer_circle_grows_with_speed() {
    let dd = Handling::for_ship(&ShipParams {
        unit_type: 4,
        ..ShipParams::default()
    });
    // A 122 m fleet destroyer (the review's table: 3.3 L at 15 kt, about 7.6 L at 30 kt).
    let l = 122.0;
    let d = |kt: f64| {
        let u = kt * KNOT;
        2.0 * u / dd.steady_rate(dd.max_rudder, u, l, false) / l
    };
    println!(
        "destroyer circle: 5 kt {:.1} L, 15 kt {:.1} L, 30 kt {:.1} L",
        d(5.0),
        d(15.0),
        d(30.0)
    );
    assert!((d(5.0) - 3.3).abs() < 1e-9);
    assert!((3.3..4.0).contains(&d(15.0)));
    assert!((d(30.0) / 7.6 - 1.0).abs() < 0.05);
}
