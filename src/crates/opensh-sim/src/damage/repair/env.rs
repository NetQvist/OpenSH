//! Where and how fast the repair crews work: access, power, pace, the shares and urgency of the damage.

use super::*;

impl Env {
    pub(super) fn of(state: &SimState, id: UnitId) -> Self {
        // Silent running stops repairs and pumps (manual), unless the boat is in trouble
        // and the crew pumps anyway (`physics`): then it works on the leaks too. *Guess.*
        let silent = state.sensors.acoustic.silent_running(id) && !state.physics.pumps_anyway(id);
        let body = state.bodies[id.index()];
        let row = &state.damage.rows[id.index()];
        let keel = super::super::keel_of(row, &body);
        let submerged = row.depths.is_some_and(|d| keel > d.surface + 1.0);
        let crew = state.crew.get(id);
        let mut local = [1.0; crate::crew::COMPARTMENTS];
        let mut strength = [1.0; crate::crew::COMPARTMENTS];
        let mut team_strength = 0.0;
        if let Some(c) = crew {
            for k in Compartment::ALL {
                local[k.id()] = c.factor(k);
                if c.layout.has(k) {
                    // Only men at the place repair it (manual: "crew present at a location
                    // repair any minor damage there"; observed: the deck casing nobody
                    // stood on stayed damaged for minutes, `notes/observed/crew/repair.md`):
                    // the bridge officer's share in the deck stations, which leads their
                    // guns, repairs nothing.
                    let present = c
                        .members
                        .iter()
                        .any(|m| m.compartment == Some(k) && m.alive());
                    strength[k.id()] = if present { c.strength(k) } else { 0.0 };
                }
            }
            team_strength = c.strength(Compartment::DamageControl);
        }
        Self {
            silent,
            submerged,
            keel,
            team: crate::crew::efficiency(state, id, System::Repair).max(0.0),
            local,
            strength,
            team_strength,
            slow: if state.realism.realistic_repair_time {
                state.tuning.realistic_repair_factor.max(f64::MIN_POSITIVE)
            } else {
                1.0
            },
            equipment: state.tuning.equipment_repair_factor.max(f64::MIN_POSITIVE),
            estimate_step: state.tuning.repair_estimate_step,
        }
    }

    /// Men can work at a location.
    pub(super) fn accessible(&self, row: &Row, at: Compartment) -> bool {
        if self.silent || (at.is_outside() && self.submerged) {
            return false;
        }
        match equipment::hull_index(at) {
            Some(c) => {
                !row.destroyed[c] && row.flooded[c] < INACCESSIBLE_FLOODING * row.capacity[c]
            }
            None => true,
        }
    }

    /// Leak-sealing rates at a location: (local crew, team if it is there).
    pub(super) fn power(&self, row: &Row, at: Compartment, team_here: bool) -> (f64, f64) {
        if !self.accessible(row, at) {
            return (0.0, 0.0);
        }
        (
            LOCAL_REPAIR * self.local[at.id()],
            if team_here { self.team } else { 0.0 },
        )
    }

    /// Repair speed at a location ([`work_speed`]; 0 where nobody can work).
    pub(super) fn speed(&self, row: &Row, at: Compartment, team_here: bool) -> f64 {
        if !self.accessible(row, at) {
            return 0.0;
        }
        let team = (team_here && self.team > 0.0).then_some(self.team_strength);
        work_speed(self.strength[at.id()], team)
    }

    /// Speed of the crew clearing flood water from a hull compartment ([`work_speed`]): as
    /// [`Env::speed`], but the men work in a room however full it is (the page's recovery
    /// clock runs from a full room; the spec's full room takes the same time as a full
    /// repair); 0 when silent, the room destroyed or nobody there.
    pub(super) fn clear_speed(&self, row: &Row, at: Compartment, team_here: bool) -> f64 {
        if self.silent || equipment::hull_index(at).is_none_or(|c| row.destroyed[c]) {
            return 0.0;
        }
        let team = (team_here && self.team > 0.0).then_some(self.team_strength);
        work_speed(self.strength[at.id()], team)
    }

    /// Seconds per whole item of damage at share `d` for structure (`equipment` false) or
    /// equipment, before the crew's speed.
    pub(super) fn pace(&self, d: f64, equipment: bool) -> f64 {
        pace_at(d) * self.slow * if equipment { self.equipment } else { 1.0 }
    }

    /// Seconds to repair from share `from` to `to` at `speed` (`None`: no progress).
    pub(super) fn time(&self, from: f64, to: f64, equipment: bool, speed: f64) -> Option<f64> {
        (speed > 0.0).then(|| {
            (base_time(from) - base_time(to.min(from))).max(0.0)
                * self.slow
                * if equipment { self.equipment } else { 1.0 }
                / speed
        })
    }
}

/// Damage share of a compartment's structure.
pub(super) fn structure_share(row: &Row, c: usize) -> f64 {
    let z = row.zone(c);
    (row.zone_damage[c] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
}

/// Damage share of an item.
pub(super) fn item_share(row: &Row, k: usize) -> f64 {
    (row.item_damage[k] / (row.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
}

/// Structure damage share of a location: a hull compartment's (not destroyed) or an outer
/// zone's (tower, casing, flak); 0 without structure of its own.
pub(super) fn place_structure(row: &Row, at: Compartment) -> f64 {
    match equipment::hull_index(at) {
        Some(c) if c < row.zone_damage.len() && !row.destroyed[c] => structure_share(row, c),
        Some(_) => 0.0,
        None => equipment::outer_index(at).map_or(0.0, |o| row.outer_share(o)),
    }
}

/// Locations of a boat row: the hull compartments the boat has, the zones outside it she
/// has (tower, casing, flak) and its equipment's locations.
pub(super) fn locations(row: &Row) -> Vec<Compartment> {
    let mut v: Vec<Compartment> = (0..row.zone_damage.len())
        .filter(|&c| row.present(c))
        .filter_map(equipment::location_of_hull)
        .chain(row.outer.iter().flatten().map(|z| z.location))
        .chain(row.equipment.iter().map(|e| e.location))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Repair work waiting at a location, as an urgency score (0 = nothing to do). Leaks
/// first, then structure beyond the local crew's reach, then equipment that does not work
/// or is beyond it, then anything else.
pub(super) fn urgency(row: &Row, at: Compartment) -> f64 {
    let hull = equipment::hull_index(at);
    if let Some(c) = hull
        && row.leak[c] > 0.0
    {
        return 3.0e6 + row.leak[c];
    }
    // A holed compartment letting water in: its structure first (repairs close the hole).
    if let Some(c) = hull
        && row.hole_inflow(c) > 0.0
    {
        return 2.5e6 + row.hole_inflow(c);
    }
    // Water standing in the room: the crew clears it before the structure and the items.
    if let Some(c) = hull
        && !row.destroyed[c]
        && row.flooded[c] > 0.0
    {
        return 2.2e6 + row.fill(c);
    }
    let structure = place_structure(row, at);
    if structure > LOCAL_LIMIT {
        return 2.0e6 + structure;
    }
    let worst = (0..row.equipment.len())
        .filter(|&k| row.equipment[k].location == at && !row.item_destroyed[k])
        .map(|k| item_share(row, k))
        .fold(0.0, f64::max);
    if worst > LOCAL_LIMIT {
        return 1.0e6 + worst;
    }
    structure.max(worst)
}

/// Work seconds (after the leaks) until a location's shown damage, the larger of its
/// structure share and the mean share of its equipment, is down to [`LOCAL_LIMIT`], the
/// crew working as in [`upkeep`]: the structure to whole first, then the items, most
/// damaged first (`None`: no progress, or destroyed items keep the mean above it).
pub(super) fn clock_work(
    env: &Env,
    structure: f64,
    items: &[(f64, bool)],
    speed: f64,
) -> Option<f64> {
    let n = items.len() as f64;
    let sum: f64 = items.iter().map(|i| i.0).sum();
    let mean_ok = items.is_empty() || sum <= LOCAL_LIMIT * n;
    if structure <= LOCAL_LIMIT && mean_ok {
        return Some(0.0);
    }
    if mean_ok {
        return env.time(structure, LOCAL_LIMIT, false, speed);
    }
    let mut t = env.time(structure, 0.0, false, speed)?;
    let mut excess = sum - LOCAL_LIMIT * n;
    let mut work: Vec<f64> = items
        .iter()
        .filter(|i| !i.1 && i.0 > 0.0)
        .map(|i| i.0)
        .collect();
    work.sort_by(|a, b| b.total_cmp(a));
    for d in work {
        if d >= excess {
            return Some(t + env.time(d, d - excess, true, speed)?);
        }
        t += env.time(d, 0.0, true, speed)?;
        excess -= d;
    }
    None
}
