//! What the player's crew reacts to (`documentation/rendering/animation-crew.md`, "Crew figures"): the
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
use opensh_ui::hud::Officer;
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

/// The data's order of an officer's menu (`Maneuver_officer`, `Navigation_officer`,
/// `Weapons_officer`, `Sonar_operator`, `Radio_operator`, `Watch_officer`) and the group
/// its graphs read it under (*our reading*: the officer's own order group).
fn officer_order(officer: Officer) -> (&'static str, &'static str) {
    match officer {
        Officer::ChiefEngineer => ("Maneuver_officer", "AnyManeuver"),
        Officer::Navigator => ("Navigation_officer", "AnyNavigation"),
        Officer::Weapons => ("Weapons_officer", "AnyWeapons"),
        Officer::Sonar => ("Sonar_operator", "AnySonar"),
        Officer::Radio => ("Radio_operator", "AnyRadio"),
        Officer::Watch => ("Watch_officer", "AnyWatch"),
    }
}

/// The orders of the officers' menu going from `from` to `to` (`None`: closed): the
/// closed one's `<order>_end`, then the opened one's order (the data's commands of the
/// portraits and their keys; the sound man's raises the periscope well, the watch
/// officer's the tower's UZO). Nothing when the menu stays as it was.
pub fn officer_orders(from: Option<Officer>, to: Option<Officer>) -> Vec<CrewOrder> {
    if from == to {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some((name, group)) = from.map(officer_order) {
        out.push(CrewOrder {
            name: format!("{name}_end"),
            group,
            value: None,
        });
    }
    if let Some((name, group)) = to.map(officer_order) {
        out.push(CrewOrder {
            name: name.into(),
            group,
            value: None,
        });
    }
    out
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
    /// Simulation time of the last jolt counted (a collision or a damaging grounding of the
    /// boat; at most one per `opensh_present::room_effects::JOLT_REPEAT_S`).
    last_jolt: Option<f64>,
    /// The contact the bridge watch looks at (the last one gained, until it is lost) and
    /// whether it flies.
    watched: Option<(UnitId, bool)>,
    /// In port: no contacts, the graphs' harbour states.
    harbour: Option<Harbour>,
    /// The officer whose menu is open ([`CueTracker::set_officer`]).
    officer: Option<Officer>,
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
                // A collision or a damaging grounding jolts the crew, as in the rooms: at most
                // once per `JOLT_REPEAT_S` (`opensh_present::room_effects`).
                SimEventKind::Collision { a, b, .. } if *a == me || *b == me => {
                    hit = self.jolt(e.tick.seconds());
                }
                SimEventKind::SeabedContact {
                    unit,
                    damaged: true,
                    ..
                } if *unit == me => {
                    hit = self.jolt(e.tick.seconds());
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
                _ => {}
            }
            if let Some(h) = hit {
                self.shock = Some(self.shock.map_or(h, |s| s.max(h)));
                if !matches!(
                    e.kind,
                    SimEventKind::Collision { .. } | SimEventKind::SeabedContact { .. }
                ) {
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

    /// The officer whose menu the HUD shows (`None`: none): a change gives the frame's
    /// cues the menu's orders ([`officer_orders`]).
    pub fn set_officer(&mut self, officer: Option<Officer>) {
        self.orders.extend(officer_orders(self.officer, officer));
        self.officer = officer;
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

    /// A jolt at simulation time `at`: sets the collision cue and returns its shock, unless
    /// one was counted less than `JOLT_REPEAT_S` before.
    fn jolt(&mut self, at: f64) -> Option<f32> {
        let repeat = opensh_present::room_effects::JOLT_REPEAT_S;
        if self
            .last_jolt
            .is_some_and(|l| at - l < repeat - 1e-9 && at >= l)
        {
            return None;
        }
        self.last_jolt = Some(at);
        self.collision = true;
        Some(50.0)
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
            quick: false,
            // Set by `Crews::frame_cues` from the game's fidelity setting.
            life: false,
        }
    }

    /// Advances the clock only (tests).
    #[cfg(test)]
    fn advance(&mut self, dt: f64) {
        self.time += dt;
    }
}

/// The reaction clocks as saved (`crew`, `crate::saves::save_crew`): the running time,
/// the last alarm, charge, damage, torpedo, shock and jolt, the boat's torpedoes still
/// running and the watched contact. A frame's events and the harbour (set
/// again each frame) are not.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedCues {
    time: f64,
    last_alarm: Option<f64>,
    last_charge: Option<f64>,
    last_damage: Option<f64>,
    last_torpedo: Option<f64>,
    last_shock: Option<f64>,
    running: Vec<UnitId>,
    last_jolt: Option<f64>,
    watched: Option<(UnitId, bool)>,
}

impl opensh_save::Mirror for CueTracker {
    type Saved = SavedCues;

    fn to_saved(&self) -> SavedCues {
        let mut running: Vec<UnitId> = self.running.iter().copied().collect();
        running.sort_unstable();
        SavedCues {
            time: self.time,
            last_alarm: self.last_alarm,
            last_charge: self.last_charge,
            last_damage: self.last_damage,
            last_torpedo: self.last_torpedo,
            last_shock: self.last_shock,
            running,
            last_jolt: self.last_jolt,
            watched: self.watched,
        }
    }

    fn load_saved(&mut self, s: SavedCues) -> Result<(), String> {
        self.time = s.time;
        self.last_alarm = s.last_alarm;
        self.last_charge = s.last_charge;
        self.last_damage = s.last_damage;
        self.last_torpedo = s.last_torpedo;
        self.last_shock = s.last_shock;
        self.running = s.running.into_iter().collect();
        self.last_jolt = s.last_jolt;
        self.watched = s.watched;
        Ok(())
    }

    fn blank() -> CueTracker {
        CueTracker::default()
    }
}

opensh_save::mirror_serde!(CueTracker);

/// The player's boat in the snapshot.
fn player_unit(snap: &Snapshot) -> Option<&UnitView> {
    let id = snap.player.as_ref()?.id;
    unit(snap, id)
}

/// Unit `id` in the snapshot.
fn unit(snap: &Snapshot, id: UnitId) -> Option<&UnitView> {
    snap.unit(id)
}

/// Bearing of `target` from `me`, relative to `me`'s bow (radians, clockwise, `0..2π`).
fn relative_bearing(me: &UnitView, target: &UnitView) -> Option<f32> {
    let b = opensh_hud::periscope::relative_bearing(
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
mod tests;
