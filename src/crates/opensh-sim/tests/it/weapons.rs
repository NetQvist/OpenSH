//! Torpedo tubes, runs and hits on synthetic scenarios (no original data).

use std::f64::consts::PI;

use glam::{DVec3, Vec3Swizzles};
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
        transfer_seconds: 396.0,
        eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
        salvos: Vec::new(),
        slots: Default::default(),
    }
}

/// A scenario: the player's boat at the origin heading north, optionally a ship.
fn scenario(target: Option<(DVec3, f64, HullDims)>) -> (SimState, UnitId, Option<UnitId>) {
    scenario_with(fit(), target)
}

/// [`scenario`] with another torpedo fit.
fn scenario_with(
    fit: SubmarineFit,
    target: Option<(DVec3, f64, HullDims)>,
) -> (SimState, UnitId, Option<UnitId>) {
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
    state.weapons.register_fit("TestBoat", fit);
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );
    // The tubes open: a shot leaves at once (the doors' own tests shut them first).
    state.weapons.open_doors_at_once(boat);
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

/// Seconds from a shot until the tube's door is shut again and the room can reload it
/// (held open while the torpedo leaves, then shutting).
const DOOR_SHUT_AFTER_SHOT: f64 =
    opensh_sim::weapons::EJECT_SECONDS + opensh_sim::weapons::DOOR_SECONDS;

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

/// Half a torpedo's length: where its centre lies beyond the muzzle once it is out.
const HALF_TORPEDO: f64 = opensh_sim::weapons::TORPEDO_LENGTH / 2.0;

const MERCHANT: HullDims = HullDims {
    length: 120.0,
    beam: 16.0,
    draught: 7.0,
};

/// Time at full speed plus the distance lost while accelerating from the tube exit speed.
fn expected_seconds(distance: f64, speed: f64) -> f64 {
    let eject = opensh_sim::weapons::EJECT_SECONDS;
    let exit = opensh_sim::weapons::TORPEDO_LENGTH / eject;
    eject
        + distance / speed
        + (speed - exit).powi(2) / (2.0 * opensh_sim::weapons::ACCELERATION * speed)
}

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
        let expected = expected_seconds(range, kn * KNOT);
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
        // (the torpedo starts nose at the bow's tip and slides out its own length first)
        assert!((-p.z - 33.5 - HALF_TORPEDO - range).abs() < 1.0, "{p}");
        assert!(p.x.abs() < 1e-6);
    }
}

#[test]
fn four_tubes_keep_moving_and_level_at_the_ordered_depth() {
    use opensh_sim::time::DT;
    // Both rows dive from the surface, then rise from a submerged launch.
    // The second duration clears the tube partway through a tick.
    for (eject, boat_depth, ordered) in [(1.2, 0.0, 20.0), (1.271, 12.0, 2.0)] {
        let (mut state, boat, _) = scenario_with(
            SubmarineFit {
                eject_seconds: eject,
                ..fit()
            },
            None,
        );
        state.bodies[boat.index()].position.y = -boat_depth;
        let class = state.units[boat.index()].class.0 as usize;
        if let ClassParams::Submarine(sub) = &mut state.classes[class].params {
            sub.tube_mouths = Box::new([
                Some([-0.5, -2.0, -28.0]),
                Some([0.5, -2.0, -28.0]),
                Some([-0.5, -4.0, -28.0]),
                Some([0.5, -4.0, -28.0]),
            ]);
        }
        let orders: Vec<_> = (0..4)
            .map(|tube| fire(boat, tube, 0.0, ordered, 2))
            .collect();
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let shots: [UnitId; 4] = events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
                _ => None,
            })
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let slide = opensh_sim::weapons::TORPEDO_LENGTH / eject;
        for _ in 0..(16.0 / DT) as usize {
            let before = shots.map(|t| state.bodies[t.index()].position);
            step(&mut state, &[], &mut events);
            for (&t, start) in shots.iter().zip(before) {
                let body = state.bodies[t.index()];
                let run = state.weapons.run(t).unwrap();
                assert_eq!(run.depth, ordered);
                assert!(
                    body.position.distance(start) >= slide * DT - 1e-8,
                    "{eject}: {body:?}"
                );
                let remaining = (ordered - body.depth()) * (ordered - boat_depth).signum();
                assert!(remaining >= -1e-6, "overshoot: {body:?}");
            }
        }
        for t in shots {
            assert!((state.bodies[t.index()].depth() - ordered).abs() < 0.01);
        }
    }
}

/// A torpedo starts inside its tube with its nose at the muzzle and has slid out (its tail at
/// the muzzle) when the eject time ends, bow tube and stern tube alike.
#[test]
fn torpedo_slides_out_of_its_tube() {
    let (mut state, boat, _) = scenario(None);
    // Tube 0 opens 28 m ahead and 1 m to starboard, the stern tube 29 m aft (model space:
    // x to starboard, z aft).
    let class = state.units[boat.index()].class.0 as usize;
    if let ClassParams::Submarine(sub) = &mut state.classes[class].params {
        sub.tube_mouths = Box::new([
            Some([1.0, -2.0, -28.0]),
            None,
            None,
            None,
            Some([0.0, -2.0, 29.0]),
        ]);
    }
    let length = opensh_sim::weapons::TORPEDO_LENGTH;
    for (tube, mouth, dir) in [
        (
            0u8,
            DVec3::new(1.0, -2.0, -28.0),
            DVec3::new(0.0, 0.0, -1.0),
        ),
        (4u8, DVec3::new(0.0, -2.0, 29.0), DVec3::new(0.0, 0.0, 1.0)),
    ] {
        let mut events = Vec::new();
        step(&mut state, &[fire(boat, tube, 0.0, 4.0, 0)], &mut events);
        let t = torpedo_of(&events);
        let nose = |s: &SimState| s.bodies[t.index()].position + dir * (length / 2.0);
        // Just launched (one tick of sliding at most): the nose is at the muzzle.
        assert!(
            (nose(&state) - mouth).xz().length() < 0.5,
            "{}",
            nose(&state)
        );
        // Never ahead of the muzzle by more than its own length, until the eject ends.
        while state.weapons.run(t).unwrap().ejecting > 0.0 {
            step(&mut state, &[], &mut events);
        }
        let tail = state.bodies[t.index()].position - dir * (length / 2.0);
        assert!((tail - mouth).xz().length() < 0.5, "{tail}");
        assert!(state.bodies[t.index()].position.y < 0.0);
        state.weapons.open_doors_at_once(boat);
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
    // 10 m straight, a quarter circle of the gyro turn radius, then straight east; the turn's
    // rate is fixed by the set speed, so the path is a little tighter while the torpedo
    // gathers speed (twoteam/behaviour_spec_two_team.md 2.8 (A), round 7).
    let r = opensh_sim::weapons::TURN_RADIUS;
    let wide = -33.5 - HALF_TORPEDO - opensh_sim::weapons::GYRO_TURN_AFTER - r;
    assert!(
        b.position.z > wide - 0.5 && b.position.z < wide + 5.0,
        "{}",
        b.position
    );
    assert!(b.position.x > r);
    // Held by the pitch toward the set depth (2.20 (A)), not exactly on it.
    assert!((b.depth() - 4.0).abs() < 0.3, "{}", b.depth());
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
    let distance = 1000.0 - 8.0 - 33.5 - HALF_TORPEDO;
    let expected = expected_seconds(distance, 40.0 * KNOT);
    assert!(
        (hit.0.seconds() - expected).abs() <= 0.06,
        "{} vs {expected}",
        hit.0.seconds()
    );
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Explosion { strength, .. } if strength == 0.0
    )));
    assert!(!state.units[t.index()].alive);
}

/// A hit shoves the struck ship along the torpedo's path by its impulse over her mass in
/// long tons, again a second later, with a kick upward between; a dud shoves nothing.
#[test]
fn a_hit_shoves_the_struck_ship_along_the_path_and_a_dud_does_not() {
    const IMPULSE: f64 = 2000.0;
    const MASS: f64 = 5.0e6;
    let mut f = fit();
    if let ClassParams::Torpedo(t) = &mut f.kinds[0].params {
        t.impulse = IMPULSE;
    }
    let shot = |dud: bool| {
        let (mut state, boat, _) = scenario_with(f.clone(), None);
        state.weapons.config.dud_chance = if dud { 1.0 } else { 0.0 };
        let class = state.add_class(UnitClass {
            name: "Ship".into(),
            model: "ship.dat".into(),
            params: ClassParams::Ship(ShipParams {
                hull: MERCHANT,
                mass: MASS,
                ..ShipParams::default()
            }),
        });
        // 1000 m north, heading east: the torpedo, running north, pushes her north.
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -1000.0),
                heading: PI / 2.0,
                ..Body::default()
            },
        );
        let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 1)], 10_000);
        (state, ship, events)
    };
    let (mut state, ship, events) = shot(false);
    assert!(has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoHit { .. }
    )));
    // Her starboard is south: a push north is a sway to port.
    let first = IMPULSE / (MASS / opensh_sim::physics::params::LONG_TON);
    let sway = state.physics.sway(ship);
    assert!(
        sway < -0.9 * first && sway > -1.01 * first,
        "{sway} vs {first}"
    );
    assert_eq!(state.physics.pending_shoves(ship), 2);
    run_ticks(&mut state, 22);
    assert_eq!(state.physics.pending_shoves(ship), 0);
    assert!(
        state.bodies[ship.index()].position.z < -1000.0,
        "pushed north"
    );
    let (state, ship, events) = shot(true);
    assert!(has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoDud { .. }
    )));
    assert_eq!(state.physics.sway(ship), 0.0);
    assert_eq!(state.physics.pending_shoves(ship), 0);
}

fn run_ticks(state: &mut SimState, ticks: usize) {
    let mut events = Vec::new();
    for _ in 0..ticks {
        step(state, &[], &mut events);
    }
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
    state.realism.realistic_reload = false;
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    let t = torpedo_of(&events);
    let b = state.bodies[t.index()];
    assert!(b.position.z > 30.0, "{}", b.position);
    let tubes = state.weapons.tubes(boat);
    assert_eq!(tubes.len(), 5);
    assert!(tubes[4].stern && tubes[4].loaded.is_none());
    // The room starts on the tube once its door has shut after the shot.
    assert!(
        (tubes[4].reload_seconds - 600.0).abs() < 0.01,
        "{:?}",
        tubes[4]
    );
    assert_eq!(state.weapons.reserves(boat), (6, 0));
    // The empty tube cannot fire.
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    assert!(events.is_empty());
    for _ in 0..(600.0 + DOOR_SHUT_AFTER_SHOT) as u32 * 20 + 20 {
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

#[test]
fn spent_torpedoes_give_back_their_rows_and_change_nothing() {
    // One torpedo hits the merchant, the other misses ahead of her and runs out.
    let (mut state, boat, ship) =
        scenario(Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, MERCHANT)));
    let mut kept = state.clone();
    kept.set_keep_spent(true);
    let shots = [fire(boat, 0, 0.0, 4.0, 2), fire(boat, 1, -0.6, 4.0, 2)];
    let (mut ea, mut eb) = (Vec::new(), Vec::new());
    step(&mut state, &shots, &mut ea);
    step(&mut kept, &shots, &mut eb);
    // 5 km at 44 kn: the miss runs out after some 221 s.
    for k in 0..5000 {
        step(&mut state, &[], &mut ea);
        step(&mut kept, &[], &mut eb);
        if k % 100 == 0 {
            assert_eq!(
                Snapshot::capture(&state),
                Snapshot::capture(&kept),
                "tick {k}"
            );
        }
    }
    assert_eq!(ea, eb);
    let torpedoes: Vec<UnitId> = ea
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .collect();
    assert_eq!(torpedoes.len(), 2);
    assert!(
        ea.iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoRanOut { .. }))
    );
    assert!(ea.iter().any(
        |e| matches!(e.kind, SimEventKind::TorpedoHit { target, .. } if Some(target) == ship)
    ));
    for t in torpedoes {
        let u = &state.units[t.index()];
        // Spent and released, still listed (not removed: the snapshot shows its run).
        assert!(!u.alive && u.released && !u.removed, "{t:?}");
        assert!(!kept.units[t.index()].released);
    }
    // The boat's rows stay; the merchant's until her wreck is at rest.
    assert!(!state.units[boat.index()].released);
}

// --- Run programmes: FaT ladder, LuT zig-zag, acoustic homing -------------------------

fn class_with(name: &str, guidance: Guidance, speeds: &[(f64, f64)]) -> UnitClass {
    UnitClass {
        name: name.into(),
        model: "torpedo.dat".into(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: speeds.iter().map(|&(s, r)| (s * KNOT, r)).collect(),
            guidance,
            ..TorpedoParams::default()
        }),
    }
}

fn fat() -> UnitClass {
    class_with(
        "G7a_TI_FATI",
        Guidance::Pattern {
            legs: vec![800.0, 1600.0],
        },
        &[(30.0, 12500.0)],
    )
}

fn lut() -> UnitClass {
    class_with(
        "G7a_T1-LuT1",
        Guidance::Programmed {
            straight_run: 2500.0,
        },
        &[(30.0, 12500.0)],
    )
}

fn acoustic() -> UnitClass {
    class_with(
        "G7es_TV",
        Guidance::Acoustic {
            straight_run: 300.0,
        },
        &[(24.5, 5700.0)],
    )
}

fn fit_of(class: UnitClass) -> SubmarineFit {
    SubmarineFit {
        kinds: vec![class],
        ..fit()
    }
}

fn tdc(unit: UnitId, c: opensh_sim::TdcCommand) -> Order {
    Order {
        unit,
        command: Command::Tdc(c),
    }
}

/// Fires tube 0 on `course` after the TDC `settings`; returns the torpedo.
fn launch(state: &mut SimState, boat: UnitId, settings: Vec<Order>, course: f64) -> UnitId {
    let mut orders = settings;
    orders.push(fire(boat, 0, course, 4.0, 0));
    let mut events = Vec::new();
    step(state, &orders, &mut events);
    torpedo_of(&events)
}

/// Steps until the torpedo has run `distance` metres; returns its body.
fn body_at(state: &mut SimState, t: UnitId, distance: f64) -> Body {
    let mut events = Vec::new();
    while state.weapons.run(t).unwrap().travelled < distance {
        assert!(
            state.units[t.index()].alive,
            "torpedo ended early: {events:?}"
        );
        step(state, &[], &mut events);
    }
    state.bodies[t.index()]
}

fn heading_deg(b: &Body) -> f64 {
    b.heading.to_degrees().rem_euclid(360.0)
}

#[test]
fn fat_ladder_follows_its_dials() {
    use opensh_sim::TdcCommand::{PatternLeg, PatternStarboard, StraightRun};
    // The pattern's turns on their own 105 m circle, the first leg half the set leg
    // (twoteam/behaviour_spec_two_team.md 2.20 (A)).
    let radius = opensh_sim::weapons::PATTERN_TURN_RADIUS;
    let turn = PI * radius; // a 180° turn on the pattern's circle
    for starboard in [true, false] {
        let (mut state, boat, _) = scenario_with(fit_of(fat()), None);
        let t = launch(
            &mut state,
            boat,
            vec![
                tdc(boat, StraightRun(Some(1000.0))),
                tdc(boat, PatternLeg(Some(700.0))), // snaps to the 800 m data leg
                tdc(boat, PatternStarboard(starboard)),
            ],
            0.0,
        );
        let side = if starboard { 1.0 } else { -1.0 };
        let r = state.weapons.run(t).unwrap();
        assert!(matches!(
            r.program,
            opensh_sim::weapons::Program::Zigzag { straight_run, leg, angle, .. }
                if straight_run == 1000.0 && leg == 800.0 && (angle - PI / 2.0).abs() < 1e-12
        ));
        // After the straight run the first rung goes on ahead along the launch axis for half
        // the 800 m leg.
        let b = body_at(&mut state, t, 1399.0);
        assert!(heading_deg(&b) < 1e-6 || heading_deg(&b) > 360.0 - 1e-6);
        assert!(b.position.x.abs() < 1e-6, "{}", b.position.x);
        // Second rung: back along the axis, one turn diameter to the chosen side.
        let b = body_at(&mut state, t, 1400.0 + turn + 200.0);
        assert!(
            (heading_deg(&b) - 180.0).abs() < 1e-6,
            "{}",
            heading_deg(&b)
        );
        assert!(
            (b.position.x - side * 2.0 * radius).abs() < 1.0,
            "{}",
            b.position.x
        );
        // It is a whole leg: the next turn starts 800 m after the first ends.
        let b = body_at(&mut state, t, 1400.0 + turn + 799.0);
        assert!((heading_deg(&b) - 180.0).abs() < 1e-6);
        // Third rung: ahead again, another diameter further to the same side.
        let b = body_at(&mut state, t, 1400.0 + 2.0 * turn + 800.0 + 400.0);
        assert!(heading_deg(&b) < 1e-6 || heading_deg(&b) > 360.0 - 1e-6);
        assert!(
            (b.position.x - side * 4.0 * radius).abs() < 1.0,
            "{}",
            b.position.x
        );
    }
}

#[test]
fn fat_ladder_lies_along_the_launch_axis_after_a_gyro_turn() {
    use opensh_sim::TdcCommand::{PatternLeg, PatternStarboard, StraightRun};
    // Fired with a 60° gyro angle: the straight run goes out on 60°, then the torpedo turns
    // back onto the boat's heading (north) for its first, half leg; the next rung runs south.
    let (mut state, boat, _) = scenario_with(fit_of(fat()), None);
    let t = launch(
        &mut state,
        boat,
        vec![
            tdc(boat, StraightRun(Some(1000.0))),
            tdc(boat, PatternLeg(Some(800.0))),
            tdc(boat, PatternStarboard(true)),
        ],
        60f64.to_radians(),
    );
    let b = body_at(&mut state, t, 990.0);
    assert!((heading_deg(&b) - 60.0).abs() < 1e-6, "{}", heading_deg(&b));
    let turn = 60f64.to_radians() * opensh_sim::weapons::PATTERN_TURN_RADIUS;
    let b = body_at(&mut state, t, 1000.0 + turn + 300.0);
    assert!(
        heading_deg(&b) < 1e-6 || heading_deg(&b) > 360.0 - 1e-6,
        "{}",
        heading_deg(&b)
    );
    let u = PI * opensh_sim::weapons::PATTERN_TURN_RADIUS;
    let b = body_at(&mut state, t, 1000.0 + turn + 400.0 + u + 300.0);
    assert!(
        (heading_deg(&b) - 180.0).abs() < 1e-6,
        "{}",
        heading_deg(&b)
    );
}

#[test]
fn fat_long_leg_and_defaults() {
    use opensh_sim::TdcCommand::PatternLeg;
    let (mut state, boat, _) = scenario_with(fit_of(fat()), None);
    let t = launch(
        &mut state,
        boat,
        vec![tdc(boat, PatternLeg(Some(1500.0)))],
        0.0,
    );
    assert!(matches!(
        state.weapons.run(t).unwrap().program,
        opensh_sim::weapons::Program::Zigzag { straight_run, leg, .. }
            if straight_run == opensh_sim::weapons::DEFAULT_STRAIGHT_RUN && leg == 1600.0
    ));
    // A LuT without settings uses the class's straight run.
    let (mut state, boat, _) = scenario_with(fit_of(lut()), None);
    let t = launch(&mut state, boat, vec![], 0.0);
    assert!(matches!(
        state.weapons.run(t).unwrap().program,
        opensh_sim::weapons::Program::Zigzag { straight_run, .. } if straight_run == 2500.0
    ));
}

#[test]
fn lut_zigzags_along_the_second_gyro_course() {
    use opensh_sim::TdcCommand::{
        PatternAngle, PatternLeg, PatternStarboard, SecondGyro, StraightRun,
    };
    let (mut state, boat, _) = scenario_with(fit_of(lut()), None);
    let t = launch(
        &mut state,
        boat,
        vec![
            tdc(boat, StraightRun(Some(300.0))),
            tdc(boat, SecondGyro(90f64.to_radians())),
            tdc(boat, PatternAngle(45f64.to_radians())),
            tdc(boat, PatternLeg(Some(500.0))),
            tdc(boat, PatternStarboard(true)),
        ],
        0.0,
    );
    let r = opensh_sim::weapons::TURN_RADIUS;
    // The first leg is the nearer of 45° and 135° to the gyro course (north), whatever the
    // side dial says.
    let first = 45f64.to_radians() * r; // turn from north onto 45°
    let second = 90f64.to_radians() * r; // 45° → 135°
    let b1 = body_at(&mut state, t, 300.0 + first + 200.0);
    assert!(
        (heading_deg(&b1) - 45.0).abs() < 1e-6,
        "{}",
        heading_deg(&b1)
    );
    let b2 = body_at(&mut state, t, 300.0 + first + 250.0 + second + 250.0);
    assert!(
        (heading_deg(&b2) - 135.0).abs() < 1e-6,
        "{}",
        heading_deg(&b2)
    );
    let b3 = body_at(
        &mut state,
        t,
        300.0 + first + 250.0 + 500.0 + 2.0 * second + 250.0,
    );
    assert!(
        (heading_deg(&b3) - 45.0).abs() < 1e-6,
        "{}",
        heading_deg(&b3)
    );
    // Advancing east (the second gyro course) leg by leg.
    assert!(b1.position.x < b2.position.x && b2.position.x < b3.position.x);
}

/// A ship 1500 m north crossing westward at `kn`, starting `x` metres east.
fn crossing(kn: f64, x: f64) -> (SimState, UnitId, UnitId) {
    let (mut state, boat, ship) = scenario_with(
        fit_of(acoustic()),
        Some((DVec3::new(x, 0.0, -1500.0), 1.5 * PI, MERCHANT)),
    );
    let ship = ship.unwrap();
    let class = state.units[ship.index()].class.0 as usize;
    if let ClassParams::Ship(p) = &mut state.classes[class].params {
        p.propulsion.max_speed = 20.0 * KNOT;
    }
    state.bodies[ship.index()].speed = kn * KNOT;
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            Order {
                unit: ship,
                command: Command::Speed(kn * KNOT),
            },
            Order {
                unit: ship,
                command: Command::Course(1.5 * PI),
            },
        ],
        &mut events,
    );
    (state, boat, ship)
}

#[test]
fn acoustic_torpedo_homes_on_a_fast_ship() {
    // Fired straight north without lead: a straight runner passes well astern of the
    // 15 kt ship; the seeker turns it onto the ship.
    let (mut state, boat, ship) = crossing(15.0, 600.0);
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], 4000);
    let hit = events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { target, .. } if target == ship));
    assert!(hit, "{events:#?}");
    // Control: the same shot without the seeker misses.
    let (mut state, boat, ship) = crossing(15.0, 600.0);
    let mut straight = fit_of(class_with(
        "straight",
        Guidance::Straight,
        &[(24.5, 5700.0)],
    ));
    straight.class_name = "TestBoat".into();
    state.weapons.register_fit("TestBoat", straight);
    let boat2 = state.spawn(
        "boat2",
        UnitKind::Submarine,
        Side::Axis,
        state.units[boat.index()].class,
        false,
        Body::default(),
    );
    state.units[boat.index()].alive = false;
    let events = run(&mut state, &[fire(boat2, 0, 0.0, 4.0, 0)], 4000);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { target, .. } if target == ship)),
        "a straight runner on the same course should miss"
    );
}

#[test]
fn acoustic_torpedo_does_not_hear_a_slow_ship() {
    let (mut state, boat, _ship) = crossing(3.0, 330.0);
    let events = run(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], 4000);
    let t = torpedo_of(&events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { .. })),
        "{events:#?}"
    );
    assert_eq!(state.weapons.run(t).unwrap().steering.homing_on, None);
}

// --- Pistols, failures and wakes -------------------------------------------------------

/// Fires tube 0 at a broadside merchant 1000 m ahead with `pistol` and `depth`; returns the
/// events until the run ends (also ending on an under-keel or premature detonation).
fn pistol_shot(
    state: &mut SimState,
    boat: UnitId,
    pistol: opensh_sim::tdc::Pistol,
    depth: f64,
) -> Vec<SimEvent> {
    let orders = [
        tdc(boat, opensh_sim::TdcCommand::Pistol(pistol)),
        fire(boat, 0, 0.0, depth, 0),
    ];
    let mut events = Vec::new();
    step(state, &orders, &mut events);
    for _ in 0..10_000 {
        if events.iter().any(|e| {
            matches!(
                e.kind,
                SimEventKind::TorpedoRanOut { .. }
                    | SimEventKind::TorpedoHit { .. }
                    | SimEventKind::TorpedoDud { .. }
                    | SimEventKind::TorpedoPremature { .. }
            )
        }) {
            break;
        }
        step(state, &[], &mut events);
    }
    events
}

fn has(events: &[SimEvent], f: impl Fn(&SimEventKind) -> bool) -> bool {
    events.iter().any(|e| f(&e.kind))
}

#[test]
fn magnetic_pistol_fires_under_the_keel_with_a_bigger_charge() {
    use opensh_sim::tdc::Pistol;
    let target = Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, MERCHANT));
    // Draught 7 m, set 8.5 m: under the keel, within the sensing range.
    let (mut state, boat, ship) = scenario(target);
    let events = pistol_shot(&mut state, boat, Pistol::Magnetic, 8.5);
    let ship = ship.unwrap();
    assert!(has(
        &events,
        |k| matches!(k, SimEventKind::TorpedoUnderKeel { target, .. } if *target == ship)
    ));
    assert!(has(
        &events,
        |k| matches!(k, SimEventKind::TorpedoHit { target, .. } if *target == ship)
    ));
    // The impact pistol at the same depth passes under.
    let (mut state, boat, _) = scenario(target);
    let events = pistol_shot(&mut state, boat, Pistol::Impact, 8.5);
    assert!(!has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoHit { .. }
    )));
    // Too deep for the magnetic pistol: no detonation.
    let (mut state, boat, _) = scenario(target);
    let events = pistol_shot(&mut state, boat, Pistol::Magnetic, 12.0);
    assert!(!has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoHit { .. }
    )));
    // A contact still fires a magnetic pistol.
    let (mut state, boat, _) = scenario(target);
    let events = pistol_shot(&mut state, boat, Pistol::Magnetic, 4.0);
    assert!(has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoHit { .. }
    )));
    assert!(!has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoUnderKeel { .. }
    )));
}

#[test]
fn under_keel_explosion_is_one_warhead() {
    use opensh_sim::tdc::Pistol;
    let mut class = torpedo_class();
    if let ClassParams::Torpedo(p) = &mut class.params {
        p.impulse = 2000.0;
    }
    let (mut state, boat, _) = scenario_with(
        fit_of(class),
        Some((DVec3::new(0.0, 0.0, -1000.0), PI / 2.0, MERCHANT)),
    );
    let events = pistol_shot(&mut state, boat, Pistol::Magnetic, 8.5);
    assert!(has(
        &events,
        |k| matches!(k, SimEventKind::Explosion { strength, .. } if (*strength - 2000.0).abs() < 1e-9)
    ));
    assert!(has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoUnderKeel { .. }
    )));
}

/// Fires `n` torpedoes, one per fresh scenario (seed `seed0 + i`), with the dated failures
/// of `date` on; counts (hits, duds, prematures, misses).
fn failure_counts(
    date: u32,
    pistol: opensh_sim::tdc::Pistol,
    depth: f64,
    n: u64,
    option: bool,
) -> [u32; 4] {
    failure_counts_in(
        date,
        pistol,
        depth,
        n,
        option,
        opensh_sim::sensors::SensorEnvironment::default().sea_state,
    )
}

/// [`failure_counts`] in a sea of state `sea`.
fn failure_counts_in(
    date: u32,
    pistol: opensh_sim::tdc::Pistol,
    depth: f64,
    n: u64,
    option: bool,
    sea: f64,
) -> [u32; 4] {
    let mut counts = [0; 4];
    for i in 0..n {
        let (mut state, boat, _) =
            scenario(Some((DVec3::new(0.0, 0.0, -800.0), PI / 2.0, MERCHANT)));
        state.seed = 1000 + i;
        state.realism.dud_torpedoes = option;
        state.weapons.config.date = Some(date);
        state.sensors.environment.sea_state = sea;
        let events = pistol_shot(&mut state, boat, pistol, depth);
        let k = if has(&events, |k| {
            matches!(k, SimEventKind::TorpedoPremature { .. })
        }) {
            2
        } else if has(&events, |k| matches!(k, SimEventKind::TorpedoDud { .. })) {
            1
        } else if has(&events, |k| matches!(k, SimEventKind::TorpedoHit { .. })) {
            0
        } else {
            3
        };
        counts[k] += 1;
    }
    counts
}

#[test]
#[ignore = "slow: 800 torpedo shots"]
fn stress_weapons_dated_failures_follow_the_period_and_the_switch() {
    use opensh_sim::tdc::Pistol;
    // Stock model (observer, 2026-12-12): a hit at right angles fails about 1/100 before and
    // after mid-1943; the dated bands are checked in `weapons::reliability`.
    let c = failure_counts(19391015, Pistol::Impact, 4.0, 200, true);
    assert!(c[1] <= 10 && c[2] == 0 && c[0] >= 185, "{c:?}");
    // Magnetic pistol under the keel in a calm sea: no premature (the hazard is the sea state
    // × the rating × speed ÷ range, none in a calm: twoteam/behaviour_spec_two_team.md 2.6
    // (A); the scenario's sea is otherwise state 2, which gives about 12 % here; the rates
    // themselves are checked in `weapons::reliability`).
    let c = failure_counts_in(19391015, Pistol::Magnetic, 8.5, 200, true, 0.0);
    assert!(c[2] == 0, "{c:?}");
    let c = failure_counts(19440301, Pistol::Impact, 4.0, 200, true);
    assert!(c[1] <= 10, "{c:?}");
    // The switch off: a quarter of the rates, so a right-angle hit is almost sure.
    let c = failure_counts(19391015, Pistol::Impact, 4.0, 200, false);
    assert!(c[1] <= 4 && c[0] >= 194, "{c:?}");
}

#[test]
fn electric_torpedoes_run_at_their_set_depth_at_any_date() {
    let electric = class_with("G7e_TII", Guidance::Straight, &[(30.0, 5000.0)]);
    let mut electric = electric;
    if let ClassParams::Torpedo(p) = &mut electric.params {
        p.propulsion = opensh_sim::weapons::Propulsion::Electric;
    }
    // No depth error (twoteam/behaviour_spec_two_team.md 2.20 (A?)).
    for (date, want) in [(19410601, 4.0), (19420601, 4.0)] {
        let (mut state, boat, _) = scenario_with(fit_of(electric.clone()), None);
        state.realism.dud_torpedoes = true;
        state.weapons.config.date = Some(date);
        let t = launch(&mut state, boat, vec![], 0.0);
        let depth = state.weapons.run(t).unwrap().depth;
        assert!((depth - want).abs() < 1e-9, "{date}: {depth}");
    }
}

#[test]
fn torpedoes_are_seen_only_close_steam_and_electric_alike() {
    use opensh_sim::weapons::{Propulsion, wake};
    // twoteam/ai_escorts_spec_two_team.md 6.2 (A): never beyond the visibility, counted
    // as at most 600 m; no shortest distance; the drive makes no difference
    // (twoteam/behaviour_spec_two_team.md 2.9 (A)).
    for propulsion in [Propulsion::Steam, Propulsion::Electric] {
        for range in [170.0, 1200.0] {
            let mut class = torpedo_class();
            if let ClassParams::Torpedo(p) = &mut class.params {
                p.propulsion = propulsion;
            }
            let mut seen_any = false;
            for seed in 0..40 {
                let (mut state, boat, ship) = scenario_with(
                    fit_of(class.clone()),
                    Some((DVec3::new(0.0, 0.0, -range), PI / 2.0, MERCHANT)),
                );
                state.seed = seed;
                launch(&mut state, boat, vec![], 0.0);
                let mut events = Vec::new();
                for _ in 0..40 {
                    step(&mut state, &[], &mut events);
                }
                let s = wake::sighted_torpedoes(&state, ship.unwrap());
                if let Some(w) = s.first() {
                    seen_any = true;
                    assert!(w.distance <= wake::VIS_MAX);
                    assert!(w.threat && w.time_to_closest > 0.0, "{s:?}");
                }
            }
            assert_eq!(seen_any, range < 600.0, "{propulsion:?} {range}");
        }
    }
}

#[test]
fn ships_turn_hard_away_from_a_torpedo_they_see() {
    use opensh_sim::weapons::{Propulsion, wake};
    let mut class = torpedo_class();
    if let ClassParams::Torpedo(p) = &mut class.params {
        p.propulsion = Propulsion::Steam;
    }
    // The first seed whose lookouts see the torpedo (6.2 (A): one draw per ship and
    // torpedo).
    for seed in 0..40 {
        let (mut state, boat, ship) = scenario_with(
            fit_of(class.clone()),
            Some((DVec3::new(0.0, 0.0, -170.0), PI / 2.0, MERCHANT)),
        );
        state.seed = seed;
        let ship = ship.unwrap();
        launch(&mut state, boat, vec![], 0.0);
        let mut events = Vec::new();
        for _ in 0..40 {
            step(&mut state, &[], &mut events);
        }
        let seen = wake::sighted_torpedoes(&state, ship);
        let Some(w) = seen.first().filter(|w| w.threat) else {
            continue;
        };
        let body = state.bodies[ship.index()];
        let side = wake::dodge_side(
            body.heading,
            opensh_core::angle::bearing_of(w.position - body.position),
        );
        // A helmsman holding its course puts the rudder hard over away from it
        // (twoteam/ai_escorts_spec_two_team.md 6.3 (A)).
        state
            .ai
            .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
        let mut orders = Vec::new();
        opensh_sim::ai::update(&mut state, &mut orders, &mut events);
        assert!(
            orders.iter().any(
                |o| o.unit == ship && matches!(o.command, Command::Rudder(r) if r * side > 0.0)
            ),
            "{orders:?}"
        );
        return;
    }
    panic!("no seed saw the torpedo");
}

/// Seconds until `tube` reports ready after both bow tubes 0 and 1 were fired together.
fn reload_times_of_two_tubes(realistic: bool, fit: SubmarineFit) -> (f64, f64) {
    let (mut state, boat, _) = scenario_with(fit, None);
    state.realism.realistic_reload = realistic;
    let mut events = Vec::new();
    step(
        &mut state,
        &[fire(boat, 0, 0.0, 4.0, 0), fire(boat, 1, 0.0, 4.0, 0)],
        &mut events,
    );
    events.clear();
    let mut ready = [None; 2];
    for tick in 1..=(3000 * 20) {
        step(&mut state, &[], &mut events);
        for e in events.drain(..) {
            if let SimEventKind::TubeReloaded { tube, .. } = e.kind
                && tube < 2
            {
                ready[tube as usize] = Some(f64::from(tick) / 20.0);
            }
        }
        if ready.iter().all(Option::is_some) {
            break;
        }
    }
    (ready[0].unwrap(), ready[1].unwrap())
}

/// A stock-like medium boat: `load_time` 1.32 x 60 s.
fn medium_fit() -> SubmarineFit {
    SubmarineFit {
        fore_reload_seconds: 79.2,
        aft_reload_seconds: 79.2,
        transfer_seconds: 396.0,
        ..fit()
    }
}

#[test]
fn quick_reload_is_the_fresh_crew_time_one_after_the_other() {
    // Without a crew model the room works at the fresh rate: 1.32 x 60 s = 79.2 s per tube,
    // one after the other (a Normal crew, 2/3 as fast, gives the observed 120 s).
    // The room starts once the doors have shut after the shots.
    let (a, b) = reload_times_of_two_tubes(false, medium_fit());
    assert!((a - 79.2 - DOOR_SHUT_AFTER_SHOT).abs() < 1.0, "{a}");
    assert!((b - 158.4 - DOOR_SHUT_AFTER_SHOT).abs() < 1.0, "{b}");
}

#[test]
fn realistic_reload_takes_six_times_as_long_serially() {
    // Fresh crew: about 8 minutes per tube.
    let (a, b) = reload_times_of_two_tubes(true, medium_fit());
    assert!((a - 475.2 - DOOR_SHUT_AFTER_SHOT).abs() < 1.0, "{a}");
    assert!((b - 950.4 - DOOR_SHUT_AFTER_SHOT).abs() < 1.0, "{b}");
}

/// A medium boat with one torpedo in a bow deck container (`xfer_time` 6.6 x 600 s) and a
/// free place in the bow room.
fn deck_fit() -> SubmarineFit {
    SubmarineFit {
        fore_external: vec![0],
        slots: opensh_sim::weapons::StoreSlots {
            fore_intern: 7,
            aft_intern: 1,
            fore_external: 1,
            ..Default::default()
        },
        ..medium_fit()
    }
}

fn run_seconds(state: &mut SimState, seconds: u32) {
    let mut events = Vec::new();
    for _ in 0..seconds * 20 {
        step(state, &[], &mut events);
    }
}

#[test]
fn deck_transfer_takes_the_data_time_on_the_reload_scale() {
    // The data's 6.6 x 60 s = 6.6 minutes, 40 minutes with the realistic switch on (the
    // observer, 2026-12-12, from play).
    for (realistic, secs) in [(true, 2376), (false, 396)] {
        let (mut state, boat, _) = scenario_with(deck_fit(), None);
        state.realism.realistic_reload = realistic;
        assert_eq!(state.weapons.reserves(boat), (6, 1));
        opensh_sim::weapons::start_transfer(&mut state, boat, false).unwrap();
        // The torpedo stays in its container until the work is done.
        let on_deck = |state: &SimState| state.weapons.stores(boat).fore_external[0].is_some();
        run_seconds(&mut state, secs - 10);
        assert_eq!(state.weapons.reserves(boat).0, 6, "not yet");
        assert!(on_deck(&state));
        run_seconds(&mut state, 20);
        assert_eq!(state.weapons.reserves(boat).0, 7);
        assert!(!on_deck(&state));
    }
}

#[test]
fn deck_transfer_needs_the_surface_and_diving_drops_it() {
    use opensh_sim::weapons::{TransferRefusal, start_transfer};
    let (mut state, boat, _) = scenario_with(deck_fit(), None);
    state.bodies[boat.index()].position.y = -30.0;
    assert_eq!(
        start_transfer(&mut state, boat, false),
        Err(TransferRefusal::NotSurfaced)
    );
    state.bodies[boat.index()].position.y = 0.0;
    start_transfer(&mut state, boat, false).unwrap();
    // The only container is ordered already.
    assert_eq!(
        start_transfer(&mut state, boat, false),
        Err(TransferRefusal::Busy)
    );
    // Diving drops the order: the work done is lost, the torpedo stays on deck (the boat
    // is held at its depth for the test).
    let hold = |state: &mut SimState, y: f64, seconds: u32| {
        let mut events = Vec::new();
        for _ in 0..seconds * 20 {
            state.bodies[boat.index()].position.y = y;
            step(state, &[], &mut events);
        }
    };
    hold(&mut state, 0.0, 300);
    hold(&mut state, -30.0, 1);
    let stores = state.weapons.stores(boat);
    assert!(stores.transfers.is_empty());
    assert_eq!(stores.fore_external[0], Some(0));
    hold(&mut state, 0.0, 200);
    assert_eq!(state.weapons.reserves(boat).0, 6, "not ordered again");
    // Ordered again it takes the whole time.
    start_transfer(&mut state, boat, false).unwrap();
    hold(&mut state, 0.0, 390);
    assert_eq!(state.weapons.reserves(boat).0, 6);
    hold(&mut state, 0.0, 10);
    assert_eq!(state.weapons.reserves(boat).0, 7);
    assert_eq!(
        start_transfer(&mut state, boat, false),
        Err(TransferRefusal::NoExternal)
    );
}

/// In the packs (`Tuning::dive_waits_for_transfer`) the boat will not dive while a deck
/// transfer runs: the order is dropped with `DiveRefused` and the time left. Stock dives
/// and pauses the work.
#[test]
fn dive_is_refused_during_a_deck_transfer_in_the_packs() {
    let dive = |boat: UnitId, command: Command| Order {
        unit: boat,
        command,
    };
    for waits in [true, false] {
        let (mut state, boat, _) = scenario_with(deck_fit(), None);
        state.tuning.dive_waits_for_transfer = waits;
        opensh_sim::weapons::start_transfer(&mut state, boat, false).unwrap();
        let mut events = Vec::new();
        step(
            &mut state,
            &[
                dive(boat, Command::Depth(12.0)),
                dive(boat, Command::CrashDive),
            ],
            &mut events,
        );
        let refused: Vec<_> = events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::DiveRefused {
                    unit,
                    seconds,
                    crash,
                } => Some((unit, seconds, crash)),
                _ => None,
            })
            .collect();
        if waits {
            assert_eq!(refused.len(), 2, "{refused:?}");
            assert!(refused.iter().all(|r| r.0 == boat && r.1 > 300.0));
            assert_eq!((refused[0].2, refused[1].2), (false, true));
            for _ in 0..20 * 30 {
                step(&mut state, &[], &mut events);
            }
            assert!(state.bodies[boat.index()].depth() < 1.0, "stays up");
        } else {
            assert!(refused.is_empty());
        }
    }
}

// --- The weapons page: auto loading and moves (`weapons::stores`) ---

fn g7e_class() -> UnitClass {
    let mut c = torpedo_class();
    c.name = "G7e_TII".into();
    if let ClassParams::Torpedo(p) = &mut c.params {
        p.type_index = 2;
    }
    c
}

/// A medium boat like the stock VIIC: 4 bow tubes + 1 stern, bow room 4 reserve places
/// (G7a) + 2 extra places (G7e), stern room 1 place, one deck container each end (empty
/// bow container, G7a in the stern one).
fn page_fit() -> SubmarineFit {
    SubmarineFit {
        kinds: vec![torpedo_class(), g7e_class()],
        fore_reserve: vec![0, 0, 0, 0, 1, 1],
        aft_reserve: vec![0],
        fore_external: vec![],
        aft_external: vec![0],
        slots: opensh_sim::weapons::StoreSlots {
            fore_intern: 4,
            fore_extra: 2,
            aft_intern: 1,
            fore_external: 1,
            aft_external: 1,
        },
        fore_reload_seconds: 120.0,
        aft_reload_seconds: 120.0,
        ..medium_fit()
    }
}

fn page_order(boat: UnitId, c: opensh_sim::weapons::WeaponsCommand) -> Order {
    Order {
        unit: boat,
        command: Command::Weapons(c),
    }
}

fn place(store: opensh_sim::weapons::Store, index: u8) -> opensh_sim::weapons::StorePlace {
    opensh_sim::weapons::StorePlace::new(store, index)
}

fn tube_type(state: &SimState, boat: UnitId, tube: usize) -> Option<i32> {
    state.weapons.tubes(boat)[tube].type_index
}

#[test]
fn auto_loading_takes_the_last_filled_place_first() {
    // Observed by an agent playing the original stock game (2026-12-12): the red extra
    // places go into the tubes first, whatever type was fired.
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    let stores = state.weapons.stores(boat);
    assert!(stores.auto_loading);
    assert_eq!(stores.fore_extra, 2);
    assert_eq!(
        stores.fore_reserve,
        vec![Some(0), Some(0), Some(0), Some(0), Some(2), Some(2)]
    );
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 142);
    assert_eq!(
        tube_type(&state, boat, 0),
        Some(2),
        "a G7e from an extra place"
    );
    assert_eq!(state.weapons.stores(boat).fore_reserve[5], None);
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 142);
    assert_eq!(tube_type(&state, boat, 0), Some(2));
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 142);
    assert_eq!(
        tube_type(&state, boat, 0),
        Some(0),
        "then the normal places"
    );
    assert_eq!(state.weapons.reserves(boat), (3, 1));
}

#[test]
fn auto_loading_off_leaves_the_tube_empty_until_a_drag() {
    use opensh_sim::weapons::{Store, WeaponsCommand};
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            page_order(boat, WeaponsCommand::AutoLoading(false)),
            fire(boat, 0, 0.0, 4.0, 0),
        ],
        &mut events,
    );
    assert!(!state.weapons.stores(boat).auto_loading);
    run_seconds(&mut state, 600);
    assert_eq!(tube_type(&state, boat, 0), None);
    assert_eq!(state.weapons.reserves(boat), (6, 1));
    // Dragging a G7a from the first place loads it in one reload time (quick: 120 s).
    step(
        &mut state,
        &[page_order(
            boat,
            WeaponsCommand::Move {
                from: place(Store::ForeReserve, 0),
                to: place(Store::Tube, 0),
            },
        )],
        &mut events,
    );
    run_seconds(&mut state, 110);
    assert_eq!(tube_type(&state, boat, 0), None, "still loading");
    run_seconds(&mut state, 15);
    assert_eq!(tube_type(&state, boat, 0), Some(0));
    // Switching it on reloads an empty tube at once.
    step(&mut state, &[fire(boat, 1, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 300);
    assert_eq!(tube_type(&state, boat, 1), None);
    step(
        &mut state,
        &[page_order(boat, WeaponsCommand::AutoLoading(true))],
        &mut events,
    );
    run_seconds(&mut state, 125);
    assert_eq!(tube_type(&state, boat, 1), Some(2));
}

#[test]
fn moves_within_a_room_work_submerged() {
    use opensh_sim::weapons::{
        Store, TransferRefusal, move_torpedo, set_auto_loading, stores::set_in_port,
    };
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    state.bodies[boat.index()].position.y = -40.0;
    // By hand only: with "Auto Loading" on an emptied tube takes the store's last torpedo
    // by itself (`an_emptied_tube_reloads_by_itself`).
    set_auto_loading(&mut state, boat, false);
    let fore = |state: &SimState| state.weapons.stores(boat).fore_reserve;
    // Store places swap, normal and red alike, in one load time of the room (quick: 120 s);
    // both torpedoes stay put until then.
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeReserve, 0),
        place(Store::ForeReserve, 5),
    )
    .unwrap();
    run_seconds(&mut state, 110);
    assert_eq!(
        fore(&state),
        vec![Some(0), Some(0), Some(0), Some(0), Some(2), Some(2)],
        "still restowing"
    );
    let r = state.weapons.stores(boat).restows[0];
    assert_eq!(
        (r.from, r.to, r.from_type, r.to_type),
        (0, 5, Some(0), Some(2))
    );
    assert!(r.started && (r.seconds_left - 10.0).abs() < 1e-6, "{r:?}");
    run_seconds(&mut state, 15);
    assert_eq!(
        fore(&state),
        vec![Some(2), Some(0), Some(0), Some(0), Some(2), Some(0)]
    );
    assert!(state.weapons.stores(boat).restows.is_empty());
    // A drop on a loaded tube springs back; a tube with its door open is not unloaded;
    // unloading into a full store finds no room.
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::ForeReserve, 1),
            place(Store::Tube, 0)
        ),
        Err(TransferRefusal::Occupied)
    );
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 0),
            place(Store::ForeReserve, 0)
        ),
        Err(TransferRefusal::DoorOpen)
    );
    shut_doors(&mut state, boat);
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 0),
            place(Store::ForeReserve, 0)
        ),
        Err(TransferRefusal::NoRoom)
    );
    // Bow and stern never exchange at sea.
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::ForeReserve, 1),
            place(Store::AftReserve, 0)
        ),
        Err(TransferRefusal::OtherRoom)
    );
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 0),
            place(Store::Tube, 4)
        ),
        Err(TransferRefusal::OtherRoom)
    );
    // In port anything goes, at once: free place 1 by putting its torpedo on deck.
    set_in_port(&mut state, boat, true);
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeReserve, 1),
        place(Store::ForeExternal, 0),
    )
    .unwrap();
    set_in_port(&mut state, boat, false);
    assert_eq!(fore(&state)[1], None);
    // Unloading tube 0: one reload time (quick: 120 s), into the first free place; the
    // place is promised, the tube busy meanwhile.
    move_torpedo(
        &mut state,
        boat,
        place(Store::Tube, 0),
        place(Store::ForeReserve, 4),
    )
    .unwrap();
    assert_eq!(tube_type(&state, boat, 0), None);
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 1),
            place(Store::ForeReserve, 1)
        ),
        Err(TransferRefusal::NoRoom)
    );
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 0),
            place(Store::ForeReserve, 1)
        ),
        Err(TransferRefusal::Busy)
    );
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::ForeReserve, 0),
            place(Store::Tube, 0)
        ),
        Err(TransferRefusal::Occupied)
    );
    run_seconds(&mut state, 110);
    assert_eq!(fore(&state)[1], None, "still unloading");
    run_seconds(&mut state, 15);
    assert_eq!(fore(&state)[1], Some(0));
    // A red G7e into the empty tube, submerged: one reload time.
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeReserve, 4),
        place(Store::Tube, 0),
    )
    .unwrap();
    run_seconds(&mut state, 132);
    assert_eq!(tube_type(&state, boat, 0), Some(2));
    // And out again into the store.
    move_torpedo(
        &mut state,
        boat,
        place(Store::Tube, 0),
        place(Store::ForeReserve, 4),
    )
    .unwrap();
    run_seconds(&mut state, 132);
    assert_eq!(fore(&state)[4], Some(2));
    // Never straight from one tube into another: through the store only.
    let mut events = Vec::new();
    state.bodies[boat.index()].position.y = 0.0;
    step(
        &mut state,
        &[
            page_order(
                boat,
                opensh_sim::weapons::WeaponsCommand::AutoLoading(false),
            ),
            fire(boat, 1, 0.0, 4.0, 0),
        ],
        &mut events,
    );
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::Tube, 2),
            place(Store::Tube, 1),
        ),
        Err(TransferRefusal::NotAllowed)
    );
    assert_eq!(tube_type(&state, boat, 2), Some(0));
}

#[test]
fn the_stern_room_restows_in_a_load_time_once_its_tube_is_loaded() {
    use opensh_sim::weapons::{Store, StoreSlots, move_torpedo};
    let fit = SubmarineFit {
        aft_reserve: vec![0, 1],
        slots: StoreSlots {
            aft_intern: 2,
            ..page_fit().slots
        },
        ..page_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    let aft = |s: &SimState| s.weapons.stores(boat).aft_reserve;
    assert_eq!(aft(&state), vec![Some(0), Some(2)]);
    // The stern tube fires and reloads by itself from the last place (the G7e); the G7a is
    // ordered to the emptied place at once, but the room loads its tube first.
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    assert_eq!(aft(&state), vec![Some(0), None]);
    move_torpedo(
        &mut state,
        boat,
        place(Store::AftReserve, 0),
        place(Store::AftReserve, 1),
    )
    .unwrap();
    run_seconds(&mut state, 130);
    assert_eq!(tube_type(&state, boat, 4), Some(2), "the tube first");
    let r = state.weapons.stores(boat).restows[0];
    assert!(r.started && r.seconds_left > 110.0, "{r:?}");
    // The torpedo being restowed is not loaded into the tube again.
    run_seconds(&mut state, 110);
    assert_eq!(aft(&state), vec![Some(0), None], "still restowing");
    run_seconds(&mut state, 15);
    assert_eq!(aft(&state), vec![None, Some(0)]);
    assert!(state.weapons.stores(boat).restows.is_empty());
}

#[test]
fn an_emptied_tube_reloads_by_itself() {
    use opensh_sim::weapons::{Store, move_torpedo};
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    let mut events = Vec::new();
    // Tube II fired: it takes the last (red) place; then tube I is unloaded into it.
    step(&mut state, &[fire(boat, 1, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 140);
    assert_eq!(state.weapons.reserves(boat).0, 5);
    shut_doors(&mut state, boat);
    move_torpedo(
        &mut state,
        boat,
        place(Store::Tube, 0),
        place(Store::ForeReserve, 5),
    )
    .unwrap();
    run_seconds(&mut state, 125);
    // Unloaded, and with "Auto Loading" on the room loads the empty tube again at once
    // from its last filled place.
    let work = state.weapons.stores(boat).tube_work[0].expect("reloading");
    assert!(!work.unloading);
    run_seconds(&mut state, 125);
    assert_eq!(tube_type(&state, boat, 0), Some(0));
    assert_eq!(state.weapons.reserves(boat).0, 5);
}

#[test]
fn an_unloaded_torpedo_finding_the_store_full_stays_in_its_tube() {
    use opensh_sim::weapons::{Store, move_torpedo, set_auto_loading, stores::set_in_port};
    let fit = SubmarineFit {
        fore_external: vec![0],
        ..page_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    set_auto_loading(&mut state, boat, false);
    // Fire tube II and load it by hand from place 0: one free place in the store.
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 1, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 20);
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeReserve, 0),
        place(Store::Tube, 1),
    )
    .unwrap();
    run_seconds(&mut state, 125);
    assert_eq!(tube_type(&state, boat, 1), Some(0));
    // Unload tube I into it; the place is filled from the deck at the pier meanwhile.
    shut_doors(&mut state, boat);
    move_torpedo(
        &mut state,
        boat,
        place(Store::Tube, 0),
        place(Store::ForeReserve, 0),
    )
    .unwrap();
    set_in_port(&mut state, boat, true);
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeExternal, 0),
        place(Store::ForeReserve, 0),
    )
    .unwrap();
    set_in_port(&mut state, boat, false);
    assert!(
        state
            .weapons
            .stores(boat)
            .fore_reserve
            .iter()
            .all(Option::is_some)
    );
    run_seconds(&mut state, 125);
    assert_eq!(tube_type(&state, boat, 0), Some(0), "kept in the tube");
    assert!(state.weapons.stores(boat).tube_work[0].is_none());
}

#[test]
fn a_refused_move_is_reported() {
    use opensh_sim::weapons::{Store, TransferRefusal, WeaponsCommand};
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    let mut events = Vec::new();
    step(
        &mut state,
        &[page_order(
            boat,
            WeaponsCommand::Move {
                from: place(Store::ForeReserve, 0),
                to: place(Store::AftReserve, 0),
            },
        )],
        &mut events,
    );
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::TorpedoMoveRefused {
            reason: TransferRefusal::OtherRoom,
            ..
        }
    )));
}

/// The page boat with an enemy ship 3 km off and a free place in the stern room (the stern
/// tube fired and reloaded by itself); returns the boat and the ship.
fn deck_scene() -> (SimState, UnitId, UnitId) {
    let hull = HullDims {
        length: 100.0,
        beam: 14.0,
        draught: 6.0,
    };
    let (mut state, boat, ship) =
        scenario_with(page_fit(), Some((DVec3::new(0.0, 0.0, -3000.0), 0.0, hull)));
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
    run_seconds(&mut state, 130);
    assert_eq!(state.weapons.reserves(boat).1, 0);
    (state, boat, ship.unwrap())
}

fn stern_container_down(
    state: &mut SimState,
    boat: UnitId,
) -> Result<(), opensh_sim::weapons::TransferRefusal> {
    use opensh_sim::weapons::{Store, move_torpedo};
    move_torpedo(
        state,
        boat,
        place(Store::AftExternal, 0),
        place(Store::AftReserve, 0),
    )
}

#[test]
fn deck_containers_need_only_the_surface_in_stock() {
    use opensh_sim::weapons::{Store, TransferRefusal, move_torpedo};
    let (mut state, boat, ship) = deck_scene();
    // Submerged: refused.
    state.bodies[boat.index()].position.y = -30.0;
    assert_eq!(
        stern_container_down(&mut state, boat),
        Err(TransferRefusal::NotSurfaced)
    );
    state.bodies[boat.index()].position.y = 0.0;
    // Containers never go straight into a tube.
    assert_eq!(
        move_torpedo(
            &mut state,
            boat,
            place(Store::AftExternal, 0),
            place(Store::Tube, 4)
        ),
        Err(TransferRefusal::NotAllowed)
    );
    // With the enemy in sight and a heavy sea the crew still brings it down.
    assert!(state.sensors.holds(boat, ship), "the ship is seen");
    state.set_sea_state(opensh_ocean::SeaState::wind(15.0, glam::DVec2::X));
    stern_container_down(&mut state, boat).unwrap();
    // Ordering the same container again changes nothing.
    stern_container_down(&mut state, boat).unwrap();
    let stores = state.weapons.stores(boat);
    assert_eq!(stores.transfers.len(), 1);
    let view = stores.transfer.unwrap();
    assert!(view.stern && !view.outward && view.place == Some(0));
    run_seconds(&mut state, 386);
    assert_eq!(state.weapons.reserves(boat).1, 0, "not yet");
    run_seconds(&mut state, 20);
    assert_eq!(state.weapons.reserves(boat).1, 1, "6.6 minutes");
    assert_eq!(state.weapons.stores(boat).aft_external, vec![None]);
}

/// The packs' deck-reload rule (`tuning::ExternalReload`): the telegraph capped at a
/// quarter of flank, 270-781 s to secure the deck.
fn pack_rule() -> opensh_sim::tuning::ExternalReload {
    opensh_sim::tuning::ExternalReload {
        speed_cap: Some(0.25),
        secure: (270.0, 781.0),
    }
}

#[test]
fn deck_containers_need_calm_weather_in_the_packs() {
    use opensh_sim::weapons::TransferRefusal;
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.units[ship.index()].alive = false;
    // A heavy sea: refused (no storm data here: significant height above 1 m).
    state.set_sea_state(opensh_ocean::SeaState::wind(15.0, glam::DVec2::X));
    assert_eq!(
        stern_container_down(&mut state, boat),
        Err(TransferRefusal::RoughSea)
    );
    // With the boat's storm limit (7 m/s, the stock value) a 6 m/s wind is fine, 8 is not.
    state.guns.set_storm_limit(
        boat,
        Some(opensh_sim::guns::StormLimit::parse("7,0.1").unwrap()),
    );
    state.set_sea_state(opensh_ocean::SeaState::wind(8.0, glam::DVec2::X));
    assert_eq!(
        stern_container_down(&mut state, boat),
        Err(TransferRefusal::RoughSea)
    );
    state.set_sea_state(opensh_ocean::SeaState::wind(6.0, glam::DVec2::X));
    stern_container_down(&mut state, boat).unwrap();
    // A quarter of the way (three quarters left) the weather turns: the work is held with
    // what is done kept, and goes on once it clears.
    run_seconds(&mut state, 100);
    state.set_sea_state(opensh_ocean::SeaState::wind(8.0, glam::DVec2::X));
    run_seconds(&mut state, 1);
    let held = state.weapons.stores(boat).transfer.unwrap();
    assert!(held.started && held.seconds_left < held.total, "{held:?}");
    run_seconds(&mut state, 60);
    let still = state.weapons.stores(boat).transfer.unwrap();
    assert_eq!(still.seconds_left, held.seconds_left, "held");
    // A quarter or less left when it turns again: finished at once.
    state.set_sea_state(opensh_ocean::SeaState::wind(6.0, glam::DVec2::X));
    run_seconds(&mut state, 250);
    assert_eq!(state.weapons.reserves(boat).1, 0);
    let t = state.weapons.stores(boat).transfer.unwrap();
    assert!(t.seconds_left <= 0.25 * t.total, "{t:?}");
    state.set_sea_state(opensh_ocean::SeaState::wind(8.0, glam::DVec2::X));
    run_seconds(&mut state, 1);
    assert_eq!(state.weapons.reserves(boat).1, 1);
}

#[test]
fn deck_work_held_by_the_weather_neither_caps_the_telegraph_nor_stops_a_dive() {
    use opensh_sim::command::EngineOrder;
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.tuning.dive_waits_for_transfer = true;
    state.units[ship.index()].alive = false;
    state.guns.set_storm_limit(
        boat,
        Some(opensh_sim::guns::StormLimit::parse("7,0.1").unwrap()),
    );
    state.set_sea_state(opensh_ocean::SeaState::wind(6.0, glam::DVec2::X));
    stern_container_down(&mut state, boat).unwrap();
    run_seconds(&mut state, 60);
    assert!(state.weapons.deck_work_under_way(boat));
    // The weather turns: the work is held, nobody on deck, so no cap.
    state.set_sea_state(opensh_ocean::SeaState::wind(8.0, glam::DVec2::X));
    run_seconds(&mut state, 1);
    assert!(state.weapons.deck_work_held(boat));
    assert!(!state.weapons.deck_work_under_way(boat));
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::Telegraph(EngineOrder::Flank),
        }],
        &mut events,
    );
    run_seconds(&mut state, 1);
    assert_eq!(ordered_share(&state, boat), 1.0);
    // A dive is not refused and is no alarm: the boat goes down and drops the held order.
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::CrashDive,
        }],
        &mut events,
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DiveRefused { .. })),
        "{events:?}"
    );
    run_seconds(&mut state, 60);
    let stores = state.weapons.stores(boat);
    assert!(
        stores.transfers.is_empty() && stores.securing == 0.0,
        "{stores:?}"
    );
    assert_eq!(state.weapons.reserves(boat).1, 0, "nothing brought down");
}

#[test]
fn an_enemy_near_breaks_deck_work_off_only_with_the_extra() {
    use opensh_sim::fidelity::Switch;
    use opensh_sim::weapons::TransferRefusal;
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -2000.0);
    run_seconds(&mut state, 1);
    assert!(state.sensors.holds(boat, ship), "the ship is seen at 2 km");
    // Faithful: the enemy 2 km off neither refuses nor breaks off the work.
    stern_container_down(&mut state, boat).unwrap();
    run_seconds(&mut state, 400);
    assert_eq!(state.weapons.reserves(boat).1, 1, "brought down");
    assert_eq!(state.weapons.stores(boat).securing, 0.0);
    // With the extra the crew stays below while the enemy is near.
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -2000.0);
    state.fidelity.set(Switch::DeckWorkEnemyWatch, true);
    run_seconds(&mut state, 1);
    assert_eq!(
        stern_container_down(&mut state, boat),
        Err(TransferRefusal::EnemyNear)
    );
    // An enemy coming near during the work breaks it off and the deck is secured.
    state.fidelity.set(Switch::DeckWorkEnemyWatch, false);
    stern_container_down(&mut state, boat).unwrap();
    run_seconds(&mut state, 10);
    state.fidelity.set(Switch::DeckWorkEnemyWatch, true);
    run_seconds(&mut state, 1);
    let stores = state.weapons.stores(boat);
    assert!(
        stores.transfers.is_empty() && stores.securing >= 260.0,
        "{stores:?}"
    );
}

/// The telegraph's share of flank the helm orders (an exact speed over the surface plant's
/// flank, else the telegraph step's share).
fn ordered_share(state: &SimState, boat: UnitId) -> f64 {
    let ClassParams::Submarine(p) = &state.class_of(boat).params else {
        unreachable!()
    };
    let helm = state.physics.helm(boat);
    helm.ordered_speed.map_or_else(
        || p.ship.telegraph.fraction(helm.telegraph),
        |v| v / p.ship.max_speed(),
    )
}

#[test]
fn deck_work_caps_the_telegraph_at_a_quarter_and_never_pauses_for_speed() {
    use opensh_sim::command::EngineOrder;
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.units[ship.index()].alive = false;
    let telegraph = |t| Order {
        unit: boat,
        command: Command::Telegraph(t),
    };
    // Already at flank when the work starts: rung down to a quarter.
    let mut events = Vec::new();
    step(&mut state, &[telegraph(EngineOrder::Flank)], &mut events);
    run_seconds(&mut state, 5);
    assert_eq!(ordered_share(&state, boat), 1.0);
    stern_container_down(&mut state, boat).unwrap();
    run_seconds(&mut state, 1);
    assert!((ordered_share(&state, boat) - 0.25).abs() < 1e-9);
    // Flank ordered during the work: cut back to the cap, the work goes on.
    step(&mut state, &[telegraph(EngineOrder::Flank)], &mut events);
    run_seconds(&mut state, 120);
    assert!((ordered_share(&state, boat) - 0.25).abs() < 1e-9);
    assert!(
        (state.physics.throttle(boat) - 0.25).abs() < 0.02,
        "{}",
        state.physics.throttle(boat)
    );
    let t = state.weapons.stores(boat).transfer.unwrap();
    assert!(t.started && t.seconds_left < t.total - 100.0, "{t:?}");
    // Astern alike.
    step(
        &mut state,
        &[telegraph(EngineOrder::FullAstern)],
        &mut events,
    );
    run_seconds(&mut state, 1);
    assert!((ordered_share(&state, boat) + 0.25).abs() < 1e-9);
    // Slower orders stand as given.
    step(&mut state, &[telegraph(EngineOrder::Stop)], &mut events);
    run_seconds(&mut state, 1);
    assert_eq!(ordered_share(&state, boat), 0.0);
    // The work ends in its own time; then any speed may be ordered.
    run_seconds(&mut state, 400);
    assert_eq!(state.weapons.reserves(boat).1, 1);
    step(&mut state, &[telegraph(EngineOrder::Flank)], &mut events);
    run_seconds(&mut state, 1);
    assert_eq!(ordered_share(&state, boat), 1.0);
}

#[test]
fn a_crash_dive_breaks_the_work_off_and_the_deck_is_secured_in_whole_seconds() {
    let (mut state, boat, ship) = deck_scene();
    state.tuning.external_reload = Some(pack_rule());
    state.tuning.dive_waits_for_transfer = true;
    state.units[ship.index()].alive = false;
    stern_container_down(&mut state, boat).unwrap();
    run_seconds(&mut state, 30);
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::CrashDive,
        }],
        &mut events,
    );
    let refused = events.iter().find_map(|e| match e.kind {
        SimEventKind::DiveRefused { seconds, crash, .. } => Some((seconds, crash)),
        _ => None,
    });
    let (seconds, crash) = refused.expect("the dive waits");
    assert!(crash && (270.0..=781.0).contains(&seconds), "{seconds}");
    assert_eq!(seconds.fract(), 0.0, "whole seconds");
    let stores = state.weapons.stores(boat);
    assert!(stores.transfers.is_empty() && stores.securing > 0.0);
    // The telegraph stays capped while the deck is secured.
    assert!(state.weapons.deck_work_under_way(boat));
}

/// Puts a boat's depth gauge (keel depth) at `keel` m.
fn set_keel(state: &mut SimState, boat: UnitId, keel: f64) {
    let ClassParams::Submarine(p) = &state.class_of(boat).params else {
        unreachable!()
    };
    let datum = p.depths.datum();
    state.bodies[boat.index()].position.y = -(keel - datum);
}

/// The player's boat in a 10 m/s wind with a tube reloading, under the packs' storm rule
/// (the patch settings' 16 m), her storm limit `limit_wind`.
fn storm_scene(limit_wind: f64) -> (SimState, UnitId) {
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    let mut events = Vec::new();
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 20);
    assert!(
        state.weapons.stores(boat).tube_work[0].is_some(),
        "reloading"
    );
    state.tuning.storm_reload = Some(opensh_sim::tuning::StormReload { depth: 16.0 });
    let limit = opensh_sim::guns::StormLimit::parse(&format!("{limit_wind},0.1"));
    state.guns.set_storm_limit(boat, limit);
    state.set_sea_state(opensh_ocean::SeaState::wind(10.0, glam::DVec2::X));
    (state, boat)
}

#[test]
fn a_storm_holds_the_reload_near_the_surface_by_the_boats_own_limit() {
    use opensh_sim::weapons::{reload_rates, stores};
    // A VIIC (9 m/s) in 10 m/s at 10 m: held, and the weapons page says so.
    let (mut state, boat) = storm_scene(9.0);
    set_keel(&mut state, boat, 10.0);
    assert_eq!(reload_rates(&state, boat), [0.0; 2]);
    assert!(stores::view(&state, boat).reload_held_by_sea);
    // At 16 m the reload goes on.
    set_keel(&mut state, boat, 16.0);
    assert_eq!(reload_rates(&state, boat), [1.0; 2]);
    assert!(!stores::view(&state, boat).reload_held_by_sea);
    // Rain does not count for the tube work (only for deck work): the limit's rain is
    // 0.1 and the wind under the limit leaves the reload going.
    set_keel(&mut state, boat, 10.0);
    state.set_sea_state(opensh_ocean::SeaState::wind(9.0, glam::DVec2::X));
    assert_eq!(reload_rates(&state, boat), [1.0; 2]);
    // A XXI (13 m/s) in 10 m/s keeps reloading at any depth.
    let (mut state, boat) = storm_scene(13.0);
    set_keel(&mut state, boat, 5.0);
    assert_eq!(reload_rates(&state, boat), [1.0; 2]);
    assert!(!stores::view(&state, boat).reload_held_by_sea);
    // A boat without a storm limit is never held.
    state.guns.set_storm_limit(boat, None);
    state.set_sea_state(opensh_ocean::SeaState::wind(20.0, glam::DVec2::X));
    assert_eq!(reload_rates(&state, boat), [1.0; 2]);
}

#[test]
fn a_held_reload_does_not_advance_and_resumes_with_its_work_kept() {
    let (mut state, boat) = storm_scene(9.0);
    let left = |s: &SimState| s.weapons.stores(boat).tube_work[0].unwrap().work_left;
    // The boat's physics holds her on the surface: her gauge reads under 16 m.
    let before = left(&state);
    run_seconds(&mut state, 30);
    assert_eq!(left(&state), before, "held");
    state.set_sea_state(opensh_ocean::SeaState::wind(5.0, glam::DVec2::X));
    run_seconds(&mut state, 30);
    assert!((before - left(&state) - 30.0).abs() < 0.1, "resumed");
}

#[test]
fn an_ai_boat_is_held_by_its_own_depth() {
    use opensh_sim::weapons::reload_rates;
    let (mut state, player) = storm_scene(9.0);
    let class = state.units[player.index()].class;
    let ai = state.spawn(
        "ai",
        UnitKind::Submarine,
        Side::Axis,
        class,
        false,
        Body::default(),
    );
    let limit = opensh_sim::guns::StormLimit::parse("9,0.1");
    state.guns.set_storm_limit(ai, limit);
    // The player deep, the AI boat on the surface: only the AI boat is held.
    set_keel(&mut state, player, 30.0);
    set_keel(&mut state, ai, 4.5);
    assert_eq!(reload_rates(&state, player), [1.0; 2]);
    assert_eq!(reload_rates(&state, ai), [0.0; 2]);
    // And the other way round.
    set_keel(&mut state, player, 4.5);
    set_keel(&mut state, ai, 30.0);
    assert_eq!(reload_rates(&state, player), [0.0; 2]);
    assert_eq!(reload_rates(&state, ai), [1.0; 2]);
}

/// Torpedoes aboard: in the tubes, on their way into or out of one, in the stores and in
/// the deck containers.
fn torpedoes_aboard(state: &SimState, boat: UnitId) -> usize {
    let s = state.weapons.stores(boat);
    let places: usize = [
        &s.fore_reserve,
        &s.aft_reserve,
        &s.fore_external,
        &s.aft_external,
    ]
    .iter()
    .map(|v| v.iter().flatten().count())
    .sum();
    let tubes = state
        .weapons
        .tubes(boat)
        .iter()
        .filter(|t| t.loaded.is_some())
        .count();
    places + tubes + s.tube_work.iter().flatten().count()
}

/// A boat with eight bow deck containers: drags while the crew brings torpedoes down are
/// refused with their reason or queued, nothing panics and no torpedo is lost.
#[test]
fn drags_during_deck_work_with_eight_bow_containers_lose_nothing() {
    use opensh_sim::weapons::{Store, TransferRefusal, WeaponsCommand};
    let fit = SubmarineFit {
        fore_tubes: 4,
        aft_tubes: 2,
        tubes: vec![Some(0); 6],
        fore_reserve: vec![0; 4],
        aft_reserve: vec![0],
        fore_external: vec![0; 8],
        aft_external: vec![],
        slots: opensh_sim::weapons::StoreSlots {
            fore_intern: 6,
            aft_intern: 1,
            fore_external: 8,
            ..Default::default()
        },
        ..medium_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    state.tuning.external_reload = Some(pack_rule());
    state.tuning.dive_waits_for_transfer = true;
    shut_doors(&mut state, boat);
    let aboard = torpedoes_aboard(&state, boat);
    assert_eq!(aboard, 6 + 4 + 1 + 8);
    let drag = |from: (Store, u8), to: (Store, u8)| {
        page_order(
            boat,
            WeaponsCommand::Move {
                from: place(from.0, from.1),
                to: place(to.0, to.1),
            },
        )
    };
    let all_down: Vec<Order> = (0..8)
        .map(|i| drag((Store::ForeExternal, i), (Store::ForeReserve, 0)))
        .collect();
    let mut events = Vec::new();
    step(&mut state, &all_down, &mut events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoMoveRefused { .. })),
        "two free places: every container is ordered"
    );
    assert_eq!(state.weapons.stores(boat).transfers.len(), 8);
    run_seconds(&mut state, 100);
    // Drags while the work runs.
    let cases = [
        (
            (Store::ForeExternal, 5),
            (Store::Tube, 0),
            Some(TransferRefusal::NotAllowed),
        ),
        (
            (Store::ForeExternal, 5),
            (Store::ForeExternal, 6),
            Some(TransferRefusal::NotAllowed),
        ),
        (
            (Store::ForeReserve, 0),
            (Store::ForeExternal, 7),
            Some(TransferRefusal::NotAllowed),
        ),
        (
            (Store::ForeExternal, 1),
            (Store::AftReserve, 0),
            Some(TransferRefusal::OtherRoom),
        ),
        ((Store::ForeExternal, 2), (Store::ForeReserve, 3), None),
        ((Store::ForeReserve, 0), (Store::ForeReserve, 5), None),
        ((Store::Tube, 0), (Store::ForeReserve, 4), None),
    ];
    for (from, to, refusal) in cases {
        let mut events = Vec::new();
        step(&mut state, &[drag(from, to)], &mut events);
        let got = events.iter().find_map(|e| match e.kind {
            SimEventKind::TorpedoMoveRefused { reason, .. } => Some(reason),
            _ => None,
        });
        assert_eq!(got, refusal, "{from:?} -> {to:?}");
        assert_eq!(torpedoes_aboard(&state, boat), aboard, "{from:?} -> {to:?}");
    }
    // A dive is refused while the work runs; the work goes on to the end.
    let mut events = Vec::new();
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::Depth(20.0),
        }],
        &mut events,
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DiveRefused { crash: false, .. }))
    );
    for _ in 0..60 {
        run_seconds(&mut state, 60);
        assert_eq!(torpedoes_aboard(&state, boat), aboard);
    }
    let stores = state.weapons.stores(boat);
    assert!(stores.transfers.is_empty(), "{:?}", stores.transfers);
    // The room took what it had room for; the rest stays on deck.
    assert!(stores.fore_external.iter().flatten().count() < 8);
    assert!(stores.fore_reserve.iter().all(Option::is_some));
}

#[test]
fn the_bow_and_stern_crews_bring_torpedoes_down_at_once() {
    use opensh_sim::weapons::{Store, move_torpedo};
    let fit = SubmarineFit {
        fore_external: vec![0, 0],
        slots: opensh_sim::weapons::StoreSlots {
            fore_external: 2,
            ..page_fit().slots
        },
        ..page_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    let mut events = Vec::new();
    // Free two bow places and the stern place: fire tubes I, II and V.
    step(
        &mut state,
        &[
            fire(boat, 0, 0.0, 4.0, 0),
            fire(boat, 1, 0.0, 4.0, 0),
            fire(boat, 4, PI, 4.0, 0),
        ],
        &mut events,
    );
    run_seconds(&mut state, 300);
    assert_eq!(state.weapons.reserves(boat), (4, 0));
    let down = |s: &mut SimState, store: Store, i: u8, to: Store| {
        move_torpedo(s, boat, place(store, i), place(to, 0)).unwrap();
    };
    down(&mut state, Store::ForeExternal, 0, Store::ForeReserve);
    down(&mut state, Store::ForeExternal, 1, Store::ForeReserve);
    down(&mut state, Store::AftExternal, 0, Store::AftReserve);
    assert_eq!(state.weapons.stores(boat).transfers.len(), 3);
    // One transfer time: one from each end; two: the second bow one.
    run_seconds(&mut state, 400);
    assert_eq!(state.weapons.reserves(boat), (5, 1));
    run_seconds(&mut state, 400);
    assert_eq!(state.weapons.reserves(boat), (6, 1));
    assert!(state.weapons.stores(boat).transfers.is_empty());
}

#[test]
fn deck_containers_refill_red_places() {
    use opensh_sim::weapons::{Store, move_torpedo};
    let fit = SubmarineFit {
        fore_external: vec![0],
        ..page_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    let mut events = Vec::new();
    // Auto loading empties the last (red) place.
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 130);
    assert_eq!(state.weapons.stores(boat).fore_reserve[5], None);
    move_torpedo(
        &mut state,
        boat,
        place(Store::ForeExternal, 0),
        place(Store::ForeReserve, 5),
    )
    .unwrap();
    run_seconds(&mut state, 410);
    assert_eq!(state.weapons.stores(boat).fore_reserve[5], Some(0));
}

/// Shuts every tube's door of the boat (the scenarios start with them open) and waits
/// until they are shut.
fn shut_doors(state: &mut SimState, boat: UnitId) {
    use opensh_sim::weapons::{DOOR_SECONDS, WeaponsCommand};
    let n = state.weapons.tubes(boat).len() as u8;
    let orders: Vec<Order> = (0..n)
        .map(|tube| page_order(boat, WeaponsCommand::TubeDoor { tube, open: false }))
        .collect();
    let mut events = Vec::new();
    step(state, &orders, &mut events);
    run_seconds(state, DOOR_SECONDS as u32 + 1);
    assert!(state.weapons.doors(boat).iter().all(|&d| d == 0.0));
}

/// The ticks (from now) of the step that fired a torpedo from `tube`, stepping up to
/// `max_ticks`.
fn ticks_until_fired(state: &mut SimState, tube: u8, max_ticks: u32) -> Option<u32> {
    let mut events = Vec::new();
    for k in 1..=max_ticks {
        events.clear();
        step(state, &[], &mut events);
        if events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoFired { tube: t, .. } if t == tube))
        {
            return Some(k);
        }
    }
    None
}

#[test]
fn tube_doors_open_on_order_and_shut_for_good_after_a_shot() {
    // The observer, 2026-12-13: only a loaded tube opens; after a shot the door shuts by
    // itself and the empty tube stays shut until it is reloaded.
    use opensh_sim::weapons::{DOOR_SECONDS, EJECT_SECONDS, WeaponsCommand};
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    shut_doors(&mut state, boat);
    let door = |s: &SimState, t: usize| s.weapons.tubes(boat)[t].door;
    let mut events = Vec::new();
    // `Q`: open in the data's 5 s, the view and the snapshot agree.
    let open = |t: u8, open: bool| page_order(boat, WeaponsCommand::TubeDoor { tube: t, open });
    step(&mut state, &[open(1, true)], &mut events);
    assert!(state.weapons.tubes(boat)[1].door_open);
    run_seconds(&mut state, (DOOR_SECONDS / 2.0) as u32);
    let half = door(&state, 1);
    assert!((0.4..0.6).contains(&half), "{half}");
    run_seconds(&mut state, DOOR_SECONDS as u32);
    assert_eq!(door(&state, 1), 1.0);
    assert_eq!(
        opensh_sim::Snapshot::capture(&state)
            .unit(boat)
            .unwrap()
            .tube_doors[1],
        1.0
    );
    // `W`: shut again.
    step(&mut state, &[open(1, false)], &mut events);
    run_seconds(&mut state, DOOR_SECONDS as u32 + 1);
    assert_eq!(door(&state, 1), 0.0);
    // Opened in advance and fired: the torpedo leaves in the same step, the door is held
    // open while it leaves, then shuts by itself, and the empty tube does not open again.
    step(
        &mut state,
        &[
            page_order(boat, WeaponsCommand::AutoLoading(false)),
            open(2, true),
        ],
        &mut events,
    );
    run_seconds(&mut state, DOOR_SECONDS as u32 + 1);
    events.clear();
    step(&mut state, &[fire(boat, 2, 0.0, 4.0, 0)], &mut events);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::TorpedoFired { tube: 2, .. })),
        "an open tube fires at once"
    );
    assert!(!state.weapons.tubes(boat)[2].door_open, "ordered shut");
    run_seconds(&mut state, 1);
    assert_eq!(door(&state, 2), 1.0, "held open while the torpedo leaves");
    run_seconds(&mut state, (EJECT_SECONDS + DOOR_SECONDS) as u32);
    assert_eq!(door(&state, 2), 0.0, "shut after the shot");
    step(&mut state, &[open(2, true)], &mut events);
    run_seconds(&mut state, 2);
    assert!(!state.weapons.tubes(boat)[2].door_open, "empty: stays shut");
    assert_eq!(door(&state, 2), 0.0);
}

#[test]
fn the_door_stays_open_for_the_fits_eject_time() {
    // A set's `eject_time` (here 3 s instead of the stock 1.2 s) holds the door open.
    use opensh_sim::weapons::{DOOR_SECONDS, WeaponsCommand};
    let fit = SubmarineFit {
        eject_seconds: 3.0,
        ..page_fit()
    };
    let (mut state, boat, _) = scenario_with(fit, None);
    let door = |s: &SimState| s.weapons.tubes(boat)[2].door;
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            page_order(boat, WeaponsCommand::AutoLoading(false)),
            page_order(
                boat,
                WeaponsCommand::TubeDoor {
                    tube: 2,
                    open: true,
                },
            ),
        ],
        &mut events,
    );
    run_seconds(&mut state, DOOR_SECONDS as u32 + 1);
    step(&mut state, &[fire(boat, 2, 0.0, 4.0, 0)], &mut events);
    run_seconds(&mut state, 2);
    assert_eq!(door(&state), 1.0, "held open past the stock 1.2 s");
    run_seconds(&mut state, 2);
    assert!(door(&state) < 1.0, "shutting after 3 s");
}

#[test]
fn a_shot_from_a_shut_tube_opens_it_fires_then_shuts_it_and_the_reload_waits() {
    use opensh_sim::weapons::{DOOR_SECONDS, EJECT_SECONDS, WeaponsCommand};
    let (mut state, boat, _) = scenario_with(page_fit(), None);
    shut_doors(&mut state, boat);
    let tube = |s: &SimState| s.weapons.tubes(boat)[0].clone();
    let mut events = Vec::new();
    // Fire key on a shut tube: no torpedo yet, no refusal; the door opens and the shot waits.
    step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
    assert!(
        !events.iter().any(|e| matches!(
            e.kind,
            SimEventKind::TorpedoFired { .. } | SimEventKind::OrderRefused { .. }
        )),
        "{events:?}"
    );
    let t = tube(&state);
    assert!(t.door_open && t.shot_waiting && t.loaded.is_some(), "{t:?}");
    let snap = Snapshot::capture(&state);
    assert_eq!(snap.unit(boat).unwrap().tube_doors[0], t.door as f32);
    // It leaves when the door is fully open: the data's door time from shut.
    let k = ticks_until_fired(&mut state, 0, 200).expect("fired");
    let waited = f64::from(k + 1) / 20.0;
    assert!((waited - DOOR_SECONDS).abs() <= 0.051, "{waited}");
    let t = tube(&state);
    assert!(
        t.loaded.is_none() && !t.shot_waiting && !t.door_open,
        "{t:?}"
    );
    assert_eq!(t.door, 1.0);
    // The reload (auto-loading) waits while the door is held open and shuts.
    let full = t.reload_seconds;
    run_seconds(&mut state, 3);
    let t = tube(&state);
    assert!(t.door > 0.0 && t.door < 1.0, "shutting: {}", t.door);
    assert_eq!(t.reload_seconds, full, "no work with the door open");
    assert_eq!(
        Snapshot::capture(&state).unit(boat).unwrap().tube_doors[0],
        t.door as f32
    );
    run_seconds(&mut state, (EJECT_SECONDS + DOOR_SECONDS) as u32);
    let t = tube(&state);
    assert_eq!(t.door, 0.0);
    assert!(t.reload_seconds < full, "the room works once shut");
    // While reloading the tube cannot be opened.
    step(
        &mut state,
        &[page_order(
            boat,
            WeaponsCommand::TubeDoor {
                tube: 0,
                open: true,
            },
        )],
        &mut events,
    );
    assert!(!tube(&state).door_open);
    // `W` while a shot waits drops it.
    step(&mut state, &[fire(boat, 1, 0.0, 4.0, 0)], &mut events);
    assert!(state.weapons.tubes(boat)[1].shot_waiting);
    step(
        &mut state,
        &[page_order(
            boat,
            WeaponsCommand::TubeDoor {
                tube: 1,
                open: false,
            },
        )],
        &mut events,
    );
    assert_eq!(ticks_until_fired(&mut state, 1, 200), None);
    assert!(state.weapons.tubes(boat)[1].loaded.is_some());
}

#[test]
fn below_the_launch_depth_shots_and_door_orders_are_refused() {
    // The observer, 2026-12-13, screenshot: the weapons officer's too-deep refusal below
    // the boat's `TorpLaunchMaxDepth` (keel depth): II 16 m, XXI 50 m.
    use opensh_sim::crew::CrewRefusal;
    use opensh_sim::weapons::WeaponsCommand;
    for limit in [16.0, 50.0] {
        for (keel, refused) in [(limit - 0.5, false), (limit + 0.5, true)] {
            let (mut state, boat, _) = scenario_with(page_fit(), None);
            shut_doors(&mut state, boat);
            let class = state.units[boat.index()].class.0 as usize;
            let ClassParams::Submarine(sub) = &mut state.classes[class].params else {
                unreachable!()
            };
            sub.depths.torpedo_launch = limit;
            let reference = sub.depths.reference_depth(keel);
            state.bodies[boat.index()].position.y = -reference;
            let refusals = |events: &[SimEvent]| {
                events
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind,
                            SimEventKind::OrderRefused {
                                reason: CrewRefusal::TooDeepToLaunch,
                                ..
                            }
                        )
                    })
                    .count()
            };
            let mut events = Vec::new();
            let door = page_order(
                boat,
                WeaponsCommand::TubeDoor {
                    tube: 1,
                    open: true,
                },
            );
            step(&mut state, &[door], &mut events);
            assert_eq!(
                refusals(&events),
                usize::from(refused),
                "{limit} m, door at {keel}"
            );
            assert_eq!(state.weapons.tubes(boat)[1].door_open, !refused);
            events.clear();
            step(&mut state, &[fire(boat, 0, 0.0, 4.0, 0)], &mut events);
            // Accepted: the shut tube's door opens and the shot waits for it.
            let accepted = state.weapons.tubes(boat)[0].shot_waiting;
            assert_eq!(accepted, !refused, "{limit} m, shot at {keel}");
            assert_eq!(refusals(&events), usize::from(refused));
            // The running depth is a setting of its own: unaffected.
        }
    }
}

#[test]
fn a_refit_gives_a_boat_the_tubes_of_another_fit() {
    let (mut state, boat, _) = scenario(None);
    assert_eq!(state.weapons.tubes(boat).len(), 5);
    let later = SubmarineFit {
        fore_tubes: 4,
        aft_tubes: 0,
        tubes: vec![Some(0); 4],
        ..fit()
    };
    state.weapons.refit(boat, &later);
    assert_eq!(state.weapons.tubes(boat).len(), 4);
}

/// Fires the stern tube `shots` times, waiting for each reload; returns the stern reserve
/// after every shot and whether the tube was loaded again before the next one.
fn stern_shots(unlimited: bool, shots: usize) -> Vec<(usize, bool)> {
    let (mut state, boat, _) = scenario(None);
    state.realism.realistic_reload = false;
    state.weapons.unlimited_torpedoes = unlimited;
    let mut out = Vec::new();
    for _ in 0..shots {
        let mut events = Vec::new();
        step(&mut state, &[fire(boat, 4, PI, 4.0, 0)], &mut events);
        let mut wait = Vec::new();
        // The door opens first on later shots: time for it, the shot and the reload.
        for _ in 0..(600.0 + 3.0 * DOOR_SHUT_AFTER_SHOT) as u32 * 20 + 20 {
            step(&mut state, &[], &mut wait);
        }
        let reload = state.weapons.tubes(boat)[4].loaded.is_some();
        out.push((state.weapons.reserves(boat).1, reload));
    }
    out
}

#[test]
fn unlimited_torpedoes_never_run_out_of_reloads() {
    // The stern room holds one spare: with the limit it reloads once, then stays empty.
    assert_eq!(
        stern_shots(false, 3),
        vec![(0, true), (0, false), (0, false)]
    );
    // Endless: every shot is reloaded in the usual time and the stock stays.
    assert_eq!(stern_shots(true, 3), vec![(1, true); 3]);
}
