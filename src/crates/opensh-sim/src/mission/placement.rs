//! Random placement of a mission's units and waypoints at load (`RandStartRadius` of groups
//! and units, waypoint `Radius`; design: `documentation/simulation/missions.md`, "Missions").
//!
//! Every radius reads as kilometres (*Likely*, the campaign's reading of the same keys,
//! `opensh_campaign::campaign::RADIUS_UNIT_M`). A point is drawn evenly over the disc. Draws
//! are a pure hash of the scenario seed and what is placed (group index, unit index,
//! waypoint index), so a mission loads identically for one seed (and a save's rebuild
//! places everything where it was) and differently for another.

use opensh_core::rng::{splitmix64, unit_f64};

use super::mis::{MisFile, MisUnit};

/// Metres per kilometre of the radii.
const KM: f64 = 1000.0;

/// What a draw places (keeps the draws independent).
#[derive(Clone, Copy)]
#[repr(u64)]
enum Purpose {
    /// A group's start (`[Group N] RandStartRadius`).
    Group = 1,
    /// A unit's start (`RandStartRadius`).
    Unit = 2,
    /// A waypoint (`Radius`).
    Waypoint = 3,
}

/// An even point in a disc of `radius` metres for `seed`, `purpose` and identity words:
/// (east, north) metres.
fn in_disc(seed: u64, purpose: Purpose, ids: &[u64], radius: f64) -> (f64, f64) {
    if radius.is_nan() || radius <= 0.0 {
        return (0.0, 0.0);
    }
    let mut h = splitmix64(splitmix64(seed ^ crate::rng::seed_key::PLACEMENT) ^ purpose as u64);
    for &id in ids {
        h = splitmix64(h ^ id);
    }
    let r = radius * unit_f64(h).sqrt();
    let a = std::f64::consts::TAU * unit_f64(splitmix64(h ^ 1));
    (r * a.sin(), r * a.cos())
}

/// Moves `unit` (and nothing else) by (east, north) metres.
fn shift(unit: &mut MisUnit, (east, north): (f64, f64)) {
    unit.long += east;
    unit.lat += north;
}

/// Places `unit` (identity `ids`) inside its start radius and each of its waypoints inside
/// the waypoint's radius; the radii are spent (set to 0). Returns whether anything moved.
fn place_unit(unit: &mut MisUnit, seed: u64, ids: [u64; 2]) -> bool {
    let mut moved = false;
    if unit.start_radius_km > 0.0 {
        shift(
            unit,
            in_disc(seed, Purpose::Unit, &ids, unit.start_radius_km * KM),
        );
        unit.start_radius_km = 0.0;
        moved = true;
    }
    for (k, w) in unit.waypoints.iter_mut().enumerate() {
        if w.radius > 0.0 {
            let (e, n) = in_disc(
                seed,
                Purpose::Waypoint,
                &[ids[0], ids[1], k as u64],
                w.radius * KM,
            );
            w.long += e;
            w.lat += n;
            w.radius = 0.0;
            moved = true;
        }
    }
    moved
}

/// `file` with every random radius applied for `seed`: a group's start moves whole by its
/// own start radius (its units keep their stations; the waypoints stay, as the campaign
/// places its groups); then each unit's start by its own start radius; then each waypoint
/// by its radius. A group member without waypoints follows its command unit's placed path
/// (the loader's station keeping), so a group keeps one path. Returns the placed file and
/// the number of units moved.
pub fn scatter(file: &MisFile, seed: u64) -> (MisFile, usize) {
    let mut placed = file.clone();
    let mut moved = 0;
    for (g, group) in placed.groups.iter_mut().enumerate() {
        let g = g as u64 + 1;
        let offset = in_disc(seed, Purpose::Group, &[g], group.start_radius_km * KM);
        let group_moved = group.start_radius_km > 0.0;
        group.start_radius_km = 0.0;
        for (u, unit) in group.units.iter_mut().enumerate() {
            if group_moved {
                shift(unit, offset);
            }
            moved += usize::from(place_unit(unit, seed, [g, u as u64 + 1]) || group_moved);
        }
    }
    for (u, unit) in placed.units.iter_mut().enumerate() {
        moved += usize::from(place_unit(unit, seed, [0, u as u64 + 1]));
    }
    (placed, moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::mis::{MisGroup, MisWaypoint};

    fn unit(radius: f64, wp_radius: f64) -> MisUnit {
        MisUnit {
            class: "X".into(),
            long: 1000.0,
            lat: 2000.0,
            start_radius_km: radius,
            waypoints: vec![MisWaypoint {
                long: 5000.0,
                lat: 6000.0,
                radius: wp_radius,
                ..MisWaypoint::default()
            }],
            ..MisUnit::default()
        }
    }

    #[test]
    fn scatter_stays_inside_the_radii_and_repeats_per_seed() {
        let file = MisFile {
            units: vec![unit(2.0, 0.5), unit(0.0, 0.0)],
            ..MisFile::default()
        };
        let (a, moved) = scatter(&file, 7);
        let (b, _) = scatter(&file, 7);
        let (c, _) = scatter(&file, 8);
        assert_eq!(moved, 1);
        assert_eq!(a, b);
        assert_ne!(a.units[0].long, c.units[0].long);
        let u = &a.units[0];
        assert!((u.long - 1000.0).hypot(u.lat - 2000.0) <= 2000.0);
        assert!(u.long != 1000.0 || u.lat != 2000.0);
        let w = &u.waypoints[0];
        assert!((w.long - 5000.0).hypot(w.lat - 6000.0) <= 500.0);
        assert_eq!((u.start_radius_km, w.radius), (0.0, 0.0));
        assert_eq!(a.units[1], file.units[1]);
    }

    #[test]
    fn a_group_moves_whole() {
        let file = MisFile {
            groups: vec![MisGroup {
                name: "G".into(),
                start_radius_km: 3.0,
                units: vec![unit(0.0, 0.0), {
                    let mut m = unit(0.0, 0.0);
                    m.long += 500.0;
                    m.waypoints.clear();
                    m
                }],
                ..MisGroup::default()
            }],
            ..MisFile::default()
        };
        let (p, moved) = scatter(&file, 3);
        assert_eq!(moved, 2);
        let (l, m) = (&p.groups[0].units[0], &p.groups[0].units[1]);
        assert!((m.long - l.long - 500.0).abs() < 1e-9 && (m.lat - l.lat).abs() < 1e-9);
        let (de, dn) = (l.long - 1000.0, l.lat - 2000.0);
        assert!(de.hypot(dn) <= 3000.0 && de.hypot(dn) > 0.0);
        assert_eq!(l.waypoints, file.groups[0].units[0].waypoints);
    }
}
