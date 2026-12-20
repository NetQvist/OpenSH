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
