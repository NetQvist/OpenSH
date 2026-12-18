//! Save of the mission script (`sim.mission`, present when the scenario has a script):
//! what changes during play: per objective its status, visibility and settle tick; per
//! trigger the tick it fired; per event whether it ran; the dormant groups' wake state;
//! the deaths and messages recorded, the messages waiting, the mission status and end,
//! the crew count at the start, the start tick, the dead / hit-by-player / player-weapon
//! flags and the player's unit; with several player boats (multiplayer) also the other
//! boats, their crews at the start and which boat each kill, hit and weapon is credited
//! to (left out in single play).
//!
//! Left out: the parsed definitions (names, objective kinds, trigger conditions, event
//! actions, zones, class tonnage, the load report), which the rebuild makes identically
//! from the mission file, and each dormant entry's unit list and wake time (set when the
//! scenario is built; only its `woken` flag and whether its convoy is still waiting to
//! be formed change), the units that leave at their last waypoint (a unit that left is
//! `removed` in the units' save) and the random placement (the rebuild draws it again
//! from the same seed).

use serde::{Deserialize, Serialize};

use super::{
    CrewCount, EndReason, KillRecord, MissionMessage, MissionScript, MissionStatus, ObjectiveStatus,
};
use crate::state::{ShipCategory, Side, UnitId, UnitKind};
use crate::time::Tick;

/// An objective's changing part.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedObjective {
    status: ObjectiveStatus,
    shown: bool,
    settled_at: Option<Tick>,
}

/// A dormant entry's changing part.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedDormant {
    woken: bool,
    /// Its convoy is still waiting to be formed.
    convoy_waiting: bool,
}

/// The script as saved. The lists of boats (multiplayer) are left out when empty.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedMission {
    objectives: Vec<SavedObjective>,
    /// The tick each trigger fired.
    triggers: Vec<Option<Tick>>,
    /// Whether each event ran.
    events: Vec<bool>,
    dormant: Vec<SavedDormant>,
    kills: Vec<KillRecord>,
    messages: Vec<MissionMessage>,
    pending: Vec<usize>,
    status: MissionStatus,
    ended: Option<(EndReason, Tick)>,
    crew_start: Option<CrewCount>,
    start: Tick,
    dead: Vec<bool>,
    hit_by_player: Vec<bool>,
    player_weapon: Vec<bool>,
    player: Option<UnitId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_players: Vec<UnitId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_crew_start: Vec<CrewCount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    kill_by: Vec<Option<UnitId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hit_by_boat: Vec<Option<UnitId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    weapon_by_boat: Vec<Option<UnitId>>,
}

/// Checks that a saved list has as many entries as the rebuilt script's.
fn same_len(what: &str, saved: usize, rebuilt: usize) -> Result<(), String> {
    if saved == rebuilt {
        Ok(())
    } else {
        Err(format!(
            "{what}: the save has {saved}, the scenario {rebuilt}"
        ))
    }
}

impl opensh_save::Mirror for MissionScript {
    type Saved = SavedMission;

    fn to_saved(&self) -> SavedMission {
        SavedMission {
            objectives: self
                .objectives
                .iter()
                .map(|o| SavedObjective {
                    status: o.status,
                    shown: o.shown,
                    settled_at: o.settled_at,
                })
                .collect(),
            triggers: self.triggers.iter().map(|t| t.fired).collect(),
            events: self.events.iter().map(|e| e.done).collect(),
            dormant: self
                .dormant
                .iter()
                .map(|d| SavedDormant {
                    woken: d.woken,
                    convoy_waiting: d.convoy.is_some(),
                })
                .collect(),
            kills: self.kills.clone(),
            messages: self.messages.clone(),
            pending: self.pending.clone(),
            status: self.status,
            ended: self.ended,
            crew_start: self.crew_start,
            start: self.start,
            dead: self.dead.clone(),
            hit_by_player: self.credit.hit.clone(),
            player_weapon: self.credit.weapon.clone(),
            player: self.player,
            other_players: self.others.clone(),
            other_crew_start: self.others_crew_start.clone(),
            kill_by: self.kill_by.clone(),
            hit_by_boat: self.credit.by.clone(),
            weapon_by_boat: self.credit.weapon_by.clone(),
        }
    }

    fn load_saved(&mut self, s: SavedMission) -> Result<(), String> {
        same_len("objectives", s.objectives.len(), self.objectives.len())?;
        same_len("triggers", s.triggers.len(), self.triggers.len())?;
        same_len("events", s.events.len(), self.events.len())?;
        same_len("dormant", s.dormant.len(), self.dormant.len())?;
        for (o, saved) in self.objectives.iter_mut().zip(s.objectives) {
            o.status = saved.status;
            o.shown = saved.shown;
            o.settled_at = saved.settled_at;
        }
        for (t, fired) in self.triggers.iter_mut().zip(s.triggers) {
            t.fired = fired;
        }
        for (e, done) in self.events.iter_mut().zip(s.events) {
            e.done = done;
        }
        for (d, saved) in self.dormant.iter_mut().zip(s.dormant) {
            d.woken = saved.woken;
            if !saved.convoy_waiting {
                d.convoy = None;
            }
        }
        self.kills = s.kills;
        self.messages = s.messages;
        self.pending = s.pending;
        self.status = s.status;
        self.ended = s.ended;
        self.crew_start = s.crew_start;
        self.start = s.start;
        self.dead = s.dead;
        self.credit.hit = s.hit_by_player;
        self.credit.weapon = s.player_weapon;
        self.player = s.player;
        self.others = s.other_players;
        self.others_crew_start = s.other_crew_start;
        self.kill_by = s.kill_by;
        self.credit.by = s.hit_by_boat;
        self.credit.weapon_by = s.weapon_by_boat;
        Ok(())
    }

    fn blank() -> MissionScript {
        MissionScript::default()
    }
}

opensh_save::mirror_serde!(MissionScript);

impl Default for KillRecord {
    fn default() -> Self {
        Self {
            unit: UnitId(0),
            name: String::new(),
            class: String::new(),
            kind: UnitKind::Ship,
            category: ShipCategory::Other,
            side: Side::Neutral,
            tonnage: 0.0,
            tick: Tick(0),
            by_player: false,
        }
    }
}

impl Default for MissionMessage {
    fn default() -> Self {
        Self {
            tick: Tick(0),
            text: String::new(),
            critical: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Dormant, Event, Objective, Trigger};
    use super::*;
    use crate::save::round_trip;

    fn script() -> MissionScript {
        MissionScript {
            objectives: vec![Objective {
                name: "o".into(),
                kind: crate::mission::mis::ObjectiveKind::Other(1),
                importance: super::super::Importance::Primary,
                renown: 10.0,
                status: ObjectiveStatus::Incomplete,
                shown: true,
                settled_at: None,
            }],
            triggers: vec![Trigger {
                name: "t".into(),
                condition: super::super::Condition::Never,
                fired: None,
            }],
            events: vec![Event {
                name: "e".into(),
                triggers: vec![Some(0)],
                action: super::super::Action::Nothing,
                done: false,
            }],
            dormant: vec![Dormant {
                units: vec![UnitId(3)],
                at: Tick(600),
                woken: false,
                convoy: Some((vec![UnitId(3), UnitId(4)], UnitId(3), 19410101)),
            }],
            ..MissionScript::default()
        }
    }

    #[test]
    fn hidden_objective_counts_as_primary_once_shown() {
        let mut o = script().objectives.remove(0);
        o.importance = super::super::Importance::Hidden;
        o.shown = false;
        assert!(!o.counts_as_primary());
        o.shown = true;
        assert!(o.counts_as_primary());
        o.importance = super::super::Importance::Bonus;
        assert!(!o.counts_as_primary());
    }

    #[test]
    fn mission_script_round_trips() {
        let mut a = script();
        a.objectives[0].status = ObjectiveStatus::Complete;
        a.objectives[0].settled_at = Some(Tick(321));
        a.triggers[0].fired = Some(Tick(300));
        a.events[0].done = true;
        a.dormant[0].woken = true;
        a.dormant[0].convoy = None;
        a.kills.push(KillRecord {
            unit: UnitId(5),
            name: "Some ship".into(),
            class: "cls".into(),
            kind: UnitKind::Ship,
            category: ShipCategory::Merchant,
            side: Side::Axis,
            tonnage: 5000.5,
            tick: Tick(100),
            by_player: true,
        });
        a.messages.push(MissionMessage {
            tick: Tick(9),
            text: "Hello|there".into(),
            critical: true,
        });
        a.pending = vec![0];
        a.status = MissionStatus::Accomplished;
        a.ended = Some((EndReason::Quit, Tick(500)));
        a.crew_start = Some(CrewCount {
            healthy: 20,
            wounded: 1,
            dead: 2,
        });
        a.start = Tick(2);
        a.dead = vec![false, true, false];
        a.credit.hit = vec![false, true, false];
        a.credit.weapon = vec![false; 3];
        a.player = Some(UnitId(1));
        let mut b = script();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.kills, a.kills);
        assert!(b.dormant[0].convoy.is_none());
    }
}
