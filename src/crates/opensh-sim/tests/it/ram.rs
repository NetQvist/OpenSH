//! Ramming (`ram`): escorts come at a surfaced boat; an unarmed merchant rams only a boat
//! a few hundred metres off her bow and otherwise, once attacked, runs and zig-zags (the
//! observer, 2026-12-12, from play); a neutral merchant, a boat farther off or abeam and a
//! boat that dives are left alone.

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

/// The first second at which the merchant takes the boat as its ramming target, and the
/// range then (m).
fn ram_start(state: &mut SimState, ship: UnitId, boat: UnitId, seconds: f64) -> Option<(f64, f64)> {
    let mut events = Vec::new();
    for tick in 0..(seconds * 20.0) as usize {
        step(state, &[], &mut events);
        if state.ram.target(ship) == Some(boat) {
            let d = state.bodies[ship.index()].position - state.bodies[boat.index()].position;
            return Some((tick as f64 / 20.0, d.x.hypot(d.z)));
        }
    }
    None
}

/// A boat stopped a few hundred metres off the merchant's bow, on her course: she runs it
/// down.
#[test]
fn merchant_rams_a_boat_close_off_her_bow() {
    for (x, z) in [(0.0, -350.0), (40.0, -380.0), (-30.0, -330.0)] {
        let (mut s, ship, boat) = world(Side::Allies, DVec3::new(x, 0.0, z));
        let (hit, ramming, closest) = run(&mut s, ship, boat, 300.0);
        println!("boat at ({x}, {z}): collision at {hit:?} s, closest {closest:.0} m");
        assert!(ramming, "({x}, {z})");
        assert!(hit.is_some_and(|t| t < 120.0), "({x}, {z}): {hit:?}");
    }
}

/// The observer's rule of thumb: an unarmed freighter does not turn in to ram from a
/// kilometre or more, nor a boat abeam or astern. One dead ahead on her course is taken
/// only once it is a few hundred metres off.
#[test]
fn merchant_does_not_turn_in_from_afar_or_abeam() {
    for (x, z) in [
        (300.0, -100.0),
        (-300.0, 0.0),
        (600.0, 600.0),
        (800.0, -400.0),
        (-1000.0, -800.0),
        (1200.0, 300.0),
        (0.0, 300.0),
    ] {
        let (mut s, ship, boat) = world(Side::Allies, DVec3::new(x, 0.0, z));
        let (hit, ramming, closest) = run(&mut s, ship, boat, 600.0);
        println!("boat at ({x}, {z}): ramming {ramming}, closest {closest:.0} m");
        assert!(!ramming && hit.is_none(), "({x}, {z})");
    }
    // 1.4 km dead ahead: no turn while she is far; if she takes it, only close.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(0.0, 0.0, -1400.0));
    let start = ram_start(&mut s, ship, boat, 600.0);
    println!("boat 1.4 km dead ahead: ramming from {start:?} (s, m)");
    if let Some((_, range)) = start {
        assert!(
            range <= opensh_sim::ram::OPPORTUNITY_RANGE + 20.0,
            "{range}"
        );
    }
}

/// Attacked (rounds, a hit), an unarmed merchant runs from the boat it sees at flank speed
/// and zig-zags; she never comes at it.
#[test]
fn attacked_merchant_runs_and_zigzags() {
    // A surfaced boat 1500 m on her starboard beam; the merchant is alerted.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(1500.0, 0.0, 0.0));
    let now = s.tick;
    s.ai.alert(ship, now);
    let mut events = Vec::new();
    let mut headings = Vec::new();
    for tick in 0..(900.0 * 20.0) as usize {
        step(&mut s, &[], &mut events);
        assert_eq!(s.ram.target(ship), None);
        if tick >= 3600 && tick % 200 == 0 {
            headings.push(
                s.bodies[ship.index()]
                    .heading
                    .to_degrees()
                    .rem_euclid(360.0),
            );
        }
    }
    let d = s.bodies[ship.index()].position - s.bodies[boat.index()].position;
    let (lo, hi) = headings
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
    let speed = s.bodies[ship.index()].speed / KNOT;
    println!(
        "after 15 min: {:.0} m from the boat, {speed:.1} kn, headings {lo:.0}°..{hi:.0}°, threat {:?}",
        d.x.hypot(d.z),
        s.ai.threat(ship)
    );
    // Away from the boat (west), on legs either side of the run.
    assert!(d.x.hypot(d.z) > 4000.0);
    assert!(speed > 10.0, "flank: {speed}");
    assert!((200.0..340.0).contains(&lo) && (200.0..340.0).contains(&hi));
    assert!(hi - lo > 35.0, "zig-zag: {lo}..{hi}");
}

/// An escort comes at a surfaced boat from any side, even close abeam inside its turning
/// circle (it opens out and comes back in on the tangent, `ram::steer`).
#[test]
fn escort_rams_a_boat_close_abeam() {
    let mut state = SimState::new(11);
    let e = state.add_class(opensh_sim::asw::stand_in_escort_class());
    let b = state.add_class(boat());
    let speed = 10.0 * KNOT;
    let escort = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body {
            speed,
            ..Body::default()
        },
    );
    state.ai.set_route(
        escort,
        Route::new(
            vec![Waypoint::new(DVec3::new(0.0, 0.0, -40_000.0), speed)],
            speed,
        ),
    );
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(150.0, 0.0, 50.0),
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    let (mut hit, mut opened) = (None, false);
    for tick in 0..(600.0 * 20.0) as usize {
        let first = events.len();
        step(&mut state, &[], &mut events);
        opened |= state.ram.opening(escort);
        if events[first..]
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Collision { .. }))
        {
            hit = Some(tick as f64 / 20.0);
            break;
        }
    }
    println!("escort, boat 150 m abeam: collision at {hit:?} s, opened out {opened}");
    assert!(hit.is_some_and(|t| t < 400.0), "{hit:?}");
}

#[test]
fn neutral_merchants_and_dived_boats_are_not_rammed() {
    // Neutral merchant: keeps clear instead.
    let (mut s, ship, boat) = world(Side::Neutral, DVec3::new(60.0, 0.0, -350.0));
    let (hit, ramming, _) = run(&mut s, ship, boat, 300.0);
    assert!(!ramming && hit.is_none());
    // The boat dives as the merchant comes at it: she gives up and resumes her course.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(150.0, 0.0, -390.0));
    let start = ram_start(&mut s, ship, boat, 30.0);
    assert!(start.is_some(), "she takes the boat close off her bow");
    let mut events = Vec::new();
    step(
        &mut s,
        &[Order {
            unit: boat,
            command: Command::Depth(60.0),
        }],
        &mut events,
    );
    let _ = run(&mut s, ship, boat, 120.0);
    assert_eq!(s.ram.target(ship), None);
    let _ = run(&mut s, ship, boat, 300.0);
    let later = s.bodies[ship.index()].heading.to_degrees();
    println!("after the dive: heading {later:.0}°");
    assert!(
        later.rem_euclid(360.0) < 20.0 || later.rem_euclid(360.0) > 340.0,
        "{later}"
    );
}
