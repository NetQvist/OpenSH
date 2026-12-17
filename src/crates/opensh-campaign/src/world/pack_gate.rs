//! When a wolfpack may form on a convoy report (OAE and GWX): the packs' own documents give
//! the rules but no numbers (`notes/content/mods/`), the data carries none, so the numbers
//! are the two-team specification's (twoteam/behaviour_spec_two_team.md 4.14 (A), never
//! observed; `documentation/open-values/`):
//! - never before 20 August 1940 or from 30 September 1943, and only half as likely before
//!   14 July 1942 and from 30 April 1943 (steps, not a fade);
//! - never when the convoy speed the player estimated and reported is above 13 kt (the
//!   boat's own speed does not count), within three days of the last pack, or in a storm
//!   (the wind of [`super::PackRules::storm_wind`]);
//! - at most four boats, which appear about 25 km from the convoy.
//!
//! The chance by sea area, in steps: 80 % in about 42 to 67 degrees north and 12 to 50 degrees
//! west, 40 % in about 27 to 42 degrees north at the same longitudes, none elsewhere, so a
//! report from the Mediterranean or the Baltic never brings a pack (twoteam/
//! behaviour_spec_two_team.md 4.14 (A); the position is the player boat's, A?); it multiplies
//! the window's chance ([`zone_chance`]). The open-sea rule of [`super::OpenSea`] (the packs'
//! documents) stays besides it (`documentation/open-values/`).
//!
//! The boats' places are measured from the player's boat: 25 km out on the entered course
//! plus and minus 12 and plus and minus 37 degrees ([`places`]).

use opensh_core::coords::{GeoPos, WorldPos};

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// The first day a pack may form (twoteam/behaviour_spec_two_team.md 4.14 (A): 20 August
/// 1940; the packs count 30-day months).
pub const WINDOW_START: (i32, u32, u32) = (1940, 8, 20);
/// The first day no pack forms any more (twoteam/behaviour_spec_two_team.md 4.14 (A):
/// from 30 September 1943).
pub const WINDOW_END: (i32, u32, u32) = (1943, 9, 30);
/// The first day of the full chance (twoteam/behaviour_spec_two_team.md 4.14 (A): the
/// chance is halved up to 14 July 1942).
pub const FULL_FROM: (i32, u32, u32) = (1942, 7, 14);
/// The last day of the full chance (the chance is halved again from 30 April 1943).
pub const FULL_UNTIL: (i32, u32, u32) = (1943, 4, 30);
/// The chance factor in the halved parts of the window (twoteam/behaviour_spec_two_team.md
/// 4.14 (A)).
pub const HALVED: f64 = 0.5;
/// No pack when the convoy speed the player estimated is faster (knots; twoteam/
/// behaviour_spec_two_team.md 4.14 (A): above 13 kt, the whole number the report carries).
pub const MAX_SPEED_KN: f64 = 13.0;
/// Minutes after a pack formed before the next may (spec: three days).
pub const COOLDOWN_MIN: f64 = 3.0 * 24.0 * 60.0;
/// Most boats in a pack (twoteam/behaviour_spec_two_team.md 4.14 (A): four, not five).
pub const MAX_BOATS: usize = 4;
/// A pack's boats appear this far from the player's boat (map metres; twoteam/
/// behaviour_spec_two_team.md 4.14 (A): 25 km).
pub const APPEAR_M: f64 = 25_000.0;
/// The bearings of the four places from the player's boat, in degrees from the convoy
/// course the player entered (twoteam/behaviour_spec_two_team.md 4.14 (A): plus and minus 12
/// and plus and minus 37; all four are tried, fewer boats appear only when fewer wait).
pub const PLACE_OFFSETS_DEG: [f64; 4] = [12.0, -12.0, 37.0, -37.0];
/// The longitudes of both chance zones, west to east (degrees; twoteam/
/// behaviour_spec_two_team.md 4.14 (A): the open Atlantic, 12 to 50 degrees west).
pub const ZONE_LON: (f64, f64) = (-50.0, -12.0);
/// The northern zone's latitudes (degrees) and its chance: about 42 to 67 north, 80 %
/// (twoteam/behaviour_spec_two_team.md 4.14 (A)).
pub const ZONE_NORTH: ((f64, f64), f64) = ((42.0, 67.0), 0.8);
/// The southern zone's latitudes and chance: about 27 to 42 north, 40 % (twoteam/
/// behaviour_spec_two_team.md 4.14 (A)).
pub const ZONE_SOUTH: ((f64, f64), f64) = ((27.0, 42.0), 0.4);

/// What the gate reads at the player's boat.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PackConditions {
    /// Wind speed (m/s).
    pub wind: f64,
    /// Where the boat is: the sea area's chance reads it.
    pub at: GeoPos,
}

/// The chance (0..=1) of the sea area `at`: [`ZONE_NORTH`], [`ZONE_SOUTH`] or none (a step
/// at each edge).
pub fn zone_chance(at: GeoPos) -> f64 {
    if at.lon < ZONE_LON.0 || at.lon > ZONE_LON.1 {
        return 0.0;
    }
    let inside = |(lo, hi): (f64, f64)| at.lat >= lo && at.lat < hi;
    if inside(ZONE_NORTH.0) {
        ZONE_NORTH.1
    } else if inside(ZONE_SOUTH.0) {
        ZONE_SOUTH.1
    } else {
        0.0
    }
}

/// The four places of a pack's boats: [`APPEAR_M`] from `boat` on the bearings `course_deg`
/// plus [`PLACE_OFFSETS_DEG`] (the convoy course the player entered, or the report's).
pub fn places(boat: WorldPos, course_deg: f64) -> [WorldPos; 4] {
    PLACE_OFFSETS_DEG.map(|a| boat.travel((course_deg + a).rem_euclid(360.0), APPEAR_M))
}

/// The chance (0..=1) that a pack forms on `t` by the window alone: none outside it, half
/// in its early and late parts, full between ([`FULL_FROM`], [`FULL_UNTIL`]).
pub fn window_chance(t: CampaignTime) -> f64 {
    let day = |(y, m, d): (i32, u32, u32)| CampaignTime::from_ymd_hm(y, m, d, 0, 0);
    let (Some(start), Some(end), Some(from), Some(until)) = (
        day(WINDOW_START),
        day(WINDOW_END),
        day(FULL_FROM),
        day(FULL_UNTIL),
    ) else {
        return 0.0;
    };
    if t < start || t >= end {
        0.0
    } else if t < from || t >= until {
        HALVED
    } else {
        1.0
    }
}

/// Whether a pack may form on the report at `t`: `last_pack` is when the previous pack
/// formed, `estimated_kn` the convoy speed the player's report carries (`None`: another
/// boat's report, no speed rule; the whole knots as sent), `roll_id` identifies the order
/// for the chance (the window's times the sea area's).
pub fn may_form(
    seed: u64,
    t: CampaignTime,
    last_pack: Option<CampaignTime>,
    now: PackConditions,
    storm_wind: f64,
    estimated_kn: Option<f64>,
    roll_id: u64,
) -> bool {
    if estimated_kn.is_some_and(|kn| kn.trunc() > MAX_SPEED_KN) {
        return false;
    }
    if now.wind >= storm_wind {
        return false;
    }
    if last_pack.is_some_and(|p| (t.minutes_since(p) as f64) < COOLDOWN_MIN) {
        return false;
    }
    Roll::new(seed, Purpose::PackWindow, &[roll_id]).unit(0)
        < window_chance(t) * zone_chance(now.at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> CampaignTime {
        CampaignTime::from_ymd_hm(y, m, d, 12, 0).unwrap()
    }

    #[test]
    fn window_and_refusals() {
        assert_eq!(window_chance(day(1940, 8, 19)), 0.0);
        assert_eq!(window_chance(day(1940, 8, 20)), HALVED, "opens in a step");
        assert_eq!(window_chance(day(1941, 6, 1)), HALVED);
        assert_eq!(window_chance(day(1942, 7, 14)), 1.0);
        assert_eq!(window_chance(day(1942, 12, 1)), 1.0);
        assert_eq!(window_chance(day(1943, 5, 1)), HALVED);
        assert_eq!(window_chance(day(1943, 9, 30)), 0.0);
        let calm = PackConditions {
            wind: 5.0,
            at: GeoPos::new(-30.0, 50.0, 0.0),
        };
        let t = day(1942, 12, 1);
        assert!(may_form(1, t, None, calm, 13.9, Some(9.0), 0));
        assert!(
            may_form(1, t, None, calm, 13.9, Some(13.9), 0),
            "13 kt as sent"
        );
        assert!(!may_form(1, t, None, calm, 13.9, Some(14.0), 0));
        assert!(may_form(1, t, None, calm, 13.9, None, 0));
        let storm = PackConditions { wind: 20.0, ..calm };
        assert!(!may_form(1, t, None, storm, 13.9, Some(9.0), 0));
        let last = Some(day(1942, 11, 29));
        assert!(!may_form(1, t, last, calm, 13.9, Some(9.0), 0));
        assert!(may_form(
            1,
            t,
            Some(day(1942, 11, 27)),
            calm,
            13.9,
            Some(9.0),
            0
        ));
        assert_eq!(MAX_BOATS, 4);
    }

    #[test]
    fn the_sea_areas_and_the_places() {
        let at = |lon, lat| GeoPos::new(lon, lat, 0.0);
        assert_eq!(zone_chance(at(-30.0, 50.0)), 0.8);
        assert_eq!(zone_chance(at(-30.0, 35.0)), 0.4);
        assert_eq!(zone_chance(at(-30.0, 20.0)), 0.0);
        assert_eq!(zone_chance(at(-8.0, 50.0)), 0.0, "east of 12 W");
        assert_eq!(zone_chance(at(-55.0, 50.0)), 0.0, "west of 50 W");
        assert_eq!(zone_chance(at(15.0, 40.0)), 0.0, "the Mediterranean");
        // A report from the Baltic never brings a pack, however the rolls fall.
        let baltic = PackConditions {
            wind: 5.0,
            at: at(18.0, 58.0),
        };
        let t = day(1942, 12, 1);
        assert!((0..50).all(|n| !may_form(1, t, None, baltic, 13.9, Some(9.0), n)));
        // Four places 25 km from the boat, 12 and 37 degrees either side of the course.
        let boat = WorldPos::from_geo(at(-30.0, 50.0));
        let p = places(boat, 90.0);
        let want = [102.0, 78.0, 127.0, 53.0];
        for (place, bearing) in p.iter().zip(want) {
            assert!((boat.horizontal_distance(*place) - APPEAR_M).abs() < 1.0);
            assert!((boat.bearing_to(*place) - bearing).abs() < 0.01);
        }
        assert!(
            (boat.bearing_to(places(boat, 5.0)[1]) - 353.0).abs() < 0.01,
            "wraps"
        );
    }
}
