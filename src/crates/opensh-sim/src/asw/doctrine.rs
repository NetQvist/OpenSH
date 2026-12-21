//! The escorts' doctrine and how well a crew does it (owner: asw). Model and sources:
//! `documentation/simulation/escorts/hunt-and-plans.md`, "Escorts and depth charges" and
//! "Escort doctrine".
//!
//! The data dates the equipment (sets, radar, launchers, hedgehog: `.sns`/`.eqp`) and
//! rates the crews (`CrewRating`); the tactics follow
//! `documentation/simulation/escorts/hunt-and-plans.md` (the same in every year). The fidelity setting's escort doctrine picks the table of
//! tactics the escorts' decisions read ([`Tactics`]): Faithful, the default, or Hard.

/// Escort tactics in force at a date. Escorts keep the same tactics in
/// every year (`documentation/simulation/sensors.md`; the limits are the same in
/// every year, "without any doctrine by date"), so nothing is left here; the tactics are the
/// fidelity setting's table ([`Tactics`]). Every escort's sonar detects at all times, on
/// station or hunting (`sensors::acoustic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doctrine;

impl Doctrine {
    /// The doctrine on `date` (`YYYYMMDD`; 0 = unknown): the same in every year.
    pub fn for_date(_date: u32) -> Self {
        Self
    }
}

impl Default for Doctrine {
    fn default() -> Self {
        Self::for_date(0)
    }
}

/// How the racks and K-guns release their charges on a run over the boat (a row of
/// [`Tactics`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Releases {
    /// Each rack and each K-gun fires on its own seeded random clock while the aim lies in
    /// its window (`escort::rack_fires`, `escort::kgun_fires`), so the count and the gaps
    /// vary from pass to pass.
    Clocks,
    /// The racks lay a stick centred on the aim and the K-guns fire one after another as it
    /// comes abeam (`escort::RACK_SPACING`, `escort::KGUN_SPACING`; *ours*).
    Stick,
}

/// How an attack run is aimed (a row of [`Tactics`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lead {
    /// The remembered contact plus its remembered course × depth × skill × speed ÷ 3,
    /// re-aimed every tick; none for a surfaced boat (`escort::skill_lead`).
    Skill,
    /// A full intercept on the reckoned track: the run's time at flank speed plus the
    /// charges' sink time (*ours*).
    Intercept,
}

/// How a hunting escort picks its speeds, waits its turn and searches (a row of
/// [`Tactics`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Full speed while eyes or radar hold the contact, while it lies beyond 2 km or over
    /// the boat, else the boat's speed + 5 kt and at least 12 kt; a waiting escort stops;
    /// datums are run to and searched at 15 kt with no listening stops; charges are
    /// dropped on any remembered aim.
    Measured,
    /// Runs committed on a range-giving fix go in at flank speed and only they drop;
    /// waiting and reacquiring escorts work a band round the boat with listening stops;
    /// datums are run to at flank speed (*ours*).
    Driven,
}

/// How a convoy's screen keeps station (a row of [`Tactics`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Each escort steers for a point 200 s of the formation's run ahead of its station (at
    /// most 300 m) and trims its speed by the station law; within 50 m of its station it
    /// sweeps out now and then (a seeded clock, 20 minutes on average) to a point 640-960 m
    /// out, mostly away from the formation, at the formation's speed + 5 kt, and comes back
    /// once within 300 m of it (`convoy::drive`).
    Station,
    /// Each escort weaves about its station course on legs of 210 s (*ours*).
    Weave,
}

/// The escort doctrine as a table: what each part of the hunt does under the fidelity
/// setting's escort doctrine (`fidelity::EscortDoctrine`), read by the escorts' decisions.
/// The listener tactic (`escort::LISTENER_CHANCE`), the star-shell hold-back
/// (`escort::STAR_HOLD_BACK`), the torpedo alarm's datum and the self-safe charge settings
/// are the same under both doctrines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tactics {
    /// How the racks and K-guns release.
    pub releases: Releases,
    /// How a run is aimed.
    pub lead: Lead,
    /// How long a hunted contact no sensor holds runs straight on along its last course and
    /// speed before its speed bleeds off (s; 0: it bleeds at once, `escort::SPEED_BLEED`).
    pub track_reckon: f64,
    /// Hydrophone bearings keep and correct a remembered course and speed, and two of them
    /// work one out (*ours*); without, a bearing gives a position with no motion.
    pub bearing_tracks: bool,
    /// Speeds, waiting and searching.
    pub pace: Pace,
    /// An attacking escort fires its star shells at the faster attack interval
    /// (`Tunable::AswAttackStarInterval`) instead of the hunting clock.
    pub attack_stars: bool,
    /// How a convoy's screen keeps station.
    pub screen: Screen,
}

impl Tactics {
    /// The faithful doctrine: the intended hunt (*reference* numbers in `escort`).
    pub const FAITHFUL: Tactics = Tactics {
        releases: Releases::Clocks,
        lead: Lead::Skill,
        track_reckon: 0.0,
        bearing_tracks: false,
        pace: Pace::Measured,
        attack_stars: false,
        screen: Screen::Station,
    };

    /// Hard escorts: OpenSH's deadly hunt (*ours*).
    pub const HARD: Tactics = Tactics {
        releases: Releases::Stick,
        lead: Lead::Intercept,
        track_reckon: crate::asw::escort::TRACK_RECKON,
        bearing_tracks: true,
        pace: Pace::Driven,
        attack_stars: true,
        screen: Screen::Weave,
    };

    /// The table of an escort doctrine.
    pub fn of(doctrine: crate::fidelity::EscortDoctrine) -> Self {
        match doctrine {
            crate::fidelity::EscortDoctrine::Faithful => Self::FAITHFUL,
            crate::fidelity::EscortDoctrine::Hard => Self::HARD,
        }
    }

    /// The table in force in `state` (`SimState::fidelity`).
    pub fn in_force(state: &crate::state::SimState) -> Self {
        Self::of(state.fidelity.escorts)
    }
}

/// How well a unit's crew fights (0.2 green .. 1 elite): one skill per unit drives its gun
/// crews' aim and pause (`guns`) and its escorts' lead on the boat and offset approach
/// (never the charges' depth). It
/// changes no hunt's length: an attack lasts at most an hour, a search 20 minutes, in every
/// year and for every crew.
///
/// From the unit's `CrewRating` 0..4 (`notes/formats/mis/README.md`; default 3) in even fifths,
/// (rating + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1.0.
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
    fn each_doctrine_has_its_table() {
        use crate::fidelity::EscortDoctrine;
        let f = Tactics::of(EscortDoctrine::Faithful);
        assert_eq!(f, Tactics::FAITHFUL);
        assert_eq!(
            (f.releases, f.lead, f.pace),
            (Releases::Clocks, Lead::Skill, Pace::Measured)
        );
        assert!(f.track_reckon == 0.0 && !f.bearing_tracks && !f.attack_stars);
        assert_eq!(f.screen, Screen::Station);
        let h = Tactics::of(EscortDoctrine::Hard);
        assert_eq!(
            (h.releases, h.lead, h.pace),
            (Releases::Stick, Lead::Intercept, Pace::Driven)
        );
        assert!(h.track_reckon == 900.0 && h.bearing_tracks && h.attack_stars);
        assert_eq!(h.screen, Screen::Weave);
        assert_eq!(
            Tactics::in_force(&crate::state::SimState::new(1)),
            Tactics::FAITHFUL
        );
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
