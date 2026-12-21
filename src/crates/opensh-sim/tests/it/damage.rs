//! Damage: torpedo hits, explosions, flooding, sinking motion (synthetic scenarios).

use crate::common::target_scenario as scenario;
use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId, step};

/// A stock-like small merchant: 78.3 × 10.6 m, draught 6.8 m, 2325 t.
fn small_merchant() -> UnitClass {
    ship_class("small merchant", 78.3, 10.6, 6.8, 2325.0)
}

fn ship_class(name: &str, length: f64, beam: f64, draught: f64, tonnes: f64) -> UnitClass {
    typed_class(name, length, beam, draught, tonnes, -1, 0.0)
}

/// A ship class with a cfg `UnitType` and `gc_height` (KG).
fn typed_class(
    name: &str,
    length: f64,
    beam: f64,
    draught: f64,
    tonnes: f64,
    unit_type: i32,
    kg: f64,
) -> UnitClass {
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
            gc_height: kg,
            unit_type,
            ..ShipParams::default()
        }),
    }
}

/// What happened to a ship after hits: loss time and mode, time the mast went under (s
/// after the first hit).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Outcome {
    lost: Option<f64>,
    mode: Option<opensh_sim::damage::LossMode>,
    under: Option<f64>,
}

/// Hits `class` with torpedoes at `hits` (metres from midships, forward +; all to
/// starboard) and runs `seconds`, printing the posture every `every` seconds.
fn timeline(seed: u64, class: UnitClass, hits: &[f64], seconds: f64, every: f64) -> Outcome {
    let name = class.name.clone();
    let (mut state, target) = scenario(seed, class);
    let mut events = Vec::new();
    for &along in hits {
        events.extend(torpedo_hit(&state, target, along, 2000.0));
    }
    let start = state.tick.seconds();
    let mut under = None;
    let ticks = (seconds * 20.0).round() as u64;
    for k in 0..ticks {
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds() - start;
        let b = state.bodies[target.index()];
        if under.is_none() && b.position.y + state.damage.hull(target).unwrap().height < 0.0 {
            under = Some(t);
        }
        if every > 0.0 && k % (every * 20.0) as u64 == 0 {
            // The body's pose (her flooding, and its posture, go once she is released).
            let gm = state.damage.posture(target).map_or(f64::NAN, |p| p.gm);
            eprintln!(
                "{name} t {t:6.0} s  flood {:.2}  sink {:5.2} m  trim {:5.1}  list {:5.1}  GM {gm:5.2}  {:?}",
                state.damage.flooding(target),
                -b.position.y,
                b.pitch.to_degrees(),
                b.roll.to_degrees(),
                state
                    .damage
                    .compartments(target)
                    .iter()
                    .map(|f| (f * 100.0).round())
                    .collect::<Vec<_>>()
            );
        }
    }
    let out = Outcome {
        lost: sunk_at(&events, target).map(|s| s - start),
        mode: state.damage.loss_mode(target),
        under,
    };
    eprintln!("{name}: {out:?}");
    out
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
    // One torpedo breaks a hull this small (hit points 6 × 2325^(2/3) ≈ 1050 < 2000): the
    // open hull floods within a minute and the wreck is under water within 3 minutes
    // (history: small and dense-cargo ships went in 1–3 min).
    let sunk = sunk_at(&events, target).expect("merchant sinks");
    assert!(sunk <= 60.0, "lost after {sunk} s");
    assert_eq!(
        state.damage.loss_mode(target),
        Some(opensh_sim::damage::LossMode::Break)
    );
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
fn a_wreck_at_rest_gives_back_its_rows_and_changes_nothing() {
    let (mut state, target) = scenario(2, small_merchant());
    let mut kept = state.clone();
    kept.set_keep_spent(true);
    let mut ea = torpedo_hit(&state, target, 20.0, 2000.0);
    let mut eb = ea.clone();
    let mut rest = None;
    for k in 0..(20 * 1200) {
        step(&mut state, &[], &mut ea);
        step(&mut kept, &[], &mut eb);
        if k % 200 == 0 {
            assert_eq!(
                Snapshot::capture(&state),
                Snapshot::capture(&kept),
                "tick {k}"
            );
        }
        let u = &state.units[target.index()];
        if rest.is_none() && u.released {
            rest = Some(state.tick.seconds());
            // Released only once her wreck lies still.
            let b = state.bodies[target.index()];
            assert_eq!(b.position.y, -opensh_sim::damage::WRECK_REST_DEPTH);
        }
    }
    assert_eq!(ea, eb);
    let sunk = sunk_at(&ea, target).expect("sunk");
    let rest = rest.expect("released at rest");
    eprintln!("lost {sunk:.1} s, released {rest:.1} s");
    assert!(rest > sunk);
    let u = &state.units[target.index()];
    // Still in play (her group has not left): drawn where she lies, with her loss.
    assert!(!u.alive && !u.removed);
    assert_eq!(state.bodies[target.index()], kept.bodies[target.index()]);
    assert_eq!(
        state.damage.loss_mode(target),
        kept.damage.loss_mode(target)
    );
    // Her compartments and fire zones are gone; kept without the release.
    assert!(state.damage.compartments(target).is_empty());
    assert!(state.fire.zones(target).is_empty());
    assert!(!kept.damage.compartments(target).is_empty());
    assert!(!kept.fire.zones(target).is_empty());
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

/// Stock-like hulls (dimensions, mass, `gc_height` and `UnitType` as the stock data gives
/// them; `documentation/simulation/physics-review-ships.md`) against the review's sinking-time table.
fn stock_like(name: &str) -> UnitClass {
    match name {
        "C2" => typed_class(name, 140.5, 19.5, 7.8, 14_225.0, 102, 6.5),
        "Liberty" => typed_class(name, 147.0, 18.1, 5.8, 11_000.0, 102, 5.3),
        "small ore ship" => typed_class(name, 78.3, 10.6, 6.8, 2325.0, 102, 4.4),
        "T2 tanker" => typed_class(name, 152.7, 18.8, 9.5, 21_880.0, 101, 8.0),
        "liner" => typed_class(name, 199.0, 28.3, 12.6, 24_000.0, 103, 12.0),
        "corvette" => typed_class(name, 60.6, 9.7, 3.5, 950.0, 1, 3.5),
        "destroyer" => typed_class(name, 115.0, 14.0, 4.9, 2325.0, 4, 3.0),
        "battleship" => typed_class(name, 244.0, 36.0, 8.5, 35_900.0, 11, 7.5),
        _ => unreachable!(),
    }
}

fn every() -> f64 {
    std::env::var("EVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

/// The sinking times that a simulated hour or two settles, one hull per thread: each bound
/// is checked over the shortest run that can decide it (a ship not lost by 10 minutes was
/// not lost before them).
#[test]
fn sinking_times_by_type_follow_history() {
    use opensh_sim::damage::LossMode::*;
    let e = every();
    let cases: [(&str, &[f64], f64); 8] = [
        ("small ore ship", &[0.0], 600.0),
        ("C2", &[10.0], 600.0),
        ("Liberty", &[40.0], 600.0),
        ("corvette", &[0.0], 900.0),
        ("destroyer", &[0.0], 900.0),
        ("liner", &[60.0, 75.0], 7300.0),
        ("battleship", &[-40.0, 0.0, 40.0], 1200.0),
        ("battleship", &[-60.0, -20.0, 20.0, 60.0], 1200.0),
    ];
    let o = opensh_testkit::par_map(&cases, |&(name, hits, seconds)| {
        timeline(5, stock_like(name), hits, seconds, e)
    });
    // Dense cargo: under water within 1–3 min.
    assert!(
        o[0].under.is_some_and(|t| (40.0..=180.0).contains(&t)),
        "{:?}",
        o[0]
    );
    // Laden general cargo, one hit: survives or sinks within about 10–30 min.
    assert!(o[1].lost.is_none_or(|t| t > 600.0), "{:?}", o[1]);
    assert!(o[2].lost.is_none_or(|t| t > 600.0), "{:?}", o[2]);
    // Small escorts hit amidships break and sink within 1–5 min.
    for (name, o) in ["corvette", "destroyer"].into_iter().zip(&o[3..5]) {
        assert!(
            o.mode == Some(Break) && o.under.is_some_and(|t| t <= 300.0),
            "{name}: {o:?}"
        );
    }
    // Liner: two forward hits sink her by the bow (history about 1 h).
    assert!(
        o[5].mode == Some(PlungeBow) && o[5].lost.is_some_and(|t| (600.0..=7200.0).contains(&t)),
        "{:?}",
        o[5]
    );
    // A battleship goes down after three or four hits on one side, in minutes: capsized,
    // or broken where a magazine's explosion (twoteam/behaviour_spec_two_team.md 6.8: strength
    // from the zone's box) tears the keel.
    for o in &o[6..] {
        assert!(
            matches!(o.mode, Some(Capsize | Break))
                && o.under.is_some_and(|t| (120.0..=900.0).contains(&t)),
            "{o:?}"
        );
    }
}

/// The long sinking times: a tanker floats for hours on one hit, a liner is lost after one
/// only in hours.
#[test]
#[ignore = "slow: 4 and 16 simulated hours"]
fn stress_damage_sinking_times_of_tanker_and_liner() {
    let e = every();
    let o = opensh_testkit::par_map(&[("T2 tanker", 4.0), ("liner", 16.0)], |&(name, hours)| {
        timeline(5, stock_like(name), &[0.0], hours * 3600.0, e)
    });
    assert!(o[0].lost.is_none(), "{:?}", o[0]);
    assert!(o[1].lost.is_some_and(|t| t > 3600.0), "{:?}", o[1]);
}

#[test]
fn flooding_ship_lists_to_the_hit_side_and_trims_by_the_holed_end() {
    let (mut state, target) = scenario(5, stock_like("C2"));
    let hit = torpedo_hit(&state, target, 40.0, 2000.0);
    let _ = run(&mut state, 120.0, hit);
    let p = state.damage.posture(target).unwrap();
    let b = state.bodies[target.index()];
    let snap = Snapshot::capture(&state);
    let view = snap.unit(target).unwrap();
    // The list follows the holed side, the bow goes down, and the body and the snapshot
    // carry the posture.
    assert!(p.list.abs() > 1f64.to_radians(), "{p:?}");
    assert!(p.trim < 0.0, "bow down: {p:?}");
    assert_eq!(
        (b.pitch, b.roll, -b.position.y),
        (p.trim, p.list, p.sinkage)
    );
    assert_eq!((view.pitch, view.roll), (p.trim, p.list));
    assert!(view.loss.is_none() && view.alive);
}
