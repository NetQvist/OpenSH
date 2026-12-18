//! Patrol-save of the anti-submarine table (ADR 0021; `crate::save`).
//!
//! Saved: every escort's row (`escort/save.rs`), the depth charges in the water, the star
//! shells burning, the detonations of the tick, the jolt kicks still to come, the last
//! kick each boat felt, and the scenario date.
//!
//! Left out: the constants (`AswState::config`, read from the data), and per escort the
//! radar set and the doctrine (derived from the date when needed).

use glam::DVec3;

use super::data::DepthChargeParams;
use super::{DepthCharge, Detonation, FLARE_HEIGHT, Flare, Kick};
use crate::guns::data::AmmoDamage;
use crate::state::UnitId;
use crate::time::Tick;

impl Default for DepthCharge {
    fn default() -> Self {
        Self {
            escort: UnitId(0),
            position: DVec3::ZERO,
            detonation_depth: 0.0,
            params: DepthChargeParams::default(),
            contact: false,
        }
    }
}

impl Default for Flare {
    fn default() -> Self {
        Self {
            escort: UnitId(0),
            position: DVec3::ZERO,
            until: Tick(0),
            height: 0.5 * (FLARE_HEIGHT.0 + FLARE_HEIGHT.1),
        }
    }
}

impl Default for Detonation {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            effect: 0.0,
            damage: AmmoDamage::SMALL,
            impulse: 0.0,
            range: 0.0,
        }
    }
}

impl Default for Kick {
    fn default() -> Self {
        Self {
            at: Tick(0),
            unit: UnitId(0),
            roll: 0.0,
            pitch: 0.0,
            heave: 0.0,
            push: 0.0,
            strength: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::AswState;
    use super::super::data::Launcher;
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::asw::escort::Escort;
    use crate::save::round_trip;

    #[test]
    fn charges_and_flares_round_trip() {
        let mut a = AswState {
            rows: vec![
                Escort::new(Vec::new()),
                Escort::new(vec![Launcher::stock_rack()]),
            ],
            ..AswState::default()
        };
        a.charges = vec![DepthCharge {
            escort: UnitId(1),
            detonation_depth: 75.0,
            contact: true,
            ..DepthCharge::default()
        }];
        a.flares = vec![Flare::default()];
        a.detonations = vec![Detonation::default()];
        a.kicks = vec![Kick {
            unit: UnitId(0),
            roll: 0.02,
            ..Kick::default()
        }];
        a.felt = vec![(UnitId(0), Tick(11), 0.5)];
        a.pushes = vec![(UnitId(0), -0.75)];
        a.date = 19430101;
        let mut b = AswState {
            rows: vec![
                Escort::new(Vec::new()),
                Escort::new(vec![Launcher::stock_rack()]),
            ],
            ..AswState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }

    #[test]
    fn saves_without_push_keys_load_without_pushes() {
        let a = AswState {
            kicks: vec![Kick {
                push: 2.0,
                ..Kick::default()
            }],
            pushes: vec![(UnitId(0), 1.0)],
            ..AswState::default()
        };
        let mut saved = opensh_save::to_value(&a);
        let kick = saved["kicks"][0].as_object_mut().unwrap();
        assert!(kick.remove("push").is_some());
        assert!(saved.as_object_mut().unwrap().remove("pushes").is_some());
        let mut b = AswState::default();
        opensh_save::load_into(&mut b, &saved).unwrap();
        assert_eq!(b.kicks[0].push, 0.0);
        assert!(b.pushes.is_empty());
    }
}
