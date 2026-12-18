//! The escorts' doctrine and how well a crew does it (owner: asw). Model and sources:
//! `documentation/simulation/escorts.md`, "Escorts and depth charges".
//!
//! The data dates the equipment (sets, radar, launchers, hedgehog: `.sns`/`.eqp`) and
//! rates the crews (`CrewRating`); the tactics follow twoteam/ai_escorts_spec_two_team.md
//! (the same in every year).

/// Escort tactics in force at a date. The original's escorts keep the same tactics in
/// every year (twoteam/ai_escorts_spec_two_team.md 3.8, 4.4 (A): the limits are the same in
/// every year, "without any doctrine by date"); only the screen's sonar rule is left here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Doctrine {
    /// Screening escorts sweep with their sonar on station once the convoy is alerted (an
    /// escort hunting, a torpedo hit; `convoy::drive::alerted`); before that they listen.
    /// Observed (the observer, 2026-12-13): escorts do not ping the boat at a mission's
    /// start.
    pub screen_pings: bool,
}

impl Doctrine {
    /// The doctrine on `date` (`YYYYMMDD`; 0 = unknown): the same in every year.
    pub fn for_date(_date: u32) -> Self {
        Self { screen_pings: true }
    }
}

impl Default for Doctrine {
    fn default() -> Self {
        Self::for_date(0)
    }
}

/// How well a unit's crew fights (0.2 green .. 1 elite): one skill per unit drives its gun
/// crews' aim and pause (`guns`) and its escorts' lead on the boat and offset approach
/// (twoteam/ai_escorts_spec_two_team.md 1.2, 4.1, 4.2 (A); never the charges' depth). It
/// changes no hunt's length: an attack lasts at most an hour, a search 20 minutes, in every
/// year and for every crew (3.8 (A)).
///
/// From the unit's `CrewRating` 0..4 (`notes/formats/mis/README.md`; default 3) in even fifths,
/// (rating + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1.0 (the observer, 2026-12-13,
/// `notes/observed/combat/flak.md`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Skill(pub f64);

impl Skill {
    /// The skill of a `CrewRating` (clamped to 0..4).
    pub fn from_rating(rating: i64) -> Self {
        Self((rating.clamp(0, 4) + 1) as f64 / 5.0)
    }
}

impl Default for Skill {
    fn default() -> Self {
        Self::from_rating(crate::mission::mis::DEFAULT_CREW_RATING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctrine_is_the_same_in_every_year() {
        assert_eq!(Doctrine::for_date(19400601), Doctrine::for_date(19430901));
    }

    #[test]
    fn skill_steps() {
        assert_eq!(Skill::from_rating(-3).0, 0.2);
        assert_eq!(Skill::from_rating(9).0, 1.0);
        assert_eq!(Skill::default(), Skill::from_rating(3));
        // Even fifths (the observer, 2026-12-13).
        for (r, k) in [(0, 0.2), (1, 0.4), (2, 0.6), (3, 0.8), (4, 1.0)] {
            assert!((Skill::from_rating(r).0 - k).abs() < 1e-12, "{r}");
        }
    }
}
