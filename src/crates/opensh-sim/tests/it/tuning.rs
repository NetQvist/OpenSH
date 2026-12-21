//! Per-data-set tuning (`opensh_sim::tuning`) on synthetic scenarios (no original data):
//! stock defaults change nothing; each tuned value reaches its system.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::tuning::{StormReload, Tuning};
use opensh_sim::weapons::Pistol;
use opensh_sim::{
    AttentionReason, Body, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind,
    step,
};

/// A player's boat at the origin (surfaced) and an enemy ship 4 km north.
fn world(tuning: Option<Tuning>) -> (SimState, UnitId) {
    let mut state = SimState::new(5);
    if let Some(t) = tuning {
        state.set_tuning(t);
    }
    let boat_class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine({
            let mut sub = SubmarineParams::default();
            sub.ship.hull = HullDims {
                length: 67.0,
                beam: 6.0,
                draught: 4.8,
            };
            sub
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );
    let ship_class = state.add_class(UnitClass {
        name: "Ship".into(),
        model: "ship.dat".into(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            ..ShipParams::default()
        }),
    });
    state.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        ship_class,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -4000.0),
            ..Body::default()
        },
    );
    (state, boat)
}

fn contact_caps(events: &[SimEvent]) -> Vec<u32> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Attention {
                reason: AttentionReason::EnemyContact { .. },
                max_compression,
                ..
            } => Some(max_compression),
            _ => None,
        })
        .collect()
}

fn run(state: &mut SimState, seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0) as u64 {
        step(state, &[], &mut events);
    }
    events
}

#[test]
fn attention_caps_follow_the_tuning() {
    let (mut stock, _) = world(None);
    assert_eq!(contact_caps(&run(&mut stock, 60.0)), [8]);
    let t = Tuning {
        attention: opensh_sim::tuning::AttentionCaps {
            enemy_detected: 16,
            ..Default::default()
        },
        ..Tuning::default()
    };
    let (mut tuned, _) = world(Some(t));
    assert_eq!(contact_caps(&run(&mut tuned, 60.0)), [16]);
}

#[test]
fn storm_stops_reloads_near_the_surface() {
    let (mut state, boat) = world(None);
    state.set_sea_state(opensh_ocean::SeaState::wind(15.0, glam::DVec2::X));
    // Stock: no storm rule.
    assert_eq!(opensh_sim::weapons::reload_rates(&state, boat), [1.0; 2]);
    let t = Tuning {
        storm_reload: Some(StormReload { depth: 16.0 }),
        ..Tuning::default()
    };
    state.set_tuning(t);
    // Without the boat's own storm limit: no hold; with a limit of 9 m/s: held.
    assert_eq!(opensh_sim::weapons::reload_rates(&state, boat), [1.0; 2]);
    let limit = opensh_sim::guns::StormLimit::parse("9,0.1");
    state.guns.set_storm_limit(boat, limit);
    assert_eq!(opensh_sim::weapons::reload_rates(&state, boat), [0.0; 2]);
    state.bodies[boat.index()].position.y = -20.0;
    assert_eq!(opensh_sim::weapons::reload_rates(&state, boat), [1.0; 2]);
}

#[test]
fn shallow_torpedoes_fail_in_a_seaway() {
    let (mut state, _) = world(None);
    state.set_sea_state(opensh_ocean::SeaState::wind(12.0, glam::DVec2::X));
    state.weapons.config.date = Some(19410601);
    let mut realism = state.realism;
    realism.dud_torpedoes = true;
    state.set_realism(realism);
    let fails = |state: &SimState, depth: f64| {
        (100..300)
            .filter(|&k| {
                opensh_sim::weapons::wave_depth_fault(state, UnitId(k), depth, Pistol::Impact) > 0.0
            })
            .count()
    };
    // Stock: never.
    assert_eq!(fails(&state, 2.0), 0);
    let t = Tuning {
        torpedo: opensh_sim::tuning::TorpedoTuning {
            wave_depth_failure: true,
            ..Default::default()
        },
        ..Tuning::default()
    };
    state.set_tuning(t);
    // Wind 12 m/s: 98 % at or above 3 m, none from 4.8 m.
    assert!(fails(&state, 2.0) >= 185, "{}", fails(&state, 2.0));
    assert_eq!(fails(&state, 5.0), 0);
    let mid = fails(&state, 3.9);
    assert!((60..140).contains(&mid), "{mid}");
    // A failed torpedo runs at 25 m.
    let extra = (100..300)
        .map(|k| opensh_sim::weapons::wave_depth_fault(&state, UnitId(k), 2.0, Pistol::Impact))
        .find(|&e| e > 0.0)
        .unwrap();
    assert_eq!(extra, 23.0);
    // Not tied to the realism switch (twoteam/behaviour_spec_two_team.md 2.6 (A)).
    realism.dud_torpedoes = false;
    state.set_realism(realism);
    assert!(fails(&state, 2.0) >= 185, "{}", fails(&state, 2.0));
}

/// A boat at 120 m keel rigged for silent running at `knots`, under OAE's depth creep
/// (`creep`, below 100 m) or stock, after five minutes to settle at her speed.
fn silent_at_120(creep: bool, knots: f64) -> (SimState, UnitId) {
    use opensh_sim::{Command, Order};
    let tuning = creep.then(|| Tuning {
        silent_depth_creep: true,
        silent_creep_depth: 100.0,
        ..Tuning::default()
    });
    let mut state = SimState::new(5);
    if let Some(t) = tuning {
        state.set_tuning(t);
    }
    // A VIIC-sized boat whose motors are fast enough that Ahead Slow, the most while
    // rigged for silent running, still allows 4 kn.
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    sub.ship.propulsion.max_speed = 17.0 * opensh_sim::physics::KNOT;
    sub.electric.max_speed = 12.0 * opensh_sim::physics::KNOT;
    sub.submerged_mass = 1.14 * sub.ship.mass;
    sub.submerged_draught = 6.4;
    let class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(sub),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(0.0, -115.2, 0.0),
            ..Body::default()
        },
    );
    let orders = [
        Command::Depth(120.0),
        Command::Speed(knots * opensh_sim::physics::KNOT),
        Command::SilentRunning(true),
    ]
    .map(|command| Order {
        unit: boat,
        command,
    });
    step(&mut state, &orders, &mut Vec::new());
    run(&mut state, 300.0);
    (state, boat)
}

/// The ordered depth's growth (m per game hour, from half an hour) of a silent boat at
/// 120 m and `knots`, with no water in any room and no damage weight at the end.
fn creep_per_hour(creep: bool, knots: f64) -> f64 {
    let (mut state, boat) = silent_at_120(creep, knots);
    let before = state.physics.helm(boat).ordered_depth;
    run(&mut state, 1800.0);
    let after = state.physics.helm(boat).ordered_depth;
    let speed = state.bodies[boat.index()].speed / opensh_sim::physics::KNOT;
    eprintln!("creep {creep} at {knots} kn (makes {speed:.2}): {before:.2} -> {after:.2} m");
    // Silent running lets no water in: every room dry, her weight unchanged.
    assert!(state.damage.compartments(boat).iter().all(|&w| w == 0.0));
    assert_eq!(state.damage.loads(boat).mass(), 0.0);
    assert_eq!(state.damage.flooding(boat), 0.0);
    (after - before) * 2.0
}

/// The creep by speed band: 9 m an hour at up to 1.8 kn, 3.6 m up to 3.3 kn, none faster;
/// stock (and GWX, whose profile has no creep) none.
#[test]
fn silent_creep_moves_the_ordered_depth_by_speed_band() {
    let rates: Vec<(bool, f64, f64)> = std::thread::scope(|s| {
        let runs: Vec<_> = [(true, 1.5), (true, 2.5), (true, 4.0), (false, 1.5)]
            .into_iter()
            .map(|(creep, kn)| s.spawn(move || (creep, kn, creep_per_hour(creep, kn))))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (creep, kn, rate) in rates {
        let want = match (creep, kn) {
            (true, 1.5) => 9.0,
            (true, 2.5) => 3.6,
            _ => 0.0,
        };
        assert!(
            (rate - want).abs() < 0.01,
            "creep {creep} at {kn} kn: {rate} m/h"
        );
    }
}

fn order(state: &mut SimState, boat: UnitId, command: opensh_sim::Command) {
    let o = opensh_sim::Order {
        unit: boat,
        command,
    };
    step(state, &[o], &mut Vec::new());
}

/// The creep stops at 300 m on the gauge.
#[test]
fn silent_creep_is_capped_at_300_m() {
    use opensh_sim::Command;
    let (mut state, boat) = silent_at_120(true, 1.5);
    order(&mut state, boat, Command::Depth(299.95));
    run(&mut state, 60.0);
    assert_eq!(state.physics.helm(boat).ordered_depth, 300.0);
}

/// After a blow the gauge shows the blow's order (the surface), and the next depth order
/// sets it again.
#[test]
fn silent_creep_blow_sets_the_gauge() {
    use opensh_sim::Command;
    for creep in [false, true] {
        let (mut state, boat) = silent_at_120(creep, 1.5);
        let y0 = state.bodies[boat.index()].position.y;
        order(&mut state, boat, Command::BlowBallast);
        run(&mut state, 60.0);
        let gauge = state.physics.helm(boat).ordered_depth;
        let risen = state.bodies[boat.index()].position.y - y0;
        eprintln!("creep {creep}: gauge {gauge:.1} m, risen {risen:.1} m");
        assert!(risen > 5.0);
        assert_eq!(gauge, 0.0);
        order(&mut state, boat, Command::Depth(50.0));
        assert_eq!(state.physics.helm(boat).ordered_depth, 50.0);
    }
}

/// A shallower depth order is taken at the slowest band, and so is a deeper one; the creep
/// goes on from the new order.
#[test]
fn silent_creep_takes_a_shallower_order() {
    use opensh_sim::Command;
    for creep in [false, true] {
        let (mut state, boat) = silent_at_120(creep, 1.5);
        let speed = state.bodies[boat.index()].speed / opensh_sim::physics::KNOT;
        assert!(speed <= 1.8, "{speed}");
        let gauge = state.physics.helm(boat).ordered_depth;
        order(&mut state, boat, Command::Depth(gauge - 2.0));
        assert!((state.physics.helm(boat).ordered_depth - (gauge - 2.0)).abs() < 0.01);
        order(&mut state, boat, Command::Depth(gauge - 20.0));
        assert!((state.physics.helm(boat).ordered_depth - (gauge - 20.0)).abs() < 0.01);
        order(&mut state, boat, Command::Depth(gauge + 5.0));
        assert!((state.physics.helm(boat).ordered_depth - (gauge + 5.0)).abs() < 0.01);
    }
}
