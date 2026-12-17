//! More aircraft for a large target: step 3.4 of `AirStrike.cfg`'s session ("add more
//! aircraft probabilistically for a large target", *data*: the step only, no values).
//! OpenSH's rule (*ours*, `documentation/open-values.md`): the target's size class under the
//! data's contact sizes (`Contacts.cfg` `Single` / `Small` / `Medium` / `Large Contact Min
//! Size`, [`ContactSizes`]) gives that many more rolls (single 0, small 1, medium 2, large
//! 3), each sending one more aircraft of the launch's type with the launch's own chance, no
//! more in all than the base has of that type. The boat alone is a single target: only
//! sessions at reported ships send more. The extra aircraft fly as the launch's wingmen
//! ([`AirLaunch::count`], [`wingmen`]).

use opensh_core::coords::WorldPos;
use opensh_sim::mission::mis::MisUnit;

use super::{AirLaunch, NAVAL_RAID_SIZE};
use crate::rng::{Purpose, Roll};
use crate::world::reports::{ContactSize, ContactSizes};

/// Metres between a flight's aircraft at take-off, abreast (*ours*: the data's smallest
/// group `Spacing`, 300 m, `notes/formats/mis/sections.md`).
pub const WINGMAN_SPACING_M: f64 = 300.0;

/// Extra rolls for a target of `ships` ships under the data's contact `sizes`.
pub fn extra_rolls(sizes: &ContactSizes, ships: usize) -> u32 {
    match sizes.size(ships) {
        ContactSize::Single => 0,
        ContactSize::Small => 1,
        ContactSize::Medium => 2,
        ContactSize::Large => 3,
    }
}

/// How the base lies to the target: what grows a raid.
#[derive(Debug, Clone, Copy)]
pub struct Reach {
    /// Distance from the base to the target (m).
    pub distance_m: f64,
    /// Radius of action of the aircraft type (m).
    pub radius_m: f64,
    /// The target lies within about 50 km of an enemy naval base.
    pub near_enemy_naval_base: bool,
}

/// How many aircraft a launch of session `session` from base `base` sends at a target of
/// `ships` ships (twoteam/behaviour_spec_two_team.md 4.7 (A)): near an enemy naval base
/// [`NAVAL_RAID_SIZE`] (8-12, the squadron's size no bound); otherwise from 1 up to the
/// squadron's size `available`, growing with the target group (its size class, 0..3 of 3)
/// and how close the base is (`1 - distance / radius`), each a half of the share of the
/// squadron the draw may reach (*guess*: the specification gives no formula).
pub fn raid_size(
    seed: u64,
    session: i64,
    base: u32,
    sizes: &ContactSizes,
    ships: usize,
    reach: Reach,
    available: u32,
) -> u32 {
    let roll = Roll::new(
        seed,
        Purpose::AirLaunch,
        &[session as u64, u64::from(base), 1],
    );
    if reach.near_enemy_naval_base {
        let (lo, hi) = NAVAL_RAID_SIZE;
        return lo + (roll.unit(0) * f64::from(hi - lo + 1)) as u32;
    }
    let group = f64::from(extra_rolls(sizes, ships)) / 3.0;
    let close = (1.0 - reach.distance_m / reach.radius_m.max(1.0)).clamp(0.0, 1.0);
    let share = 0.5 * (group + close);
    let spare = f64::from(available.max(1) - 1);
    let top = (spare * share).floor();
    (1 + (roll.unit(1) * (top + 1.0)) as u32).min(available.max(1))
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

    #[test]
    fn a_large_convoy_brings_more_rolls_than_a_single_ship() {
        let sizes = ContactSizes::default();
        assert_eq!(extra_rolls(&sizes, 1), 0);
        assert_eq!(extra_rolls(&sizes, sizes.small), 1);
        assert_eq!(extra_rolls(&sizes, sizes.large + 5), 3);
    }

    #[test]
    fn a_raid_near_an_enemy_naval_base_is_8_to_12_and_others_grow_with_the_target() {
        let sizes = ContactSizes::default();
        let far = |near| Reach {
            distance_m: 1.0e6,
            radius_m: 1.7e6,
            near_enemy_naval_base: near,
        };
        for session in 0..30 {
            let n = raid_size(1, session, 0, &sizes, 1, far(true), 3);
            assert!((8..=12).contains(&n), "{n}");
        }
        // No bigger than the squadron elsewhere; a single ship far away draws more rarely than
        // a large convoy near the base.
        let mean = |ships, reach| {
            (0..200)
                .map(|s| f64::from(raid_size(2, s, 0, &sizes, ships, reach, 10)))
                .sum::<f64>()
                / 200.0
        };
        let near = Reach {
            distance_m: 1.0e5,
            ..far(false)
        };
        let (small, big) = (mean(1, far(false)), mean(sizes.large + 5, near));
        assert!(small >= 1.0 && big > small && big <= 10.0, "{small} {big}");
    }
}
