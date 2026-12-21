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

#[test]
fn silent_running_deep_seeps_water_with_the_tuning() {
    use opensh_sim::tuning::SilentSeepage;
    use opensh_sim::{Command, Order};
    // A boat at 120 m keel, creeping at 1 m/s, rigged for silent running: with the seepage
    // she grows heavier and sinks.
    let deep = |tuning: Option<Tuning>| {
        let (mut state, boat) = world(tuning);
        state.bodies[boat.index()].position.y = -115.2;
        let mut events = Vec::new();
        let orders = [
            Order {
                unit: boat,
                command: Command::Depth(120.0),
            },
            Order {
                unit: boat,
                command: Command::Speed(1.0),
            },
            Order {
                unit: boat,
                command: Command::SilentRunning(true),
            },
        ];
        step(&mut state, &orders, &mut events);
        run(&mut state, 180.0);
        let water = state.damage.flooding(boat);
        run(&mut state, 1620.0);
        (water, -state.bodies[boat.index()].position.y)
    };
    let (dry, stock_depth) = deep(None);
    let seepage = Tuning {
        silent_seepage: Some(SilentSeepage {
            depth: 100.0,
            rate: opensh_sim::damage::SILENT_SEEPAGE_RATE,
        }),
        ..Tuning::default()
    };
    let (wet, tuned_depth) = deep(Some(seepage));
    eprintln!(
        "silent at 120 m: flooding after 3 min stock {dry:.4}, seepage {wet:.4}; depth after \
         30 min stock {stock_depth:.1} m, seepage {tuned_depth:.1} m"
    );
    assert_eq!(dry, 0.0);
    assert!(wet > 0.0);
    // She sinks until the crew pumps anyway (20 m past the ordered depth, `physics`); her
    // planes hold her against part of the water (twoteam/diving_spec_two_team.md 3.1 (A),
    // round 4: about 9 m deeper after 30 min).
    assert!(
        tuned_depth > stock_depth + 5.0,
        "{tuned_depth} {stock_depth}"
    );
}

/// A boat at 120 m keel rigged for silent running, under OAE's depth creep (`Some`) or
/// stock (`None`), after a minute to settle.
fn silent_at_120(creep: bool) -> (SimState, UnitId) {
    use opensh_sim::tuning::SilentSeepage;
    use opensh_sim::{Command, Order};
    let tuning = creep.then(|| Tuning {
        silent_seepage: Some(SilentSeepage {
            depth: 100.0,
            rate: opensh_sim::damage::SILENT_SEEPAGE_RATE,
        }),
        silent_depth_creep: true,
        ..Tuning::default()
    });
    let (mut state, boat) = world(tuning);
    state.bodies[boat.index()].position.y = -115.2;
    let orders = [
        Command::Depth(120.0),
        Command::Speed(1.0),
        Command::SilentRunning(true),
    ]
    .map(|command| Order {
        unit: boat,
        command,
    });
    step(&mut state, &orders, &mut Vec::new());
    run(&mut state, 60.0);
    (state, boat)
}

fn order(state: &mut SimState, boat: UnitId, command: opensh_sim::Command) {
    let o = opensh_sim::Order {
        unit: boat,
        command,
    };
    step(state, &[o], &mut Vec::new());
}

#[test]
fn silent_creep_blow_leaves_the_gauge_reading() {
    use opensh_sim::Command;
    for creep in [false, true] {
        let (mut state, boat) = silent_at_120(creep);
        let before = state.physics.helm(boat).ordered_depth;
        let y0 = state.bodies[boat.index()].position.y;
        order(&mut state, boat, Command::BlowBallast);
        run(&mut state, 60.0);
        let gauge = state.physics.helm(boat).ordered_depth;
        let risen = state.bodies[boat.index()].position.y - y0;
        eprintln!("creep {creep}: gauge {before:.1} -> {gauge:.1} m, risen {risen:.1} m");
        // The blow works either way.
        assert!(risen > 5.0);
        if creep {
            // The gauge keeps the crept depth (it may creep on a few ticks).
            assert!((gauge - before).abs() < 0.05, "{gauge} {before}");
            // The next depth order sets the gauge again.
            order(&mut state, boat, Command::Depth(50.0));
            assert_eq!(state.physics.helm(boat).ordered_depth, 50.0);
        } else {
            assert_eq!(gauge, 0.0);
        }
    }
}

/// At up to 1.8 kt every shallower depth order is put back to the crept depth; a deeper
/// one is taken (twoteam/diving_spec_two_team.md 11.5 (A?)).
#[test]
fn silent_creep_refuses_a_shallower_order() {
    use opensh_sim::Command;
    for creep in [false, true] {
        let (mut state, boat) = silent_at_120(creep);
        let speed = state.bodies[boat.index()].speed / opensh_sim::physics::KNOT;
        let gauge = state.physics.helm(boat).ordered_depth;
        order(&mut state, boat, Command::Depth(gauge - 2.0));
        let after = state.physics.helm(boat).ordered_depth;
        if creep {
            assert!(speed <= 1.8, "{speed}");
            assert!((after - gauge).abs() < 0.01, "{after} {gauge}");
            order(&mut state, boat, Command::Depth(gauge - 20.0));
            assert!(state.physics.helm(boat).ordered_depth > gauge - 0.01);
            order(&mut state, boat, Command::Depth(gauge + 5.0));
            assert!((state.physics.helm(boat).ordered_depth - (gauge + 5.0)).abs() < 0.01);
        } else {
            assert_eq!(after, gauge - 2.0);
        }
    }
}
