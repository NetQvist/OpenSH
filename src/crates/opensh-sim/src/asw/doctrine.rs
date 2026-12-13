//! How escorts fought at a date, and how well a crew does it (owner: asw). Model and
//! sources: `documentation/simulation/escorts.md`, "Escorts and depth charges", doctrine table.
//!
//! The data dates the equipment (sets, radar, launchers, hedgehog: `.sns`/`.eqp`) and
//! rates the crews (`CrewRating`); it has no tactics. The tactics here follow the
//! historical notes (`notes/history/convoy-escort-practice.md`, `asw.md`); every value
//! without a source there is a guess and marked so.

/// Escort tactics in force at a date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Doctrine {
    /// Charges per pattern. *Historical*: racks and throwers gave patterns of six to ten
    /// charges, K-guns standard from 1942 ([DC]); with rails and throwers 9 or 10 ([D]).
    /// OpenSH: 6 before 1942, 10 from 1942.
    pub pattern_size: u32,
    /// An escort holding a contact calls a second one to the hunt. *Historical*: fixed
    /// escort groups that trained together from 1940-41 ([EG]); OpenSH from 1941.
    pub coordinated: bool,
    /// With a partner, one escort holds the contact and guides the other in slowly with
    /// its sonar off (creeping attack). *Historical*: the creeping attack ([SON]) of
    /// Walker's support group, 1943-44 ([FJW]); OpenSH from June 1943.
    pub creeping: bool,
    /// Factor on the data's lost-contact time for how long a lost contact is searched:
    /// 1 to 1940, 1.2 in 1941-42, 1.3 from 1943. *Guess* within the owner's rule of
    /// thumb (the owner, 2026-12-12, from play: in stock a destroyer with your datum
    /// usually hunts 10–30 min, then gives up and rejoins; elite crews in the big mods can
    /// keep at it for hours) and the history (longer hunts from 1943, [BOA]); the data's
    /// lost-contact time (stock 15 min, OAE and GWX 30) and the crew
    /// ([`Skill::persistence`]) do the rest. Was 1 / 2 / 4 (a stock veteran crew searched
    /// 51 min in 1943).
    pub persistence: f64,
    /// A convoy escort hunting farther than this from its station gives up once the
    /// contact is not fresh (m). *Guess*: 6 km to 1940, 12 km 1941-42, 25 km from 1943
    /// (support groups reinforced convoys and hunted for hours from 1943, [BOA]).
    pub leash: f64,
    /// Share of a convoy's escorts that may hunt at once (the rest keep the screen).
    /// *Guess* (the screen mattered, [CWA]).
    pub hunters_share: f64,
    /// On a torpedo hit at night the screen fires star shells outward and sweeps
    /// (Raspberry). *Historical*: devised at the Western Approaches Tactical Unit
    /// (from February 1942), cancelled May 1943 ([WATU]).
    pub raspberry: bool,
    /// Screening escorts sweep with their sonar on station once the convoy is alerted (an
    /// escort hunting, a torpedo hit; `convoy::drive::alerted`); before that they listen.
    /// *Historical*: the van screen's ASDIC mattered and a ship with a failed set weakened
    /// it ([CWA]); observed (the owner, 2026-12-13): escorts do not ping the boat at a
    /// mission's start.
    pub screen_pings: bool,
}

impl Doctrine {
    /// The doctrine on `date` (`YYYYMMDD`; 0 = unknown: the 1941 middle).
    pub fn for_date(date: u32) -> Self {
        let date = if date == 0 { 19410601 } else { date };
        let year = date / 10_000;
        Self {
            pattern_size: if year >= 1942 { 10 } else { 6 },
            coordinated: year >= 1941,
            creeping: date >= 19430601,
            persistence: match year {
                ..=1940 => 1.0,
                1941 | 1942 => 1.2,
                _ => 1.3,
            },
            leash: match year {
                ..=1940 => 6_000.0,
                1941 | 1942 => 12_000.0,
                _ => 25_000.0,
            },
            hunters_share: if year >= 1943 { 0.5 } else { 0.34 },
            raspberry: (19420223..=19430531).contains(&date),
            screen_pings: true,
        }
    }
}

impl Default for Doctrine {
    fn default() -> Self {
        Self::for_date(0)
    }
}

/// How well a unit's crew fights (0.2 green .. 1 elite): one skill per unit drives its gun
/// crews' aim and pause (`guns`) and its escort crew's reaction, pattern placement and
/// search persistence.
///
/// From the unit's `CrewRating` 0..4 (`notes/formats/mis/README.md`; default 3) in even fifths,
/// (rating + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1.0 (the owner, 2026-12-13,
/// `notes/observed/combat/flak.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skill(pub f64);

/// Exponent of [`Skill::persistence`] (*fit* to the stock veteran's give-up times).
pub const PERSISTENCE_EXPONENT: f64 = 4.2;

impl Skill {
    /// The skill of a `CrewRating` (clamped to 0..4).
    pub fn from_rating(rating: i64) -> Self {
        Self((rating.clamp(0, 4) + 1) as f64 / 5.0)
    }

    /// Delay before the crew acts on a new contact (s). *Guess*: 60 s × (1 − skill).
    pub fn reaction(self) -> f64 {
        60.0 * (1.0 - self.0)
    }

    /// Radius of the error in placing a pattern (m). *Guess*: 20 m + 150 m × (1 −
    /// skill).
    pub fn aim_error(self) -> f64 {
        20.0 + 150.0 * (1.0 - self.0)
    }

    /// Error of a depth setting (± m). *Guess*: 30 m × (1 − skill).
    pub fn depth_error(self) -> f64 {
        30.0 * (1.0 - self.0)
    }

    /// Factor on the search time: 0.25 + 1.75 × skill^4.2 (green 0.25, 0.4: 0.29, 0.6: 0.46,
    /// veteran 0.94, elite 2). *Guess* fitted to the owner's rule of thumb (2026-12-12,
    /// from play): stock escorts (mostly veteran, `CrewRating` 3) give up 10–30 min after
    /// losing the boat, elite crews keep at it far longer (with the packs' 30 min
    /// lost-contact time and the 1943 doctrine an elite crew searches 78 min, about 1.5 h
    /// with the attack on the last datum). Refitted 2026-12-13 for the even skill steps
    /// (veteran 0.8, was 0.7 with skill²): the exponent keeps a stock veteran's give-up
    /// times (test `escorts_give_up_a_lost_hunt_by_data_date_and_crew`: 26.1 / 28.9 /
    /// 30.3 min for 1940 / 1941 / 1943, were 25.6 / 28.9 / 30.5; the faster reaction and
    /// tighter patterns of the higher skill take up the rest) and the elite factor.
    pub fn persistence(self) -> f64 {
        0.25 + 1.75 * self.0.powf(PERSISTENCE_EXPONENT)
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
    fn doctrine_hardens_over_the_war() {
        let a = Doctrine::for_date(19400601);
        let b = Doctrine::for_date(19430901);
        assert_eq!((a.pattern_size, b.pattern_size), (6, 10));
        assert!(!a.coordinated && b.coordinated);
        assert!(!a.creeping && b.creeping);
        assert!(b.persistence > a.persistence && b.leash > a.leash);
        assert!(Doctrine::for_date(19421001).raspberry);
        assert!(!b.raspberry && !a.raspberry);
    }

    #[test]
    fn skill_steps() {
        assert_eq!(Skill::from_rating(-3).0, 0.2);
        assert_eq!(Skill::from_rating(9).0, 1.0);
        assert!(Skill::from_rating(4).aim_error() < Skill::from_rating(0).aim_error());
        assert_eq!(Skill::default(), Skill::from_rating(3));
        // Even fifths (the owner, 2026-12-13).
        for (r, k) in [(0, 0.2), (1, 0.4), (2, 0.6), (3, 0.8), (4, 1.0)] {
            assert!((Skill::from_rating(r).0 - k).abs() < 1e-12, "{r}");
        }
        // Search persistence rises with every step; the elite factor stays 2.
        assert!((Skill::from_rating(4).persistence() - 2.0).abs() < 1e-12);
        assert!(
            (0..4)
                .all(|r| Skill::from_rating(r).persistence()
                    < Skill::from_rating(r + 1).persistence())
        );
    }
}
