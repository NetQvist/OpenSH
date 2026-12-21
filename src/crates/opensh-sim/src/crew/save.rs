//! Patrol-save of the crews (`crate::save`).
//!
//! Saved, per unit with a crew: every man (name, rank, qualifications, experience, renown,
//! patrols, morale, fatigue, health, hit points and the decorations' bonus, place, post,
//! roster slot), the men ashore, the cached compartment status, the surfaced flag, the gun
//! and repair flags, the men's movement lists (watch below, engine moved), the torpedoes and
//! hits the crew has seen, the last refusal and the full-strength sums, the men on deck, the
//! rooms' hit points and where the team works; whether fatigue is held. Loading sets every
//! value as saved and applies no morale change of its own.
//!
//! Left out: the rules and the boat's layout (read from the data when the crew is made).
//! A saved crew needs the rebuilt scenario to have a crew for that unit as well (the
//! scenario's loader makes it); otherwise the load fails with a restore error.

use opensh_save::Value;
use opensh_save::json::{check_len, load_into};
use serde::{Deserialize, Serialize};

use super::*;

impl Crew {
    /// The defaults of a saved crew's missing keys (no men; a saved crew loads into the
    /// rebuilt one, whose rules and layout stay).
    pub(crate) fn blank() -> Self {
        Crew::new(CrewRules::default(), BoatLayout::default(), Vec::new())
    }
}

impl CrewMember {
    /// An empty man to load a saved one into (and the defaults of a man's missing keys).
    pub(crate) fn blank() -> Self {
        Self {
            name: String::new(),
            crew_type: CrewType::Sailor,
            grade: 0,
            qualifications: 0,
            qualification_order: Vec::new(),
            experience: 0.0,
            renown: 0.0,
            patrols: 0,
            morale: 0.0,
            fatigue: 0.0,
            health: Health::Healthy,
            hit_points: 0.0,
            hp_bonus: 0.0,
            compartment: None,
            post: 0,
            roster_slot: 0,
            voice: 0,
            fatigue_ceiling_cut: 0.0,
            morale_floor_raise: 0.0,
            fatigue_immune: false,
        }
    }
}

/// The crews as saved: a saved crew loads into the crew the rebuilt scenario made for the
/// unit (its rules and layout are the data's).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedCrews {
    fatigue_held: bool,
    rows: Vec<Value>,
}

impl opensh_save::Mirror for CrewState {
    type Saved = SavedCrews;

    fn to_saved(&self) -> SavedCrews {
        SavedCrews {
            fatigue_held: self.fatigue_held,
            rows: self.rows.iter().map(opensh_save::to_value).collect(),
        }
    }

    fn load_saved(&mut self, saved: SavedCrews) -> Result<(), String> {
        self.fatigue_held = saved.fatigue_held;
        check_len(saved.rows.len(), self.rows.len()).map_err(|e| e.at_key("rows").to_string())?;
        for (i, (row, v)) in self.rows.iter_mut().zip(&saved.rows).enumerate() {
            if v.is_null() {
                *row = None;
                continue;
            }
            let Some(crew) = row else {
                return Err(format!(
                    "unit {i} has a crew in the save but not in the scenario"
                ));
            };
            load_into(&mut **crew, v).map_err(|e| e.at_index(i).at_key("rows").to_string())?;
        }
        Ok(())
    }

    fn blank() -> CrewState {
        CrewState::default()
    }
}

opensh_save::mirror_serde!(CrewState);

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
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

    /// A loaded crew is the saved one: morale, hit points and the decorations' bonus, the
    /// torpedoes in the water, the rooms' hit points and the team's room come back as saved,
    /// and loading changes no morale.
    #[test]
    fn loading_makes_no_morale_jump() {
        let mut a = crew(2);
        a.members[0].morale = 0.37;
        a.members[1].hp_bonus = 10.0;
        a.members[1].hit_points = 17.0;
        a.torpedoes = vec![UnitId(3)];
        a.room_hit_points[Compartment::BowTorpedo.id()] = 450.0;
        a.team_at = Some(Compartment::CommandRoom);
        let mut state_a = CrewState::default();
        state_a.rows = vec![Some(Box::new(a))];
        let mut state_b = CrewState::default();
        state_b.rows = vec![Some(Box::new(crew(2)))];
        assert_eq!(round_trip(&state_a, &mut state_b).unwrap(), None);
        let b = state_b.get(UnitId(0)).unwrap();
        assert_eq!(b.members[0].morale, 0.37);
        assert_eq!(
            (b.members[1].hp_bonus, b.members[1].hit_points),
            (10.0, 17.0)
        );
        assert_eq!(b.room_hit_points(Compartment::BowTorpedo), 450.0);
        assert_eq!(b.team_at(), Some(Compartment::CommandRoom));
    }

    #[test]
    fn held_fatigue_round_trips_and_defaults_to_running() {
        let mut a = CrewState::default();
        a.fatigue_held = true;
        let saved = opensh_save::to_value(&a);
        let mut b = CrewState::default();
        opensh_save::load_into(&mut b, &saved).unwrap();
        assert!(b.fatigue_held);
        // A save without the flag.
        let old = opensh_save::json!({ "rows": [] });
        opensh_save::load_into(&mut b, &old).unwrap();
        assert!(!b.fatigue_held);
    }

    #[test]
    fn refusals_round_trip() {
        for r in [
            CrewRefusal::Submerged,
            CrewRefusal::ShallowCrashDive { under_keel: 12 },
        ]
        .into_iter()
        .chain(Post::ALL.map(CrewRefusal::PostEmpty))
        {
            let saved = opensh_save::to_value(&r);
            assert_eq!(opensh_save::from_value::<CrewRefusal>(&saved).unwrap(), r);
        }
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
