//! Which music situation the game is in (`documentation/game/sound.md`, "Music"): the
//! state of the game in the newest snapshot picks one of the config's situations for
//! [`opensh_audio::music::MusicPlayer`], which then applies the config's own timing
//! (`Music/music.cfg`: the certainty time a situation must hold, the minimum play time,
//! the fades). Nothing is held for a fixed time here: the music follows the situation as
//! it is (the observer, 2026-12-14: the original picks the mood from the game situation,
//! harbour, patrol, under depth charges, and going deeper than about 15 m switches between
//! the two tension moods).
//!
//! The rules (*ours* where not stated): Defeat once the player's boat is lost; Victory when
//! a ship the player's torpedoes hit sinks, for the config's minimum play time; Joy (the
//! config's `JOY` state, by its name the happy one) for that time when the mission is
//! accomplished; Battle while a torpedo runs; under threat (depth charges sinking near the
//! boat, the boat detected by an enemy, a hostile warship among the contacts) High tension
//! below [`TENSION_DEPTH`] or with charges in the water, else Tension; in harbour Joy once
//! the boat has come back from sea, else Begin (the patrol's start); else Normal. Pure and
//! deterministic: times are simulation seconds.

use std::collections::HashSet;

use opensh_audio::music::Situation;
use opensh_sim::mission::script::MissionStatus;
use opensh_sim::{ShipCategory, Side, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

/// Keel depth below which a threat is High tension rather than Tension (m; the observer,
/// 2026-12-14: "deeper than about 15 m").
pub const TENSION_DEPTH: f64 = 15.0;
/// Depth charges sinking further than this from the boat are no threat to it (m, ours).
pub const CHARGE_RANGE: f64 = 2000.0;
/// Victory's length when no music config says (the stock config's `MinDuration`, s).
pub const DEFAULT_VICTORY_HOLD: f64 = 20.0;

/// The music situation from the state of the game.
#[derive(Debug, Clone)]
pub struct MusicDirector {
    victory_until: f64,
    /// Joy for the mission accomplished until this time.
    joy_until: f64,
    /// The boat has been out of harbour (a later harbour is the return: Joy).
    been_at_sea: bool,
    /// How long Victory and the mission's Joy stay after a sinking (the music config's `MinDuration`).
    victory_hold: f64,
    defeat: bool,
    /// Units the player's torpedoes hit (a later sinking is the player's).
    hit_by_player: HashSet<UnitId>,
}

impl Default for MusicDirector {
    fn default() -> Self {
        Self::new(DEFAULT_VICTORY_HOLD)
    }
}

fn hostile(a: Side, b: Side) -> bool {
    a != b && a != Side::Neutral && b != Side::Neutral
}

impl MusicDirector {
    /// A director whose Victory lasts `victory_hold` seconds (the music config's
    /// `MinDuration`).
    pub fn new(victory_hold: f64) -> Self {
        Self {
            victory_until: f64::NEG_INFINITY,
            joy_until: f64::NEG_INFINITY,
            been_at_sea: false,
            victory_hold: victory_hold.max(0.0),
            defeat: false,
            hit_by_player: HashSet::new(),
        }
    }

    /// Takes a tick batch's events (`snap`: the state after them): the sinkings.
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return;
        };
        let unit = |id: UnitId| snap.units.get(id.index()).filter(|u| u.id == id);
        for e in events {
            let t = e.tick.seconds();
            match &e.kind {
                SimEventKind::Sunk { unit } if *unit == player => self.defeat = true,
                SimEventKind::Sunk { unit } if self.hit_by_player.contains(unit) => {
                    self.victory_until = t + self.victory_hold;
                }
                SimEventKind::MissionStatusChanged {
                    status: MissionStatus::Accomplished,
                } => self.joy_until = t + self.victory_hold,
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                }
                | SimEventKind::TorpedoDud { torpedo, target }
                    if unit(*torpedo).and_then(|u| u.launcher) == Some(player) =>
                {
                    self.hit_by_player.insert(*target);
                }
                _ => {}
            }
        }
    }

    /// The situation at simulation time `time` with the newest snapshot.
    pub fn situation(&mut self, snap: &Snapshot, time: f64) -> Situation {
        let view = snap.player.as_ref();
        let player = view.and_then(|p| snap.units.get(p.id.index()));
        if view.is_some_and(|p| !p.fittings.in_harbour) {
            self.been_at_sea = true;
        }
        if self.defeat || player.is_some_and(|u| !u.alive) {
            self.defeat = true;
            return Situation::Defeat;
        }
        if time < self.victory_until {
            return Situation::Victory;
        }
        if time < self.joy_until {
            return Situation::Joy;
        }
        if snap
            .units
            .iter()
            .any(|u| u.kind == UnitKind::Torpedo && u.alive)
        {
            return Situation::Battle;
        }
        let (Some(view), Some(boat)) = (view, player) else {
            return Situation::Normal;
        };
        let charges = snap
            .depth_charges
            .iter()
            .any(|c| (c.position - boat.position).length() < CHARGE_RANGE);
        let detected = view.detection_time.is_some_and(|t| t <= 0.0);
        let warship = snap.contacts.iter().any(|c| {
            snap.units.get(c.target.index()).is_some_and(|u| {
                u.alive && u.category == ShipCategory::Warship && hostile(u.side, boat.side)
            })
        });
        if charges || ((detected || warship) && view.keel_depth > TENSION_DEPTH) {
            return Situation::HighTension;
        }
        if detected || warship {
            return Situation::Tension;
        }
        if view.fittings.in_harbour {
            return if self.been_at_sea {
                Situation::Joy
            } else {
                Situation::Begin
            };
        }
        Situation::Normal
    }
}

#[cfg(test)]
mod tests;
