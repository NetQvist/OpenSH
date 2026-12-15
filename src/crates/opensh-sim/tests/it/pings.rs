//! An enemy active sonar's pings, one by one (`PingHeard`), and the rate-limited
//! "Enemy is pinging us" report (`Pinged`) that comes with a heard ping (synthetic, no data;
//! the stock sonar detection time, `AcousticConfig::default`).

use glam::DVec3;

use crate::common::boat_class;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::sensors::acoustic::{AcousticSet, PING_REPORT_INTERVAL};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step};

/// The player's boat 1 km south of a stopped enemy ship whose active sonar pings (`on`).
fn world(side: Side, on: bool) -> (SimState, UnitId, UnitId) {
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
            position: DVec3::new(0.0, -20.0, 1000.0),
            ..Body::default()
        },
    );
    let ship = state.spawn("ship", UnitKind::Ship, side, s, false, Body::default());
    let acoustic = &mut state.sensors.acoustic;
    acoustic.set_sets(ship, None, Some(AcousticSet::ai_sonar()));
    acoustic.set_sonar_active(ship, on);
    (state, boat, ship)
}

fn run(state: &mut SimState, seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], &mut events);
    }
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
    let interval = state.sensors.acoustic.config.sonar.detection_time;
    assert_eq!(interval, 20.0, "stock `Sim.cfg` [Sonar] Detection time");
    let events = run(&mut state, 3.0 * interval + 5.0);
    let pings = times(
        &events,
        |k| matches!(k, SimEventKind::PingHeard { by, target } if *by == ship && *target == boat),
    );
    let reports = times(&events, |k| matches!(k, SimEventKind::Pinged { .. }));
    assert_eq!(pings.len(), 4, "{pings:?}");
    for w in pings.windows(2) {
        assert!((w[1] - w[0] - interval).abs() < 0.06, "{pings:?}");
    }
    // One report, with the first ping; the next only after the report interval.
    assert_eq!(reports, pings[..1].to_vec());
    let later = run(&mut state, PING_REPORT_INTERVAL);
    assert_eq!(
        times(&later, |k| matches!(k, SimEventKind::Pinged { .. })).len(),
        1
    );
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
fn a_sonar_switched_on_again_pings_at_once() {
    let (mut state, _, ship) = world(Side::Allies, true);
    run(&mut state, 5.0);
    state.sensors.acoustic.set_sonar_active(ship, false);
    run(&mut state, 1.0);
    state.sensors.acoustic.set_sonar_active(ship, true);
    let events = run(&mut state, 1.0);
    assert_eq!(
        times(&events, |k| matches!(k, SimEventKind::PingHeard { .. })).len(),
        1
    );
}
