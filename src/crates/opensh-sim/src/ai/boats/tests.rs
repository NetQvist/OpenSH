use super::*;
use crate::ai::{Route, Waypoint};
use crate::physics::{HullDims, ShipParams};
use crate::state::{Body, Side, UnitClass};
use crate::weapons::load::{StoreSlots, SubmarineFit};

/// A state with an armed AI boat (unit 0, Axis) on a route north at 4 m/s, surfaced at
/// the origin, and one Allied ship of `unit_type` at `at` heading `heading`.
fn scene(unit_type: i32, at: DVec3, heading: f64) -> (SimState, UnitId, UnitId) {
    let mut s = SimState::new(1);
    let torpedo = s.add_class(UnitClass {
        name: "G7e".into(),
        model: String::new(),
        params: ClassParams::Torpedo(Default::default()),
    });
    let kind = s.classes[torpedo.0 as usize].clone();
    s.weapons.register_fit(
        "boat",
        SubmarineFit {
            unit: "boat".into(),
            class_name: "boat".into(),
            fore_tubes: 1,
            aft_tubes: 0,
            kinds: vec![kind],
            tubes: vec![Some(0)],
            fore_reserve: vec![],
            aft_reserve: vec![],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 396.0,
            eject_seconds: crate::weapons::EJECT_SECONDS,
            salvos: Vec::new(),
            slots: StoreSlots::default(),
        },
    );
    let boat_class = s.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship_class = s.add_class(UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 100.0,
                beam: 12.0,
                draught: 5.0,
            },
            unit_type,
            ..ShipParams::default()
        }),
    });
    let boat = s.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        false,
        Body::default(),
    );
    let ship = s.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        ship_class,
        false,
        Body {
            position: at,
            heading,
            speed: 4.0,
            ..Body::default()
        },
    );
    s.ai.set_route(
        boat,
        Route::new(
            vec![Waypoint::new(DVec3::new(0.0, 0.0, -50_000.0), 4.0)],
            4.0,
        ),
    );
    s.sensors.environment.visibility = 10_000.0;
    s.sensors.environment.daylight = 1.0;
    s.sensors.force_hold(boat, ship);
    (s, boat, ship)
}

fn run(s: &mut SimState) -> Vec<Order> {
    let mut orders = Vec::new();
    update(s, &mut orders);
    orders
}

#[test]
fn an_escort_coming_at_the_boat_sends_it_down_and_away() {
    // A destroyer 4 km east heading west, at the boat.
    let (mut s, boat, _) = scene(4, DVec3::new(4000.0, 0.0, 0.0), 1.5 * std::f64::consts::PI);
    let orders = run(&mut s);
    assert_eq!(s.ai.boats.mode(boat), BoatMode::Evade);
    assert!(s.ai.boats.controls(boat));
    let course = orders.iter().find_map(|o| match o.command {
        Command::Course(c) => Some(c),
        _ => None,
    });
    // Straight away from it: west.
    assert!((course.unwrap() - 1.5 * std::f64::consts::PI).abs() < 0.02);
    assert!(
        orders
            .iter()
            .any(|o| matches!(o.command, Command::Depth(d) if d > 20.0))
    );
    // The same destroyer steaming away: no threat beyond the close range.
    let (mut s, boat, _) = scene(4, DVec3::new(4000.0, 0.0, 0.0), 0.5 * std::f64::consts::PI);
    run(&mut s);
    assert_ne!(s.ai.boats.mode(boat), BoatMode::Evade);
}

#[test]
fn a_merchant_is_shadowed_by_day_reported_and_attacked_at_night() {
    let (mut s, boat, ship) = scene(100, DVec3::new(9000.0, 0.0, -3000.0), 0.0);
    let orders = run(&mut s);
    assert_eq!(s.ai.boats.mode(boat), BoatMode::Shadow);
    assert_eq!(s.ai.boats.target(boat), Some(ship));
    assert!(
        orders
            .iter()
            .any(|o| matches!(o.command, Command::Course(_)))
    );
    let reports = s.ai.boats.take_reports();
    assert_eq!(reports, vec![ShadowReport { boat, target: ship }]);
    // Night: the boat closes in.
    s.sensors.environment.daylight = 0.0;
    s.tick = Tick(u64::from(TICKS_PER_SECOND));
    run(&mut s);
    assert_eq!(s.ai.boats.mode(boat), BoatMode::Attack);
    // An unarmed boat (a tanker) does not shadow.
    let (mut s, boat, _) = scene(100, DVec3::new(9000.0, 0.0, -3000.0), 0.0);
    s.weapons = Default::default();
    s.weapons.on_spawn(boat, &s.classes[1].clone());
    s.weapons.on_spawn(UnitId(1), &s.classes[2].clone());
    run(&mut s);
    assert_eq!(s.ai.boats.mode(boat), BoatMode::Patrol);
}

#[test]
fn the_station_lies_ahead_and_abeam_on_the_boats_side() {
    // Convoy at the origin steering north; the boat to the east (starboard).
    let st = shadow_station(DVec3::new(5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 10_000.0);
    let d = horizontal(st);
    assert!((d - 8000.0).abs() < 1e-6, "{d}");
    assert!(
        st.x > 0.0 && st.z < 0.0,
        "ahead (north, −z) and to starboard: {st}"
    );
    // To port: the mirror.
    let st = shadow_station(DVec3::new(-5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 10_000.0);
    assert!(st.x < 0.0 && st.z < 0.0, "{st}");
    // Poor visibility: not nearer than the least distance.
    let st = shadow_station(DVec3::new(5000.0, 0.0, 0.0), DVec3::ZERO, 0.0, 1000.0);
    assert!((horizontal(st) - SHADOW_MIN).abs() < 1e-6);
}
