//! Battery endurance per telegraph step, the recharge curve, charging on the snorkel, the
//! snorkel's wind limits and diesel overload damage (the observer, 2026-12-12, for the stock
//! Type VIIC; the packs' patch settings file (data) for the wind limits and the overload values,
//! twoteam/behaviour_spec_two_team.md 1.14 (A) for the rule;
//! `documentation/simulation/orders-and-power.md`, "Battery").

use crate::common::viic_boat;

use opensh_sim::damage::BoatSystem;
use opensh_sim::physics::KNOT;
use opensh_sim::tuning::{DieselOverload, SnorkelWind};
use opensh_sim::{
    Command, EngineOrder, Order, SimEvent, SimEventKind, SimState, TICKS_PER_SECOND, UnitId, step,
};

/// A VIIC at keel depth `keel` (0: surfaced) and `kt` knots, limited batteries on.
fn boat(keel: f64, kt: f64) -> (SimState, UnitId) {
    let (mut s, id) = viic_boat(keel, kt);
    s.realism.limited_batteries = true;
    (s, id)
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64, events: &mut Vec<SimEvent>) {
    step(s, orders, events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        step(s, &[], events);
    }
}

/// Hours from full to flat and the range (nm) at a telegraph step (or an exact speed),
/// submerged at 50 m: the drain over half an hour of steady running, extrapolated.
fn endurance(command: Command, kt: f64) -> (f64, f64) {
    let (mut s, id) = boat(50.0, kt);
    let mut events = Vec::new();
    run(
        &mut s,
        &[order(id, Command::Depth(50.0)), order(id, command)],
        300.0,
        &mut events,
    );
    let before = s.physics.battery(id);
    run(&mut s, &[], 1800.0, &mut events);
    let used = before - s.physics.battery(id);
    let speed = s.bodies[id.index()].speed / KNOT;
    let hours = if used > 0.0 {
        0.5 / used
    } else {
        f64::INFINITY
    };
    (hours, hours * speed)
}

#[test]
fn endurance_at_each_telegraph_step() {
    let steps = [
        (EngineOrder::Slow, 0.40),
        (EngineOrder::OneThird, 0.57),
        (EngineOrder::Standard, 0.80),
        (EngineOrder::Full, 0.94),
        (EngineOrder::Flank, 1.0),
    ];
    // The runs are independent: one per thread, the 4 kt creep last.
    let runs = opensh_testkit::par_map(
        &[Some(0), Some(1), Some(2), Some(3), Some(4), None],
        |&k| match k {
            Some(k) => endurance(Command::Telegraph(steps[k].0), steps[k].1 * 7.6),
            None => endurance(Command::Speed(4.0 * KNOT), 4.0),
        },
    );
    let table: Vec<(f64, f64)> = runs[..5].to_vec();
    for ((step_order, _), (h, nm)) in steps.iter().zip(&table) {
        println!("{step_order:?}: {h:.1} h, {nm:.0} nm");
    }
    let (creep_h, creep_nm) = runs[5];
    println!("4 kt: {creep_h:.1} h, {creep_nm:.0} nm");
    // The observer: one-third about 16 h / 68 nm, standard about 5½ h, flank about 2¾ h /
    // 20 nm, 4 kt the rated 20 h / 80 nm.
    let (one_third, standard, flank) = (table[1], table[2], table[4]);
    assert!((15.0..17.0).contains(&one_third.0), "{one_third:?}");
    assert!((64.0..72.0).contains(&one_third.1), "{one_third:?}");
    assert!((5.0..6.0).contains(&standard.0), "{standard:?}");
    assert!((2.5..3.0).contains(&flank.0), "{flank:?}");
    assert!((19.0..22.5).contains(&flank.1), "{flank:?}");
    assert!((19.0..21.0).contains(&creep_h), "{creep_h}");
    assert!((76.0..84.0).contains(&creep_nm), "{creep_nm}");
    // Monotonic: each faster step lasts shorter.
    assert!(table.windows(2).all(|w| w[0].0 > w[1].0), "{table:?}");
}

/// twoteam/behaviour_spec_two_team.md 1.1 (A, answered 2026-12-17): the top speed falls with
/// the charge, no plateau; battery damage cuts the power, not the capacity.
#[test]
fn top_speed_falls_with_the_charge() {
    use opensh_sim::physics::model::battery_speed_factor;
    let f = |soc| battery_speed_factor(soc, 1.0);
    for (soc, share) in [
        (0.9, 0.99),
        (0.75, 0.96),
        (0.6, 0.89),
        (0.5, 0.8),
        (0.3, 0.63),
        (0.2, 0.5),
        (0.05, 1.0 / 6.0),
    ] {
        assert!((f(soc) - share).abs() < 1e-9, "{soc}: {}", f(soc));
    }
    assert!(f(0.1) < 1.0 / 3.0 && f(1.0) == 1.0 && f(0.0) == 0.0);
    // One of the two battery zones wrecked (health 0.5): about 0.62 at full charge; both
    // wrecked: no electric drive.
    assert!((battery_speed_factor(1.0, 0.5) - 0.62).abs() < 0.01);
    assert_eq!(battery_speed_factor(1.0, 0.0), 0.0);
    // Damage takes capacity (one zone wrecked: the charge held to half) but does not drain
    // the battery faster (twoteam/behaviour_spec_two_team.md 1.2 (A),
    // twoteam/diving_spec_two_team.md 11.2 (A)).
    let used = |health: f64| {
        let (mut s, id) = boat(50.0, 4.0);
        if health < 1.0 {
            s.damage
                .set_system_health(id, BoatSystem::Batteries, health);
        }
        let mut events = Vec::new();
        let slow = order(id, Command::Telegraph(EngineOrder::Slow));
        run(
            &mut s,
            &[order(id, Command::Depth(50.0)), slow],
            600.0,
            &mut events,
        );
        1.0 - s.physics.battery(id)
    };
    let (sound, damaged) = (used(1.0), used(0.5));
    println!("10 min at slow: battery used {sound:.5} sound, {damaged:.5} half damaged");
    assert!(
        (damaged - (0.5 + sound)).abs() < 1e-3,
        "{damaged} vs {sound}"
    );
    // Flank at 50 % charge (draining) settles near four fifths of the full-charge speed.
    let settled = |soc: f64| {
        let (mut s, id) = boat(50.0, 4.0);
        s.physics.set_battery(id, soc);
        let mut events = Vec::new();
        let flank = order(id, Command::Telegraph(EngineOrder::Flank));
        run(
            &mut s,
            &[order(id, Command::Depth(50.0)), flank],
            1500.0,
            &mut events,
        );
        s.bodies[id.index()].speed
    };
    let ratio = settled(0.5) / settled(1.0);
    assert!((0.65..0.85).contains(&ratio), "{ratio}");
}

#[test]
fn stopped_motors_draw_nothing() {
    // All stop from 4 kt: the boat coasts, the battery stays where it is.
    let (mut s, id) = boat(50.0, 4.0);
    s.physics.set_battery(id, 0.6);
    let mut events = Vec::new();
    run(
        &mut s,
        &[
            order(id, Command::Depth(50.0)),
            order(id, Command::Telegraph(EngineOrder::Stop)),
        ],
        1800.0,
        &mut events,
    );
    let soc = s.physics.battery(id);
    assert!((0.6 - soc) < 1e-3, "{soc}");
}

#[test]
#[ignore = "slow: two 5.6 h recharges"]
fn stress_battery_recharge_curve_on_the_surface_at_any_speed() {
    let mut marks = Vec::new();
    for (telegraph, kt) in [(EngineOrder::Stop, 0.0), (EngineOrder::Flank, 17.0)] {
        let (mut s, id) = boat(0.0, kt);
        s.physics.set_battery(id, 0.0);
        let mut events = Vec::new();
        run(
            &mut s,
            &[order(id, Command::Telegraph(telegraph))],
            2.0 * 3600.0,
            &mut events,
        );
        let half = s.physics.battery(id);
        run(&mut s, &[], 2.0 * 3600.0, &mut events);
        let four = s.physics.battery(id);
        let speed = s.bodies[id.index()].speed / KNOT;
        run(&mut s, &[], 1.6 * 3600.0, &mut events);
        let full = s.physics.battery(id);
        println!("{telegraph:?} ({speed:.1} kt): 2 h {half:.3}, 4 h {four:.3}, 5.6 h {full:.3}");
        // The observer: half in about 2 h, 80 % in about 4 h, full in about 5½ h; the charge
        // law (twoteam/answers_round6_keeping.md B 1.3 (A)): half after 2.2 h, 80 % after
        // 3.8 h, full after 5.5 h.
        assert!((0.45..0.5).contains(&half), "{half}");
        assert!((0.79..0.86).contains(&four), "{four}");
        assert_eq!(full, 1.0);
        // While the charge runs one diesel charges and only the other drives: flank falls
        // to about 17 kt × ∛½ = 13.5 kt (twoteam/behaviour_spec_two_team.md 1.3 (A?); the
        // observer's report that charging does not slow her is kept in the notes).
        if telegraph == EngineOrder::Flank {
            assert!((speed - 13.5).abs() < 0.5, "{speed}");
            // Full: the speed comes back up in a step.
            run(&mut s, &[], 120.0, &mut events);
            let after = s.bodies[id.index()].speed / KNOT;
            assert!((after - 17.0).abs() < 0.4, "{after}");
        }
        marks.push((half, four));
    }
    // The charge does not depend on the speed.
    assert!((marks[0].0 - marks[1].0).abs() < 1e-9 && (marks[0].1 - marks[1].1).abs() < 1e-9);
}

/// A boat on the snorkel at 10.5 m keel (deeper than the snorkel rule's 10 m; the VIIC's
/// snorkel depth is 10 m) and 4 kt (orders given), `wind` m/s with waves.
fn snorkel_boat(wind: Option<f64>) -> (SimState, UnitId, Vec<SimEvent>) {
    let (mut s, id) = boat(10.5, 4.0);
    if let Some(w) = wind {
        s.sea = opensh_sim::sea::Sea::new(
            opensh_ocean::SeaState::wind(w, opensh_sim::sea::wind_direction(90.0)),
            7,
            opensh_sim::sea::WaveConfig::default(),
        );
    }
    let mut events = Vec::new();
    step(
        &mut s,
        &[
            order(id, Command::Depth(10.5)),
            order(id, Command::Speed(4.0 * KNOT)),
            order(id, Command::Snorkel(true)),
        ],
        &mut events,
    );
    (s, id, events)
}

#[test]
fn snorkel_charges_as_on_the_surface() {
    let (mut s, id, mut events) = snorkel_boat(None);
    run(&mut s, &[], 10.0, &mut events);
    assert!(s.physics.snorkelling(id) && s.physics.diesels_running(id));
    s.physics.set_battery(id, 0.2);
    run(&mut s, &[], 3600.0, &mut events);
    let snorkel = s.physics.battery(id);
    let (mut s, id) = boat(0.0, 4.0);
    s.physics.set_battery(id, 0.2);
    run(&mut s, &[], 3600.0, &mut events);
    let surfaced = s.physics.battery(id);
    println!("1 h from 20 %: snorkel {snorkel:.4}, surfaced {surfaced:.4}");
    assert!((snorkel - surfaced).abs() < 1e-3, "{snorkel} vs {surfaced}");
}

/// A data set's snorkel rule (OAE; twoteam/diving_spec_two_team.md 6.3 (A)): settled on the
/// snorkel the telegraph is held to 0.45 of flank, 0.25 above the first wind, nothing above
/// the second (the patch settings file's 10 and 13 m/s); stock: the diesels' full power.
#[test]
fn snorkel_rule_and_wind_limits_from_the_data() {
    let limits = SnorkelWind {
        slow: 10.0,
        max: 13.0,
    };
    let top = opensh_sim::physics::snorkel_top_speed(&crate::common::viic_at(5.8, 4.8)) / KNOT;
    let flank_on_snorkel = |tuned: bool, wind: f64| {
        let (mut s, id, mut events) = snorkel_boat(Some(wind));
        if tuned {
            s.tuning.snorkel_wind = Some(limits);
        }
        run(
            &mut s,
            &[order(id, Command::Telegraph(EngineOrder::Flank))],
            300.0,
            &mut events,
        );
        let ordered = s.physics.helm(id).telegraph;
        (
            s.physics.snorkelling(id),
            s.bodies[id.index()].speed / KNOT,
            ordered,
        )
    };
    let (on, kt, _) = flank_on_snorkel(false, 11.0);
    println!("stock, 11 m/s: snorkelling {on}, {kt:.2} kt (top {top:.2})");
    assert!(on && kt > 0.95 * top, "{kt}");
    // The rule in a light wind: 0.45 of the snorkel's flank; the order stands.
    let (on, kt, ordered) = flank_on_snorkel(true, 6.0);
    println!("rule, 6 m/s: snorkelling {on}, {kt:.2} kt");
    assert!(on, "still snorkelling");
    assert!((kt - 0.45 * top).abs() < 0.2, "{kt}");
    assert_eq!(ordered, EngineOrder::Flank);
    // Above 10 m/s: 0.25.
    let (on, kt, _) = flank_on_snorkel(true, 11.0);
    println!("rule, 11 m/s: snorkelling {on}, {kt:.2} kt");
    assert!(on && (kt - 0.25 * top).abs() < 0.2, "{kt}");
    // Above 13 m/s: the telegraph held to nothing; the diesels still run on the snorkel.
    let (on, kt, ordered) = flank_on_snorkel(true, 14.0);
    println!("rule, 14 m/s: snorkelling {on}, {kt:.2} kt");
    // Nothing drives her: she coasts down (quadratic drag, slow at the end).
    assert!(on && kt < 0.6, "{kt}");
    assert_eq!(ordered, EngineOrder::Flank);
}

/// The packs' overload law with a ten times higher base chance (shorter runs, the same
/// ordered-setting law: a healthy diesel is still safe below flank).
fn overload() -> DieselOverload {
    DieselOverload {
        base: 2e-3,
        factor: [1.0, 4.0, 8.0],
        exponent: [200.0, 20.0, 10.0],
        floor: 1e-6,
    }
}

/// Seconds until the first diesel damage running surfaced at `telegraph` (or `None` within
/// `limit` s); `keel` > 0 runs submerged on the motors instead.
fn first_diesel_damage(telegraph: EngineOrder, tuned: bool, keel: f64, limit: f64) -> Option<f64> {
    let (mut s, id) = boat(keel, 0.0);
    if tuned {
        s.tuning.diesel_overload = Some(overload());
    }
    let mut events = Vec::new();
    let mut orders = vec![order(id, Command::Telegraph(telegraph))];
    if keel > 0.0 {
        orders.push(order(id, Command::Depth(keel)));
    }
    step(&mut s, &orders, &mut events);
    for k in 1..(limit * TICKS_PER_SECOND as f64) as usize {
        step(&mut s, &[], &mut events);
        if s.damage.system_health(id, BoatSystem::Diesels) < 1.0 {
            assert!(events.iter().any(|e| matches!(
                e.kind,
                SimEventKind::SystemDamaged {
                    system: BoatSystem::Diesels,
                    ..
                }
            )));
            return Some(k as f64 / TICKS_PER_SECOND as f64);
        }
    }
    None
}

#[test]
fn diesels_overloaded_only_at_flank() {
    let flank = first_diesel_damage(EngineOrder::Flank, true, 0.0, 3600.0);
    println!("first diesel damage at flank: {flank:?} s");
    assert!(flank.is_some());
    // Full is below the floor for healthy diesels; stock has no overload;
    // the motors submerged are not the diesels.
    assert_eq!(
        first_diesel_damage(EngineOrder::Full, true, 0.0, 1800.0),
        None
    );
    assert_eq!(
        first_diesel_damage(EngineOrder::Flank, false, 0.0, 1800.0),
        None
    );
    assert_eq!(
        first_diesel_damage(EngineOrder::Flank, true, 50.0, 1800.0),
        None
    );
}

/// Flank with the packs' law until every diesel is destroyed, then on: the rule stops (no
/// further reports), and a failure that left a diesel short of destroyed reported it.
#[test]
fn destroyed_diesels_stop_the_overload() {
    let (mut s, id) = boat(0.0, 0.0);
    s.tuning.diesel_overload = Some(overload());
    let mut events = Vec::new();
    let mut orders = vec![order(id, Command::Telegraph(EngineOrder::Flank))];
    let mut gone_at = None;
    for k in 0..(6.0 * 3600.0 * TICKS_PER_SECOND as f64) as usize {
        step(&mut s, &orders, &mut events);
        orders.clear();
        if s.damage.system_health(id, BoatSystem::Diesels) <= 0.0 {
            gone_at = Some(k);
            break;
        }
    }
    assert!(gone_at.is_some(), "both diesels fail within six hours");
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::SystemDamaged {
            system: BoatSystem::Diesels,
            ..
        }
    )));
    events.clear();
    run(&mut s, &[], 1800.0, &mut events);
    assert!(
        !events.iter().any(|e| matches!(
            e.kind,
            SimEventKind::SystemDamaged {
                system: BoatSystem::Diesels,
                ..
            }
        )),
        "no more failures with every diesel destroyed"
    );
}

/// Flank with the diesels running and the rule on gives the chief engineer's warning after
/// the order's acknowledgement; the rule off, or another step, gives none.
#[test]
fn flank_with_diesels_running_warns_when_the_rule_is_on() {
    let warned = |tuned: bool, telegraph: EngineOrder| {
        let (mut s, id) = boat(0.0, 0.0);
        if tuned {
            s.tuning.diesel_overload = Some(overload());
        }
        s.physics.set_crew_orders(true);
        let mut events = Vec::new();
        run(&mut s, &[], 2.0, &mut events);
        events.clear();
        run(
            &mut s,
            &[order(id, Command::Telegraph(telegraph))],
            10.0,
            &mut events,
        );
        let at = |f: &dyn Fn(&SimEventKind) -> bool| events.iter().position(|e| f(&e.kind));
        let ack = at(&|k| matches!(k, SimEventKind::OrderAcknowledged { .. }));
        let warn =
            at(&|k| matches!(k, SimEventKind::DieselOverloadWarning { unit } if *unit == id));
        (ack, warn)
    };
    let (ack, warn) = warned(true, EngineOrder::Flank);
    assert!(ack.is_some() && warn > ack, "{ack:?} {warn:?}");
    assert_eq!(warned(false, EngineOrder::Flank).1, None);
    assert_eq!(warned(true, EngineOrder::Full).1, None);
}

/// The charge the physics runs on the surface in recharge mode, as it publishes it for the
/// fuel burn: declutched with both diesels whole, shared at the shaft's share with one
/// damaged, none with the diesels past charging (the crew's repair still short of a quarter
/// after the run) or on standard propulsion.
#[test]
fn the_charge_mode_follows_the_diesels() {
    use opensh_sim::physics::ChargeMode;
    let mode = |diesels: f64, recharge: bool| {
        let (mut s, id) = boat(0.0, 8.0);
        s.physics.set_battery(id, 0.5);
        if diesels < 1.0 {
            s.damage.set_system_health(id, BoatSystem::Diesels, diesels);
        }
        let mut events = Vec::new();
        let orders = [
            order(id, Command::Telegraph(EngineOrder::Standard)),
            order(id, Command::Propulsion { recharge }),
        ];
        run(&mut s, &orders, 30.0, &mut events);
        s.physics.charge_mode(id)
    };
    assert_eq!(mode(1.0, true), ChargeMode::Declutched);
    match mode(0.5, true) {
        ChargeMode::Shared { x } => assert!(x > 0.0 && x <= 1.0, "{x}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(mode(0.05, true), ChargeMode::None);
    assert_eq!(mode(1.0, false), ChargeMode::None);
}

#[test]
fn standard_propulsion_stops_the_charge_until_the_boat_dives() {
    let (mut s, id) = boat(0.0, 8.0);
    s.physics.set_battery(id, 0.5);
    let mut events = Vec::new();
    let stand = order(id, Command::Propulsion { recharge: false });
    run(&mut s, &[stand], 60.0, &mut events);
    assert!(s.physics.standard_propulsion(id));
    assert!(s.physics.diesels_running(id) && !s.physics.charging(id));
    assert_eq!(
        s.physics.battery(id),
        0.5,
        "no charge on standard propulsion"
    );
    let recharge = order(id, Command::Propulsion { recharge: true });
    run(&mut s, &[recharge], 60.0, &mut events);
    assert!(s.physics.charging(id));
    assert!(s.physics.battery(id) > 0.5, "recharge mode charges");
    // A dive and surfacing again: back on recharge.
    run(&mut s, &[stand], 1.0, &mut events);
    run(
        &mut s,
        &[order(id, Command::Depth(30.0))],
        240.0,
        &mut events,
    );
    assert!(!s.physics.standard_propulsion(id), "dived: recharge again");
}
