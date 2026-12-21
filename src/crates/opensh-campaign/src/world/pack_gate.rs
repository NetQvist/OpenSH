//! When a wolfpack may form on a convoy report (OAE and GWX): the packs' own documents give
//! the rules but no numbers (`notes/content/mods/`), the data carries none, so the numbers
//! are the two-team specification's (twoteam/behaviour_spec_two_team.md 4.14 (A), never
//! observed; `documentation/open-values/`):
//! - never before 20 August 1940 or from 30 September 1943, and only half as likely before
//!   14 July 1942 and from 30 April 1943 (steps, not a fade);
//! - never when the convoy speed the player estimated and reported is above 13 kt (the
//!   boat's own speed does not count) or within three days of the end of the last episode;
//!   the wind never refuses a report (it only raises the call-off chance, [`call_off_chance`]);
//! - at most four boats, which appear about 25 km from the convoy, placed only at night and
//!   outside the heaviest fog ([`may_place`]) unless the episode has run
//!   [`FORCED_LAUNCH_REPORTS`] reports.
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

use crate::air::is_night;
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

/// The weather level from which a pack is not placed: the heaviest fog
/// (`opensh_sim::attention::HEAVIEST_FOG_LEVEL`, *data*: the fog table's shortest fog).
pub const PLACE_FOG_LEVEL: i64 = opensh_sim::attention::HEAVIEST_FOG_LEVEL;
/// An episode that has reached its number of reports places its pack at this report however
/// light it is and whatever the fog (*reference*), so endless daylight or a lasting heavy fog
/// cannot hold it open for ever.
pub const FORCED_LAUNCH_REPORTS: u32 = 50;

/// What the gate reads at the player's boat.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PackConditions {
    /// Wind speed (m/s).
    pub wind: f64,
    /// Where the boat is: the sea area's chance and the night read it.
    pub at: GeoPos,
    /// The weather level at the boat (0 none .. 3 the heaviest fog; the mission fog level of
    /// the weather there).
    pub fog: i64,
}

/// Whether the pack may be placed at `t` under `now`: at night at the player's boat
/// (`crate::air::is_night`: the sun more than 6° below the horizon, *ours*) and below
/// [`PLACE_FOG_LEVEL`]. Otherwise the episode goes on, report by report.
pub fn may_place(t: CampaignTime, now: PackConditions) -> bool {
    now.fog < PLACE_FOG_LEVEL && is_night(t, now.at)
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

/// Whether one of the never-rules refuses a pack at the report at `t`: the convoy speed the
/// player estimated and reported above [`MAX_SPEED_KN`], or the last episode ended less than
/// [`COOLDOWN_MIN`] ago (`last_end`; twoteam/behaviour_spec_two_team.md 4.14 (A)). Such a
/// report starts nothing, and does not start the wait. The wind refuses nothing.
pub fn refused(t: CampaignTime, last_end: Option<CampaignTime>, estimated_kn: f64) -> bool {
    estimated_kn.trunc() > MAX_SPEED_KN
        || last_end.is_some_and(|p| (t.minutes_since(p) as f64) < COOLDOWN_MIN)
}

/// The opening roll of an episode (`roll_id`: its number): true with the window's chance times
/// the sea area's (80 % / 40 % by area, halved in the window's early and late parts).
pub fn opens(seed: u64, roll_id: u64, t: CampaignTime, at: GeoPos) -> bool {
    Roll::new(seed, Purpose::PackWindow, &[roll_id]).unit(0) < window_chance(t) * zone_chance(at)
}

/// The fewest and the most reports an episode takes before the pack is placed, the opening
/// report counted as the first, where the profile sets none (2 to 24, *reference*). The packs'
/// "fewer contact reports" option, on in both packs, makes it 2 to 12: their profiles'
/// `[CAMPAIGN WORLD] PackReports` ([`super::PackRules::reports`]).
pub const DEFAULT_REPORTS: (u32, u32) = (2, 24);

/// The profile's `PackReports` value (`"fewest,most"`): two whole numbers with
/// `2 <= fewest <= most`; `None` for anything else (the default then stands).
pub fn parse_reports(items: &[String]) -> Option<(u32, u32)> {
    let [lo, hi] = items else {
        return None;
    };
    let (lo, hi) = (
        lo.trim().parse::<u32>().ok()?,
        hi.trim().parse::<u32>().ok()?,
    );
    (2 <= lo && lo <= hi).then_some((lo, hi))
}

/// The number of reports an episode takes, drawn evenly from `range` (both ends included) by
/// the 64-bit draw `draw`.
pub fn draw_reports((lo, hi): (u32, u32), draw: u64) -> u32 {
    let hi = hi.max(lo);
    lo + (draw % u64::from(hi - lo + 1)) as u32
}
/// A report later than this after the previous one opens a new episode (minutes).
pub const NEW_EPISODE_AFTER_MIN: f64 = 24.0 * 60.0;

/// The chance (0..=1) that a pack will fail to gather at the end, by the date: 5 % before 15
/// January 1943, 40 % to 15 June 1943, 80 % after (the packs count 30-day months; twoteam/
/// behaviour_spec_two_team.md 4.14 (A)).
pub fn will_fail_chance(t: CampaignTime) -> f64 {
    let day = |m: u32, d: u32| CampaignTime::from_ymd_hm(1943, m, d, 0, 0);
    match (day(1, 15), day(6, 15)) {
        (Some(a), _) if t < a => 0.05,
        (_, Some(b)) if t < b => 0.40,
        _ => 0.80,
    }
}

/// The chance (0..=1) that the pack is called off at a report: 2 % plus 1 point for each of
/// the wind values above 9, 12 and 14 (m/s), plus 20 points for each gap since the previous
/// report of the episode longer than 3, 5, 8 and 12 hours (twoteam/behaviour_spec_two_team.md
/// 4.14 (A)). `gap_min` is `None` for an episode's opening report: it has no previous report
/// in the episode and takes no gap points, however long ago the last episode's was.
pub fn call_off_chance(wind: f64, gap_min: Option<f64>) -> f64 {
    let wind_points = [9.0, 12.0, 14.0].iter().filter(|&&w| wind > w).count() as f64;
    let gap_points = gap_min.map_or(0, |gap| {
        [3.0, 5.0, 8.0, 12.0]
            .iter()
            .filter(|&&h| gap > h * 60.0)
            .count()
    }) as f64;
    (2.0 + wind_points + 20.0 * gap_points) / 100.0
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
        let t = day(1942, 12, 1);
        assert!(!refused(t, None, 9.0));
        assert!(!refused(t, None, 13.9), "13 kt as sent");
        assert!(refused(t, None, 14.0));
        assert!(refused(t, Some(day(1942, 11, 29)), 9.0));
        assert!(!refused(t, Some(day(1942, 11, 27)), 9.0));
        assert_eq!(MAX_BOATS, 4);
    }

    #[test]
    fn placement_waits_for_the_night_outside_the_heaviest_fog() {
        // 30 W keeps about two hours behind UTC: 14:00 UTC is noon, 23:00 UTC 21:00 there.
        let at = GeoPos::new(-30.0, 50.0, 0.0);
        let clear = PackConditions {
            wind: 5.0,
            at,
            fog: 0,
        };
        let noon = CampaignTime::from_ymd_hm(1942, 12, 1, 14, 0).unwrap();
        let night = CampaignTime::from_ymd_hm(1942, 12, 1, 23, 0).unwrap();
        assert!(!may_place(noon, clear), "by day");
        assert!(may_place(night, clear));
        let medium = PackConditions { fog: 2, ..clear };
        assert!(may_place(night, medium), "below the heaviest fog");
        let heaviest = PackConditions {
            fog: PLACE_FOG_LEVEL,
            ..clear
        };
        assert!(!may_place(night, heaviest), "the heaviest fog");
        assert_eq!(FORCED_LAUNCH_REPORTS, 50);
    }

    #[test]
    fn the_report_count_is_drawn_within_the_range() {
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        assert_eq!(parse_reports(&s(&["2", " 12"])), Some((2, 12)));
        assert_eq!(parse_reports(&s(&["2", "24"])), Some(DEFAULT_REPORTS));
        assert_eq!(parse_reports(&s(&["1", "12"])), None, "the opening is one");
        assert_eq!(parse_reports(&s(&["12", "2"])), None);
        assert_eq!(parse_reports(&s(&["2"])), None);
        assert_eq!(parse_reports(&s(&["2", "x"])), None);
        for range in [(2, 12), DEFAULT_REPORTS] {
            let drawn: Vec<u32> = (0..2000u64)
                .map(|n| draw_reports(range, Roll::new(7, Purpose::PackEpisode, &[n]).u64(0)))
                .collect();
            assert!(drawn.iter().all(|&k| (range.0..=range.1).contains(&k)));
            for k in range.0..=range.1 {
                assert!(drawn.contains(&k), "{range:?}: {k} never drawn");
            }
        }
    }

    #[test]
    fn the_episode_chances() {
        assert_eq!(will_fail_chance(day(1942, 6, 1)), 0.05);
        assert_eq!(will_fail_chance(day(1943, 3, 1)), 0.40);
        assert_eq!(will_fail_chance(day(1943, 7, 1)), 0.80);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(near(call_off_chance(5.0, Some(30.0)), 0.02));
        assert!(
            near(call_off_chance(13.0, Some(30.0)), 0.04),
            "9 and 12 passed"
        );
        assert!(
            near(call_off_chance(15.0, Some(4.0 * 60.0)), 0.25),
            "3 wind, 1 gap"
        );
        assert!(near(call_off_chance(5.0, Some(13.0 * 60.0)), 0.82));
        // An episode's opening report takes the wind's points only, a day after the last.
        assert!(near(call_off_chance(5.0, None), 0.02));
        assert!(near(call_off_chance(15.0, None), 0.05));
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
            fog: 0,
        };
        let t = day(1942, 12, 1);
        assert!((0..50).all(|n| !opens(1, n, t, baltic.at)));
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
