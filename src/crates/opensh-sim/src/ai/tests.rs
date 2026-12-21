//! Unit tests of the AI helmsmen ([`super`]).

use super::*;

#[test]
fn bearings_follow_the_compass() {
    assert!((bearing_of(DVec3::new(0.0, 0.0, -1.0)) - 0.0).abs() < 1e-12);
    assert!((bearing_of(DVec3::new(1.0, 0.0, 0.0)) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!((bearing_of(DVec3::new(0.0, 0.0, 1.0)) - std::f64::consts::PI).abs() < 1e-12);
    assert!((angle_diff(0.1, std::f64::consts::TAU - 0.1) - 0.2).abs() < 1e-12);
}

#[test]
fn telegraph_picks_nearest_fraction() {
    let t = &Telegraph::STOCK;
    assert_eq!(telegraph_for_speed(0.0, 10.0, t), EngineOrder::Stop);
    assert_eq!(telegraph_for_speed(4.0, 10.0, t), EngineOrder::Slow);
    assert_eq!(telegraph_for_speed(5.5, 10.0, t), EngineOrder::OneThird);
    assert_eq!(telegraph_for_speed(20.0, 10.0, t), EngineOrder::Flank);
    assert_eq!(telegraph_for_speed(5.0, 0.0, t), EngineOrder::Stop);
    assert_eq!(telegraph_for_speed(f64::NAN, 10.0, t), EngineOrder::Stop);
}

#[test]
fn zigzag_cycles_through_legs() {
    let z = ZigZag::standard();
    assert!(z.offset_at(0.0) > 0.0);
    assert!(z.offset_at(300.0) < 0.0);
    assert!(z.offset_at(500.0) > 0.0);
    assert_eq!(ZigZag { legs: Vec::new() }.offset_at(10.0), 0.0);
}

/// A helmsman bound for (0, −8000) then (5000, −8000) at 5 m/s.
fn coast_helmsman() -> Helmsman {
    Helmsman::new(Route::new(
        vec![
            Waypoint::new(DVec3::new(0.0, 0.0, -8000.0), 5.0),
            Waypoint::new(DVec3::new(5000.0, 0.0, -8000.0), 5.0),
        ],
        5.0,
    ))
}

fn coast_check(coasting: bool, on_land: bool) -> CoastCheck {
    CoastCheck {
        coasting,
        on_land,
        limit: 1200 * u64::from(TICKS_PER_SECOND),
    }
}

#[test]
fn coast_rule_gives_up_a_waypoint_she_comes_no_nearer() {
    let mut h = coast_helmsman();
    let at = DVec3::new(2000.0, 0.0, -1000.0);
    let limit = coast_check(true, false).limit;
    // Following a coast she comes no nearer: given up at the limit, not before.
    assert!(!coast_rule(&mut h, at, Tick(0), coast_check(true, false)));
    assert!(!coast_rule(
        &mut h,
        at,
        Tick(limit - 1),
        coast_check(true, false)
    ));
    assert!(coast_rule(
        &mut h,
        at,
        Tick(limit),
        coast_check(true, false)
    ));
    // Progress (an arrival radius nearer) starts the time again.
    let mut h = coast_helmsman();
    assert!(!coast_rule(&mut h, at, Tick(0), coast_check(true, false)));
    let nearer = at + DVec3::new(0.0, 0.0, -300.0);
    assert!(!coast_rule(
        &mut h,
        nearer,
        Tick(limit - 10),
        coast_check(true, false)
    ));
    assert!(!coast_rule(
        &mut h,
        nearer,
        Tick(limit + 10),
        coast_check(true, false)
    ));
    assert!(coast_rule(
        &mut h,
        nearer,
        Tick(2 * limit),
        coast_check(true, false)
    ));
    // Never following a coast, she keeps her waypoint however long.
    let mut h = coast_helmsman();
    assert!(!coast_rule(&mut h, at, Tick(0), coast_check(false, false)));
    assert!(!coast_rule(
        &mut h,
        at,
        Tick(10 * limit),
        coast_check(false, false)
    ));
    // The time runs from when she began to follow a coast; once since is enough.
    let began = 10 * limit + 1;
    assert!(!coast_rule(
        &mut h,
        at,
        Tick(began),
        coast_check(true, false)
    ));
    assert!(!coast_rule(
        &mut h,
        at,
        Tick(began + 1),
        coast_check(false, false)
    ));
    assert!(coast_rule(
        &mut h,
        at,
        Tick(began + limit),
        coast_check(false, false)
    ));
}

#[test]
fn coast_rule_gives_up_a_waypoint_on_land_at_once() {
    let mut h = coast_helmsman();
    let at = DVec3::new(0.0, 0.0, -1000.0);
    assert!(!coast_rule(&mut h, at, Tick(0), coast_check(false, true)));
    assert!(coast_rule(&mut h, at, Tick(1), coast_check(true, true)));
    // A leg that orders no way keeps its waypoint.
    h.leg_speed = 0.0;
    assert!(!coast_rule(&mut h, at, Tick(2), coast_check(true, true)));
}

#[test]
fn passing_takes_the_next_waypoint_and_ends_the_route() {
    let mut h = coast_helmsman();
    h.best = Some(100.0);
    h.pass(1, Tick(0), UnitId(0), 0.5, false);
    assert_eq!((h.next, h.finished, h.best), (1, false, None));
    assert_eq!(h.target(), Some(DVec3::new(5000.0, 0.0, -8000.0)));
    h.pass(1, Tick(0), UnitId(0), 0.5, false);
    assert!(h.finished && h.target().is_none());
    assert_eq!(h.hold_course, Some(0.5));
    assert_eq!(h.reached, 0, "passing is no arrival");
}

#[test]
fn a_given_up_last_waypoint_ends_a_held_route_stopped_on_her_heading() {
    // Her last course pointed at the waypoint on land: she neither holds it nor sails on.
    let mut h = coast_helmsman();
    h.next = 1;
    h.last_course = Some(1.2);
    h.pass(1, Tick(0), UnitId(0), 0.5, true);
    assert!(h.finished);
    assert_eq!((h.leg_speed, h.hold_course), (0.0, Some(0.5)));
    // Arrived at it, she holds the course she came on at the route's speed.
    let mut h = coast_helmsman();
    h.next = 1;
    h.last_course = Some(1.2);
    h.pass(1, Tick(0), UnitId(0), 0.5, false);
    assert_eq!((h.leg_speed, h.hold_course), (5.0, Some(1.2)));
}

/// The orders one `steer` call gives a helmsman's ship at `at` heading `heading`.
fn steer_once(h: &mut Helmsman, at: DVec3, heading: f64, coast: CoastCheck) -> Vec<Command> {
    let body = Body {
        position: at,
        heading,
        speed: 5.0,
        ..Body::default()
    };
    let situation = Situation {
        evade: None,
        flank: None,
        run: None,
        coast,
    };
    let mut orders = Vec::new();
    steer(h, UnitId(0), Tick(5), 1, &body, situation, &mut orders);
    orders.into_iter().map(|o| o.command).collect()
}

#[test]
fn a_held_route_whose_last_waypoint_is_on_land_ends_stopped() {
    let mut h = coast_helmsman();
    h.next = 1;
    h.last_course = Some(std::f64::consts::FRAC_PI_2);
    h.last_speed = Some(5.0);
    let orders = steer_once(
        &mut h,
        DVec3::new(3000.0, 0.0, -8000.0),
        2.0,
        coast_check(true, true),
    );
    assert!(h.finished, "{orders:?}");
    assert!(orders.contains(&Command::Speed(0.0)), "{orders:?}");
    assert!(orders.contains(&Command::Course(2.0)), "{orders:?}");
}

#[test]
fn a_waypoint_reached_is_not_given_up_for_the_one_before() {
    // `coast` says the waypoint steered for is on land; she reaches it this very tick, so the
    // next one is kept.
    let mut h = coast_helmsman();
    steer_once(
        &mut h,
        DVec3::new(0.0, 0.0, -7900.0),
        0.0,
        coast_check(true, true),
    );
    assert_eq!((h.next, h.reached, h.finished), (1, 1, false));
}

#[test]
fn rolls_are_deterministic_and_spread() {
    let a = roll_percent(7, Tick(10), UnitId(1), 2);
    assert_eq!(a, roll_percent(7, Tick(10), UnitId(1), 2));
    let distinct: std::collections::BTreeSet<u8> = (0..200)
        .map(|t| roll_percent(7, Tick(t), UnitId(1), 2))
        .collect();
    assert!(distinct.len() > 50);
}
