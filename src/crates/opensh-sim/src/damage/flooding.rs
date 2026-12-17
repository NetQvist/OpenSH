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
    let hatches_open = state
        .fittings
        .get(id)
        .is_up(crate::fittings::Fitting::Hatches);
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
            if hatches_open && !row.broken {
                row.hatch_flow(DT);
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

/// The command room ([`BOAT_COMPARTMENTS`] order): the rooms' interior hatches are its
/// bulkhead doors (*data*: the packs' hatch parts are the command room's, fore and aft).
pub(crate) const HATCH_ROOM: usize = 4;

impl Row {
    /// The compartments the command room's open hatches join it to: the present
    /// compartments next to it along the hull, aft and forward (by their spans, else the
    /// [`BOAT_COMPARTMENTS`] order).
    pub(crate) fn hatch_neighbours(&self) -> [Option<usize>; 2] {
        let n = self.capacity.len();
        if HATCH_ROOM >= n || !self.present(HATCH_ROOM) {
            return [None, None];
        }
        let middle = |c: usize| {
            self.spans
                .get(c)
                .copied()
                .flatten()
                .map_or(c as f64, |[lo, hi]| 0.5 * (lo + hi))
        };
        let here = middle(HATCH_ROOM);
        let others = || (0..n).filter(|&c| c != HATCH_ROOM && self.present(c));
        let aft = others()
            .filter(|&c| middle(c) < here)
            .max_by(|&a, &b| middle(a).total_cmp(&middle(b)));
        let fore = others()
            .filter(|&c| middle(c) >= here)
            .min_by(|&a, &b| middle(a).total_cmp(&middle(b)));
        [aft, fore]
    }

    /// Water passing the open interior hatches for `dt` seconds: between the command room
    /// and each neighbour the fuller (by share) pours into the other at the rate a whole
    /// hole would fill the receiving compartment (its `FloodingTime`, *data*; the rule
    /// *ours*), until both stand at the same share.
    pub(crate) fn hatch_flow(&mut self, dt: f64) {
        for other in self.hatch_neighbours().into_iter().flatten() {
            let (a, b) = (HATCH_ROOM, other);
            let (ca, cb) = (self.capacity[a], self.capacity[b]);
            if ca <= 0.0 || cb <= 0.0 {
                continue;
            }
            let (fa, fb) = (self.flooded[a] / ca, self.flooded[b] / cb);
            let (from, to, cf, ct) = if fa > fb {
                (a, b, ca, cb)
            } else {
                (b, a, cb, ca)
            };
            let level = (self.flooded[a] + self.flooded[b]) / (ca + cb);
            let excess = self.flooded[from] - level * cf;
            let time = self.zones.get(to).map_or(0.0, |z| z.flooding_time);
            if excess <= 0.0 || time <= 0.0 {
                continue;
            }
            let moved = (ct / time * dt).min(excess);
            self.flooded[from] -= moved;
            self.flooded[to] = (self.flooded[to] + moved).min(ct);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A boat row of eight equal compartments, the command room half full.
    fn row() -> Row {
        let mut r = Row {
            capacity: vec![40.0; 8],
            flooded: vec![0.0; 8],
            zones: BOAT_COMPARTMENTS.to_vec(),
            ..Row::default()
        };
        r.flooded[HATCH_ROOM] = 20.0;
        r
    }

    #[test]
    fn open_hatches_share_the_command_rooms_water_with_its_neighbours() {
        let mut r = row();
        assert_eq!(r.hatch_neighbours(), [Some(3), Some(5)]);
        for _ in 0..10_000 {
            r.hatch_flow(DT);
        }
        let total: f64 = r.flooded.iter().sum();
        assert!((total - 20.0).abs() < 1e-9, "water kept: {total}");
        for c in [3, 4, 5] {
            assert!(
                (r.flooded[c] - 20.0 / 3.0).abs() < 1e-6,
                "{c}: {}",
                r.flooded[c]
            );
        }
        assert_eq!(r.flooded[2], 0.0);
    }
}
