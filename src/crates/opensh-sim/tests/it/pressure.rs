//! Pressure damage (twoteam/diving_spec_two_team.md 8.2, 8.3 (A)): the effective crush depth
//! is 10 m plus the rest of the hull's own crush depth (the `.zon`'s, here the stand-in
//! class's `MaxDepth` 300 m) times the hull's remaining strength; the hull wears from seven
//! tenths of it at the centre of gravity (the keel datum less `gc_height`, the stand-in's
//! half its 4.8 m draught), in a straight line to the `CrashSpeed` share at the
//! crush depth with no further factor (`documentation/simulation/damage.md`, "Crush depth";
//! the stand-in is lost in about 41 s at 300 m and 30 s at 350 m, the stock VIIC with its
//! 346 m about 59 s and 39 s, the spec's 57 and 39). The observed figures (stock VIIC: safe
//! to about 240 m, 3½–4 min at 300 m, about 2 min at 350 m) disagree; they are printed
//! beside ours, not asserted (open).

use crate::common::boat_class;
use glam::DVec3;
use opensh_sim::damage::{CRUSH_FLOOR_DEPTH, CRUSH_START};
use opensh_sim::physics::vertical::gc_height;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, TICKS_PER_SECOND, UnitId, UnitKind, step,
};

/// The stand-in's gauge datum: her keel below the reference point (the default depths'
/// `keel`).
const DATUM: f64 = 4.5;

fn boat() -> (SimState, UnitId) {
    let mut s = SimState::new(3);
    let class = s.add_class(boat_class());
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
        s.bodies[id.index()].position.y = -(keel - DATUM);
        step(s, &[], &mut events);
        if s.damage.integrity(id) <= 0.0 || !s.units[id.index()].alive {
            return (Some(k as f64 / TICKS_PER_SECOND as f64), events);
        }
    }
    (None, events)
}

/// Keel depth whose centre of gravity (the boat's `gc_height` above the keel datum) is at
/// `centre`.
fn keel_for(s: &SimState, id: UnitId, centre: f64) -> f64 {
    match &s.class_of(id).params {
        ClassParams::Submarine(p) => centre + gc_height(p),
        _ => unreachable!("a boat"),
    }
}

#[test]
fn healthy_hull_wears_from_seven_tenths_of_its_crush_depth() {
    let (mut s, id) = boat();
    let crush = s.damage.crush_depth(id).unwrap();
    assert!((crush - 300.0).abs() < 1e-9, "{crush}");
    let start = CRUSH_START * crush;
    let keel = keel_for(&s, id, start - 2.0);
    let (lost, events) = hold(&mut s, id, keel, 300.0);
    assert!(lost.is_none());
    assert!(s.damage.integrity(id) > 0.999, "{}", s.damage.integrity(id));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::CrushDepth { .. }))
    );
    let (mut s, id) = boat();
    let keel = keel_for(&s, id, start + 10.0);
    hold(&mut s, id, keel, 60.0);
    assert!(s.damage.integrity(id) < 1.0);
}

#[test]
fn time_to_loss_at_300_and_350_m() {
    let (mut s, id) = boat();
    let (t300, events) = hold(&mut s, id, 300.0, 3600.0);
    let t300 = t300.expect("lost at 300 m");
    let (mut s, id) = boat();
    let (t350, _) = hold(&mut s, id, 350.0, 3600.0);
    let t350 = t350.expect("lost at 350 m");
    println!(
        "time to loss: 300 m {t300:.0} s, 350 m {t350:.0} s (observed in the original stock \
         game: about 210-240 s and 120 s)"
    );
    assert!(t350 < t300, "{t350} {t300}");
    assert!((35.0..48.0).contains(&t300), "{t300}");
    assert!((25.0..35.0).contains(&t350), "{t350}");
    // The crew hears the hull: a crush-depth warning every 10 s while it wears.
    let warnings = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::CrushDepth { .. }))
        .count();
    assert!(warnings >= (t300 / 10.0) as usize - 1, "{warnings}");
}

#[test]
fn wear_grows_as_the_hull_weakens() {
    let (mut s, id) = boat();
    hold(&mut s, id, 300.0, 15.0);
    let a = 1.0 - s.damage.integrity(id);
    hold(&mut s, id, 300.0, 15.0);
    let b = 1.0 - s.damage.integrity(id) - a;
    println!("hull lost at 300 m: first 15 s {a:.4}, next 15 s {b:.4}");
    assert!(b > a, "{a} {b}");
    assert!(s.units[id.index()].alive);
}

#[test]
fn a_damaged_hull_is_hurt_shallower() {
    let crush = |hull: f64| CRUSH_FLOOR_DEPTH + (300.0 - CRUSH_FLOOR_DEPTH) * hull;
    // Half strength: about half the depth (spec 8.2).
    assert!((crush(0.5) - 155.0).abs() < 1e-9);
    let (mut s, id) = boat();
    hold(&mut s, id, 300.0, 20.0);
    let hull = s.damage.integrity(id);
    assert!(hull > 0.2 && hull < 0.9, "{hull}");
    let now = s.damage.crush_depth(id).unwrap();
    println!("after 20 s at 300 m: hull {hull:.3}, crush depth {now:.1} m");
    assert!((now - crush(hull)).abs() < 0.5, "{now} vs {}", crush(hull));
    // Above the start of the wear it stops.
    let before = s.damage.integrity(id);
    let keel = keel_for(&s, id, CRUSH_START * now - 2.0);
    hold(&mut s, id, keel, 60.0);
    assert!(s.damage.integrity(id) >= before - 1e-9);
}

/// OAE spreads the player boat's own crush depth once per mission by up to
/// `Tuning::crush_depth_spread` either way (twoteam/diving_spec_two_team.md 8.5 (A), round
/// 4): drawn once from the clock's hour and minute when the boat is set up, so it stays the
/// same all mission, depends on nothing else (not the seed) and stays within the share.
#[test]
fn crush_depth_spread_is_fixed_per_mission_and_within_its_share() {
    let spread = |minute: u64, seed: u64| {
        let (mut s, id) = boat();
        s.seed = seed;
        s.tick = opensh_sim::Tick(minute * 60 * opensh_sim::TICKS_PER_SECOND as u64);
        s.tuning.crush_depth_spread = Some(0.05);
        let mut events = Vec::new();
        step(&mut s, &[], &mut events);
        let first = s.damage.crush_depth(id).unwrap();
        // A minute on, the clock reads differently: the draw stays.
        for _ in 0..(61 * opensh_sim::TICKS_PER_SECOND as usize) {
            step(&mut s, &[], &mut events);
        }
        assert_eq!(s.damage.crush_depth(id).unwrap(), first);
        first
    };
    let mut seen = Vec::new();
    for minute in 0..8 {
        let first = spread(minute, 3);
        assert_eq!(spread(minute, 11), first, "the seed plays no part");
        let own = CRUSH_FLOOR_DEPTH + (300.0 - CRUSH_FLOOR_DEPTH);
        assert!((first - own).abs() <= 0.05 * 300.0 + 1e-9, "{first}");
        seen.push(first);
    }
    assert!(seen.iter().any(|&c| (c - seen[0]).abs() > 1e-6), "{seen:?}");
}
