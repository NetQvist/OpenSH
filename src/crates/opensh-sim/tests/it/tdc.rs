//! TDC: target data, locks, dead reckoning, firing solutions and salvos in the full
//! simulation (synthetic scenarios, no original data).

use std::f64::consts::{FRAC_PI_2, PI};

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::tdc::{TdcCommand, solve};
use opensh_sim::weapons::{Guidance, KNOT, SalvoPreset, SubmarineFit, TorpedoParams};
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

fn torpedo_class() -> UnitClass {
    UnitClass {
        name: "G7e_TII".into(),
        model: "torpedo.dat".into(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 5000.0)],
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
        salvos: vec![SalvoPreset::new(&[0, 2, 1, 3]), SalvoPreset::new(&[0, 3])],
        slots: Default::default(),
    }
}

/// The player's surfaced boat at the origin heading north (at `boat_speed` m/s), and a
/// merchant at `position` on `heading` holding `speed` m/s.
fn scenario(
    boat_speed: f64,
    position: DVec3,
    heading: f64,
    speed: f64,
) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(9);
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    let boat_class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: String::new(),
        params: ClassParams::Submarine(sub),
    });
    state.weapons.register_fit("TestBoat", fit());
    let ship_class = state.add_class(UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body {
            speed: boat_speed,
            ..Body::default()
        },
    );
    // The tubes open: shots leave at once (the doors' own test shuts them).
    state.weapons.open_doors_at_once(boat);
    let ship = state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        ship_class,
        false,
        Body {
            position,
            heading,
            speed,
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            Order {
                unit: ship,
                command: Command::Speed(speed),
            },
            Order {
                unit: ship,
                command: Command::Course(heading),
            },
            Order {
                unit: boat,
                command: Command::Speed(boat_speed),
            },
            Order {
                unit: boat,
                command: Command::Course(0.0),
            },
        ],
        &mut events,
    );
    (state, boat, ship)
}

fn tdc(unit: UnitId, c: TdcCommand) -> Order {
    Order {
        unit,
        command: Command::Tdc(c),
    }
}

/// True bearing, range, AOB and speed of `target` from `boat`.
fn truth(state: &SimState, boat: UnitId, target: UnitId) -> (f64, f64, f64, f64) {
    let own = state.bodies[boat.index()];
    let t = state.bodies[target.index()];
    let rel = solve::plane(t.position) - solve::plane(own.position);
    let bearing = solve::compass(rel);
    let aob = opensh_core::angle::wrap_pi(bearing + PI - t.heading);
    (bearing, rel.length(), aob, t.speed)
}

/// The TDC orders that enter the true target data.
fn enter_truth(state: &SimState, boat: UnitId, target: UnitId) -> Vec<Order> {
    let (bearing, range, aob, speed) = truth(state, boat, target);
    vec![
        tdc(boat, TdcCommand::Bearing(bearing)),
        tdc(boat, TdcCommand::Range(range)),
        tdc(boat, TdcCommand::AngleOnBow(aob)),
        tdc(boat, TdcCommand::TargetSpeed(speed)),
    ]
}

/// Steps until a torpedo event ends the run (or `seconds`); returns the events.
fn run(state: &mut SimState, first: &[Order], seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    step(state, first, &mut events);
    for _ in 0..(seconds * 20.0) as u64 {
        if events.iter().any(|e| {
            matches!(
                e.kind,
                SimEventKind::TorpedoHit { .. }
                    | SimEventKind::TorpedoRanOut { .. }
                    | SimEventKind::TorpedoDud { .. }
            )
        }) {
            break;
        }
        step(state, &[], &mut events);
    }
    events
}

fn hit(events: &[SimEvent], target: UnitId) -> bool {
    events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { target: t, .. } if t == target))
}

fn fired(events: &[SimEvent]) -> Vec<UnitId> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .collect()
}

#[test]
fn manual_data_hits_a_crossing_ship() {
    // Merchant 1.6 km off the starboard bow steaming west at 8 kn.
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    let mut orders = enter_truth(&state, boat, ship);
    orders.push(tdc(boat, TdcCommand::Fire));
    let events = run(&mut state, &orders, 300.0);
    assert_eq!(fired(&events).len(), 1);
    assert!(hit(&events, ship), "{events:#?}");
}

#[test]
fn stern_tube_hits_a_ship_astern() {
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(-700.0, 0.0, 1000.0), FRAC_PI_2, 7.0 * KNOT);
    let mut orders = enter_truth(&state, boat, ship);
    orders.push(tdc(boat, TdcCommand::Tube(4)));
    orders.push(tdc(boat, TdcCommand::Fire));
    let events = run(&mut state, &orders, 300.0);
    assert!(hit(&events, ship), "{events:#?}");
}

#[test]
fn moving_boat_dead_reckons_and_still_hits() {
    // Data entered once, then 60 s of own and target motion before firing.
    let (mut state, boat, ship) = scenario(
        4.0 * KNOT,
        DVec3::new(1500.0, 0.0, -2500.0),
        1.5 * PI,
        7.0 * KNOT,
    );
    let orders = enter_truth(&state, boat, ship);
    let mut events = Vec::new();
    step(&mut state, &orders, &mut events);
    for _ in 0..60 * 20 {
        step(&mut state, &[], &mut events);
    }
    let view = Snapshot::capture(&state).player.unwrap().tdc.unwrap();
    let (_, range, _, _) = truth(&state, boat, ship);
    assert!(
        (view.tdc.range - range).abs() < 5.0,
        "{} vs {range}",
        view.tdc.range
    );
    // The optic input is on, so the bearing stays where it was entered: aim again.
    let (bearing, _, aob, _) = truth(&state, boat, ship);
    let events = run(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(bearing)),
            tdc(boat, TdcCommand::Fire),
        ],
        300.0,
    );
    let after = Snapshot::capture(&state).player.unwrap().tdc.unwrap();
    assert!((opensh_core::angle::wrap_pi(after.aob - aob)).abs() < 0.02);
    assert!(hit(&events, ship), "{events:#?}");
}

#[test]
fn lock_alone_gives_the_bearing_only_and_misses() {
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    let mut events = Vec::new();
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Lock(Some(ship)))],
        &mut events,
    );
    let t = *state.tdc.get(boat).unwrap();
    let (bearing, _, _, _) = truth(&state, boat, ship);
    assert_eq!(t.lock, Some(ship));
    assert!((t.bearing - bearing).abs() < 1e-9);
    assert_eq!((t.range, t.target_speed), (0.0, 0.0));
    let events = run(&mut state, &[tdc(boat, TdcCommand::Fire)], 300.0);
    assert!(!hit(&events, ship), "{events:#?}");
}

#[test]
fn estimate_gives_the_target_data_and_hits() {
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    let mut events = Vec::new();
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    assert!(state.sensors.holds(boat, ship), "contact held");
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Lock(Some(ship))),
            tdc(boat, TdcCommand::Estimate(ship)),
        ],
        &mut events,
    );
    let view = Snapshot::capture(&state).player.unwrap().tdc.unwrap();
    let (bearing, range, aob, speed) = truth(&state, boat, ship);
    assert_eq!(view.tdc.lock, Some(ship));
    assert!((view.tdc.bearing - bearing).abs() < 1e-9);
    // Taken at the order, dead-reckoned over the tick.
    assert!(
        (view.tdc.range - range).abs() < 0.05,
        "{} {range}",
        view.tdc.range
    );
    assert!((view.aob - aob).abs() < 1e-6);
    assert!((view.tdc.target_speed - speed).abs() < 1e-6);
    assert!(view.solution.is_some_and(|s| s.gyro_ok && s.range_ok));
    let events = run(&mut state, &[tdc(boat, TdcCommand::Fire)], 300.0);
    assert!(hit(&events, ship), "{events:#?}");
}

#[test]
fn lock_takes_a_ship_in_plain_sight_not_one_past_the_horizon() {
    // Not yet reported by the watch, but in plain sight: locked at once.
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    let mut events = Vec::new();
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Lock(Some(ship)))],
        &mut events,
    );
    assert!(!state.sensors.holds(boat, ship), "not reported yet");
    assert_eq!(state.tdc.get(boat).unwrap().lock, Some(ship));
    let snap = Snapshot::capture(&state);
    assert!(
        snap.player
            .unwrap()
            .sighted
            .iter()
            .any(|c| c.target == ship)
    );
    // Far past the horizon: refused, and listed nowhere.
    let (mut state, boat, ship) = scenario(0.0, DVec3::new(0.0, 0.0, -60_000.0), 0.0, 0.0);
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Lock(Some(ship)))],
        &mut events,
    );
    assert_eq!(state.tdc.get(boat).unwrap().lock, None);
    assert!(Snapshot::capture(&state).player.unwrap().sighted.is_empty());
}

#[test]
fn manual_targeting_lock_gives_the_bearing_only() {
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    state.tdc.config.manual_targeting = true;
    let mut events = Vec::new();
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Lock(Some(ship)))],
        &mut events,
    );
    let t = *state.tdc.get(boat).unwrap();
    let (bearing, _, _, _) = truth(&state, boat, ship);
    assert!((t.bearing - bearing).abs() < 1e-9);
    assert_eq!((t.range, t.target_speed), (0.0, 0.0));
    // The crew's estimate is not available: the player measures.
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Estimate(ship))],
        &mut events,
    );
    let t = *state.tdc.get(boat).unwrap();
    assert_eq!((t.range, t.target_speed), (0.0, 0.0));
}

/// With the packs' range steps the weapons
/// officer's range is rounded (here 100 m up to 2 km); stock keeps it exact.
#[test]
fn the_estimate_range_is_rounded_by_the_data_sets_steps() {
    let (mut state, boat, ship) =
        scenario(0.0, DVec3::new(900.0, 0.0, -1300.0), 1.5 * PI, 8.0 * KNOT);
    state.tuning.estimate_range = opensh_sim::tuning::RangeRounding {
        steps: vec![(2_000.0, 100.0)],
        beyond: 500.0,
    };
    let mut events = Vec::new();
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Lock(Some(ship))),
            tdc(boat, TdcCommand::Estimate(ship)),
        ],
        &mut events,
    );
    let t = *state.tdc.get(boat).unwrap();
    let (_, range, _, _) = truth(&state, boat, ship);
    assert!((range - t.range).abs() <= 51.0, "{} {range}", t.range);
    // Dead-reckoned over the order's tick (a fraction of a metre) from a multiple of 100.
    let off = t.range - (t.range / 100.0).round() * 100.0;
    assert!(off.abs() < 0.5, "{}", t.range);
}

#[test]
fn point_and_shoot_without_target_speed() {
    let (mut state, boat, _) = scenario(0.0, DVec3::new(0.0, 0.0, -20_000.0), 0.0, 0.0);
    let bearing = 20f64.to_radians();
    let events = run(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(bearing)),
            tdc(boat, TdcCommand::Fire),
        ],
        1.0,
    );
    let t = fired(&events)[0];
    let r = state.weapons.run(t).unwrap();
    assert!((r.course - bearing).abs() < 1e-12, "{}", r.course);
}

/// The salvo switch takes the boat's first preset; the attack plot then draws one track
/// per salvo tube, fanned over the spread (the original's attack map: a fan of four tracks
/// 5° apart, observed by an agent playing the original stock game, 2026-12-13).
#[test]
fn the_salvo_switch_takes_the_first_preset_and_the_plot_fans() {
    let (mut state, boat, _) = scenario(0.0, DVec3::new(0.0, 0.0, -20_000.0), 0.0, 0.0);
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(0.0)),
            tdc(boat, TdcCommand::Range(1500.0)),
            tdc(boat, TdcCommand::Spread(12f64.to_radians())),
            tdc(boat, TdcCommand::Salvo(true)),
        ],
        &mut events,
    );
    let view = opensh_sim::tdc::view(&state, boat).unwrap();
    assert_eq!(view.tdc.salvo_tubes, 0b1111, "first preset: I, III, II, IV");
    assert_eq!(view.salvo_preset(), Some(1));
    let plot = opensh_sim::tdc::plot::attack_plot(&state, boat).unwrap();
    let fan: Vec<(u8, i64)> = plot
        .shots
        .iter()
        .map(|s| (s.tube, s.offset.to_degrees().round() as i64))
        .collect();
    assert_eq!(fan, [(0, -6), (1, -2), (2, 2), (3, 6)]);
    assert!(plot.shots.iter().all(|s| s.path.len() > 1));
    // Back to single: one track.
    step(
        &mut state,
        &[tdc(boat, TdcCommand::Salvo(false))],
        &mut events,
    );
    let plot = opensh_sim::tdc::plot::attack_plot(&state, boat).unwrap();
    assert_eq!(plot.shots.len(), 1);
}

#[test]
fn salvo_fires_at_the_interval_and_fans_over_the_spread() {
    let (mut state, boat, _) = scenario(0.0, DVec3::new(0.0, 0.0, -20_000.0), 0.0, 0.0);
    let mut events = Vec::new();
    let start = state.tick.0;
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(0.0)),
            tdc(boat, TdcCommand::Salvo(true)),
            tdc(boat, TdcCommand::SalvoTubes(0b0111)),
            tdc(boat, TdcCommand::Spread(10f64.to_radians())),
            tdc(boat, TdcCommand::Depth(6.0)),
            tdc(boat, TdcCommand::Fire),
        ],
        &mut events,
    );
    assert_eq!(fired(&events).len(), 1, "first torpedo at once");
    assert_eq!(state.tdc.salvo_pending(boat), 2);
    // A fire order during the salvo is refused.
    step(&mut state, &[tdc(boat, TdcCommand::Fire)], &mut events);
    for _ in 0..8 * 20 {
        step(&mut state, &[], &mut events);
    }
    assert_eq!(state.tdc.salvo_pending(boat), 0);
    let shots: Vec<(u64, u8, UnitId)> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, tube, .. } => {
                Some((e.tick.0 - start, tube, torpedo))
            }
            _ => None,
        })
        .collect();
    let interval = (opensh_sim::tdc::SALVO_INTERVAL * 20.0) as u64;
    assert_eq!(
        shots.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(),
        vec![(0, 0), (interval, 1), (2 * interval, 2)]
    );
    for (&(_, _, t), want) in shots.iter().zip([-5.0, 0.0, 5.0]) {
        let r = state.weapons.run(t).unwrap();
        assert_eq!(r.depth, 6.0);
        let c = opensh_core::angle::wrap_pi(r.course).to_degrees();
        assert!((c - want).abs() < 1e-9, "{c} vs {want}");
    }
    // The tubes are empty now: a second salvo fires nothing.
    let again = run(&mut state, &[tdc(boat, TdcCommand::Fire)], 0.1);
    assert!(fired(&again).is_empty());
}

/// Each torpedo room fires on its own, so a stern
/// shot goes while a bow salvo is still running, but a second bow order is refused.
#[test]
fn bow_and_stern_rooms_fire_independently() {
    let (mut state, boat, _) = scenario(0.0, DVec3::new(0.0, 0.0, -20_000.0), 0.0, 0.0);
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Salvo(true)),
            tdc(boat, TdcCommand::SalvoTubes(0b0011)),
            tdc(boat, TdcCommand::Fire),
        ],
        &mut events,
    );
    assert_eq!(state.tdc.salvo_pending(boat), 1);
    events.clear();
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Fire),
            tdc(boat, TdcCommand::Salvo(false)),
            tdc(boat, TdcCommand::Tube(4)),
            tdc(boat, TdcCommand::Fire),
        ],
        &mut events,
    );
    let tubes: Vec<u8> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoFired { tube, .. } => Some(tube),
            _ => None,
        })
        .collect();
    assert_eq!(
        tubes,
        vec![4],
        "the stern fires at once; the bow order is refused"
    );
    assert_eq!(state.tdc.salvo_pending(boat), 1);
}

/// Shuts the doors of the first `n` tubes and waits until they are.
fn shut_doors(state: &mut SimState, boat: UnitId, n: u8) {
    use opensh_sim::weapons::{DOOR_SECONDS, WeaponsCommand};
    let mut events = Vec::new();
    let shut: Vec<Order> = (0..n)
        .map(|tube| Order {
            unit: boat,
            command: Command::Weapons(WeaponsCommand::TubeDoor { tube, open: false }),
        })
        .collect();
    step(state, &shut, &mut events);
    for _ in 0..(DOOR_SECONDS as u32 + 1) * 20 {
        step(state, &[], &mut events);
    }
    let doors = state.weapons.doors(boat);
    assert!(doors[..usize::from(n)].iter().all(|&d| d == 0.0));
}

/// Each torpedo of a salvo from shut tubes is aimed as it leaves, seconds after the order:
/// at the target it was ordered at, whether the TDC is locked on her, dead-reckons her or
/// holds the entered data, and wherever it is turned while the shots wait.
#[test]
fn waiting_shots_are_aimed_at_their_target_as_they_leave() {
    let auto = || vec![];
    let cases: [(&str, bool, Vec<TdcCommand>, Vec<TdcCommand>); 5] = [
        ("dead-reckoned", false, auto(), auto()),
        ("locked", true, auto(), auto()),
        (
            "by hand",
            false,
            vec![TdcCommand::ManualInput(true)],
            auto(),
        ),
        ("turned", false, auto(), vec![TdcCommand::Bearing(3.0)]),
        ("cleared", true, auto(), vec![TdcCommand::Reset]),
    ];
    for (case, lock, before, after) in cases {
        // Steaming west across the bow at 8 kn.
        let at = DVec3::new(700.0, 0.0, -1500.0);
        let (mut state, boat, ship) = scenario(0.0, at, 1.5 * PI, 8.0 * KNOT);
        shut_doors(&mut state, boat, 3);
        let steady = truth(&state, boat, ship).3;
        let tubes: Vec<_> = (0..3)
            .map(|t| opensh_sim::tdc::launch(&state, boat, t, 0).unwrap())
            .collect();
        let order = |c: &TdcCommand| tdc(boat, *c);
        let mut orders: Vec<Order> = before.iter().map(order).collect();
        orders.extend(enter_truth(&state, boat, ship));
        orders.extend([
            tdc(boat, TdcCommand::Lock(lock.then_some(ship))),
            tdc(boat, TdcCommand::Salvo(true)),
            tdc(boat, TdcCommand::SalvoTubes(0b0111)),
            tdc(boat, TdcCommand::Fire),
        ]);
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let mut orders: Vec<Order> = after.iter().map(order).collect();
        let mut shots = 0;
        for _ in 0..14 * 20 {
            events.clear();
            step(&mut state, &orders, &mut events);
            orders.clear();
            for e in &events {
                let SimEventKind::TorpedoFired { torpedo, tube, .. } = e.kind else {
                    continue;
                };
                shots += 1;
                let (bearing, range, aob, target_speed) = truth(&state, boat, ship);
                assert!((target_speed - steady).abs() < 0.05, "she keeps her speed");
                let mut now = opensh_sim::tdc::Tdc {
                    bearing,
                    range,
                    target_speed,
                    ..Default::default()
                };
                now.set_aob(aob);
                let body = &state.bodies[boat.index()];
                let want = now.solve(body, &tubes[usize::from(tube)]).unwrap().course;
                let course = state.weapons.run(torpedo).unwrap().course;
                let off = opensh_core::angle::wrap_pi(course - want).to_degrees();
                assert!(off.abs() < 0.2, "{case}, tube {tube}: {off} deg off");
            }
        }
        assert_eq!(shots, 3, "{case}");
    }
}

/// The observer, 2026-12-13: a salvo from shut tubes opens their doors together, fires the
/// first once they are open and the others at the salvo interval; each door then shuts.
#[test]
fn a_salvo_from_shut_tubes_waits_for_the_doors_then_fires_at_the_interval() {
    use opensh_sim::weapons::{DOOR_SECONDS, EJECT_SECONDS};
    let (mut state, boat, _) = scenario(0.0, DVec3::new(0.0, 0.0, -20_000.0), 0.0, 0.0);
    shut_doors(&mut state, boat, 3);
    let mut events = Vec::new();
    let start = state.tick.0;
    step(
        &mut state,
        &[
            tdc(boat, TdcCommand::Bearing(0.0)),
            tdc(boat, TdcCommand::Salvo(true)),
            tdc(boat, TdcCommand::SalvoTubes(0b0111)),
            tdc(boat, TdcCommand::Fire),
        ],
        &mut events,
    );
    assert!(fired(&events).is_empty(), "nothing leaves a shut tube");
    let view = state.weapons.tubes(boat);
    assert!(
        view[..3].iter().all(|t| t.door_open && t.door > 0.0),
        "opening together"
    );
    for _ in 0..12 * 20 {
        step(&mut state, &[], &mut events);
    }
    let shots: Vec<(u64, u8)> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoFired { tube, .. } => Some((e.tick.0 - start, tube)),
            _ => None,
        })
        .collect();
    let door = (DOOR_SECONDS * 20.0) as u64;
    let interval = (opensh_sim::tdc::SALVO_INTERVAL * 20.0) as u64;
    assert_eq!(
        shots,
        vec![(door, 0), (door + interval, 1), (door + 2 * interval, 2)]
    );
    // Every door shuts after its shot.
    for _ in 0..((EJECT_SECONDS + DOOR_SECONDS) as u64 + 1) * 20 {
        step(&mut state, &[], &mut events);
    }
    assert!(state.weapons.doors(boat)[..3].iter().all(|&d| d == 0.0));
}

#[test]
fn the_depth_dial_starts_at_the_carried_torpedoes_depth() {
    // A set whose torpedo class runs at 6 m by default starts the dial there; a boat
    // without torpedoes keeps the fallback.
    let mut state = SimState::new(9);
    let mut f = fit();
    f.kinds = vec![UnitClass {
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 5000.0)],
            default_depth: 6.0,
            ..TorpedoParams::default()
        }),
        ..torpedo_class()
    }];
    let boat_class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let bare_class = state.add_class(UnitClass {
        name: "Bare".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    state.weapons.register_fit("TestBoat", f);
    let spawn = |s: &mut SimState, class, name: &str| {
        s.spawn(
            name,
            UnitKind::Submarine,
            Side::Axis,
            class,
            false,
            Body::default(),
        )
    };
    let boat = spawn(&mut state, boat_class, "boat");
    let bare = spawn(&mut state, bare_class, "bare");
    assert_eq!(state.tdc.get(boat).unwrap().depth, 6.0);
    assert_eq!(
        state.tdc.get(bare).unwrap().depth,
        opensh_sim::tdc::DEFAULT_DEPTH
    );
}

#[test]
fn the_input_switch_holds_the_entered_data_in_manual_and_tracks_in_auto() {
    // Both boats moving: in manual the TDC's range stays what was entered; back on auto
    // it dead-reckons again with the optic input on.
    let (mut state, boat, ship) = scenario(
        4.0 * KNOT,
        DVec3::new(1500.0, 0.0, -2500.0),
        1.5 * PI,
        7.0 * KNOT,
    );
    let mut orders = vec![tdc(boat, TdcCommand::ManualInput(true))];
    orders.extend(enter_truth(&state, boat, ship));
    let mut events = Vec::new();
    step(&mut state, &orders, &mut events);
    let entered = Snapshot::capture(&state).player.unwrap().tdc.unwrap().tdc;
    assert!(!entered.auto_update && !entered.optic_input);
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    let held = Snapshot::capture(&state).player.unwrap().tdc.unwrap().tdc;
    assert_eq!(held.range, entered.range);
    assert_eq!(held.bearing, entered.bearing);
    step(
        &mut state,
        &[tdc(boat, TdcCommand::ManualInput(false))],
        &mut events,
    );
    for _ in 0..30 * 20 {
        step(&mut state, &[], &mut events);
    }
    let tracked = Snapshot::capture(&state).player.unwrap().tdc.unwrap().tdc;
    assert!(tracked.auto_update && tracked.optic_input);
    let (_, range, _, _) = truth(&state, boat, ship);
    assert!(
        (tracked.range - range).abs() < (held.range - range).abs(),
        "{} vs {range} (held {})",
        tracked.range,
        held.range
    );
}
