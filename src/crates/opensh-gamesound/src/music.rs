//! Which music situation the game is in (`documentation/game/sound.md`, "Music"): the
//! state of the game in the newest snapshot picks one of the config's situations for
//! [`opensh_audio::music::MusicPlayer`], which then applies the config's own timing
//! (`Music/music.cfg`: the certainty time a situation must hold, the minimum play time,
//! the fades). Nothing is held for a fixed time here: the music follows the situation as
//! it is (the observer, 2026-12-14: the original picks the mood from the game situation,
//! harbour, patrol, under depth charges, and going deeper than about 15 m switches between
//! the two tension moods).
//!
//! The rules (twoteam/behaviour_spec_two_team.md 8.4 (A); each situation's recognition):
//! the situation is re-judged about every [`CHECK_INTERVAL`] seconds and keeps its set
//! between two checks; Defeat and Victory (the mission's goals met) cut in at once. At a
//! check: Joy when the number of sinking enemies the boat's own senses hold has changed since
//! the last check and is above 0, whatever sank them (twoteam/behaviour_spec_two_team.md 8.4
//! (A); before every other test); Battle while a torpedo of the player's runs (attacking), at the check that finds
//! the run over without a sinking (the failed attack, "Torpedo missed") and at one more check;
//! under attack, an opposed enemy having fired at the boat in the interval (a shell, an
//! aircraft's bomb or torpedo, depth charges or a torpedo in the water near it) while an
//! enemy holds the boat, the boat on the surface (*ours*: `PlayerView::surfaced` stands for
//! the highest point more than about 1 m above the sea, A?) gives Battle, submerged the
//! tension sets; hunted (the boat detected by an enemy, a hostile warship among the
//! contacts): Tension with the keel down to [`TENSION_DEPTH`], High tension deeper; in
//! harbour Begin (the patrol's start) until the boat has been at sea; else Normal. A
//! mission left from the menu is Victory with its goals met (a career patrol always), else
//! Defeat ([`MusicDirector::left_from_menu`]). Pure and deterministic: times are simulation
//! seconds.

use opensh_audio::music::Situation;
use opensh_sim::mission::script::MissionStatus;
use opensh_sim::{ShipCategory, Side, SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

/// Keel depth below which a threat is High tension rather than Tension (m; the observer,
/// 2026-12-14: "deeper than about 15 m").
pub const TENSION_DEPTH: f64 = 15.0;
/// Depth charges and enemy torpedoes further than this from the boat are no threat to it (m,
/// ours).
pub const CHARGE_RANGE: f64 = 2000.0;
/// Kept for callers that build a director with the music's minimum play time; the checks
/// themselves come every [`CHECK_INTERVAL`] (s).
pub const DEFAULT_VICTORY_HOLD: f64 = 20.0;
/// How often the situation is judged (s; twoteam/behaviour_spec_two_team.md 8.4 (A): about
/// every 10 s).
pub const CHECK_INTERVAL: f64 = 10.0;

/// The music situation from the state of the game.
#[derive(Debug, Clone)]
pub struct MusicDirector {
    /// The set the last check chose.
    judged: Situation,
    /// The next check's time.
    next_check: f64,
    /// An opposed enemy fired at the boat since the last check.
    fired_since: bool,
    /// The sinking enemies held by the boat's own senses at the last check (the Joy test
    /// compares the next count with it).
    sinking_held: usize,
    /// A torpedo of the player's ran at the last check (the attack goes on).
    attacking: bool,
    /// Checks of Battle still to give after a failed attack.
    battle_checks: u32,
    /// The mission's goals were met (or the mission was left from the menu with them met).
    victory: bool,
    /// The boat has been out of harbour (a later harbour is no longer the patrol's start).
    been_at_sea: bool,
    defeat: bool,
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
    /// A director (`_hold`: the music's minimum play time, which the player applies itself).
    pub fn new(_hold: f64) -> Self {
        Self {
            judged: Situation::Normal,
            next_check: f64::NEG_INFINITY,
            fired_since: false,
            sinking_held: 0,
            attacking: false,
            battle_checks: 0,
            victory: false,
            been_at_sea: false,
            defeat: false,
        }
    }

    /// The mission was left from the menu: Victory when its goals are met at that moment or
    /// for a career patrol (which ends the normal way), else Defeat (twoteam/
    /// behaviour_spec_two_team.md 8.4 (A?)).
    pub fn left_from_menu(&mut self, goals_met: bool, career_patrol: bool) {
        if goals_met || career_patrol {
            self.victory = true;
        } else {
            self.defeat = true;
        }
    }

    /// Takes a tick batch's events (`snap`: the state after them): the sinkings and what is
    /// fired at the boat.
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let Some(player) = snap.player.as_ref().map(|p| p.id) else {
            return;
        };
        let unit = |id: UnitId| snap.unit(id);
        let side = unit(player).map(|u| u.side);
        let foe = |id: UnitId| {
            side.zip(unit(id).map(|u| u.side))
                .is_some_and(|(a, b)| hostile(a, b))
        };
        for e in events {
            match &e.kind {
                SimEventKind::Sunk { unit } if *unit == player => self.defeat = true,
                // Fire aimed at the boat by an opposed enemy.
                SimEventKind::GunFired {
                    unit: shooter,
                    target: Some(t),
                    ..
                } if *t == player && foe(*shooter) => self.fired_since = true,
                SimEventKind::AircraftAttacking { aircraft, target }
                | SimEventKind::HomingTorpedoDropped { aircraft, target }
                    if *target == player && foe(*aircraft) =>
                {
                    self.fired_since = true;
                }
                SimEventKind::AirTorpedoDropped {
                    aircraft,
                    target: Some(t),
                } if *t == player && foe(*aircraft) => self.fired_since = true,
                SimEventKind::DepthChargesInWater { escort, .. }
                | SimEventKind::HedgehogFired { escort, .. }
                    if foe(*escort) =>
                {
                    self.fired_since = true;
                }
                SimEventKind::MissionStatusChanged { status } => match status {
                    MissionStatus::Accomplished => self.victory = true,
                    MissionStatus::Failed | MissionStatus::BoatLost => self.defeat = true,
                    MissionStatus::InProgress => {}
                },
                _ => {}
            }
        }
    }

    /// The situation at simulation time `time` with the newest snapshot: the last check's,
    /// unless one is due.
    pub fn situation(&mut self, snap: &Snapshot, time: f64) -> Situation {
        let view = snap.player.as_ref();
        let player = view.and_then(|p| snap.unit(p.id));
        if view.is_some_and(|p| !p.fittings.in_harbour) {
            self.been_at_sea = true;
        }
        if self.defeat || player.is_some_and(|u| !u.alive) {
            self.defeat = true;
            return Situation::Defeat;
        }
        if self.victory {
            return Situation::Victory;
        }
        // A time that jumped back (a loaded game) is a new check too.
        if time >= self.next_check || time < self.next_check - CHECK_INTERVAL {
            self.next_check = time + CHECK_INTERVAL;
            self.judged = self.judge(snap);
            self.fired_since = false;
        }
        self.judged
    }

    /// One check.
    fn judge(&mut self, snap: &Snapshot) -> Situation {
        let view = snap.player.as_ref();
        let player = view.and_then(|p| snap.unit(p.id));
        let own = view.map(|p| p.id);
        let torpedo = |own_run: bool| {
            snap.units.iter().any(|u| {
                u.kind == UnitKind::Torpedo
                    && u.alive
                    && (u.launcher.is_some() && u.launcher == own) == own_run
                    && (own_run
                        || player
                            .is_some_and(|b| (u.position - b.position).length() < CHARGE_RANGE))
            })
        };
        // A successful attack, before every other test: the count of sinking enemies the
        // boat's own senses hold changed since the last check and is above 0, whatever sank
        // them (twoteam/behaviour_spec_two_team.md 8.4 (A)). The contacts are the boat's own
        // (lookouts, radar, hydrophone, sonar); radio-only and warning-receiver entries are
        // not among them.
        let sinking = match player {
            Some(boat) => snap
                .contacts
                .iter()
                .filter_map(|c| snap.unit(c.target))
                .filter(|u| {
                    !u.alive
                        && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
                        && hostile(u.side, boat.side)
                })
                .count(),
            None => 0,
        };
        let changed = std::mem::replace(&mut self.sinking_held, sinking) != sinking;
        if changed && sinking > 0 {
            self.attacking = false;
            self.battle_checks = 0;
            return Situation::Joy;
        }
        // Attacking: a torpedo of the player's runs; the check that finds the run over
        // without a sinking is the failed attack ("Torpedo missed"), and Battle stays one
        // more check.
        if torpedo(true) {
            self.attacking = true;
            return Situation::Battle;
        }
        if std::mem::take(&mut self.attacking) {
            self.battle_checks = 1;
            return Situation::Battle;
        }
        if self.battle_checks > 0 {
            self.battle_checks -= 1;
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
        // Under attack: fire at the boat in the interval while an enemy holds it as a
        // contact (depth charges falling near it mean the escort holds it).
        let attacked = (self.fired_since || charges || torpedo(false)) && (detected || charges);
        if attacked && view.surfaced {
            return Situation::Battle;
        }
        let warship = snap.contacts.iter().any(|c| {
            snap.unit(c.target).is_some_and(|u| {
                u.alive && u.category == ShipCategory::Warship && hostile(u.side, boat.side)
            })
        });
        // Hunted or attacked submerged: the tension moods by depth.
        if attacked || detected || warship {
            return if view.keel_depth > TENSION_DEPTH {
                Situation::HighTension
            } else {
                Situation::Tension
            };
        }
        if view.fittings.in_harbour && !self.been_at_sea {
            return Situation::Begin;
        }
        Situation::Normal
    }
}

#[cfg(test)]
mod tests;
