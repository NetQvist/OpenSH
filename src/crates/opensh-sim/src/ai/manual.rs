//! A helm override for one AI unit (the headless script's `order <unit> course= speed=`,
//! `documentation/game/script.md`): while it holds, the unit steers the ordered course and
//! speed (and keel depth for a boat) and every helm order the helmsman, the convoy, the
//! escort AI and the boats' tactics give it this tick is dropped, until it is released.

use serde::{Deserialize, Serialize};

use super::AiState;
use crate::command::{Command, Order};
use crate::state::{SimState, UnitId};

/// What a unit under an override steers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Manual {
    /// Compass course, radians.
    pub course: f64,
    /// Speed through the water, m/s.
    pub speed: f64,
    /// Keel depth in metres (boats), if ordered.
    pub depth: Option<f64>,
}

impl AiState {
    /// Puts a unit under a helm override (`None` releases it; the unit's own AI steers
    /// again).
    pub fn set_manual(&mut self, id: UnitId, manual: Option<Manual>) {
        if let Some(row) = self.manual.get_mut(id.index()) {
            *row = manual;
        }
    }

    /// The helm override of a unit, if any.
    pub fn manual(&self, id: UnitId) -> Option<&Manual> {
        self.manual.get(id.index()).and_then(Option::as_ref)
    }
}

/// True for the orders that steer or drive a unit.
fn is_helm(command: &Command) -> bool {
    matches!(
        command,
        Command::Telegraph(_)
            | Command::Speed(_)
            | Command::Course(_)
            | Command::Rudder(_)
            | Command::Depth(_)
            | Command::CrashDive
            | Command::BlowBallast
    )
}

/// Replaces the helm orders of the units under an override by their own, after every AI
/// system has given its orders (the avoidance and the physics see the result).
pub fn apply(state: &mut SimState, orders: &mut Vec<Order>) {
    if !state.ai.manual.iter().any(Option::is_some) {
        return;
    }
    let held = |state: &SimState, id: UnitId| {
        state.ai.manual(id).is_some()
            && state
                .units
                .get(id.index())
                .is_some_and(|u| u.alive && !u.player)
    };
    orders.retain(|o| !(is_helm(&o.command) && held(state, o.unit)));
    for index in 0..state.ai.manual.len() {
        let id = UnitId(index as u32);
        let Some(m) = state.ai.manual(id).copied() else {
            continue;
        };
        if !held(state, id) {
            continue;
        }
        let mut give = |command| orders.push(Order { unit: id, command });
        give(Command::Course(m.course));
        give(Command::Speed(m.speed));
        if let Some(depth) = m.depth {
            give(Command::Depth(depth));
        }
        state
            .physics
            .set_speed_law(id, crate::physics::SpeedLaw::Fixed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_row_is_kept_and_released() {
        let mut a = AiState::default();
        a.manual.push(None);
        let m = Manual {
            course: 1.0,
            speed: 5.0,
            depth: None,
        };
        a.set_manual(UnitId(0), Some(m));
        assert_eq!(a.manual(UnitId(0)), Some(&m));
        a.set_manual(UnitId(0), None);
        assert_eq!(a.manual(UnitId(0)), None);
    }
}
