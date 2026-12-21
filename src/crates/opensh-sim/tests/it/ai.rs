//! AI helmsmen: waypoint following, path ends, zig-zag and determinism.
//!
//! Most tests drive the AI with a minimal stand-in for physics (instant turns, speed =
//! the ordered speed), so they test the helmsman alone; `ai_with_physics_*`
//! runs the real tick and is ignored until physics moves bodies.

use glam::DVec3;
use opensh_sim::ai::{self, PathEnd, Route, Waypoint, ZigZag};
use opensh_sim::command::{Command, EngineOrder, Order};
use opensh_sim::physics::{self, KNOT, ShipParams, Telegraph};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, DT, Side, SimEvent, SimState, Snapshot, UnitClass, UnitId, UnitKind};

const MAX: f64 = 12.0 * KNOT;

fn ship_class() -> UnitClass {
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = MAX;
    UnitClass {
        name: "TestShip".into(),
        model: String::new(),
        params: ClassParams::Ship(ship),
    }
}

fn state_with_ship(route: Route) -> (SimState, UnitId) {
    let mut st = SimState::new(42);
    let class = st.add_class(ship_class());
    let id = st.spawn(
        "Ship",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    st.ai.set_route(id, route);
    (st, id)
}

fn fraction(t: EngineOrder) -> f64 {
    Telegraph::STOCK.fraction(t)
}

/// One tick with stand-in physics; returns the AI's orders.
fn fake_tick(st: &mut SimState) -> Vec<Order> {
    let mut orders = Vec::new();
    let mut events: Vec<SimEvent> = Vec::new();
    ai::update(st, &mut orders, &mut events);
    for o in &orders {
        physics::apply_order(st, *o);
    }
    for id in st.ids() {
        let helm = st.physics.helm(id);
        let b = &mut st.bodies[id.index()];
        if let Some(c) = helm.ordered_course {
            b.heading = c;
        }
        b.speed = helm
            .ordered_speed
            .unwrap_or_else(|| fraction(helm.telegraph) * MAX);
        b.position += b.forward() * b.speed * DT;
    }
    st.tick = st.tick.next();
    orders
}

fn square_route(end: PathEnd) -> Route {
    let speed = 8.0 * KNOT;
    let mut r = Route::new(
        vec![
            Waypoint::new(DVec3::new(0.0, 0.0, -2000.0), speed),
            Waypoint::new(DVec3::new(2000.0, 0.0, -2000.0), speed),
            Waypoint::new(DVec3::new(2000.0, 0.0, 0.0), speed),
        ],
        speed,
    );
    r.end = end;
    r
}

#[test]
fn follows_waypoints_and_stops_at_the_end() {
    let (mut st, id) = state_with_ship(square_route(PathEnd::Stop));
    let mut total_orders = 0;
    for _ in 0..20 * 60 * 30 {
        total_orders += fake_tick(&mut st).len();
    }
    let h = st.ai.helmsman(id).unwrap();
    assert_eq!(h.reached, 3);
    assert!(h.finished);
    assert_eq!(st.physics.helm(id).ordered_speed, Some(0.0));
    let end = DVec3::new(2000.0, 0.0, 0.0);
    assert!(
        st.bodies[0].position.distance(end) < 300.0,
        "{}",
        st.bodies[0].position
    );
    // Orders only on change: a few per leg, not one per tick.
    assert!(total_orders < 40, "{total_orders} orders");
}

#[test]
fn holds_course_after_the_last_waypoint() {
    let (mut st, id) = state_with_ship(square_route(PathEnd::Hold));
    for _ in 0..20 * 60 * 45 {
        fake_tick(&mut st);
    }
    let h = st.ai.helmsman(id).unwrap();
    assert!(h.finished);
    assert_eq!(st.physics.helm(id).ordered_speed, Some(8.0 * KNOT));
    // Kept going south past the last waypoint.
    assert!(st.bodies[0].position.z > 1000.0);
}

#[test]
fn loops_back_to_the_first_waypoint() {
    let (mut st, id) = state_with_ship(square_route(PathEnd::Loop));
    for _ in 0..20 * 60 * 60 {
        fake_tick(&mut st);
    }
    let h = st.ai.helmsman(id).unwrap();
    assert!(!h.finished);
    assert!(h.reached > 3, "reached {}", h.reached);
}

#[test]
fn conditional_jump_always_taken_at_100_percent() {
    let mut r = square_route(PathEnd::Stop);
    r.waypoints[1].jump = Some(ai::Jump {
        to: 0,
        probability: 100,
    });
    let (mut st, id) = state_with_ship(r);
    for _ in 0..20 * 60 * 40 {
        fake_tick(&mut st);
    }
    let h = st.ai.helmsman(id).unwrap();
    assert!(!h.finished, "never passes waypoint 2");
    assert!(h.reached >= 4);
}

#[test]
fn no_waypoints_holds_initial_course_and_speed() {
    let route = Route::new(Vec::new(), 8.0 * KNOT);
    let (mut st, id) = state_with_ship(route);
    st.bodies[0].heading = 1.0;
    let first = fake_tick(&mut st);
    assert!(first.contains(&Order {
        unit: id,
        command: Command::Course(1.0)
    }));
    assert!(first.contains(&Order {
        unit: id,
        command: Command::Speed(8.0 * KNOT)
    }));
    for _ in 0..100 {
        assert!(fake_tick(&mut st).is_empty());
    }
}

#[test]
fn zigzag_alternates_course_around_the_track() {
    let mut route = Route::new(
        vec![Waypoint::new(DVec3::new(0.0, 0.0, -50_000.0), 8.0 * KNOT)],
        8.0 * KNOT,
    );
    route.zigzag = Some(ZigZag::standard());
    let (mut st, _) = state_with_ship(route);
    let mut courses = Vec::new();
    for _ in 0..20 * 60 * 20 {
        for o in fake_tick(&mut st) {
            if let Command::Course(c) = o.command {
                courses.push(c);
            }
        }
    }
    let port = courses
        .iter()
        .filter(|c| **c > std::f64::consts::PI)
        .count();
    let starboard = courses
        .iter()
        .filter(|c| **c < std::f64::consts::PI)
        .count();
    assert!(port >= 2 && starboard >= 2, "{courses:?}");
    // Net progress north, little drift east-west.
    let p = st.bodies[0].position;
    assert!(p.z < -3000.0 && p.x.abs() < 1500.0, "{p}");
}

#[test]
fn player_and_dead_units_get_no_orders() {
    let (mut st, id) = state_with_ship(square_route(PathEnd::Stop));
    st.units[id.index()].player = true;
    assert!(fake_tick(&mut st).is_empty());
    st.units[id.index()].player = false;
    st.units[id.index()].alive = false;
    assert!(fake_tick(&mut st).is_empty());
}

fn run(seed: u64) -> (Vec<Order>, Snapshot) {
    let mut r = square_route(PathEnd::Loop);
    r.waypoints[2].jump = Some(ai::Jump {
        to: 1,
        probability: 50,
    });
    r.zigzag = Some(ZigZag::standard());
    let (mut st, _) = state_with_ship(r.clone());
    st.seed = seed;
    let class = st.units[0].class;
    let b = Body {
        position: DVec3::new(500.0, 0.0, 500.0),
        ..Body::default()
    };
    let second = st.spawn("Second", UnitKind::Ship, Side::Neutral, class, false, b);
    st.ai.set_route(second, r);
    let mut all = Vec::new();
    for _ in 0..20 * 60 * 30 {
        all.extend(fake_tick(&mut st));
    }
    (all, Snapshot::capture(&st))
}

#[test]
fn runs_are_deterministic() {
    let a = run(5);
    let b = run(5);
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
}

/// The helmsman through the real tick (physics included).
#[test]
fn ai_with_physics_reaches_waypoints() {
    let (mut st, id) = state_with_ship(square_route(PathEnd::Stop));
    let mut events = Vec::new();
    for _ in 0..20 * 60 * 40 {
        opensh_sim::step(&mut st, &[], &mut events);
    }
    let h = st.ai.helmsman(id).unwrap();
    assert_eq!(h.reached, 3);
    assert!(h.finished);
}

/// The built-in slice: the merchant crosses ahead of the boat's bow within about ten
/// minutes and keeps going west.
#[test]
fn ai_with_physics_slice_merchant_crosses_the_bow() {
    let vfs = opensh_vfs::Vfs::default();
    let mut st = opensh_sim::mission::slice_scenario(&vfs, 1).unwrap().state;
    let merchant = UnitId(1);
    let mut events = Vec::new();
    for _ in 0..20 * 60 * 10 {
        opensh_sim::step(&mut st, &[], &mut events);
    }
    let b = st.bodies[merchant.index()];
    assert!(b.position.x < 0.0, "{}", b.position);
    assert!((b.position.z + 2121.3).abs() < 200.0, "{}", b.position);
    assert!(b.speed > 3.0, "{}", b.speed);
}

/// The course an alerted unarmed merchant orders `seconds` after her alarm, her threat
/// 1500 m on her starboard beam, with the `merchant_flight` switch `flight`.
fn course_after_alarm(flight: bool, seconds: f64) -> f64 {
    let speed = 8.0 * KNOT;
    let route = Route::new(
        vec![Waypoint::new(DVec3::new(0.0, 0.0, -50_000.0), speed)],
        speed,
    );
    let (mut st, id) = state_with_ship(route);
    if let ClassParams::Ship(p) = &mut st.classes[0].params {
        p.unit_type = 102;
    }
    st.fidelity
        .set(opensh_sim::fidelity::Switch::MerchantFlight, flight);
    let now = st.tick;
    st.ai.alert_at(id, now, DVec3::new(1500.0, 0.0, 0.0));
    let mut course = None;
    for _ in 0..(seconds / DT) as u64 {
        for o in fake_tick(&mut st) {
            if let (true, Command::Course(c)) = (o.unit == id, o.command) {
                course = Some(c);
            }
        }
    }
    course.expect("a course").to_degrees().rem_euclid(360.0)
}

/// Faithful: an alerted unarmed merchant keeps her route's course (no flight, no
/// zig-zag); with `merchant_flight` she turns away from the threat on zig-zag legs.
#[test]
fn an_alerted_merchant_flees_only_with_the_merchant_flight_switch() {
    let held = course_after_alarm(false, 300.0);
    assert!(
        !(1.0..=359.0).contains(&held),
        "on her route north: {held:.1}"
    );
    let fled = course_after_alarm(true, 300.0);
    assert!(
        (200.0..340.0).contains(&fled),
        "away from the east: {fled:.1}"
    );
}
