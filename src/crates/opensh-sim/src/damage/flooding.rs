//! Per-tick upkeep: a boat's leaks, pumps and crush depth, and the flooding of every hull
//! (part of [`super`]).

use super::*;

/// Passes the damage the boat's locations took since the last tick on to the men in them
/// (`crew::Crew::hit_by_damage`: every kind of damage, shells, charges, collisions, grounding).
fn hurt_crew(state: &mut SimState, id: UnitId) {
    let shares = std::mem::take(&mut state.damage.rows[id.index()].crew_share);
    if shares.iter().all(|&s| s <= 0.0) {
        return;
    }
    let (seed, tick) = (state.seed, state.tick);
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    for (loc, &share) in shares.iter().enumerate() {
        let Some(place) = equipment::location_of_index(loc) else {
            continue;
        };
        crew.hit_by_damage(place, share, |man| {
            unit_random(
                seed,
                tick,
                id,
                Stream::Wound.salt() ^ (1 << 40) ^ ((loc as u64) << 20) ^ u64::from(man),
            )
        });
    }
}

/// Per tick for a live submarine: the crew stops leaks, the pumps work, and below the
/// crush depth the pressure damages the hull.
pub(super) fn boat_upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    if !state.damage.rows[i].hull.is_some_and(|h| h.submarine) {
        return;
    }
    // Damage control: leaks sealed, flood water cleared and repairs by the local crews and
    // the team (none while silent, manual, unless the boat must pump, `physics`).
    repair::upkeep(state, id, events);
    hurt_crew(state, id);
    // Drawn once for the mission; a loaded game draws again at the save time (8.5 (A?)).
    if state.damage.rows[i].crush_spread.0.is_none() {
        state.damage.rows[i].crush_spread = Drawn(Some(crush_spread(state, id)));
    }
    let crush = state.damage.crush_depth(id);
    let body = state.bodies[i];
    let tick = state.tick;
    // The pumps move ballast and trim water only, never flood water (twoteam/
    // behaviour_spec_two_team.md 6.16 (A)): what `physics` counts as pumped is dropped.
    let _ = state.physics.take_pumped_out(id);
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
    row.pumping = false;
    let keel = keel_of(row, &body);
    // The centre of mass: half the surfaced draught above the keel (*our reading*, A?).
    let centre = keel - 0.5 * row.depths.map_or(0.0, |d| d.keel);
    if let Some(crush) = crush
        && centre > CRUSH_START * crush
    {
        // Straight-line wear from the start to the `.zon`'s `CrashSpeed` at the effective
        // crush depth and on beyond it; the wear lowers the crush depth, so she wears
        // faster and faster (twoteam/diving_spec_two_team.md 8.3 (A), corrected: no
        // further factor). `CrashSpeed` is in the `.zon` hull's own hit points.
        let start = CRUSH_START * crush;
        let share = row
            .hull_crush
            .map_or(CRUSH_SPEED_SHARE, |c| c.speed / c.hit_points);
        row.damage += hull.hit_points * share * (centre - start) / (crush - start).max(1.0) * DT;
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

/// One tick of a ship's flotation zones ([`flotation`]): the blasts on their way reach their
/// zones, the holed zones fill while their lowest point is under the sea, and their water
/// goes into the compartments they span (`water`), on their side. True once the zones hold
/// all her reserve between them: she can no longer float, whatever room the compartments
/// have left.
fn flood_zones(
    plan: &flotation::FloatPlan,
    flood: &mut ship::Flood,
    m: &ship::ShipModel,
    water: &mut [f64],
    body: &Body,
    pace: f64,
) -> bool {
    flotation::land(&mut flood.zones, DT);
    let wet = |b: &flotation::FloatBox| {
        let low = DVec3::new(b.centre.x, b.bottom(), b.centre.z);
        crate::fire::world_position(body, low).y < 0.0
    };
    let reserve = m.reserve();
    for (k, share) in flotation::fill(plan, &mut flood.zones, wet, DT, pace) {
        let b = &plan.boxes[k];
        // Model z runs aft; the compartments count forward of midships.
        let span = [-(b.centre.z + b.half.z), -(b.centre.z - b.half.z)];
        let side = (b.centre.x / (0.25 * m.beam)).clamp(-1.0, 1.0);
        flood.pour(m, water, span, share * reserve, side);
    }
    flotation::swamped(plan, &flood.zones)
}

/// Integrates flooding of a live unit, poses a flooding surface ship, and declares the
/// unit lost when the physics says so (ships: [`ship::Flood::loss`]; submarines: only once
/// the hull's hit points are spent, by blows or by the pressure below the crush depth: the
/// water in her rooms is weight the physics carries, [`DamageState::loads`], never a loss
/// of its own).
pub(super) fn flood(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let keel_loss = state.damage.keel.loss_due(id, state.tick);
    let sections = state.damage.keel.has_sections(id);
    let pace = if state.realism.realistic_ship_sinking_time {
        1.0 / ship::REALISTIC_SINKING_FACTOR
    } else {
        1.0
    };
    let plan = state.damage.keel.plan(id);
    let body = state.bodies[i];
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let mode = match (hull.ship, row.flood.as_mut()) {
        (Some(m), Some(flood)) => {
            let swamped = plan
                .as_deref()
                .filter(|_| flood.zoned())
                .is_some_and(|p| flood_zones(p, flood, &m, &mut row.flooded, &body, pace));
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
                None if swamped && flood.broken => LossMode::Break,
                None if swamped => LossMode::Founder,
                None => return,
            }
        }
        _ => {
            // Water comes in through a room's hole only while its lowest point lies under
            // the sea, the same at any depth.
            mark_dry(row, &hull, &body);
            for c in 0..hull.compartments {
                let q = row.sea_inflow(c);
                row.flooded[c] = (row.flooded[c] + q * DT).min(row.capacity[c]);
            }
            if !row.broken {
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

/// Marks the boat rooms whose lowest point stands above the sea ([`Row::dry`]): the bottom of
/// each room's box (the hull box's, at both ends of its span along the hull) on the boat's
/// pitch.
fn mark_dry(row: &mut Row, hull: &Hull, body: &Body) {
    let n = row.spans.len();
    row.dry.resize(n, false);
    let (sin, cos) = body.pitch.sin_cos();
    for c in 0..n {
        row.dry[c] = row.spans[c].is_some_and(|[lo, hi]| {
            let low = |along: f64| body.position.y + along * sin - hull.dims.draft * cos;
            low(lo).min(low(hi)) >= 0.0
        });
    }
}
