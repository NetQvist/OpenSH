//! Reading the mission file's objectives, triggers, events and zones into the script.

use super::*;

impl Scan<'_> {
    /// Counts a kind of record the script does not understand.
    pub(super) fn unknown(&mut self, what: String) {
        *self.report.unknown_kinds.entry(what).or_default() += 1;
    }

    pub(super) fn objectives(&mut self) -> Vec<Objective> {
        let file = self.file;
        file.objectives
            .iter()
            .map(|o| {
                match &o.kind {
                    ObjectiveKind::Other(code) => self.unknown(format!("Objective Obj={code}")),
                    ObjectiveKind::ReachZone { zone }
                        if !file.zones.iter().any(|z| z.name == *zone) =>
                    {
                        self.unresolved.push(format!("objective zone '{zone}'"));
                    }
                    _ => {}
                }
                let importance = Importance::from_code(o.importance);
                if let Importance::Other(code) = importance {
                    self.unknown(format!("Objective ObjType={code}"));
                }
                Objective {
                    name: o.name.clone(),
                    kind: o.kind.clone(),
                    importance,
                    renown: o.renown,
                    status: ObjectiveStatus::Incomplete,
                    shown: importance.shown_at_start(),
                    settled_at: None,
                }
            })
            .collect()
    }

    pub(super) fn triggers(&mut self) -> Vec<Trigger> {
        let file = self.file;
        let names = self.names;
        let zone_index = |name: &str| file.zones.iter().position(|z| z.name == name);
        let objective_index = |name: &str| file.objectives.iter().position(|o| o.name == name);
        file.triggers
            .iter()
            .map(|t| {
                let condition = match &t.kind {
                    TriggerKind::ReachZone { zone } => match zone_index(zone) {
                        Some(i) => Condition::Zone(i),
                        None => {
                            self.unresolved.push(format!("trigger zone '{zone}'"));
                            Condition::Never
                        }
                    },
                    TriggerKind::Time { minutes } => {
                        let ticks = (minutes.max(0.0) * 60.0 * TICKS_PER_SECOND as f64).round();
                        Condition::Time(ticks as u64)
                    }
                    TriggerKind::Objective { objective, state } => {
                        if ![OBJ_STATE_COMPLETE, OBJ_STATE_FAILED, OBJ_STATE_UNSET].contains(state)
                        {
                            self.unknown(format!("Trigger ObjState={state}"));
                        }
                        match objective_index(objective) {
                            Some(i) => Condition::Objective(i, *state),
                            None => {
                                self.unresolved
                                    .push(format!("trigger objective '{objective}'"));
                                Condition::Never
                            }
                        }
                    }
                    TriggerKind::UnitDestroyed { unit } => match names.lookup(unit) {
                        Some(ids) if !ids.is_empty() => Condition::Unit(ids.clone()),
                        _ => {
                            self.unresolved.push(format!("trigger unit '{unit}'"));
                            Condition::Never
                        }
                    },
                    TriggerKind::ClassDestroyed { class, count } => Condition::Class(
                        class.to_ascii_lowercase(),
                        u32::try_from((*count).max(1)).unwrap_or(1),
                    ),
                    TriggerKind::Tonnage {
                        tonnage,
                        tonnage_type,
                    } => Condition::Tonnage(*tonnage, *tonnage_type),
                    TriggerKind::Other(code) => {
                        self.unknown(format!("Trigger Type={code}"));
                        Condition::Never
                    }
                };
                Trigger {
                    name: t.name.clone(),
                    condition,
                    fired: None,
                }
            })
            .collect()
    }

    pub(super) fn events(&mut self) -> Vec<Event> {
        let file = self.file;
        let names = self.names;
        let objective_index = |name: &str| file.objectives.iter().position(|o| o.name == name);
        file.events
            .iter()
            .map(|e| {
                let triggers = e
                    .triggers
                    .iter()
                    .map(|name| {
                        let i = file.triggers.iter().position(|t| &t.name == name);
                        if i.is_none() {
                            self.unresolved.push(format!("event trigger '{name}'"));
                        }
                        i
                    })
                    .collect();
                let action = match &e.action {
                    EventAction::Message {
                        text,
                        repeated,
                        critical,
                    } => Action::Message {
                        text: text.clone(),
                        repeated: *repeated,
                        critical: *critical,
                    },
                    EventAction::Objective { objective, command } => {
                        let i = objective_index(objective);
                        if i.is_none() {
                            self.unresolved
                                .push(format!("event objective '{objective}'"));
                        }
                        if command & !(CMD_SHOW | CMD_FAIL | CMD_COMPLETE) != 0 {
                            self.unknown(format!("Event objective Cmd={command}"));
                        }
                        Action::Objective(i, *command)
                    }
                    EventAction::Instance { instance, command } => {
                        if command & !(CMD_SPAWN | CMD_DELETE) != 0 {
                            self.unknown(format!("Event instance Cmd={command}"));
                        }
                        match names.lookup(instance) {
                            Some(ids) => Action::Instance(ids.clone(), *command),
                            None => {
                                self.unresolved.push(format!("event instance '{instance}'"));
                                Action::Nothing
                            }
                        }
                    }
                    EventAction::Other(code) => {
                        self.unknown(format!("Event Type={code}"));
                        Action::Nothing
                    }
                };
                Event {
                    name: e.name.clone(),
                    triggers,
                    action,
                    done: false,
                }
            })
            .collect()
    }
}

/// The zones of `file` in the mission frame of `origin`.
pub(super) fn zones(file: &MisFile, origin: WorldPos) -> Vec<Zone> {
    file.zones
        .iter()
        .map(|z| Zone {
            name: z.name.clone(),
            centre: if z.long.is_finite() && z.lat.is_finite() {
                let mut c = mission_frame_position(origin, z.long, z.lat, 0.0);
                c.y = 0.0;
                c
            } else {
                DVec3::splat(f64::INFINITY)
            },
            radius: z.radius_km.max(0.0) * 1000.0,
            heights: z.heights,
        })
        .collect()
}
