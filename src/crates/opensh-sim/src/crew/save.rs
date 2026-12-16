//! Patrol-save of the crews (ADR 0021; `crate::save`).
//!
//! Saved, per unit with a crew: every man (name, rank, qualifications, experience, renown,
//! patrols, morale, fatigue, health, hit points, place, post, roster slot), the men ashore,
//! the cached compartment status, the surfaced flag, the gun and repair flags, the men's
//! movement lists (watch below, engine moved), the torpedoes and hits the crew has seen,
//! the last refusal and the full-strength sums, the men on deck; whether fatigue is held.
//!
//! Left out: the rules and the boat's layout (read from the data when the crew is made).
//! A saved crew needs the rebuilt scenario to have a crew for that unit as well (the
//! scenario's loader makes it); otherwise the load fails with a restore error.

use opensh_save::persist::{join, parse_key};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::*;

persist_enum!(Compartment {
    Bridge,
    RadioRoom,
    CommandRoom,
    DieselEngines,
    ElectricEngines,
    BowTorpedo,
    BowQuarters,
    SternQuarters,
    SternTorpedo,
    DeckGun,
    Flak,
    DamageControl,
});
persist_enum!(CrewType {
    Sailor,
    PettyOfficer,
    Officer,
});
persist_enum!(Health {
    Healthy,
    Wounded,
    Dead,
});
persist_enum!(EfficiencyLevel {
    None,
    Minimal,
    Normal,
    High,
});
/// The refusals without a value, saved by name.
const UNIT_REFUSALS: [CrewRefusal; 29] = [
    CrewRefusal::CompartmentFull,
    CrewRefusal::QuartersFull,
    CrewRefusal::NoCrewAvailable,
    CrewRefusal::SameCompartment,
    CrewRefusal::AlreadyInQuarters,
    CrewRefusal::Submerged,
    CrewRefusal::RoughWater,
    CrewRefusal::DeckGunRoughSea,
    CrewRefusal::FlakRoughSea,
    CrewRefusal::WatchAndGuns,
    CrewRefusal::BuryWhileSubmerged,
    CrewRefusal::NotAccessible,
    CrewRefusal::RechargeSubmerged,
    CrewRefusal::SnorkelNotAvailable,
    CrewRefusal::DeckGunNotCrewed,
    CrewRefusal::FlakNotActive,
    CrewRefusal::FlakCrewShort,
    CrewRefusal::NoDeckGun,
    CrewRefusal::NoFlakGun,
    CrewRefusal::SonarOff,
    CrewRefusal::TooDeepToLaunch,
    CrewRefusal::NoRepairTeam,
    CrewRefusal::NoDamageToRepair,
    CrewRefusal::CompartmentFlooded,
    CrewRefusal::QuartersFlooded,
    CrewRefusal::CompartmentDestroyed,
    CrewRefusal::QuartersDestroyed,
    CrewRefusal::DeadToRepairTeam,
    CrewRefusal::WoundedToRepairTeam,
];
/// Name prefix of [`CrewRefusal::ShallowCrashDive`] (`ShallowCrashDive:<metres>`).
const SHALLOW_CRASH_DIVE: &str = "ShallowCrashDive:";

/// The saved name of a refusal without a value (`None` for one with a value).
fn refusal_name(r: CrewRefusal) -> Option<&'static str> {
    Some(match r {
        CrewRefusal::CompartmentFull => "CompartmentFull",
        CrewRefusal::QuartersFull => "QuartersFull",
        CrewRefusal::NoCrewAvailable => "NoCrewAvailable",
        CrewRefusal::SameCompartment => "SameCompartment",
        CrewRefusal::AlreadyInQuarters => "AlreadyInQuarters",
        CrewRefusal::Submerged => "Submerged",
        CrewRefusal::RoughWater => "RoughWater",
        CrewRefusal::DeckGunRoughSea => "DeckGunRoughSea",
        CrewRefusal::FlakRoughSea => "FlakRoughSea",
        CrewRefusal::WatchAndGuns => "WatchAndGuns",
        CrewRefusal::BuryWhileSubmerged => "BuryWhileSubmerged",
        CrewRefusal::NotAccessible => "NotAccessible",
        CrewRefusal::RechargeSubmerged => "RechargeSubmerged",
        CrewRefusal::SnorkelNotAvailable => "SnorkelNotAvailable",
        CrewRefusal::DeckGunNotCrewed => "DeckGunNotCrewed",
        CrewRefusal::FlakNotActive => "FlakNotActive",
        CrewRefusal::FlakCrewShort => "FlakCrewShort",
        CrewRefusal::NoDeckGun => "NoDeckGun",
        CrewRefusal::NoFlakGun => "NoFlakGun",
        CrewRefusal::SonarOff => "SonarOff",
        CrewRefusal::TooDeepToLaunch => "TooDeepToLaunch",
        CrewRefusal::NoRepairTeam => "NoRepairTeam",
        CrewRefusal::NoDamageToRepair => "NoDamageToRepair",
        CrewRefusal::CompartmentFlooded => "CompartmentFlooded",
        CrewRefusal::QuartersFlooded => "QuartersFlooded",
        CrewRefusal::CompartmentDestroyed => "CompartmentDestroyed",
        CrewRefusal::QuartersDestroyed => "QuartersDestroyed",
        CrewRefusal::DeadToRepairTeam => "DeadToRepairTeam",
        CrewRefusal::WoundedToRepairTeam => "WoundedToRepairTeam",
        CrewRefusal::ShallowCrashDive { .. } | CrewRefusal::PostEmpty(_) => return None,
    })
}

/// Name prefix of [`CrewRefusal::PostEmpty`] (`PostEmpty:<post>`).
const POST_EMPTY: &str = "PostEmpty:";

/// The saved name of a post.
fn post_name(p: Post) -> &'static str {
    match p {
        Post::Watch => "Watch",
        Post::Helm => "Helm",
        Post::Navigation => "Navigation",
        Post::Weapons => "Weapons",
        Post::Radio => "Radio",
        Post::Sonar => "Sonar",
    }
}

impl Persist for CrewRefusal {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        match *self {
            CrewRefusal::ShallowCrashDive { under_keel } => {
                s.set(key, format!("{SHALLOW_CRASH_DIVE}{under_keel}"));
            }
            CrewRefusal::PostEmpty(p) => {
                s.set(key, format!("{POST_EMPTY}{}", post_name(p)));
            }
            r => {
                s.set(key, refusal_name(r).unwrap_or_default());
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let v = opensh_save::persist::raw(s, key)?.trim();
        if let Some(n) = v.strip_prefix(SHALLOW_CRASH_DIVE) {
            let under_keel = n.parse().map_err(|_| s.bad(key, v))?;
            *self = CrewRefusal::ShallowCrashDive { under_keel };
            return Ok(());
        }
        if let Some(n) = v.strip_prefix(POST_EMPTY) {
            let post = Post::ALL.into_iter().find(|p| post_name(*p) == n);
            *self = CrewRefusal::PostEmpty(post.ok_or_else(|| s.bad(key, v))?);
            return Ok(());
        }
        // Saves before the six posts: the helm's refusal.
        if v == "NoHelmsman" {
            *self = CrewRefusal::PostEmpty(Post::Helm);
            return Ok(());
        }
        *self = UNIT_REFUSALS
            .into_iter()
            .find(|r| refusal_name(*r) == Some(v))
            .ok_or_else(|| s.bad(key, v))?;
        Ok(())
    }
}
persist_struct!(CompartmentStatus { men, effect, level });

impl CrewMember {
    /// An empty man to load a saved one into.
    fn blank() -> Self {
        Self {
            name: String::new(),
            crew_type: CrewType::Sailor,
            grade: 0,
            qualifications: 0,
            experience: 0.0,
            renown: 0.0,
            patrols: 0,
            morale: 0.0,
            fatigue: 0.0,
            health: Health::Healthy,
            hit_points: 0.0,
            compartment: None,
            post: 0,
            roster_slot: 0,
            voice: 0,
            fatigue_ceiling_cut: 0.0,
            fatigue_immune: false,
            compartment_boost: 0.0,
        }
    }
}

persist_struct!(CrewMember {
    name,
    crew_type,
    grade,
    qualifications,
    experience,
    renown,
    patrols,
    morale,
    fatigue,
    health,
    hit_points,
    compartment [option Compartment::Bridge],
    post,
    roster_slot,
    // Saves before the voices were read lack it (none then).
    voice [if_saved],
    // Saves before the decoration rules lack these (none then).
    fatigue_ceiling_cut [if_saved],
    fatigue_immune [if_saved],
    // Saves before the Knight's Cross rule lack it (none then).
    compartment_boost [if_saved],
});

persist_struct!(Crew {
    members [vec CrewMember::blank()],
    ashore,
    status,
    surfaced,
    guns_manned,
    watch_below,
    engine_moved,
    guns_firing,
    repairing,
    torpedoes [vec UnitId(0)],
    hit [vec UnitId(0)],
    last_refusal [option CrewRefusal::CompartmentFull],
    full,
    // Saves before the deck men lack them (nobody on deck; the crew on deck, if up, take
    // their men again at the next update).
    on_deck [if_saved "n"],
    deck_since [if_saved],
} [skip: rules, layout]);

/// Key of [`CrewState::fatigue_held`].
const FATIGUE_HELD: &str = "fatigue_held";

impl Persist for CrewState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.fatigue_held.save(s, &join(key, FATIGUE_HELD));
        let rows = join(key, "rows");
        s.set(&join(&rows, "n"), self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            let at = join(&rows, &i.to_string());
            match row {
                None => {
                    s.set(&at, "");
                }
                Some(c) => {
                    s.set(&at, "1");
                    c.save(s, &at);
                }
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        // Saves from before the flag was kept: not held (the game orders it again).
        let held = join(key, FATIGUE_HELD);
        self.fatigue_held = false;
        if s.get(&held).is_some() {
            self.fatigue_held.load(s, &held)?;
        }
        let rows = join(key, "rows");
        let n: usize = parse_key(s, &join(&rows, "n"))?;
        if n != self.rows.len() {
            return Err(SaveError::Restore(format!(
                "[{}] `{rows}` has {n} rows, the scenario {}",
                s.name,
                self.rows.len()
            )));
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            let at = join(&rows, &i.to_string());
            if opensh_save::persist::raw(s, &at)?.is_empty() {
                *row = None;
                continue;
            }
            match row {
                Some(c) => c.load(s, &at)?,
                None => {
                    return Err(SaveError::Restore(format!(
                        "[{}] unit {i} has a crew in the save but not in the scenario",
                        s.name
                    )));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    fn crew(men: usize) -> Crew {
        let layout = BoatLayout {
            type_index: 0,
            label: "test".into(),
            capacity: [4; COMPARTMENTS],
            labels: Vec::new(),
        };
        let mut c = Crew::new(CrewRules::default(), layout, Vec::new());
        for i in 0..men {
            let mut m = CrewMember::blank();
            m.name = format!("man {i}");
            m.fatigue = 0.1 * i as f64 + 1.0 / 3.0;
            m.compartment = Some(Compartment::BowQuarters);
            m.add_qualification(Qualification::Radio);
            c.members.push(m);
        }
        c.recount();
        c
    }

    #[test]
    fn crew_state_round_trips() {
        let mut a = crew(3);
        a.members[1].health = Health::Wounded;
        a.members[1].compartment = None;
        a.members[2].morale = 0.123456789;
        a.ashore = 2;
        a.surfaced = Some(true);
        a.watch_below = vec![1, 2];
        a.torpedoes = vec![UnitId(4), UnitId(9)];
        a.hit = vec![UnitId(2)];
        a.guns_firing = [true, false];
        a.last_refusal = Some(CrewRefusal::Submerged);
        a.full[3] = 2.5;
        let mut state_a = CrewState::default();
        state_a.rows = vec![None, Some(Box::new(a))];
        let mut state_b = CrewState::default();
        state_b.rows = vec![None, Some(Box::new(crew(1)))];
        assert_eq!(round_trip(&state_a, &mut state_b).unwrap(), None);
    }

    #[test]
    fn held_fatigue_round_trips_and_defaults_to_running() {
        let mut a = CrewState::default();
        a.fatigue_held = true;
        let mut s = DocSection::new("t");
        a.save(&mut s, "crew");
        let mut b = CrewState::default();
        b.load(&s, "crew").unwrap();
        assert!(b.fatigue_held);
        // A save from before the flag was kept.
        let mut old = DocSection::new("t");
        old.set("crew.rows.n", 0);
        b.load(&old, "crew").unwrap();
        assert!(!b.fatigue_held);
    }

    #[test]
    fn refusals_save_by_name() {
        let mut s = DocSection::new("t");
        for (i, r) in UNIT_REFUSALS
            .into_iter()
            .chain([CrewRefusal::ShallowCrashDive { under_keel: 12 }])
            .chain(Post::ALL.map(CrewRefusal::PostEmpty))
            .enumerate()
        {
            let key = i.to_string();
            r.save(&mut s, &key);
            let mut back = CrewRefusal::CompartmentFull;
            back.load(&s, &key).unwrap();
            assert_eq!(back, r);
        }
        assert_eq!(s.get("5"), Some("Submerged"));
        assert_eq!(s.get("29"), Some("ShallowCrashDive:12"));
        assert_eq!(s.get("31"), Some("PostEmpty:Helm"));
        // Saves before the six posts.
        s.set("old", "NoHelmsman");
        let mut back = CrewRefusal::CompartmentFull;
        back.load(&s, "old").unwrap();
        assert_eq!(back, CrewRefusal::PostEmpty(Post::Helm));
    }

    #[test]
    fn a_crew_missing_in_the_scenario_is_an_error() {
        let mut a = CrewState::default();
        a.rows = vec![Some(Box::new(crew(1)))];
        let mut b = CrewState::default();
        b.rows = vec![None];
        assert!(round_trip(&a, &mut b).is_err());
    }
}
