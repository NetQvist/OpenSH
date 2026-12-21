//! The shove of a torpedo hit on synthetic hulls.

use super::*;
use crate::physics::params::LONG_TON;
use crate::physics::{HullDims, ShipParams};
use crate::state::{Body, Side, UnitClass, UnitKind};

/// A stock-like C2 freighter's hull (140.5 × 19.5 m, 7.8 m, 14 225 t).
fn c2() -> ShipParams {
    ShipParams {
        hull: HullDims {
            length: 140.5,
            beam: 19.5,
            draught: 7.8,
        },
        mass: 14_225.0e3,
        unit_type: 102,
        ..ShipParams::default()
    }
}

/// A small merchant (78.3 × 10.6 m, 6.8 m, 2 325 t).
fn small() -> ShipParams {
    ShipParams {
        hull: HullDims {
            length: 78.3,
            beam: 10.6,
            draught: 6.8,
        },
        mass: 2_325.0e3,
        unit_type: 102,
        ..ShipParams::default()
    }
}

/// A state with one stopped ship of `p` at the origin heading north, settled for a second.
fn ship(p: ShipParams) -> (SimState, UnitId) {
    let mut state = SimState::new(5);
    let class = state.add_class(UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: ClassParams::Ship(p),
    });
    let id = state.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    run(&mut state, 20);
    (state, id)
}

fn run(state: &mut SimState, ticks: usize) {
    let mut events = Vec::new();
    for _ in 0..ticks {
        crate::step::step(state, &[], &mut events);
    }
}

/// The stock warhead's impulse (`Detonating.impulse` 2000 on the data's scale).
const WARHEAD: f64 = 2000.0;

/// A torpedo running east strikes the port side of a ship heading north, `forward` m
/// forward of her reference point and 6 m under her floating line.
fn hit_port(state: &mut SimState, id: UnitId, forward: f64) {
    let b = state.bodies[id.index()];
    let beam = match &state.class_of(id).params {
        ClassParams::Ship(p) => p.hull.beam,
        _ => unreachable!(),
    };
    let point = b.position + b.forward() * forward - starboard(b.heading) * (0.5 * beam)
        + DVec3::new(0.0, -6.0, 0.0);
    torpedo_hit(state, id, point, std::f64::consts::FRAC_PI_2, WARHEAD);
}

/// A hit on the port side of a stopped C2 pushes her to starboard, along the torpedo's path,
/// by the impulse over her mass in long tons; the push below her centre of gravity rolls
/// her keel away from the hit (port side down); forward of amidships it turns her bow to
/// starboard. The kick then lifts her struck side and heaves her up.
#[test]
fn a_hit_abeam_shoves_a_stopped_c2_away_and_rolls_her() {
    let (mut state, id) = ship(c2());
    let i = id.index();
    assert!(state.damage.ship_load(id).is_some(), "she rides her body");
    let before = (state.physics.rows[i].roll_rate, state.bodies[i].turn_rate);
    assert_eq!(state.physics.rows[i].sway, 0.0);
    hit_port(&mut state, id, 30.0);
    let row = state.physics.rows[i];
    let expected = WARHEAD / (14_225.0e3 / LONG_TON);
    assert!(
        (row.sway - expected).abs() < 1e-12,
        "{} {expected}",
        row.sway
    );
    assert!(
        row.roll_rate < before.0,
        "port side down: {}",
        row.roll_rate
    );
    assert!(state.bodies[i].turn_rate > before.1, "bow to starboard");
    // She moves off to starboard and lists to port.
    run(&mut state, 5);
    let b = state.bodies[i];
    assert!(b.position.x > 0.0 && b.roll < 0.0, "{b:?}");
    assert!(b.vertical_speed.abs() < 1e-3, "no heave before the kick");
    // The kick (0.3 s after the first shove): her port side up, her hull up.
    run(&mut state, 3);
    let (rate, heave) = (
        state.physics.rows[i].roll_rate,
        state.bodies[i].vertical_speed,
    );
    assert!(heave > 0.01, "{heave}");
    assert!(rate > -1e-6, "{rate}");
}

/// The kick acts once at 0.3 s and the second shove once at 1 s, counted from the step the
/// first shove first moves her; then nothing is left to come, and the second shove adds
/// the first's push again.
#[test]
fn the_kick_and_the_second_shove_act_once_at_their_times() {
    let (mut state, id) = ship(c2());
    let mut twin = state.clone();
    twin.tunables.set(Tunable::HitSecondShove, 0.0).unwrap();
    let t0 = state.tick.0;
    hit_port(&mut state, id, 0.0);
    hit_port(&mut twin, id, 0.0);
    assert_eq!(state.physics.pending_shoves(id), 2);
    assert_eq!(twin.physics.pending_shoves(id), 1);
    let ats: Vec<u64> = state.physics.shoves.iter().map(|s| s.at.0).collect();
    assert_eq!(ats, [t0 + 1 + 6, t0 + 1 + 20]);
    // The steps of ticks t0 ..= t0 + 6: nothing yet; the step of t0 + 7 kicks.
    run(&mut state, 7);
    assert_eq!(state.physics.pending_shoves(id), 2);
    run(&mut state, 1);
    assert_eq!(state.physics.pending_shoves(id), 1);
    run(&mut state, 13);
    assert_eq!(state.physics.pending_shoves(id), 1);
    run(&mut twin, 21);
    let gap = state.physics.rows[id.index()].sway - twin.physics.rows[id.index()].sway;
    assert!(gap.abs() < 1e-12, "the same until the second shove: {gap}");
    run(&mut state, 1);
    run(&mut twin, 1);
    assert_eq!(state.physics.pending_shoves(id), 0);
    let first = WARHEAD / (14_225.0e3 / LONG_TON);
    let gap = state.physics.rows[id.index()].sway - twin.physics.rows[id.index()].sway;
    assert!((gap - first).abs() < 0.05 * first, "{gap} vs {first}");
    // Nothing more comes: the gap only dies away.
    run(&mut state, 40);
    run(&mut twin, 40);
    let later = state.physics.rows[id.index()].sway - twin.physics.rows[id.index()].sway;
    assert!(later < gap, "{later} {gap}");
}

/// A save between the hit and the second shove keeps the pushes to come: the loaded state
/// moves on as the one never saved, to the bit; one that lost them does not.
#[test]
fn a_save_between_the_hit_and_the_second_shove_keeps_it() {
    use opensh_save::json;
    let (mut state, id) = ship(c2());
    hit_port(&mut state, id, 20.0);
    run(&mut state, 10);
    assert_eq!(state.physics.pending_shoves(id), 1);
    let text = json::to_text(&json::to_value(&state.physics));
    let mut loaded = state.clone();
    loaded.physics.shoves.clear();
    let mut lost = loaded.clone();
    json::load_into(
        &mut loaded.physics,
        &opensh_save::parse_value(&text).unwrap(),
    )
    .unwrap();
    assert_eq!(loaded.physics.shoves, state.physics.shoves);
    for s in [&mut state, &mut loaded, &mut lost] {
        run(s, 30);
    }
    let i = id.index();
    assert!(crate::physics::tick::same_bits(
        &state.bodies[i],
        &loaded.bodies[i]
    ));
    assert_eq!(state.physics.rows[i], loaded.physics.rows[i]);
    assert!(lost.physics.rows[i].sway < state.physics.rows[i].sway);
}

/// The same hit moves a small merchant more than a C2: sway, turn, roll and heave all
/// scale with the hull's mass and inertia.
#[test]
fn a_heavy_ship_moves_less_than_a_light_one() {
    let shoved = |p: ShipParams| {
        let (mut state, id) = ship(p);
        let (r0, t0) = (
            state.physics.rows[id.index()].roll_rate,
            state.bodies[id.index()].turn_rate,
        );
        hit_port(&mut state, id, 20.0);
        let row = state.physics.rows[id.index()];
        let turn = state.bodies[id.index()].turn_rate - t0;
        let roll = row.roll_rate - r0;
        run(&mut state, 8);
        (
            row.sway,
            turn,
            roll,
            state.bodies[id.index()].vertical_speed,
        )
    };
    let heavy = shoved(c2());
    let light = shoved(small());
    eprintln!("heavy {heavy:?}, light {light:?}");
    assert!(light.0 > 2.0 * heavy.0, "sway");
    assert!(light.1 > 2.0 * heavy.1 && heavy.1 > 0.0, "turn");
    assert!(light.2.abs() > 2.0 * heavy.2.abs(), "roll");
    assert!(light.3 > heavy.3 && heavy.3 > 0.0, "heave");
}

/// A boat struck by a torpedo takes the same pushes: she sways along the path, and the kick
/// lifts her; a torpedo without an impulse pushes nothing.
#[test]
fn a_struck_boat_is_shoved_and_a_torpedo_without_impulse_is_not() {
    let mut state = SimState::new(9);
    let class = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0 * LONG_TON,
                ..ShipParams::default()
            },
            submerged_mass: 865.0 * LONG_TON,
            ..SubmarineParams::default()
        }),
    });
    let id = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        false,
        Body {
            position: DVec3::new(0.0, -50.0, 0.0),
            ..Body::default()
        },
    );
    run(&mut state, 20);
    let point = state.bodies[id.index()].position + DVec3::new(-3.1, -1.0, 0.0);
    torpedo_hit(&mut state, id, point, 0.0, 0.0);
    assert_eq!(state.physics.pending_shoves(id), 0);
    assert_eq!(state.physics.sway(id), 0.0);
    let mut twin = state.clone();
    twin.tunables.set(Tunable::HitKick, 0.0).unwrap();
    for s in [&mut state, &mut twin] {
        torpedo_hit(s, id, point, std::f64::consts::FRAC_PI_2, WARHEAD);
    }
    let expected = WARHEAD / 865.0;
    assert!((state.physics.sway(id) - expected).abs() < 1e-9);
    assert_eq!(state.physics.pending_shoves(id), 2);
    run(&mut state, 8);
    run(&mut twin, 8);
    let (up, without) = (
        state.bodies[id.index()].vertical_speed,
        twin.bodies[id.index()].vertical_speed,
    );
    assert!(up > without, "the kick lifts her: {up} {without}");
}
