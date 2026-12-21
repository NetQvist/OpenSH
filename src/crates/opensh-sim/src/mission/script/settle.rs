//! Settling the script each tick: objectives, triggers, events, messages, the mission's status.

use super::*;

/// Sets objective `i` to `status` (complete or failed) while it is still open: an objective
/// once complete or failed never changes again, by its own goal or by an event (the lock,
/// *reference*).
pub(super) fn settle(
    s: &mut MissionScript,
    i: usize,
    status: ObjectiveStatus,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let o = &mut s.objectives[i];
    if o.status != ObjectiveStatus::Incomplete || status == ObjectiveStatus::Incomplete {
        return;
    }
    o.status = status;
    o.settled_at = Some(tick);
    if status == ObjectiveStatus::Complete && o.importance == Importance::Bonus {
        o.shown = true;
    }
    tracing::info!(objective = %o.name, ?status, "mission: objective");
    emit(
        events,
        tick,
        SimEventKind::ObjectiveChanged {
            objective: i as u16,
            name: o.name.clone(),
            status,
            shown: o.shown,
        },
    );
}

/// Completes the objectives whose own goal is met.
pub(super) fn settle_objectives(
    s: &mut MissionScript,
    state: &SimState,
    events: &mut Vec<SimEvent>,
) {
    for i in 0..s.objectives.len() {
        if s.objectives[i].status != ObjectiveStatus::Incomplete {
            continue;
        }
        let done = match &s.objectives[i].kind {
            ObjectiveKind::DestroyClass { class, count } => {
                i64::from(s.destroyed_of_class(state, class)) >= (*count).max(1)
            }
            ObjectiveKind::ReachZone { zone } => s
                .zones
                .iter()
                .find(|z| z.name == *zone)
                .is_some_and(|z| any_in_zone(state, s, z)),
            ObjectiveKind::SinkTonnage {
                tonnage,
                tonnage_type,
            } => *tonnage > 0.0 && s.tonnage(*tonnage_type) >= *tonnage,
            ObjectiveKind::Other(_) => false,
        };
        if done {
            settle(s, i, ObjectiveStatus::Complete, state.tick, events);
        }
    }
}

/// Fires (latches) the triggers whose condition holds.
pub(super) fn fire_triggers(s: &mut MissionScript, state: &SimState) {
    let elapsed = state.tick.0.saturating_sub(s.start.0);
    for t in 0..s.triggers.len() {
        if s.triggers[t].fired.is_some() {
            continue;
        }
        let holds = match &s.triggers[t].condition {
            Condition::Zone(z) => any_in_zone(state, s, &s.zones[*z]),
            Condition::Time(ticks) => elapsed >= *ticks,
            Condition::Objective(i, want) => {
                let status = s.objectives[*i].status;
                match *want {
                    OBJ_STATE_COMPLETE => status == ObjectiveStatus::Complete,
                    OBJ_STATE_FAILED => status == ObjectiveStatus::Failed,
                    _ => false,
                }
            }
            Condition::Unit(ids) => ids.iter().any(|u| s.dead.get(u.index()) == Some(&true)),
            Condition::Class(class, count) => s.destroyed_of_class(state, class) >= *count,
            Condition::Tonnage(tons, kind) => *tons > 0.0 && s.tonnage(*kind) >= *tons,
            Condition::Never => false,
        };
        if holds {
            tracing::debug!(trigger = %s.triggers[t].name, "mission: trigger fired");
            s.triggers[t].fired = Some(state.tick);
        }
    }
}

/// Runs the events whose triggers have all fired; true if any ran.
pub(super) fn run_events(
    s: &mut MissionScript,
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
) -> bool {
    let mut any = false;
    for e in 0..s.events.len() {
        let ev = &s.events[e];
        if ev.done
            || ev.triggers.is_empty()
            || !ev
                .triggers
                .iter()
                .all(|t| t.is_some_and(|t| s.triggers[t].fired.is_some()))
        {
            continue;
        }
        s.events[e].done = true;
        any = true;
        tracing::debug!(event = %s.events[e].name, "mission: event");
        match s.events[e].action.clone() {
            Action::Message { .. } => s.pending.push(e),
            Action::Objective(Some(i), command) => {
                // Showing makes a hidden primary a primary and a hidden secondary a
                // secondary (`Objective::counts_as_primary`), settled or not.
                if command & CMD_SHOW != 0 && !s.objectives[i].shown {
                    s.objectives[i].shown = true;
                    emit(
                        events,
                        state.tick,
                        SimEventKind::ObjectiveChanged {
                            objective: i as u16,
                            name: s.objectives[i].name.clone(),
                            status: s.objectives[i].status,
                            shown: true,
                        },
                    );
                }
                // One event doing both: complete wins (twoteam/behaviour_spec_two_team.md
                // 9.2d (A)); a settled objective ignores the second, and an objective
                // already complete or failed ignores both (`settle`).
                if command & CMD_COMPLETE != 0 {
                    settle(s, i, ObjectiveStatus::Complete, state.tick, events);
                }
                if command & CMD_FAIL != 0 {
                    settle(s, i, ObjectiveStatus::Failed, state.tick, events);
                }
            }
            Action::Objective(None, _) | Action::Nothing => {}
            Action::Instance(units, command) => instance(s, state, &units, command, events),
        }
    }
    any
}

/// Whether the player can receive radio messages: surfaced or at periscope depth (the
/// career's rule, *ours*). Without a boat, always. Also the packs' "near the surface" for
/// fog slowing time compression (`attention`).
pub(crate) fn can_listen(state: &SimState, player: Option<UnitId>) -> bool {
    let Some(p) = player else {
        return true;
    };
    let body = &state.bodies[p.index()];
    let periscope = match &state.class_of(p).params {
        ClassParams::Submarine(sp) => sp.depths.reference_depth(sp.depths.periscope),
        _ => 0.0,
    };
    SubmarineParams::surfaced(body) || body.depth() <= periscope.max(0.0) + 1.0
}

/// Whether the player's radio receives: `can_listen` (the radio aerial does not matter:
/// `fittings`).
pub fn can_receive(state: &SimState, player: Option<UnitId>) -> bool {
    can_listen(state, player)
}

/// Delivers the waiting messages: at once, or (repeated until received) when the boat
/// can listen.
pub(super) fn deliver(s: &mut MissionScript, state: &SimState, events: &mut Vec<SimEvent>) {
    if s.pending.is_empty() {
        return;
    }
    // Any player boat that can listen receives it (the pack shares one message list).
    let listen = s.player.is_none() || s.players().any(|p| can_receive(state, Some(p)));
    let mut waiting = Vec::new();
    for e in std::mem::take(&mut s.pending) {
        let Action::Message {
            text,
            repeated,
            critical,
        } = &s.events[e].action
        else {
            continue;
        };
        if !listen {
            // Repeated messages wait until received; a non-repeating one that cannot be
            // received at that moment counts as delivered (its event is done) but never
            // reaches the player (twoteam/behaviour_spec_two_team.md 9.5 (A)).
            if *repeated {
                waiting.push(e);
            } else {
                tracing::info!(text = %text, "mission: message lost (cannot receive)");
            }
            continue;
        }
        tracing::info!(text = %text, "mission: message");
        s.messages.push(MissionMessage {
            tick: state.tick,
            text: text.clone(),
            critical: *critical,
        });
        emit(
            events,
            state.tick,
            SimEventKind::MissionMessage {
                text: text.clone(),
                critical: *critical,
            },
        );
    }
    s.pending = waiting;
}

/// The mission's status: boat lost (ends the mission), a primary failed, or every
/// primary complete (at least one primary objective).
pub(super) fn settle_status(s: &mut MissionScript, state: &SimState, events: &mut Vec<SimEvent>) {
    // Lost when every player boat is (multiplayer: the others play on, observers).
    let lost = s.player.is_some()
        && s.players()
            .all(|p| !state.units[p.index()].alive && !state.units[p.index()].removed);
    let primaries = || s.objectives.iter().filter(|o| o.counts_as_primary());
    let status = if lost {
        MissionStatus::BoatLost
    } else if primaries().any(|o| o.status == ObjectiveStatus::Failed) {
        MissionStatus::Failed
    } else if primaries().next().is_some()
        && primaries().all(|o| o.status == ObjectiveStatus::Complete)
    {
        MissionStatus::Accomplished
    } else {
        s.status
    };
    if status != s.status {
        s.status = status;
        tracing::info!(?status, "mission: status");
        emit(
            events,
            state.tick,
            SimEventKind::MissionStatusChanged { status },
        );
    }
    if lost {
        s.end(EndReason::BoatLost, state.tick);
    }
}
