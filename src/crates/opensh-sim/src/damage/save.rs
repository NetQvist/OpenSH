//! Patrol-save of the damage table (`crate::save`).
//!
//! Saved, per unit: structural damage, the flooded volume, inflow, leaks, breaches and
//! shock damage per compartment, the compartments and equipment items destroyed, the
//! damage per item and their last reported status, the last flooding levels, the damage
//! control (order, place, uncontrolled), the crush-depth warning, the broken flag, the
//! sinking motion, a ship's holes, bulkhead leaks, posture and flotation zones, how it was
//! lost, the pumps flag, which boat compartments stand above the sea (`Row::dry`: the hits
//! and repairs of the first tick after a load read it before the flooding step sets it
//! anew) and the damage of the zones outside a boat's pressure hull (tower, deck casing,
//! flak). The keel strain and loss times are in `keel/save.rs`. A released
//! unit's row saves no item status or flooding levels (`SimState::release_unit`).
//!
//! Left out: what the spawn or the data sets and nothing changes afterwards: the hull
//! profile and a ship's hull record (`Row::hull`), the equipment list and its hit points,
//! the compartment zones and capacities, the depths, the armour rule and the keel data
//! (`Arc` tables).

use super::ship::Hole;
use super::{Phase, Sinking};
use crate::time::Tick;

impl Default for Hole {
    fn default() -> Self {
        Self {
            compartment: 0,
            area: 0.0,
            height: 0.0,
            side: 1.0,
        }
    }
}

impl Default for Sinking {
    fn default() -> Self {
        Self {
            phase: Phase::Founder,
            since: Tick(0),
            y0: 0.0,
            pitch0: 0.0,
            roll0: 0.0,
            trim: 0.0,
            list: 0.0,
            founder_seconds: 0.0,
            awash_y: 0.0,
            rest_y: 0.0,
        }
    }
}

/// A ship's hull damage kept while she is out of play (a campaign group that leaves the
/// player's waters damaged and comes back later): her structural damage, the water in her
/// compartments and her flooding state (holes, posture, flotation zones with their wreck,
/// hole and water, so her machinery's damage too).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HullDamage {
    /// Structural damage as a share of her hull's hit points.
    pub damage: f64,
    /// Water in each compartment (m³).
    pub flooded: Vec<f64>,
    /// Her flooding state.
    pub flood: Option<super::ship::Flood>,
}

impl super::DamageState {
    /// Ship `id`'s hull damage to keep while she is out of play: `None` for a unit that is
    /// no ship, for one going down and for an undamaged ship.
    pub fn hull_damage(&self, id: crate::state::UnitId) -> Option<HullDamage> {
        let row = self.rows.get(id.index())?;
        let hull = row.hull.filter(|h| h.ship.is_some())?;
        if row.sinking.is_some() {
            return None;
        }
        let zones_hit = |f: &super::ship::Flood| {
            !f.holes.is_empty()
                || f.zones
                    .iter()
                    .any(|z| z.wreck > 0.0 || z.hole > 0.0 || z.fill > 0.0 || z.awaits())
        };
        let damaged = row.damage > 0.0
            || row.flooded.iter().any(|w| *w > 0.0)
            || row.flood.as_ref().is_some_and(zones_hit);
        damaged.then(|| HullDamage {
            damage: row.damage / hull.hit_points.max(1e-9),
            flooded: row.flooded.clone(),
            flood: row.flood.clone(),
        })
    }

    /// Gives ship `id`, spawned again, the hull damage she left play with
    /// ([`Self::hull_damage`]): the structural damage on her hit points (never her whole hit
    /// points: she left afloat), and her water and flooding state where her compartments and
    /// zones are the ones she left with (else the structure alone). False for a unit that is
    /// no ship.
    pub fn carry_hull_damage(&mut self, id: crate::state::UnitId, d: &HullDamage) -> bool {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return false;
        };
        let Some(hull) = row.hull.filter(|h| h.ship.is_some()) else {
            return false;
        };
        let share = if d.damage.is_finite() { d.damage } else { 0.0 };
        row.damage = row
            .damage
            .max(share.clamp(0.0, 1.0) * hull.hit_points)
            .min(hull.hit_points * (1.0 - 1e-9));
        let same = |now: &super::ship::Flood, then: &super::ship::Flood| {
            now.zones.len() == then.zones.len() && now.rate.len() == then.rate.len()
        };
        if d.flooded.len() == row.flooded.len()
            && let (Some(now), Some(then)) = (row.flood.as_mut(), d.flood.as_ref())
            && same(now, then)
        {
            row.flooded.clone_from(&d.flooded);
            now.clone_from(then);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::repair::{FloodLevel, SystemStatus};
    use super::super::ship::{Flood, LossMode};
    use super::super::{DamageState, Row};
    use super::*;
    use crate::crew::Compartment;
    use crate::damage::{Hull, HullProfile};
    use crate::save::round_trip;

    fn boat() -> Row {
        let dims = HullProfile {
            length: 67.0,
            beam: 6.2,
            draft: 4.7,
            height: 9.6,
            displacement: 770.0,
        };
        Row::new(Some(Hull::new(dims, None)), None)
    }

    #[test]
    fn damaged_boat_round_trips() {
        let mut a = DamageState::default();
        a.rows.push(boat());
        a.rows.push(Row::new(None, None));
        a.keel.on_spawn();
        a.keel.on_spawn();
        let row = &mut a.rows[0];
        row.damage = 12.5;
        row.flooded[2] = 3.25;
        row.leak[1] = 0.01;
        row.breach[3] = 0.2;
        row.destroyed[4] = true;
        row.item_damage[0] = 7.0;
        row.item_status[0] = SystemStatus::Damaged;
        row.flood_level[2] = FloodLevel::Serious;
        row.repair.order = Some(Compartment::DieselEngines);
        row.repair.uncontrolled = true;
        row.crush_warned = Some(Tick(99));
        row.sinking = Some(Sinking {
            since: Tick(5),
            rest_y: -120.5,
            ..Sinking::default()
        });
        row.loss = Some(LossMode::Capsize);
        row.flood = Some(Flood {
            holes: vec![Hole::default()],
            gm: 0.7,
            ..Flood::default()
        });
        row.outer_damage = [10.0, 0.5, 0.0];
        row.dry = vec![false, true, true, false];
        let mut b = DamageState::default();
        b.rows.push(boat());
        b.rows.push(Row::new(None, None));
        b.keel.on_spawn();
        b.keel.on_spawn();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
