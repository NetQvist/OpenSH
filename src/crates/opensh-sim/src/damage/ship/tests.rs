//! Tests of the ships' flooding model ([`super`]).

use super::*;

fn c2() -> ShipModel {
    ShipModel::new(
        &HullProfile {
            length: 140.5,
            beam: 19.5,
            draft: 7.8,
            height: 30.0,
            displacement: 14_225.0,
        },
        102,
        Some(1.47),
    )
}

/// One step of the flows with the hull posed at the static balance of her water (the
/// static model the body is tested against).
fn step_static(f: &mut Flood, m: &ShipModel, water: &mut [f64]) {
    f.step(m, water);
    let (sinkage, trim, list, _) = f.equilibrium(m, water);
    (f.sinkage, f.trim, f.list) = (sinkage, trim, list);
}

/// The deck rises with the sheer towards the ends, more at the bow, and holds beyond
/// them; a compartment's deck is the deck at its middle.
#[test]
fn the_deck_follows_the_sheer() {
    let m = c2();
    let mid = m.deck_at(0.0);
    assert!((mid - (m.draft + m.freeboard)).abs() < 1e-12);
    let (bow, stern) = (m.deck_at(0.5 * m.length), m.deck_at(-0.5 * m.length));
    assert!(bow > stern && stern > mid, "{bow} {stern} {mid}");
    assert_eq!(m.deck_at(m.length), bow);
    assert_eq!(m.deck(0), m.deck_at(m.centre(0)));
}

/// The compartments' weights are the static balance's: their sum sinks her as the
/// balance does, and water the zones brought is left out where asked.
#[test]
fn compartment_weights_carry_the_balance() {
    let m = c2();
    let mut f = Flood::new(&m);
    let mut water = vec![0.0; m.compartments];
    f.breach(&m, 30.0, 5.0, 10.0, 3.0, 1.0);
    let k = f.holes[0].compartment;
    water[k] = 500.0;
    let weights: Vec<_> = f.compartment_weights(&m, &water, &[]).collect();
    assert_eq!(weights.len(), 1);
    let (c, t, along, across) = weights[0];
    assert_eq!(c, k);
    assert!((along - m.centre(k)).abs() < 1e-12);
    assert!(across > 0.0, "to the holed side: {across}");
    let (sinkage, ..) = f.equilibrium(&m, &water);
    assert!((sinkage - t / (SEA_WATER * m.waterplane)).abs() < 1e-12);
    let mut skip = vec![0.0; m.compartments];
    skip[k] = 500.0;
    assert_eq!(f.compartment_weights(&m, &water, &skip).count(), 0);
}

/// A lost hull opens every compartment to the sea, half to each side, and stops the
/// pumps: water stays in an unholed compartment. Once only.
#[test]
fn a_lost_hull_opens_to_the_sea() {
    let m = c2();
    let mut f = Flood::new(&m);
    f.open_lost(&m, LOST_OPENING);
    assert!(f.lost);
    assert_eq!(f.holes.len(), 2 * m.compartments);
    let sides: f64 = f.holes.iter().map(|h| h.side * h.area).sum();
    assert!(sides.abs() < 1e-9);
    f.open_lost(&m, LOST_OPENING);
    assert_eq!(f.holes.len(), 2 * m.compartments);
    // Afloat at her floating line the holes at the keel let the sea in everywhere.
    let mut water = vec![0.0; m.compartments];
    f.step(&m, &mut water);
    assert!(water.iter().all(|w| *w > 0.0), "{water:?}");
}

#[test]
fn wall_sided_small_angles_and_loll() {
    // Small angle: tan φ ≈ lever / GM.
    let phi = wall_sided(1.0, 4.0, 0.05, 1.0);
    assert!((phi - 0.05f64.atan()).abs() < 3e-3, "{phi}");
    // Negative GM, no lever: loll at tan φ = √(−2GM/BM).
    let loll = wall_sided(-0.2, 4.0, 0.0, -1.0);
    assert!((loll + (0.1f64).sqrt().atan()).abs() < 1e-6, "{loll}");
    assert_eq!(wall_sided(1.0, 4.0, 0.0, 1.0), 0.0);
}

#[test]
fn hole_floods_to_the_outside_level() {
    let m = c2();
    let mut f = Flood::new(&m);
    let mut water = vec![0.0; m.compartments];
    f.breach(&m, 0.0, 1.0, 10.0, 3.0, 1.0);
    for _ in 0..(20 * 600) {
        step_static(&mut f, &m, &mut water);
    }
    let i = m.compartments / 2;
    let level = water[i] / m.floor(i);
    // About level with the outside water (draught + sinkage), a little list.
    assert!(
        (level - (m.draft + f.sinkage)).abs() < 0.5,
        "level {level}, sinkage {}",
        f.sinkage
    );
    assert!(f.list > 0.0 && f.list < 5.0 * DEG, "list {}", f.list);
    assert!(f.loss(&m).is_none());
}

/// A C2 flooding by zones (one zone state is enough to mark her so).
fn zoned(m: &ShipModel) -> (Flood, Vec<f64>) {
    let mut f = Flood::new(m);
    f.zones = vec![super::super::flotation::ZoneWater::default()];
    (f, vec![0.0; m.compartments])
}

#[test]
fn zone_water_goes_where_the_zone_lies() {
    let m = c2();
    let (mut f, mut water) = zoned(&m);
    let seg = m.compartment_length();
    let k = m.compartments / 2;
    let start = -m.length / 2.0 + k as f64 * seg;
    // A zone spanning compartment k and half of the next one forward.
    f.pour(&m, &mut water, [start, start + 1.5 * seg], 300.0, 1.0);
    assert!((water[k] - 200.0).abs() < 1e-9, "{water:?}");
    assert!((water[k + 1] - 100.0).abs() < 1e-9, "{water:?}");
    assert_eq!(f.lean[k], 1.0);
    assert!((f.zone_water - 300.0).abs() < 1e-9);
    // The same amount from port: the compartment's water lies half to each side.
    f.pour(&m, &mut water, [start, start + seg], 200.0, -1.0);
    assert!(f.lean[k].abs() < 1e-12, "{}", f.lean[k]);
    // A zone beyond the hull's ends: the end compartment takes it.
    let (mut f, mut water) = zoned(&m);
    f.pour(&m, &mut water, [m.length, m.length + 5.0], 50.0, 0.0);
    assert_eq!(water[m.compartments - 1], 50.0);
}

#[test]
fn a_full_compartment_passes_zone_water_on() {
    let m = c2();
    let (mut f, mut water) = zoned(&m);
    let seg = m.compartment_length();
    let k = m.compartments / 2;
    let start = -m.length / 2.0 + k as f64 * seg;
    let room = m.capacity(k);
    f.pour(&m, &mut water, [start, start + seg], room + 100.0, 1.0);
    // Full, and the rest in the next one aft (the nearer on a tie).
    assert!((water[k] - room).abs() < 1e-9);
    assert!((water[k - 1] - 100.0).abs() < 1e-9, "{water:?}");
    assert_eq!(water[k + 1], 0.0);
    assert!((f.zone_water - (room + 100.0)).abs() < 1e-9);
    // More than the whole hull holds: what does not fit is not counted.
    let (mut f, mut water) = zoned(&m);
    let all: f64 = (0..m.compartments).map(|c| m.capacity(c)).sum();
    f.pour(&m, &mut water, [start, start + seg], all + 500.0, 0.0);
    assert!((f.zone_water - all).abs() < 1e-6, "{} {all}", f.zone_water);
    assert!((water.iter().sum::<f64>() - all).abs() < 1e-6);
}

#[test]
fn pumps_leave_zone_water_and_it_lists_her_to_its_side() {
    let m = c2();
    let (mut f, mut water) = zoned(&m);
    let seg = m.compartment_length();
    let k = m.compartments / 2;
    let start = -m.length / 2.0 + k as f64 * seg;
    f.pour(&m, &mut water, [start, start + seg], 400.0, 1.0);
    for _ in 0..(20 * 300) {
        step_static(&mut f, &m, &mut water);
    }
    assert!((water.iter().sum::<f64>() - 400.0).abs() < 1e-6);
    assert!(f.list > 0.0, "list {}", f.list);
    // Water the pumps may clear goes; the zones' stays.
    water[k] += 50.0;
    for _ in 0..(20 * 3600) {
        step_static(&mut f, &m, &mut water);
    }
    let left = water.iter().sum::<f64>();
    assert!((400.0 - 1e-6..450.0).contains(&left), "{left}");
    // To port it lists her the other way.
    let (mut f, mut water) = zoned(&m);
    f.pour(&m, &mut water, [start, start + seg], 400.0, -1.0);
    for _ in 0..(20 * 300) {
        step_static(&mut f, &m, &mut water);
    }
    assert!(f.list < 0.0, "list {}", f.list);
}
