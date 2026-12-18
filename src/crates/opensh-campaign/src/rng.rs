//! Deterministic random draws for the campaign: every roll is a pure hash of the caller's
//! seed and the identity of what is rolled (group, spawn attempt, unit, waypoint, pass),
//! so results do not depend on query order, area or thread count.

use opensh_core::rng::{splitmix64, unit_f64};

/// What a roll decides (keeps rolls for different purposes independent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub(crate) enum Purpose {
    /// Whether a spawn attempt of a random group succeeds.
    Spawn = 1,
    /// Whether one copy of a random unit is in an instance.
    UnitPresent = 2,
    /// Class choice for a random unit without a class.
    Class = 3,
    /// Hull (ship name) choice.
    Hull = 4,
    /// Waypoint placement inside its radius (two draws).
    Waypoint = 5,
    /// Start placement inside the start radius.
    Start = 6,
    /// A `Loop` jump taken or not.
    Jump = 7,
    /// Whether an air base launches in an air session.
    AirSession = 8,
    /// Which aircraft type a launch sends, and where it searches.
    AirLaunch = 9,
    /// The patrol grid a career patrol is ordered to.
    PatrolGrid = 10,
    /// Whether a headquarters radio message is sent in a patrol.
    Radio = 11,
    /// The order of the men in base offered as recruits.
    Recruits = 12,
    /// Whether a group's position is reported by radio in a report slot.
    ContactReport = 13,
    /// What a U-tanker hands over (torpedoes).
    Tanker = 14,
    /// Which of the data's headquarters lines a message uses.
    Line = 15,
    /// Whether another U-boat attacks a convoy it meets, and what it sinks.
    BoatAttack = 16,
    /// Headquarters' answer to a request for a new patrol grid, and the grid.
    GridRequest = 17,
    /// What becomes of the crew of an abandoned boat.
    Abandon = 18,
    /// A pack episode's opening draws: how many reports it takes and whether it will fail to
    /// gather at the end (the episode's number is the identity).
    PackEpisode = 19,
    /// Whether a headquarters pack message or the player's report is lost, and how late a
    /// pack message comes.
    PackRadio = 20,
    /// Whether a pack forms on a report inside the window's tapering ends.
    PackWindow = 21,
    /// Whether a pack is called off at a report (the episode and report numbers).
    PackCallOff = 22,
}

/// A stream of draws keyed by a seed and identity words.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Roll(u64);

impl Roll {
    /// The roll for `seed`, `purpose` and identity words `ids`.
    pub(crate) fn new(seed: u64, purpose: Purpose, ids: &[u64]) -> Self {
        let mut h = splitmix64(seed ^ (purpose as u64).wrapping_mul(0xA24B_AED4_963E_E407));
        for &id in ids {
            h = splitmix64(h ^ id);
        }
        Roll(h)
    }

    /// The `n`-th raw draw of this roll.
    pub(crate) fn u64(self, n: u64) -> u64 {
        splitmix64(self.0 ^ n.wrapping_mul(0x9FB2_1C65_1E98_DF25))
    }

    /// The `n`-th draw as a float in `[0, 1)`.
    pub(crate) fn unit(self, n: u64) -> f64 {
        unit_f64(self.u64(n))
    }

    /// True with `percent` percent probability (draw `n`).
    pub(crate) fn chance(self, percent: i64, n: u64) -> bool {
        percent >= 100 || (percent > 0 && self.unit(n) * 100.0 < percent as f64)
    }

    /// A uniform point in a disc of `radius` (draws 0 and 1): (east, north).
    pub(crate) fn in_disc(self, radius: f64) -> (f64, f64) {
        if radius <= 0.0 {
            return (0.0, 0.0);
        }
        let r = radius * self.unit(0).sqrt();
        let a = std::f64::consts::TAU * self.unit(1);
        (r * a.sin(), r * a.cos())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_independent() {
        let a = Roll::new(7, Purpose::Spawn, &[1, 2]);
        let b = Roll::new(7, Purpose::Spawn, &[1, 2]);
        let c = Roll::new(7, Purpose::Class, &[1, 2]);
        assert_eq!(a.u64(0), b.u64(0));
        assert_ne!(a.u64(0), c.u64(0));
        assert_ne!(a.u64(0), a.u64(1));
    }

    #[test]
    fn chance_rate() {
        let hits = (0..10_000)
            .filter(|&i| Roll::new(1, Purpose::Spawn, &[i]).chance(30, 0))
            .count();
        assert!((2700..3300).contains(&hits), "{hits}");
        assert!(Roll::new(1, Purpose::Spawn, &[0]).chance(100, 0));
        assert!(!Roll::new(1, Purpose::Spawn, &[0]).chance(0, 0));
    }

    #[test]
    fn disc_stays_inside() {
        for i in 0..1000 {
            let (e, n) = Roll::new(3, Purpose::Waypoint, &[i]).in_disc(50.0);
            assert!(e.hypot(n) <= 50.0);
        }
    }
}
