//! Where and how fast the repair crews work: access, power, pace, the shares and urgency of the damage.

use super::*;

impl Env {
    pub(super) fn of(state: &SimState, id: UnitId) -> Self {
        // Silent running stops every repair, all bailing and leak sealing, with no exception
        // (twoteam/damage_control_spec_two_team.md 4.5 (A)).
        let silent = state.sensors.acoustic.silent_running(id);
        let body = state.bodies[id.index()];
        let row = &state.damage.rows[id.index()];
        let keel = super::super::keel_of(row, &body);
        let submerged = row.depths.is_some_and(|d| keel > d.surface + 1.0);
        let crew = state.crew.get(id);
        let mut local = [1.0; crate::crew::COMPARTMENTS];
        let mut strength = [1.0; crate::crew::COMPARTMENTS];
        let mut men = None;
        let mut team_strength = 0.0;
        if let Some(c) = crew {
            let mut count = [0u32; crate::crew::COMPARTMENTS];
            for m in c.members.iter().filter(|m| m.alive()) {
                if let Some(k) = m.compartment {
                    count[k.id()] += 1;
                }
            }
            for k in Compartment::ALL {
                local[k.id()] = c.factor(k);
                if c.layout.has(k) {
                    // The place's bar, the crew page's (twoteam/
                    // damage_control_spec_two_team.md 4.3 (A)): its men's worth (morale and
                    // fatigue, `QualEffect`) over its `[COMPARTMENT]` row's `Interval3`,
                    // capped at 1; which row a place reads is `Crew::row` (*ours*). Only
                    // men at the place repair it ("crew present at a location repair any
                    // minor damage there"; a deck casing nobody stands on stays damaged
                    // for minutes): the bridge officer's share in the deck stations, which
                    // leads their guns, repairs nothing.
                    strength[k.id()] = if count[k.id()] > 0 { c.bar(k) } else { 0.0 };
                }
            }
            men = Some((count, count[Compartment::DamageControl.id()]));
            team_strength = c.bar(Compartment::DamageControl);
        }
        Self {
            silent,
            submerged,
            keel,
            team: crate::crew::efficiency(state, id, System::Repair).max(0.0),
            local,
            strength,
            men,
            team_strength,
            slow: if state.realism.realistic_repair_time {
                state.tuning.realistic_repair_factor.max(f64::MIN_POSITIVE)
            } else {
                1.0
            },
            equipment: state.tuning.equipment_repair_factor.max(f64::MIN_POSITIVE),
            estimate_step: state.tuning.repair_estimate_step,
            auto_team: state.fidelity.on(crate::fidelity::Switch::AutoRepairTeam),
        }
    }

    /// Men can work at a location: not while silent, not outside the hull while submerged,
    /// not in a destroyed compartment nor in one 99 % flooded ([`INACCESSIBLE_FLOODING`]) or
    /// 99 % damaged ([`WRECKED_ROOM`]) (twoteam/damage_control_spec_two_team.md 4.1 (A)).
    pub(super) fn accessible(&self, row: &Row, at: Compartment) -> bool {
        if self.silent || (at.is_outside() && self.submerged) {
            return false;
        }
        match equipment::hull_index(at) {
            Some(c) => {
                !row.destroyed[c]
                    && row.flooded[c] < INACCESSIBLE_FLOODING * row.capacity[c]
                    && structure_share(row, c) < WRECKED_ROOM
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

    /// Work speed at a location, every job there at once at this speed ([`work_speed`]; 0
    /// where nobody can work): the place's crew plus the team where it works, none with
    /// fewer than [`min_men`] men not dead there (the team's men counted where it is;
    /// twoteam/damage_control_spec_two_team.md 4.2 (A)).
    pub(super) fn speed(&self, row: &Row, at: Compartment, team_here: bool) -> f64 {
        if !self.accessible(row, at) {
            return 0.0;
        }
        let team = (team_here && self.team > 0.0).then_some(self.team_strength);
        if let Some((men, team_men)) = self.men {
            let here = men[at.id()] + if team.is_some() { team_men } else { 0 };
            if here < min_men(at) {
                return 0.0;
            }
        }
        work_speed(self.strength[at.id()], team)
    }

    /// Seconds per whole item of damage for structure (`equipment` false) or equipment,
    /// before the crew's speed: the same at every damage level.
    pub(super) fn pace(&self, equipment: bool) -> f64 {
        BASE_PACE * self.slow * if equipment { self.equipment } else { 1.0 }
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

/// Whether an item can be repaired at sea: not destroyed and short of whole damage (an item
/// at whole damage stays broken until port whatever its `Destructible`,
/// twoteam/damage_control_spec_two_team.md 5.6 (A)).
pub(super) fn item_repairable(row: &Row, k: usize) -> bool {
    !row.item_destroyed[k] && item_share(row, k) < 1.0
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
        .filter(|&k| row.equipment[k].location == at && item_repairable(row, k))
        .map(|k| item_share(row, k))
        .fold(0.0, f64::max);
    if worst > LOCAL_LIMIT {
        return 1.0e6 + worst;
    }
    structure.max(worst)
}
