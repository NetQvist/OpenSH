//! Credit for deaths: which units the player's own weapons or hull hit. A ship that dies
//! after any such hit — at once or later from that damage (fire, flooding) — is the
//! player's kill; one only the sea, a mine, a grounding, another boat's torpedo or another
//! ship's ram killed is not. *Ours:* the data has no rule for shared kills, so any hit of
//! the player's while it was alive credits the whole sinking (`documentation/simulation/missions.md`,
//! Credit). Used by the mission script and the career's kill count.
//!
//! With several player boats (multiplayer, ADR 0025; [`PlayerCredit::note_all`]) a kill is
//! the pack's, and is credited to the boat whose hit came last (*ours*: the finishing
//! blow; [`PlayerCredit::by`]).

use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};

/// The player's hits so far, per unit slot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerCredit {
    /// The player's torpedoes, shells, hull or guns hit this unit.
    pub hit: Vec<bool>,
    /// This unit is a weapon the player fired (a torpedo, followed until it hits).
    pub weapon: Vec<bool>,
    /// With several player boats ([`Self::note_all`]): the boat whose hit on this unit
    /// came last. Empty in single play.
    pub by: Vec<Option<UnitId>>,
    /// With several player boats: the boat that fired this weapon. Empty in single play.
    pub weapon_by: Vec<Option<UnitId>>,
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

    /// The player boat credited with `unit` when several play ([`Self::note_all`]): the
    /// last to hit it; `None` when none did or in single play (the player's, [`Self::hit`]).
    pub fn by(&self, unit: UnitId) -> Option<UnitId> {
        self.by.get(unit.index()).copied().flatten()
    }

    /// [`Self::note`] for every player boat of `players` (multiplayer, ADR 0025): a hit of
    /// any of them counts ([`Self::hit`]) and names the boat ([`Self::by`]). With one boat
    /// (or none) exactly [`Self::note`].
    pub fn note_all(&mut self, state: &SimState, players: &[UnitId], events: &[SimEvent]) {
        if players.len() <= 1 {
            if let Some(&p) = players.first() {
                self.note(state, p, events);
            }
            return;
        }
        let n = state.units.len();
        self.hit.resize(n, false);
        self.weapon.resize(n, false);
        self.by.resize(n, None);
        self.weapon_by.resize(n, None);
        let player = |u: UnitId| players.contains(&u).then_some(u);
        for e in events {
            if let SimEventKind::TorpedoFired {
                shooter, torpedo, ..
            } = e.kind
                && let Some(p) = player(shooter)
                && torpedo.index() < n
            {
                self.weapon[torpedo.index()] = true;
                self.weapon_by[torpedo.index()] = Some(p);
            }
        }
        let owner = |c: &Self, w: UnitId| -> Option<UnitId> {
            player(w)
                .or_else(|| c.weapon_by.get(w.index()).copied().flatten())
                .or_else(|| state.weapons.run(w).and_then(|r| player(r.shooter)))
        };
        for e in events {
            let (target, boat) = match e.kind {
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                }
                | SimEventKind::TorpedoUnderKeel { torpedo, target } => {
                    match owner(self, torpedo) {
                        Some(p) => (target, p),
                        None => continue,
                    }
                }
                SimEventKind::ShellHit {
                    shooter, target, ..
                } => match player(shooter) {
                    Some(p) => (target, p),
                    None => continue,
                },
                SimEventKind::AircraftDestroyed { unit, by: Some(by) } => match player(by) {
                    Some(p) => (unit, p),
                    None => continue,
                },
                SimEventKind::Collision { a, b, .. } => match (player(a), player(b)) {
                    (Some(p), _) => (b, p),
                    (None, Some(p)) => (a, p),
                    _ => continue,
                },
                _ => continue,
            };
            if let Some(h) = self.hit.get_mut(target.index()) {
                *h = true;
                self.by[target.index()] = Some(boat);
            }
        }
    }
}

#[cfg(test)]
mod tests;
