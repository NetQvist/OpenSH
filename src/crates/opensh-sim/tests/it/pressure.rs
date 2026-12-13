//! Pressure damage below the crush depth, fitted to the owner's figures (2026-12-12; stock
//! Type VIIC, `MaxDepth` 300 m): no damage on a healthy hull until about 240 m; holding
//! 300 m she lasts 3½–4 min, at 350 m about 2 min; at about 80 % hull the damage starts at
//! about 195 m, at half hull about 125 m (`documentation/simulation/damage.md`, "Damage").

use glam::DVec3;
use opensh_sim::damage::{CRUSH_LOSS, CRUSH_ONSET};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, TICKS_PER_SECOND, UnitClass, UnitId, UnitKind,
    step,
};

/// Keel below the reference point of the default depths (stock VIIC `SurfaceDepth`).
const SURFACE: f64 = 5.8;

fn boat() -> (SimState, UnitId) {
    let mut s = SimState::new(3);
    let class = s.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        }),
    });
    let id = s.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(0.0, -50.0, 0.0),
            ..Body::default()
        },
    );
    (s, id)
}

/// Holds the boat's keel at `keel` m (pinned; physics would not take her there) until the
/// hull breaks or `limit` s pass; returns the seconds to the break (`None`: held) and the
/// events.
fn hold(s: &mut SimState, id: UnitId, keel: f64, limit: f64) -> (Option<f64>, Vec<SimEvent>) {
    let mut events = Vec::new();
    let ticks = (limit * TICKS_PER_SECOND as f64) as usize;
    for k in 0..ticks {
        s.bodies[id.index()].position.y = -(keel - SURFACE);
        step(s, &[], &mut events);
        if s.damage.integrity(id) <= 0.0 || !s.units[id.index()].alive {
            return (Some(k as f64 / TICKS_PER_SECOND as f64), events);
        }
    }
    (None, events)
}

#[test]
fn healthy_hull_is_safe_to_240_m() {
    let (mut s, id) = boat();
    let crush = s.damage.crush_depth(id).unwrap();
    assert!((crush - 240.0).abs() < 1e-9, "{crush}");
    let (lost, events) = hold(&mut s, id, 238.0, 600.0);
    assert!(lost.is_none());
    assert!(s.damage.integrity(id) > 0.999, "{}", s.damage.integrity(id));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::CrushDepth { .. }))
    );
}

#[test]
fn time_to_loss_at_300_and_350_m() {
    let (mut s, id) = boat();
    let (t300, events) = hold(&mut s, id, 300.0, 600.0);
    let t300 = t300.expect("lost at 300 m");
    let (mut s, id) = boat();
    let (t350, _) = hold(&mut s, id, 350.0, 600.0);
    let t350 = t350.expect("lost at 350 m");
    println!("time to loss: 300 m {t300:.0} s, 350 m {t350:.0} s");
    assert!((210.0..=240.0).contains(&t300), "{t300}");
    assert!((105.0..=135.0).contains(&t350), "{t350}");
    // The crew hears the hull: a crush-depth warning every 10 s while below it.
    let warnings = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::CrushDepth { .. }))
        .count();
    assert!(warnings >= 20, "{warnings}");
}

#[test]
fn wear_is_gradual_then_lost_at_once() {
    let (mut s, id) = boat();
    // Half-way to the break at 300 m she is worn but whole.
    let (lost, _) = hold(&mut s, id, 300.0, 110.0);
    assert!(lost.is_none());
    let mid = s.damage.integrity(id);
    assert!((0.2..0.95).contains(&mid), "{mid}");
    assert!(s.units[id.index()].alive);
}

#[test]
fn a_damaged_hull_is_hurt_shallower() {
    let onset = |hull: f64| 300.0 * (CRUSH_ONSET - CRUSH_LOSS * (1.0 - hull));
    // The owner: about 195 m at 80 % hull, about 125 m at half hull.
    assert!((onset(0.8) - 195.0).abs() < 3.0, "{}", onset(0.8));
    assert!((onset(0.5) - 125.0).abs() < 3.0, "{}", onset(0.5));
    // In the simulation: wear the hull at depth, then read the crush depth back.
    let (mut s, id) = boat();
    hold(&mut s, id, 300.0, 90.0);
    let hull = s.damage.integrity(id);
    let crush = s.damage.crush_depth(id).unwrap();
    println!("after 90 s at 300 m: hull {hull:.3}, crush depth {crush:.1} m");
    assert!(
        (crush - onset(hull)).abs() < 0.5,
        "{crush} vs {}",
        onset(hull)
    );
    // Above the new crush depth the wear stops.
    let before = s.damage.integrity(id);
    hold(&mut s, id, crush - 2.0, 60.0);
    assert!(s.damage.integrity(id) >= before - 1e-9);
}
