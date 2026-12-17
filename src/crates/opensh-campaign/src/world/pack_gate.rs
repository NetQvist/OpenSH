//! When a wolfpack may form on a convoy report (OAE and GWX): the packs' own documents give
//! the rules but no numbers (`notes/content/mods/`), the data carries none, so the numbers
//! are the two-team specification's (twoteam/behaviour_spec_two_team.md 4.14 (A), never
//! observed; `documentation/open-values/`):
//! - never before late August 1940 or from October 1943, and less likely near both ends;
//! - never while the boat is above about 13 kt, within three days of the last pack, or in
//!   a storm (the wind of [`super::PackRules::storm_wind`]);
//! - at most five boats, which appear about 25 km from the convoy.
//!
//! The spec's "mainly on the North Atlantic lanes" is not applied (the open-sea rule of
//! [`super::OpenSea`] stays).

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// The first day a pack may form (spec: "late August 1940"; the exact day is a *guess*).
pub const WINDOW_START: (i32, u32, u32) = (1940, 8, 20);
/// The first day no pack forms any more (spec: "from October 1943").
pub const WINDOW_END: (i32, u32, u32) = (1943, 10, 1);
/// Days from each end of the window over which the chance rises to certainty (spec: "less
/// likely early and late in that window"; the length is a *guess*).
pub const TAPER_DAYS: f64 = 30.0;
/// No pack when the boat is faster (knots; spec: "about 13 kt").
pub const MAX_SPEED_KN: f64 = 13.0;
/// Minutes after a pack formed before the next may (spec: three days).
pub const COOLDOWN_MIN: f64 = 3.0 * 24.0 * 60.0;
/// Most boats in a pack (spec).
pub const MAX_BOATS: usize = 5;
/// A pack's boats appear this far from the convoy (map metres; spec: about 25 km).
pub const APPEAR_M: f64 = 25_000.0;

/// What the gate reads at the player's boat.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PackConditions {
    /// Wind speed (m/s).
    pub wind: f64,
    /// The boat's speed (knots).
    pub speed_kn: f64,
}

/// The chance (0..=1) that a pack forms on `t` by the window alone.
pub fn window_chance(t: CampaignTime) -> f64 {
    let day = |(y, m, d): (i32, u32, u32)| CampaignTime::from_ymd_hm(y, m, d, 0, 0);
    let (Some(start), Some(end)) = (day(WINDOW_START), day(WINDOW_END)) else {
        return 0.0;
    };
    let into = t.minutes_since(start) as f64 / 1440.0;
    let left = end.minutes_since(t) as f64 / 1440.0;
    if into < 0.0 || left <= 0.0 {
        return 0.0;
    }
    (into.min(left) / TAPER_DAYS).min(1.0)
}

/// Whether a pack may form on the report at `t`: `last_pack` is when the previous pack
/// formed, `by_player` that the player's report is the one (the speed rule is hers),
/// `roll_id` identifies the order for the window's chance.
pub fn may_form(
    seed: u64,
    t: CampaignTime,
    last_pack: Option<CampaignTime>,
    now: PackConditions,
    storm_wind: f64,
    by_player: bool,
    roll_id: u64,
) -> bool {
    if by_player && now.speed_kn > MAX_SPEED_KN {
        return false;
    }
    if now.wind >= storm_wind {
        return false;
    }
    if last_pack.is_some_and(|p| (t.minutes_since(p) as f64) < COOLDOWN_MIN) {
        return false;
    }
    Roll::new(seed, Purpose::PackWindow, &[roll_id]).unit(0) < window_chance(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> CampaignTime {
        CampaignTime::from_ymd_hm(y, m, d, 12, 0).unwrap()
    }

    #[test]
    fn window_and_refusals() {
        assert_eq!(window_chance(day(1940, 8, 1)), 0.0);
        assert_eq!(window_chance(day(1943, 10, 2)), 0.0);
        assert_eq!(window_chance(day(1942, 1, 1)), 1.0);
        let early = window_chance(day(1940, 9, 1));
        assert!(early > 0.0 && early < 1.0);
        let calm = PackConditions {
            wind: 5.0,
            speed_kn: 9.0,
        };
        let t = day(1942, 1, 1);
        assert!(may_form(1, t, None, calm, 13.9, true, 0));
        let fast = PackConditions {
            speed_kn: 14.0,
            ..calm
        };
        assert!(!may_form(1, t, None, fast, 13.9, true, 0));
        assert!(may_form(1, t, None, fast, 13.9, false, 0));
        let storm = PackConditions { wind: 20.0, ..calm };
        assert!(!may_form(1, t, None, storm, 13.9, true, 0));
        assert!(!may_form(
            1,
            t,
            Some(day(1941, 12, 30)),
            calm,
            13.9,
            true,
            0
        ));
        assert!(may_form(1, t, Some(day(1941, 12, 28)), calm, 13.9, true, 0));
    }
}
