//! Per-data-set tuning (`opensh_sim::tuning`) on synthetic scenarios (no original data):
//! stock defaults change nothing; each tuned value reaches its system.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::tuning::{StormReload, Tuning};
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
        storm_reload: Some(StormReload {
            wind: 15.0,
            depth: 16.0,
        }),
        ..Tuning::default()
    };
    state.set_tuning(t);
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
            .filter(|&k| opensh_sim::weapons::wave_depth_fault(state, UnitId(k), depth) > 0.0)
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
        .map(|k| opensh_sim::weapons::wave_depth_fault(&state, UnitId(k), 2.0))
        .find(|&e| e > 0.0)
        .unwrap();
    assert_eq!(extra, 23.0);
    // Only with the realism switch.
    realism.dud_torpedoes = false;
    state.set_realism(realism);
    assert_eq!(fails(&state, 2.0), 0);
}
