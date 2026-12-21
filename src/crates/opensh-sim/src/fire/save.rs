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

/// A unit's burn zones kept while it is out of play (with its hull's damage,
/// [`crate::damage::HullDamage`]): the damage each zone holds, the fires burning (kind,
/// intensity, fuel), the zones cooked off and the effects played.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ZoneFires {
    damage: Vec<f64>,
    fires: Vec<Option<Fire>>,
    cooked: Vec<bool>,
    effects_done: Vec<u32>,
}

impl ZoneFires {
    /// Whether a fire burns in one of its zones.
    pub fn burning(&self) -> bool {
        self.fires.iter().any(Option::is_some)
    }
}

impl super::FireState {
    /// Unit `id`'s burn zones to keep while it is out of play: `None` when no zone holds
    /// damage and nothing burns.
    pub fn zone_fires(&self, id: UnitId) -> Option<ZoneFires> {
        let r = self.rows.get(id.index())?;
        let hit = r.damage.iter().any(|d| *d > 0.0) || r.fires.iter().any(Option::is_some);
        hit.then(|| ZoneFires {
            damage: r.damage.clone(),
            fires: r.fires.clone(),
            cooked: r.cooked.clone(),
            effects_done: r.effects_done.clone(),
        })
    }

    /// Gives unit `id`, spawned again, the burn zones it left play with
    /// ([`Self::zone_fires`]) where it has the same zones; false (nothing changed)
    /// otherwise.
    pub fn carry_zone_fires(&mut self, id: UnitId, f: &ZoneFires) -> bool {
        let Some(r) = self.rows.get_mut(id.index()) else {
            return false;
        };
        let n = r.zones.len();
        if [
            f.damage.len(),
            f.fires.len(),
            f.cooked.len(),
            f.effects_done.len(),
        ]
        .iter()
        .any(|&k| k != n)
        {
            return false;
        }
        r.damage.clone_from(&f.damage);
        r.fires.clone_from(&f.fires);
        r.cooked.clone_from(&f.cooked);
        r.effects_done.clone_from(&f.effects_done);
        true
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
