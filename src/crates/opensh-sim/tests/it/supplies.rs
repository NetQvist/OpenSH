//! Fuel, compressed air and the air aboard (`opensh_sim::supplies`;
//! `documentation/simulation/supplies.md`, "Supplies"): consumption and refill, the realism switches,
//! dry tanks and an empty air bank, the stock CO2 and the packs' oxygen models.

use glam::DVec3;

use opensh_sim::crew::data::RosterEntry;
use opensh_sim::crew::{BoatLayout, Compartment, Crew, CrewMember, CrewRules, CrewType};
use opensh_sim::physics::{
    Depths, Endurance, HullDims, KNOT, NAUTICAL_MILE, Propulsion, ShipParams, SubmarineParams,
    surfaced_motor_speed,
};
use opensh_sim::state::ClassParams;
use opensh_sim::supplies::atmosphere::{O2_BOTTLED, O2_NORMAL};
use opensh_sim::supplies::{self, AirModel, Atmosphere};
use opensh_sim::{
    Body, Command, EngineOrder, Order, Realism, Side, SimEvent, SimState, TICKS_PER_SECOND,
    UnitClass, UnitId, UnitKind, step,
};

const HP: f64 = 745.7;
const SURFACE: f64 = 5.8;

/// Stock Type VIIC (as `tests/battery.rs`): 17.0 / 7.6 kt, 6500 nm at 12 kt, 80 nm at 4 kt.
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

/// A VIIC at keel depth `keel` (0: surfaced) and `kt` knots, every realism switch on.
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
    s.set_realism(Realism::realistic());
    (s, id)
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64) {
    let mut events: Vec<SimEvent> = Vec::new();
    step(s, orders, &mut events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        events.clear();
        step(s, &[], &mut events);
    }
}

/// Range (nm) at `command` surfaced: the fuel over half an hour of steady running,
/// extrapolated.
fn fuel_range(command: Command, kt: f64) -> f64 {
    let (mut s, id) = boat(0.0, kt);
    run(&mut s, &[order(id, command)], 300.0);
    let before = s.supplies.fuel(id);
    run(&mut s, &[], 1800.0);
    let used = before - s.supplies.fuel(id);
    let speed = s.bodies[id.index()].speed / KNOT;
    0.5 / used * speed
}

#[test]
fn fuel_range_matches_the_range_table() {
    let at12 = fuel_range(Command::Speed(12.0 * KNOT), 12.0);
    println!("12 kt: {at12:.0} nm");
    assert!((at12 - 6500.0).abs() < 0.02 * 6500.0, "{at12}");
    // Slower goes further (history: about 8 500 nm at 10 kt), flank much less.
    let at10 = fuel_range(Command::Speed(10.0 * KNOT), 10.0);
    let flank = fuel_range(Command::Telegraph(EngineOrder::Flank), 17.0);
    println!("10 kt: {at10:.0} nm, flank: {flank:.0} nm");
    assert!((at10 - 8500.0).abs() < 0.03 * 8500.0, "{at10}");
    assert!(flank < 0.7 * at12, "{flank}");
}

#[test]
fn no_fuel_used_without_the_switch() {
    let (mut s, id) = boat(0.0, 17.0);
    s.realism.limited_fuel = false;
    s.physics.set_battery(id, 0.5);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        600.0,
    );
    assert_eq!(s.supplies.fuel(id), 1.0);
}

#[test]
fn charging_burns_fuel_at_rest() {
    let (mut s, id) = boat(0.0, 0.0);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        60.0,
    );
    assert_eq!(
        s.supplies.fuel(id),
        1.0,
        "full battery at rest burns nothing"
    );
    s.physics.set_battery(id, 0.3);
    run(&mut s, &[], 3600.0);
    let used = 1.0 - s.supplies.fuel(id);
    let expected = supplies::fuel::charge_rate(&viic().range_surfaced) * 3600.0;
    assert!(
        (used - expected).abs() < 0.01 * expected,
        "{used} vs {expected}"
    );
}

#[test]
fn dry_tanks_leave_the_battery() {
    let (mut s, id) = boat(0.0, 0.0);
    s.supplies.set_fuel(id, 0.0);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Flank))],
        600.0,
    );
    assert!(!s.physics.diesels_running(id));
    let speed = s.bodies[id.index()].speed;
    let motors = surfaced_motor_speed(&viic());
    println!(
        "dry: {:.1} kt (motors {:.1} kt), battery {:.3}",
        speed / KNOT,
        motors / KNOT,
        s.physics.battery(id)
    );
    assert!((speed - motors).abs() < 0.5 * KNOT, "{speed} vs {motors}");
    assert!(s.physics.battery(id) < 1.0);
    // No snorkel either.
    let (mut s, id) = boat(10.0, 4.0);
    s.supplies.set_fuel(id, 0.0);
    run(
        &mut s,
        &[
            order(id, Command::Depth(10.0)),
            order(id, Command::Speed(4.0 * KNOT)),
            order(id, Command::Snorkel(true)),
        ],
        30.0,
    );
    assert!(!s.physics.snorkelling(id) && !s.physics.diesels_running(id));
}

/// A boat at 50 m keel, stopped, ordered to the surface after `air` is set; keel depth
/// after `seconds` and the air left.
fn blow(air: f64, limited: bool, seconds: f64) -> (f64, f64) {
    let (mut s, id) = boat(50.0, 0.0);
    s.realism.limited_compressed_air = limited;
    run(&mut s, &[order(id, Command::Depth(50.0))], 30.0);
    s.physics.set_air(id, air);
    run(&mut s, &[order(id, Command::Depth(0.0))], seconds);
    let keel = s.bodies[id.index()].depth() + SURFACE;
    (keel, s.physics.air(id))
}

#[test]
fn blowing_uses_air_only_when_limited() {
    let (keel, air) = blow(1.0, true, 240.0);
    println!("limited: keel {keel:.1} m, air {air:.3}");
    assert!(keel < 10.0, "{keel}");
    assert!(air < 0.9, "{air}");
    let (keel, air) = blow(1.0, false, 240.0);
    assert!(keel < 10.0, "{keel}");
    assert_eq!(air, 1.0);
    // Out of air the tanks cannot be blown: stopped, she stays down.
    let (keel, air) = blow(0.0, true, 240.0);
    println!("no air: keel {keel:.1} m");
    assert!(keel > 40.0, "{keel}");
    assert_eq!(air, 0.0);
    // Without the switch an empty bank is no limit.
    let (keel, _) = blow(0.0, false, 240.0);
    assert!(keel < 10.0, "{keel}");
}

#[test]
fn compressors_refill_surfaced_and_on_the_snorkel() {
    let (mut s, id) = boat(0.0, 0.0);
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        1.0,
    );
    s.physics.set_air(id, 0.5);
    run(&mut s, &[], 600.0);
    let surfaced = s.physics.air(id);
    assert!(surfaced > 0.5, "{surfaced}");
    let (mut s, id) = boat(10.0, 4.0);
    run(
        &mut s,
        &[
            order(id, Command::Depth(10.0)),
            order(id, Command::Speed(4.0 * KNOT)),
            order(id, Command::Snorkel(true)),
        ],
        10.0,
    );
    assert!(s.physics.snorkelling(id));
    s.physics.set_air(id, 0.5);
    run(&mut s, &[], 600.0);
    let snorkel = s.physics.air(id);
    assert!((snorkel - surfaced).abs() < 1e-6, "{snorkel} vs {surfaced}");
    // Submerged: no refill.
    let (mut s, id) = boat(50.0, 0.0);
    run(&mut s, &[order(id, Command::Depth(50.0))], 1.0);
    s.physics.set_air(id, 0.5);
    run(&mut s, &[], 600.0);
    assert_eq!(s.physics.air(id), 0.5);
}

#[test]
fn a_diesel_start_takes_air() {
    let (mut s, id) = boat(10.0, 4.0);
    run(
        &mut s,
        &[
            order(id, Command::Depth(10.0)),
            order(id, Command::Speed(4.0 * KNOT)),
        ],
        5.0,
    );
    assert!(!s.physics.diesels_running(id));
    assert_eq!(s.physics.air(id), 1.0);
    run(&mut s, &[order(id, Command::Snorkel(true))], 5.0);
    assert!(s.physics.diesels_running(id));
    let air = s.physics.air(id);
    assert!(
        (air - (1.0 - supplies::DIESEL_START_AIR)).abs() < 1e-3,
        "{air}"
    );
}

/// The air after `hours` at 50 m keel, stopped, with `model`.
fn dived(model: AirModel, limited: bool, start: Atmosphere, hours: f64) -> Atmosphere {
    let (mut s, id) = boat(50.0, 0.0);
    s.realism.limited_o2 = limited;
    s.tuning.air = model;
    s.supplies.set_atmosphere(id, start);
    run(&mut s, &[order(id, Command::Depth(50.0))], hours * 3600.0);
    s.supplies.atmosphere(id)
}

#[test]
fn stock_co2_builds_up_and_is_vented() {
    let a = dived(AirModel::default(), true, Atmosphere::default(), 1.0);
    // The reference boat without a crew model: the limit after 40 h.
    assert!((a.co2 - 1.0 / 40.0).abs() < 1e-4, "{}", a.co2);
    let off = dived(AirModel::default(), false, Atmosphere::default(), 1.0);
    assert_eq!(off.co2, 0.0);
    // Surfaced the air is vented.
    let (mut s, id) = boat(0.0, 0.0);
    s.supplies.set_atmosphere(
        id,
        Atmosphere {
            co2: 1.0,
            ..Atmosphere::default()
        },
    );
    run(
        &mut s,
        &[order(id, Command::Telegraph(EngineOrder::Stop))],
        900.0,
    );
    assert!(s.supplies.atmosphere(id).co2 < 0.01);
}

#[test]
fn pack_oxygen_timelines() {
    for (label, model, renewable, bottled) in [
        ("oae", AirModel::oxygen(3.5, 1.0), 21.0, 50.0),
        ("gwx", AirModel::oxygen(2.0, 2.5), 12.0, 125.0),
    ] {
        let a = dived(model, true, Atmosphere::default(), 1.0);
        let to17 = (O2_NORMAL - O2_BOTTLED) / (O2_NORMAL - a.oxygen);
        let b = dived(
            model,
            true,
            Atmosphere {
                oxygen: O2_BOTTLED,
                ..Atmosphere::default()
            },
            1.0,
        );
        let bottles = 1.0 / (1.0 - b.bottled);
        println!("{label}: 17 % after {to17:.1} h, bottles {bottles:.1} h");
        assert!(
            (to17 - renewable).abs() < 0.01 * renewable,
            "{label} {to17}"
        );
        assert!(
            (bottles - bottled).abs() < 0.01 * bottled,
            "{label} {bottles}"
        );
        assert_eq!(b.oxygen, O2_BOTTLED);
    }
}

/// A crew of 50 men (neutral ranks, 10 hit points) in the boat's compartments.
fn crew_of_50() -> Crew {
    let rules = CrewRules {
        ranks: vec![opensh_sim::crew::data::RankParams::default()],
        ..CrewRules::default()
    };
    let rank = rules.rank(0);
    let places = [
        (Compartment::CommandRoom, 6),
        (Compartment::DieselEngines, 10),
        (Compartment::ElectricEngines, 10),
        (Compartment::BowTorpedo, 12),
        (Compartment::SternTorpedo, 6),
        (Compartment::BowQuarters, 6),
    ];
    let mut roster = Vec::new();
    for (c, n) in places {
        for _ in 0..n {
            roster.push(RosterEntry {
                member: CrewMember::new("m", CrewType::Sailor, 0, &rank),
                compartment: c.id() as i64,
            });
        }
    }
    Crew::new(rules, BoatLayout::full(1), roster)
}

/// Mean fatigue and men hurt after `hours` dived with the oxygen at `oxygen` % and no
/// bottles.
fn foul(oxygen: f64, hours: f64) -> (f64, usize) {
    let (mut s, id) = boat(50.0, 0.0);
    s.crew.assign(id, crew_of_50());
    s.tuning.air = AirModel::oxygen(2.0, 2.5);
    s.supplies.set_atmosphere(
        id,
        Atmosphere {
            oxygen,
            bottled: 0.0,
            co2: 0.0,
        },
    );
    run(&mut s, &[order(id, Command::Depth(50.0))], hours * 3600.0);
    let crew = s.crew.get(id).unwrap();
    let men: Vec<_> = crew.members.iter().filter(|m| m.alive()).collect();
    let fatigue = men.iter().map(|m| m.fatigue).sum::<f64>() / men.len() as f64;
    let hurt = crew
        .members
        .iter()
        .filter(|m| m.health != opensh_sim::crew::Health::Healthy)
        .count();
    (fatigue, hurt)
}

#[test]
fn foul_air_tires_and_then_costs_men() {
    let (fresh_fatigue, fresh_hurt) = foul(O2_NORMAL, 1.0);
    let (tired, tired_hurt) = foul(15.0, 1.0);
    println!("fatigue fresh {fresh_fatigue:.3}, at 15 % {tired:.3}");
    assert!(tired > fresh_fatigue + 0.1, "{tired} vs {fresh_fatigue}");
    assert_eq!((fresh_hurt, tired_hurt), (0, 0));
    let (_, hurt) = foul(9.0, 4.0);
    println!("at 9 % for 4 h: {hurt} men hurt");
    assert!(hurt > 0);
}
