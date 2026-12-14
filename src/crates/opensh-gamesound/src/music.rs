//! Which music situation the game is in (`documentation/game/README.md`, "Music"): the
//! simulation's events and the newest snapshot pick one of the config's situations for
//! [`opensh_audio::music::MusicPlayer`], which then applies the config's own timing
//! (certainty time, minimum play time, fades).
//!
//! The rules and the hold times are **our choice** (the data names the situations, not when
//! they apply): Defeat when the player's boat is lost; Victory for a while after a ship the
//! player's torpedoes hit sinks; Battle while torpedoes run; High tension under depth-charge
//! attack or after damage; Tension while an enemy warship is in contact, or after the boat
//! was detected or pinged; Begin at the start; Normal otherwise. Pure and deterministic:
//! times are simulation seconds.

use std::collections::HashSet;

use opensh_audio::music::Situation;
use opensh_sim::{ShipCategory, Side, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

/// Seconds of Begin music at the start (our choice; the piece itself may run longer, then
/// the next one follows the current situation).
pub const BEGIN_SECONDS: f64 = 90.0;
/// Tension stays this long after the boat was detected or pinged, or an enemy warship
/// came into contact (our choice).
pub const TENSION_HOLD: f64 = 180.0;
/// High tension stays this long after depth charges or damage (our choice).
pub const HIGH_TENSION_HOLD: f64 = 120.0;
/// Battle stays this long after a torpedo was fired or ran out (our choice).
pub const BATTLE_HOLD: f64 = 45.0;
/// Victory stays this long after the sinking (our choice).
pub const VICTORY_HOLD: f64 = 90.0;
/// Depth charges further than this from the boat do not raise high tension (m, our choice).
pub const CHARGE_RANGE: f64 = 2000.0;

/// The music situation from the course of the game.
#[derive(Debug, Clone, Default)]
pub struct MusicDirector {
    start: Option<f64>,
    tension_until: f64,
    high_until: f64,
    battle_until: f64,
    victory_until: f64,
    defeat: bool,
    /// Units the player's torpedoes hit (a later sinking is the player's).
    hit_by_player: HashSet<UnitId>,
}

fn hostile(a: Side, b: Side) -> bool {
    a != b && a != Side::Neutral && b != Side::Neutral
}

impl MusicDirector {
    /// Takes a tick batch's events (`snap`: the state after them).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return;
        };
        let unit = |id: UnitId| snap.units.get(id.index()).filter(|u| u.id == id);
        let player_side = unit(player).map(|u| u.side);
        let player_pos = unit(player).map(|u| u.position);
        let is_enemy = |id: UnitId| matches!((unit(id), player_side), (Some(u), Some(s)) if hostile(u.side, s));
        for e in events {
            let t = e.tick.seconds();
            self.start.get_or_insert(t);
            match &e.kind {
                SimEventKind::Sunk { unit } if *unit == player => self.defeat = true,
                SimEventKind::Sunk { unit } if self.hit_by_player.contains(unit) => {
                    self.victory_until = t + VICTORY_HOLD;
                }
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                }
                | SimEventKind::TorpedoDud { torpedo, target } => {
                    if unit(*torpedo).and_then(|u| u.launcher) == Some(player) {
                        self.hit_by_player.insert(*target);
                    }
                    self.battle_until = self.battle_until.max(t + BATTLE_HOLD);
                }
                SimEventKind::TorpedoFired { .. } | SimEventKind::TorpedoRanOut { .. } => {
                    self.battle_until = self.battle_until.max(t + BATTLE_HOLD);
                }
                SimEventKind::Pinged { target, .. } if *target == player => {
                    self.tension_until = t + TENSION_HOLD;
                }
                // The boat detected by an enemy.
                SimEventKind::ContactGained { observer, target }
                    if *target == player && is_enemy(*observer) =>
                {
                    self.tension_until = t + TENSION_HOLD;
                }
                // An enemy warship in contact.
                SimEventKind::ContactGained { observer, target }
                    if *observer == player
                        && is_enemy(*target)
                        && unit(*target).is_some_and(|u| u.category == ShipCategory::Warship) =>
                {
                    self.tension_until = t + TENSION_HOLD;
                }
                SimEventKind::DepthChargesInWater { .. } => {
                    self.high_until = t + HIGH_TENSION_HOLD;
                }
                SimEventKind::DepthChargeDetonated { position, .. }
                    if player_pos.is_some_and(|p| (p - *position).length() < CHARGE_RANGE) =>
                {
                    self.high_until = t + HIGH_TENSION_HOLD;
                }
                SimEventKind::Damaged { unit, .. } if *unit == player => {
                    self.high_until = t + HIGH_TENSION_HOLD;
                }
                _ => {}
            }
        }
    }

    /// The situation at simulation time `time` with the newest snapshot.
    pub fn situation(&mut self, snap: &Snapshot, time: f64) -> Situation {
        let start = *self.start.get_or_insert(time);
        let player = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()));
        if self.defeat || player.is_some_and(|u| !u.alive) {
            self.defeat = true;
            return Situation::Defeat;
        }
        if time < self.victory_until {
            return Situation::Victory;
        }
        let torpedo_running = snap
            .units
            .iter()
            .any(|u| u.kind == UnitKind::Torpedo && u.alive);
        if torpedo_running || time < self.battle_until {
            return Situation::Battle;
        }
        if time < self.high_until {
            return Situation::HighTension;
        }
        let warship_in_contact = player.is_some_and(|p| {
            snap.contacts.iter().any(|c| {
                snap.units.get(c.target.index()).is_some_and(|u| {
                    u.alive && u.category == ShipCategory::Warship && hostile(u.side, p.side)
                })
            })
        });
        if warship_in_contact || time < self.tension_until {
            return Situation::Tension;
        }
        if time - start < BEGIN_SECONDS {
            return Situation::Begin;
        }
        Situation::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use opensh_sim::Tick;
    use opensh_sim::snapshot::{PlayerView, UnitView};

    fn unit(id: u32, kind: UnitKind, side: Side, category: ShipCategory) -> UnitView {
        UnitView {
            id: UnitId(id),
            kind,
            side,
            category,
            alive: true,
            ..UnitView::default()
        }
    }

    fn snap() -> Snapshot {
        Snapshot {
            units: vec![
                unit(0, UnitKind::Submarine, Side::Axis, ShipCategory::Submarine),
                unit(1, UnitKind::Ship, Side::Allies, ShipCategory::Warship),
                unit(2, UnitKind::Ship, Side::Allies, ShipCategory::Merchant),
            ],
            player: Some(PlayerView {
                id: UnitId(0),
                ..PlayerView::default()
            }),
            tick: Tick(0),
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
            sea_scale: Default::default(),
        }
    }

    fn at(seconds: f64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick((seconds * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64),
            kind,
        }
    }

    #[test]
    fn begin_then_normal() {
        let s = snap();
        let mut d = MusicDirector::default();
        assert_eq!(d.situation(&s, 0.0), Situation::Begin);
        assert_eq!(d.situation(&s, BEGIN_SECONDS + 1.0), Situation::Normal);
    }

    #[test]
    fn escalation_and_holds() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        d.situation(&s, 0.0);
        d.on_events(
            &[at(
                200.0,
                SimEventKind::Pinged {
                    by: UnitId(1),
                    target: UnitId(0),
                },
            )],
            &s,
        );
        assert_eq!(d.situation(&s, 210.0), Situation::Tension);
        assert_eq!(
            d.situation(&s, 200.0 + TENSION_HOLD + 1.0),
            Situation::Normal
        );
        d.on_events(
            &[at(
                1000.0,
                SimEventKind::DepthChargeDetonated {
                    position: DVec3::new(0.0, -50.0, 300.0),
                    strength: 1.0,
                    range: 20.0,
                },
            )],
            &s,
        );
        assert_eq!(d.situation(&s, 1010.0), Situation::HighTension);
        // A far charge does not count.
        let mut far = MusicDirector::default();
        far.on_events(
            &[at(
                10.0,
                SimEventKind::DepthChargeDetonated {
                    position: DVec3::new(0.0, -50.0, 9000.0),
                    strength: 1.0,
                    range: 20.0,
                },
            )],
            &s,
        );
        assert_eq!(far.situation(&s, 200.0), Situation::Normal);
        // A running torpedo: battle, above high tension.
        let mut torpedo = unit(3, UnitKind::Torpedo, Side::Axis, ShipCategory::Other);
        torpedo.launcher = Some(UnitId(0));
        s.units.push(torpedo);
        assert_eq!(d.situation(&s, 1020.0), Situation::Battle);
    }

    #[test]
    fn warship_contact_is_tension() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        d.situation(&s, 0.0);
        s.contacts.push(opensh_sim::sensors::ContactView {
            target: UnitId(2),
            bearing: 0.0,
            range: 3000.0,
        });
        // A merchant in contact: no tension.
        assert_eq!(d.situation(&s, 500.0), Situation::Normal);
        s.contacts[0].target = UnitId(1);
        assert_eq!(d.situation(&s, 500.0), Situation::Tension);
    }

    #[test]
    fn victory_only_for_the_players_hits_and_defeat_sticks() {
        let mut s = snap();
        let mut torpedo = unit(3, UnitKind::Torpedo, Side::Axis, ShipCategory::Other);
        torpedo.launcher = Some(UnitId(0));
        torpedo.alive = false;
        s.units.push(torpedo);
        let mut d = MusicDirector::default();
        d.situation(&s, 0.0);
        // Unit 1 sinks without a hit by the player: no victory.
        d.on_events(&[at(100.0, SimEventKind::Sunk { unit: UnitId(1) })], &s);
        assert_ne!(d.situation(&s, 200.0), Situation::Victory);
        d.on_events(
            &[
                at(
                    300.0,
                    SimEventKind::TorpedoHit {
                        torpedo: UnitId(3),
                        target: UnitId(2),
                        position: DVec3::ZERO,
                    },
                ),
                at(400.0, SimEventKind::Sunk { unit: UnitId(2) }),
            ],
            &s,
        );
        assert_eq!(d.situation(&s, 410.0), Situation::Victory);
        assert_ne!(
            d.situation(&s, 400.0 + VICTORY_HOLD + 1.0),
            Situation::Victory
        );
        d.on_events(&[at(1000.0, SimEventKind::Sunk { unit: UnitId(0) })], &s);
        assert_eq!(d.situation(&s, 1001.0), Situation::Defeat);
        assert_eq!(d.situation(&s, 9000.0), Situation::Defeat);
    }
}
