//! Save of the fire table (`[sim fire]`): per unit the damage each burn zone has taken,
//! the fires burning (kind, intensity, fuel), the zones cooked off, the rolled heat-catch
//! flags and the pending zone hits; and the burning oil on the sea.
//!
//! Left out: each row's zone list (`Row::zones`, the class's burn zones from the zone
//! table, made by the rebuild), the zone table and the per-class zone cache (data).

use glam::DVec3;
use opensh_save::persist::{join, load_slice, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::{BurningOil, Fire, FireKind, FireState, Pending, Row};
use crate::state::UnitId;
use crate::time::Tick;

persist_enum!(FireKind { Small, Big, Oil });
persist_struct!(Fire {
    kind,
    intensity,
    fuel,
    // Saves before ship fires followed their zone's damage: no least size.
    floor [if_saved]
});
persist_struct!(Pending {
    zone,
    effect,
    breach
});
persist_struct!(BurningOil {
    source,
    position,
    radius,
    intensity,
    since,
    // Saves before the data's oil life: the stock life.
    burn [if_saved],
    max_radius
});
persist_struct!(Row {
    damage,
    fires,
    cooked,
    pending,
    // Saves before the zones' named effects: none played yet (a list: probed by its
    // length key).
    effects_done [if_saved "n"]
} [skip: zones]);

impl Default for Fire {
    fn default() -> Self {
        Self {
            kind: FireKind::Small,
            intensity: 0.0,
            fuel: 0.0,
            floor: 0.0,
        }
    }
}

impl Default for Pending {
    fn default() -> Self {
        Self {
            zone: 0,
            effect: 0.0,
            breach: false,
        }
    }
}

impl Default for BurningOil {
    fn default() -> Self {
        Self {
            source: UnitId(0),
            position: DVec3::ZERO,
            radius: 0.0,
            intensity: 0.0,
            since: Tick(0),
            burn: super::OIL_BURN,
            max_radius: 0.0,
        }
    }
}

impl Persist for FireState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.oil.save(s, &join(key, "oil"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        self.oil.load(s, &join(key, "oil"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn fire_state_round_trips() {
        let mut a = FireState::default();
        let row = Row {
            damage: vec![0.0, 12.375, 3.1],
            fires: vec![
                None,
                Some(Fire {
                    kind: FireKind::Big,
                    intensity: 0.731_234_567_89,
                    fuel: 42.0,
                    floor: 0.5,
                }),
                None,
            ],
            cooked: vec![false, true, false],
            effects_done: vec![0, 1, 3],
            pending: vec![Pending {
                zone: 2,
                effect: 9.5,
                breach: true,
            }],
            ..Row::default()
        };
        a.rows.push(row);
        a.oil.push(BurningOil {
            source: UnitId(0),
            position: DVec3::new(10.0, 0.0, -5.0),
            radius: 12.5,
            intensity: 0.5,
            since: Tick(30),
            burn: 55.0,
            max_radius: 60.0,
        });
        let mut b = FireState::default();
        b.rows.push(Row::default());
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.oil, a.oil);
    }
}
