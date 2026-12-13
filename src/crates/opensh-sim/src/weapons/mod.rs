//! Torpedo tubes, torpedo runs and hits (owner: weapons). Model and open values:
//! `documentation/simulation/weapons.md`, section "Weapons".
//!
//! - [`load`]: torpedo classes (`amun_Torpedo` family in the torpedo library `.sim`) and
//!   submarine torpedo fits (tubes, default load, reload times, launch depth) from the data.
//! - [`run`]: the motion of a running torpedo and the hull hit test (pure functions).
//! - [`pattern`]: run programmes after the gyro turn: FaT ladder, LuT zig-zag, acoustic
//!   homing (pure functions).
//! - [`reliability`]: pistols, duds, prematures, depth errors and circular runners by date;
//!   steam or electric drive (pure functions).
//! - [`wake`]: which running torpedoes a ship's lookouts see by their wake, and the turn
//!   that combs the track (for the AI).
//! - This module: the weapons table ([`WeaponsState`]), fire orders and the per-tick update.
//!
//! Submarine fits are registered by class name ([`WeaponsState::register_fit`]) before the
//! boat is spawned; [`WeaponsState::on_spawn`] then loads its tubes. Torpedo classes are
//! added to [`SimState::classes`] lazily, at the first shot of each type.

pub mod load;
pub mod pattern;
pub mod reliability;
pub mod run;
mod save;
pub mod stores;
pub mod wake;

use std::collections::HashMap;

use glam::DVec3;
use opensh_vfs::Vfs;

use crate::command::{Command, Order};
use crate::data::DataError;
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassId, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND};

pub use load::{StoreSlots, SubmarineFit, load_submarine_fit, load_torpedo_classes};
pub use pattern::{Program, Steering};
pub use reliability::{Faults, Pistol, Propulsion, Reliability};
pub use run::{Hull, TorpedoRun};
pub use stores::{
    DECK_WORK_ENEMY_RANGE, Store, StorePlace, TransferView, WeaponsCommand, move_torpedo,
    set_auto_loading,
};

pub use crate::physics::KNOT;

/// Shallowest running depth in metres (manual: "actual minimum running depth is 3 m").
pub const MIN_RUNNING_DEPTH: f64 = 3.0;
/// Deepest depth setting in metres (manual: the TDC depth dial reads 0-25 m).
pub const MAX_RUNNING_DEPTH: f64 = 25.0;
/// HISTORICAL: run distance in metres before the pistol is armed: 150 m, the arming
/// impeller issued to U-boats (`notes/history/torpedoes.md`; the data and the manual give
/// no figure). To be measured in the original.
pub const ARMING_DISTANCE: f64 = 150.0;
/// OBSERVED: radius of the gyro turn in metres (not in the data, which has no torpedo turn
/// rate). Observed by an agent playing the original stock game (2026-12-13,
/// `notes/observed/combat/torpedo-camera.md`): a 74–75° gyro angle turned within about 3 s of the
/// shot on a small arc close to the boat, then a straight run; at the 30-knot setting
/// (15.4 m/s) that is a radius of at most 15.4 m/s · 3 s / 1.3 rad ≈ 35 m (was a 100 m
/// guess: 8.5 s for the same turn).
pub const TURN_RADIUS: f64 = 35.0;
/// GUESS: depth of the tubes below the boat's reference point in metres (no historical
/// figure found).
pub const TUBE_DEPTH: f64 = 3.0;

/// DATA: seconds a tube's outer door takes to open or close: the door clips of every
/// playable boat's model in the three sets run 5 s (the shutter in the hull turns from 0
/// to 3 s, the tube's cap from 2.67 to 5 s; `notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors").
/// Closing plays the clip backwards in the same time (*our choice*; the data has no
/// closing clip).
pub const DOOR_SECONDS: f64 = 5.0;
/// DATA: seconds a tube's door stays open after a shot whatever the orders: the
/// `eject_time` of the boats' `wpn_SubTorpedoSys` (1.2 s in stock, 1.2 or 1.271 in the
/// mods, `notes/formats/sim/README.md`), read as the time the torpedo takes to leave the tube.
pub const EJECT_SECONDS: f64 = 1.2;

/// Motion sub-steps per tick for running torpedoes (ADR 0016: a fixed count).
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
    /// `max_turn_angle` in radians: largest gyro angle (manual: ±90° early, ±135° later).
    pub max_gyro_angle: f64,
    /// `Detonating.impulse`: warhead strength in data units (passed on in `Explosion`).
    pub impulse: f64,
    /// Turn radius in metres ([`TURN_RADIUS`], observed).
    pub turn_radius: f64,
    /// Arming distance in metres ([`ARMING_DISTANCE`], historical).
    pub arming_distance: f64,
    /// Drive (from the designation: `G7a` steam, `G7e` electric); decides the wake.
    pub propulsion: Propulsion,
    /// The white strip the torpedo leaves on the surface, from its model's `ShipWake`
    /// controller (`notes/content/units/weapon-models.md`): only the steam models have one.
    /// `None` = none (the electric types: only their bubble stream shows).
    pub surface_wake: Option<SurfaceWake>,
}

/// A torpedo's surface wake strip from the data (`ShipWake` of its library model).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceWake {
    /// Half width at its start (m; `StartParameters.RightVertex.StartPosition[0]`).
    pub half_width: f64,
    /// Seconds the strip lasts (`TotalWakeTime`).
    pub time: f64,
}

impl Default for TorpedoParams {
    fn default() -> Self {
        Self {
            speeds: Vec::new(),
            type_index: 0,
            guidance: Guidance::Straight,
            default_depth: 4.0,
            max_dive_angle: 20f64.to_radians(),
            max_gyro_angle: 135f64.to_radians(),
            impulse: 0.0,
            turn_radius: TURN_RADIUS,
            arming_distance: ARMING_DISTANCE,
            propulsion: Propulsion::Steam,
            surface_wake: None,
        }
    }
}

impl TorpedoParams {
    /// (speed, range) of a speed setting; out-of-range settings use the last one.
    pub fn setting(&self, index: u8) -> Option<(f64, f64)> {
        let i = (index as usize).min(self.speeds.len().checked_sub(1)?);
        Some(self.speeds[i])
    }
}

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
    /// The door is ordered open (`Q`, or a shot: every boat's `auto_open` is set).
    pub door_open: bool,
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
    /// A torpedo moving between a deck container group and its room.
    pub transfer: Option<TransferView>,
    /// Seconds the crew still needs to secure the deck after an alarm broke off a
    /// transfer (the packs; 0: nothing to secure). The boat cannot dive meanwhile.
    pub securing: f64,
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
    /// Distance of the tube mouth from the reference point along the launch heading (half
    /// the hull length, as in [`apply_order`]).
    pub offset: f64,
    /// The loaded torpedo class.
    pub params: &'a TorpedoParams,
}

/// Rules that come from the difficulty settings and the mission rather than the unit data.
///
/// Torpedo failures follow [`reliability::reliability`] for [`WeaponsConfig::date`] when
/// the realism switch `DudTorpedoes` ([`crate::realism::Realism::dud_torpedoes`]) is on.
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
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
    /// The outer door ([`DOOR_SECONDS`]).
    door: Door,
}

/// A tube's outer door: ordered open or shut, how far it is open, and how long it must
/// stay open after a shot ([`EJECT_SECONDS`]).
///
/// Rules (*our choice*, the data gives only the times): `Q` / `W` order it open or shut;
/// a shot opens a shut tube (the data's `auto_open`; the launch is not delayed: observed,
/// the torpedo leaves at once on Enter, `notes/observed/combat/torpedo-camera.md`) and holds the
/// door open for [`EJECT_SECONDS`]; a tube being reloaded or unloaded is shut (its open
/// order is dropped). The door moves at a steady 1 / [`DOOR_SECONDS`] per second.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Door {
    /// Ordered open.
    pub(crate) open: bool,
    /// 0 shut ..= 1 open.
    pub(crate) travel: f64,
    /// Seconds it must still stay open after a shot.
    pub(crate) hold: f64,
}

impl Door {
    /// One tick; `busy`: the tube is being reloaded or unloaded.
    fn tick(&mut self, busy: bool) {
        if busy {
            self.open = false;
        }
        self.hold = (self.hold - DT).max(0.0);
        let target = if self.open || self.hold > 0.0 {
            1.0
        } else {
            0.0
        };
        let step = DT / DOOR_SECONDS;
        self.travel = if target > self.travel {
            (self.travel + step).min(target)
        } else {
            (self.travel - step).max(target)
        };
    }
}

/// The torpedo system of one boat.
#[derive(Debug, Clone)]
struct Launcher {
    tubes: Vec<Tube>,
    /// Torpedo classes this boat carries.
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
    /// Torpedo being moved between a deck container group and its room's reserve.
    transfer: Option<stores::Transfer>,
    /// Seconds the crew still needs to secure the deck after an alarm broke off a
    /// transfer (`tuning::ExternalReload`); the boat cannot dive meanwhile.
    securing: f64,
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
}

/// Weapons table: one row per unit.
#[derive(Debug, Clone, Default)]
pub struct WeaponsState {
    /// Difficulty-dependent rules.
    pub config: WeaponsConfig,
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
        let launcher = fit.map(|f| Launcher::new(f, self.config.reload_factor));
        if matches!(class.params, ClassParams::Submarine(_)) && fit.is_none() {
            tracing::debug!(class = %class.name, "submarine without a registered torpedo fit");
        }
        self.launchers.push(launcher);
        self.reload_rates.push([1.0; 2]);
        self.runs.push(None);
        self.hulls.push(hull);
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
        StoresView {
            fore_reserve: types(&l.fore_reserve),
            aft_reserve: types(&l.aft_reserve),
            fore_external: types(&l.fore_external),
            aft_external: types(&l.aft_external),
            fore_extra: l.slots.fore_extra,
            auto_loading: l.auto_loading,
            transfer: l.transfer.as_ref().map(stores::Transfer::view),
            securing: l.securing,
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
            offset: self.hulls[id.index()].map_or(0.0, |h| h.length / 2.0),
            params,
        })
    }

    /// Puts up to `n` torpedoes into the empty places of a boat's internal stores (the bow
    /// room first, then the stern room), of the kind most common aboard (a supply boat or a
    /// port alongside: `opensh_campaign::world`, resupply). Returns how many went in.
    pub fn restock(&mut self, id: UnitId, n: usize) -> usize {
        let Some(Some(l)) = self.launchers.get_mut(id.index()) else {
            return 0;
        };
        if l.kinds.is_empty() {
            return 0;
        }
        let mut count = vec![0usize; l.kinds.len()];
        let aboard = l.tubes.iter().filter_map(|t| t.loaded).chain(
            l.fore_reserve
                .iter()
                .chain(&l.aft_reserve)
                .chain(&l.fore_external)
                .chain(&l.aft_external)
                .flatten()
                .copied(),
        );
        for k in aboard {
            if let Some(c) = count.get_mut(k) {
                *c += 1;
            }
        }
        let kind = (0..count.len())
            .max_by_key(|&k| (count[k], usize::MAX - k))
            .unwrap_or(0);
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

impl Launcher {
    fn new(fit: &SubmarineFit, reload_factor: f64) -> Self {
        // Whole ticks, as before the reload ran at a rate.
        // The fresh-crew times with `RealisticReload` off; on scales them in `tube_seconds`.
        let seconds = |s: f64| (s * reload_factor * TICKS_PER_SECOND as f64).round() * DT;
        let tubes = fit
            .tubes
            .iter()
            .enumerate()
            .map(|(i, loaded)| Tube {
                stern: i >= fit.fore_tubes as usize,
                loaded: *loaded,
                reloading: None,
                unloading: false,
                reload_order: 0,
                door: Door::default(),
            })
            .collect();
        let s = fit.slots;
        let fore_room = fit.fore_reserve.len().max(s.fore_intern + s.fore_extra);
        let slots = StoreSlots {
            // Extra places count from the end of the bow room's store.
            fore_intern: fore_room - s.fore_extra.min(fore_room),
            fore_extra: s.fore_extra.min(fore_room),
            aft_intern: s.aft_intern.max(fit.aft_reserve.len()),
            fore_external: s.fore_external.max(fit.fore_external.len()),
            aft_external: s.aft_external.max(fit.aft_external.len()),
        };
        Self {
            tubes,
            kinds: fit.kinds.clone(),
            fore_reserve: stores::places(&fit.fore_reserve, slots.fore_intern + slots.fore_extra),
            aft_reserve: stores::places(&fit.aft_reserve, slots.aft_intern),
            fore_external: stores::places(&fit.fore_external, slots.fore_external),
            aft_external: stores::places(&fit.aft_external, slots.aft_external),
            fore_reload_seconds: seconds(fit.fore_reload_seconds),
            aft_reload_seconds: seconds(fit.aft_reload_seconds),
            transfer_seconds: seconds(fit.transfer_seconds),
            transfer: None,
            securing: 0.0,
            next_order: 0,
            slots,
            auto_loading: true,
            in_port: false,
        }
    }

    /// Starts reloading an empty tube from its room's store: the torpedo in the last
    /// filled place, whatever its type (so the bow room's extra places empty first;
    /// observed by an agent playing the original stock game, 2026-12-12).
    fn start_reload(&mut self, tube: usize, realistic: bool) {
        let t = &self.tubes[tube];
        if t.loaded.is_some() || t.reloading.is_some() {
            return;
        }
        if let Some(k) = self.take_last(t.stern) {
            self.begin_work(tube, k, false, realistic);
        }
    }

    /// Seconds of tube work in a room (the data's reload time, scaled with
    /// `RealisticReload` on, see [`REALISTIC_RELOAD_FACTOR`]).
    fn tube_seconds(&self, stern: bool, realistic: bool) -> f64 {
        let seconds = if stern {
            self.aft_reload_seconds
        } else {
            self.fore_reload_seconds
        };
        let seconds = if realistic {
            (seconds * REALISTIC_RELOAD_FACTOR * TICKS_PER_SECOND as f64).round() * DT
        } else {
            seconds
        };
        seconds.max(DT)
    }

    /// Seconds to move one torpedo between a deck container and its room: the data's
    /// `xfer_time` x 60 s, x [`REALISTIC_RELOAD_FACTOR`] with `RealisticReload` on.
    fn transfer_time(&self, realistic: bool) -> f64 {
        let f = if realistic {
            REALISTIC_RELOAD_FACTOR
        } else {
            1.0
        };
        ((self.transfer_seconds * f * TICKS_PER_SECOND as f64).round() * DT).max(DT)
    }

    /// Queues work on a tube: loading torpedo `kind` into it, or (`unloading`) taking it
    /// out into the room's reserve; one reload time either way, in the room's queue.
    fn begin_work(&mut self, tube: usize, kind: usize, unloading: bool, realistic: bool) {
        let seconds = self.tube_seconds(self.tubes[tube].stern, realistic);
        let t = &mut self.tubes[tube];
        t.reloading = Some((kind, seconds));
        t.unloading = unloading;
        t.reload_order = self.next_order;
        self.next_order += 1;
    }

    /// Runs the reloads down by one tick at the rooms' `rates` (bow, stern); returns the
    /// tubes that finished.
    fn tick_reloads(&mut self, rates: [f64; 2]) -> Vec<u8> {
        let mut done = Vec::new();
        // One tube at a time per room (the bow and stern rooms work at the same time, owner,
        // 2026-12-12): the oldest reload works, the others wait.
        let oldest = |stern: bool, tubes: &[Tube]| {
            tubes
                .iter()
                .enumerate()
                .filter(|(_, t)| t.stern == stern && t.reloading.is_some())
                .min_by_key(|(_, t)| t.reload_order)
                .map(|(i, _)| i)
        };
        let active = [oldest(false, &self.tubes), oldest(true, &self.tubes)];
        let mut unloaded = Vec::new();
        for (i, t) in self.tubes.iter_mut().enumerate() {
            if active[usize::from(t.stern)] != Some(i) {
                continue;
            }
            if let Some((k, work)) = t.reloading {
                let left = work - DT * rates[usize::from(t.stern)].max(0.0);
                // Tolerance for the sum of 0.05 s steps.
                if left <= RELOAD_EPSILON {
                    t.reloading = None;
                    if std::mem::take(&mut t.unloading) {
                        unloaded.push((t.stern, k));
                    } else {
                        t.loaded = Some(k);
                        done.push(i as u8);
                    }
                } else {
                    t.reloading = Some((k, left));
                }
            }
        }
        // A torpedo taken out of a tube goes to the first free place of its room's store
        // (observed by an agent playing the original stock game, 2026-12-12; the place was
        // kept free when the work started).
        for (stern, k) in unloaded {
            stores::put_first_free(self.room(stern), k);
        }
        done
    }
}

/// Factor of the reload and transfer times with `RealisticReload` on: the data's times are
/// the fresh-crew times with it off (`load_time` x 60 s: the stock medium boat's 1.32 is 79 s;
/// a Normal crew, 2/3 as fast, takes the observed 120 s); with it on they take 6 times as
/// long (8 min fresh, 12 Normal, 24 Minimal; the transfer 6.6 -> 40 min). Fitted to the
/// owner's figures from play, 2026-12-12, and the observation (`notes/observed/combat/sinking.md`).
pub const REALISTIC_RELOAD_FACTOR: f64 = 6.0;

/// GUESS: the highest significant wave height (m) at which torpedoes are moved from the deck
/// containers (the owner, from play: possible in calm water only).
pub const TRANSFER_MAX_WAVE_HEIGHT: f64 = 1.0;

/// Why a deck transfer cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The unit has no torpedo system.
    NoLauncher,
    /// The boat is not surfaced.
    NotSurfaced,
    /// The sea is too rough ([`TRANSFER_MAX_WAVE_HEIGHT`]).
    RoughSea,
    /// No torpedo in that deck group.
    NoExternal,
    /// A transfer is already under way, or the tube is at work.
    Busy,
    /// An enemy is near ([`DECK_WORK_ENEMY_RANGE`]): nobody works on deck.
    EnemyNear,
    /// Faster than Ahead Slow while the data set allows deck work only at slow speed
    /// (`tuning::ExternalReload::slow_only`).
    TooFast,
    /// No torpedo at the place dragged from.
    Empty,
    /// The tube dragged to is loaded or at work.
    Occupied,
    /// No free place in the store dragged to.
    NoRoom,
    /// Bow and stern rooms (and their deck groups) do not exchange torpedoes at sea.
    OtherRoom,
    /// Not a move the crew makes (a tube straight to a deck container and back, or deck
    /// containers among themselves).
    NotAllowed,
}

/// Whether deck work (a transfer) may run now: the boat surfaced, a reasonable sea, no
/// enemy near ([`stores::deck_work_allowed`]).
fn transfer_allowed(state: &SimState, unit: UnitId) -> Result<(), TransferRefusal> {
    stores::deck_work_allowed(state, unit)
}

/// Starts moving the first torpedo of the bow (`stern` false) or stern deck group into its
/// room's reserve. Takes the transfer time (the data's `xfer_time` on the reload scale, see
/// [`load::RELOAD_SECONDS_PER_UNIT`]), needs a free place in the room, runs only while deck work
/// is allowed ([`stores::deck_work_allowed`]: surfaced, a reasonable sea, no enemy near; it
/// pauses otherwise) and at the normal rate *(guess: no crew effect yet)*. The weapons page
/// moves a chosen torpedo with [`move_torpedo`].
pub fn start_transfer(
    state: &mut SimState,
    unit: UnitId,
    stern: bool,
) -> Result<(), TransferRefusal> {
    transfer_allowed(state, unit)?;
    let realistic = state.realism.realistic_reload;
    let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) else {
        return Err(TransferRefusal::NoLauncher);
    };
    if l.transfer.is_some() || l.securing > 0.0 {
        return Err(TransferRefusal::Busy);
    }
    if l.deck(stern).iter().all(Option::is_none) {
        return Err(TransferRefusal::NoExternal);
    }
    if l.free_places(stern) == 0 {
        return Err(TransferRefusal::NoRoom);
    }
    let kind = l
        .deck(stern)
        .iter_mut()
        .find_map(Option::take)
        .ok_or(TransferRefusal::NoExternal)?;
    l.transfer = Some(stores::Transfer {
        stern,
        kind,
        left: l.transfer_time(realistic),
        outward: false,
    });
    Ok(())
}

/// Reload work (s) treated as finished (rounding of the per-tick steps).
const RELOAD_EPSILON: f64 = 1e-9;

/// An alarm breaks off a deck transfer under a data set's rules
/// (`tuning::ExternalReload`): the torpedo goes back where it came from and the crew needs
/// the drawn securing time before the boat may dive. Returns the seconds left to secure
/// (`None`: no such rule, or nothing on deck to secure).
pub(crate) fn interrupt_transfer(state: &mut SimState, unit: UnitId) -> Option<f64> {
    let rule = state.tuning.external_reload?;
    let draw = roll(state.seed ^ 0x5EC0_0000, state.tick.0, unit);
    let l = state.weapons.launchers.get_mut(unit.index())?.as_mut()?;
    if l.securing > 0.0 {
        return Some(l.securing);
    }
    let tr = l.transfer.take()?;
    let back = if tr.outward {
        l.room(tr.stern)
    } else {
        l.deck(tr.stern)
    };
    if !stores::put_first_free(back, tr.kind) {
        stores::put_first_free(l.room(tr.stern), tr.kind);
    }
    l.securing = rule.secure_time(draw).max(DT);
    Some(l.securing)
}

/// Reload rate of a unit's bow and stern room: crew efficiency of the room
/// (`crew::System::BowReload` / `SternReload`, 1.0 without a crew; 0 = no reload) × the
/// tubes' health (`damage::BoatSystem::BowTubes` / `SternTubes`).
pub fn reload_rates(state: &SimState, unit: UnitId) -> [f64; 2] {
    use crate::crew::{self, System};
    use crate::damage::BoatSystem;
    // A data set may stop reloads near the surface in a storm (`tuning::StormReload`).
    if let Some(storm) = state.tuning.storm_reload {
        let wind = state.sea.sea_state().map_or(0.0, |s| s.wind.speed);
        if !storm.allows(wind, state.bodies[unit.index()].depth()) {
            return [0.0; 2];
        }
    }
    [
        crew::reload_speed(state, unit, System::BowReload)
            * state.damage.system_health(unit, BoatSystem::BowTubes),
        crew::reload_speed(state, unit, System::SternReload)
            * state.damage.system_health(unit, BoatSystem::SternTubes),
    ]
}

/// Hull box of a class from its physics hull dimensions.
fn class_hull(class: &UnitClass) -> Option<Hull> {
    match &class.params {
        ClassParams::Ship(p) => Some(Hull::from_dims(&p.hull)),
        ClassParams::Submarine(p) => Some(Hull::from_dims(&p.ship.hull)),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => None,
    }
}

/// GUESS: straight run of a pattern torpedo in metres when neither the player nor the TDC
/// sets one (the data has none for FaT; the TDC normally sets the solution's run distance).
pub const DEFAULT_STRAIGHT_RUN: f64 = 1000.0;
/// GUESS: LuT leg length in metres when none is set (the data has none for LuT; the FaT
/// data's short leg).
pub const DEFAULT_LEG: f64 = 800.0;
/// GUESS: LuT pattern angle when none is set: 90°, legs across the advance course.
pub const DEFAULT_PATTERN_ANGLE: f64 = std::f64::consts::FRAC_PI_2;

/// The pattern dials of the TDC (manual p. 20: Straight Run, Second Gyro Angle, Pattern
/// Leg, Pattern Angle; p. 52: FaT turn to port or starboard, legs 800 or 1600 m). Used by
/// pattern torpedoes only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternSettings {
    /// Straight run in metres; `None` = automatic (the TDC solution's run distance, else
    /// the class's `straight_run`, else [`DEFAULT_STRAIGHT_RUN`]).
    pub straight_run: Option<f64>,
    /// Leg length in metres; `None` = the class's first `Ladder[].leg_length` (FaT) or
    /// [`DEFAULT_LEG`] (LuT). FaT legs snap to the nearest data leg.
    pub leg: Option<f64>,
    /// First turn (FaT) or first leg (LuT) to starboard; else port.
    pub starboard: bool,
    /// LuT advance course relative to the launch heading, radians (second gyro angle).
    pub second_gyro: f64,
    /// LuT angle of the legs to the advance course, radians (0..180°).
    pub angle: f64,
}

impl Default for PatternSettings {
    fn default() -> Self {
        Self {
            straight_run: None,
            leg: None,
            starboard: true,
            second_gyro: 0.0,
            angle: DEFAULT_PATTERN_ANGLE,
        }
    }
}

/// The programme of a torpedo class at launch. `aim_run` = the TDC solution's run
/// distance (the automatic straight run); `range` = the speed setting's range.
pub fn program(
    guidance: &Guidance,
    settings: &PatternSettings,
    aim_run: Option<f64>,
    launch_heading: f64,
    range: f64,
) -> Program {
    let straight = |class: Option<f64>| {
        settings
            .straight_run
            .or(aim_run)
            .or(class)
            .unwrap_or(DEFAULT_STRAIGHT_RUN)
            .clamp(0.0, range)
    };
    match guidance {
        Guidance::Straight => Program::Straight,
        Guidance::Pattern { legs } => {
            let leg = match settings.leg {
                Some(want) => legs
                    .iter()
                    .copied()
                    .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
                    .unwrap_or(want),
                None => legs.first().copied().unwrap_or(DEFAULT_LEG),
            };
            Program::Ladder {
                straight_run: straight(None),
                leg: leg.max(1.0),
                starboard: settings.starboard,
            }
        }
        Guidance::Programmed { straight_run } => Program::Zigzag {
            straight_run: straight(Some(*straight_run)),
            base: run::wrap_angle(launch_heading + settings.second_gyro),
            leg: settings.leg.unwrap_or(DEFAULT_LEG).max(1.0),
            angle: settings.angle.clamp(0.0, std::f64::consts::PI),
            starboard: settings.starboard,
        },
        Guidance::Acoustic { straight_run } => Program::Homing {
            straight_run: straight_run.max(0.0),
        },
    }
}

/// Applies a fire order: if the tube is loaded and the boat is shallow enough, spawns a
/// torpedo unit and emits [`SimEventKind::TorpedoFired`]. Pattern torpedoes use the
/// shooter's TDC pattern dials. Weapons-page orders (`Command::Weapons`) go to
/// [`stores::apply_command`]. Other orders are ignored.
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    if let Command::Weapons(command) = order.command {
        stores::apply_command(state, order.unit, command, events);
        return;
    }
    let Command::Fire {
        tube,
        course,
        depth,
        speed_setting,
    } = order.command
    else {
        return;
    };
    let (pattern, pistol) = state
        .tdc
        .get(order.unit)
        .map(|t| (t.pattern, t.pistol))
        .unwrap_or_default();
    let shot = Shot {
        tube,
        course,
        depth,
        speed_setting,
        pattern,
        aim_run: None,
        pistol,
    };
    fire(state, order.unit, &shot, events);
}

/// The boat's keel is below its `TorpLaunchMaxDepth` (`SubmarineParams::depths`): no
/// torpedo leaves and no tube door opens.
fn too_deep_to_launch(state: &SimState, unit: UnitId) -> bool {
    let body = state.bodies[unit.index()];
    matches!(
        &state.classes[state.units[unit.index()].class.0 as usize].params,
        ClassParams::Submarine(sub) if sub.keel_depth(&body) > sub.depths.torpedo_launch
    )
}

/// The refusal of a shot or a door order below the launch depth: "Too deep to launch
/// torpedoes, sir!" (the owner, 2026-12-13, screenshot).
fn refuse_too_deep(state: &SimState, unit: UnitId, events: &mut Vec<SimEvent>) {
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::OrderRefused {
            unit,
            reason: crate::crew::CrewRefusal::TooDeepToLaunch,
        },
    });
}

/// Orders a tube's outer door open or shut ([`Door`]); a tube being reloaded stays shut,
/// and below the launch depth an open order is refused ([`refuse_too_deep`]).
pub(crate) fn order_door(
    state: &mut SimState,
    unit: UnitId,
    tube: u8,
    open: bool,
    events: &mut Vec<SimEvent>,
) {
    if open && too_deep_to_launch(state, unit) {
        refuse_too_deep(state, unit, events);
        return;
    }
    if let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index())
        && let Some(t) = l.tubes.get_mut(usize::from(tube))
    {
        t.door.open = open && t.reloading.is_none();
    }
}

/// One torpedo launch ([`fire`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// Tube index.
    pub tube: u8,
    /// Course after the gyro turn (compass radians).
    pub course: f64,
    /// Running depth in metres.
    pub depth: f64,
    /// Speed setting index.
    pub speed_setting: u8,
    /// Pattern dials.
    pub pattern: PatternSettings,
    /// Solution run distance (automatic straight run), if known.
    pub aim_run: Option<f64>,
    /// Pistol setting.
    pub pistol: Pistol,
}

/// Launches a torpedo: if the tube is loaded and the boat is shallow enough (else the
/// refusal "Too deep to launch torpedoes, sir!", [`refuse_too_deep`]), spawns a torpedo
/// unit, decides its failures ([`launch_faults`]), emits
/// [`SimEventKind::TorpedoFired`] and returns it.
pub fn fire(
    state: &mut SimState,
    shooter: UnitId,
    shot: &Shot,
    events: &mut Vec<SimEvent>,
) -> Option<UnitId> {
    let Shot {
        tube,
        course,
        depth,
        speed_setting,
        ..
    } = *shot;
    if state
        .weapons
        .launchers
        .get(shooter.index())
        .is_some_and(Option::is_some)
        && too_deep_to_launch(state, shooter)
    {
        tracing::debug!(?shooter, tube = shot.tube, "too deep to fire");
        refuse_too_deep(state, shooter, events);
        return None;
    }
    let body = state.bodies[shooter.index()];
    let realistic_reload = state.realism.realistic_reload;
    let Some(Some(launcher)) = state.weapons.launchers.get_mut(shooter.index()) else {
        return None;
    };
    let t = launcher.tubes.get(tube as usize)?;
    let Some(kind) = t.loaded else {
        tracing::debug!(?shooter, tube, "fire order ignored: tube not loaded");
        return None;
    };
    let class = launcher.kinds[kind].clone();
    let ClassParams::Torpedo(params) = &class.params else {
        return None;
    };
    let (speed, range) = params.setting(speed_setting)?;
    let stern = t.stern;
    launcher.tubes[tube as usize].loaded = None;
    let door = &mut launcher.tubes[tube as usize].door;
    door.open = true;
    door.hold = EJECT_SECONDS;
    if launcher.auto_loading {
        launcher.start_reload(tube as usize, realistic_reload);
    }

    let launch_heading = if stern {
        body.heading + std::f64::consts::PI
    } else {
        body.heading
    };
    let gyro = run::wrap_angle(course - launch_heading)
        .clamp(-params.max_gyro_angle, params.max_gyro_angle);
    let half_length = state.weapons.hulls[shooter.index()].map_or(0.0, |h| h.length / 2.0);
    let dir = DVec3::new(launch_heading.sin(), 0.0, -launch_heading.cos());
    let mut position = body.position + dir * half_length;
    position.y = -(body.depth().max(0.0) + TUBE_DEPTH);
    let torpedo_body = Body {
        position,
        heading: run::wrap_angle(launch_heading),
        speed,
        ..Body::default()
    };
    let program = program(
        &params.guidance,
        &shot.pattern,
        shot.aim_run,
        launch_heading,
        range,
    );
    let mut run = TorpedoRun {
        shooter,
        course: run::wrap_angle(launch_heading + gyro),
        depth: depth.clamp(MIN_RUNNING_DEPTH, MAX_RUNNING_DEPTH),
        speed,
        range,
        travelled: 0.0,
        program,
        steering: Steering::start(&program),
        pistol: shot.pistol,
        faults: Faults::NONE,
    };
    let planned = shot.aim_run.unwrap_or(range).min(range);
    let class_id = torpedo_class_id(state, &class);
    let side = state.units[shooter.index()].side;
    let id = state.spawn(
        class.name.clone(),
        UnitKind::Torpedo,
        side,
        class_id,
        false,
        torpedo_body,
    );
    run.faults = launch_faults(state, id, params, shot.pistol, planned);
    run.faults.depth_error += wave_depth_fault(state, id, run.depth);
    run.depth += run.faults.depth_error;
    state.weapons.runs[id.index()] = Some(run);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::TorpedoFired {
            shooter,
            torpedo: id,
            tube,
        },
    });
    Some(id)
}

/// The failures of a torpedo just spawned as `torpedo`: none without a mission date; with
/// the realism switch `DudTorpedoes` off a quarter of the rates; else rolled (from the seed, the tick and
/// the torpedo, ADR 0016) against [`reliability::reliability`] for the date and the
/// torpedo's drive, the premature chance by the sea ([`reliability::premature_chance`]).
pub fn launch_faults(
    state: &SimState,
    torpedo: UnitId,
    params: &TorpedoParams,
    pistol: Pistol,
    planned: f64,
) -> Faults {
    let Some(date) = state.weapons.config.date else {
        return Faults::NONE;
    };
    let r = dated_reliability(state, date, params.propulsion);
    let premature = reliability::premature_chance(&r, state.sea.significant_height());
    let u: [f64; 6] = std::array::from_fn(|k| {
        roll(
            state.seed ^ (k as u64 + 1).wrapping_mul(0xA24B_AED4_963E_E407),
            state.tick.0,
            torpedo,
        )
    });
    Faults::roll(&r, pistol, premature, params.arming_distance, planned, u)
}

/// The failure chances on `date` for a drive: OpenSH's historical table, with the impact
/// and magnetic failure rates replaced by the data set's own table where it has one
/// (`tuning::TorpedoTuning::failure_periods`).
fn dated_reliability(
    state: &SimState,
    date: u32,
    propulsion: reliability::Propulsion,
) -> reliability::Reliability {
    let mut r = reliability::reliability(date, propulsion);
    if let Some(p) = state.tuning.torpedo.period(date) {
        r.impact_dud = p.impact_dud;
        r.magnetic_failure = p.magnetic_failure;
    }
    if state.realism.dud_torpedoes {
        r
    } else {
        r.scaled(reliability::OPTION_OFF_SCALE)
    }
}

/// Extra running depth (m) of a torpedo set to `depth` that fails in the waves
/// (`tuning::TorpedoTuning::wave_failure_chance`; with `DudTorpedoes` and the data set's
/// switch only): it then runs at `tuning::WAVE_FAILURE_DEPTH`. 0 otherwise.
pub fn wave_depth_fault(state: &SimState, torpedo: UnitId, depth: f64) -> f64 {
    if !state.realism.dud_torpedoes || state.weapons.config.date.is_none() {
        return 0.0;
    }
    let wind = state.sea.sea_state().map_or(0.0, |s| s.wind.speed);
    let chance = state.tuning.torpedo.wave_failure_chance(depth, wind, 0.0);
    let u = roll(state.seed ^ 0x5DEE_CE66_D1CE_4E5B, state.tick.0, torpedo);
    if u < chance {
        (crate::tuning::WAVE_FAILURE_DEPTH - depth).max(0.0)
    } else {
        0.0
    }
}

/// The registered class id of a torpedo class, adding it at its first use.
fn torpedo_class_id(state: &mut SimState, class: &UnitClass) -> ClassId {
    let found = state.classes.iter().position(|c| {
        c.name == class.name
            && matches!(c.params, ClassParams::Torpedo(_))
            && c.model == class.model
    });
    match found {
        Some(i) => ClassId(i as u32),
        None => state.add_class(class.clone()),
    }
}

/// Launches due salvo torpedoes (`tdc::fire_due`), advances reloads and running torpedoes
/// by one tick; resolves hits and run-outs.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    crate::tdc::fire_due(state, events);
    let tick = state.tick;
    for i in 0..state.weapons.launchers.len() {
        if state.weapons.launchers[i].is_none() {
            continue;
        }
        let unit = UnitId(i as u32);
        let rates = if state.units[i].alive {
            reload_rates(state, unit)
        } else {
            [0.0; 2]
        };
        state.weapons.reload_rates[i] = rates;
        let allowed = transfer_allowed(state, unit);
        let running = allowed.is_ok() && state.units[i].alive;
        // Under the packs' rules an enemy coming near is an alarm: the transfer is broken
        // off and the deck secured (`interrupt_transfer`).
        if allowed == Err(TransferRefusal::EnemyNear)
            && state.weapons.launchers[i]
                .as_ref()
                .is_some_and(|l| l.transfer.is_some())
        {
            interrupt_transfer(state, unit);
        }
        let Some(l) = state.weapons.launchers[i].as_mut() else {
            continue;
        };
        if l.securing > 0.0 {
            l.securing = (l.securing - DT).max(0.0);
        }
        if running && let Some(tr) = l.transfer.as_mut() {
            tr.left -= DT;
            if tr.left <= RELOAD_EPSILON
                && let Some(tr) = l.transfer.take()
            {
                l.finish_transfer(tr);
            }
        }
        for t in &mut l.tubes {
            t.door.tick(t.reloading.is_some());
        }
        for tube in l.tick_reloads(rates) {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TubeReloaded { unit, tube },
            });
        }
    }
    for i in 0..state.units.len() {
        let id = UnitId(i as u32);
        if !state.units[i].alive || state.units[i].kind != UnitKind::Torpedo {
            continue;
        }
        let Some(mut torpedo) = state.weapons.runs[i].clone() else {
            continue;
        };
        let ClassParams::Torpedo(params) = &state.class_of(id).params else {
            continue;
        };
        let params = params.clone();
        let mut body = state.bodies[i];
        let targets = targets(state, id);
        let was_circling = torpedo
            .faults
            .circular_at
            .is_some_and(|d| torpedo.travelled >= d);
        let outcome = run::advance(&mut body, &mut torpedo, &params, &targets, DT, SUBSTEPS);
        if !was_circling
            && torpedo
                .faults
                .circular_at
                .is_some_and(|d| torpedo.travelled >= d)
        {
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::TorpedoCircling { torpedo: id },
            });
        }
        state.bodies[i] = body;
        let impact_roll = torpedo.faults.impact_roll;
        state.weapons.runs[i] = Some(torpedo);
        let tick = state.tick;
        match outcome {
            run::Outcome::Running => {}
            run::Outcome::RanOut => {
                state.units[i].alive = false;
                state.bodies[i].speed = 0.0;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoRanOut { torpedo: id },
                });
            }
            run::Outcome::Premature { position } => {
                state.units[i].alive = false;
                state.bodies[i].speed = 0.0;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoPremature {
                        torpedo: id,
                        position,
                    },
                });
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::Explosion {
                        position,
                        strength: params.impulse,
                    },
                });
            }
            run::Outcome::UnderKeel { target, position } => {
                state.units[i].alive = false;
                state.bodies[i].speed = 0.0;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoHit {
                        torpedo: id,
                        target,
                        position,
                    },
                });
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoUnderKeel {
                        torpedo: id,
                        target,
                    },
                });
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::Explosion {
                        position,
                        strength: params.impulse * reliability::UNDER_KEEL_FACTOR,
                    },
                });
            }
            run::Outcome::Contact {
                target,
                position,
                armed,
            } => {
                state.units[i].alive = false;
                state.bodies[i].speed = 0.0;
                let dated = match state.weapons.config.date {
                    Some(date) => {
                        let r = dated_reliability(state, date, params.propulsion);
                        let angle = body.heading - state.bodies[target.index()].heading;
                        reliability::impact_dud_chance(r.impact_square, r.impact_dud, angle)
                    }
                    _ => 0.0,
                };
                let dud = !armed
                    || impact_roll < dated
                    || roll(state.seed, tick.0, id) < state.weapons.config.dud_chance;
                if dud {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::TorpedoDud {
                            torpedo: id,
                            target,
                        },
                    });
                } else {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::TorpedoHit {
                            torpedo: id,
                            target,
                            position,
                        },
                    });
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::Explosion {
                            position,
                            strength: params.impulse,
                        },
                    });
                }
            }
        }
    }
}

/// Live ships and submarines with a hull, in id order, except the torpedo itself.
fn targets(state: &SimState, torpedo: UnitId) -> Vec<run::Target> {
    state
        .ids()
        .filter(|&t| t != torpedo)
        .filter_map(|t| {
            let u = &state.units[t.index()];
            if !u.alive || u.kind == UnitKind::Torpedo {
                return None;
            }
            Some(run::Target {
                id: t,
                body: state.bodies[t.index()],
                hull: state.weapons.hulls[t.index()]?,
            })
        })
        .collect()
}

/// A uniform number in [0, 1) from the scenario seed, the tick and the unit (no call-order
/// dependence; ADR 0016).
fn roll(seed: u64, tick: u64, unit: UnitId) -> f64 {
    let mut x = seed ^ tick.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (u64::from(unit.0) << 32);
    // splitmix64 finaliser.
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Loads a torpedo class by name (called through `data::load_torpedo_class`).
///
/// `name` is the torpedo's designation as derived from its library node (e.g. `G7a_TI`,
/// `G7e_TII`; see [`load::torpedo_designation`]), case-insensitive, or its type index as
/// decimal text (`"0"`, `"2"`).
pub fn load_torpedo_class(vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
    let classes = load_torpedo_classes(vfs)?;
    let by_type = name.trim().parse::<i32>().ok();
    classes
        .into_iter()
        .find(|c| {
            c.name.eq_ignore_ascii_case(name)
                || matches!((&c.params, by_type), (ClassParams::Torpedo(p), Some(t)) if p.type_index == t)
        })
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
