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

use super::AirLaunch;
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

/// How many aircraft a launch of session `session` from base `base` sends at a target of
/// `ships` ships: 1 plus the extra rolls won at `chance`, at most `available`.
pub fn flight_size(
    seed: u64,
    session: i64,
    base: u32,
    sizes: &ContactSizes,
    ships: usize,
    chance: f64,
    available: u32,
) -> u32 {
    let roll = Roll::new(
        seed,
        Purpose::AirLaunch,
        &[session as u64, u64::from(base), 1],
    );
    let won = (0..extra_rolls(sizes, ships))
        .filter(|&k| roll.unit(u64::from(k)) < chance)
        .count() as u32;
    (1 + won).min(available.max(1))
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
    fn a_flight_grows_with_the_target_and_is_capped_by_the_base() {
        let sizes = ContactSizes::default();
        // A sure chance: every extra roll is won.
        assert_eq!(flight_size(1, 3, 0, &sizes, 1, 1.0, 10), 1);
        assert_eq!(flight_size(1, 3, 0, &sizes, 40, 1.0, 10), 4);
        assert_eq!(flight_size(1, 3, 0, &sizes, 40, 1.0, 2), 2);
        // No chance: the launch's one aircraft.
        assert_eq!(flight_size(1, 3, 0, &sizes, 40, 0.0, 10), 1);
    }
}
