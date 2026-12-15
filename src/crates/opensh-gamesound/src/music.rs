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

    fn player(s: &mut Snapshot) -> &mut PlayerView {
        s.player.as_mut().unwrap()
    }

    #[test]
    fn back_in_harbour_is_joy() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        player(&mut s).fittings.in_harbour = true;
        assert_eq!(d.situation(&s, 0.0), Situation::Begin, "the patrol's start");
        player(&mut s).fittings.in_harbour = false;
        assert_eq!(d.situation(&s, 10.0), Situation::Normal);
        player(&mut s).fittings.in_harbour = true;
        assert_eq!(d.situation(&s, 5000.0), Situation::Joy, "home again");
        // A threat in port still comes first.
        player(&mut s).detection_time = Some(0.0);
        assert_eq!(d.situation(&s, 5001.0), Situation::Tension);
    }

    #[test]
    fn mission_accomplished_is_joy_for_the_hold() {
        let s = snap();
        let mut d = MusicDirector::new(20.0);
        let done = |status| SimEventKind::MissionStatusChanged { status };
        d.on_events(&[at(100.0, done(MissionStatus::Failed))], &s);
        assert_eq!(d.situation(&s, 101.0), Situation::Normal);
        d.on_events(&[at(200.0, done(MissionStatus::Accomplished))], &s);
        assert_eq!(d.situation(&s, 201.0), Situation::Joy);
        assert_eq!(d.situation(&s, 219.0), Situation::Joy);
        assert_eq!(d.situation(&s, 221.0), Situation::Normal);
    }

    #[test]
    fn harbour_then_patrol_with_no_hold() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        player(&mut s).fittings.in_harbour = true;
        assert_eq!(d.situation(&s, 0.0), Situation::Begin);
        player(&mut s).fittings.in_harbour = false;
        assert_eq!(d.situation(&s, 1.0), Situation::Normal, "follows at once");
    }

    #[test]
    fn detected_is_tension_and_deep_is_high_tension() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        player(&mut s).detection_time = Some(0.0);
        player(&mut s).keel_depth = 12.0;
        assert_eq!(d.situation(&s, 10.0), Situation::Tension);
        player(&mut s).keel_depth = TENSION_DEPTH + 5.0;
        assert_eq!(d.situation(&s, 11.0), Situation::HighTension);
        player(&mut s).keel_depth = 12.0;
        assert_eq!(d.situation(&s, 12.0), Situation::Tension);
        // Lost: back to the patrol music straight away (the player's timing smooths it).
        player(&mut s).detection_time = Some(300.0);
        assert_eq!(d.situation(&s, 13.0), Situation::Normal);
    }

    #[test]
    fn charges_in_the_water_and_torpedoes() {
        let mut s = snap();
        let mut d = MusicDirector::default();
        s.depth_charges.push(opensh_sim::asw::DepthChargeView {
            position: DVec3::new(0.0, -30.0, 300.0),
            fall_speed: 3.0,
            contact: false,
            name: String::new(),
        });
        assert_eq!(d.situation(&s, 10.0), Situation::HighTension);
        // A far pattern does not count.
        s.depth_charges[0].position.z = 9000.0;
        assert_eq!(d.situation(&s, 11.0), Situation::Normal);
        // A running torpedo: battle, above every tension.
        let mut torpedo = unit(3, UnitKind::Torpedo, Side::Axis, ShipCategory::Other);
        torpedo.launcher = Some(UnitId(0));
        s.units.push(torpedo);
        player(&mut s).detection_time = Some(0.0);
        assert_eq!(d.situation(&s, 12.0), Situation::Battle);
        s.units[3].alive = false;
        assert_eq!(d.situation(&s, 13.0), Situation::Tension);
    }

    #[test]
    fn warship_contact_is_tension() {
        let mut s = snap();
        let mut d = MusicDirector::default();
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
        let mut d = MusicDirector::new(20.0);
        d.situation(&s, 0.0);
        // Unit 1 sinks without a hit by the player: no victory.
        d.on_events(&[at(100.0, SimEventKind::Sunk { unit: UnitId(1) })], &s);
        assert_ne!(d.situation(&s, 101.0), Situation::Victory);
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
        assert_eq!(d.situation(&s, 421.0), Situation::Normal);
        d.on_events(&[at(1000.0, SimEventKind::Sunk { unit: UnitId(0) })], &s);
        assert_eq!(d.situation(&s, 1001.0), Situation::Defeat);
        assert_eq!(d.situation(&s, 9000.0), Situation::Defeat);
    }
}
