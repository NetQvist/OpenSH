//! Save of the fire table (`sim.fire`): per unit the damage each burn zone has taken,
//! the fires burning (kind, intensity, fuel), the zones cooked off, the rolled heat-catch
//! flags and the pending zone hits; and the burning oil on the sea.
//!
//! Left out: each row's zone list (`Row::zones`, the class's burn zones from the zone
//! table, made by the rebuild), the zone table and the per-class zone cache (data).

use super::{BurningOil, Fire, FireKind, Pending};
use crate::state::UnitId;
use crate::time::Tick;
use glam::DVec3;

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

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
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
