//! Torpedo tubes, runs and hits on synthetic scenarios (no original data).

use std::f64::consts::PI;

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{Guidance, KNOT, SubmarineFit, TorpedoParams};
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

const SPEEDS_KN: [(f64, f64); 3] = [(30.0, 12500.0), (40.0, 7500.0), (44.0, 5000.0)];

fn torpedo_class() -> UnitClass {
    UnitClass {
        name: "G7a_TI".into(),
        model: "torpedo.dat".into(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: SPEEDS_KN.iter().map(|&(s, r)| (s * KNOT, r)).collect(),
            type_index: 0,
            guidance: Guidance::Straight,
            ..TorpedoParams::default()
        }),
    }
}

fn fit() -> SubmarineFit {
    SubmarineFit {
        unit: "boat".into(),
        class_name: "TestBoat".into(),
        fore_tubes: 4,
        aft_tubes: 1,
        kinds: vec![torpedo_class()],
        tubes: vec![Some(0); 5],
        fore_reserve: vec![0; 6],
        aft_reserve: vec![0],
        fore_external: vec![],
        aft_external: vec![],
        fore_reload_seconds: 600.0,
        aft_reload_seconds: 600.0,
        transfer_seconds: 3960.0,
    }
}

/// A scenario: the player's boat at the origin heading north, optionally a ship.
fn scenario(target: Option<(DVec3, f64, HullDims)>) -> (SimState, UnitId, Option<UnitId>) {
    let mut state = SimState::new(42);
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    let boat_class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(sub),
    });
    state.weapons.register_fit("TestBoat", fit());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );
    let ship = target.map(|(position, heading, hull)| {
        let class = state.add_class(UnitClass {
            name: "Ship".into(),
            model: "ship.dat".into(),
            params: ClassParams::Ship(ShipParams {
                hull,
                ..ShipParams::default()
            }),
        });
        state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position,
                heading,
                ..Body::default()
            },
        )
    });
    (state, boat, ship)
}

fn fire(boat: UnitId, tube: u8, course: f64, depth: f64, speed_setting: u8) -> Order {
    Order {
        unit: boat,
        command: Command::Fire {
            tube,
            course,
            depth,
            speed_setting,
        },
    }
}

/// Runs until a torpedo event ends the run (or `max_ticks`); returns all events.
fn run(state: &mut SimState, first: &[Order], max_ticks: u64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    step(state, first, &mut events);
    for _ in 0..max_ticks {
        if events.iter().any(|e| {
            matches!(
                e.kind,
                SimEventKind::TorpedoRanOut { .. }
                    | SimEventKind::TorpedoHit { .. }
                    | SimEventKind::TorpedoDud { .. }
            )
        }) {
            break;
        }
        step(state, &[], &mut events);
    }
    events
}

fn torpedo_of(events: &[SimEvent]) -> UnitId {
    events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .expect("a torpedo was fired")
}

const MERCHANT: HullDims = HullDims {
    length: 120.0,
    beam: 16.0,
    draught: 7.0,
};

#[test]
fn run_time_and_range_per_setting() {
    for (setting, &(kn, range)) in SPEEDS_KN.iter().enumerate() {
        let (mut state, boat, _) = scenario(None);
        let events = run(
            &mut state,
            &[fire(boat, 0, 0.0, 4.0, setting as u8)],
            100_000,
        );
        let t = torpedo_of(&events);
        let end = events
            .iter()
            .find(|e| matches!(e.kind, SimEventKind::TorpedoRanOut { torpedo } if torpedo == t))
            .expect("ran out");
        let expected = range / (kn * KNOT);
        let seconds = end.tick.seconds();
        assert!(
            (seconds - expected).abs() <= 0.06,
            "setting {setting}: {seconds} s vs {expected} s"
        );
        let r = state.weapons.run(t).unwrap();
        assert!((r.travelled - range).abs() < 1e-6);
        assert!(!state.units[t.index()].alive);
        // Straight north from the bow: the run ends `range` metres from the launch point.
        let p = state.bodies[t.index()].position;
        assert!((-p.z - 33.5 - range).abs() < 1.0, "{p}");
        assert!(p.x.abs() < 1e-6);
    }
}

#[test]
fn gyro_turn_to_course() {
    let (mut state, boat, _) = scenario(None);
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 0, PI / 2.0, 4.0, 0)], &mut events);
    let t = torpedo_of(&events);
    for _ in 0..20 * 20 {
        step(&mut state, &[], &mut events);
    }
    let b = state.bodies[t.index()];
    assert!((b.heading - PI / 2.0).abs() < 1e-9, "{}", b.heading);
    // A quarter circle of the 100 m turn radius, then straight east.
    assert!(
        (b.position.z - (-33.5 - 100.0)).abs() < 1.0,
        "{}",
        b.position
    );
    assert!(b.position.x > 100.0);
    assert!((b.depth() - 4.0).abs() < 1e-9);
}

#[test]
fn gyro_angle_is_limited() {
    // Course due south from a bow tube: beyond ±135°, so clamped.
    let (mut state, boat, _) = scenario(None);
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 0, PI, 4.0, 0)], &mut events);
    let r = state.weapons.run(torpedo_of(&events)).unwrap();
    assert!(
        (r.course.abs() - 135f64.to_radians()).abs() < 1e-9,
        "{}",
        r.course
    );
}

#[test]
fn stern_tube_gyro_is_measured_from_the_reversed_heading() {
    // Boat heading north, stern tube, course 034.9°: from the launch heading 180° that is
    // 145.1° to port, beyond the 135° limit, so the run ends on 180° − 135° = 045°.
    let (mut state, boat, _) = scenario(None);
    let mut events = Vec::new();
    step(
        &mut state,
        &[fire(boat, 4, 34.9f64.to_radians(), 4.0, 0)],
        &mut events,
    );
    let t = torpedo_of(&events);
    let r = state.weapons.run(t).unwrap();
    assert!(
        (r.course - 45f64.to_radians()).abs() < 1e-9,
        "{}",
        r.course.to_degrees()
    );
    // It leaves the stern tube heading 180° and has only begun its turn (one tick).
    let h = state.bodies[t.index()].heading.rem_euclid(2.0 * PI);
    assert!((h - PI).abs() < 0.1, "{}", h.to_degrees());
    // Within the limit (course 090°: 90° to port of 180°) the course is reached exactly.
    let (mut state, boat, _) = scenario(None);
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI / 2.0, 4.0, 0)], &mut events);
    let r = state.weapons.run(torpedo_of(&events)).unwrap();
    assert!((r.course - PI / 2.0).abs() < 1e-9, "{}", r.course);
}

#[test]
fn hit_on_stationary_broadside_target() {
    // Ship 1000 m north, heading east: its port side faces the boat.
    let (mut state, boat, ship) =
        scenario(Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, MERCHANT)));
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 1)], 10_000);
    let t = torpedo_of(&events);
    let hit = events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::TorpedoHit {
                torpedo,
                target,
                position,
            } if torpedo == t => Some((e.tick, target, position)),
            _ => None,
        })
        .expect("hit");
    assert_eq!(Some(hit.1), ship);
    assert!((hit.2.z - (-1000.0 + 8.0)).abs() < 1e-6, "{}", hit.2);
    assert!(hit.2.x.abs() < 1e-6);
    let distance = 1000.0 - 8.0 - 33.5;
    let expected = distance / (40.0 * KNOT);
    assert!((hit.0.seconds() - expected).abs() <= 0.06);
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Explosion { strength, .. } if strength == 0.0
    )));
    assert!(!state.units[t.index()].alive);
}

#[test]
fn miss_when_passing_astern() {
    // Ship heading east with its stern 10 m east of the torpedo track.
    let (mut state, boat, _) = scenario(Some((DVec3::new(70.0, 0.0, -1000.0), PI / 2.0, MERCHANT)));
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 2)], 10_000);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoRanOut { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { .. }))
    );
}

#[test]
fn runs_under_a_shallow_target_when_set_too_deep() {
    let shallow = HullDims {
        draught: 3.0,
        ..MERCHANT
    };
    let (mut state, boat, _) = scenario(Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, shallow)));
    let events = run(&mut state, &[fire(boat, 0, 0.0, 8.0, 2)], 10_000);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { .. }))
    );
    // The same shot at 2 m (clamped to the 3 m minimum) hits.
    let (mut state, boat, _) = scenario(Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, shallow)));
    let events = run(&mut state, &[fire(boat, 0, 0.0, 2.0, 2)], 10_000);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { .. }))
    );
}

#[test]
fn unarmed_contact_is_a_dud_and_duds_follow_the_config() {
    // Target about 110 m of run ahead: inside the 150 m arming distance.
    let (mut state, boat, _) = scenario(Some((DVec3::new(0.0, 0.0, -150.0), PI / 2.0, MERCHANT)));
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], 10_000);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoDud { .. }))
    );
    // Armed, but every torpedo fails.
    let (mut state, boat, _) = scenario(Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, MERCHANT)));
    state.weapons.config.dud_chance = 1.0;
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], 10_000);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoDud { .. }))
    );
}

#[test]
fn stern_tube_fires_astern_and_tube_reloads() {
    let (mut state, boat, _) = scenario(None);
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    let t = torpedo_of(&events);
    let b = state.bodies[t.index()];
    assert!(b.position.z > 30.0, "{}", b.position);
    let tubes = state.weapons.tubes(boat);
    assert_eq!(tubes.len(), 5);
    assert!(tubes[4].stern && tubes[4].loaded.is_none());
    assert!(
        (tubes[4].reload_seconds - 599.95).abs() < 0.01,
        "{:?}",
        tubes[4]
    );
    assert_eq!(state.weapons.reserves(boat), (6, 0));
    // The empty tube cannot fire.
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    assert!(events.is_empty());
    for _ in 0..600 * 20 {
        step(&mut state, &[], &mut events);
    }
    assert_eq!(
        state.weapons.tubes(boat)[4].loaded.as_deref(),
        Some("G7a_TI")
    );
}

#[test]
fn no_launch_below_launch_depth() {
    let (mut state, boat, _) = scenario(None);
    state.bodies[boat.index()].position.y = -30.0;
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoFired { .. }))
    );
    assert!(state.weapons.tubes(boat)[0].loaded.is_some());
}

#[test]
fn deterministic() {
    let play = || {
        let (mut state, boat, _) =
            scenario(Some((DVec3::new(0.0, 0.0, -1500.0), PI / 2.0, MERCHANT)));
        state.weapons.config.dud_chance = 0.5;
        let mut events = Vec::new();
        step(
            &mut state,
            &[fire(boat, 0, 0.2, 4.0, 1), fire(boat, 1, -0.1, 6.0, 0)],
            &mut events,
        );
        for _ in 0..2000 {
            step(&mut state, &[], &mut events);
        }
        (Snapshot::capture(&state), events)
    };
    assert_eq!(play(), play());
}
