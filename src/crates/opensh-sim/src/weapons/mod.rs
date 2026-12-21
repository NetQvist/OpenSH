//! Torpedo tubes, torpedo runs and hits (owner: weapons). Model and open values:
//! `documentation/simulation/weapons/README.md`, section "Weapons".
//!
//! - [`load`]: torpedo classes (`amun_Torpedo` family in the torpedo library `.sim`) and
//!   submarine torpedo fits (tubes, default load, reload times, launch depth) from the data.
//! - [`run`]: the motion of a running torpedo and the hull hit test (pure functions).
//! - [`pattern`]: run programmes after the gyro turn: FaT ladder, LuT zig-zag, acoustic
//!   homing (pure functions).
//! - [`reliability`]: pistols, duds, prematures, depth errors and circular runners by date;
//!   steam or electric drive (pure functions).
//! - [`wake`]: which running torpedoes a ship's lookouts see close by, and the turn
//!   that combs the track (for the AI).
//! - This module: the weapons table ([`WeaponsState`]), fire orders and the per-tick update.
//!
//! Submarine fits are registered by class name ([`WeaponsState::register_fit`]) before the
//! boat is spawned; [`WeaponsState::on_spawn`] then loads its tubes; [`dated`] refits the AI
//! boats whose `CfgDate` lies in another year. Torpedo classes are
//! added to [`SimState::classes`] lazily, at the first shot of each type.

pub mod dated;
mod flight;
mod launch;
mod launcher;
pub mod load;
pub mod pattern;
pub mod reliability;
pub mod run;
mod save;
pub mod stores;
mod transfer;
pub mod wake;

use std::collections::HashMap;

use opensh_core::angle::heading_vector;
use opensh_vfs::Vfs;

use crate::command::{Command, Order};
use crate::data::DataError;
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassId, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND};

pub use load::{
    SalvoPreset, StoreSlots, SubmarineFit, load_submarine_fit, load_submarine_fit_of,
    load_torpedo_classes,
};
pub use pattern::{Program, Steering};
pub use reliability::{Faults, Pistol, Propulsion, Reliability, TorpedoFamily, TypeGroup};
pub use run::{ACCELERATION, GYRO_TURN_AFTER, Hull, PATTERN_TURN_RADIUS, TorpedoRun};
pub use stores::{
    DECK_WORK_ENEMY_RANGE, RestowView, Store, StorePlace, TransferView, WeaponsCommand,
    move_torpedo, set_auto_loading,
};

pub use crate::physics::KNOT;

pub use flight::*;
pub use launch::*;
pub use transfer::*;

/// Shallowest running depth in metres: any setting from 1 m is run, one under 1 m runs at 1 m
/// (`documentation/simulation/weapons/firing-and-runs.md`; the manual's "minimum running depth is 3
/// m" is not the run's; A? whether the fire control refuses shallow settings).
pub const MIN_RUNNING_DEPTH: f64 = 1.0;
/// Deepest depth setting in metres (manual: the TDC depth dial reads 0-25 m; *data*
/// `Menu/cfg/Dials.cfg` `Torp_Depth` `RealVal=0,25` in every set).
pub const MAX_RUNNING_DEPTH: f64 = 25.0;
/// HISTORICAL: run distance in metres before the pistol is armed: 150 m, the arming
/// impeller issued to U-boats (`notes/history/torpedoes.md`; the data and the manual give
/// no figure). To be measured in the original.
pub const ARMING_DISTANCE: f64 = 150.0;
/// Radius of the gyro turn in metres, the same for every torpedo type, with no data key
/// (about 95 m; a 74–75° gyro angle within about 3 s at 30 kn would give a radius of at
/// most about 35 m, so the value is tuned).
pub const TURN_RADIUS: f64 = 95.0;
/// GUESS: depth of the tubes below the boat's reference point in metres (no historical
/// figure found).
pub const TUBE_DEPTH: f64 = 3.0;

/// DATA: seconds a tube's outer door takes to open or close: the door clips of every
/// playable boat's model in the three sets run 5 s (the shutter in the hull turns from 0
/// to 3 s, the tube's cap from 2.67 to 5 s; `notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors").
/// Closing plays the clip backwards in the same time (*our choice*; the data has no
/// closing clip).
pub const DOOR_SECONDS: f64 = 5.0;
/// The eject time when the data sets none (s): the torpedo slides out of the tube over the
/// boat's `eject_time` (`wpn_SubTorpedoSys`; 1.2 s in stock, 1.2 or 1.271 in the mods,
/// `notes/formats/sim/README.md`), starts its run at the end of it, and the outer door then
/// closes (`documentation/open-values/constants.md`; 1.2 s when not set).
pub const EJECT_SECONDS: f64 = 1.2;
/// A torpedo's length (m) when its class has no model to measure ([`TorpedoParams::length`]):
/// the 7.2 m of the drawn placeholder (`opensh_present::shape::TORPEDO_HALF`), *our choice*.
/// A torpedo starts inside its tube with its nose at the muzzle and slides out over the eject
/// time by its own length ([`launch::fire`]).
pub const TORPEDO_LENGTH: f64 = 7.2;
/// The shortest eject time (s; `documentation/open-values/weapons.md`).
pub const EJECT_MIN_SECONDS: f64 = 0.5;

/// Motion sub-steps per tick for running torpedoes (a fixed count).
pub const SUBSTEPS: u32 = 4;

/// How a torpedo class steers after its straight run (from the controller class).
#[derive(Debug, Clone, PartialEq)]
pub enum Guidance {
    /// `amun_Torpedo`: straight runner (gyro and depth keeper).
    Straight,
    /// `amun_FaTorpedo`: ladder pattern with selectable leg lengths in metres.
    Pattern {
        /// `Ladder[].leg_length`.
        legs: Vec<f64>,
    },
    /// `amun_LuTorpedo`: programmable pattern after `straight_run` metres (Likely).
    Programmed {
        /// `straight_run`.
        straight_run: f64,
    },
    /// `amun_AcousticTorpedo`: homing after `straight_run` metres (Likely).
    Acoustic {
        /// `straight_run`.
        straight_run: f64,
    },
}

/// The guidance family of a torpedo class without its parameters (for the instruments).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GuidanceKind {
    /// Straight runner.
    #[default]
    Straight,
    /// FaT ladder pattern.
    Fat,
    /// LuT programmable pattern.
    Lut,
    /// Acoustic homing.
    Acoustic,
}

impl Guidance {
    /// The family.
    pub fn kind(&self) -> GuidanceKind {
        match self {
            Guidance::Straight => GuidanceKind::Straight,
            Guidance::Pattern { .. } => GuidanceKind::Fat,
            Guidance::Programmed { .. } => GuidanceKind::Lut,
            Guidance::Acoustic { .. } => GuidanceKind::Acoustic,
        }
    }

    /// The leg lengths the pattern dial offers (metres): the FaT data legs; empty for other
    /// families (a LuT leg is set freely, default [`DEFAULT_LEG`]).
    pub fn leg_options(&self) -> Vec<f64> {
        match self {
            Guidance::Pattern { legs } => legs.clone(),
            _ => Vec::new(),
        }
    }
}

/// Torpedo class parameters (from `amun_Torpedo` and its wrappers). SI units.
///
/// The guidance family picks the run programme ([`program`], [`pattern`]).
#[derive(Debug, Clone, PartialEq)]
pub struct TorpedoParams {
    /// (speed m/s, range m) per speed setting (data: knots and metres).
    pub speeds: Vec<(f64, f64)>,
    /// `type`: the torpedo type index of `[TORPEDO_TYPEn]` and the boat loadouts.
    pub type_index: i32,
    /// Guidance family.
    pub guidance: Guidance,
    /// `depth`: default running depth in metres (Likely; 4 in every set).
    pub default_depth: f64,
    /// `max_dive_angle` in radians: steepest pitch while changing depth (Likely).
    pub max_dive_angle: f64,
    /// `max_turn_angle` in radians (*data*; GWX 90°). Read but not used for the run: the dated
    /// limit replaces it ([`Self::gyro_limit_on`]).
    pub max_gyro_angle: f64,
    /// `Detonating.impulse`: warhead strength in data units (passed on in `Explosion`).
    pub impulse: f64,
    /// Turn radius in metres ([`TURN_RADIUS`];
    /// `documentation/simulation/escorts/attack-and-charges.md`).
    pub turn_radius: f64,
    /// Arming distance in metres ([`ARMING_DISTANCE`], historical).
    pub arming_distance: f64,
    /// Drive (from the designation: `G7a` steam, `G7e` electric); decides the wake.
    pub propulsion: Propulsion,
    /// The white strip the torpedo leaves on the surface, from its model's `ShipWake`
    /// controller (`notes/content/units/weapon-models.md`): only the steam models have one.
    /// `None` = none (the electric types: only their bubble stream shows).
    pub surface_wake: Option<SurfaceWake>,
    /// The torpedo's length (m): its model's bounding box along its axis
    /// (`load_torpedo_classes`); [`TORPEDO_LENGTH`] when no model is found.
    pub length: f64,
}

/// A torpedo's surface wake strip from the data (`ShipWake` of its library model; the
/// data's lengths and speeds in units of `opensh_core::units::WAKE_DATA_UNIT`, here
/// metres and metres a second).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceWake {
    /// Half width at its start (m; `StartParameters.RightVertex.StartPosition[0]`).
    pub half_width: f64,
    /// Seconds the strip lasts (`TotalWakeTime`).
    pub time: f64,
    /// Speeds (m/s) of no and of full opacity (`GlobalTransparency`), if given.
    pub opacity: Option<[f64; 2]>,
    /// The running depths (m) at which it is laid (`Height.MinHeight` … `MaxHeight`, read
    /// as the depth of the strip's node), if given.
    pub depths: Option<[f64; 2]>,
}

impl Default for TorpedoParams {
    fn default() -> Self {
        Self {
            speeds: Vec::new(),
            type_index: 0,
            guidance: Guidance::Straight,
            default_depth: crate::tdc::DEFAULT_DEPTH,
            max_dive_angle: 20f64.to_radians(),
            max_gyro_angle: 135f64.to_radians(),
            impulse: 0.0,
            turn_radius: TURN_RADIUS,
            arming_distance: ARMING_DISTANCE,
            propulsion: Propulsion::Steam,
            surface_wake: None,
            length: TORPEDO_LENGTH,
        }
    }
}

impl TorpedoParams {
    /// (speed, range) of a speed setting; out-of-range settings use the last one.
    pub fn setting(&self, index: u8) -> Option<(f64, f64)> {
        let i = (index as usize).min(self.speeds.len().checked_sub(1)?);
        Some(self.speeds[i])
    }

    /// The torpedo's type family by its data `type` ([`TorpedoFamily::of_type`]).
    pub fn family(&self) -> TorpedoFamily {
        TorpedoFamily::of_type(self.type_index)
    }

    /// The arming distance (m) of this torpedo loaded into its tube on `date` (`YYYYMMDD`,
    /// 0 = no date), by its data `type`
    /// (`documentation/simulation/weapons/pistols-and-sightings.md`; fixed in the original, no data
    /// key): the `T_I` family 250 m before 1 July 1943 and 150 m from then
    /// ([`reliability::IMPROVED_FROM`], the date of its rating), `T_II` 250, the `T_III` family,
    /// `T_XI` and `T_VII` 150, `T_IV` 400, `T_V` 300. A type no set uses, and the `T_I` family
    /// without a date, keep [`Self::arming_distance`].
    pub fn arming_on(&self, date: u32) -> f64 {
        match self.type_index {
            0 | 1 | 7 if date == 0 => self.arming_distance,
            0 | 1 | 7 if date < reliability::IMPROVED_FROM => 250.0,
            0 | 1 | 7 => 150.0,
            2 => 250.0,
            3 | 4 | 8 | 9 | 10 => 150.0,
            5 => 400.0,
            6 => 300.0,
            _ => self.arming_distance,
        }
    }

    /// The largest gyro angle (rad) of this torpedo loaded on `date` (`YYYYMMDD`, 0 = no
    /// date): the limit of the date, [`GYRO_LIMIT_EARLY`] before [`GYRO_LIMIT_FROM`] and
    /// [`GYRO_LIMIT_LATE`] from then, for every type in every set. It replaces the
    /// torpedo's own `max_turn_angle` (`documentation/simulation/weapons/pistols-and-sightings.md`;
    /// GWX's 90° has no effect on the run; A? whether any dial reads the key). Without a
    /// date the later limit (*ours*: no date to go by).
    pub fn gyro_limit_on(&self, date: u32) -> f64 {
        let dated = if date != 0 && date < GYRO_LIMIT_FROM {
            GYRO_LIMIT_EARLY
        } else {
            GYRO_LIMIT_LATE
        };
        dated.to_radians()
    }
}

/// The gyro limit moves from [`GYRO_LIMIT_EARLY`] to [`GYRO_LIMIT_LATE`] on this date
/// (about May 1941; 1 May 1941).
pub const GYRO_LIMIT_FROM: u32 = 19410501;
/// The gyro limit before [`GYRO_LIMIT_FROM`] (degrees; about 95°).
pub const GYRO_LIMIT_EARLY: f64 = 95.0;
/// The gyro limit from [`GYRO_LIMIT_FROM`] on (degrees; 135°).
pub const GYRO_LIMIT_LATE: f64 = 135.0;

/// One tube as the player's instruments show it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TubeView {
    /// Tube index.
    pub index: u8,
    /// Stern tube (fires astern).
    pub stern: bool,
    /// Torpedo class name loaded, if any.
    pub loaded: Option<String>,
    /// Seconds until reloaded at the current reload rate (0 = ready or empty; while the
    /// reload is stopped: the work left at the normal rate).
    pub reload_seconds: f64,
    /// A reload is under way but stopped: nobody in the torpedo room or the tubes are
    /// wrecked (`reload_seconds` does not run down).
    pub reload_stopped: bool,
    /// Guidance family of the loaded torpedo (`None` when empty).
    pub guidance: Option<GuidanceKind>,
    /// Pattern leg lengths the loaded torpedo offers (metres; FaT data legs, empty
    /// otherwise).
    pub pattern_legs: Vec<f64>,
    /// Speed of the loaded torpedo at the TDC's speed setting (m/s).
    pub torpedo_speed: Option<f64>,
    /// This tube's own firing solution from the TDC (its own mouth and facing; without a
    /// salvo's fan offset); filled by the snapshot, `None` when empty or without a solution.
    pub solution: Option<crate::tdc::Solution>,
    /// `[TORPEDO_TYPEn]` index of the loaded torpedo (the weapons screen's picture and
    /// card), `None` when empty.
    pub type_index: Option<i32>,
    /// The outer door: 0 closed ..= 1 open (moves at [`DOOR_SECONDS`]).
    pub door: f64,
    /// The door is ordered open (`Q`, or a shot waiting for it: every boat's `auto_open` is
    /// set).
    pub door_open: bool,
    /// A fire order waits for the door to open ([`DOOR_SECONDS`]); the torpedo leaves once
    /// it is.
    pub shot_waiting: bool,
}

/// The torpedoes stowed outside the tubes, place by place, by `[TORPEDO_TYPEn]` index
/// (`None`: an empty place; the weapons screen, key I).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoresView {
    /// Bow room store: the reserve places (`ForeResIntern`), then the extra places
    /// (`ForeResExtra`, the last [`StoresView::fore_extra`]).
    pub fore_reserve: Vec<Option<i32>>,
    /// Stern room reserve (`AftResIntern`).
    pub aft_reserve: Vec<Option<i32>>,
    /// External containers, bow group (`ForeResExtern`).
    pub fore_external: Vec<Option<i32>>,
    /// External containers, stern group (`AftResExtern`).
    pub aft_external: Vec<Option<i32>>,
    /// How many of the bow room's last places are its extra reserves (the red plates).
    pub fore_extra: usize,
    /// The "Auto Loading" switch.
    pub auto_loading: bool,
    /// The deck order the crew works on now (else the first still waiting): the first of
    /// [`StoresView::transfers`] by work left.
    pub transfer: Option<TransferView>,
    /// Every torpedo ordered down from a deck container, in order of the orders.
    pub transfers: Vec<TransferView>,
    /// Seconds the crew still needs to secure the deck after an alarm broke off a
    /// transfer (the packs; whole seconds when drawn; 0: nothing to secure). The boat
    /// cannot dive meanwhile and her telegraph stays capped.
    pub securing: f64,
    /// The work on each tube (tube order; `None`: none): what the weapons page shows on the
    /// tube's place.
    pub tube_work: Vec<Option<TubeWork>>,
    /// The bow and stern rooms' crew pace (1 = the data's times, 0 = too few men: the room
    /// does no work; [`stores::view`] fills it, 1 elsewhere).
    pub crew_pace: [f64; 2],
    /// The bow and stern rooms' working pace: the crew's times the tubes' state, 0 while
    /// rigged for silent running or held by the weather ([`reload_rates`];
    /// [`stores::view`] fills it, 1 elsewhere).
    pub room_pace: [f64; 2],
    /// Torpedoes being restowed in the rooms' stores, in order of the orders: each shows on
    /// both its places.
    pub restows: Vec<RestowView>,
    /// Structure damage 0..1 of the bow and stern torpedo rooms ([`stores::room_damage`];
    /// [`stores::view`] fills it, 0 elsewhere).
    pub room_damage: [f64; 2],
    /// The sea holds the tube work under way (a loading, unloading or restow waits): the
    /// wind above the boat's own storm limit near the surface ([`storm_holds_reload`];
    /// [`stores::view`] fills it, false elsewhere). Its start and end are the "held by the
    /// sea" and "reloading resumes" moments.
    pub reload_held_by_sea: bool,
}

/// Loading or unloading under way on a tube, as the weapons page shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TubeWork {
    /// `[TORPEDO_TYPEn]` index of the torpedo going in (or coming out).
    pub type_index: Option<i32>,
    /// The torpedo comes out of the tube into the room's store.
    pub unloading: bool,
    /// Work left in seconds at the data's pace (a full crew; [`StoresView::crew_pace`]
    /// scales it).
    pub work_left: f64,
    /// The whole work in seconds at the data's pace (0: not known, from an older save).
    pub work_total: f64,
    /// The work has begun (else it waits in the room's queue for its turn or for the door).
    pub started: bool,
}

impl TubeView {
    /// The tube's solution is usable: within the gyro limit and the torpedo's range.
    pub fn solution_valid(&self) -> bool {
        self.solution.is_some_and(|s| s.gyro_ok && s.range_ok)
    }
}

/// The `[TORPEDO_TYPEn]` index of a torpedo class.
fn type_index(class: &UnitClass) -> Option<i32> {
    match &class.params {
        ClassParams::Torpedo(p) => Some(p.type_index),
        _ => None,
    }
}

/// A loaded tube as the TDC needs it ([`WeaponsState::loaded`]).
#[derive(Debug, Clone, Copy)]
pub struct LoadedTube<'a> {
    /// Stern tube (fires astern).
    pub stern: bool,
    /// Distance of the tube mouth from the reference point along the launch heading (the
    /// tube's mouth in the boat's model, else half the hull length).
    pub offset: f64,
    /// The loaded torpedo class.
    pub params: &'a TorpedoParams,
    /// The largest gyro angle (rad) of the torpedo as loaded: the limit of the date it
    /// entered its tube ([`TorpedoParams::gyro_limit_on`]; the mission's date while the tube
    /// is not yet stamped).
    pub max_gyro: f64,
}

/// Rules that come from the difficulty settings and the mission rather than the unit data.
///
/// Torpedo failures follow [`reliability::reliability`] for [`WeaponsConfig::date`] when
/// the realism switch `DudTorpedoes` ([`crate::realism::Realism::dud_torpedoes`]) is on.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WeaponsConfig {
    /// Extra chance that an armed contact fails, 0..1, on top of the dated rates and
    /// regardless of the realism switch (tests, mods). Default 0.
    pub dud_chance: f64,
    /// Mission date (`YYYYMMDD`) for the dated failure rates; `None` = no dated failures
    /// (the game sets it from the mission, like `finish_scenario`'s date).
    pub date: Option<u32>,
    /// Extra factor on reload times (tests, mods; 1 = the times of `RealisticReload`
    /// on or off, see [`REALISTIC_RELOAD_FACTOR`]).
    pub reload_factor: f64,
}

impl Default for WeaponsConfig {
    fn default() -> Self {
        Self {
            dud_chance: 0.0,
            date: None,
            reload_factor: 1.0,
        }
    }
}

/// One tube of a launcher.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Tube {
    stern: bool,
    /// Index into [`Launcher::kinds`].
    loaded: Option<usize>,
    /// Torpedo being loaded (index into kinds) and the work left in seconds at the normal
    /// rate (it runs down at crew efficiency × tube health per second).
    reloading: Option<(usize, f64)>,
    /// The work under way takes the torpedo out of the tube into the room's reserve
    /// (a drag on the weapons page), not into the tube.
    unloading: bool,
    /// Order in which the reloads were started (the room works on the oldest first).
    reload_order: u64,
    /// The work's whole time when it was queued (s at the normal rate; 0 unknown): a
    /// reload whose work left is still this has not begun.
    #[serde(default)]
    work_total: f64,
    /// The outer door ([`DOOR_SECONDS`]).
    door: Door,
    /// The game date (`YYYYMMDD`) the torpedo in the tube entered it, 0 until stamped (at
    /// the next tick: [`WeaponsConfig::date`]); saved with the tube, so a loaded game keeps the
    /// date each torpedo entered (a save without it stamps its tubes anew).
    #[serde(default)]
    loaded_on: u32,
}

/// A tube's outer door: ordered open or shut, how far it is open, how long it must stay
/// open after a shot ([`EJECT_SECONDS`]) and the shot waiting for it.
///
/// Rules (the observer, 2026-12-13; the data gives only the times): `Q` / `W` order it open or
/// shut, and only a loaded tube opens; a shot from a tube whose door is not fully open
/// orders it open and waits for it (the data's `auto_open`; [`DOOR_SECONDS`] from shut),
/// then leaves; a tube opened in advance fires at once. After every shot the door stays
/// open for [`EJECT_SECONDS`] and then shuts by itself (over [`DOOR_SECONDS`]); the empty
/// tube cannot be opened again until it is reloaded. `W`, a reload or an unload shuts it
/// and drops a waiting shot, and the tube is worked (reloaded, unloaded) only with the door
/// shut. The door moves at a steady 1 / [`DOOR_SECONDS`] per second.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Door {
    /// Ordered open.
    pub(crate) open: bool,
    /// 0 shut ..= 1 open.
    pub(crate) travel: f64,
    /// Seconds it must still stay open after a shot.
    pub(crate) hold: f64,
    /// A shot ordered while the door was not open, fired once it is ([`fire`]).
    pub(crate) shot: Option<Shot>,
}

/// Door travel counted as fully open (the steps of 1 / [`DOOR_SECONDS`] per tick add up to
/// 1 only within rounding).
const DOOR_OPEN_AT: f64 = 1.0 - 1e-9;

impl Door {
    /// Fully open: a shot leaves at once.
    pub(crate) fn is_open(&self) -> bool {
        self.travel >= DOOR_OPEN_AT
    }

    /// Ticks until the door is fully open if it is ordered open now (0 when open).
    pub(crate) fn ticks_to_open(&self) -> u64 {
        if self.is_open() {
            return 0;
        }
        ((1.0 - self.travel) * DOOR_SECONDS * TICKS_PER_SECOND as f64 - 1e-6)
            .ceil()
            .max(1.0) as u64
    }

    /// One tick; `busy`: the tube is being reloaded or unloaded.
    fn tick(&mut self, busy: bool) {
        if busy {
            self.open = false;
        }
        if !self.open {
            self.shot = None;
        }
        self.hold = (self.hold - DT).max(0.0);
        let target = if self.open || self.hold > 0.0 {
            1.0
        } else {
            0.0
        };
        let step = DT / DOOR_SECONDS;
        self.travel = if target > self.travel {
            let t = self.travel + step;
            if t >= DOOR_OPEN_AT { 1.0 } else { t }
        } else {
            (self.travel - step).max(target)
        };
    }
}

/// The torpedo system of one boat.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Launcher {
    tubes: Vec<Tube>,
    /// Torpedo classes this boat carries.
    #[serde(skip)]
    kinds: Vec<UnitClass>,
    /// Internal stores of the bow and stern rooms, place by place (indices into kinds;
    /// the bow room's extra places last).
    fore_reserve: Vec<Option<usize>>,
    aft_reserve: Vec<Option<usize>>,
    /// External (deck) containers, place by place; moved by [`start_transfer`] and
    /// [`move_torpedo`].
    fore_external: Vec<Option<usize>>,
    aft_external: Vec<Option<usize>>,
    fore_reload_seconds: f64,
    aft_reload_seconds: f64,
    /// Seconds to move one torpedo from a deck container into its room (the data's
    /// `xfer_time` x [`load::RELOAD_SECONDS_PER_UNIT`], the same scale as the reloads).
    transfer_seconds: f64,
    /// Torpedoes ordered down from the deck containers into their rooms, in order of the
    /// orders; each stays in its container until its work is done.
    #[serde(default)]
    deck_orders: Vec<stores::DeckOrder>,
    /// Torpedoes being restowed in their room's store, in order of the orders.
    #[serde(default)]
    restows: Vec<stores::Restow>,
    /// A transfer as older saves kept it (the torpedo already out of its container);
    /// turned back into a deck order at the next tick ([`Launcher::adopt_old_transfer`]).
    #[serde(default, rename = "transfer", skip_serializing)]
    old_transfer: Option<stores::Transfer>,
    /// Seconds the crew still needs to secure the deck after an alarm broke off a
    /// transfer (`tuning::ExternalReload`); the boat cannot dive meanwhile and her
    /// telegraph stays capped.
    securing: f64,
    /// The deck orders are held by the weather under the packs' rule
    /// ([`stores::Launcher::weather_turns`]): nobody is on deck, so the held work neither caps
    /// the telegraph nor keeps the boat from diving. Set each tick by the weapons step.
    #[serde(default)]
    deck_held: bool,
    /// Next value of [`Tube::reload_order`].
    next_order: u64,
    /// Places of the stores (at least as many as loaded at the start).
    slots: StoreSlots,
    /// The weapons page's "Auto Loading" switch: a fired tube is reloaded from its room's
    /// reserve by itself (on at the start: the original reloads by itself at the default
    /// settings, observed).
    auto_loading: bool,
    /// In port: every move on the weapons page is allowed and immediate.
    in_port: bool,
    /// The fit's salvo presets ([`SubmarineFit::salvos`]); not saved (from the fit, like
    /// `kinds`).
    #[serde(skip)]
    salvos: Vec<SalvoPreset>,
    /// Seconds a door stays open after a shot ([`SubmarineFit::eject_seconds`]); not saved
    /// (from the fit).
    #[serde(skip)]
    eject_seconds: f64,
    /// Where each tube opens in the boat's model ([`SubmarineParams::tube_mouths`]); set at
    /// spawn, not saved.
    #[serde(skip)]
    mouths: Box<[Option<[f64; 3]>]>,
}

/// Places of the bow room's internal store a U-tanker loads ([`WeaponsState::restock_tanker`]).
pub const TANKER_PLACES: usize = 4;

/// The kinds of the torpedoes aboard a launcher: tubes, reserves and the stores outside.
fn aboard(l: &Launcher) -> impl Iterator<Item = usize> + '_ {
    l.tubes.iter().filter_map(|t| t.loaded).chain(
        l.fore_reserve
            .iter()
            .chain(&l.aft_reserve)
            .chain(&l.fore_external)
            .chain(&l.aft_external)
            .flatten()
            .copied(),
    )
}

/// The torpedo kind most common aboard a launcher (tubes and stores; ties to the first),
/// `None` without kinds.
fn common_kind(l: &Launcher) -> Option<usize> {
    if l.kinds.is_empty() {
        return None;
    }
    let mut count = vec![0usize; l.kinds.len()];
    for k in aboard(l) {
        if let Some(c) = count.get_mut(k) {
            *c += 1;
        }
    }
    (0..count.len()).max_by_key(|&k| (count[k], usize::MAX - k))
}

/// Weapons table: one row per unit.
#[derive(Debug, Clone, Default)]
pub struct WeaponsState {
    /// Difficulty-dependent rules.
    pub config: WeaponsConfig,
    /// Multiplayer's "unlimited torpedoes": a player boat's fired torpedo goes back into
    /// its room's store, so the reloads never run out (the reload times stay). Saved only
    /// when set, so other saves are unchanged.
    pub unlimited_torpedoes: bool,
    launchers: Vec<Option<Launcher>>,
    /// Reload rate of the bow and stern room this tick (crew × tube health; 1 = the data's
    /// time), set by [`update`].
    reload_rates: Vec<[f64; 2]>,
    runs: Vec<Option<TorpedoRun>>,
    hulls: Vec<Option<Hull>>,
    fits: HashMap<String, SubmarineFit>,
}

impl WeaponsState {
    /// Registers the torpedo fit of a submarine class (by [`UnitClass::name`],
    /// case-insensitive); boats of that class spawned later get its tubes and load.
    pub fn register_fit(&mut self, class_name: &str, fit: SubmarineFit) {
        self.fits.insert(class_name.to_ascii_lowercase(), fit);
    }

    /// The torpedo classes the boats carry (each boat's, in unit order; a class carried by
    /// several boats appears once per boat). Restoring a save finds torpedo classes here.
    pub fn torpedo_kinds(&self) -> impl Iterator<Item = &UnitClass> {
        self.launchers.iter().flatten().flat_map(|l| l.kinds.iter())
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, id: UnitId, class: &UnitClass) {
        debug_assert_eq!(id.index(), self.launchers.len());
        let fit = match class.params {
            ClassParams::Submarine(_) => self.fits.get(&class.name.to_ascii_lowercase()),
            _ => None,
        };
        let hull = class_hull(class);
        let launcher = fit.map(|f| {
            let mut l = Launcher::new(f, self.config.reload_factor);
            if let ClassParams::Submarine(sub) = &class.params {
                l.mouths = sub.tube_mouths.clone();
            }
            l
        });
        if matches!(class.params, ClassParams::Submarine(_)) && fit.is_none() {
            tracing::debug!(class = %class.name, "submarine without a registered torpedo fit");
        }
        self.launchers.push(launcher);
        self.reload_rates.push([1.0; 2]);
        self.runs.push(None);
        self.hulls.push(hull);
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its tubes,
    /// stores and torpedo classes are freed (only live boats load and fire).
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(l) = self.launchers.get_mut(id.index()) {
            *l = None;
        }
    }

    /// The default running depth (`depth`) of the torpedo class a unit's boat carries
    /// most (tubes and stores), `None` for units without torpedoes.
    pub fn default_depth(&self, id: UnitId) -> Option<f64> {
        let Some(Some(l)) = self.launchers.get(id.index()) else {
            return None;
        };
        match &l.kinds.get(common_kind(l)?)?.params {
            ClassParams::Torpedo(p) => Some(p.default_depth),
            _ => None,
        }
    }

    /// The salvo presets of a unit's boat (empty for units without tubes).
    pub fn salvos(&self, id: UnitId) -> &[SalvoPreset] {
        match self.launchers.get(id.index()) {
            Some(Some(l)) => &l.salvos,
            _ => &[],
        }
    }

    /// Speed (m/s) of the torpedo loaded in `tube` of unit `id` at speed setting `setting`
    /// (`None`: no such tube, or empty).
    pub fn torpedo_speed(&self, id: UnitId, tube: u8, setting: u8) -> Option<f64> {
        let l = self.launchers.get(id.index())?.as_ref()?;
        let kind = l.tubes.get(usize::from(tube))?.loaded?;
        match &l.kinds[kind].params {
            ClassParams::Torpedo(p) => p.setting(setting).map(|(speed, _)| speed),
            _ => None,
        }
    }

    /// The tubes of a unit (empty for units without tubes).
    pub fn tubes(&self, id: UnitId) -> Vec<TubeView> {
        let Some(Some(l)) = self.launchers.get(id.index()) else {
            return Vec::new();
        };
        let rates = self
            .reload_rates
            .get(id.index())
            .copied()
            .unwrap_or([1.0; 2]);
        l.tubes
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let rate = rates[usize::from(t.stern)];
                let guidance = t.loaded.and_then(|k| match &l.kinds[k].params {
                    ClassParams::Torpedo(p) => Some(&p.guidance),
                    _ => None,
                });
                let ahead: f64 = l
                    .tubes
                    .iter()
                    .filter(|o| o.stern == t.stern && o.reload_order < t.reload_order)
                    .filter_map(|o| o.reloading.map(|(_, w)| w))
                    .sum();
                TubeView {
                    index: i as u8,
                    stern: t.stern,
                    loaded: t.loaded.map(|k| l.kinds[k].name.clone()),
                    reload_seconds: t.reloading.map_or(0.0, |(_, w)| {
                        if rate > 0.0 { (w + ahead) / rate } else { w }
                    }),
                    reload_stopped: t.reloading.is_some() && rate <= 0.0,
                    guidance: guidance.map(Guidance::kind),
                    pattern_legs: guidance.map(Guidance::leg_options).unwrap_or_default(),
                    torpedo_speed: None,
                    solution: None,
                    type_index: t.loaded.and_then(|k| type_index(&l.kinds[k])),
                    door: t.door.travel,
                    door_open: t.door.open,
                    shot_waiting: t.door.shot.is_some(),
                }
            })
            .collect()
    }

    /// How far each tube's outer door of a unit is open (0 shut ..= 1 open, tube order;
    /// empty for units without tubes): the model's doors follow it.
    pub fn doors(&self, id: UnitId) -> Vec<f32> {
        match self.launchers.get(id.index()) {
            Some(Some(l)) => l.tubes.iter().map(|t| t.door.travel as f32).collect(),
            _ => Vec::new(),
        }
    }

    /// Opens the door of every loaded tube of a unit at once, without the opening time (a
    /// boat that starts ready to fire: scenarios and tests).
    pub fn open_doors_at_once(&mut self, id: UnitId) {
        if let Some(Some(l)) = self.launchers.get_mut(id.index()) {
            for t in &mut l.tubes {
                if t.loaded.is_some() && t.reloading.is_none() {
                    t.door.open = true;
                    t.door.travel = 1.0;
                }
            }
        }
    }

    /// Whether a unit's crew works on deck: a torpedo ordered down from a deck container
    /// and not held by the weather ([`WeaponsState::deck_work_held`]), or the deck being
    /// secured after an alarm.
    pub fn deck_work_under_way(&self, id: UnitId) -> bool {
        self.launchers
            .get(id.index())
            .and_then(Option::as_ref)
            .is_some_and(|l| (l.deck_work_ordered() && !l.deck_held) || l.securing > 0.0)
    }

    /// Whether a unit's deck orders stand held by the weather under the packs' rule: the work
    /// done is kept, but nobody is on deck (no telegraph cap, no dive wait; diving drops the
    /// orders as it always does).
    pub fn deck_work_held(&self, id: UnitId) -> bool {
        self.launchers
            .get(id.index())
            .and_then(Option::as_ref)
            .is_some_and(|l| l.deck_held && l.deck_work_ordered())
    }

    /// The units whose crew works on deck ([`WeaponsState::deck_work_under_way`]).
    pub(crate) fn deck_workers(&self) -> Vec<UnitId> {
        (0..self.launchers.len())
            .map(|i| UnitId(i as u32))
            .filter(|&id| self.deck_work_under_way(id))
            .collect()
    }

    /// The torpedoes of a unit outside its tubes (empty for units without tubes).
    pub fn stores(&self, id: UnitId) -> StoresView {
        let Some(Some(l)) = self.launchers.get(id.index()) else {
            return StoresView::default();
        };
        let types = |v: &[Option<usize>]| {
            v.iter()
                .map(|k| k.and_then(|k| type_index(&l.kinds[k])))
                .collect()
        };
        let transfers: Vec<TransferView> = l.deck_orders.iter().map(|o| l.order_view(o)).collect();
        let transfer = transfers
            .iter()
            .min_by(|a, b| a.seconds_left.total_cmp(&b.seconds_left))
            .copied();
        StoresView {
            fore_reserve: types(&l.fore_reserve),
            aft_reserve: types(&l.aft_reserve),
            fore_external: types(&l.fore_external),
            aft_external: types(&l.aft_external),
            fore_extra: l.slots.fore_extra,
            auto_loading: l.auto_loading,
            transfer,
            transfers,
            securing: l.securing,
            tube_work: l
                .tubes
                .iter()
                .map(|t| {
                    t.reloading.map(|(k, left)| TubeWork {
                        type_index: l.kinds.get(k).and_then(type_index),
                        unloading: t.unloading,
                        work_left: left,
                        work_total: t.work_total,
                        started: t.work_total <= 0.0 || left < t.work_total - RELOAD_EPSILON,
                    })
                })
                .collect(),
            crew_pace: [1.0; 2],
            room_pace: [1.0; 2],
            restows: l.restows.iter().map(|r| l.restow_view(r)).collect(),
            room_damage: [0.0; 2],
            reload_held_by_sea: false,
        }
    }

    /// The torpedo loaded in a tube and where it leaves the boat (for the TDC).
    pub fn loaded(&self, id: UnitId, tube: u8) -> Option<LoadedTube<'_>> {
        let l = self.launchers.get(id.index())?.as_ref()?;
        let t = l.tubes.get(tube as usize)?;
        let ClassParams::Torpedo(params) = &l.kinds[t.loaded?].params else {
            return None;
        };
        Some(LoadedTube {
            stern: t.stern,
            offset: l
                .mouths
                .get(tube as usize)
                .copied()
                .flatten()
                .filter(|m| (m[2] > 0.0) == t.stern)
                .map_or_else(
                    || self.hulls[id.index()].map_or(0.0, |h| h.length / 2.0),
                    |m| m[2].abs(),
                ),
            params,
            max_gyro: params.gyro_limit_on(if t.loaded_on != 0 {
                t.loaded_on
            } else {
                self.config.date.unwrap_or(0)
            }),
        })
    }

    /// Empties a boat's tubes, internal stores and deck containers, before the game starts
    /// (no work on them is under way).
    pub fn remove_torpedoes(&mut self, id: UnitId) {
        let Some(Some(l)) = self.launchers.get_mut(id.index()) else {
            return;
        };
        for tube in &mut l.tubes {
            tube.loaded = None;
            tube.reloading = None;
        }
        for store in [
            &mut l.fore_reserve,
            &mut l.aft_reserve,
            &mut l.fore_external,
            &mut l.aft_external,
        ] {
            store.fill(None);
        }
    }

    /// Puts up to `n` torpedoes into the empty places of a boat's internal stores (the bow
    /// room first, then the stern room), of the kind most common aboard (a supply boat or a
    /// port alongside: `opensh_campaign::world`, resupply). Returns how many went in.
    pub fn restock(&mut self, id: UnitId, n: usize) -> usize {
        let Some(Some(l)) = self.launchers.get_mut(id.index()) else {
            return 0;
        };
        let Some(kind) = common_kind(l) else {
            return 0;
        };
        let mut put = 0;
        for place in l.fore_reserve.iter_mut().chain(l.aft_reserve.iter_mut()) {
            if put == n {
                break;
            }
            if place.is_none() {
                *place = Some(kind);
                put += 1;
            }
        }
        put
    }

    /// A U-tanker's torpedoes: up to `n` into the empty places among the first
    /// [`TANKER_PLACES`] of the bow room's internal store (mod-pack documentation, clean-room
    /// rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`: "loaded only into the first 4 slots
    /// of the fore internal reserve"), of the kind named `kind` (the U-tanker's own, case
    /// ignored) when the boat carries it, else of the kind most common aboard. Returns how
    /// many went in.
    pub fn restock_tanker(&mut self, id: UnitId, n: usize, kind: Option<&str>) -> usize {
        let Some(Some(l)) = self.launchers.get_mut(id.index()) else {
            return 0;
        };
        let named = kind.and_then(|name| {
            l.kinds
                .iter()
                .position(|k| k.name.eq_ignore_ascii_case(name.trim()))
        });
        let Some(kind) = named.or_else(|| common_kind(l)) else {
            return 0;
        };
        let mut put = 0;
        for place in l.fore_reserve.iter_mut().take(TANKER_PLACES) {
            if put == n {
                break;
            }
            if place.is_none() {
                *place = Some(kind);
                put += 1;
            }
        }
        put
    }

    /// Torpedoes aboard a unit: in the tubes, the internal reserves and the stores outside.
    pub fn torpedoes_aboard(&self, id: UnitId) -> usize {
        match self.launchers.get(id.index()) {
            Some(Some(l)) => aboard(l).count(),
            _ => 0,
        }
    }

    /// Torpedoes left in the internal reserves of a unit (bow room, stern room).
    pub fn reserves(&self, id: UnitId) -> (usize, usize) {
        match self.launchers.get(id.index()) {
            Some(Some(l)) => (
                l.fore_reserve.iter().flatten().count(),
                l.aft_reserve.iter().flatten().count(),
            ),
            _ => (0, 0),
        }
    }

    /// The run state of a torpedo unit.
    pub fn run(&self, id: UnitId) -> Option<&TorpedoRun> {
        self.runs.get(id.index())?.as_ref()
    }

    /// The hull box used for hit tests of a unit.
    pub fn hull(&self, id: UnitId) -> Option<Hull> {
        *self.hulls.get(id.index())?
    }

    /// Overrides the hull box of a unit (until physics provides hull dimensions, and for
    /// tests).
    pub fn set_hull(&mut self, id: UnitId, hull: Hull) {
        self.hulls[id.index()] = Some(hull);
    }
}

/// Loads a torpedo class by name (called through `data::load_torpedo_class`).
///
/// `name` is the torpedo's designation as derived from its library node (e.g. `G7a_TI`,
/// `G7e_TII`; see [`load::torpedo_designation`]), case-insensitive, or its type index as
/// decimal text (`"0"`, `"2"`).
pub fn load_torpedo_class(vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
    let classes = load_torpedo_classes(vfs)?;
    load::find_torpedo_class(&classes, name)
        .cloned()
        .ok_or_else(|| DataError::NotFound(name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_is_uniform_and_deterministic() {
        let a = roll(7, 100, UnitId(3));
        assert_eq!(a, roll(7, 100, UnitId(3)));
        assert_ne!(a, roll(7, 101, UnitId(3)));
        let mean: f64 = (0..10_000).map(|t| roll(1, t, UnitId(2))).sum::<f64>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    #[test]
    fn restock_fills_empty_places_with_the_common_kind() {
        let torpedo = |name: &str| UnitClass {
            name: name.into(),
            model: "torpedo.dat".into(),
            params: ClassParams::Torpedo(TorpedoParams::default()),
        };
        let fit = SubmarineFit {
            unit: "boat".into(),
            class_name: "TestBoat".into(),
            fore_tubes: 2,
            aft_tubes: 0,
            kinds: vec![torpedo("A"), torpedo("B")],
            tubes: vec![Some(1), Some(1)],
            fore_reserve: vec![1, 0],
            aft_reserve: vec![],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 396.0,
            eject_seconds: EJECT_SECONDS,
            salvos: Vec::new(),
            slots: load::StoreSlots {
                fore_intern: 4,
                aft_intern: 2,
                ..Default::default()
            },
        };
        let boat = UnitClass {
            name: "TestBoat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(crate::physics::SubmarineParams::default()),
        };
        let mut w = WeaponsState::default();
        w.register_fit("TestBoat", fit);
        w.on_spawn(UnitId(0), &boat);
        w.on_spawn(UnitId(1), &torpedo("A"));
        assert_eq!(w.reserves(UnitId(0)), (2, 0));
        assert_eq!(w.torpedoes_aboard(UnitId(0)), 4, "tubes and stores");
        assert_eq!(w.torpedoes_aboard(UnitId(1)), 0);
        // Bow room first, then the stern room; the kind most common aboard (B: 3 of 4).
        assert_eq!(w.restock(UnitId(0), 3), 3);
        assert_eq!(w.reserves(UnitId(0)), (4, 1));
        let l = w.launchers[0].as_ref().unwrap();
        assert_eq!(l.fore_reserve[2..], [Some(1), Some(1)]);
        assert_eq!(l.aft_reserve[0], Some(1));
        // Only empty places: one left.
        assert_eq!(w.restock(UnitId(0), usize::MAX), 1);
        assert_eq!(w.restock(UnitId(0), usize::MAX), 0);
        // A unit without tubes takes nothing.
        assert_eq!(w.restock(UnitId(1), 4), 0);
        // An academy course without torpedoes: nothing left in the tubes and stores.
        w.remove_torpedoes(UnitId(0));
        assert_eq!(w.reserves(UnitId(0)), (0, 0));
        let l = w.launchers[0].as_ref().unwrap();
        assert!(l.tubes.iter().all(|t| t.loaded.is_none()));
    }

    #[test]
    fn a_tanker_loads_its_torpedoes_into_the_first_four_bow_places() {
        let torpedo = |name: &str| UnitClass {
            name: name.into(),
            model: "torpedo.dat".into(),
            params: ClassParams::Torpedo(TorpedoParams::default()),
        };
        let fit = SubmarineFit {
            unit: "boat".into(),
            class_name: "TestBoat".into(),
            fore_tubes: 1,
            aft_tubes: 0,
            kinds: vec![torpedo("G7e_TII"), torpedo("G7a_TI")],
            tubes: vec![Some(0)],
            fore_reserve: vec![0],
            aft_reserve: vec![],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 396.0,
            eject_seconds: EJECT_SECONDS,
            salvos: Vec::new(),
            slots: load::StoreSlots {
                fore_intern: 6,
                aft_intern: 2,
                ..Default::default()
            },
        };
        let boat = UnitClass {
            name: "TestBoat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(crate::physics::SubmarineParams::default()),
        };
        let mut w = WeaponsState::default();
        w.register_fit("TestBoat", fit);
        w.on_spawn(UnitId(0), &boat);
        // A kind the boat does not carry, or none named: the kind most common aboard (G7e).
        let mut other = w.clone();
        assert_eq!(other.restock_tanker(UnitId(0), 2, Some("G7e_TIII")), 2);
        let l = other.launchers[0].as_ref().unwrap();
        assert_eq!(l.fore_reserve[..4], [Some(0), Some(0), Some(0), None]);
        // Places 1..3 of the bow store take the named G7a (kind 1); 4, 5 and the stern stay
        // empty.
        assert_eq!(w.restock_tanker(UnitId(0), 4, Some("g7a_ti")), 3);
        let l = w.launchers[0].as_ref().unwrap();
        assert_eq!(l.fore_reserve[..4], [Some(0), Some(1), Some(1), Some(1)]);
        assert!(l.fore_reserve[4..].iter().all(Option::is_none));
        assert_eq!(w.reserves(UnitId(0)), (4, 0));
        assert_eq!(w.restock_tanker(UnitId(0), 4, None), 0);
    }

    #[test]
    fn setting_clamps_to_last() {
        let p = TorpedoParams {
            speeds: vec![(15.0, 5000.0), (20.0, 3000.0)],
            ..TorpedoParams::default()
        };
        assert_eq!(p.setting(0), Some((15.0, 5000.0)));
        assert_eq!(p.setting(9), Some((20.0, 3000.0)));
        assert_eq!(TorpedoParams::default().setting(0), None);
    }
}
