//! The boat lost: what the results page says and shows (`documentation/game/patrols.md`,
//! "Debriefing"; observed by an agent playing the original stock game: "U-Boat destroyed."
//! after the escorts' gunfire, `notes/observed/combat/night-escorts.md`, and "U-Boat
//! destroyed by collision." after running aground, `notes/observed/handling/sea-floor.md`;
//! the page lies over the live scene, the camera circling the wreck).
//!
//! [`LossWatch`] follows the player's damage: the damage of a tick in which the boat
//! collided with a hull or struck the sea floor is a collision's, any other damage is not.
//! The last damage before the loss names it (*our reading* of the two observed lines).

use opensh_sim::{SimEvent, SimEventKind, Tick, UnitId};
use opensh_ui::screens::debrief::LostCause;

/// How fast the camera circles the wreck behind the results page (radians per wall second;
/// *ours*: the observed shots show it circling, not its rate): a turn a minute.
pub const WRECK_ORBIT_RATE: f32 = std::f32::consts::TAU / 60.0;

/// Follows what damaged the player's boat last ([`LostCause`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LossWatch {
    /// The cause of the last damage (`None`: undamaged so far).
    last: Option<LostCause>,
}

impl LossWatch {
    /// Takes one publish's events (in tick order) about the player's boat `player`.
    pub fn on_events(&mut self, events: &[SimEvent], player: Option<UnitId>) {
        let Some(player) = player else {
            return;
        };
        // The ticks in which the boat struck a hull or the floor.
        let struck: Vec<Tick> = events
            .iter()
            .filter(|e| match e.kind {
                SimEventKind::Collision { a, b, .. } => a == player || b == player,
                SimEventKind::SeabedContact { unit, damaged, .. } => unit == player && damaged,
                _ => false,
            })
            .map(|e| e.tick)
            .collect();
        for e in events {
            if let SimEventKind::Damaged { unit, .. } = e.kind
                && unit == player
            {
                self.last = Some(if struck.contains(&e.tick) {
                    LostCause::Collision
                } else {
                    LostCause::Destroyed
                });
            }
        }
    }

    /// The line the results page shows for the loss (destroyed when nothing was seen).
    pub fn cause(&self) -> LostCause {
        self.last.unwrap_or(LostCause::Destroyed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(tick: u64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(tick),
            kind,
        }
    }

    fn damaged(tick: u64, unit: u32) -> SimEvent {
        ev(
            tick,
            SimEventKind::Damaged {
                unit: UnitId(unit),
                integrity: 0.5,
            },
        )
    }

    #[test]
    fn the_last_damage_names_the_loss() {
        let me = Some(UnitId(0));
        let mut w = LossWatch::default();
        assert_eq!(w.cause(), LostCause::Destroyed, "nothing seen");
        // Shell fire, then running aground: a collision's damage.
        w.on_events(&[damaged(5, 0)], me);
        assert_eq!(w.cause(), LostCause::Destroyed);
        let ground = SimEventKind::SeabedContact {
            unit: UnitId(0),
            speed: 2.0,
            damaged: true,
        };
        w.on_events(&[ev(9, ground), damaged(9, 0)], me);
        assert_eq!(w.cause(), LostCause::Collision);
        // Another boat's damage and a gentle touch change nothing; a later hit does.
        let touch = SimEventKind::SeabedContact {
            unit: UnitId(0),
            speed: 0.1,
            damaged: false,
        };
        w.on_events(&[damaged(10, 3), ev(11, touch)], me);
        assert_eq!(w.cause(), LostCause::Collision);
        w.on_events(&[damaged(12, 0)], me);
        assert_eq!(w.cause(), LostCause::Destroyed);
        // Rammed by a ship (either side of the pair), damage in the same tick.
        let ram = SimEventKind::Collision {
            a: UnitId(4),
            b: UnitId(0),
            speed: 3.0,
        };
        w.on_events(&[damaged(20, 0), ev(20, ram)], me);
        assert_eq!(w.cause(), LostCause::Collision);
    }
}
