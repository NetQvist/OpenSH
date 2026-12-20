//! The size of a raid and its wingmen: step 3.4 of `AirStrike.cfg`'s session ("add more
//! aircraft probabilistically for a large target", *data*: the step only, no values). The
//! rule (*reference*): the target's group size and how far the aircraft reach past the target
//! set the most a raid may hold, a draw takes a share of it, and a raid at a target whose
//! side has a naval base within 50 km of the player's boat is 8–12 aircraft.

use opensh_core::coords::WorldPos;
use opensh_sim::mission::mis::MisUnit;

use super::{AirLaunch, NAVAL_RAID_SIZE};

/// Metres between a flight's aircraft at take-off, abreast (*ours*: the data's smallest
/// group `Spacing`, 300 m, `notes/formats/mis/sections.md`).
pub const WINGMAN_SPACING_M: f64 = 300.0;
/// The group term of a raid, fewest and most: half the target's group, held to this range
/// (*reference*).
pub const RAID_GROUP_TERM: (u32, u32) = (4, 12);

/// What sets a raid's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Raid {
    /// Units in the target's group (1 alone).
    pub group: u32,
    /// Radius of action r of the squadron's aircraft (m).
    pub radius_m: f64,
    /// Distance d from the base to the target (m).
    pub distance_m: f64,
    /// The base's rating modifier (`AirStrike.cfg`).
    pub rating: f64,
    /// Aircraft in the squadron.
    pub squadron: u32,
    /// A naval base of the target's side lies within 50 km of the player's boat
    /// ([`super::AirCover::naval_base_near`]).
    pub near_naval_base: bool,
    /// `Night Modifier` when the session is at night.
    pub night: Option<f64>,
}

impl Raid {
    /// The most aircraft the raid may hold away from a naval base:
    /// n = clamp(group / 2, 4, 12) (whole numbers), max = floor(n × ceil(3 (r − d) / r + 1)
    /// × rating) (*reference*).
    pub fn most(&self) -> u32 {
        let (lo, hi) = RAID_GROUP_TERM;
        let n = (self.group / 2).clamp(lo, hi);
        let r = self.radius_m.max(1.0);
        let reach = (3.0 * (r - self.distance_m) / r + 1.0).ceil().max(0.0);
        (f64::from(n) * reach * self.rating).floor().max(0.0) as u32
    }
}

/// The aircraft a raid sends for the draw `u` in `[0, 1)` (*reference*): near a naval base
/// of the target's side 8–12 ([`NAVAL_RAID_SIZE`], the squadron's size no bound); otherwise
/// max(1, floor(u × [`Raid::most`])), at most the squadron's aircraft. At night the size is
/// multiplied by `Night Modifier` and truncated again, never under one (*ours*: the floor of
/// one).
pub fn raid_size(raid: &Raid, u: f64) -> u32 {
    let u = u.clamp(0.0, 1.0 - f64::EPSILON);
    let size = if raid.near_naval_base {
        let (lo, hi) = NAVAL_RAID_SIZE;
        (lo + (u * f64::from(hi - lo + 1)) as u32).min(hi)
    } else {
        ((u * f64::from(raid.most())) as u32)
            .max(1)
            .min(raid.squadron.max(1))
    };
    match raid.night {
        Some(k) => ((f64::from(size) * k) as u32).max(1),
        None => size,
    }
}

/// The wingmen of `leader` (the launch's aircraft unit) for a flight of `launch.count`:
/// copies abreast to starboard at [`WINGMAN_SPACING_M`], without waypoints (an air group's
/// members fly the leader's route shifted by their start offset, `opensh_sim::mission`).
pub fn wingmen(launch: &AirLaunch, leader: &MisUnit) -> Vec<MisUnit> {
    let heading = leader.heading_deg.to_radians();
    // Starboard of the heading, in mission metres (east, north).
    let (east, north) = (heading.cos(), -heading.sin());
    (1..launch.count.max(1))
        .map(|k| {
            let d = WINGMAN_SPACING_M * f64::from(k);
            let at = WorldPos::from_mission(leader.long + east * d, leader.lat + north * d, 0.0);
            let [long, lat, _] = at.to_mission();
            MisUnit {
                section: format!("{} wingman {k}", leader.section),
                name: format!("{} {}", leader.name, k + 1),
                long,
                lat,
                waypoints: Vec::new(),
                ..leader.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raid() -> Raid {
        Raid {
            group: 1,
            radius_m: 2_000_000.0,
            distance_m: 1_000_000.0,
            rating: 0.5,
            squadron: 20,
            near_naval_base: false,
            night: None,
        }
    }

    #[test]
    fn the_most_a_raid_holds_follows_group_reach_and_rating() {
        // A lone boat: n = 4; reach ceil(3 × 0.5 + 1) = 3; 4 × 3 × 0.5 = 6.
        assert_eq!(raid().most(), 6);
        // A convoy of 30: n = 12; at the edge of the radius ceil(1) = 1; × 1.0 = 12.
        let edge = Raid {
            group: 30,
            distance_m: 2_000_000.0,
            rating: 1.0,
            ..raid()
        };
        assert_eq!(edge.most(), 12);
        // A group of 9: n = 4 (9 / 2 = 4); at the base ceil(4) = 4; × 0.35 → floor(5.6) = 5.
        let near = Raid {
            group: 9,
            distance_m: 0.0,
            rating: 0.35,
            ..raid()
        };
        assert_eq!(near.most(), 5);
    }

    #[test]
    fn raid_size_draws_a_share_at_least_one_and_at_most_the_squadron() {
        let r = raid();
        assert_eq!(raid_size(&r, 0.0), 1);
        assert_eq!(raid_size(&r, 0.5), 3);
        assert_eq!(raid_size(&r, 0.99), 5);
        let small = Raid { squadron: 2, ..r };
        assert_eq!(raid_size(&small, 0.99), 2);
        // Night × 0.5: 5 → 2; a single aircraft stays one.
        let night = Raid {
            night: Some(0.5),
            ..r
        };
        assert_eq!(raid_size(&night, 0.99), 2);
        assert_eq!(raid_size(&night, 0.0), 1);
    }

    #[test]
    fn near_a_naval_base_a_raid_is_8_to_12_whatever_the_squadron() {
        let r = Raid {
            near_naval_base: true,
            squadron: 3,
            ..raid()
        };
        assert_eq!(raid_size(&r, 0.0), 8);
        assert_eq!(raid_size(&r, 0.999), 12);
        for k in 0..50 {
            let n = raid_size(&r, f64::from(k) / 50.0);
            assert!((8..=12).contains(&n), "{n}");
        }
        // At night × 0.3: 12 → 3.
        let night = Raid {
            night: Some(0.3),
            ..r
        };
        assert_eq!(raid_size(&night, 0.999), 3);
    }
}
