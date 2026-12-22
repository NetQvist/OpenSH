//! The sea floor (`seabed`): resting on the bottom, gentle and hard contacts, grounding on a
//! slope, wrecks on the floor. Synthetic classes with the stock Type VIIC's and a C2-like
//! cargo ship's numbers (as in `tests/physics.rs`).

use crate::common::viic_at;
use std::sync::Arc;

use glam::{DVec2, DVec3};

use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::seabed::{FlatSeabed, SeabedSource, SlopedSeabed};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, Snapshot,
    TICKS_PER_SECOND, UnitClass, UnitId, UnitKind, step,
};

const HP: f64 = 745.7;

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
        unit_type: 102,
        ..ShipParams::default()
    }
}

fn world(
    params: ClassParams,
    kind: UnitKind,
    body: Body,
    floor: impl SeabedSource + 'static,
) -> (SimState, UnitId) {
    let mut s = SimState::new(7);
    let class = s.add_class(UnitClass {
        name: "test".into(),
        model: String::new(),
        params,
    });
    let id = s.spawn("u", kind, Side::Axis, class, true, body);
    s.physics.set_crew_orders(false);
    s.set_seabed(Some(Arc::new(floor)));
    (s, id)
}

/// A VIIC with its keel at `keel` metres.
fn boat(keel: f64, speed: f64, floor: impl SeabedSource + 'static) -> (SimState, UnitId) {
    let body = Body {
        position: DVec3::new(0.0, -(keel - 5.8), 0.0),
        speed,
        ..Body::default()
    };
    world(
        ClassParams::Submarine(viic_at(5.8, 5.8)),
        UnitKind::Submarine,
        body,
        floor,
    )
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64, events: &mut Vec<SimEvent>) {
    step(s, orders, events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        step(s, &[], events);
    }
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

fn keel(s: &SimState, id: UnitId) -> f64 {
    s.bodies[id.index()].depth() + 5.8
}

fn contacts(events: &[SimEvent], id: UnitId) -> Vec<(f64, bool)> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::SeabedContact {
                unit,
                speed,
                damaged,
            } if unit == id => Some((speed, damaged)),
            _ => None,
        })
        .collect()
}

#[test]
fn no_source_no_floor() {
    let mut s = SimState::new(1);
    let class = s.add_class(UnitClass {
        name: "test".into(),
        model: String::new(),
        params: ClassParams::Submarine(viic_at(5.8, 5.8)),
    });
    let id = s.spawn(
        "u",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body::default(),
    );
    s.physics.set_crew_orders(false);
    let mut events = Vec::new();
    run(
        &mut s,
        &[
            order(id, Command::Depth(150.0)),
            order(id, Command::Telegraph(EngineOrder::Standard)),
        ],
        400.0,
        &mut events,
    );
    assert!(keel(&s, id) > 140.0, "{}", keel(&s, id));
    assert!(contacts(&events, id).is_empty());
    let p = Snapshot::capture(&s).player.unwrap();
    assert_eq!(p.depth_under_keel, None);
}

#[test]
fn ordered_below_the_floor_she_rests_on_it() {
    let (mut s, id) = boat(20.0, 0.0, FlatSeabed(80.0));
    let mut events = Vec::new();
    let deepest = |s: &SimState| {
        let b = s.bodies[id.index()];
        keel(s, id) + 0.4 * 67.4 * b.pitch.sin().abs()
    };
    let mut worst: f64 = 0.0;
    step(
        &mut s,
        &[
            order(id, Command::Depth(150.0)),
            order(id, Command::Telegraph(EngineOrder::Standard)),
        ],
        &mut events,
    );
    for _ in 0..240 * TICKS_PER_SECOND {
        step(&mut s, &[], &mut events);
        worst = worst.max(deepest(&s));
    }
    let p = Snapshot::capture(&s).player.unwrap();
    let b = s.bodies[id.index()];
    println!(
        "on the floor: keel {:.2} m (deepest station {:.2}), pitch {:.1}°, speed {:.2} m/s, \
         under keel {:?}, contacts {:?}, integrity {:.3}",
        keel(&s, id),
        deepest(&s),
        b.pitch.to_degrees(),
        b.speed,
        p.depth_under_keel,
        contacts(&events, id),
        s.damage.integrity(id)
    );
    // The planes hold her on the floor: level, sliding slowly against the friction.
    assert!(p.on_bottom);
    assert!((deepest(&s) - 80.0).abs() < 0.05, "{}", deepest(&s));
    assert!(p.depth_under_keel.unwrap().abs() < 0.1);
    assert_eq!(p.seabed_depth, Some(80.0));
    assert_eq!(contacts(&events, id).len(), 1);
    assert!(s.units[id.index()].alive);
    // Stopped, a trimmed (neutral) boat stays where she is; never below the floor.
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        120.0,
        &mut events,
    );
    worst = worst.max(deepest(&s));
    let b = s.bodies[id.index()];
    println!(
        "stopped: keel {:.2} m, speed {:.3} m/s, deepest ever {worst:.3} m",
        keel(&s, id),
        b.speed
    );
    assert!(worst <= 80.01, "{worst}");
    assert!(b.speed.abs() < 0.2 && keel(&s, id) > 75.0);
}

#[test]
fn ordered_up_she_lifts_off_the_floor() {
    // On the floor at 25 m under way, ordered to 12 m: the planes and the dive tank lift
    // her off (bow up, the stern the last to leave) instead of the floor holding her level
    // and down.
    let (mut s, id) = boat(20.0, 0.0, FlatSeabed(25.0));
    let mut events = Vec::new();
    run(
        &mut s,
        &[
            order(id, Command::Depth(40.0)),
            order(id, Command::Telegraph(EngineOrder::Standard)),
        ],
        60.0,
        &mut events,
    );
    assert!(s.seabed.in_contact(id), "keel {:.2}", keel(&s, id));
    run(
        &mut s,
        &[order(id, Command::Depth(12.0))],
        90.0,
        &mut events,
    );
    let b = s.bodies[id.index()];
    println!(
        "ordered up from the floor: keel {:.2} m after 90 s, pitch {:.1}°",
        keel(&s, id),
        b.pitch.to_degrees()
    );
    assert!(!s.seabed.in_contact(id));
    assert!((keel(&s, id) - 12.0).abs() < 2.0, "{}", keel(&s, id));
}

#[test]
fn slow_settle_does_little_damage() {
    // At 70 m and 2 kt, ordered to 90 m: the planes take her down at a few cm/s onto the
    // floor at 80 m.
    let (mut s, id) = boat(70.0, 1.0, FlatSeabed(80.0));
    let mut events = Vec::new();
    run(
        &mut s,
        &[
            order(id, Command::Depth(90.0)),
            order(id, Command::Speed(1.0)),
        ],
        400.0,
        &mut events,
    );
    let c = contacts(&events, id);
    println!(
        "settle: keel {:.2} m, contacts {c:?}, integrity {:.3}",
        keel(&s, id),
        s.damage.integrity(id)
    );
    assert_eq!(c.len(), 1, "{c:?}");
    // The figure ½·v² × 10 passes 0.1 from
    // about 0.14 m/s, so even a slow settle marks the hull, but only by a few charge units.
    assert!(c[0].0 < 0.5, "{c:?}");
    assert_eq!(c[0].1, c[0].0 > 0.15, "{c:?}");
    assert!(s.damage.integrity(id) > 0.99);
    assert!((keel(&s, id) - 80.0).abs() < 1.0);
}

#[test]
fn fast_dive_into_the_floor_damages() {
    let (mut s, id) = boat(20.0, 7.6 * KNOT, FlatSeabed(60.0));
    let mut events = Vec::new();
    run(
        &mut s,
        &[
            order(id, Command::Depth(150.0)),
            order(id, Command::Telegraph(EngineOrder::Flank)),
        ],
        4.0,
        &mut events,
    );
    // The planes' lowest health on the way: the men mend them while she lies there (every
    // job at once at full pace).
    let mut planes = 1.0f64;
    for _ in 0..116 {
        run(&mut s, &[], 1.0, &mut events);
        planes = planes.min(
            s.damage
                .system_health(id, opensh_sim::damage::BoatSystem::BowPlanes),
        );
    }
    let c = contacts(&events, id);
    let integrity = s.damage.integrity(id);
    println!("dive: contacts {c:?}, integrity {integrity:.3}, bow planes {planes:.2}");
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].1 && c[0].0 > 1.0, "{c:?}");
    assert!(integrity < 1.0);
    assert!(planes < 1.0);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Damaged { unit, .. } if unit == id))
    );
    // Bow first (12° down), then she lies on the floor.
    assert!(keel(&s, id) <= 60.01 && keel(&s, id) > 55.0);
}

/// Floor 30 m at the origin, rising 5 cm per metre to the north (−z).
fn shoal() -> SlopedSeabed {
    SlopedSeabed {
        depth: 30.0,
        gradient: DVec2::new(0.0, 0.05),
    }
}

#[test]
fn surfaced_boat_runs_aground_on_a_slope() {
    let (mut s, id) = boat(5.8, 8.0 * KNOT, shoal());
    let mut events = Vec::new();
    // The engines hold the spawn speed (they otherwise answer the nearest telegraph step).
    run(
        &mut s,
        &[order(id, Command::Speed(8.0 * KNOT))],
        120.0,
        &mut events,
    );
    let b = s.bodies[id.index()];
    let c = contacts(&events, id);
    println!(
        "boat aground at z {:.0} m (floor {:.1} m), speed {:.2}, contacts {c:?}, integrity {:.3}",
        b.position.z,
        shoal().depth_at(0.0, b.position.z).unwrap(),
        b.speed,
        s.damage.integrity(id)
    );
    assert_eq!(c.len(), 1);
    assert!(c[0].1 && c[0].0 > 1.5, "{c:?}");
    assert!(s.units[id.index()].alive);
    assert!(b.speed.abs() < 0.1);
    assert!(s.seabed.aground(id));
    // Keel 5.8 m: the bow (27 m ahead) grounds where the floor is 5.8 m.
    assert!((-480.0..-440.0).contains(&b.position.z), "{}", b.position.z);
    // She can back off.
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::FullAstern))],
        60.0,
        &mut events,
    );
    let back = s.bodies[id.index()];
    println!(
        "backing off: z {:.0} m, speed {:.2} m/s, aground {}, screws {:.2}, flooding {:.2}, y {:.2}",
        back.position.z,
        back.speed,
        s.seabed.aground(id),
        s.damage
            .system_health(id, opensh_sim::damage::BoatSystem::Propellers),
        s.damage.flooding(id),
        back.position.y
    );
    assert!(back.position.z > b.position.z + 20.0);
    assert!(!s.seabed.aground(id));
}

#[test]
fn a_boat_stopped_aground_keeps_her_hull() {
    let (mut s, id) = boat(5.8, 8.0 * KNOT, shoal());
    let mut events = Vec::new();
    // Driven on for a while: she pounds.
    run(
        &mut s,
        &[order(id, Command::Speed(8.0 * KNOT))],
        150.0,
        &mut events,
    );
    assert!(s.seabed.aground(id));
    let driven = s.damage.integrity(id);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        60.0,
        &mut events,
    );
    let stopped = s.damage.integrity(id);
    // Ten minutes at rest on the shoal, longer than a driven boat lasts.
    run(&mut s, &[], 600.0, &mut events);
    let rest = s.damage.integrity(id);
    println!("integrity driven {driven:.3}, stopped {stopped:.3}, after the rest {rest:.3}");
    assert!(driven < 0.95, "{driven}");
    assert!(s.units[id.index()].alive);
    assert!(s.seabed.aground(id));
    assert!(rest >= stopped, "{rest} {stopped}");
}

#[test]
fn ship_runs_aground_and_is_holed() {
    let body = Body {
        speed: 10.0 * KNOT,
        ..Body::default()
    };
    let (mut s, id) = world(ClassParams::Ship(cargo()), UnitKind::Ship, body, shoal());
    let mut events = Vec::new();
    run(&mut s, &[], 120.0, &mut events);
    let b = s.bodies[id.index()];
    let c = contacts(&events, id);
    println!(
        "ship aground at z {:.0} m, speed {:.2}, contacts {c:?}, integrity {:.3}, flooding {:.3}",
        b.position.z,
        b.speed,
        s.damage.integrity(id),
        s.damage.flooding(id)
    );
    assert_eq!(c.len(), 1);
    assert!(c[0].1);
    assert!(b.speed.abs() < 0.1);
    assert!(s.damage.integrity(id) < 1.0);
}

#[test]
fn units_below_the_floor_at_the_start_are_exempt() {
    // A ship in a harbour the relief makes 5 m deep: no contact, no damage until clear.
    let (mut s, id) = world(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        Body {
            speed: 3.0,
            ..Body::default()
        },
        FlatSeabed(5.0),
    );
    let mut events = Vec::new();
    run(&mut s, &[], 30.0, &mut events);
    assert!(contacts(&events, id).is_empty());
    assert_eq!(s.damage.integrity(id), 1.0);
    assert!(s.bodies[id.index()].speed > 2.5);
}

#[test]
fn a_wreck_rests_on_the_floor() {
    let (mut s, id) = world(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        Body::default(),
        FlatSeabed(60.0),
    );
    for c in 0..s.damage.compartments(id).len() {
        s.damage.add_water(id, c, 1.0e6);
    }
    let mut events = Vec::new();
    run(&mut s, &[], 900.0, &mut events);
    assert!(!s.units[id.index()].alive);
    let y = s.bodies[id.index()].position.y;
    println!("wreck at y {y:.2} m (keel on 60 m: {:.2})", 8.5 - 60.0);
    assert!((y - (8.5 - 60.0)).abs() < 0.01, "{y}");
}

#[test]
fn deterministic() {
    let run_once = || {
        let (mut s, id) = boat(20.0, 7.6 * KNOT, shoal());
        let mut events = Vec::new();
        run(
            &mut s,
            &[order(id, Command::Depth(150.0))],
            200.0,
            &mut events,
        );
        (s.bodies[id.index()], events.len())
    };
    assert_eq!(run_once(), run_once());
}

/// An AI ship whose course leads onto a bank keeps off it (`avoid`, shoals): the cargo ship
/// at 10 kt bound for a waypoint 60 km north, the floor rising 2 cm a metre to the north
/// (her keel would touch about 1 km ahead), turns along the bank and does not run aground
/// in 20 minutes.
#[test]
fn an_ai_ship_keeps_off_a_bank_on_her_route() {
    let body = Body {
        speed: 10.0 * KNOT,
        ..Body::default()
    };
    let bank = SlopedSeabed {
        depth: 30.0,
        gradient: DVec2::new(0.0, 0.02),
    };
    let (mut s, id) = world(ClassParams::Ship(cargo()), UnitKind::Ship, body, bank);
    s.units[id.index()].player = false;
    s.refresh_player();
    s.ai.set_route(
        id,
        opensh_sim::ai::Route::new(
            vec![opensh_sim::ai::Waypoint::new(
                DVec3::new(0.0, 0.0, -60_000.0),
                10.0 * KNOT,
            )],
            10.0 * KNOT,
        ),
    );
    let mut events = Vec::new();
    let mut nearest = f64::INFINITY;
    for _ in 0..1200 {
        run(&mut s, &[], 1.0, &mut events);
        let b = s.bodies[id.index()];
        nearest = nearest.min(s.seabed.depth_at(b.position.x, b.position.z).unwrap());
    }
    let b = s.bodies[id.index()];
    println!(
        "kept off the bank: shallowest water under her {nearest:.1} m (keel 8.5 m), at z {:.0} m, \
         {:.2} m/s, heading {:.0}°, contacts {:?}",
        b.position.z,
        b.speed,
        b.heading.to_degrees().rem_euclid(360.0),
        contacts(&events, id)
    );
    assert!(contacts(&events, id).is_empty());
    assert!(nearest > 9.5);
    assert_eq!(s.damage.integrity(id), 1.0);
    // Along the bank, still under way.
    assert!(b.position.x.abs() > 3000.0 && b.speed > 3.0);
}

/// A boat heavy with damage water in her bow compartment, stopped and out of battery,
/// sinks onto the floor: resting there she is in contact (held up, no vertical speed); an
/// emergency blow lifts her off and she comes up. The blow at depth gives about a tenth of
/// her reserve (the fast blow stops at nine tenths
/// full, the ordinary blow does nothing deeper than its line), so she carries less damage
/// water than the 0.77 of the reserve she had when the blow emptied the tanks at any depth.
#[test]
fn a_flooded_boat_rests_on_the_floor_and_blows_off_it() {
    // The floor 6 m below: the damage control clears the water before she sinks much
    // further against her up-and-down resistance (was 7.5 m).
    let (mut s, id) = boat(40.0, 0.0, FlatSeabed(46.0));
    let reserve = s.damage.reserve_buoyancy(id);
    let last = s.damage.compartments(id).len() - 1;
    let mut events = Vec::new();
    run(&mut s, &[order(id, Command::Depth(40.0))], 5.0, &mut events);
    s.damage.add_water(id, last, 0.08 * reserve);
    s.physics.set_battery(id, 0.0);
    // The pumps are wrecked: the water stays.
    s.damage
        .set_system_health(id, opensh_sim::damage::BoatSystem::Pumps, 0.0);
    for _ in 0..12 {
        run(&mut s, &[], 50.0, &mut events);
        let b = s.bodies[id.index()];
        println!(
            "keel {:.2} pitch {:.1} vs {:.3} contact {} under {:?} flood {:.2} dmg {:.2}",
            keel(&s, id),
            b.pitch.to_degrees(),
            b.vertical_speed,
            s.seabed.in_contact(id),
            opensh_sim::seabed::depth_under_keel(&s, id),
            s.physics.main_flooded(id),
            s.damage.flooding(id)
        );
    }
    assert!(s.seabed.in_contact(id), "keel {:.2}", keel(&s, id));
    run(&mut s, &[order(id, Command::BlowBallast)], 1.0, &mut events);
    for _ in 0..12 {
        run(&mut s, &[], 50.0, &mut events);
        let b = s.bodies[id.index()];
        println!(
            "up: keel {:.2} pitch {:.1} vs {:.3} contact {} flood {:.2} air {:.2} dmg {:.2}",
            keel(&s, id),
            b.pitch.to_degrees(),
            b.vertical_speed,
            s.seabed.in_contact(id),
            s.physics.main_flooded(id),
            s.physics.air(id),
            s.damage.flooding(id)
        );
    }
    assert!(!s.seabed.in_contact(id));
    assert!(keel(&s, id) < 15.0, "{}", keel(&s, id));
}
