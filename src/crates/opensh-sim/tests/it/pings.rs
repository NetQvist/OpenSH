//! An enemy active sonar's pings, one by one (`PingHeard`), and the rate-limited
//! "Enemy is pinging us" report (`Pinged`) that comes with a heard ping: tied to the sonar's
//! own result (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the player hears" (A);
//! synthetic, no data: the stock `AI_Sonar`, `AcousticSet::ai_sonar`); the sonar detects
//! whether or not it pings. Decoys as sonar targets of their own. The boat's own manual
//! ping and echo sounding: their range error and that no enemy hears them (the extra
//! `ping_betrayal` aside); an escort's hydrophone beside a pattern of charges. The boat
//! hears one pinging ship at a time (two with the extra `two_pingers_heard`).

use glam::DVec3;

use crate::common::boat_class;
use opensh_sim::asw::{self, AswFit};
use opensh_sim::fidelity::Switch;
use opensh_sim::physics::{HullDims, KNOT, ShipParams};
use opensh_sim::sensors::acoustic::{
    AcousticSet, PING_RANGE_ERROR, PING_REPORT_INTERVAL, ping_interval,
};
use opensh_sim::sensors::library::DecoyType;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

/// The player's boat 1 km ahead of a stopped enemy ship fitted with an active sonar (`on`;
/// else none), her reference point `depth` m down (her keel 4.8 m deeper).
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
    let sonar = on.then(AcousticSet::ai_sonar);
    state.sensors.acoustic.set_sets(ship, None, sonar);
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
    // Her pinging state follows the pings heard.
    assert!(state.sensors.acoustic.sonar_active(ship));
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
fn no_pings_from_a_ship_without_a_sonar_or_a_friend() {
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

/// [`world`] with a second pinging ship 600 m from the boat; with the extra
/// `two_pingers_heard` set `two`. Runs until both sonars hold her.
fn two_ship_world(two: bool) -> (SimState, UnitId, [UnitId; 2]) {
    let (mut state, boat, first) = world(Side::Allies, true);
    if two {
        let mut f = state.fidelity.clone();
        f.set(Switch::TwoPingersHeard, true);
        state.set_fidelity(f);
    }
    let class = state.units[first.index()].class;
    let second = state.spawn(
        "ship 2",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body {
            position: DVec3::new(600.0, 0.0, -1000.0),
            ..Body::default()
        },
    );
    state
        .sensors
        .acoustic
        .set_sets(second, None, Some(AcousticSet::ai_sonar()));
    for _ in 0..180 {
        let a = &state.sensors.acoustic;
        if a.sonar_fix(first, boat).is_some() && a.sonar_fix(second, boat).is_some() {
            break;
        }
        run(&mut state, 1.0);
    }
    let a = &state.sensors.acoustic;
    assert!(a.sonar_fix(first, boat).is_some() && a.sonar_fix(second, boat).is_some());
    (state, boat, [first, second])
}

/// The ships whose pings the boat heard in `events`.
fn pingers(events: &[SimEvent], boat: UnitId) -> Vec<UnitId> {
    let mut by: Vec<UnitId> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::PingHeard { by, target, .. } if target == boat => Some(by),
            _ => None,
        })
        .collect();
    by.sort();
    by.dedup();
    by
}

#[test]
fn one_pinging_ship_is_heard_and_two_with_the_extra() {
    // Two ships whose sonars hold the boat: one ping stream, two with `two_pingers_heard`.
    // Their sonars find her either way.
    for (two, heard) in [(false, 1), (true, 2)] {
        let (mut state, boat, ships) = two_ship_world(two);
        let events = run(&mut state, 60.0);
        let by = pingers(&events, boat);
        assert_eq!(by.len(), heard, "two {two}: {by:?}");
        let acoustic = &state.sensors.acoustic;
        let active: Vec<UnitId> = ships
            .into_iter()
            .filter(|&s| acoustic.sonar_active(s))
            .collect();
        assert_eq!(
            active, by,
            "two {two}: the pinging state follows the pings heard"
        );
        assert!(ships.iter().all(|&s| acoustic.sonar_fix(s, boat).is_some()));
    }
}

#[test]
fn a_ship_left_out_starts_her_pings_one_interval_after_she_is_heard() {
    // The ship left out keeps no countdown: when the heard ship falls silent (her sonar
    // gone), the other's first ping comes one interval later, not at once.
    let (mut state, boat, ships) = two_ship_world(false);
    let events = run(&mut state, 30.0);
    let heard = pingers(&events, boat);
    assert_eq!(heard.len(), 1);
    let other = *ships.iter().find(|&&s| s != heard[0]).unwrap();
    state.sensors.acoustic.set_sets(heard[0], None, None);
    let start = state.tick.seconds();
    let events = run(&mut state, 20.0);
    let first = times(
        &events,
        |k| matches!(k, SimEventKind::PingHeard { by, .. } if *by == other),
    );
    assert!(!first.is_empty(), "the other ship is heard");
    let range = (state.bodies[other.index()].position - state.bodies[boat.index()].position)
        .with_y(0.0)
        .length();
    let after = first[0] - start;
    assert!(
        after + 0.1 >= ping_interval(range, true),
        "first ping {after:.2} s after the switch, interval {:.2} s",
        ping_interval(range, true)
    );
    assert!(after <= ping_interval(range, false) + 0.2, "{after:.2} s");
    assert_eq!(pingers(&events, boat), [other]);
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

/// The player's boat 60 m down and stopped at the origin with a decoy launcher; two enemy
/// escorts (sonar and hydrophone) 800 m east and 900 m west of her and a third with a
/// hydrophone only 700 m south (seed `seed`).
fn decoy_world(seed: u64) -> (SimState, UnitId, [UnitId; 3]) {
    let mut state = SimState::new(seed);
    let b = state.add_class(boat_class());
    let e = state.add_class(asw::stand_in_escort_class());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -60.0, 0.0),
            ..Body::default()
        },
    );
    let mut escort = |x: f64, z: f64| {
        state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            e,
            false,
            Body {
                position: DVec3::new(x, 0.0, z),
                ..Body::default()
            },
        )
    };
    let escorts = [escort(800.0, 0.0), escort(-900.0, 0.0), escort(0.0, 700.0)];
    state
        .sensors
        .acoustic
        .set_sets(escorts[2], Some(AcousticSet::ai_hydrophone()), None);
    state.sensors.decoys.set_launcher(
        boat,
        Some(DecoyType {
            life: 900.0,
            ..DecoyType::stock_first()
        }),
    );
    (state, boat, escorts)
}

#[test]
fn one_decoy_draws_one_pinging_escort_of_two_and_never_a_hydrophone() {
    // A decoy is a sonar target of its own: each pinging escort holds it and the boat, and
    // the target choice (fewest other ships, then the nearer) puts one on each. It makes no
    // noise: the escort that only listens stays on the boat.
    for seed in 1..=4 {
        let (mut state, boat, [a, b, c]) = decoy_world(seed);
        for _ in 0..120 {
            run(&mut state, 1.0);
            let a_ = &state.sensors.acoustic;
            if a_.sonar_fix(a, boat).is_some() && a_.sonar_fix(b, boat).is_some() {
                break;
            }
        }
        let acoustic = &state.sensors.acoustic;
        assert!(
            acoustic.sonar_fix(a, boat).is_some() && acoustic.sonar_fix(b, boat).is_some(),
            "{seed}: both sonars hold her"
        );
        assert!(
            (acoustic.sonar_active(a) != acoustic.sonar_active(b)) && !acoustic.sonar_active(c),
            "{seed}: one of the two sonars is heard pinging her"
        );
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::LaunchDecoy,
            }],
            &mut Vec::new(),
        );
        assert_eq!(state.sensors.decoys.decoys().len(), 1, "{seed}");
        run(&mut state, 60.0);
        let acoustic = &state.sensors.acoustic;
        let decoy = state.sensors.decoys.decoys()[0].clone();
        let on_decoy = [a, b]
            .iter()
            .filter(|&&e| acoustic.sonar_follows_decoy(e, boat) == Some(decoy.id))
            .count();
        assert_eq!(on_decoy, 1, "{seed}: one escort of two on the decoy");
        for e in [a, b] {
            let fix = acoustic.sonar_fix(e, boat).expect("held");
            let on = if acoustic.sonar_follows_decoy(e, boat).is_some() {
                decoy.position
            } else {
                state.bodies[boat.index()].position
            };
            assert!((fix.position - on).length() < 1.0, "{seed}: {fix:?}");
        }
        // The listener: no sonar fix, never a decoy, and its bearing on the boat.
        assert!(acoustic.sonar_fix(c, boat).is_none());
        assert_eq!(acoustic.sonar_follows_decoy(c, boat), None);
        if let Some(f) = acoustic.hydrophone_fix(c, boat) {
            let at = state.bodies[boat.index()].position;
            assert!((f.position - at).length() < 1.0, "{seed}: {f:?}");
        }
    }
}

/// An escort (stock stand-in corvette, hydrophone only, stopped at the origin) and the
/// player's boat `range` m north, 60 m down, at `knots` beam on; `silent`: rigged for
/// silent running. Seed `seed`.
fn escort_world(seed: u64, range: f64, knots: f64, silent: bool) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(seed);
    let b = state.add_class(boat_class());
    let e = state.add_class(asw::stand_in_escort_class());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -60.0, -range),
            heading: 90f64.to_radians(),
            speed: knots * KNOT,
            ..Body::default()
        },
    );
    let escort = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body::default(),
    );
    asw::set_fit(
        &mut state,
        escort,
        AswFit {
            hydrophone: Some(AcousticSet::ai_hydrophone()),
            sonar: None,
            launchers: Vec::new(),
            ..AswFit::default()
        },
    );
    let mut orders = vec![
        Order {
            unit: boat,
            command: Command::Speed(knots * KNOT),
        },
        Order {
            unit: boat,
            command: Command::Depth(64.8),
        },
    ];
    if silent {
        orders.push(Order {
            unit: boat,
            command: Command::SilentRunning(true),
        });
    }
    step(&mut state, &orders, &mut Vec::new());
    (state, boat, escort)
}

/// Seconds until the escort's hydrophone holds the boat (at most `limit`), with a pattern
/// of charges going off 50 m from the boat every 10 s from the start when `pattern`.
fn hydrophone_hold(deafening: bool, pattern: bool, limit: f64) -> Option<f64> {
    let (mut state, boat, escort) = escort_world(42, 700.0, 7.0, false);
    state.fidelity.set(Switch::ChargeDeafening, deafening);
    let start = state.tick.seconds();
    let mut events = Vec::new();
    for k in 0..(limit * 20.0).round() as u64 {
        if pattern && k % 200 == 0 {
            let p = state.bodies[boat.index()].position + DVec3::new(50.0, 0.0, 0.0);
            let tick = state.tick;
            state.sensors.acoustic.add_disturbance(p, tick);
        }
        step(&mut state, &[], &mut events);
        if state.sensors.acoustic.hears(escort, boat) {
            return Some(state.tick.seconds() - start);
        }
    }
    None
}

#[test]
fn a_pattern_does_not_deafen_an_escorts_hydrophone() {
    // Stock and GWX: no explosion deafens anyone; the escort hears the boat exactly as
    // without the pattern. The extra `charge_deafening` brings the 400 m, 60 s blanket.
    let quiet = hydrophone_hold(false, false, 90.0);
    assert!(quiet.is_some(), "heard without a pattern");
    assert_eq!(
        hydrophone_hold(false, true, 90.0),
        quiet,
        "the same with one"
    );
    assert_eq!(
        hydrophone_hold(true, true, 90.0),
        None,
        "deafened by the extra"
    );
}

/// The boat (silent, stopped: no noise at all) with her own hydrophone and sonar and an
/// enemy escort 2 km off; `order` given once at 1 s; whether the escort's hydrophone holds
/// her within 30 s.
fn betrayed(order: Command, betrayal: bool) -> bool {
    let (mut state, boat, escort) = escort_world(5, 2000.0, 0.0, true);
    state.fidelity.set(Switch::PingBetrayal, betrayal);
    state.sensors.acoustic.set_sets(
        boat,
        Some(AcousticSet::boat_hydrophone()),
        Some(AcousticSet::boat_sonar()),
    );
    let mut events = Vec::new();
    for _ in 0..20 {
        step(&mut state, &[], &mut events);
    }
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: order,
        }],
        &mut events,
    );
    (0..600).any(|_| {
        step(&mut state, &[], &mut events);
        state.sensors.acoustic.hears(escort, boat)
    })
}

#[test]
fn no_enemy_hears_the_boats_ping_or_sounding_unless_betrayal_is_on() {
    let ping = || Command::SonarPing { bearing: 0.0 };
    assert!(!betrayed(ping(), false), "a ping betrays nothing");
    assert!(!betrayed(Command::EchoSounding, false), "nor a sounding");
    assert!(betrayed(ping(), true), "the extra: the ping betrays her");
    assert!(betrayed(Command::EchoSounding, true), "and the sounding");
}

/// The relative range errors of `n` manual pings of the boat at the ship 1 km south of her,
/// one ping a second (seed `seed`).
fn ping_errors(seed: u64, n: usize) -> Vec<f64> {
    let (mut state, boat, ship) = world(Side::Allies, false);
    state.seed = seed;
    // Bow on to the ship: the boat's sonar covers 120° either side of the bow.
    state.bodies[boat.index()].heading = std::f64::consts::PI;
    state
        .sensors
        .acoustic
        .set_sets(boat, None, Some(AcousticSet::boat_sonar()));
    let truth = (state.bodies[ship.index()].position - state.bodies[boat.index()].position)
        .with_y(0.0)
        .length();
    let mut errors = Vec::new();
    for _ in 0..n {
        let mut events = Vec::new();
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::SonarPing {
                    bearing: std::f64::consts::PI,
                },
            }],
            &mut events,
        );
        let range = events.iter().find_map(|e| match e.kind {
            SimEventKind::SonarEcho { target, range, .. } if target == ship => Some(range),
            _ => None,
        });
        errors.push(range.expect("an echo") / truth - 1.0);
        run(&mut state, 1.0);
    }
    errors
}

#[test]
fn the_ping_range_error_stays_within_five_percent_and_does_not_shrink() {
    let seeds = 200;
    let (mut first, mut tenth) = (0.0, 0.0);
    for seed in 0..seeds {
        let e = ping_errors(seed, 10);
        assert!(
            e.iter().all(|x| x.abs() <= PING_RANGE_ERROR + 1e-3),
            "{seed}: {e:?}"
        );
        first += e[0].abs();
        tenth += e[9].abs();
    }
    let (first, tenth) = (first / seeds as f64, tenth / seeds as f64);
    // Drawn evenly within ±5 %: about 2.5 % on average on every ping.
    assert!(tenth > 0.85 * first && tenth > 0.015, "{first} {tenth}");
}
