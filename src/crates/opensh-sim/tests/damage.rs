//! Damage: torpedo hits, explosions, flooding, sinking motion (synthetic scenarios).

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId, UnitKind, step,
};

/// A stock-like small merchant: 78.3 × 10.6 m, draught 6.8 m, 2325 t.
fn small_merchant() -> UnitClass {
    ship_class("small merchant", 78.3, 10.6, 6.8, 2325.0)
}

fn ship_class(name: &str, length: f64, beam: f64, draught: f64, tonnes: f64) -> UnitClass {
    UnitClass {
        name: name.into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length,
                beam,
                draught,
            },
            mass: tonnes * 1000.0,
            ..ShipParams::default()
        }),
    }
}

fn scenario(seed: u64, class: UnitClass) -> (SimState, UnitId) {
    let mut state = SimState::new(seed);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(class);
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, 0.0, 3000.0),
            ..Body::default()
        },
    );
    let target = state.spawn(
        "target",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    (state, target)
}

/// A torpedo-sized contact hit: `TorpedoHit` plus `Explosion` at the same point, as the
/// weapons module emits them. The torpedo id is the target's (no torpedo unit needed).
fn torpedo_hit(state: &SimState, target: UnitId, along: f64, charge: f64) -> Vec<SimEvent> {
    let body = state.bodies[target.index()];
    let position = body.position + body.forward() * along + DVec3::new(0.0, -4.0, 0.0);
    vec![
        SimEvent {
            tick: state.tick,
            kind: SimEventKind::TorpedoHit {
                torpedo: target,
                target,
                position,
            },
        },
        SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion {
                position,
                strength: charge,
            },
        },
    ]
}

/// Runs `seconds` and returns the events.
fn run(state: &mut SimState, seconds: f64, mut events: Vec<SimEvent>) -> Vec<SimEvent> {
    let ticks = (seconds * 20.0).round() as u64;
    for _ in 0..ticks {
        step(state, &[], &mut events);
    }
    events
}

fn sunk_at(events: &[SimEvent], unit: UnitId) -> Option<f64> {
    events.iter().find_map(|e| match e.kind {
        SimEventKind::Sunk { unit: u } if u == unit => Some(e.tick.seconds()),
        _ => None,
    })
}

#[test]
fn torpedo_sinks_small_merchant_in_minutes() {
    let (mut state, target) = scenario(1, small_merchant());
    let hit = torpedo_hit(&state, target, 0.0, 2000.0);
    let events = run(&mut state, 600.0, hit);
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Damaged { unit, integrity } if unit == target && integrity < 1.0
    )));
    // One torpedo breaks a hull this small (hit points 6 × 2325^(2/3) ≈ 1050 < 2000): it
    // loses its buoyancy in well under a minute and a half, then founders.
    let sunk = sunk_at(&events, target).expect("merchant sinks");
    assert!((20.0..=90.0).contains(&sunk), "lost after {sunk} s");
    assert!(!state.units[target.index()].alive);
    let body = state.bodies[target.index()];
    let height = state.damage.hull(target).unwrap().height;
    assert!(
        body.position.y + height < 0.0,
        "wreck still shows: {body:?}"
    );
}

#[test]
fn sinking_motion_ends_below_surface() {
    let (mut state, target) = scenario(2, small_merchant());
    let hit = torpedo_hit(&state, target, 20.0, 2000.0);
    let mut events = run(&mut state, 1.0, hit);
    let mut went_under = None;
    for _ in 0..(20 * 1200) {
        step(&mut state, &[], &mut events);
        let b = state.bodies[target.index()];
        if went_under.is_none() && b.position.y + state.damage.hull(target).unwrap().height < 0.0 {
            went_under = Some(state.tick.seconds());
        }
    }
    let sunk = sunk_at(&events, target).unwrap();
    let under = went_under.unwrap();
    eprintln!("small merchant: buoyancy lost {sunk:.1} s, under water {under:.1} s");
    assert!(
        under > sunk && under < sunk + 300.0,
        "sunk {sunk} s, under {under} s"
    );
    let b = state.bodies[target.index()];
    assert_eq!(b.position.y, -opensh_sim::damage::WRECK_REST_DEPTH);
    assert!(b.pitch < 0.0, "a bow hit sinks by the bow: {b:?}");
    assert!(b.speed.abs() < 1e-6);
}

#[test]
fn small_far_explosion_does_nothing() {
    let (mut state, target) = scenario(3, small_merchant());
    let boom = vec![SimEvent {
        tick: state.tick,
        kind: SimEventKind::Explosion {
            position: DVec3::new(200.0, -5.0, 0.0),
            strength: 100.0,
        },
    }];
    let events = run(&mut state, 60.0, boom);
    assert!(!events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Damaged { .. } | SimEventKind::Sunk { .. }
    )));
    assert_eq!(state.damage.integrity(target), 1.0);
    assert_eq!(state.damage.flooding(target), 0.0);
}

#[test]
fn large_cargo_ship_needs_two_torpedoes() {
    let c3 = || ship_class("cargo", 150.0, 21.0, 9.0, 7900.0);
    // One hit: floods, settles, stays afloat (seed chosen without a critical hit).
    let (mut state, target) = scenario(4, c3());
    let hit = torpedo_hit(&state, target, 30.0, 2000.0);
    let events = run(&mut state, 900.0, hit);
    assert!(sunk_at(&events, target).is_none());
    let f = state.damage.flooding(target);
    assert!(f > 0.3 && f < 1.0, "flooding {f}");
    assert!(state.bodies[target.index()].position.y < 0.0, "settles");
    // Two hits apart: sinks.
    let (mut state, target) = scenario(4, c3());
    let mut hits = torpedo_hit(&state, target, 40.0, 2000.0);
    hits.extend(torpedo_hit(&state, target, -40.0, 2000.0));
    let events = run(&mut state, 900.0, hits);
    assert!(sunk_at(&events, target).is_some());
}

#[test]
fn two_close_hits_sink_a_loaded_c2_freighter_within_fifteen_minutes() {
    // About the slice merchant: 140 m, 14 900 t. Two torpedoes into the same spot flood the
    // same compartments, but together they break the hull (history: nearly every ship hit
    // twice sank; about 70 % of the ships sunk went down within 15 minutes).
    let c2 = || ship_class("c2", 140.0, 19.2, 8.5, 14_900.0);
    let (mut state, target) = scenario(5, c2());
    let mut hits = torpedo_hit(&state, target, 10.0, 2000.0);
    hits.extend(torpedo_hit(&state, target, 10.0, 2000.0));
    let mut events = run(&mut state, 1.0, hits);
    let mut under = None;
    for _ in 0..(20 * 900) {
        step(&mut state, &[], &mut events);
        let b = state.bodies[target.index()];
        if under.is_none() && b.position.y + state.damage.hull(target).unwrap().height < 0.0 {
            under = Some(state.tick.seconds());
        }
    }
    let sunk = sunk_at(&events, target).expect("sinks");
    let under = under.expect("goes under");
    eprintln!("C2 two hits: buoyancy lost {sunk:.1} s, under water {under:.1} s");
    assert!(
        sunk < 120.0 && under < 900.0,
        "sunk {sunk} s, under {under} s"
    );
    // One hit alone: it floods and settles but stays afloat (seed without a critical hit).
    let (mut state, target) = scenario(5, c2());
    let hit = torpedo_hit(&state, target, 10.0, 2000.0);
    let events = run(&mut state, 900.0, hit);
    assert!(sunk_at(&events, target).is_none());
}

#[test]
fn damage_is_deterministic() {
    let play = |seed| {
        let (mut state, target) = scenario(seed, small_merchant());
        let hit = torpedo_hit(&state, target, 10.0, 2000.0);
        let events = run(&mut state, 400.0, hit);
        (Snapshot::capture(&state), events)
    };
    assert_eq!(play(9), play(9));
}
