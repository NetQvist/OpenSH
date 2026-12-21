//! Reactions to the tick's events ([`update`]): the hits a convoy counts, the lead passing
//! on, members too far from the leader leaving, and OpenSH's own emergency turns and
//! scatter orders (part of [`super`]).

use super::*;
use crate::fidelity::Switch;

/// Reactions to the tick's events (after weapons and the depth charges; the tick's events
/// start at `events[first]`): every torpedo hit on a member is counted (the convoy's alarm
/// window, `drive::alerted`); the lead passes on from a leader sunk, damaged or gone
/// ([`pass_lead`]); once a second members farther than [`LEAVE_DISTANCE`] from the leader
/// leave ([`leave`]). With `convoy_emergency_turns` a hit turns the convoy away
/// ([`ConvoyConfig::emergency_turn`]); with `convoy_scatter` the convoy scatters
/// ([`should_scatter`]); in Faithful it holds its course.
pub fn update(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.convoy.config;
    let turns = state.fidelity.on(Switch::ConvoyEmergencyTurns);
    {
        let (units, damage) = (&state.units, &state.damage);
        for c in &mut state.convoy.convoys {
            if c.reaction != Reaction::Scattered && !c.members.is_empty() {
                pass_lead(c, |u| may_lead(units, damage, u));
            }
        }
    }
    // Torpedo hits are rare: the list stays empty and unallocated on most ticks.
    let hits: Vec<UnitId> = events[first.min(events.len())..]
        .iter()
        .filter(|e| e.tick == tick)
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoHit { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    for target in hits {
        let Some((ci, k)) = state
            .convoy
            .member_of
            .get(target.index())
            .copied()
            .flatten()
        else {
            continue;
        };
        let c = &mut state.convoy.convoys[ci as usize];
        if c.reaction == Reaction::Scattered {
            continue;
        }
        c.hits.push(tick);
        if !turns {
            continue;
        }
        // Turn away from the side that was hit (a hit on the starboard side of the
        // formation turns it to port).
        let station = c.members[k as usize].station;
        let offset = if station.x > 0.0 {
            -cfg.emergency_turn
        } else {
            cfg.emergency_turn
        };
        let until = Tick(tick.0 + (cfg.emergency_time / DT) as u64);
        let new_turn = !matches!(c.reaction, Reaction::EmergencyTurn { .. });
        let offset = match c.reaction {
            Reaction::EmergencyTurn { offset, .. } => offset,
            _ => offset,
        };
        c.reaction = Reaction::EmergencyTurn { offset, until };
        if new_turn {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ConvoyEmergencyTurn {
                    convoy: c.id,
                    offset,
                },
            });
        }
    }
    // The distance and scatter checks, once a second.
    if !tick.0.is_multiple_of(20) {
        return;
    }
    let scatters = state.fidelity.on(Switch::ConvoyScatter);
    for ci in 0..state.convoy.convoys.len() {
        for unit in too_far(state, ci) {
            leave(state, unit, events);
        }
        if scatters && should_scatter(state, ci, &cfg) {
            scatter(state, ci, events);
        }
    }
}

/// The live members of convoy `ci` keeping station farther than [`LEAVE_DISTANCE`] from
/// its leader (horizontally; none while the leader is not a live member on station, or
/// while she hunts). An escort the escort AI steers (a hunt, `asw::AswState::controls`)
/// is not keeping station and is judged once she is back on patrol (*ours*: she hunts
/// until satisfied and then returns to the convoy).
pub(super) fn too_far(state: &SimState, ci: usize) -> Vec<UnitId> {
    let c = &state.convoy.convoys[ci];
    let alive = |u: UnitId| state.units.get(u.index()).is_some_and(|i| i.alive);
    let hunting = |m: &Member| m.hunted || state.asw.controls(m.unit);
    let leads = c
        .members
        .iter()
        .any(|m| m.unit == c.leader && m.state == MemberState::OnStation && !hunting(m));
    if c.reaction == Reaction::Scattered || !leads || !alive(c.leader) {
        return Vec::new();
    }
    let at = flat(state.bodies[c.leader.index()].position);
    c.members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && m.unit != c.leader && alive(m.unit))
        .filter(|m| !hunting(m))
        .filter(|m| (flat(state.bodies[m.unit.index()].position) - at).length() > LEAVE_DISTANCE)
        .map(|m| m.unit)
        .collect()
}

/// Whether convoy `ci` scatters (with the `convoy_scatter` switch, [`update`]): merchants on
/// station and no escort left after [`ConvoyConfig::scatter_losses`] hits within
/// [`ConvoyConfig::loss_window`], or a hostile surface warship in sight within
/// [`ConvoyConfig::raider_range`].
pub(super) fn should_scatter(state: &SimState, ci: usize, cfg: &ConvoyConfig) -> bool {
    let c = &state.convoy.convoys[ci];
    if c.reaction == Reaction::Scattered {
        return false;
    }
    let tick = state.tick;
    // The members on station.
    let on = || {
        c.members
            .iter()
            .filter(|m| m.state == MemberState::OnStation)
            .map(|m| m.unit)
    };
    if !on().any(|u| is_merchant(state, u)) {
        return false;
    }
    let escorts = on()
        .filter(|&u| !is_merchant(state, u) && is_escort(state, u))
        .count();
    let recent = c
        .hits
        .iter()
        .filter(|t| (tick.0 - t.0) as f64 * DT <= cfg.loss_window)
        .count();
    if escorts == 0 && recent >= cfg.scatter_losses {
        return true;
    }
    // A hostile surface warship in sight.
    let side = state.units[c.leader.index()].side;
    on().any(|u| {
        state.live_ids().any(|t| {
            let info = &state.units[t.index()];
            info.alive
                && info.kind == UnitKind::Ship
                && crate::sensors::acoustic::hostile(side, info.side)
                && matches!(&state.class_of(t).params, ClassParams::Ship(p) if p.is_warship())
                && state.sensors.holds(u, t)
                && flat(state.bodies[t.index()].position - state.bodies[u.index()].position)
                    .length()
                    <= cfg.raider_range
        })
    })
}

/// Scatters a convoy: merchants fan out from the base course (−80° .. +80° by their
/// column, a guess) at full speed; escorts go on along the route.
pub(super) fn scatter(state: &mut SimState, ci: usize, events: &mut Vec<SimEvent>) {
    // Every ship on its own from here: a group comes back to full detail first.
    crate::detail::ungroup(state, ConvoyId(ci as u32));
    let tick = state.tick;
    let c = &mut state.convoy.convoys[ci];
    c.reaction = Reaction::Scattered;
    let id = c.id;
    let axis = c.axis;
    let mut merchants: Vec<(UnitId, DVec2)> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && m.merchant)
        .map(|m| (m.unit, m.station))
        .collect();
    merchants.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let others: Vec<(UnitId, DVec2)> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && !m.merchant)
        .map(|m| (m.unit, m.station))
        .collect();
    let leg = c.leg_speed;
    let routes: Vec<(UnitId, Route)> = others
        .iter()
        .map(|&(u, s)| (u, c.route_for(s, leg)))
        .collect();
    for m in &mut c.members {
        if m.state == MemberState::OnStation {
            m.state = MemberState::Scattered;
        }
    }
    let n = merchants.len();
    for (i, (u, _)) in merchants.into_iter().enumerate() {
        let share = if n > 1 {
            i as f64 / (n - 1) as f64 * 2.0 - 1.0
        } else {
            0.0
        };
        let course = axis + share * 80f64.to_radians();
        let from = flat(state.bodies[u.index()].position);
        let top = max_speed(state, u);
        let mut route = Route::new(
            vec![Waypoint::new(
                from + heading_vector(course) * 200_000.0,
                top,
            )],
            top,
        );
        route.end = PathEnd::Hold;
        state.ai.set_route(u, route);
    }
    for (u, r) in routes {
        state.ai.set_route(u, r);
    }
    events.push(SimEvent {
        tick,
        kind: SimEventKind::ConvoyScattered { convoy: id },
    });
}
