//! The repair work: blocked places, teams assigned, the upkeep each tick, flooding reports.

use super::*;

/// Why men cannot be sent into a hull compartment of the boat (`None`: they can, or it is
/// not a hull compartment): damaged to [`WRECKED_ROOM`] or destroyed ("Compartment
/// destroyed!" 416, the quarters' 415) or flooded to [`INACCESSIBLE_FLOODING`]
/// ("Compartment flooded!" 381, the quarters' 380). Shared by the damage-control team's
/// orders and the crew's moves (twoteam/damage_control_spec_two_team.md 4.1 (A); the
/// quarters' own lines are *our reading*).
pub fn blocked(
    state: &SimState,
    unit: UnitId,
    at: Compartment,
) -> Option<crate::crew::CrewRefusal> {
    use crate::crew::CrewRefusal;
    let row = state.damage.rows.get(unit.index())?;
    row.hull.filter(|h| h.submarine)?;
    let c = equipment::hull_index(at).filter(|&c| c < row.capacity.len() && row.present(c))?;
    let quarters = at.is_quarters();
    if row.destroyed[c] || structure_share(row, c) >= WRECKED_ROOM {
        return Some(if quarters {
            CrewRefusal::QuartersDestroyed
        } else {
            CrewRefusal::CompartmentDestroyed
        });
    }
    (row.flooded[c] >= INACCESSIBLE_FLOODING * row.capacity[c]).then_some(if quarters {
        CrewRefusal::QuartersFlooded
    } else {
        CrewRefusal::CompartmentFlooded
    })
}

/// Assigns the damage-control team (`None`: automatic). Refused, in this order, for a
/// location the boat lacks (`NotAccessible`), a destroyed or flooded compartment
/// ([`blocked`]), outside the pressure hull while submerged (`Submerged`: the game's
/// refusal, string 109), nothing to repair there (`NoDamageToRepair`, 41: no damage, or
/// only destroyed items, which wait for port) and without a live man in the team
/// (`NoRepairTeam`: "No repair team available", 504).
pub fn assign(
    state: &mut SimState,
    unit: UnitId,
    target: Option<Compartment>,
) -> Result<(), crate::crew::CrewRefusal> {
    use crate::crew::CrewRefusal;
    let Some(row) = state.damage.rows.get(unit.index()) else {
        return Err(CrewRefusal::NotAccessible);
    };
    if row.equipment.is_empty() {
        return Err(CrewRefusal::NotAccessible);
    }
    if let Some(t) = target {
        if !locations(row).contains(&t) {
            return Err(CrewRefusal::NotAccessible);
        }
        if let Some(r) = blocked(state, unit, t) {
            return Err(r);
        }
        if t.is_outside() && Env::of(state, unit).submerged {
            return Err(CrewRefusal::Submerged);
        }
        if urgency(row, t) <= 0.0 {
            return Err(CrewRefusal::NoDamageToRepair);
        }
        if let Some(crew) = state.crew.get(unit)
            && crew
                .members_in(Compartment::DamageControl)
                .iter()
                .all(|&m| !crew.members[usize::from(m)].alive())
        {
            return Err(CrewRefusal::NoRepairTeam);
        }
    }
    state.damage.rows[unit.index()].repair.order = target;
    Ok(())
}

/// One tick of damage control for a live boat: the team's place, leak sealing, clearing
/// the water, repairs and their events.
pub(in crate::damage) fn upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let row = &state.damage.rows[id.index()];
    if row.equipment.is_empty() && row.zone_damage.is_empty() {
        return;
    }
    // Nothing to repair and the team at rest (every intact boat, most of the time): what
    // the full pass below would do, without the crew's factors and the walk over the
    // locations. An order where nothing waits is dropped, the team stays where it is (no
    // place to go), nobody works.
    if row.repair.at.is_none() && row.nothing_to_repair() {
        state.damage.rows[id.index()].repair.order = None;
        if let Some(crew) = state.crew.get_mut(id) {
            crew.set_repairing(false);
        }
        return;
    }
    let env = Env::of(state, id);
    let tick = state.tick;
    let row = &mut state.damage.rows[id.index()];
    // Where the team goes: the player's order while work waits there; without one it stays
    // idle (twoteam/damage_control_spec_two_team.md 4.3 (A?): nothing places it), or with
    // the extra `auto_repair_team` goes to the most urgent place it can reach.
    let places = locations(row);
    if let Some(o) = row.repair.order
        && urgency(row, o) <= 0.0
    {
        row.repair.order = None;
    }
    let reachable = |row: &Row, at: Compartment| env.accessible(row, at) && env.team > 0.0;
    let at = row.repair.order.filter(|&o| reachable(row, o)).or_else(|| {
        if !env.auto_team {
            return None;
        }
        places
            .iter()
            .copied()
            .filter(|&p| reachable(row, p))
            .map(|p| (p, urgency(row, p)))
            .filter(|(_, u)| *u > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    });
    if at != row.repair.at {
        row.repair.at = at;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::RepairTeamMoved {
                unit: id,
                location: at,
            },
        });
    }
    // The work is done in steps of one second's worth once a second has gathered
    // ([`WORK_STEP_TICKS`]); between them nobody's work shows, but the team still works.
    let dt = if tick.0.is_multiple_of(WORK_STEP_TICKS) {
        WORK_STEP_TICKS as f64 * DT
    } else {
        0.0
    };
    let mut team_working = false;
    for &place in &places {
        team_working |= work_at(&env, row, place, at, id, tick, dt, events);
    }
    if let Some(crew) = state.crew.get_mut(id) {
        crew.set_repairing(team_working);
    }
}

/// The repair work at `place` this tick (the team there when `at` is `place`): every job
/// at once, each at the place's full speed (twoteam/damage_control_spec_two_team.md 4.6
/// (A)): leaks sealed, the water standing in the room cleared while any hole still lets
/// water in (spec 5.5), the structure and its hole mended together (5.4), every damaged item
/// repaired, `dt` seconds' worth (0: no step this tick). Returns whether the team works
/// (a step of [`upkeep`]).
#[allow(clippy::too_many_arguments)]
fn work_at(
    env: &Env,
    row: &mut Row,
    place: Compartment,
    at: Option<Compartment>,
    id: UnitId,
    tick: crate::time::Tick,
    dt: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let team_here = at == Some(place);
    let speed = env.speed(row, place, team_here);
    if speed <= 0.0 {
        return false;
    }
    let team_working = team_here && env.team > 0.0 && env.team_strength > 0.0;
    if dt <= 0.0 {
        return team_working;
    }
    let (local, team) = env.power(row, place, team_here);
    let hull = equipment::hull_index(place);
    // Leaks (scripted and sea-floor leaks) are sealed at their own rate.
    if let Some(c) = hull
        && row.leak[c] > 0.0
        && (local > 0.0 || team > 0.0)
    {
        let decay = (-dt * local.max(team) / LEAK_REPAIR_TIME).exp();
        row.leak[c] *= decay;
        if row.leak[c] < LEAK_STOPPED {
            row.leak[c] = 0.0;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::LeakStopped {
                    unit: id,
                    compartment: c as u8,
                },
            });
        }
    }
    // The water standing in the room: cleared at the repair pace (a whole room in
    // [`FLOOD_CLEAR_PACE`] at speed 1; the realism switch slows it as every repair), even
    // while the sea still comes in (the level falls only when the clearing beats the
    // inflow, spec 5.5).
    if let Some(c) = hull
        && row.flooded[c] > 0.0
    {
        row.flooded[c] = (row.flooded[c]
            - row.capacity[c] * speed * dt / (FLOOD_CLEAR_PACE * env.slow))
            .max(0.0);
    }
    for job in jobs_at(row, place) {
        match job {
            Job::Structure(c) => {
                let cap = row.zone(c).hit_points * ZONE_HP_SCALE;
                let step = speed * dt / env.pace(false) * cap;
                let flooding = row.hole_inflow(c) > 0.0;
                row.zone_damage[c] = (row.zone_damage[c] - step).max(0.0);
                // The hole shrinks with the damage at the same pace (spec 5.4); below
                // `Critic Flotation` the water stops (`LeakStopped`).
                row.hole[c] = (row.hole[c] - step).clamp(0.0, row.zone_damage[c]);
                if flooding && row.hole_inflow(c) <= 0.0 {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::LeakStopped {
                            unit: id,
                            compartment: c as u8,
                        },
                    });
                }
                if row.zone_damage[c] <= 0.0 {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::CompartmentRepaired {
                            unit: id,
                            compartment: c as u8,
                        },
                    });
                }
            }
            // A zone outside the pressure hull: its own structure.
            Job::Outer(o) => {
                let Some(z) = row.outer[o] else { continue };
                let cap = z.hit_points * ZONE_HP_SCALE;
                let step = speed * dt / env.pace(false);
                row.outer_damage[o] = (row.outer_damage[o] - step * cap).max(0.0);
                if row.outer_damage[o] <= 0.0 {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::CompartmentRepaired {
                            unit: id,
                            compartment: (super::super::BOAT_COMPARTMENTS.len() + o) as u8,
                        },
                    });
                }
            }
            Job::Item(k) => {
                let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
                let step = speed * dt / env.pace(true);
                row.item_damage[k] = (row.item_damage[k] - step * cap).max(0.0);
                super::super::report_item(row, id, k, tick, events);
            }
        }
    }
    team_working
}

/// One repair job of a location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// A hull compartment's structure (index into the hull rows).
    Structure(usize),
    /// A zone outside the pressure hull (tower, casing, flak; index into `outer`).
    Outer(usize),
    /// An item of equipment (index into `equipment`).
    Item(usize),
}

/// The repair jobs waiting at `place`, all worked at once: the structure (a compartment's or
/// an outer zone's) and the items. Destroyed parts and items at whole damage wait for port.
fn jobs_at(row: &Row, place: Compartment) -> Vec<Job> {
    let mut jobs = Vec::new();
    if let Some(c) = equipment::hull_index(place)
        && !row.destroyed[c]
        && structure_share(row, c) > 0.0
    {
        jobs.push(Job::Structure(c));
    }
    if let Some(o) = equipment::outer_index(place)
        && row.outer_damage[o] > 0.0
        && row.outer[o].is_some()
    {
        jobs.push(Job::Outer(o));
    }
    jobs.extend(
        (0..row.equipment.len())
            .filter(|&k| {
                row.equipment[k].location == place
                    && item_repairable(row, k)
                    && row.item_damage[k] > 0.0
            })
            .map(Job::Item),
    );
    jobs
}

/// Flooding levels and the "cannot stop the flooding" report after the water moved: the
/// water the crew cannot seal comes into a room faster than a full crew clears it
/// ([`FLOOD_CLEAR_PACE`] per whole room); cleared below 90 % of that.
pub(in crate::damage) fn report_flooding(
    state: &mut SimState,
    id: UnitId,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let row = &mut state.damage.rows[id.index()];
    for c in 0..row.flooded.len() {
        let inflow = row.sea_inflow(c) > 0.0;
        let level = FloodLevel::of(row.fill(c), inflow);
        let last = row.flood_level.get(c).copied().unwrap_or(FloodLevel::None);
        if level != last {
            row.flood_level[c] = level;
            if level > last {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::FloodingChanged {
                        unit: id,
                        compartment: c as u8,
                        level,
                    },
                });
            }
        }
    }
    let beyond = |share: f64| {
        (0..row.flooded.len()).any(|c| {
            row.flooded[c] < row.capacity[c]
                && row.inflow[c] + row.breach[c] > share * row.capacity[c] / FLOOD_CLEAR_PACE + 1e-9
        })
    };
    let uncontrolled = if row.repair.uncontrolled {
        beyond(0.9)
    } else {
        beyond(1.0)
    };
    if uncontrolled && !row.repair.uncontrolled {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::FloodingUncontrolled { unit: id },
        });
    }
    row.repair.uncontrolled = uncontrolled;
}
