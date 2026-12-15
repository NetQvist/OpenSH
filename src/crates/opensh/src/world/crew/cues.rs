//! What the player's crew reacts to (`documentation/rendering/animation.md`, "Crew figures"): the
//! simulation's events and state turned into the [`CrewCues`] the stations' state graphs
//! read. Orders are the acknowledged commands under the graphs' order names; shocks the
//! depth charges, explosions and hits near the boat; the boat's state the graphs'
//! `UboatState` (which sim state means which is our reading, `documentation/open-values.md`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::DVec3;
use opensh_assets::crew::{
    AttackOutcome, BoatState, CompartmentMood, CrewCues, CrewOrder, MouthPose, Sighting, Speaking,
    Station, lips,
};
use opensh_audio::speaker::SpeechPlayer;
use opensh_sim::command::{Command, EngineOrder};
use opensh_sim::event::{SimEvent, SimEventKind};
use opensh_sim::guns::GunCommand;
use opensh_sim::snapshot::{Snapshot, UnitView};
use opensh_sim::{UnitId, UnitKind};
use opensh_vfs::Vfs;

use opensh_gamesound::speech::Role;

/// Seconds the boat counts as hunted after an alarm event (*guess*).
pub const PREY_SECONDS: f64 = 120.0;
/// Seconds the crew braces after a depth charge near the submerged boat (*guess*).
pub const SHAKE_SECONDS: f64 = 20.0;
/// Seconds of the damage reaction after a hit (*guess*).
pub const DAMAGE_SECONDS: f64 = 5.0;
/// Seconds the crew is on the attack after a torpedo shot (*guess*).
pub const HUNTER_SECONDS: f64 = 30.0;
/// A charge or explosion farther than this many times its lethal range shakes nobody
/// (*guess*).
const SHOCK_REACH: f64 = 3.0;

/// The graphs' name for an acknowledged command, its group and value (rudder: negative to
/// starboard, the graphs' `OrderNegativeVal Set_rudder` turns the wheel that way). `None`
/// for commands no graph reacts to.
pub fn order_of(command: &Command) -> Vec<CrewOrder> {
    let one = |name: &str, group: &'static str, value: Option<f64>| {
        vec![CrewOrder {
            name: name.into(),
            group,
            value,
        }]
    };
    match command {
        Command::Telegraph(o) => {
            let name = match o {
                EngineOrder::EmergencyAstern => "Back_emergency",
                EngineOrder::FullAstern => "Back_full",
                EngineOrder::HalfAstern => "Back_standard",
                EngineOrder::SlowAstern => "Back_slow",
                EngineOrder::Stop => "All_stop",
                EngineOrder::Slow => "Ahead_slow",
                EngineOrder::OneThird => "Ahead_one_third",
                EngineOrder::Standard => "Ahead_standard",
                EngineOrder::Full => "Ahead_full",
                EngineOrder::Flank => "Ahead_flank",
            };
            one(name, "AnyManeuver", None)
        }
        Command::Speed(v) => one("Set_speed", "AnyManeuver", Some(*v)),
        Command::Course(v) => one("Set_course", "AnyManeuver", Some(*v)),
        Command::Rudder(v) if v.abs() < 0.5 => one("Rudder_amidship", "AnyManeuver", Some(0.0)),
        Command::Rudder(v) => {
            let mut out = one("Set_rudder", "AnyManeuver", Some(-*v));
            if v.abs() >= 30.0 {
                let hard = if *v > 0.0 {
                    "Rudder_hard_to_starboard"
                } else {
                    "Rudder_hard_to_port"
                };
                out.extend(one(hard, "AnyManeuver", None));
            }
            out
        }
        Command::Depth(d) if *d <= 0.5 => one("Surface", "AnyManeuver", Some(*d)),
        Command::Depth(d) => one("Set_depth", "AnyManeuver", Some(*d)),
        Command::CrashDive => one("Crash_dive", "AnyManeuver", None),
        Command::BlowBallast => one("Surface", "AnyManeuver", Some(0.0)),
        Command::Snorkel(true) => one("Snorkel_depth", "AnyManeuver", None),
        Command::SilentRunning(true) => one("Rig_for_silent_running", "AnyManeuver", None),
        Command::Fire { .. } => one("Fire", "AnyWeapons", None),
        Command::Guns(GunCommand::Man { .. }) => {
            one("Man_the_deck_and_flak_guns", "AnyWeapons", None)
        }
        Command::Guns(_) => one("Guns", "AnyWeapons", None),
        Command::SonarPing { .. } => one("Ping", "AnySonar", None),
        Command::Report(r) => {
            use opensh_sim::command::RadioReport;
            let name = match r {
                RadioReport::Contact => "Send_contact_report",
                RadioReport::Patrol => "Send_patrol_report",
                RadioReport::Weather => "Report_weather",
            };
            one(name, "AnyRadio", None)
        }
        _ => Vec::new(),
    }
}

/// The port the boat lies in (`UboatState InHarbor` / `InHarborNeutral`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harbour {
    /// A home base (`InHarbor`).
    Base,
    /// A neutral or foreign port (`InHarborNeutral`).
    Neutral,
}

impl Harbour {
    /// The harbour of a career port the boat is docked at (`foreign`: not a home base;
    /// `None`: at sea, [`crate::campaign::career::BoardReader::docked`]).
    pub fn of_port(docked: Option<bool>) -> Option<Harbour> {
        docked.map(|foreign| {
            if foreign {
                Harbour::Neutral
            } else {
                Harbour::Base
            }
        })
    }
}

/// Tracks the player's boat for its crew: collects the events of a frame and keeps the
/// times that make the boat's state.
#[derive(Debug, Clone, Default)]
pub struct CueTracker {
    /// Running time (seconds).
    time: f64,
    last_alarm: Option<f64>,
    last_charge: Option<f64>,
    last_damage: Option<f64>,
    last_torpedo: Option<f64>,
    /// Last shock near the boat (charge, bomb, shell, explosion).
    last_shock: Option<f64>,
    /// The boat's torpedoes still running.
    running: HashSet<UnitId>,
    /// This frame's events.
    orders: Vec<CrewOrder>,
    shock: Option<f32>,
    collision: bool,
    outcome: Option<AttackOutcome>,
    /// Time of each gun mount's last shot (the player's mounts).
    shots: HashMap<u8, f64>,
    /// The contact the bridge watch looks at (the last one gained, until it is lost) and
    /// whether it flies.
    watched: Option<(UnitId, bool)>,
    /// In port: no contacts, the graphs' harbour states.
    harbour: Option<Harbour>,
}

impl CueTracker {
    /// An empty tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes in a batch of simulation events (`player`: the player's boat, its position).
    pub fn on_events(&mut self, events: &[SimEvent], player: Option<(UnitId, DVec3)>) {
        let Some((me, at)) = player else { return };
        let now = self.time;
        let shock = |position: DVec3, range: f64| -> Option<f32> {
            let reach = range.max(1.0) * SHOCK_REACH;
            let d = position.distance(at);
            (d < reach).then(|| (100.0 * (1.0 - d / reach)) as f32)
        };
        for e in events {
            let mut hit = None;
            match &e.kind {
                SimEventKind::OrderAcknowledged { unit, command } if *unit == me => {
                    self.orders.extend(order_of(command));
                }
                SimEventKind::DepthChargeDetonated {
                    position, range, ..
                } => {
                    hit = shock(*position, *range);
                    if hit.is_some() {
                        self.last_charge = Some(now);
                        self.last_alarm = Some(now);
                    }
                }
                SimEventKind::Explosion { position, strength } => {
                    hit = shock(*position, strength.sqrt().max(5.0));
                }
                SimEventKind::TorpedoHit { target, .. }
                | SimEventKind::ShellHit { target, .. }
                | SimEventKind::StoreHit { target, .. }
                    if *target == me =>
                {
                    hit = Some(100.0);
                    self.last_damage = Some(now);
                    self.last_alarm = Some(now);
                }
                SimEventKind::Damaged { unit, .. } if *unit == me => {
                    self.last_damage = Some(now);
                }
                SimEventKind::Collision { a, b, .. } if *a == me || *b == me => {
                    self.collision = true;
                    hit = Some(50.0);
                }
                SimEventKind::Pinged { target, .. } if *target == me => {
                    self.last_alarm = Some(now);
                }
                SimEventKind::AircraftAttacking { target, .. } if *target == me => {
                    self.last_alarm = Some(now);
                }
                SimEventKind::DepthChargesInWater { .. } => self.last_alarm = Some(now),
                SimEventKind::TorpedoFired {
                    shooter, torpedo, ..
                } if *shooter == me => {
                    self.last_torpedo = Some(now);
                    self.running.insert(*torpedo);
                }
                SimEventKind::TorpedoHit {
                    torpedo, target, ..
                } if *target != me && self.running.remove(torpedo) => {
                    self.outcome = Some(AttackOutcome::Success);
                }
                SimEventKind::TorpedoDud { torpedo, .. }
                | SimEventKind::TorpedoRanOut { torpedo }
                    if self.running.remove(torpedo) =>
                {
                    // A hit in the same batch wins.
                    self.outcome.get_or_insert(AttackOutcome::Failed);
                }
                SimEventKind::GunFired { unit, mount, .. } if *unit == me => {
                    self.shots.insert(*mount, now);
                }
                _ => {}
            }
            if let Some(h) = hit {
                self.shock = Some(self.shock.map_or(h, |s| s.max(h)));
                if !matches!(e.kind, SimEventKind::Collision { .. }) {
                    self.last_shock = Some(now);
                }
            }
        }
    }

    /// The contacts the player's boat gains and loses, for the bridge watch
    /// (`IsContactTarget`, `RotateToTarget`): the last one gained becomes the watched one
    /// (torpedoes are not watched; none in port), until it is lost.
    pub fn on_contacts(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let Some(me) = player_unit(snap) else { return };
        for e in events {
            match e.kind {
                SimEventKind::ContactGained { observer, target }
                    if observer == me.id && self.harbour.is_none() =>
                {
                    if let Some(t) = unit(snap, target).filter(|t| t.kind != UnitKind::Torpedo) {
                        self.watched = Some((target, t.kind == UnitKind::Aircraft));
                    }
                }
                SimEventKind::ContactLost { observer, target }
                    if observer == me.id && self.watched.is_some_and(|w| w.0 == target) =>
                {
                    self.watched = None;
                }
                _ => {}
            }
        }
    }

    /// The port the boat lies in (`None`: at sea). In port the watch stands idle: no
    /// contacts, the graphs' harbour states.
    pub fn set_harbour(&mut self, harbour: Option<Harbour>) {
        self.harbour = harbour;
        if harbour.is_some() {
            self.watched = None;
        }
    }

    /// The watched contact now (its bearing from the bow); forgets it once it is gone
    /// from the snapshot or dead.
    fn watched(&mut self, snap: &Snapshot) -> Option<Sighting> {
        let b = self.watched.and_then(|(id, air)| {
            let t = unit(snap, id).filter(|t| t.alive)?;
            let bearing = relative_bearing(player_unit(snap)?, t)?;
            Some(Sighting { bearing, air })
        });
        if b.is_none() {
            self.watched = None;
        }
        b
    }

    /// Seconds since mount `mount`'s last shot (`None` before the first).
    pub fn since_shot(&self, mount: u8) -> Option<f32> {
        self.shots.get(&mount).map(|t| (self.time - t) as f32)
    }

    /// The boat's state for the graphs.
    pub fn state(&self, surfaced: bool, crash_diving: bool) -> BoatState {
        let within = |t: Option<f64>, s: f64| t.is_some_and(|t| self.time - t <= s);
        let calm = match self.harbour {
            Some(Harbour::Base) => BoatState::InHarbor,
            Some(Harbour::Neutral) => BoatState::InHarborNeutral,
            None => BoatState::Stalker,
        };
        if within(self.last_damage, DAMAGE_SECONDS) {
            BoatState::TakingDamage
        } else if !surfaced && within(self.last_charge, SHAKE_SECONDS) {
            BoatState::ReadyForShake
        } else if surfaced && within(self.last_shock, SHAKE_SECONDS) {
            BoatState::ReadyForShakeSurface
        } else if crash_diving || within(self.last_alarm, PREY_SECONDS) {
            BoatState::Prey
        } else if within(self.last_torpedo, HUNTER_SECONDS) {
            BoatState::Hunter
        } else {
            calm
        }
    }

    /// Advances the clock by `dt` and hands out this frame's cues (the events collected
    /// since the last call, the boat's state, who speaks).
    pub fn frame(&mut self, dt: f64, snap: &Snapshot, speaking: Vec<Speaking>) -> CrewCues {
        if dt.is_finite() {
            self.time += dt.clamp(0.0, 1.0);
        }
        let (surfaced, crash) = snap
            .player
            .as_ref()
            .map_or((true, false), |p| (p.surfaced, p.crash_diving));
        CrewCues {
            state: self.state(surfaced, crash),
            orders: std::mem::take(&mut self.orders),
            shock: self.shock.take(),
            collision: std::mem::take(&mut self.collision),
            speaking,
            outcome: self.outcome.take(),
            moods: snap
                .player
                .as_ref()
                .and_then(|p| p.crew.as_ref())
                .map_or_else(Vec::new, moods),
            watched: self.watched(snap),
            men: snap
                .player
                .as_ref()
                .and_then(|p| p.crew.as_ref())
                .map_or_else(Vec::new, men),
        }
    }

    /// Advances the clock only (tests).
    #[cfg(test)]
    fn advance(&mut self, dt: f64) {
        self.time += dt;
    }
}

/// The reaction clocks are saved (`[game crew]`, `crate::saves::save_crew`): the running
/// time, the last alarm, charge, damage, torpedo and shock, the boat's torpedoes still
/// running, the mounts' last shots and the watched contact. A frame's events and the
/// harbour (set again each frame) are not.
impl opensh_save::Persist for CueTracker {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::persist::join;
        let k = |f: &str| join(key, f);
        self.time.save(s, &k("time"));
        self.last_alarm.save(s, &k("last_alarm"));
        self.last_charge.save(s, &k("last_charge"));
        self.last_damage.save(s, &k("last_damage"));
        self.last_torpedo.save(s, &k("last_torpedo"));
        self.last_shock.save(s, &k("last_shock"));
        let mut running: Vec<u32> = self.running.iter().map(|u| u.0).collect();
        running.sort_unstable();
        running.save(s, &k("running"));
        let shots: std::collections::BTreeMap<u8, f64> =
            self.shots.iter().map(|(m, t)| (*m, *t)).collect();
        shots.save(s, &k("shots"));
        self.watched
            .map(|(u, air)| (u.0, air))
            .save(s, &k("watched"));
    }

    fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::persist::join;
        let k = |f: &str| join(key, f);
        self.time.load(s, &k("time"))?;
        self.last_alarm.load(s, &k("last_alarm"))?;
        self.last_charge.load(s, &k("last_charge"))?;
        self.last_damage.load(s, &k("last_damage"))?;
        self.last_torpedo.load(s, &k("last_torpedo"))?;
        self.last_shock.load(s, &k("last_shock"))?;
        let mut running: Vec<u32> = Vec::new();
        running.load(s, &k("running"))?;
        self.running = running.into_iter().map(UnitId).collect();
        let mut shots: std::collections::BTreeMap<u8, f64> = Default::default();
        shots.load(s, &k("shots"))?;
        self.shots = shots.into_iter().collect();
        let mut watched: Option<(u32, bool)> = None;
        watched.load(s, &k("watched"))?;
        self.watched = watched.map(|(u, air)| (UnitId(u), air));
        Ok(())
    }
}

/// The player's boat in the snapshot.
fn player_unit(snap: &Snapshot) -> Option<&UnitView> {
    let id = snap.player.as_ref()?.id;
    unit(snap, id)
}

/// Unit `id` in the snapshot.
fn unit(snap: &Snapshot, id: UnitId) -> Option<&UnitView> {
    snap.units.get(id.index()).filter(|u| u.id == id)
}

/// Bearing of `target` from `me`, relative to `me`'s bow (radians, clockwise, `0..2π`).
fn relative_bearing(me: &UnitView, target: &UnitView) -> Option<f32> {
    let b = crate::periscope::relative_bearing(
        opensh_sim::ai::bearing_of(target.position - me.position),
        me.heading,
    );
    b.is_finite().then_some(b as f32)
}

/// How the men are per compartment: the living men's mean fatigue and morale (fractions of
/// their rank's maximum) from the simulation's crew view.
pub fn moods(crew: &opensh_sim::crew::CrewView) -> Vec<CompartmentMood> {
    use opensh_sim::crew::Health;
    crew.compartments
        .iter()
        .filter_map(|c| {
            let alive: Vec<_> = c
                .crew
                .iter()
                .filter_map(|&i| crew.members.get(usize::from(i)))
                .filter(|m| m.health != Health::Dead)
                .collect();
            if alive.is_empty() {
                return None;
            }
            let n = alive.len() as f64;
            Some(CompartmentMood {
                compartment: c.compartment.id() as i64,
                fatigue: (alive.iter().map(|m| m.fatigue).sum::<f64>() / n) as f32,
                morale: (alive.iter().map(|m| m.morale).sum::<f64>() / n) as f32,
            })
        })
        .collect()
}

/// Living men per compartment (compartment id, count) from the simulation's crew view:
/// how many posts of each compartment's figures are manned.
pub fn men(crew: &opensh_sim::crew::CrewView) -> Vec<(i64, usize)> {
    use opensh_sim::crew::Health;
    crew.compartments
        .iter()
        .map(|c| {
            let alive = c
                .crew
                .iter()
                .filter_map(|&i| crew.members.get(usize::from(i)))
                .filter(|m| m.health != Health::Dead)
                .count();
            (c.compartment.id() as i64, alive)
        })
        .collect()
}

/// The station a speaking officer stands at.
pub fn station_of(role: Role) -> Station {
    match role {
        Role::ChiefEngineer => Station::Chief,
        Role::Navigator => Station::Navigator,
        Role::RadioMan => Station::Radio,
        Role::SoundMan => Station::Sonar,
        Role::WatchOfficer => Station::WatchOfficer,
        Role::WeaponsOfficer => Station::Weapons,
    }
}

/// The speakers' mouths: the lip-sync keys of the voice line said (per speech folder and
/// voice set, read once), else the line's loudness (`opensh_assets::crew::lips`).
#[derive(Debug, Default)]
pub struct SpeechLips {
    tables: HashMap<(String, u32), Arc<lips::LipTable>>,
    envelopes: HashMap<String, Arc<[f32]>>,
}

impl SpeechLips {
    /// Who speaks now and how the mouth stands.
    pub fn speaking(&mut self, vfs: &Vfs, player: &SpeechPlayer) -> Vec<Speaking> {
        let now = player.clock();
        let mut out = Vec::new();
        for u in player.utterances() {
            let Some(role) = Role::ALL.get(u.speaker as usize).copied() else {
                continue;
            };
            let t = now - u.start;
            let (phrase, mouth) = match u.part_at(t) {
                Some((part, at)) => (part.0.clone(), self.mouth(vfs, &part.0, &part.3, at)),
                None => (String::new(), MouthPose::REST),
            };
            out.push(Speaking {
                station: station_of(role),
                phrase,
                time: t,
                duration: u.duration(),
                started: true,
                mouth,
            });
        }
        out
    }

    fn mouth(
        &mut self,
        vfs: &Vfs,
        file: &str,
        buffer: &opensh_audio::pcm::PcmBuffer,
        at: f64,
    ) -> MouthPose {
        if let Some((folder, voice, stem)) = lips::split_voice_path(file) {
            let table = self
                .tables
                .entry((folder.to_ascii_lowercase(), voice))
                .or_insert_with(|| {
                    Arc::new(
                        lips::lips_folder(vfs, &folder)
                            .map(|f| lips::LipTable::load(vfs, &lips::table_path(&f, voice)))
                            .unwrap_or_default(),
                    )
                });
            if let Some(keys) = table.get(&stem) {
                return lips::mouth_at(keys, at);
            }
        }
        let env = self
            .envelopes
            .entry(opensh_vfs::normalise(file))
            .or_insert_with(|| {
                let ch = usize::from(buffer.channels.max(1));
                let mono: Vec<f32> = buffer
                    .samples
                    .chunks(ch)
                    .map(|c| f32::from(c[0]) / 32768.0)
                    .collect();
                Arc::from(lips::envelope(&mono, buffer.sample_rate))
            });
        MouthPose::from_level(lips::level_at(env, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Default::default(),
            kind,
        }
    }

    #[test]
    fn in_port_the_watch_stands_idle() {
        let mut t = CueTracker::new();
        t.set_harbour(Some(Harbour::Neutral));
        assert_eq!(t.state(true, false), BoatState::InHarborNeutral);
        t.set_harbour(Some(Harbour::Base));
        assert_eq!(t.state(true, false), BoatState::InHarbor);
        // An alarm in port still counts.
        t.on_events(
            &[event(SimEventKind::Pinged {
                target: UnitId(0),
                by: UnitId(1),
            })],
            Some((UnitId(0), DVec3::ZERO)),
        );
        assert_eq!(t.state(true, false), BoatState::Prey);
        t.set_harbour(None);
        t.advance(PREY_SECONDS + 1.0);
        assert_eq!(t.state(true, false), BoatState::Stalker);
    }

    #[test]
    fn a_docked_career_port_switches_the_watch_to_its_harbour() {
        use crate::campaign::career::{BoardReader, PatrolBoard};
        let board = std::sync::Arc::new(std::sync::Mutex::new(PatrolBoard::default()));
        let reader = BoardReader::new(board.clone());
        let mut t = CueTracker::new();
        t.set_harbour(Harbour::of_port(reader.docked()));
        assert_eq!(t.state(true, false), BoatState::Stalker);
        board.lock().unwrap().port = Some("Base".into());
        t.set_harbour(Harbour::of_port(reader.docked()));
        assert_eq!(t.state(true, false), BoatState::InHarbor);
        board.lock().unwrap().port_foreign = true;
        t.set_harbour(Harbour::of_port(reader.docked()));
        assert_eq!(t.state(true, false), BoatState::InHarborNeutral);
    }

    #[test]
    fn reaction_clocks_round_trip() {
        use opensh_save::Persist;
        let mut t = CueTracker::new();
        t.advance(40.0);
        t.last_alarm = Some(12.0);
        t.last_charge = Some(30.5);
        t.last_shock = Some(31.0);
        t.running.insert(UnitId(7));
        t.running.insert(UnitId(3));
        t.shots.insert(1, 38.0);
        t.watched = Some((UnitId(9), true));
        let mut s = opensh_save::DocSection::new("game crew");
        t.save(&mut s, "cues");
        let mut back = CueTracker::new();
        back.load(&s, "cues").unwrap();
        assert_eq!(back.time, t.time);
        assert_eq!(back.last_alarm, t.last_alarm);
        assert_eq!(back.last_charge, t.last_charge);
        assert_eq!(back.last_damage, None);
        assert_eq!(back.last_shock, t.last_shock);
        assert_eq!(back.running, t.running);
        assert_eq!(back.shots, t.shots);
        assert_eq!(back.watched, t.watched);
        // The crew is still alarmed after the load.
        assert_eq!(back.state(false, false), t.state(false, false));
    }

    #[test]
    fn orders_map_to_graph_names() {
        let o = order_of(&Command::Rudder(35.0));
        assert_eq!(o[0].name, "Set_rudder");
        assert_eq!(o[0].value, Some(-35.0));
        assert_eq!(o[1].name, "Rudder_hard_to_starboard");
        assert_eq!(order_of(&Command::CrashDive)[0].group, "AnyManeuver");
        assert_eq!(
            order_of(&Command::Telegraph(EngineOrder::Stop))[0].name,
            "All_stop"
        );
        assert_eq!(order_of(&Command::Depth(0.0))[0].name, "Surface");
    }

    #[test]
    fn own_torpedoes_cheer_or_disappoint() {
        let me = UnitId(0);
        let fish = UnitId(7);
        let mut t = CueTracker::new();
        let at = Some((me, DVec3::ZERO));
        let fired = |torpedo| {
            event(SimEventKind::TorpedoFired {
                shooter: me,
                torpedo,
                tube: 0,
            })
        };
        t.on_events(&[fired(fish)], at);
        assert_eq!(t.outcome, None);
        t.on_events(
            &[event(SimEventKind::TorpedoHit {
                torpedo: fish,
                target: UnitId(3),
                position: DVec3::new(900.0, 0.0, 0.0),
            })],
            at,
        );
        assert_eq!(t.outcome.take(), Some(AttackOutcome::Success));
        // A torpedo of someone else's running out is nothing to us.
        t.on_events(
            &[event(SimEventKind::TorpedoRanOut { torpedo: UnitId(9) })],
            at,
        );
        assert_eq!(t.outcome, None);
        t.on_events(&[fired(UnitId(8))], at);
        t.on_events(
            &[event(SimEventKind::TorpedoRanOut { torpedo: UnitId(8) })],
            at,
        );
        assert_eq!(t.outcome.take(), Some(AttackOutcome::Failed));
    }

    #[test]
    fn moods_average_the_living() {
        use opensh_sim::crew::{
            Compartment, CompartmentView, CrewMemberView, CrewType, CrewView, EfficiencyLevel,
            Health,
        };
        let man = |fatigue, morale, health| CrewMemberView {
            name: String::new(),
            crew_type: CrewType::Sailor,
            grade: 0,
            qualifications: Vec::new(),
            morale,
            fatigue,
            health,
            compartment: Some(Compartment::CommandRoom),
        };
        let crew = CrewView {
            compartments: vec![
                CompartmentView {
                    compartment: Compartment::CommandRoom,
                    capacity: 6,
                    crew: vec![0, 1, 2],
                    level: EfficiencyLevel::Normal,
                    efficiency: 1.0,
                    bar: 0.5,
                    fatigue: 0.0,
                },
                CompartmentView {
                    compartment: Compartment::RadioRoom,
                    capacity: 2,
                    crew: vec![],
                    level: EfficiencyLevel::None,
                    efficiency: 0.0,
                    bar: 0.0,
                    fatigue: 0.0,
                },
            ],
            members: vec![
                man(0.2, 0.4, Health::Healthy),
                man(0.6, 0.8, Health::Wounded),
                man(1.0, 0.0, Health::Dead),
            ],
            ashore: 0,
            refusal: None,
            away: Vec::new(),
            labels: Vec::new(),
            voices: [None; 6],
        };
        let m = moods(&crew);
        assert_eq!(men(&crew), [(2, 2), (1, 0)]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].compartment, 2);
        assert!((m[0].fatigue - 0.4).abs() < 1e-6);
        assert!((m[0].morale - 0.6).abs() < 1e-6);
    }

    #[test]
    fn charges_shake_then_the_state_decays() {
        let me = UnitId(0);
        let mut t = CueTracker::new();
        let at = DVec3::ZERO;
        t.on_events(
            &[event(SimEventKind::DepthChargeDetonated {
                position: DVec3::new(30.0, 0.0, 0.0),
                strength: 1.0,
                range: 20.0,
            })],
            Some((me, at)),
        );
        assert_eq!(t.state(false, false), BoatState::ReadyForShake);
        assert_eq!(t.state(true, false), BoatState::ReadyForShakeSurface);
        let shock = t.shock.expect("shock");
        assert!((shock - 50.0).abs() < 1e-3, "{shock}");
        t.advance(SHAKE_SECONDS + 1.0);
        assert_eq!(t.state(false, false), BoatState::Prey);
        assert_eq!(t.state(true, false), BoatState::Prey);
        t.advance(PREY_SECONDS);
        assert_eq!(t.state(false, false), BoatState::Stalker);
        // A far charge shakes nobody.
        t.on_events(
            &[event(SimEventKind::DepthChargeDetonated {
                position: DVec3::new(500.0, 0.0, 0.0),
                strength: 1.0,
                range: 20.0,
            })],
            Some((me, at)),
        );
        assert_eq!(t.state(false, false), BoatState::Stalker);
    }
}
