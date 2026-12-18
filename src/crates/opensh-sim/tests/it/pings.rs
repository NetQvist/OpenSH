//! An enemy active sonar's pings, one by one (`PingHeard`), and the rate-limited
//! "Enemy is pinging us" report (`Pinged`) that comes with a heard ping: tied to the sonar's
//! own result (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the player hears" (A);
//! synthetic, no data: the stock `AI_Sonar`, `AcousticSet::ai_sonar`).

use glam::DVec3;

use crate::common::boat_class;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::sensors::acoustic::{AcousticSet, PING_REPORT_INTERVAL, ping_interval};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step};

/// The player's boat 1 km ahead of a stopped enemy ship whose active sonar is on (`on`),
/// her reference point `depth` m down (her keel 4.8 m deeper).
fn world_at(side: Side, on: bool, depth: f64) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(7);
    let b = state.add_class(boat_class());
    let s = state.add_class(UnitClass {
        name: "pinger".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 80.0,
                beam: 10.0,
                draught: 4.0,
            },
            mass: 1.0e6,
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -depth, -1000.0),
            ..Body::default()
        },
    );
    let ship = state.spawn("ship", UnitKind::Ship, side, s, false, Body::default());
    let acoustic = &mut state.sensors.acoustic;
    acoustic.set_sets(ship, None, Some(AcousticSet::ai_sonar()));
    acoustic.set_sonar_active(ship, on);
    (state, boat, ship)
}

/// [`world_at`] with the boat 20 m down, well inside the sonar's height band.
fn world(side: Side, on: bool) -> (SimState, UnitId, UnitId) {
    world_at(side, on, 20.0)
}

/// Runs `seconds` with every unit held where it was (the ship may hunt; the ranges stay).
fn run(state: &mut SimState, seconds: f64) -> Vec<SimEvent> {
    let at: Vec<DVec3> = state.bodies.iter().map(|b| b.position).collect();
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0).round() as u64 {
        for (b, p) in state.bodies.iter_mut().zip(&at) {
            b.position = *p;
        }
        step(state, &[], &mut events);
    }
    events
}

/// [`run`] with the boat held at the surface (her reference point at the sea, keel 4.8 m
/// down).
fn run_surfaced(state: &mut SimState, boat: UnitId, seconds: f64) -> Vec<SimEvent> {
    state.bodies[boat.index()].position.y = 0.0;
    run(state, seconds)
}

/// Runs until `ship`'s sonar holds `boat` (at most 180 s), then `then` seconds more: a ship
/// pings only a boat she has a contact of (2.2, "The chosen target" (A)).
fn run_until_caught(state: &mut SimState, ship: UnitId, boat: UnitId, then: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..180 {
        if state.sensors.acoustic.sonar_fix(ship, boat).is_some() {
            break;
        }
        events.extend(run(state, 1.0));
    }
    assert!(state.sensors.acoustic.sonar_fix(ship, boat).is_some());
    events.extend(run(state, then));
    events
}

/// Seconds of the events matching `f`.
fn times(events: &[SimEvent], f: impl Fn(&SimEventKind) -> bool) -> Vec<f64> {
    events
        .iter()
        .filter(|e| f(&e.kind))
        .map(|e| e.tick.seconds())
        .collect()
}

#[test]
fn each_ping_is_heard_and_the_report_comes_with_the_first() {
    let (mut state, boat, ship) = world(Side::Allies, true);
    let events = run(&mut state, 180.0);
    assert!(state.sensors.acoustic.sonar_fix(ship, boat).is_some());
    let pings = times(
        &events,
        |k| matches!(k, SimEventKind::PingHeard { by, target, .. } if *by == ship && *target == boat),
    );
    let reports = times(&events, |k| matches!(k, SimEventKind::Pinged { .. }));
    assert!(pings.len() >= 8, "{pings:?}");
    // The first ping one interval after the pinging starts (2 s longer while the sonar has
    // not caught her); once it holds her, one every 1 s + 1.35 s per km.
    assert!(pings[0] >= ping_interval(1000.0, false) - 1e-9, "{pings:?}");
    let caught = ping_interval(1000.0, true);
    for w in pings[pings.len() - 5..].windows(2) {
        assert!((w[1] - w[0] - caught).abs() < 0.06, "{pings:?}");
    }
    // Loud near: 100 less 21 × the share of the range.
    let loud = events.iter().rev().find_map(|e| match e.kind {
        SimEventKind::PingHeard { loudness, .. } => Some(loudness),
        _ => None,
    });
    assert!(
        loud.is_some_and(|l| (l - (100.0 - 21.0 * 1000.0 / 4000.0)).abs() < 0.5),
        "{loud:?}"
    );
    // One report, with the first ping; the next only after the report interval.
    assert_eq!(reports, pings[..1].to_vec());
    let later = run(&mut state, PING_REPORT_INTERVAL);
    assert_eq!(
        times(&later, |k| matches!(k, SimEventKind::Pinged { .. })).len(),
        1
    );
}

#[test]
fn a_boat_out_of_the_sonars_band_is_not_pinged() {
    // twoteam/ai_escorts_spec_two_team.md 2.2 (A): the stock sets' band is −300 to −10 m;
    // a surfaced boat (keel 4.8 m down) has no hull in it: no ping, however long.
    let (mut state, boat, ship) = world_at(Side::Allies, true, 0.0);
    let events = run(&mut state, 45.0);
    assert!(
        !events.iter().any(|e| matches!(
            e.kind,
            SimEventKind::PingHeard { .. } | SimEventKind::Pinged { .. }
        )),
        "a surfaced boat"
    );
    assert!(state.sensors.acoustic.sonar_fix(ship, boat).is_none());
    // Dived, she is pinged once the sonar has her; back at the surface the pinging stops
    // within the 3 s grace (and the round before it).
    let (mut state, boat, ship) = world(Side::Allies, true);
    let events = run_until_caught(&mut state, ship, boat, 10.0);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::PingHeard { .. }))
    );
    let surfaced_at = state.tick.seconds();
    let events = run_surfaced(&mut state, boat, 5.0);
    let after = times(&events, |k| matches!(k, SimEventKind::PingHeard { .. }));
    assert!(after.iter().all(|&t| t <= surfaced_at + 4.5), "{after:?}");
    let events = run_surfaced(&mut state, boat, 20.0);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::PingHeard { .. })),
        "pinging on after she surfaced"
    );
    assert!(state.sensors.acoustic.sonar_fix(ship, boat).is_none());
}

#[test]
fn no_pings_from_a_silent_sonar_or_a_friend() {
    for (side, on) in [(Side::Allies, false), (Side::Axis, true)] {
        let (mut state, ..) = world(side, on);
        let events = run(&mut state, 45.0);
        assert!(
            !events.iter().any(|e| matches!(
                e.kind,
                SimEventKind::PingHeard { .. } | SimEventKind::Pinged { .. }
            )),
            "{side:?} sonar {on}"
        );
    }
}

#[test]
fn pinging_started_again_waits_one_interval() {
    // 2.2, "A surfaced boat", "When the pinging starts" (A): a boat back in the band is
    // pinged again one interval after the pinging starts, not at once (the hunting ship
    // keeps her sonar on, so the stop here is the boat's surfacing).
    let (mut state, boat, ship) = world(Side::Allies, true);
    run_until_caught(&mut state, ship, boat, 5.0);
    run_surfaced(&mut state, boat, 6.0);
    state.bodies[boat.index()].position.y = -20.0;
    let events = run(&mut state, 1.0);
    assert!(
        times(&events, |k| matches!(k, SimEventKind::PingHeard { .. })).is_empty(),
        "no ping at once"
    );
    let events = run(&mut state, 8.0);
    assert!(!times(&events, |k| matches!(k, SimEventKind::PingHeard { .. })).is_empty());
}

#[test]
fn a_ship_with_no_contact_of_the_boat_never_pings() {
    // 2.2, "The chosen target" (A), answers_round9_sensors sonarsurface AI 2.2: the chosen
    // target is one of the ship's contacts; a ship whose sonar gives the boat a strength
    // above S before any of her sensors has caught her does not ping. Every ping heard
    // comes after the sonar first holds the boat.
    let (mut state, boat, ship) = world(Side::Allies, true);
    let mut first_fix = None;
    let mut pings = Vec::new();
    for _ in 0..90 {
        let events = run(&mut state, 1.0);
        if first_fix.is_none() && state.sensors.acoustic.sonar_fix(ship, boat).is_some() {
            first_fix = Some(state.tick.seconds());
        }
        pings.extend(times(&events, |k| {
            matches!(k, SimEventKind::PingHeard { .. })
        }));
    }
    let first_fix = first_fix.expect("the sonar catches her");
    assert!(
        pings.iter().all(|&t| t >= first_fix - 1.0),
        "{pings:?} {first_fix}"
    );
}
