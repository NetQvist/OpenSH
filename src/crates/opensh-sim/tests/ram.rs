//! Merchants ramming a surfaced boat (`ram`): an armed-convoy merchant that sees a hostile
//! boat surfaced close by turns and runs it down; a boat that dives, a neutral merchant
//! and a boat farther off are left alone.

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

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
                max_speed: 11.0 * KNOT,
                power: 5_000.0 * HP,
                rpm: 100.0,
            },
            ..ShipParams::default()
        }),
    }
}

fn boat() -> UnitClass {
    UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    power: 3200.0 * HP,
                    rpm: 470.0,
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                power: 750.0 * HP,
                rpm: 296.0,
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        }),
    }
}

/// A merchant of `side` steaming north at 8 kt from the origin and a stopped Axis boat
/// (the player) surfaced at `boat_at`.
fn world(side: Side, boat_at: DVec3) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(11);
    let c = state.add_class(cargo());
    let b = state.add_class(boat());
    let speed = 8.0 * KNOT;
    let ship = state.spawn(
        "merchant",
        UnitKind::Ship,
        side,
        c,
        false,
        Body {
            speed,
            ..Body::default()
        },
    );
    state.ai.set_route(
        ship,
        Route::new(
            vec![Waypoint::new(DVec3::new(0.0, 0.0, -40_000.0), speed)],
            speed,
        ),
    );
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: boat_at,
            ..Body::default()
        },
    );
    (state, ship, boat)
}

/// Runs `seconds`; the first collision time, whether the merchant was ramming, and the
/// closest approach (m).
fn run(state: &mut SimState, ship: UnitId, boat: UnitId, seconds: f64) -> (Option<f64>, bool, f64) {
    let mut events = Vec::new();
    let (mut hit, mut ramming, mut closest) = (None, false, f64::INFINITY);
    for tick in 0..(seconds * 20.0) as usize {
        let first = events.len();
        step(state, &[], &mut events);
        ramming |= state.ram.target(ship) == Some(boat);
        let d = state.bodies[ship.index()].position - state.bodies[boat.index()].position;
        closest = closest.min(d.length());
        if hit.is_none()
            && events[first..]
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::Collision { .. }))
        {
            hit = Some(tick as f64 / 20.0);
        }
    }
    (hit, ramming, closest)
}

/// From any side within the ramming range the merchant gets the boat: abeam inside its
/// turning circle it opens out and comes back (`ram::OPEN_OUT`), elsewhere it turns onto
/// the tangent that ends with the boat dead ahead.
#[test]
fn merchant_rams_from_every_side() {
    for (x, z) in [
        (300.0, -100.0),
        (-300.0, 0.0),
        (600.0, 600.0),
        (-1000.0, -800.0),
        (0.0, -1400.0),
        (1200.0, 300.0),
    ] {
        let (mut s, ship, boat) = world(Side::Allies, DVec3::new(x, 0.0, z));
        let (hit, ramming, closest) = run(&mut s, ship, boat, 1200.0);
        println!("boat at ({x}, {z}): collision at {hit:?} s, closest {closest:.0} m");
        assert!(ramming, "({x}, {z})");
        assert!(hit.is_some_and(|t| t < 900.0), "({x}, {z}): {hit:?}");
    }
}

#[test]
fn merchant_rams_a_surfaced_boat_close_abeam() {
    // 900 m on the starboard bow: the merchant turns towards it and rams.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(800.0, 0.0, -400.0));
    let (hit, ramming, closest) = run(&mut s, ship, boat, 900.0);
    println!("ram from 900 m: collision at {hit:?} s, closest {closest:.0} m");
    assert!(ramming);
    assert!(hit.is_some_and(|t| t < 600.0), "{hit:?}");
    let snap = opensh_sim::Snapshot::capture(&s);
    assert!(
        snap.units
            .iter()
            .any(|u| u.id == ship && (u.ramming || hit.is_some()))
    );
}

#[test]
fn neutral_or_distant_merchants_and_dived_boats_are_not_rammed() {
    // Neutral merchant: keeps clear instead.
    let (mut s, ship, boat) = world(Side::Neutral, DVec3::new(800.0, 0.0, -400.0));
    let (hit, ramming, _) = run(&mut s, ship, boat, 600.0);
    assert!(!ramming && hit.is_none());
    // 3 km off: not close enough.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(3000.0, 0.0, -400.0));
    let (_, ramming, _) = run(&mut s, ship, boat, 120.0);
    assert!(!ramming);
    // The boat dives as the merchant turns: the merchant gives up and resumes its course.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(800.0, 0.0, -400.0));
    let (_, ramming, _) = run(&mut s, ship, boat, 60.0);
    assert!(ramming);
    let mut events = Vec::new();
    step(
        &mut s,
        &[Order {
            unit: boat,
            command: Command::Depth(60.0),
        }],
        &mut events,
    );
    let (_, _, _) = run(&mut s, ship, boat, 120.0);
    assert_eq!(s.ram.target(ship), None);
    let heading = s.bodies[ship.index()].heading.to_degrees();
    let (_, _, _) = run(&mut s, ship, boat, 300.0);
    let later = s.bodies[ship.index()].heading.to_degrees();
    println!("after the dive: heading {heading:.0}° → {later:.0}°");
    assert!(
        later.rem_euclid(360.0) < 20.0 || later.rem_euclid(360.0) > 340.0,
        "{later}"
    );
}
