//! Several player boats in one state (multiplayer, ADR 0025), on synthetic scenarios: each
//! boat has its crew, its contacts, its attention and its own snapshot, and a run is
//! deterministic.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::snapshot::SnapshotCache;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId, UnitKind, step,
};

/// Two player boats 60 km apart (`a` at the origin, `b` east of it), each with a stopped
/// small merchant 4 km north of it (`ma`, `mb`), both crewed.
struct Pack {
    state: SimState,
    a: UnitId,
    b: UnitId,
    ma: UnitId,
    mb: UnitId,
}

const APART: f64 = 60_000.0;

fn pack(seed: u64) -> Pack {
    let mut state = SimState::new(seed);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "small merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            ..ShipParams::default()
        }),
    });
    let at = |x: f64, z: f64| Body {
        position: DVec3::new(x, 0.0, z),
        heading: std::f64::consts::FRAC_PI_2,
        ..Body::default()
    };
    let a = state.spawn(
        "a",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        at(0.0, 0.0),
    );
    let ma = state.spawn(
        "ma",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        at(0.0, -4000.0),
    );
    let b = state.spawn(
        "b",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        at(APART, 0.0),
    );
    let mb = state.spawn(
        "mb",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        at(APART, -4000.0),
    );
    for boat in [a, b] {
        state.crew.assign(boat, crate::crew::crew());
    }
    Pack {
        state,
        a,
        b,
        ma,
        mb,
    }
}

fn run(state: &mut SimState, seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], &mut events);
    }
    events
}

#[test]
fn every_flagged_unit_is_a_player_boat() {
    let p = pack(5);
    assert_eq!(p.state.player(), Some(p.a));
    assert_eq!(p.state.players().collect::<Vec<_>>(), [p.a, p.b]);
    assert!(p.state.is_player(p.b) && !p.state.is_player(p.ma));
}

#[test]
fn each_boat_sees_its_own_merchant_and_is_told() {
    let mut p = pack(5);
    let events = run(&mut p.state, 60.0);
    let targets = |boat| -> Vec<UnitId> {
        p.state
            .sensors
            .contacts_of(boat)
            .iter()
            .map(|c| c.target)
            .collect()
    };
    // The far boat's merchant is in play (`detail`) and seen: not only the first boat's.
    assert_eq!(targets(p.a), [p.ma]);
    assert_eq!(targets(p.b), [p.mb]);
    // Each contact raises attention for its own boat.
    let told = |boat: UnitId, target: UnitId| {
        events.iter().any(|e| {
            matches!(e.kind, SimEventKind::Attention {
                boat: b,
                reason: opensh_sim::AttentionReason::EnemyContact { target: t },
                ..
            } if b == boat && t == target)
        })
    };
    assert!(told(p.a, p.ma) && told(p.b, p.mb));
    assert!(!told(p.a, p.mb) && !told(p.b, p.ma));
    let only_b = opensh_sim::attention::limit_where(&events, |b| b == p.b);
    assert_eq!(only_b, Some(opensh_sim::attention::ENEMY_DETECTED));
}

#[test]
fn each_boat_gets_its_own_snapshot() {
    let mut p = pack(5);
    run(&mut p.state, 60.0);
    let mut cache = SnapshotCache::default();
    let sa = Snapshot::capture_for(&p.state, &mut cache, Some(p.a));
    let sb = Snapshot::capture_for(&p.state, &mut cache, Some(p.b));
    assert_eq!(sa.player.as_ref().map(|v| v.id), Some(p.a));
    assert_eq!(sb.player.as_ref().map(|v| v.id), Some(p.b));
    assert_eq!(sa.contacts, p.state.sensors.contacts_of(p.a));
    assert_eq!(sb.contacts, p.state.sensors.contacts_of(p.b));
    assert_ne!(sa.contacts, sb.contacts);
    // The plain capture is the first boat's; no viewer, no player view.
    let plain = Snapshot::capture(&p.state);
    assert_eq!(plain.player.as_ref().map(|v| v.id), Some(p.a));
    assert_eq!(plain.contacts, sa.contacts);
    let none = Snapshot::capture_for(&p.state, &mut cache, None);
    assert!(none.player.is_none() && none.contacts.is_empty());
    // A sunk viewer (an observer) still has its view, of the wreck.
    p.state.units[p.b.index()].alive = false;
    let wreck = Snapshot::capture_for(&p.state, &mut cache, Some(p.b));
    assert_eq!(wreck.player.as_ref().map(|v| v.id), Some(p.b));
}

#[test]
fn both_crews_work() {
    let mut p = pack(5);
    let fatigue = |s: &SimState, boat: UnitId| -> f64 {
        s.crew
            .get(boat)
            .unwrap()
            .members
            .iter()
            .map(|m| m.fatigue)
            .sum()
    };
    let before = [fatigue(&p.state, p.a), fatigue(&p.state, p.b)];
    run(&mut p.state, 300.0);
    let after = [fatigue(&p.state, p.a), fatigue(&p.state, p.b)];
    assert!(after[0] > before[0], "{before:?} -> {after:?}");
    assert!(after[1] > before[1], "{before:?} -> {after:?}");
    // The same crews on the same boats: the same fatigue.
    assert!((after[0] - after[1]).abs() < 1e-9, "{after:?}");
}

#[test]
fn a_two_boat_run_is_deterministic() {
    let trace = || {
        let mut p = pack(9);
        let events = run(&mut p.state, 90.0);
        let mut cache = SnapshotCache::default();
        format!(
            "{:?}\n{:?}\n{:?}\n{:?}",
            events,
            Snapshot::capture_for(&p.state, &mut cache, Some(p.a)),
            Snapshot::capture_for(&p.state, &mut cache, Some(p.b)),
            p.state.bodies,
        )
    };
    let (one, two) = (trace(), trace());
    assert!(one == two, "two runs differ");
}
