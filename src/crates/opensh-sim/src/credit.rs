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
mod tests {
    use glam::DVec3;

    use super::*;
    use crate::physics::ShipParams;
    use crate::state::{Body, ClassParams, Side, UnitClass, UnitKind};
    use crate::time::Tick;

    /// The player's boat, an enemy merchant, a friendly ship, an escort, an AI boat and
    /// the player's torpedo (all slots in one state).
    struct Scene {
        state: SimState,
        player: UnitId,
        merchant: UnitId,
        friend: UnitId,
        escort: UnitId,
        ai_boat: UnitId,
        torpedo: UnitId,
    }

    fn scene() -> Scene {
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let mut add = |name: &str, kind, side, player| {
            state.spawn(name, kind, side, class, player, Body::default())
        };
        let player = add("boat", UnitKind::Submarine, Side::Axis, true);
        let merchant = add("merchant", UnitKind::Ship, Side::Allies, false);
        let friend = add("friend", UnitKind::Ship, Side::Axis, false);
        let escort = add("escort", UnitKind::Ship, Side::Allies, false);
        let ai_boat = add("ai", UnitKind::Submarine, Side::Axis, false);
        let torpedo = add("torpedo", UnitKind::Torpedo, Side::Axis, false);
        Scene {
            state,
            player,
            merchant,
            friend,
            escort,
            ai_boat,
            torpedo,
        }
    }

    fn at(tick: u64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(tick),
            kind,
        }
    }

    /// The soak test's losses: a grounding, a mine, an escort ramming a merchant, a
    /// friendly ship lost to a mine, another boat's torpedo: none is the player's.
    #[test]
    fn losses_to_the_sea_and_others_are_not_credited() {
        let s = scene();
        let mut c = PlayerCredit::default();
        let p = DVec3::ZERO;
        let events = [
            at(
                1,
                SimEventKind::SeabedContact {
                    unit: s.merchant,
                    speed: 3.0,
                    damaged: true,
                },
            ),
            at(
                1,
                SimEventKind::MineDetonated {
                    unit: s.escort,
                    position: p,
                },
            ),
            at(
                1,
                SimEventKind::Collision {
                    a: s.escort,
                    b: s.merchant,
                    speed: 4.0,
                },
            ),
            at(
                1,
                SimEventKind::MineDetonated {
                    unit: s.friend,
                    position: p,
                },
            ),
            at(
                1,
                SimEventKind::TorpedoFired {
                    shooter: s.ai_boat,
                    torpedo: s.torpedo,
                    tube: 0,
                },
            ),
            at(
                2,
                SimEventKind::TorpedoHit {
                    torpedo: s.torpedo,
                    target: s.merchant,
                    position: p,
                },
            ),
            at(3, SimEventKind::Sunk { unit: s.merchant }),
            at(3, SimEventKind::Sunk { unit: s.escort }),
            at(3, SimEventKind::Sunk { unit: s.friend }),
        ];
        c.note(&s.state, s.player, &events);
        for u in [s.merchant, s.friend, s.escort, s.ai_boat] {
            assert!(!c.hit(u), "{u:?}");
        }
    }

    /// The player's torpedo (fired in one batch, hitting in a later one), a shell whose
    /// target burns and sinks much later, a ram and the friendly ship the player shelled.
    #[test]
    fn the_players_hits_are_credited() {
        let s = scene();
        let mut c = PlayerCredit::default();
        let p = DVec3::ZERO;
        c.note(
            &s.state,
            s.player,
            &[at(
                1,
                SimEventKind::TorpedoFired {
                    shooter: s.player,
                    torpedo: s.torpedo,
                    tube: 1,
                },
            )],
        );
        c.note(
            &s.state,
            s.player,
            &[at(
                90,
                SimEventKind::TorpedoHit {
                    torpedo: s.torpedo,
                    target: s.merchant,
                    position: p,
                },
            )],
        );
        assert!(c.hit(s.merchant));
        c.note(
            &s.state,
            s.player,
            &[
                at(
                    100,
                    SimEventKind::ShellHit {
                        shooter: s.player,
                        target: s.escort,
                        position: p,
                    },
                ),
                at(
                    100,
                    SimEventKind::ShellHit {
                        shooter: s.player,
                        target: s.friend,
                        position: p,
                    },
                ),
            ],
        );
        // Burning for an hour; nothing of the player's in between.
        c.note(
            &s.state,
            s.player,
            &[at(
                72_000,
                SimEventKind::Damaged {
                    unit: s.escort,
                    integrity: 0.0,
                },
            )],
        );
        c.note(
            &s.state,
            s.player,
            &[at(72_001, SimEventKind::Sunk { unit: s.escort })],
        );
        assert!(c.hit(s.escort));
        // A friendly ship the player hit stays the player's (the data's penalty applies).
        assert!(c.hit(s.friend));
        c.note(
            &s.state,
            s.player,
            &[at(
                72_100,
                SimEventKind::Collision {
                    a: s.ai_boat,
                    b: s.player,
                    speed: 2.0,
                },
            )],
        );
        assert!(c.hit(s.ai_boat));
        assert!(!c.hit(s.player) && !c.hit(UnitId(99)));
    }
}
