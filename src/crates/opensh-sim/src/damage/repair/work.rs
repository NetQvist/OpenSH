//! The repair work: blocked places, teams assigned, the upkeep each tick, flooding reports.

use super::*;

/// Why men cannot be sent into a hull compartment of the boat (`None`: they can, or it is
/// not a hull compartment): destroyed ("Compartment destroyed!" 416, the quarters' 415) or
/// flooded to [`INACCESSIBLE_FLOODING`] ("Compartment flooded!" 381, the quarters' 380).
/// Shared by the damage-control team's orders and the crew's moves (*our reading* of the
/// data's lines: when they are given is not observed).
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
    if row.destroyed[c] {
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

/// One tick of damage control for a live boat: the team's place, leak sealing, repairs,
/// pumping (returns the bilge pump output, m³/s) and their events.
pub(in crate::damage) fn upkeep(
    state: &mut SimState,
    id: UnitId,
    events: &mut Vec<SimEvent>,
) -> f64 {
    let pump_health = state.damage.system_health(id, BoatSystem::Pumps);
    let row = &state.damage.rows[id.index()];
    if row.equipment.is_empty() && row.zone_damage.is_empty() {
        return 0.0;
    }
    // Nothing to repair and the team at rest (every intact boat, most of the time): what
    // the full pass below would do, without the crew's factors and the walk over the
    // locations. An order where nothing waits is dropped, the team stays where it is (no
    // place to go), nobody works; the pumps as below.
    if row.repair.at.is_none() && row.nothing_to_repair() {
        let silent = state.sensors.acoustic.silent_running(id) && !state.physics.pumps_anyway(id);
        let keel = super::super::keel_of(row, &state.bodies[id.index()]);
        let broken = row.broken;
        state.damage.rows[id.index()].repair.order = None;
        if let Some(crew) = state.crew.get_mut(id) {
            crew.set_repairing(false);
        }
        return if silent || broken {
            0.0
        } else {
            pump_capacity(keel, pump_health)
        };
    }
    let env = Env::of(state, id);
    let tick = state.tick;
    let row = &mut state.damage.rows[id.index()];
    // Where the team goes: the player's order while work waits there, else the most
    // urgent place it can reach.
    let places = locations(row);
    if let Some(o) = row.repair.order
        && urgency(row, o) <= 0.0
    {
        row.repair.order = None;
    }
    let reachable = |row: &Row, at: Compartment| env.accessible(row, at) && env.team > 0.0;
    let at = row.repair.order.filter(|&o| reachable(row, o)).or_else(|| {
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
    let mut team_working = false;
    for &place in &places {
        team_working |= work_at(&env, row, place, at, id, tick, events);
    }
    if let Some(crew) = state.crew.get_mut(id) {
        crew.set_repairing(team_working);
    }
    // The pumps: stopped while silent unless the boat must pump (`env.silent`).
    let row = &state.damage.rows[id.index()];
    if env.silent || row.broken {
        0.0
    } else {
        pump_capacity(env.keel, pump_health)
    }
}

/// The repair work at `place` this tick (the team there when `at` is `place`): leaks first,
/// then the structure, then the most damaged equipment. Returns whether the team worked
/// (a step of [`upkeep`]).
fn work_at(
    env: &Env,
    row: &mut Row,
    place: Compartment,
    at: Option<Compartment>,
    id: UnitId,
    tick: crate::time::Tick,
    events: &mut Vec<SimEvent>,
) -> bool {
    let mut team_working = false;
    let team_here = at == Some(place);
    let (local, team) = env.power(row, place, team_here);
    let hull = equipment::hull_index(place);
    // Leaks first.
    if let Some(c) = hull
        && row.leak[c] > 0.0
    {
        if local <= 0.0 && team <= 0.0 {
            return team_working;
        }
        let decay = (-DT * local.max(team) / LEAK_REPAIR_TIME).exp();
        row.leak[c] *= decay;
        team_working |= team > 0.0;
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
        return team_working;
    }
    // Then the structure, then the equipment, most damaged first, at the basic pace
    // times the crew's speed (the team on top where it works).
    let speed = env.speed(row, place, team_here);
    if speed <= 0.0 {
        return team_working;
    }
    let team_helps = team_here && env.team > 0.0 && env.team_strength > 0.0;
    if let Some(c) = hull.filter(|&c| !row.destroyed[c]) {
        let share = structure_share(row, c);
        if share > 0.0 {
            let cap = row.zone(c).hit_points * ZONE_HP_SCALE;
            let step = speed * DT / env.pace(share, false);
            let flooding = row.hole_inflow(c) > 0.0;
            row.zone_damage[c] = (row.zone_damage[c] - step * cap).max(0.0);
            // The hole closes with the structure; below `Critic Flotation` the water
            // stops (`LeakStopped`).
            row.hole[c] = row.hole[c].min(row.zone_damage[c]);
            if flooding && row.hole_inflow(c) <= 0.0 {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::LeakStopped {
                        unit: id,
                        compartment: c as u8,
                    },
                });
            }
            team_working |= team_helps;
            if row.zone_damage[c] <= 0.0 {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::CompartmentRepaired {
                        unit: id,
                        compartment: c as u8,
                    },
                });
            }
            return team_working;
        }
    }
    // A zone outside the pressure hull: its own structure first, as a compartment's.
    if let Some(o) = equipment::outer_index(place).filter(|&o| row.outer_damage[o] > 0.0)
        && let Some(z) = row.outer[o]
    {
        let share = row.outer_share(o);
        let cap = z.hit_points * ZONE_HP_SCALE;
        let step = speed * DT / env.pace(share, false);
        row.outer_damage[o] = (row.outer_damage[o] - step * cap).max(0.0);
        team_working |= team_helps;
        if row.outer_damage[o] <= 0.0 {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CompartmentRepaired {
                    unit: id,
                    compartment: (super::super::BOAT_COMPARTMENTS.len() + o) as u8,
                },
            });
        }
        return team_working;
    }
    let worst = (0..row.equipment.len())
        .filter(|&k| {
            row.equipment[k].location == place && !row.item_destroyed[k] && row.item_damage[k] > 0.0
        })
        // The most damaged; the first in data order among equals.
        .min_by(|&a, &b| item_share(row, b).total_cmp(&item_share(row, a)));
    if let Some(k) = worst {
        let share = item_share(row, k);
        let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
        let step = speed * DT / env.pace(share, true);
        row.item_damage[k] = (row.item_damage[k] - step * cap).max(0.0);
        team_working |= team_helps;
        super::super::report_item(row, id, k, tick, events);
    }
    team_working
}

/// Flooding levels and the "cannot stop the flooding" report after the water moved: the
/// water the crew cannot seal comes in faster than the pumps could remove it at this depth
/// (running or not); cleared below 90 % of their output.
pub(in crate::damage) fn report_flooding(
    state: &mut SimState,
    id: UnitId,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let body = state.bodies[id.index()];
    let health = state.damage.system_health(id, BoatSystem::Pumps);
    let row = &mut state.damage.rows[id.index()];
    let keel = super::super::keel_of(row, &body);
    let pf = pressure_factor(keel);
    let pumps = if row.broken {
        0.0
    } else {
        pump_capacity(keel, health)
    };
    for c in 0..row.flooded.len() {
        let inflow = row.sea_inflow(c, pf) > 0.0;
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
    let unstoppable: f64 = (0..row.flooded.len())
        .filter(|&c| row.flooded[c] < row.capacity[c])
        .map(|c| row.inflow[c] + row.breach[c] * pf)
        .sum();
    let uncontrolled = if row.repair.uncontrolled {
        unstoppable > 0.9 * pumps
    } else {
        unstoppable > pumps + 1e-9
    };
    if uncontrolled && !row.repair.uncontrolled {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::FloodingUncontrolled { unit: id },
        });
    }
    row.repair.uncontrolled = uncontrolled;
}
