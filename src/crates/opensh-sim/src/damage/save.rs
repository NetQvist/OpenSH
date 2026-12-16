//! Patrol-save of the damage table (ADR 0021; `crate::save`).
//!
//! Saved, per unit: structural damage, the flooded volume, inflow, leaks, breaches and
//! shock damage per compartment, the compartments and equipment items destroyed, the
//! damage per item and their last reported status, the last flooding levels, the damage
//! control (order, place, uncontrolled), the crush-depth warning, the broken flag, the
//! sinking motion, a ship's holes, bulkhead leaks and posture, how it was lost, the pumps
//! flag, the shell wear and the damage of the zones outside a boat's pressure hull (tower,
//! deck casing, flak; absent from older saves: whole). The keel strain and loss times are in `keel/save.rs`.
//!
//! Left out: what the spawn or the data sets and nothing changes afterwards: the hull
//! profile (`Row::hull`), the equipment list and its hit points, the compartment zones
//! and capacities, the depths, the armour rule and the keel data (`Arc` tables).

use opensh_save::persist::{join, load_option_with, load_slice, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::repair::{FloodLevel, SystemStatus};
use super::ship::{Flood, Hole, LossMode};
use super::{DamageState, Phase, Row, Sinking};
use crate::crew::Compartment;
use crate::save::load_slice_or_released;
use crate::time::Tick;

persist_enum!(SystemStatus {
    Functional,
    Damaged,
    NotWorking,
    Destroyed,
});
persist_enum!(FloodLevel {
    None,
    Leaking,
    Light,
    Serious,
    Critical,
});
persist_enum!(LossMode {
    Founder,
    PlungeBow,
    PlungeStern,
    Capsize,
    Break,
});
persist_enum!(Phase {
    Founder,
    Plunge,
    Rest,
});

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
persist_struct!(Hole {
    compartment,
    area,
    height,
    side,
});
persist_struct!(Flood {
    holes,
    bulkheads,
    sinkage,
    trim,
    list,
    gm,
    broken,
    rate,
});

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
persist_struct!(Sinking {
    phase,
    since,
    y0,
    pitch0,
    roll0,
    trim,
    list,
    founder_seconds,
    awash_y,
    rest_y,
});

/// Saves a damage-control slot (`Option<Compartment>`, which has no `Default`).
fn save_place(s: &mut DocSection, key: &str, place: &Option<Compartment>) {
    save_option(s, key, place);
}

fn load_place(s: &DocSection, key: &str, place: &mut Option<Compartment>) -> Result<(), SaveError> {
    load_option_with(s, key, place, || Compartment::Bridge)
}

impl Persist for Row {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.damage.save(s, &k("damage"));
        self.flooded.save(s, &k("flooded"));
        self.inflow.save(s, &k("inflow"));
        self.capacity.save(s, &k("capacity"));
        self.leak.save(s, &k("leak"));
        self.breach.save(s, &k("breach"));
        self.zone_damage.save(s, &k("zone_damage"));
        self.hole.save(s, &k("hole"));
        self.destroyed.save(s, &k("destroyed"));
        self.item_damage.save(s, &k("item_damage"));
        self.item_destroyed.save(s, &k("item_destroyed"));
        save_slice(s, &k("item_status"), &self.item_status);
        save_slice(s, &k("flood_level"), &self.flood_level);
        save_place(s, &k("repair.order"), &self.repair.order);
        save_place(s, &k("repair.at"), &self.repair.at);
        self.repair.uncontrolled.save(s, &k("repair.uncontrolled"));
        self.crush_warned.save(s, &k("crush_warned"));
        self.broken.save(s, &k("broken"));
        self.sinking.save(s, &k("sinking"));
        self.flood.save(s, &k("flood"));
        save_option(s, &k("loss"), &self.loss);
        self.pumping.save(s, &k("pumping"));
        self.shell_start.save(s, &k("shell_start"));
        self.shell_wear.save(s, &k("shell_wear"));
        self.outer_damage.save(s, &k("outer_damage"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.damage.load(s, &k("damage"))?;
        self.flooded.load(s, &k("flooded"))?;
        self.inflow.load(s, &k("inflow"))?;
        self.capacity.load(s, &k("capacity"))?;
        self.leak.load(s, &k("leak"))?;
        self.breach.load(s, &k("breach"))?;
        self.zone_damage.load(s, &k("zone_damage"))?;
        self.hole.load(s, &k("hole"))?;
        self.destroyed.load(s, &k("destroyed"))?;
        self.item_damage.load(s, &k("item_damage"))?;
        self.item_destroyed.load(s, &k("item_destroyed"))?;
        // A released unit's row has none (`SimState::release_unit`).
        load_slice_or_released(s, &k("item_status"), &mut self.item_status)?;
        load_slice_or_released(s, &k("flood_level"), &mut self.flood_level)?;
        load_place(s, &k("repair.order"), &mut self.repair.order)?;
        load_place(s, &k("repair.at"), &mut self.repair.at)?;
        self.repair
            .uncontrolled
            .load(s, &k("repair.uncontrolled"))?;
        self.crush_warned.load(s, &k("crush_warned"))?;
        self.broken.load(s, &k("broken"))?;
        self.sinking.load(s, &k("sinking"))?;
        self.flood.load(s, &k("flood"))?;
        load_option_with(s, &k("loss"), &mut self.loss, || LossMode::Founder)?;
        self.pumping.load(s, &k("pumping"))?;
        self.shell_start.load(s, &k("shell_start"))?;
        self.shell_wear.load(s, &k("shell_wear"))?;
        // Saves from before the tower, casing and flak zones have none: whole.
        let outer = k("outer_damage");
        if s.get(&join(&outer, "0")).is_some() {
            self.outer_damage.load(s, &outer)?;
        }
        Ok(())
    }
}

impl Persist for DamageState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.keel.save(s, &join(key, "keel"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        Persist::load(&mut self.keel, s, &join(key, "keel"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        row.shell_start = Some(Tick(3));
        row.shell_wear = 0.125;
        row.outer_damage = [10.0, 0.5, 0.0];
        let mut b = DamageState::default();
        b.rows.push(boat());
        b.rows.push(Row::new(None, None));
        b.keel.on_spawn();
        b.keel.on_spawn();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }

    /// A save from before the outer zones (no `outer_damage` keys) loads them whole.
    #[test]
    fn saves_without_outer_zones_load_them_whole() {
        let mut a = DamageState::default();
        a.rows.push(boat());
        a.rows[0].damage = 3.0;
        let mut old = DocSection::new("damage");
        a.save(&mut old, "");
        let keys: Vec<String> = old
            .entries()
            .filter(|(k, _)| k.contains("outer_damage"))
            .map(|(k, _)| k.to_string())
            .collect();
        assert_eq!(keys.len(), 3);
        for k in keys {
            old.remove(&k);
        }
        let mut b = DamageState::default();
        b.rows.push(boat());
        b.rows[0].outer_damage = [1.0; 3];
        b.load(&old, "").unwrap();
        assert_eq!(
            b.rows[0].outer_damage, [1.0; 3],
            "left as the rebuild gave them"
        );
        assert_eq!(b.rows[0].damage, 3.0);
    }
}
