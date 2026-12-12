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
    state.realism.realistic_reload = true;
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
    let turn = PI * 100.0; // a 180° turn on the 100 m gyro circle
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
            opensh_sim::weapons::Program::Ladder { straight_run, leg, .. }
                if straight_run == 1000.0 && leg == 800.0
        ));
        let b = body_at(&mut state, t, 999.0);
        assert!(heading_deg(&b) < 1e-6 && b.position.x.abs() < 1e-6);
        // First rung: back along the track, one turn diameter to the chosen side.
        let b = body_at(&mut state, t, 1000.0 + turn + 400.0);
        assert!(
            (heading_deg(&b) - 180.0).abs() < 1e-6,
            "{}",
            heading_deg(&b)
        );
        assert!(
            (b.position.x - side * 200.0).abs() < 1.0,
            "{}",
            b.position.x
        );
        // The rung is 800 m long: the second turn starts 800 m after the first ends.
        let b = body_at(&mut state, t, 1000.0 + turn + 799.0);
        assert!((heading_deg(&b) - 180.0).abs() < 1e-6);
        // Second rung: forward again, another diameter further to the same side.
        let b = body_at(&mut state, t, 1000.0 + 2.0 * turn + 1200.0);
        assert!(heading_deg(&b) < 1e-6 || heading_deg(&b) > 360.0 - 1e-6);
        assert!(
            (b.position.x - side * 400.0).abs() < 1.0,
            "{}",
            b.position.x
        );
    }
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
        opensh_sim::weapons::Program::Ladder { straight_run, leg, starboard: true }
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
    let first = 135f64.to_radians() * 100.0; // turn from north onto 135°
    let second = 90f64.to_radians() * 100.0; // 135° → 45°
    let b1 = body_at(&mut state, t, 300.0 + first + 250.0);
    assert!(
        (heading_deg(&b1) - 135.0).abs() < 1e-6,
        "{}",
        heading_deg(&b1)
    );
    let b2 = body_at(&mut state, t, 300.0 + first + 500.0 + second + 250.0);
    assert!(
        (heading_deg(&b2) - 45.0).abs() < 1e-6,
        "{}",
        heading_deg(&b2)
    );
    let b3 = body_at(
        &mut state,
        t,
        300.0 + first + 2.0 * (500.0 + second) + 250.0,
    );
    assert!(
        (heading_deg(&b3) - 135.0).abs() < 1e-6,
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
fn under_keel_explosion_is_three_warheads() {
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
        |k| matches!(k, SimEventKind::Explosion { strength, .. } if (*strength - 6000.0).abs() < 1e-9)
    ));
}

/// Fires `n` torpedoes, one per fresh scenario (seed `seed0 + i`), with the dated failures
/// of `date` on; counts (hits, duds, prematures, misses).
fn failure_counts(date: u32, pistol: opensh_sim::tdc::Pistol, depth: f64, n: u64) -> [u32; 4] {
    let mut counts = [0; 4];
    for i in 0..n {
        let (mut state, boat, _) =
            scenario(Some((DVec3::new(0.0, 0.0, -800.0), PI / 2.0, MERCHANT)));
        state.seed = 1000 + i;
        state.realism.dud_torpedoes = true;
        state.weapons.config.date = Some(date);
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
fn dated_failures_follow_the_period_and_the_switch() {
    use opensh_sim::tdc::Pistol;
    // 1939, impact pistol: about 30 % duds (at right angles), no prematures.
    let c = failure_counts(19391015, Pistol::Impact, 4.0, 200);
    assert!((40..=80).contains(&c[1]) && c[2] == 0, "{c:?}");
    // 1939, magnetic pistol set under the keel: prematures (sea calm, mid latitude) and
    // failures to sense.
    let c = failure_counts(19391015, Pistol::Magnetic, 8.5, 200);
    assert!((40..=85).contains(&c[2]), "{c:?}");
    // 1943: few failures.
    let c = failure_counts(19430301, Pistol::Impact, 4.0, 200);
    assert!(c[1] <= 16, "{c:?}");
    // The switch off: none.
    let (mut state, boat, _) = scenario(Some((DVec3::new(0.0, 0.0, -800.0), PI / 2.0, MERCHANT)));
    state.realism.dud_torpedoes = false;
    state.weapons.config.date = Some(19391015);
    state.weapons.config.dud_chance = 0.0;
    let events = pistol_shot(&mut state, boat, Pistol::Impact, 4.0);
    assert!(has(&events, |k| matches!(
        k,
        SimEventKind::TorpedoHit { .. }
    )));
}

#[test]
fn electric_torpedoes_ran_deep_until_1942() {
    let electric = class_with("G7e_TII", Guidance::Straight, &[(30.0, 5000.0)]);
    let mut electric = electric;
    if let ClassParams::Torpedo(p) = &mut electric.params {
        p.propulsion = opensh_sim::weapons::Propulsion::Electric;
    }
    for (date, want) in [(19410601, 5.8), (19420601, 4.0)] {
        let (mut state, boat, _) = scenario_with(fit_of(electric.clone()), None);
        state.realism.dud_torpedoes = true;
        state.weapons.config.date = Some(date);
        let t = launch(&mut state, boat, vec![], 0.0);
        let depth = state.weapons.run(t).unwrap().depth;
        assert!((depth - want).abs() < 1e-9, "{date}: {depth}");
    }
}

#[test]
fn steam_wakes_are_seen_electric_ones_are_not() {
    use opensh_sim::weapons::{Propulsion, wake};
    for (propulsion, seen) in [(Propulsion::Steam, true), (Propulsion::Electric, false)] {
        let mut class = torpedo_class();
        if let ClassParams::Torpedo(p) = &mut class.params {
            p.propulsion = propulsion;
        }
        let (mut state, boat, ship) = scenario_with(
            fit_of(class),
            Some((DVec3::new(0.0, 0.0, -1200.0), PI / 2.0, MERCHANT)),
        );
        launch(&mut state, boat, vec![], 0.0);
        let mut events = Vec::new();
        for _ in 0..20 {
            step(&mut state, &[], &mut events);
        }
        let s = wake::sighted_torpedoes(&state, ship.unwrap());
        assert_eq!(!s.is_empty(), seen, "{propulsion:?}: {s:?}");
        if seen {
            assert!(s[0].threat && s[0].time_to_closest > 0.0, "{s:?}");
            let comb = wake::comb_course(PI / 2.0, s[0].heading);
            assert!(
                (comb - PI / 2.0).abs() > 1.0,
                "turns onto the track: {comb}"
            );
        }
    }
}

#[test]
fn ships_comb_a_torpedo_wake_they_see() {
    use opensh_sim::weapons::{Propulsion, wake};
    let mut class = torpedo_class();
    if let ClassParams::Torpedo(p) = &mut class.params {
        p.propulsion = Propulsion::Steam;
    }
    let (mut state, boat, ship) = scenario_with(
        fit_of(class),
        Some((DVec3::new(0.0, 0.0, -1200.0), PI / 2.0, MERCHANT)),
    );
    let ship = ship.unwrap();
    launch(&mut state, boat, vec![], 0.0);
    let mut events = Vec::new();
    for _ in 0..20 {
        step(&mut state, &[], &mut events);
    }
    let seen = wake::sighted_torpedoes(&state, ship);
    assert!(seen.first().is_some_and(|w| w.threat), "{seen:?}");
    let comb = wake::comb_course(state.bodies[ship.index()].heading, seen[0].heading);
    // A helmsman holding its course turns to comb the track.
    state
        .ai
        .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
    let mut orders = Vec::new();
    opensh_sim::ai::update(&mut state, &mut orders, &mut events);
    assert!(
        orders.iter().any(|o| o.unit == ship
            && matches!(o.command, Command::Course(c) if (c - comb).abs() < 1e-9)),
        "{orders:?}"
    );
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

/// A stock-like medium boat: `load_time` 1.32 x 600 s.
fn medium_fit() -> SubmarineFit {
    SubmarineFit {
        fore_reload_seconds: 792.0,
        aft_reload_seconds: 792.0,
        ..fit()
    }
}

#[test]
fn quick_reload_is_two_minutes_per_tube_one_after_the_other() {
    // Observed in the original at the default realism (RealisticReload off): tubes fired
    // together were ready after about 2 and 4 minutes.
    let (a, b) = reload_times_of_two_tubes(false, medium_fit());
    assert!((a - 120.0).abs() < 1.0, "{a}");
    assert!((b - 240.0).abs() < 1.0, "{b}");
}

#[test]
fn realistic_reload_uses_the_long_data_time_serially() {
    let (a, b) = reload_times_of_two_tubes(true, medium_fit());
    assert!((a - 792.0).abs() < 1.0, "{a}");
    assert!((b - 1584.0).abs() < 1.0, "{b}");
}
