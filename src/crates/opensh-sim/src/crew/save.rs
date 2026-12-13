//! Patrol-save of the crews (ADR 0021; `crate::save`).
//!
//! Saved, per unit with a crew: every man (name, rank, qualifications, experience, renown,
//! patrols, morale, fatigue, health, hit points, place, post, roster slot), the men ashore,
//! the cached compartment status, the surfaced flag, the gun and repair flags, the men's
//! movement lists (watch below, engine moved), the torpedoes and hits the crew has seen,
//! the last refusal and the full-strength sums.
//!
//! Left out: the rules and the boat's layout (read from the data when the crew is made).
//! A saved crew needs the rebuilt scenario to have a crew for that unit as well (the
//! scenario's loader makes it); otherwise the load fails with a restore error.

use opensh_save::persist::{join, load_option_with, parse_key, save_option};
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
const UNIT_REFUSALS: [CrewRefusal; 16] = [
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
    CrewRefusal::NoHelmsman,
    CrewRefusal::DeckGunNotCrewed,
    CrewRefusal::FlakNotActive,
    CrewRefusal::TooDeepToLaunch,
];
/// Name prefix of [`CrewRefusal::ShallowCrashDive`] (`ShallowCrashDive:<metres>`).
const SHALLOW_CRASH_DIVE: &str = "ShallowCrashDive:";

impl Persist for CrewRefusal {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        match self {
            CrewRefusal::ShallowCrashDive { under_keel } => {
                s.set(key, format!("{SHALLOW_CRASH_DIVE}{under_keel}"));
            }
            other => {
                s.set(key, format!("{other:?}"));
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
        *self = UNIT_REFUSALS
            .into_iter()
            .find(|r| format!("{r:?}") == v)
            .ok_or_else(|| s.bad(key, v))?;
        Ok(())
    }
}
persist_struct!(CompartmentStatus { men, effect, level });

/// Saves a list of units (`UnitId` has no `Default`, so not a `Vec` impl).
fn save_ids(s: &mut DocSection, key: &str, ids: &[UnitId]) {
    s.set(&join(key, "n"), ids.len());
    for (i, id) in ids.iter().enumerate() {
        id.save(s, &join(key, &i.to_string()));
    }
}

fn load_ids(s: &DocSection, key: &str, ids: &mut Vec<UnitId>) -> Result<(), SaveError> {
    let n: usize = parse_key(s, &join(key, "n"))?;
    ids.clear();
    for i in 0..n {
        let mut id = UnitId(0);
        id.load(s, &join(key, &i.to_string()))?;
        ids.push(id);
    }
    Ok(())
}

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
            fatigue_ceiling_cut: 0.0,
            fatigue_immune: false,
        }
    }
}

impl Persist for CrewMember {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.name.save(s, &k("name"));
        self.crew_type.save(s, &k("crew_type"));
        self.grade.save(s, &k("grade"));
        self.qualifications.save(s, &k("qualifications"));
        self.experience.save(s, &k("experience"));
        self.renown.save(s, &k("renown"));
        self.patrols.save(s, &k("patrols"));
        self.morale.save(s, &k("morale"));
        self.fatigue.save(s, &k("fatigue"));
        self.health.save(s, &k("health"));
        self.hit_points.save(s, &k("hit_points"));
        save_option(s, &k("compartment"), &self.compartment);
        self.post.save(s, &k("post"));
        self.roster_slot.save(s, &k("roster_slot"));
        self.fatigue_ceiling_cut.save(s, &k("fatigue_ceiling_cut"));
        self.fatigue_immune.save(s, &k("fatigue_immune"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.name.load(s, &k("name"))?;
        self.crew_type.load(s, &k("crew_type"))?;
        self.grade.load(s, &k("grade"))?;
        self.qualifications.load(s, &k("qualifications"))?;
        self.experience.load(s, &k("experience"))?;
        self.renown.load(s, &k("renown"))?;
        self.patrols.load(s, &k("patrols"))?;
        self.morale.load(s, &k("morale"))?;
        self.fatigue.load(s, &k("fatigue"))?;
        self.health.load(s, &k("health"))?;
        self.hit_points.load(s, &k("hit_points"))?;
        load_option_with(s, &k("compartment"), &mut self.compartment, || {
            Compartment::Bridge
        })?;
        self.post.load(s, &k("post"))?;
        self.roster_slot.load(s, &k("roster_slot"))?;
        // Saves before the decoration rules lack these (none then).
        if s.get(&k("fatigue_ceiling_cut")).is_some() {
            self.fatigue_ceiling_cut
                .load(s, &k("fatigue_ceiling_cut"))?;
            self.fatigue_immune.load(s, &k("fatigue_immune"))?;
        }
        Ok(())
    }
}

impl Persist for Crew {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        let members = k("members");
        s.set(&join(&members, "n"), self.members.len());
        for (i, m) in self.members.iter().enumerate() {
            m.save(s, &join(&members, &i.to_string()));
        }
        self.ashore.save(s, &k("ashore"));
        self.status.save(s, &k("status"));
        self.surfaced.save(s, &k("surfaced"));
        self.guns_manned.save(s, &k("guns_manned"));
        self.watch_below.save(s, &k("watch_below"));
        self.engine_moved.save(s, &k("engine_moved"));
        self.guns_firing.save(s, &k("guns_firing"));
        self.repairing.save(s, &k("repairing"));
        save_ids(s, &k("torpedoes"), &self.torpedoes);
        save_ids(s, &k("hit"), &self.hit);
        save_option(s, &k("last_refusal"), &self.last_refusal);
        self.full.save(s, &k("full"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        let members = k("members");
        let n: usize = parse_key(s, &join(&members, "n"))?;
        self.members.truncate(n);
        while self.members.len() < n {
            self.members.push(CrewMember::blank());
        }
        for (i, m) in self.members.iter_mut().enumerate() {
            m.load(s, &join(&members, &i.to_string()))?;
        }
        self.ashore.load(s, &k("ashore"))?;
        self.status.load(s, &k("status"))?;
        self.surfaced.load(s, &k("surfaced"))?;
        self.guns_manned.load(s, &k("guns_manned"))?;
        self.watch_below.load(s, &k("watch_below"))?;
        self.engine_moved.load(s, &k("engine_moved"))?;
        self.guns_firing.load(s, &k("guns_firing"))?;
        self.repairing.load(s, &k("repairing"))?;
        load_ids(s, &k("torpedoes"), &mut self.torpedoes)?;
        load_ids(s, &k("hit"), &mut self.hit)?;
        load_option_with(s, &k("last_refusal"), &mut self.last_refusal, || {
            CrewRefusal::CompartmentFull
        })?;
        self.full.load(s, &k("full"))
    }
}

impl Persist for CrewState {
    fn save(&self, s: &mut DocSection, key: &str) {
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
    fn a_crew_missing_in_the_scenario_is_an_error() {
        let mut a = CrewState::default();
        a.rows = vec![Some(Box::new(crew(1)))];
        let mut b = CrewState::default();
        b.rows = vec![None];
        assert!(round_trip(&a, &mut b).is_err());
    }
}
