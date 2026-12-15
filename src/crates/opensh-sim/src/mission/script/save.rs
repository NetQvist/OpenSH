//! Save of the mission script (`[sim mission]`, present when the scenario has a script):
//! what changes during play: per objective its status, visibility and settle tick; per
//! trigger the tick it fired; per event whether it ran; the dormant groups' wake state;
//! the deaths and messages recorded, the messages waiting, the mission status and end,
//! the crew count at the start, the start tick, the dead / hit-by-player / player-weapon
//! flags and the player's unit.
//!
//! Left out: the parsed definitions (names, objective kinds, trigger conditions, event
//! actions, zones, class tonnage, the load report), which the rebuild makes identically
//! from the mission file, and each dormant entry's unit list and wake time (set when the
//! scenario is built; only its `woken` flag and whether its convoy is still waiting to
//! be formed change), the units that leave at their last waypoint (a unit that left is
//! `removed` in the units' save) and the random placement (the rebuild draws it again
//! from the same seed).

use opensh_save::persist::{join, load_option_with, load_slice, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::{
    CrewCount, Dormant, EndReason, Event, KillRecord, MissionMessage, MissionScript, MissionStatus,
    Objective, ObjectiveStatus, Trigger,
};
use crate::state::{ShipCategory, Side, UnitId, UnitKind};
use crate::time::Tick;

persist_enum!(ObjectiveStatus {
    Incomplete,
    Complete,
    Failed
});
persist_enum!(MissionStatus {
    InProgress,
    Accomplished,
    Failed,
    BoatLost
});
persist_enum!(EndReason { BoatLost, Quit });
persist_enum!(ShipCategory {
    Merchant,
    Warship,
    Submarine,
    Other
});
persist_struct!(CrewCount {
    healthy,
    wounded,
    dead
});
persist_struct!(Objective {
    status,
    shown,
    settled_at
} [skip: name, kind, importance, renown]);
persist_struct!(Trigger { fired } [skip: name, condition]);
persist_struct!(Event { done } [skip: name, triggers, action]);
persist_struct!(KillRecord {
    unit,
    name,
    class,
    kind,
    category,
    side,
    tonnage,
    tick,
    by_player
});
persist_struct!(MissionMessage {
    tick,
    text,
    critical
});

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

impl Persist for Dormant {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.woken.save(s, &join(key, "woken"));
        self.convoy.is_some().save(s, &join(key, "convoy_waiting"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.woken.load(s, &join(key, "woken"))?;
        let mut waiting = false;
        waiting.load(s, &join(key, "convoy_waiting"))?;
        if !waiting {
            self.convoy = None;
        }
        Ok(())
    }
}

impl Persist for MissionScript {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        save_slice(s, &k("objectives"), &self.objectives);
        save_slice(s, &k("triggers"), &self.triggers);
        save_slice(s, &k("events"), &self.events);
        save_slice(s, &k("dormant"), &self.dormant);
        self.kills.save(s, &k("kills"));
        self.messages.save(s, &k("messages"));
        self.pending.save(s, &k("pending"));
        self.status.save(s, &k("status"));
        save_option(s, &k("ended"), &self.ended);
        self.crew_start.save(s, &k("crew_start"));
        self.start.save(s, &k("start"));
        self.dead.save(s, &k("dead"));
        self.credit.hit.save(s, &k("hit_by_player"));
        self.credit.weapon.save(s, &k("player_weapon"));
        save_option(s, &k("player"), &self.player);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        load_slice(s, &k("objectives"), &mut self.objectives)?;
        load_slice(s, &k("triggers"), &mut self.triggers)?;
        load_slice(s, &k("events"), &mut self.events)?;
        load_slice(s, &k("dormant"), &mut self.dormant)?;
        self.kills.load(s, &k("kills"))?;
        self.messages.load(s, &k("messages"))?;
        self.pending.load(s, &k("pending"))?;
        self.status.load(s, &k("status"))?;
        load_option_with(s, &k("ended"), &mut self.ended, || {
            (EndReason::Quit, Tick(0))
        })?;
        self.crew_start.load(s, &k("crew_start"))?;
        self.start.load(s, &k("start"))?;
        self.dead.load(s, &k("dead"))?;
        self.credit.hit.load(s, &k("hit_by_player"))?;
        self.credit.weapon.load(s, &k("player_weapon"))?;
        load_option_with(s, &k("player"), &mut self.player, || UnitId(0))
    }
}

#[cfg(test)]
mod tests {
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
