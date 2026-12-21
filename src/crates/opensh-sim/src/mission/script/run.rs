//! The script's tick: hits and deaths noted, dormant groups woken, units leaving.

use super::*;

/// The tick's mission step (see the module documentation). Does nothing without a script.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let Some(mut script) = state.mission.take() else {
        return;
    };
    run(&mut script, state, events);
    state.mission = Some(script);
}

pub(super) fn emit(events: &mut Vec<SimEvent>, tick: Tick, kind: SimEventKind) {
    events.push(SimEvent { tick, kind });
}

pub(super) fn run(s: &mut MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    if s.crew_start.is_none() {
        s.start = tick;
        s.player = state.player();
        s.crew_start = Some(CrewCount::of(state, s.player));
        s.others = state.players().filter(|&p| Some(p) != s.player).collect();
        s.others_crew_start = s
            .others
            .iter()
            .map(|&p| CrewCount::of(state, Some(p)))
            .collect();
    }
    s.dead.resize(n, false);

    note_hits(s, state, events);
    note_deaths(s, state);

    if s.ended.is_some() {
        return;
    }

    // Dormant units whose delay ran out.
    for d in 0..s.dormant.len() {
        if !s.dormant[d].woken && s.dormant[d].at <= tick {
            wake(s, state, d, events);
        }
    }
    leave(s, state, events);
    exit_units(s, state, events);

    // Objectives, triggers and events until nothing changes (bounded: each pass either
    // runs an event, which runs once, or stops).
    for _ in 0..=s.events.len() {
        settle_objectives(s, state, events);
        fire_triggers(s, state);
        if !run_events(s, state, events) {
            break;
        }
    }

    deliver(s, state, events);
    settle_status(s, state, events);
}

/// The player boats' hits of this tick (events of the current tick, read back from the
/// end; `crate::credit`).
pub(super) fn note_hits(s: &mut MissionScript, state: &SimState, events: &[SimEvent]) {
    if s.player.is_none() {
        return;
    }
    let players: Vec<UnitId> = s.players().collect();
    let now = state.tick;
    let first = events.len() - events.iter().rev().take_while(|e| e.tick == now).count();
    s.credit.note_all(state, &players, &events[first..]);
}

/// Every ship, boat or aircraft that is dead and was not counted yet (removed units —
/// dormant, landed, streamed out — are not deaths).
pub(super) fn note_deaths(s: &mut MissionScript, state: &SimState) {
    for (i, u) in state.units.iter().enumerate() {
        if u.alive
            || u.removed
            || s.dead[i]
            || !matches!(
                u.kind,
                UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
            )
        {
            continue;
        }
        s.dead[i] = true;
        let id = UnitId(i as u32);
        let class = state.class_of(id);
        let tonnage = if matches!(u.kind, UnitKind::Aircraft) {
            0.0
        } else {
            s.tonnage_of(state, id)
        };
        s.kills.push(KillRecord {
            unit: id,
            name: u.name.clone(),
            class: class.name.clone(),
            kind: u.kind,
            category: class.category(),
            side: u.side,
            tonnage,
            tick: state.tick,
            by_player: !u.player && s.credit.hit(id),
        });
        if !s.others.is_empty() {
            // Several boats: which one it is credited to (kept beside the kills).
            s.kill_by.resize(s.kills.len() - 1, None);
            s.kill_by
                .push((!u.player).then(|| s.credit.by(id)).flatten());
        }
    }
}

/// Wakes dormant entry `d`: its units enter the mission where they were placed.
pub(super) fn wake(
    s: &mut MissionScript,
    state: &mut SimState,
    d: usize,
    events: &mut Vec<SimEvent>,
) {
    // A unit whose exit time has come does not enter any more.
    let exited = s.exited_by(state.tick);
    let entry = &mut s.dormant[d];
    if entry.woken {
        return;
    }
    entry.woken = true;
    let mut woken = Vec::new();
    for &id in &entry.units {
        if let Some(u) = state.units.get_mut(id.index())
            && u.removed
            && !u.player
            && !exited.contains(&id)
        {
            u.alive = true;
            u.removed = false;
            u.spawned = state.tick;
            woken.push(id);
        }
    }
    if !woken.is_empty() {
        state.refresh_live();
    }
    if let Some((ids, leader, date)) = entry.convoy.take() {
        crate::convoy::form(state, &ids, leader, date);
    }
    if !woken.is_empty() {
        tracing::debug!(units = woken.len(), "mission: units entered");
        emit(
            events,
            state.tick,
            SimEventKind::MissionUnitsEntered { units: woken },
        );
    }
}

/// Takes out the units whose mission route has ended and that leave at its end
/// (`DeleteOnLastWaypoint`): a unit keeping station in a convoy when the convoy's route
/// ended, any other when its helmsman finished the mission route. Removed, not sunk
/// (`remove_units`); `MissionUnitsLeft`. A route that loops for ever never ends.
pub(super) fn leave(s: &MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut gone = Vec::new();
    for l in &s.leave_at_end {
        let Some(u) = state.units.get(l.unit.index()) else {
            continue;
        };
        if !u.alive || u.removed || u.player {
            continue;
        }
        let ended = if state.convoy.steers(l.unit) {
            state
                .convoy
                .convoy_of(l.unit)
                .is_some_and(|c| state.convoy.route_finished(c))
        } else {
            state.ai.helmsman(l.unit).is_some_and(|h| {
                h.finished && h.route.waypoints.last().map(|w| w.position) == Some(l.last)
            })
        };
        if ended {
            gone.push(l.unit);
        }
    }
    if !gone.is_empty() {
        super::super::remove_units_unless(state, &gone, |id| s.may_return(id));
        tracing::debug!(
            units = gone.len(),
            "mission: units left at their last waypoint"
        );
        emit(
            events,
            state.tick,
            SimEventKind::MissionUnitsLeft { units: gone },
        );
    }
}

/// Takes out the units whose exit date and time have come ([`ExitAt`]; a group whole on
/// its command unit's, stopped or under way; `documentation/simulation/mission-script.md`):
/// removed, not sunk (`remove_units`); `MissionUnitsLeft`. The player's boat never leaves.
pub(super) fn exit_units(s: &MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !s.exits.iter().any(|e| e.at <= state.tick) {
        return;
    }
    let gone: Vec<UnitId> = s
        .exited_by(state.tick)
        .into_iter()
        .filter(|id| {
            state
                .units
                .get(id.index())
                .is_some_and(|u| u.alive && !u.removed && !u.player)
        })
        .collect();
    if !gone.is_empty() {
        super::super::remove_units_unless(state, &gone, |id| s.may_return(id));
        tracing::debug!(units = gone.len(), "mission: units left on their exit date");
        emit(
            events,
            state.tick,
            SimEventKind::MissionUnitsLeft { units: gone },
        );
    }
}

/// Spawns (wakes) or deletes `units` for an instance event.
pub(super) fn instance(
    s: &mut MissionScript,
    state: &mut SimState,
    units: &[UnitId],
    command: i64,
    events: &mut Vec<SimEvent>,
) {
    if command & CMD_SPAWN != 0 {
        let entries: Vec<usize> = (0..s.dormant.len())
            .filter(|&d| s.dormant[d].units.iter().any(|u| units.contains(u)))
            .collect();
        for d in entries {
            wake(s, state, d, events);
        }
    }
    if command & CMD_DELETE != 0 {
        super::super::remove_units_unless(state, units, |id| s.may_return(id));
    }
}

/// Whether any player boat of `s` ([`MissionScript::players`]) is inside zone `z`.
pub(super) fn any_in_zone(state: &SimState, s: &MissionScript, z: &Zone) -> bool {
    s.players().any(|p| in_zone(state, Some(p), z))
}

/// Whether the player's boat is inside zone `z`.
pub(super) fn in_zone(state: &SimState, player: Option<UnitId>, z: &Zone) -> bool {
    let Some(p) = player.filter(|p| state.units[p.index()].alive) else {
        return false;
    };
    let pos = state.bodies[p.index()].position;
    let (dx, dz) = (pos.x - z.centre.x, pos.z - z.centre.z);
    if dx * dx + dz * dz > z.radius * z.radius {
        return false;
    }
    z.heights.is_none_or(|(lo, hi)| pos.y >= lo && pos.y <= hi)
}
