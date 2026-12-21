//! Ramming (twoteam/ai_escorts_spec_two_team.md 7.5 (A)): no ship turns in to ram. A heavy
//! merchant keeps her course and does not swerve from a hostile boat in her path; an
//! unarmed merchant, once attacked, runs and zig-zags (the observer, 2026-12-12, from play);
//! a neutral merchant keeps clear; an escort on its run steers through the lead point.

use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step};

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

/// Runs `seconds`; the first collision time, the closest approach (m) and the largest
/// heading change from north (degrees) before the first collision.
fn run(state: &mut SimState, ship: UnitId, boat: UnitId, seconds: f64) -> (Option<f64>, f64, f64) {
    let mut events = Vec::new();
    let (mut hit, mut closest, mut turned) = (None, f64::INFINITY, 0.0_f64);
    for tick in 0..(seconds * 20.0) as usize {
        let first = events.len();
        step(state, &[], &mut events);
        let d = state.bodies[ship.index()].position - state.bodies[boat.index()].position;
        closest = closest.min(d.length());
        let h = state.bodies[ship.index()]
            .heading
            .to_degrees()
            .rem_euclid(360.0);
        // Up to the first collision: a merchant that has rammed a hostile boat is alerted
        // and may turn away afterwards.
        if hit.is_none() {
            turned = turned.max(h.min(360.0 - h));
        }
        if hit.is_none()
            && events[first..]
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::Collision { .. }))
        {
            hit = Some(tick as f64 / 20.0);
        }
    }
    (hit, closest, turned)
}

/// No merchant turns in on a boat: one off her bow but clear of her track, abeam or far
/// ahead is passed on her course.
#[test]
fn merchant_never_turns_in_on_a_boat() {
    for (x, z) in [
        (60.0, -350.0),
        (-60.0, -330.0),
        (300.0, -100.0),
        (-300.0, 0.0),
        (800.0, -400.0),
    ] {
        let (mut s, ship, boat) = world(Side::Allies, DVec3::new(x, 0.0, z));
        let (hit, closest, turned) = run(&mut s, ship, boat, 300.0);
        println!(
            "boat at ({x}, {z}): collision {hit:?}, closest {closest:.0} m, turned {turned:.1} deg"
        );
        assert!(hit.is_none() && turned < 5.0, "({x}, {z})");
    }
}

/// A merchant heavier than 800 long tons does not swerve from a hostile boat in her path:
/// she runs it down by keeping on.
#[test]
fn heavy_merchant_keeps_on_over_a_boat_in_her_path() {
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(0.0, 0.0, -350.0));
    let (hit, _, turned) = run(&mut s, ship, boat, 300.0);
    println!("boat dead ahead: collision {hit:?}, turned {turned:.1} deg");
    assert!(hit.is_some_and(|t| t < 120.0) && turned < 5.0, "{hit:?}");
}

/// Attacked (rounds, a hit), an unarmed merchant runs from the boat it sees at flank speed
/// and zig-zags (OpenSH's `merchant_flight`); she never comes at it.
#[test]
fn attacked_merchant_runs_and_zigzags() {
    // A surfaced boat 1500 m on her starboard beam; the merchant is alerted.
    let (mut s, ship, boat) = world(Side::Allies, DVec3::new(1500.0, 0.0, 0.0));
    s.fidelity
        .set(opensh_sim::fidelity::Switch::MerchantFlight, true);
    let now = s.tick;
    s.ai.alert(ship, now);
    let mut events = Vec::new();
    let mut headings = Vec::new();
    for tick in 0..(900.0 * 20.0) as usize {
        step(&mut s, &[], &mut events);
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

/// An escort on its run comes at a surfaced boat close abeam through the lead point at
/// full speed (twoteam/ai_escorts_spec_two_team.md 4.5, 7.5 (A)).
#[test]
fn escort_runs_down_a_boat_close_abeam() {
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
    let mut hit = None;
    for tick in 0..(600.0 * 20.0) as usize {
        let first = events.len();
        step(&mut state, &[], &mut events);
        if events[first..]
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Collision { .. }))
        {
            hit = Some(tick as f64 / 20.0);
            break;
        }
    }
    println!("escort, boat 150 m abeam: collision at {hit:?} s");
    assert!(hit.is_some_and(|t| t < 400.0), "{hit:?}");
}

#[test]
fn neutral_merchants_keep_clear() {
    let (mut s, ship, boat) = world(Side::Neutral, DVec3::new(0.0, 0.0, -350.0));
    let (hit, closest, _) = run(&mut s, ship, boat, 300.0);
    println!("neutral merchant, boat dead ahead: collision {hit:?}, closest {closest:.0} m");
    assert!(hit.is_none());
}
