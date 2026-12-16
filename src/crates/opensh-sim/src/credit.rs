//! Credit for deaths: which units the player's own weapons or hull hit. A ship that dies
//! after any such hit — at once or later from that damage (fire, flooding) — is the
//! player's kill; one only the sea, a mine, a grounding, another boat's torpedo or another
//! ship's ram killed is not. *Ours:* the data has no rule for shared kills, so any hit of
//! the player's while it was alive credits the whole sinking (`documentation/simulation/missions.md`,
//! Credit). Used by the mission script and the career's kill count.

use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};

/// The player's hits so far, per unit slot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerCredit {
    /// The player's torpedoes, shells, hull or guns hit this unit.
    pub hit: Vec<bool>,
    /// This unit is a weapon the player fired (a torpedo, followed until it hits).
    pub weapon: Vec<bool>,
}

impl PlayerCredit {
    /// Notes the player's hits among `events` (in order; any number of ticks) with
    /// `state` after them; `player` is the player's boat.
    pub fn note(&mut self, state: &SimState, player: UnitId, events: &[SimEvent]) {
        let n = state.units.len();
        self.hit.resize(n, false);
        self.weapon.resize(n, false);
        // Fired first (a torpedo fired and hitting in one batch is still the player's).
        for e in events {
            if let SimEventKind::TorpedoFired {
                shooter, torpedo, ..
            } = e.kind
                && shooter == player
                && let Some(w) = self.weapon.get_mut(torpedo.index())
            {
                *w = true;
            }
        }
        let mine = |c: &Self, w: UnitId| {
            w == player
                || c.weapon.get(w.index()).copied().unwrap_or(false)
                || state.weapons.run(w).is_some_and(|r| r.shooter == player)
        };
        for e in events {
            let target = match e.kind {
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                }
                | SimEventKind::TorpedoUnderKeel { torpedo, target }
                    if mine(self, torpedo) =>
                {
                    target
                }
                // Deck and anti-aircraft guns alike.
                SimEventKind::ShellHit {
                    shooter, target, ..
                } if shooter == player => target,
                SimEventKind::AircraftDestroyed { unit, by: Some(by) } if by == player => unit,
                // Ramming (either way round).
                SimEventKind::Collision { a, b, .. } if a == player => b,
                SimEventKind::Collision { a, b, .. } if b == player => a,
                _ => continue,
            };
            if let Some(h) = self.hit.get_mut(target.index()) {
                *h = true;
            }
        }
    }

    /// The player hit `unit` (its death is the player's).
    pub fn hit(&self, unit: UnitId) -> bool {
        self.hit.get(unit.index()).copied().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests;
