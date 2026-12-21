//! Hydrophone (passive) and active sonar for every side (owner: sensors). Model, numbers
//! and what is a guess: `documentation/simulation/sensors.md`, "Sensors", "Hydrophone and sonar".
//!
//! Data: `Sim.cfg` `[Hydrophone]`/`[Sonar]`, `Sensors.cfg` `Hydrophone ...`/`Sonar ...`,
//! `Contacts.cfg` (decay, range and speed classes) and the per-set limits of the sensor
//! libraries (AI sets: `obj_Sensor` in `data/Library/AI_Sensors.dat`; the boat's sets:
//! `SensorData` in `data/Library/Sensors.dat`; loaded by `asw::data`). The detection
//! machinery is the visual one (`super::Track`): progress at 1/t while detectable, the
//! contact kept for a decay time afterwards, a tracking bonus after a loss.

mod block;
mod config;
mod detection;
mod model;
mod ping;
mod save;

use std::collections::BTreeMap;

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, horizontal_hypot};
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::{KNOT, SensorEnvironment, Track, TrackTable, detect};
use crate::command::{Command, Order};
use crate::damage::{BoatSystem, HullProfile};
use crate::event::{SimEvent, SimEventKind};
use crate::fidelity::Switch;
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};
use crate::tunables::Tunable;

pub use block::{
    BLOCK_DEPTHS, BLOCK_LINGER, BLOCK_THROTTLE, blocks_hydrophone, hydrophone_block_cause,
};
pub use config::*;
pub use detection::*;
pub use model::*;
pub use ping::ping_sounds;

/// Radiated noise of a stopped unit (auxiliary machinery), relative to a unit at the
/// hydrophone reference speed. *Guess.*
pub const NOISE_FLOOR: f64 = 0.001;
/// Noise of a submerged boat on electric motors relative to diesels or turbines at the
/// same speed. *Guess.*
pub const ELECTRIC_NOISE: f64 = 0.5;
/// Noise multiplier while the propellers cavitate. *Guess.*
pub const CAVITATION_NOISE: f64 = 2.0;
/// Speed at which a submerged propeller starts to cavitate at the surface (m/s); it rises
/// with √(1 + depth / 10 m) (pressure). *Guess.*
pub const CAVITATION_SPEED: f64 = 4.0 * KNOT;
/// Noise multiplier of a boat rigged for silent running in the earlier speed model
/// ([`radiated_noise`], kept for tests). *Guess.* The enemy hears [`unit_noise`], where
/// silent running removes only the constant term.
pub const SILENT_RUNNING_NOISE: f64 = 0.25;

/// A boat's constant noise unless she runs silent, per unit of the data's hydrophone
/// `Sensitivity` (`Sim.cfg [Hydrophone]`; stock 0.03 gives 0.039, the packs' 0.04 gives
/// 0.052). *Reference.*
pub const BOAT_NOISE_CONSTANT_FACTOR: f64 = 1.3;
/// A boat's propeller noise reference: her electric-motor power ÷ the data's hydrophone
/// `Sensitivity` × this (stock about 2.47 × the motor power, the packs about 1.85 ×).
/// *Reference.*
pub const BOAT_NOISE_REFERENCE_FACTOR: f64 = 0.0741;
/// Every other ship's noise divisor (W; about 3000 hp; 2.10 (A)).
pub const SHIP_NOISE_DIVISOR: f64 = 2.24e6;
/// The engine power (W) of a ship whose `.sim` has no `eng_power`: 2000 bhp, about ×0.67
/// of the divisor at full revolutions (twoteam/ai_escorts_spec_two_team.md 2.10 (A)).
pub const DEFAULT_SHIP_POWER: f64 = 2000.0 * crate::physics::params::HORSEPOWER;
/// The noise of a ship with no propeller entries: a vanishing constant, in practice silent
/// (2.10 (A)).
pub const SILENT_SHIP_NOISE: f64 = 1.0e-6;

/// Noise of unit `id` as the enemy hears it, the cube law: its screws' share of their rated
/// revolutions (`snapshot::shaft_share`) cubed × the power of the engine driving them; a
/// boat's by [`boat_noise`] with the data's hydrophone `Sensitivity`
/// ([`AcousticConfig::boat_noise`]); another ship's ÷ 2.24 MW (twoteam/
/// ai_escorts_spec_two_team.md 2.10 (A)). The engine is the diesels' while they run
/// (snorkelling too), else the motors. No speed, cavitation or depth term; `keel_depth` is
/// not read (kept for the callers).
pub fn unit_noise(state: &SimState, id: UnitId, keel_depth: f64) -> f64 {
    let _ = keel_depth;
    let share = crate::snapshot::shaft_share(state, id).clamp(0.0, 1.0);
    let cube = share * share * share;
    match &state.class_of(id).params {
        ClassParams::Submarine(p) => {
            let motor = p.electric.power;
            let engine = if state.physics.diesels_running(id) {
                p.ship.propulsion.power
            } else {
                motor
            };
            // A boat without a `.sim` propeller list counts one screw.
            let screws = p.ship.propellers.unwrap_or(1);
            let silent = state.sensors.acoustic.silent_running(id);
            state
                .sensors
                .acoustic
                .config
                .boat_noise(share, engine, motor, screws, silent)
        }
        ClassParams::Ship(p) => {
            // A class whose `.sim` lists no propeller is all but silent (answers_round4_detect.md
            // AI 2.10 (A)).
            if p.propellers == Some(0) {
                return SILENT_SHIP_NOISE;
            }
            // A ship without an `eng_power` keeps the default 2000 bhp (AI 2.10 (A)).
            let power = if p.propulsion.power > 0.0 {
                p.propulsion.power
            } else {
                DEFAULT_SHIP_POWER
            };
            cube * power / SHIP_NOISE_DIVISOR
        }
        _ => 0.0,
    }
}

/// Exponent of the listener's own-speed loss: range × (1 − `Hydrophone speed factor` ×
/// (own speed / reference)^this). *Guess*, fitted to the observer's account (2026-12-12): no
/// sudden deafness; at 8 kn about a fifth of the reach lost, at 15 kn about half (stock).
pub const OWN_SPEED_EXPONENT: f64 = 1.5;
/// Sea state up to which the sea adds no noise. *Guess.*
pub const CALM_SEA_STATE: f64 = 2.0;

/// A pinging sonar brings a unit into play ([`super::reach`]) within this multiple of the
/// set's maximum range; with the extra `ping_betrayal` a manual ping or an echo sounding
/// betrays its sender that far (the tunable `sensors.ping_betrayal_reach`). *Guess.*
pub const PING_HEARD_FACTOR: f64 = 1.5;

/// The enemy ping the player hears (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the
/// player hears" (A)): one ping every this many seconds ...
pub const PING_INTERVAL_BASE: f64 = 1.0;
/// ... plus this many seconds per km of range ...
pub const PING_INTERVAL_PER_KM: f64 = 1.35;
/// ... and this many longer while the sonar gives her a strength but has not caught her.
pub const PING_UNCAUGHT_EXTRA: f64 = 2.0;
/// The ping's loudness (0–100): this ...
pub const PING_LOUDNESS: f64 = 100.0;
/// ... less this times her share of the sonar's maximum range ...
pub const PING_LOUDNESS_FALL: f64 = 21.0;
/// ... and without a catch this share of it, drawn per ping (2.2 (A)).
pub const PING_UNCAUGHT_LOUDNESS: (f64, f64) = (0.88, 0.94);
/// The player hears the pings of at most this many ships at a time per boat: the one whose
/// sonar has her first, then the higher strength, then the nearer (`ping::ping_sounds`).
/// *Reference.*
pub const PINGING_SHIPS: usize = 1;
/// ... and with the extra `two_pingers_heard` (`crate::fidelity::Switch::TwoPingersHeard`)
/// this many. *Ours.*
pub const PINGING_SHIPS_EXTRA: usize = 2;

/// Seconds from one heard ping to the next at `range` (m): 1 s plus 1.35 s per km, 2 s more
/// while the sonar has not `caught` her (2.2, "The ping the player hears" (A)).
pub fn ping_interval(range: f64, caught: bool) -> f64 {
    PING_INTERVAL_BASE
        + PING_INTERVAL_PER_KM * range.max(0.0) / 1000.0
        + if caught { 0.0 } else { PING_UNCAUGHT_EXTRA }
}

/// A heard ping's loudness (0–100) at `range` of a sonar reaching `max_range`: 100 less 21
/// times the share of the range; without a catch 88–94 % of that by `roll` (0..1, drawn per
/// ping; 2.2 (A)). The hydrophone station's 3 louder is the sound's.
pub fn ping_loudness(range: f64, max_range: f64, caught: bool, roll: f64) -> f64 {
    let share = if max_range > 0.0 {
        (range / max_range).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let full = PING_LOUDNESS - PING_LOUDNESS_FALL * share;
    if caught {
        full
    } else {
        let (lo, hi) = PING_UNCAUGHT_LOUDNESS;
        full * (lo + (hi - lo) * roll.clamp(0.0, 1.0))
    }
}

/// Shortest interval between two "Enemy is pinging us" reports (s). *Guess*: about 3 game
/// minutes.
pub const PING_REPORT_INTERVAL: f64 = 180.0;
/// With the extra `charge_deafening`, after a depth-charge explosion the water is too
/// disturbed for hydrophone and sonar within this radius (m), while a disturbance lasts
/// ([`disturbance_time`]). *Guess.*
pub const DISTURBANCE_RADIUS: f64 = 400.0;
/// How long the disturbance of the extra `charge_deafening` lasts (s) in a data set whose
/// tuning gives none (the tunable `sensors.charge_deafening_time`). *Guess*, taken from
/// the OAE tuning file's duration (60 s, `notes/content/rules/misc.md`).
pub const DISTURBANCE_TIME: f64 = 60.0;
/// Shortest interval between two reports of the same sound contact whose description
/// (speed, closing, range class) changed (s). *Guess.*
pub const REPORT_INTERVAL: f64 = 120.0;
/// Range error of every echo of a manual ping: a share of the range drawn within ± this,
/// the same on every ping however many went before. *Reference.*
pub const PING_RANGE_ERROR: f64 = 0.05;
/// Error of the navigator's sounded depth under the keel ([`sounded_depth`]): a share drawn
/// within ± this per sounding. *Reference* (unverified).
pub const SOUNDING_ERROR: f64 = 0.05;
/// Salt of the sounding's draw on the ping-range stream (apart from every pinger's).
const SOUNDING_SALT: u64 = 0x534F_554E_4400_0000;

/// The class word of a sound report (`Contacts.cfg [ContactSpeeds]` keys; U-boats count as
/// warships there).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContactClass {
    /// Merchant and civilian ships.
    Merchant,
    /// Warships and submarines.
    Warship,
}

/// Speed words of the reports (`Contacts.cfg [ContactSpeeds]` bands).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum SpeedClass {
    /// Below the first threshold.
    Stationary,
    /// "Moving Slow".
    Slow,
    /// "Medium Speed".
    Medium,
    /// "Moving Fast".
    Fast,
    /// "Moving Very Fast".
    VeryFast,
}

/// The change word of a followed contact's first report (strings 4230 to 4232;
/// twoteam/crew_reports_spec_two_team.md 6.2, 6.5 (A)): the speed against the sound man's
/// previous look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpeedChange {
    /// "Slowing down" (4230).
    Slowing,
    /// "Constant speed" (4231).
    #[default]
    Constant,
    /// "Increasing speed" (4232).
    Increasing,
}

/// Range words of the reports (first reports: fixed limits; on request
/// `Contacts.cfg [ContactRange]`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum RangeClass {
    /// Below `Short` (1000 m).
    Short,
    /// Below `Medium` (3000 m).
    Medium,
    /// Farther.
    Long,
}

/// The aspect word of a sound report: where the contact points, not whether the range
/// falls (twoteam/crew_reports_spec_two_team.md 5.4 (D/A)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Aspect {
    /// The boat lies within [`ASPECT_CONE_DEG`] of the contact's bow ("Closing!", 841).
    Closing,
    /// The boat lies within [`ASPECT_CONE_DEG`] of the contact's stern ("Moving away!", 842).
    MovingAway,
    /// Anything else, a contact not moving included ("Constant distance!", 840).
    #[default]
    Constant,
}

/// Half-width of the bow and stern cones of [`Aspect`] (degrees;
/// twoteam/crew_reports_spec_two_team.md 5.4 (A)).
pub const ASPECT_CONE_DEG: f64 = 60.0;

/// The aspect of a contact moving with `velocity` (m/s, horizontal) seen from the boat at
/// `to_boat` from it (m): by the angle between its course and the line to the boat.
pub fn aspect_of(velocity: glam::DVec3, to_boat: glam::DVec3) -> Aspect {
    let (v, d) = (
        glam::DVec2::new(velocity.x, velocity.z),
        glam::DVec2::new(to_boat.x, to_boat.z),
    );
    // Below a hundredth of a knot it points nowhere.
    if v.length() < 0.005 || d.length() < 1e-6 {
        return Aspect::Constant;
    }
    let cos = v.normalize().dot(d.normalize());
    let cone = ASPECT_CONE_DEG.to_radians().cos();
    if cos >= cone {
        Aspect::Closing
    } else if cos <= -cone {
        Aspect::MovingAway
    } else {
        Aspect::Constant
    }
}

/// A sound contact as the HUD reports it: "Sound contact! `<class>` `<speed>` `<closing>`!
/// Bearing NNN! `<range>` range!".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundContactView {
    /// The contact.
    pub target: UnitId,
    /// True bearing from the listener (compass radians).
    pub bearing: f64,
    /// Warship or merchant.
    pub class: ContactClass,
    /// Speed band.
    pub speed: SpeedClass,
    /// The range is falling.
    pub closing: bool,
    /// The aspect word ([`aspect_of`]).
    pub aspect: Aspect,
    /// Range band.
    pub range: RangeClass,
}

/// A unit the player's hydrophone hears this tick, by the acoustic model (the sound
/// station's headphones, `documentation/simulation/sensors-periscopes-acoustic.md`, "Player's hydrophone"):
/// the target lies inside the set's arcs and depth window, in undisturbed water, within
/// the effective range the model gives it. Made again every tick; saved, so a restored
/// game shows what the saved one heard until its next tick.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HydrophoneSignal {
    /// The unit heard.
    pub target: UnitId,
    /// True bearing from the boat (compass radians).
    pub bearing: f64,
    /// Horizontal range (m).
    pub range: f64,
    /// The effective hydrophone range against it now (m; > `range`).
    pub reach: f64,
}

impl Default for HydrophoneSignal {
    /// Nothing heard (a slot to load a saved signal into).
    fn default() -> Self {
        Self {
            target: UnitId(0),
            bearing: 0.0,
            range: 0.0,
            reach: 0.0,
        }
    }
}

impl HydrophoneSignal {
    /// How far inside the effective range the target lies: 1 at the boat, 0 at the
    /// range's edge.
    pub fn margin(&self) -> f64 {
        if self.reach > 0.0 {
            (1.0 - self.range / self.reach).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// What an observer knows of a target from one sensor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// Target position when last detected (exact; bearing-only sensors must not use the
    /// range: see `asw`).
    pub position: DVec3,
    /// Target velocity then (m/s, horizontal).
    pub velocity: DVec3,
    /// When last detected.
    pub at: Tick,
}

/// Per-unit acoustic state (part of `SensorState`).
/// An enemy sonar's look at a player boat in its last detection round: its strength
/// against her and its sensitivity S (twoteam/ai_escorts_spec_two_team.md 2.3–2.5 (A); a
/// strength of 0 when no part of her hull lies in the set's height band, 2.2 (A)).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SonarLook {
    pub(crate) listener: u32,
    pub(crate) target: u32,
    pub(crate) strength: f64,
    pub(crate) s: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AcousticState {
    /// Constants (stock defaults; `AcousticConfig::load` for a data set).
    #[serde(skip)]
    pub config: AcousticConfig,
    #[serde(skip)]
    hydrophones: Vec<Option<AcousticSet>>,
    #[serde(skip)]
    sonars: Vec<Option<AcousticSet>>,
    /// Per unit its hydrophone's and its sonar's sweeping beam (`detect::Beam`; a boat set
    /// up from a save starts its beams at the first sector, answers_round5_detect AI 2.5
    /// (A): saved for a load in step only, `save::restore_in_step`).
    beams: Vec<[crate::sensors::detect::Beam; 2]>,
    /// Per unit: its sonar is pinging. An enemy sonar detects at all times; this drives only
    /// the pings the player hears and the report ([`ping_sounds`] sets it every tick). The
    /// player's own sonar looks only while it is set.
    sonar_active: Vec<bool>,
    silent: Vec<bool>,
    hydro: TrackTable,
    sonar: TrackTable,
    /// Depth-charge explosions (position, tick) that still disturb the water (the extra
    /// `charge_deafening`'s blanket, [`disturbance_time`]).
    disturbances: Vec<(DVec3, Tick)>,
    /// The enemy impairment's ring of detonations, count of empty fire calls and blinding
    /// (`super::impairment`; a save without it loads empty).
    pub impairment: super::impairment::ImpairmentState,
    last_pinged: Vec<Option<Tick>>,
    /// Per unit: its last ping the player heard, or when its pinging started (`None` while
    /// the player hears none of its pings): the next comes [`ping_interval`] later
    /// ([`ping_sounds`]).
    last_ping: Vec<Option<Tick>>,
    /// Per unit: when its pinging stopped for want of any contact of the boat, its
    /// countdown held where it stood (`last_ping` kept; [`ping_sounds`], 2.2 (A?)).
    ping_paused: Vec<Option<Tick>>,
    /// The decoys in the water as targets of the enemy sonars: their tracks and the echo
    /// of each boat every sonar follows (`super::decoy::DecoyEchoes`).
    decoy_echoes: super::decoy::DecoyEchoes,
    /// Each enemy sonar's look at the player boats in its last detection round
    /// ([`SonarLook`]). Saved: the pings heard between rounds come from it, and a sonar's
    /// next round can be seconds away.
    sonar_looks: Vec<SonarLook>,
    /// Last report of (listener, target): description and tick.
    reports: BTreeMap<(u32, u32), (SpeedClass, bool, RangeClass, Tick)>,
    /// Manual pings on (pinger, target).
    pings: BTreeMap<(u32, u32), u32>,
    /// What the player's hydrophone hears this tick ([`HydrophoneSignal`]): the first
    /// player boat's ([`SimState::player`]).
    heard: Vec<HydrophoneSignal>,
    /// What the other player boats' hydrophones hear this tick (multiplayer),
    /// by boat; empty in single play.
    heard_others: Vec<(UnitId, HydrophoneSignal)>,
    /// Per player boat: the last tick the cause of her hydrophone block held
    /// ([`hydrophone_block_cause`]; the block lasts [`BLOCK_LINGER`] past it). Saved: a save
    /// without it loads with none.
    blocks: BTreeMap<u32, Tick>,
}

impl AcousticState {
    pub(super) fn on_spawn(&mut self, class: &UnitClass) {
        let (h, s) = default_sets(class);
        self.hydrophones.push(h);
        self.sonars.push(s);
        self.beams.push(Default::default());
        self.sonar_active.push(false);
        self.silent.push(false);
        self.hydro.push_row();
        self.sonar.push_row();
        self.last_pinged.push(None);
        self.last_ping.push(None);
        self.ping_paused.push(None);
    }

    /// A unit taken out of the scenario: its tracks and the reports and pings that name it
    /// are dropped ([`SensorState::release`]).
    pub(super) fn release(&mut self, id: UnitId) {
        let i = id.index();
        self.hydro.release_row(i);
        self.sonar.release_row(i);
        if let Some(h) = self.hydrophones.get_mut(i) {
            *h = None;
        }
        if let Some(s) = self.sonars.get_mut(i) {
            *s = None;
        }
        self.reports.retain(|&(a, b), _| a != id.0 && b != id.0);
        self.pings.retain(|&(a, b), _| a != id.0 && b != id.0);
        self.blocks.remove(&id.0);
        self.decoy_echoes.drop_listener(id.0, Tick(0), false, 0.0);
    }

    /// Drops the idle hydrophone and sonar tracks of the targets `gone` names, units
    /// released for good ([`super::SensorState::forget_released`]).
    pub(super) fn forget(&mut self, gone: &impl Fn(usize) -> bool) {
        self.hydro.forget(gone);
        self.sonar.forget(gone);
    }

    /// Replaces a unit's hydrophone and sonar (e.g. the dated sets of its `.sns`).
    pub fn set_sets(
        &mut self,
        id: UnitId,
        hydrophone: Option<AcousticSet>,
        sonar: Option<AcousticSet>,
    ) {
        if let Some(h) = self.hydrophones.get_mut(id.index()) {
            *h = hydrophone;
            self.sonars[id.index()] = sonar;
        }
    }

    /// Puts every hydrophone and sonar beam back at its first sector, as on a boat set up
    /// from a save (answers_round5_detect AI 2.5 (A); [`crate::SimState::apply_load_resets`]).
    pub(crate) fn reset_beams(&mut self) {
        self.beams.fill(Default::default());
    }

    /// The player at the hydrophone orders its beam onto relative bearing `bearing`
    /// (radians clockwise from the bow; the sweep stops), or hands it back to the sound
    /// man's sweep (`None`): it turns there the shorter way by the true angle, through a
    /// dead arc, at three times the sweep's rate and rests (answers_round7_weapons_detect
    /// r5detect AI 2.5 (A); the sound man's own orders never rest it).
    pub fn aim_hydrophone(&mut self, id: UnitId, bearing: Option<f64>) {
        if let Some(b) = self.beams.get_mut(id.index()) {
            b[0].aim(bearing);
        }
    }

    /// Where a unit's hydrophone beam points now (radians clockwise from the bow; `None`
    /// for a set without a sweep).
    pub fn hydrophone_beam(&self, id: UnitId) -> Option<f64> {
        let set = self.hydrophone(id).filter(|s| s.beam > 0.0)?;
        self.beams.get(id.index())?[0].bearing(&model::sweep_sectors(set))
    }

    /// Turns unit `o`'s beams one tick (`turning`: hydrophone, sonar) and returns them.
    pub(super) fn turn_beams(
        &mut self,
        o: usize,
        turning: [bool; 2],
    ) -> [crate::sensors::detect::Beam; 2] {
        let sets = [
            self.hydrophones.get(o).cloned().flatten(),
            self.sonars.get(o).cloned().flatten(),
        ];
        let Some(beams) = self.beams.get_mut(o) else {
            return Default::default();
        };
        for (k, set) in sets.iter().enumerate() {
            if let Some(set) = set.as_ref().filter(|s| s.beam > 0.0) {
                beams[k].turn(
                    set.sweep_period,
                    &model::sweep_sectors(set),
                    crate::time::DT,
                    turning[k],
                );
            }
        }
        *beams
    }

    /// A unit's hydrophone set.
    pub fn hydrophone(&self, id: UnitId) -> Option<&AcousticSet> {
        self.hydrophones.get(id.index())?.as_ref()
    }

    /// A unit's sonar set.
    pub fn sonar_set(&self, id: UnitId) -> Option<&AcousticSet> {
        self.sonars.get(id.index())?.as_ref()
    }

    /// Sets whether a unit's sonar pings: the player's own sonar looks only while it is on;
    /// an enemy's is set every tick by the pinging rule ([`ping_sounds`]).
    pub fn set_sonar_active(&mut self, id: UnitId, on: bool) {
        if let Some(a) = self.sonar_active.get_mut(id.index()) {
            *a = on;
        }
    }

    /// True while the unit's sonar is pinging (an enemy's: pinging a player boat it holds a
    /// contact of, [`ping_sounds`]).
    pub fn sonar_active(&self, id: UnitId) -> bool {
        self.sonar_active.get(id.index()).copied().unwrap_or(false)
    }

    /// True while the unit is rigged for silent running.
    pub fn silent_running(&self, id: UnitId) -> bool {
        self.silent.get(id.index()).copied().unwrap_or(false)
    }

    /// `listener`'s sonar's look at `target` in its last detection round: its strength and the
    /// set's sensitivity S (only player boats are looked at; `crate::inspect`, read only).
    pub(crate) fn sonar_look(&self, listener: UnitId, target: UnitId) -> Option<(f64, f64)> {
        self.sonar_looks
            .iter()
            .find(|k| k.listener == listener.0 && k.target == target.0)
            .map(|k| (k.strength, k.s))
    }

    /// The last hydrophone fix of `target` held by `observer` (bearing-only sensor).
    pub fn hydrophone_fix(&self, observer: UnitId, target: UnitId) -> Option<Fix> {
        fix(&self.hydro, observer, target)
    }

    /// The last sonar fix of `target` held by `observer`: while it follows one of her
    /// decoys' echoes (`super::decoy`), that decoy's.
    pub fn sonar_fix(&self, observer: UnitId, target: UnitId) -> Option<Fix> {
        self.decoy_echoes
            .fix(observer, target)
            .or_else(|| fix(&self.sonar, observer, target))
    }

    /// The decoy of boat `target` whose echo `observer`'s sonar follows in place of hers
    /// (`super::decoy`; `None`: her own echo, or none).
    pub fn sonar_follows_decoy(&self, observer: UnitId, target: UnitId) -> Option<u32> {
        self.decoy_echoes.followed(observer, target)
    }

    /// Seconds until `observer` holds `target` on its hydrophone or sonar (see
    /// `SensorState::time_to_detect`).
    pub fn time_to_detect(&self, observer: UnitId, target: UnitId) -> Option<f64> {
        [&self.hydro, &self.sonar]
            .into_iter()
            .filter_map(|t| t.get(observer.index(), target.index())?.time_to_hold())
            .min_by(f64::total_cmp)
    }

    /// The units the player's hydrophone hears this tick, by the acoustic model (held or
    /// not yet held); empty when it hears nothing (deaf, out of its depth, disturbed).
    pub fn heard(&self) -> &[HydrophoneSignal] {
        &self.heard
    }

    /// [`AcousticState::heard`] of player boat `boat`: the first player boat's
    /// (`first`, [`SimState::player`]) or another's (multiplayer).
    pub fn heard_by(&self, boat: UnitId, first: Option<UnitId>) -> Vec<HydrophoneSignal> {
        if Some(boat) == first {
            return self.heard.clone();
        }
        self.heard_others
            .iter()
            .filter(|(b, _)| *b == boat)
            .map(|(_, s)| *s)
            .collect()
    }

    /// The targets `observer`'s hydrophone or sonar holds, each with its last catch (for
    /// the 3 s grace, `sensors::grace`).
    pub(crate) fn held_catches(&self, observer: UnitId) -> Vec<(UnitId, Tick)> {
        let o = observer.index();
        [&self.hydro, &self.sonar]
            .into_iter()
            .filter_map(|t| t.row(o))
            .flat_map(|row| row.iter())
            .filter(|(_, k)| k.held)
            .map(|(j, k)| (UnitId(j as u32), k.last_seen))
            .collect()
    }

    /// Drops `observer`'s hydrophone and sonar contact on `target` when its last catch came
    /// before `tick` (another sensor had the boat in this round; `sensors::grace`).
    pub(crate) fn drop_older(&mut self, observer: UnitId, target: UnitId, tick: Tick) {
        let (o, t) = (observer.index(), target.index());
        for table in [&mut self.hydro, &mut self.sonar] {
            if table
                .get(o, t)
                .is_some_and(|k| k.held && k.last_seen < tick)
            {
                let k = table.track_mut(o, t);
                k.held = false;
                k.lost_at = Some(tick);
            }
        }
    }

    /// The hydrophone's and the sonar's track tables (`super::terrain_mask`).
    pub(super) fn tables(&self) -> [&TrackTable; 2] {
        [&self.hydro, &self.sonar]
    }

    /// [`AcousticState::tables`] for writing.
    pub(super) fn tables_mut(&mut self) -> [&mut TrackTable; 2] {
        [&mut self.hydro, &mut self.sonar]
    }

    /// True if `observer` hears `target` on its hydrophone (contact held).
    pub fn hears(&self, observer: UnitId, target: UnitId) -> bool {
        self.hydrophone_fix(observer, target).is_some()
    }

    /// Records a depth-charge explosion that disturbs the water (the extra
    /// `charge_deafening`'s blanket, [`disturbance_time`]).
    pub fn add_disturbance(&mut self, position: DVec3, tick: Tick) {
        self.disturbances.push((position, tick));
    }

    /// `p` lies in disturbed water at `tick` (disturbances last `time` seconds; none at all
    /// when `time` is 0, [`disturbance_time`]).
    fn disturbed(&self, p: DVec3, tick: Tick, time: f64) -> bool {
        time > 0.0
            && self.disturbances.iter().any(|(d, t)| {
                (tick.0.saturating_sub(t.0)) as f64 * DT <= time
                    && horizontal_hypot(*d - p) <= DISTURBANCE_RADIUS
            })
    }
}

/// How long a depth-charge explosion deafens hydrophone and sonar within
/// [`DISTURBANCE_RADIUS`] (s): only with the extra `charge_deafening`, for the data set's
/// time (`Tuning::disturbance_time`: OAE's tuning file) or else the tunable
/// `sensors.charge_deafening_time` (60 s); without the extra 0, no blanket in any set (OAE's
/// charges act through the impairment totals instead, `super::impairment`).
pub fn disturbance_time(state: &SimState) -> f64 {
    if !state.fidelity.on(Switch::ChargeDeafening) {
        return 0.0;
    }
    let tuned = state.tuning.disturbance_time;
    if tuned > 0.0 {
        tuned
    } else {
        state.tunables.get(Tunable::ChargeDeafeningTime)
    }
}

/// The navigator's sounded depth under unit `unit`'s keel (m; `None` without a sea floor
/// under her): the true depth × (1 ± [`SOUNDING_ERROR`]), drawn per sounding by the
/// scenario seed, the tick and the unit.
pub fn sounded_depth(state: &SimState, unit: UnitId) -> Option<f64> {
    let depth = crate::seabed::depth_under_keel(state, unit)?;
    Some(sounding_report(state.seed, state.tick, unit, depth))
}

/// The sounded depth of [`sounded_depth`] for a true `depth` (m).
pub fn sounding_report(seed: u64, tick: Tick, unit: UnitId, depth: f64) -> f64 {
    let roll = crate::rng::unit_random(
        seed,
        tick,
        unit,
        crate::rng::Stream::PingRange.salt() ^ SOUNDING_SALT,
    );
    depth.max(0.0) * (1.0 + SOUNDING_ERROR * (2.0 * roll - 1.0))
}

fn fix(table: &TrackTable, observer: UnitId, target: UnitId) -> Option<Fix> {
    let t = table.get(observer.index(), target.index())?;
    t.held.then_some(Fix {
        position: t.last_position,
        velocity: t.last_velocity,
        at: t.last_seen,
    })
}

/// Applies the acoustic commands (silent running, a manual sonar ping).
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    match order.command {
        Command::SilentRunning(on) => {
            if let Some(s) = state.sensors.acoustic.silent.get_mut(order.unit.index()) {
                *s = on;
            }
        }
        Command::SonarPing { bearing } => manual_ping(state, order.unit, bearing, events),
        // The sounding itself betrays nothing; its report is `sounded_depth`.
        Command::EchoSounding if state.fidelity.on(Switch::PingBetrayal) => {
            let heard = echo_sounder_heard(state, order.unit);
            betray_ping(state, order.unit, heard);
        }
        _ => {}
    }
}

/// One ping along `bearing`: an echo from every target in the beam and range, its range
/// within ± [`PING_RANGE_ERROR`]. Enemy hydrophones hear nothing of it; with the extra
/// `ping_betrayal` every unit with a hydrophone in hearing range detects the sender at once.
fn manual_ping(state: &mut SimState, pinger: UnitId, bearing: f64, events: &mut Vec<SimEvent>) {
    let i = pinger.index();
    let Some(set) = state.sensors.acoustic.sonars.get(i).cloned().flatten() else {
        return;
    };
    let tick = state.tick;
    let body = state.bodies[i];
    let dims = state.damage.hull(pinger);
    let keel = keel_depth(&body, dims.as_ref());
    if !state.units[i].alive || !listening(&set, keel) {
        return;
    }
    let cfg = state.sensors.acoustic.config.clone();
    let env = state.sensors.environment;
    let health = state.damage.system_health(pinger, BoatSystem::Sonar)
        * crate::crew::efficiency(state, pinger, crate::crew::System::Hydrophone);
    for t in state.live_ids().map(|id| id.index()) {
        if t == i
            || !state.units[t].alive
            || matches!(state.units[t].kind, UnitKind::Torpedo | UnitKind::Aircraft)
        {
            continue;
        }
        let tb = state.bodies[t];
        let Some(td) = state.damage.hull(UnitId(t as u32)) else {
            continue;
        };
        let tk = keel_depth(&tb, Some(&td));
        let g = geometry(&body, keel, &tb, tk);
        let in_beam = set.beam <= 0.0 || angle_diff(g.bearing, bearing).abs() <= set.beam / 2.0;
        // An echo comes back wherever the sonar's rule gives a chance at all.
        let rule = if state.units[i].player {
            Rule::Crew {
                realistic: state.realism.realistic_sensors,
            }
        } else {
            Rule::Ai
        };
        let heard = Heard {
            distance: g.range,
            noise: 1.0,
            area: echo_area(
                &td,
                tb.heading,
                g.bearing,
                band_part(&set, tk, tb.position.y + td.height),
            ),
            own_speed: body.speed,
            own_share: super::sight::speed_share(state, UnitId(i as u32), body.speed),
            revs: 0.0,
            target_height: td.height,
            waves: detect::wave_figure_of(env.sea_state),
            wave_height: detect::wave_figure_of(env.sea_state),
            health,
        };
        if in_beam
            && covers(&set, &g, tk, tb.position.y + td.height)
            && acoustic_rate(&cfg.sonar, &set, rule, &heard) > 0.0
        {
            let target = UnitId(t as u32);
            // The pings on each target are still counted (and saved); the error does not
            // shrink with them.
            *state
                .sensors
                .acoustic
                .pings
                .entry((pinger.0, target.0))
                .or_insert(0) += 1;
            let err = PING_RANGE_ERROR;
            let roll = crate::rng::unit_random(
                state.seed,
                tick,
                target,
                crate::rng::Stream::PingRange.salt() + u64::from(pinger.0),
            );
            events.push(SimEvent {
                tick,
                kind: SimEventKind::SonarEcho {
                    observer: pinger,
                    target,
                    bearing: g.bearing,
                    range: g.range * (1.0 + err * (2.0 * roll - 1.0)),
                },
            });
        }
    }
    if state.fidelity.on(Switch::PingBetrayal) {
        let reach = state.tunables.get(Tunable::PingBetrayalReach);
        betray_ping(state, pinger, set.max_range * reach);
    }
}

/// How far the echo sounder's ping is heard with the extra `ping_betrayal` (m): as the
/// boat's own sonar's ping, else as the AI sonar's (*guess*: no set in any data set
/// describes the echo sounder).
fn echo_sounder_heard(state: &SimState, unit: UnitId) -> f64 {
    let range = state
        .sensors
        .acoustic
        .sonar_set(unit)
        .map_or_else(|| AcousticSet::ai_sonar().max_range, |s| s.max_range);
    range * state.tunables.get(Tunable::PingBetrayalReach)
}

/// A ping betrays its sender to every hydrophone within `heard` metres (the extra
/// `ping_betrayal` only).
fn betray_ping(state: &mut SimState, pinger: UnitId, heard: f64) {
    let i = pinger.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let body = state.bodies[i];
    for o in state.live_ids().map(|id| id.index()) {
        if o == i || !state.units[o].alive {
            continue;
        }
        let ob = state.bodies[o];
        if horizontal_hypot(ob.position - body.position) > heard
            || state.sensors.acoustic.hydrophones[o].is_none()
        {
            continue;
        }
        let track = state.sensors.acoustic.hydro.track_mut(o, i);
        track.progress = 1.0;
        track.last_position = body.position;
        track.last_velocity = body.forward() * body.speed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn louder_targets_are_heard_faster() {
        // twoteam/ai_escorts_spec_two_team.md 2.4, 2.5 (A): the enemy's rule, stock keys.
        let cfg = AcousticConfig::default();
        let set = AcousticSet::ai_hydrophone();
        let slow = radiated_noise(&cfg, 6.0 * KNOT, true, 50.0, false);
        let fast = radiated_noise(&cfg, 12.0 * KNOT, true, 50.0, false);
        let heard = |noise, own_speed| Heard {
            distance: 500.0,
            noise,
            area: 0.0,
            own_speed,
            health: 1.0,
            ..Heard::default()
        };
        let r = |n| acoustic_rate(&cfg.hydrophone, &set, Rule::Ai, &heard(n, 0.0));
        assert!(
            r(fast) > r(slow) && r(slow) > 0.0,
            "{} {}",
            r(fast),
            r(slow)
        );
        // Own speed deafens: at the speed factor the strength halves.
        let moving = acoustic_rate(&cfg.hydrophone, &set, Rule::Ai, &heard(fast, 15.0 * KNOT));
        assert!(moving < r(fast));
    }

    #[test]
    fn the_crews_sonar_has_no_threshold() {
        // twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A).
        let cfg = AcousticConfig::default();
        let set = AcousticSet::boat_sonar();
        let heard = |distance| Heard {
            distance,
            noise: 1.0,
            area: 355.0,
            own_speed: 0.0,
            health: 1.0,
            ..Heard::default()
        };
        let crew = Rule::Crew { realistic: true };
        let near = acoustic_rate(&cfg.sonar, &set, crew, &heard(500.0));
        let far = acoustic_rate(&cfg.sonar, &set, crew, &heard(3500.0));
        assert!(near > far && far > 0.0, "{near} {far}");
        assert_eq!(acoustic_rate(&cfg.sonar, &set, crew, &heard(4001.0)), 0.0);
    }

    #[test]
    fn only_the_hull_inside_the_band_is_heard() {
        // twoteam/ai_escorts_spec_two_team.md 2.2 (A): the band's heights are above the sea;
        // the stock enemy sets have −300 to −10 m (`AI_Sonar`, data), the packs' general
        // `AI_Hydrophone` −300 to 0 m. A VIIC-sized hull: keel 4.8 m below her reference
        // point, her tower's top 9.5 m above the keel.
        let sonar = AcousticSet::ai_sonar();
        assert_eq!(sonar.target_heights, (-300.0, -10.0));
        let packs = AcousticSet {
            target_heights: (-300.0, 0.0),
            ..AcousticSet::ai_hydrophone()
        };
        let tall = 9.5;
        let part = |set: &AcousticSet, keel: f64| band_part(set, keel, tall - keel);
        // Surfaced (keel 4.8 m): nothing for the stock sets, the whole hull below the
        // waterline for the packs' general hydrophone.
        assert_eq!(part(&sonar, 4.8), 0.0);
        assert!((part(&packs, 4.8) - 4.8).abs() < 1e-9);
        // At periscope depth (keel about 12 m) only the lowest metres.
        assert!((part(&sonar, 12.0) - 2.0).abs() < 1e-9);
        // At 30 m the whole hull.
        assert!((part(&sonar, 30.0) - tall).abs() < 1e-9);
        // And the enemy's strength follows: none surfaced, weak at periscope depth.
        let cfg = AcousticConfig::default();
        let dims = HullProfile {
            length: 67.1,
            beam: 6.2,
            draft: 4.8,
            height: tall - 4.8,
            displacement: 761.0,
        };
        let strength = |keel: f64| {
            let area = echo_area(&dims, 0.0, std::f64::consts::FRAC_PI_2, part(&sonar, keel));
            let h = Heard {
                distance: 1000.0,
                noise: 1.0,
                area,
                health: 1.0,
                ..Heard::default()
            };
            ai_acoustic_strength(&cfg.sonar, &sonar, &h)
        };
        let ((surfaced, s), (periscope, _), (deep, _)) =
            (strength(4.8), strength(12.0), strength(30.0));
        assert!(surfaced <= s, "{surfaced} {s}");
        assert!(periscope < deep && deep > s, "{periscope} {deep} {s}");
    }

    #[test]
    fn heard_pings_follow_range_and_catch() {
        // twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the player hears" (A).
        assert!((ping_interval(2000.0, true) - 3.7).abs() < 1e-9);
        assert!((ping_interval(2000.0, false) - 5.7).abs() < 1e-9);
        assert!((ping_loudness(0.0, 4000.0, true, 0.5) - 100.0).abs() < 1e-9);
        assert!((ping_loudness(4000.0, 4000.0, true, 0.5) - 79.0).abs() < 1e-9);
        let uncaught = ping_loudness(2000.0, 4000.0, false, 0.0);
        assert!((uncaught - 89.5 * 0.88).abs() < 1e-9);
    }

    #[test]
    fn boat_noise_follows_the_data_sensitivity() {
        // Worked by hand: two screws at full revolutions on the motors. Stock `Sensitivity`
        // 0.03: 0.03 ÷ 0.0741 ÷ 2 = 0.202429 + 1.3 × 0.03 = 0.039; the packs' 0.04:
        // 0.269906 + 0.052.
        let stock = boat_noise(0.03, 1.0, 1.0e5, 1.0e5, 2, false);
        assert!((stock - (0.202_429 + 0.039)).abs() < 1e-6, "{stock}");
        let packs = boat_noise(0.04, 1.0, 1.0e5, 1.0e5, 2, false);
        assert!((packs - (0.269_906 + 0.052)).abs() < 1e-6, "{packs}");
        // The reference is the motor power × 2.47 in stock, × 1.85 in the packs.
        assert!((BOAT_NOISE_REFERENCE_FACTOR / 0.03 - 2.47).abs() < 1e-9);
        assert!((BOAT_NOISE_REFERENCE_FACTOR / 0.04 - 1.8525).abs() < 1e-9);
        // The diesels at half revolutions, 2.5 × the motors' power: 0.125 × 2.5 × 0.404858
        // ÷ 2 = 0.063259.
        let diesels = boat_noise(0.03, 0.5, 2.5e5, 1.0e5, 2, false) - 0.039;
        assert!((diesels - 0.063_259).abs() < 1e-6, "{diesels}");
        // Silent running removes only the constant term.
        for share in [0.0, 0.3, 1.0] {
            let loud = boat_noise(0.03, share, 1.0e5, 1.0e5, 2, false);
            let quiet = boat_noise(0.03, share, 1.0e5, 1.0e5, 2, true);
            assert!((loud - quiet - 0.039).abs() < 1e-12, "{share}");
        }
        assert_eq!(boat_noise(0.03, 0.0, 1.0e5, 1.0e5, 2, true), 0.0);
        // One screw counts twice as loud as two; no screw figure counts one.
        let one = boat_noise(0.03, 1.0, 1.0e5, 1.0e5, 1, true);
        let none = boat_noise(0.03, 1.0, 1.0e5, 1.0e5, 0, true);
        assert!((one - 2.0 * 0.202_429).abs() < 1e-6 && one == none);
        // The data set's configuration carries the sensitivity (stock by default).
        let cfg = AcousticConfig::default();
        assert_eq!(cfg.boat_noise(1.0, 1.0e5, 1.0e5, 2, false), stock);
    }

    #[test]
    fn charge_deafening_only_with_the_extra() {
        let mut state = SimState::new(1);
        assert_eq!(disturbance_time(&state), 0.0, "stock and GWX: none");
        state.fidelity.set(Switch::ChargeDeafening, true);
        assert_eq!(disturbance_time(&state), DISTURBANCE_TIME);
        state.tuning.disturbance_time = 45.0;
        assert_eq!(
            disturbance_time(&state),
            45.0,
            "the data set's own time wins"
        );
        // Without the extra no set has the blanket, OAE's tuned time or not.
        state.fidelity.set(Switch::ChargeDeafening, false);
        assert_eq!(disturbance_time(&state), 0.0);
        // No time: nothing is disturbed, even right at the burst.
        let mut acoustic = AcousticState::default();
        acoustic.add_disturbance(DVec3::ZERO, Tick(10));
        assert_eq!(
            acoustic.impairment,
            Default::default(),
            "no ring without the data"
        );
        assert!(!acoustic.disturbed(DVec3::ZERO, Tick(10), 0.0));
        assert!(acoustic.disturbed(DVec3::new(300.0, 0.0, 0.0), Tick(20), 60.0));
        assert!(!acoustic.disturbed(DVec3::new(500.0, 0.0, 0.0), Tick(20), 60.0));
    }

    #[test]
    fn sounded_depth_lies_within_five_percent() {
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for k in 0..400 {
            let r = sounding_report(9, Tick(k), UnitId(1), 100.0);
            assert!((95.0..=105.0).contains(&r), "{r}");
            assert_eq!(r, sounding_report(9, Tick(k), UnitId(1), 100.0));
            low = low.min(r);
            high = high.max(r);
        }
        assert!(low < 96.0 && high > 104.0, "{low} {high}");
        assert_eq!(sounding_report(9, Tick(3), UnitId(1), -2.0), 0.0);
    }

    #[test]
    fn first_report_classes_are_fixed() {
        let cfg = AcousticConfig::default();
        assert_eq!(cfg.range_class(999.0), RangeClass::Short);
        assert_eq!(cfg.range_class(2999.0), RangeClass::Medium);
        assert_eq!(cfg.range_class(5000.0), RangeClass::Long);
        assert_eq!(
            cfg.speed_class(ContactClass::Merchant, 7.0 * KNOT),
            SpeedClass::Slow
        );
        assert_eq!(
            cfg.speed_class(ContactClass::Warship, 15.0 * KNOT),
            SpeedClass::Medium
        );
        assert_eq!(
            cfg.speed_class(ContactClass::Merchant, 15.0 * KNOT),
            SpeedClass::Fast
        );
    }
}
