//! Per-tick upkeep: a boat's leaks, pumps and crush depth, and the flooding of every hull
//! (part of [`super`]).

use super::*;

/// Per tick for a live submarine: the crew stops leaks, the pumps work, and below the
/// crush depth the pressure damages the hull.
pub(super) fn boat_upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    if !state.damage.rows[i].hull.is_some_and(|h| h.submarine) {
        return;
    }
    // Damage control: leaks sealed, repairs by the local crews and the team (none while
    // silent, manual); the bilge pumps' output now (stopped while silent unless the boat
    // must pump, `physics`; less the deeper the boat).
    let pump_output = repair::upkeep(state, id, events);
    let crush = state.damage.crush_depth(id);
    let body = state.bodies[i];
    let tick = state.tick;
    // Water the boat's pumps put overboard submerged (`physics`, trimming against damage
    // water) leaves the compartments.
    let pumped_out = state.physics.take_pumped_out(id);
    let seepage = state
        .tuning
        .silent_seepage
        .filter(|_| state.sensors.acoustic.silent_running(id));
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull.filter(|h| h.submarine) else {
        return;
    };
    // A data set's seepage while rigged for silent running deep (`tuning::SilentSeepage`;
    // stock none), shared out by the intact compartments' volumes.
    if let Some(s) = seepage
        && !row.broken
    {
        let water = s.inflow(keel_of(row, &body)) * DT;
        let room: f64 = (0..hull.compartments)
            .filter(|&c| !row.destroyed[c])
            .map(|c| row.capacity[c])
            .sum();
        if water > 0.0 && room > 0.0 {
            for c in (0..hull.compartments).filter(|&c| !row.destroyed[c]) {
                row.flooded[c] =
                    (row.flooded[c] + water * row.capacity[c] / room).min(row.capacity[c]);
            }
        }
    }
    // The bilge pumps empty the fullest compartment first (not a destroyed one, nor a
    // broken hull), together with the water the trim pump put overboard (`physics`).
    row.pumping = false;
    if !row.broken {
        let bilge = (pump_output * DT).min(row.flooded_total());
        row.pumping = bilge > 0.0;
        let mut left = pumped_out * hull.reserve + bilge;
        while left > 0.0 {
            let fullest = (0..hull.compartments)
                .filter(|&c| !row.destroyed[c] && row.flooded[c] > 0.0)
                .max_by(|&a, &b| row.flooded[a].total_cmp(&row.flooded[b]));
            let Some(c) = fullest else { break };
            let take = left.min(row.flooded[c]);
            row.flooded[c] -= take;
            left -= take;
        }
    }
    let keel = keel_of(row, &body);
    if let Some(crush) = crush
        && keel > crush
    {
        let max = row.depths.map_or(crush, |d| d.max).max(1.0);
        row.damage +=
            hull.hit_points * CRUSH_WEAR * ((keel - crush) / max).powf(CRUSH_EXPONENT) * DT;
        let warn = row
            .crush_warned
            .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= CRUSH_WARNING_INTERVAL);
        if warn {
            row.crush_warned = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CrushDepth {
                    unit: id,
                    depth: keel,
                    crush,
                },
            });
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            for c in 0..hull.compartments {
                row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
            }
        }
    }
}

/// Integrates flooding of a live unit, poses a flooding surface ship, and declares the
/// unit lost when the physics says so (ships: [`ship::Flood::loss`]; submarines: flooded
/// volume beyond the reserve buoyancy).
pub(super) fn flood(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let keel = keel_of(&state.damage.rows[i], &state.bodies[i]);
    let keel_loss = state.damage.keel.loss_due(id, state.tick);
    let sections = state.damage.keel.has_sections(id);
    let pace = if state.realism.realistic_ship_sinking_time {
        1.0 / ship::REALISTIC_SINKING_FACTOR
    } else {
        1.0
    };
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let mode = match (hull.ship, row.flood.as_mut()) {
        (Some(m), Some(flood)) => {
            if flood.holes.is_empty() && row.flooded.iter().all(|w| *w <= 0.0) {
                return;
            }
            flood.step_at(&m, &mut row.flooded, pace);
            let body = &mut state.bodies[i];
            body.position.y = -flood.sinkage;
            body.pitch = flood.trim;
            body.roll = flood.list;
            match flood.loss(&m) {
                Some(mode) => mode,
                None if keel_loss => LossMode::Break,
                None => return,
            }
        }
        _ => {
            // Leaks and breaches come in faster the deeper the boat (Torricelli).
            let pf = repair::pressure_factor(keel);
            for c in 0..hull.compartments {
                let q = row.sea_inflow(c, pf);
                row.flooded[c] = (row.flooded[c] + q * DT).min(row.capacity[c]);
            }
            if row.flooded_total() < hull.reserve {
                return;
            }
            LossMode::Founder
        }
    };
    row.loss = Some(mode);
    let body = state.bodies[i];
    // The reference point's height with the keel on the sea floor, where one is known.
    let keel = row.depths.map_or(hull.dims.draft, |d| d.datum());
    let on_floor = state
        .seabed
        .depth_at(body.position.x, body.position.z)
        .map(|f| keel - f);
    row.sinking = Some(Sinking::start(
        state.seed,
        state.tick,
        id,
        &hull.dims,
        &body,
        (mode, sections),
        on_floor,
    ));
    state.units[i].alive = false;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Sunk { unit: id },
    });
}
