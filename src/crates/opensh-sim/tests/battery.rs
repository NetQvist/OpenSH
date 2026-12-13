//! Battery endurance per telegraph step, the recharge curve, charging on the snorkel, the
//! snorkel's wind limits and diesel overload damage (the owner, 2026-12-12, for the stock
//! Type VIIC; the packs' `hsie.ini` (data) for the wind limits and the overload;
//! `documentation/simulation/orders-and-power.md`, "Battery").

use glam::DVec3;

use opensh_sim::damage::BoatSystem;
use opensh_sim::physics::{
    Depths, Endurance, HullDims, KNOT, NAUTICAL_MILE, Propulsion, ShipParams, SubmarineParams,
};
use opensh_sim::state::ClassParams;
use opensh_sim::tuning::{DieselOverload, SnorkelWind};
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, TICKS_PER_SECOND,
    UnitClass, UnitId, UnitKind, step,
};

const HP: f64 = 745.7;
const SURFACE: f64 = 5.8;

/// Stock Type VIIC (as `tests/physics.rs`): 17.0 / 7.6 kt, 80 nm at 4 kt submerged.
fn viic() -> SubmarineParams {
    SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.4,
                beam: 5.3,
                draught: 4.8,
            },
            mass: 761.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                rpm: 480.0,
            },
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            power: 750.0 * HP,
            rpm: 290.0,
        },
        submerged_mass: 865.0e3,
        depths: Depths {
            surface: SURFACE,
            keel: SURFACE,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 300.0,
            torpedo_launch: 20.0,
        },
        range_surfaced: Endurance {
            range: 6500.0 * NAUTICAL_MILE,
            speed: 12.0 * KNOT,
        },
        range_submerged: Endurance {
            range: 80.0 * NAUTICAL_MILE,
            speed: 4.0 * KNOT,
        },
        ..SubmarineParams::default()
    }
}

/// A VIIC at keel depth `keel` (0: surfaced) and `kt` knots, limited batteries on.
fn boat(keel: f64, kt: f64) -> (SimState, UnitId) {
    let mut s = SimState::new(7);
    let class = s.add_class(UnitClass {
        name: "viic".into(),
        model: String::new(),
        params: ClassParams::Submarine(viic()),
    });
    let y = if keel > 0.0 { -(keel - SURFACE) } else { 0.0 };
    let id = s.spawn(
        "u",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(0.0, y, 0.0),
            speed: kt * KNOT,
            ..Body::default()
        },
    );
    s.physics.set_crew_orders(false);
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
    let mut table = Vec::new();
    for (step_order, fraction) in steps {
        let (h, nm) = endurance(Command::Telegraph(step_order), fraction * 7.6);
        println!("{step_order:?}: {h:.1} h, {nm:.0} nm");
        table.push((h, nm));
    }
    let (creep_h, creep_nm) = endurance(Command::Speed(4.0 * KNOT), 4.0);
    println!("4 kt: {creep_h:.1} h, {creep_nm:.0} nm");
    // The owner: one-third about 16 h / 68 nm, standard about 5½ h, flank about 2¾ h /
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
fn recharge_curve_on_the_surface_at_any_speed() {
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
        // The owner: half in about 2 h, 80 % in about 4 h, full in about 5½ h.
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert!((0.79..0.86).contains(&four), "{four}");
        assert_eq!(full, 1.0);
        // Charging does not slow the boat: flank stays at the data's 17 kt.
        if telegraph == EngineOrder::Flank {
            assert!((speed - 17.0).abs() < 0.4, "{speed}");
        }
        marks.push((half, four));
    }
    // The charge does not depend on the speed.
    assert!((marks[0].0 - marks[1].0).abs() < 1e-9 && (marks[0].1 - marks[1].1).abs() < 1e-9);
}

/// A boat on the snorkel at 10 m keel and 4 kt (orders given), `wind` m/s with waves.
fn snorkel_boat(wind: Option<f64>) -> (SimState, UnitId, Vec<SimEvent>) {
    let (mut s, id) = boat(10.0, 4.0);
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
            order(id, Command::Depth(10.0)),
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

#[test]
fn snorkel_wind_limits_from_the_data() {
    let limits = SnorkelWind {
        slow: 10.0,
        max: 13.0,
    };
    // Stock (no limit) in 11 m/s: flank on the snorkel makes the snorkel's 6 kt.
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
    println!("stock, 11 m/s: snorkelling {on}, {kt:.2} kt");
    assert!(on && kt > 5.5, "{kt}");
    // Above 10 m/s: at most Ahead Slow (0.40 of the snorkel's 6 kt); the order stands.
    let (on, kt, ordered) = flank_on_snorkel(true, 11.0);
    println!("limited, 11 m/s: snorkelling {on}, {kt:.2} kt");
    assert!(on, "still snorkelling");
    assert!((kt - 0.4 * 6.0).abs() < 0.2, "{kt}");
    assert_eq!(ordered, EngineOrder::Flank);
    // Above 13 m/s: no snorkel.
    let (mut s, id, mut events) = snorkel_boat(Some(14.0));
    s.tuning.snorkel_wind = Some(limits);
    run(&mut s, &[], 60.0, &mut events);
    assert!(!s.physics.snorkelling(id) && !s.physics.diesels_running(id));
}

/// The packs' overload law with a ten times higher base chance (shorter runs, the same
/// speed law: a healthy diesel is still safe below flank).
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
    // Full (0.94 of flank) is below the floor for healthy diesels; stock has no overload;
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
