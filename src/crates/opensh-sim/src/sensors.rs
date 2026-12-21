//! Visual detection and contacts (owner: damage/sensors). Model, numbers and what is a
//! guess: `documentation/simulation/sensors.md`, section "Sensors"; data: `notes/content/rules/sim.md`
//! (`Sim.cfg` `[Visual]`, `Contacts.cfg`), `notes/content/rules/sensors.md` (`Sensors.cfg`).
//!
//! Every live ship, submarine and aircraft observes the units in its eye's band. The detection
//! follows one of two rules (`detect`; `documentation/simulation/sensors.md`, "Detection rule"):
//! the enemy's eyes look once per detection round with a chance from the `Sim.cfg` strength, the
//! player's watch each tick with a chance from the `Sensors.cfg` straight-line rate (the player's
//! crew). A held contact is kept while it is renewed and lost after the precise-contact decay time
//! (`Contacts.cfg`) without a renewal. Hydrophone and active sonar: [`acoustic`]; radar: [`radar`].
//!
//! With a modelled sea (`SimState::sea`) the sea state comes from the waves, a periscope
//! is blind while a wave covers its head, a boat below the surface is seen while its
//! tower breaks the surface.

pub mod acoustic;
pub mod aurora;
mod beamlight;
pub mod blocking;
pub mod clutter;
pub mod daylight;
pub mod decoy;
pub mod detect;
pub mod factors;
pub mod firelight;
mod grace;
pub mod impairment;
pub mod intercept;
pub mod library;
mod observer;
pub mod pack_eye;
mod pass;
pub mod periscope;
pub mod radar;
mod reach;
mod rows;
mod save;
mod sight;
mod table;
pub mod terrain_mask;
pub mod warning;

use observer::*;
pub use pass::*;
pub use sight::*;

use glam::DVec3;
use opensh_core::units::KNOT;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::broad::{IdSet, SweepIndex};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::WaveView;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};
use crate::weather::local_sea;
pub use reach::{ALL_ROUND, SensorRanges, sensor_ranges};
pub(crate) use reach::{Reach, ReachLook};
use rows::Rows;
use table::{TrackRow, TrackTable};

/// Geometric horizon distance per square root of height (m per √m, standard refraction).
const HORIZON_PER_SQRT_M: f64 = 3570.0;
/// Eye height on a surfaced submarine's bridge (m). Guess, consistent with history: the
/// Type VIIC tower top is 4.7 m above the waterline (`notes/history/uboat-performance.md`).
pub const BRIDGE_EYE_HEIGHT: f64 = 5.0;
/// Height of the periscope head above the water at periscope depth (m; guess: depends on
/// the data's periscope depth, see `notes/history/uboat-performance.md`).
pub const PERISCOPE_EYE_HEIGHT: f64 = 1.0;
/// A submarine counts as surfaced up to this depth of its reference point (m; physics'
/// tolerance: the reference point is at sea level when surfaced).
pub const SURFACED_MAX_DEPTH: f64 = crate::physics::model::SURFACED_TOLERANCE;
/// Margin below the ordered periscope depth at which the periscope still clears the water
/// (m).
pub(crate) const PERISCOPE_MARGIN: f64 = 0.5;
/// Visible height of a surfaced submarine's silhouette (hull and tower, m; guess between
/// the historical Type VIIC deck, 1.3 m, and tower top, 4.7 m above the waterline).
const SUBMARINE_SILHOUETTE: f64 = 2.5;
/// Visible height of a ship's silhouette as a share of its mast height.
const SHIP_SILHOUETTE: f64 = 0.4;
/// The visual range (m) of an aircraft without a visual record of its own while the data's
/// value is missing ([`VisualConfig::aircraft_range`]): stock's `AI_Visual` set
/// (`AI_Sensors.dat`, `MaxRange` 8000).
pub const AIRCRAFT_VISUAL_RANGE: f64 = 8000.0;
/// A contact the player's watch holds in sight is re-evaluated every this many ticks
/// (staggered by observer and target), and taken as still in sight in between: a contact
/// leaving sight is noticed up to 0.2 s late, against the 60 s it is kept out of sight
/// (`Contacts.cfg`). Contacts being gained are evaluated every tick, so detection times are
/// unchanged. Performance only (`documentation/simulation/performance.md`, "Performance"). An
/// enemy eye looks at its held contacts again at every one of its rounds.
pub const HELD_RECHECK_TICKS: u64 = 5;

/// The light a hull above the water is seen by at night, at least, by the shore defences'
/// eyes (`land`; the sensors' own detection rule has no such floor).
/// *Fit* to the observation (by an
/// agent playing the original stock game, 2026-12-12; `documentation/simulation/escorts/measurements.md`,
/// "Escorts at night"): on a clear, calm, moonless night destroyers sighted a surfaced
/// Type VIIC coming at 9–10 kn at about 2.3 km within a minute (and the boat's watch
/// reported the ships at long range), which the stock light factors give only at this
/// light (at 0 the boat was sighted after about 6 min at 1.3 km). Periscope heads keep the
/// full darkness (the observer's rule of thumb: night shrinks periscope sightings a great
/// deal). The light holds only out to [`SILHOUETTE_NIGHT_RANGE`]: beyond it a dark hull is
/// seen by the night's own light, and a burning or lit ship farther. Open: overcast or
/// moonlit nights (`daylight` gives their light; not observed).
pub const SILHOUETTE_NIGHT_LIGHT: f64 = 0.7;
/// How far (m) a dark hull's silhouette against the night horizon carries
/// ([`SILHOUETTE_NIGHT_LIGHT`]). *Fit* to the same observation (destroyers sighted the boat at
/// about 2.3 km within a minute; at 3 km the detection time is about 40 s at 2.3–2.5 km)
/// and the observer's rule of thumb that night shrinks sightings a great deal: without the
/// cap the floor let a dark tanker be seen from 13 km.
pub const SILHOUETTE_NIGHT_RANGE: f64 = 3000.0;

/// Light, weather and sea for detection. The daylight comes from the mission's clock
/// (`daylight::SkyClock`: date, time, place, moon, clouds) when one is set.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SensorEnvironment {
    /// Daylight 0 (dark night) .. 1 (full day); dusk and moonlight in between.
    pub daylight: f64,
    /// Meteorological visibility in metres (fog, rain, haze).
    pub visibility: f64,
    /// Sea state 0 (calm) .. 9 (phenomenal), WMO scale. Replaced by the sea's own
    /// (`sea::Sea::douglas_sea_state`) when the simulation models the sea.
    pub sea_state: f64,
}

impl Default for SensorEnvironment {
    fn default() -> Self {
        Self {
            daylight: 1.0,
            visibility: 20_000.0,
            sea_state: 2.0,
        }
    }
}

/// Visual sensor constants: `Sim.cfg` `[Visual]`, `Sensors.cfg` `Visual ...`, `Contacts.cfg`.
/// Defaults are the stock values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualConfig {
    /// Shortest detection time (s).
    pub detection_time: f64,
    /// At sensitivity × effective range the detection time doubles.
    pub sensitivity: f64,
    /// Global fog, light and waves multipliers (`Sim.cfg`).
    pub fog_factor: f64,
    /// See `fog_factor`.
    pub light_factor: f64,
    /// See `fog_factor`.
    pub waves_factor: f64,
    /// Reference target silhouette area (m²).
    pub enemy_surface: f64,
    /// Reference target speed (m/s; the file gives knots).
    pub enemy_speed: f64,
    /// Multiplier on the nominal visual range (`Sensors.cfg`).
    pub range_factor: f64,
    /// Visual fog, light and waves coefficients (`Sensors.cfg`).
    pub family_fog: f64,
    /// See `family_fog`.
    pub family_light: f64,
    /// See `family_fog`.
    pub family_waves: f64,
    /// Weight of the target's aspect on its silhouette area.
    pub aspect: f64,
    /// Weight of the target's speed (wake, bow wave).
    pub enemy_speed_weight: f64,
    /// Weight of the observer's eye height.
    pub height_factor: f64,
    /// Detection-rate multiplier for a recently held contact.
    pub tracking_modifier: f64,
    /// How long after losing a contact the tracking bonus lasts (s).
    pub tracking_decay: f64,
    /// How long a contact out of sight is kept (s; precise sensor contacts).
    pub contact_decay: f64,
    /// Nominal visual range before `range_factor` (m). No data value is known; the long
    /// contact range of `Contacts.cfg` (`[ContactRange] Long`) is used.
    pub nominal_range: f64,
    /// Longest range seen through a periscope (m): the boats' `Periscope` set of
    /// `Sensors.dat` (`MaxRange`; stock and OAE 6000, GWX 5000).
    pub periscope_range: f64,
    /// Lowest target height above the water the AI's eyes see (m): the `AI_Visual` set of
    /// `AI_Sensors.dat` (`MinHeight`; stock 0, OAE and GWX 0.1); it hides a periscope head
    /// just breaking the surface.
    pub ai_min_height: f64,
    /// Longest range the eyes of an aircraft without a visual record of its own see (m): the
    /// `AI_Visual` set of `AI_Sensors.dat` (`MaxRange`; stock 8000). An aircraft whose
    /// `.sns` links a record sees with that one (`sight::ai_eye`).
    pub aircraft_range: f64,
    /// Longest range an AI lookout without a visual record of its own sees (m): the
    /// `AI_Visual` set's `MaxRange` (stock 8000, OAE 9000, GWX 17000).
    pub ai_range: f64,
    /// Longest range the player's bridge watch sees (m): the `Visual` set of `Sensors.dat`
    /// (`MaxRange`; stock 8000, OAE and GWX 16000).
    /// Infinite when the set is missing.
    pub watch_range: f64,
    /// The `AI_Visual` set's `MinRange` (m; the enemy eye's band starts there).
    pub ai_min_range: f64,
    /// The `AI_Visual` set's own `Sensitivity` (0 in every set: `Sim.cfg`'s applies).
    pub ai_sensitivity: f64,
    /// The player's watch's record (`Sensors.dat` `Visual`;
    /// the player's crew: its base rate, sweep, ranges and `Surface`; read as one
    /// all-round sector, as stock's watch is read).
    pub watch: detect::CrewRecord,
    /// ... and through a periscope (`Sensors.dat` `Periscope`).
    pub periscope: detect::CrewRecord,
}

/// The boats' sensor library.
const BOAT_SENSORS: &str = "data/Library/Sensors.dat";
/// The AI units' sensor library.
pub(crate) const AI_SENSORS: &str = "data/Library/AI_Sensors.dat";

/// One contact as an observer knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactView {
    /// The contact.
    pub target: UnitId,
    /// True bearing from the observer (compass radians).
    pub bearing: f64,
    /// Range in metres (as estimated; exact for now).
    pub range: f64,
}

/// What an observer knows about one target.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Track {
    /// 1 marks a ping heard from the target (`acoustic::manual_ping`): the contact is made
    /// at the next step; otherwise 0.
    progress: f64,
    /// Contact held.
    held: bool,
    /// Last tick the target was in sight (valid once seen).
    last_seen: Tick,
    /// Last known position.
    last_position: DVec3,
    /// Velocity when last detected (horizontal, m/s; acoustic sensors).
    last_velocity: DVec3,
    /// When the contact was last lost, if ever.
    lost_at: Option<Tick>,
    /// In sight at the last evaluation (the watch's held contact is re-evaluated every
    /// [`HELD_RECHECK_TICKS`], an enemy eye's at its rounds).
    in_view: bool,
    /// The mean seconds to gain the contact at the present rate (one over the rate), while
    /// the target is in reach and not held (`None` otherwise). Saved with the track, so a
    /// restored patrol reports the same figure before its next evaluation.
    eta: Option<f64>,
}

impl Track {
    /// Seconds until `observer` holds the target: 0 when held, the mean time at the
    /// present rate while it may be detected, `None` out of reach.
    fn time_to_hold(&self) -> Option<f64> {
        if self.held { Some(0.0) } else { self.eta }
    }

    /// Records the present rate per second (sets [`Track::eta`]).
    fn note_rate(&mut self, rate: f64) {
        self.eta = (rate > 0.0 && rate.is_finite()).then(|| 1.0 / rate);
    }
}

/// Sensor table: one row per unit (observer), each with a track per target it has seen
/// or heard (`table`).
#[derive(Debug, Clone, Default)]
pub struct SensorState {
    /// Light, weather and sea. The daylight follows [`SensorState::sky`] when it is set.
    pub environment: SensorEnvironment,
    /// The mission's clock for the daylight (sun, moon, clouds; [`daylight::update`]), set
    /// by the mission loader; `None` keeps the environment's daylight as set by hand.
    pub sky: Option<daylight::SkyClock>,
    /// The light by place for this light update (`daylight::place`; saved with the sky
    /// clock).
    pub(crate) places: daylight::place::PlaceLights,
    /// Visual constants (stock defaults; `VisualConfig::load` for a data set).
    pub visual: VisualConfig,
    /// The light table of the mission's `SeaType` (`daylight::envlight`; `asw::equip`, not
    /// saved): with the sky clock it lights the targets for the detection rules; `None`
    /// keeps the sky's illuminance (`daylight`).
    pub env_light: Option<std::sync::Arc<daylight::envlight::EnvLight>>,
    /// The mission file's `SeaType` (0 Atlantic, 80 Mediterranean, 150 Arctic; campaign
    /// patrols and built-in scenarios 0): which light table [`Self::env_light`] is
    /// (`documentation/simulation/sensors-light-weather.md`). Set by the mission loader, not saved.
    pub sea_type: i64,
    tracks: TrackTable,
    positions: Vec<DVec3>,
    /// Hydrophone and active sonar.
    pub acoustic: acoustic::AcousticState,
    /// The boats' periscopes (raised, lowered).
    pub periscopes: periscope::PeriscopeState,
    /// The boats' own radars (`radar`).
    pub radar: radar::RadarState,
    /// Radar warning receivers (`warning`).
    pub warning: warning::WarningState,
    /// Decoy launchers and the decoys in the water (`decoy`).
    pub decoys: decoy::DecoyState,
    /// The enemy's intercepts of the boats' radars (`intercept`; not saved).
    pub intercept: intercept::InterceptState,
    /// The boats' electronic sets and decoy types and the enemy radars, read by
    /// `library::equip` (`None` before).
    pub electronics: Option<std::sync::Arc<library::ElectronicsLibrary>>,
    /// The equipment tables that turn a boat fit into set names (`library::equip`).
    pub equipment: Option<std::sync::Arc<library::EquipmentTable>>,
    /// The enemy's detection rounds (`detect::Rounds`; `documentation/simulation/sensors.md`).
    pub rounds: detect::Rounds,
    /// Per unit its watch's sweeping beam (`detect::Beam`, the player's boats; a boat set up
    /// from a save starts it at the bow: saved for a load
    /// in step only, `save::restore_in_step`).
    watch_beams: Vec<detect::Beam>,
    /// The ships and boats whose gun last fired a round with a firing effect, and when (the
    /// gun flash, [`GUN_FLASH_FADE`]; saved, so a game saved within 10 s of a round loads
    /// with its light).
    flashes: Vec<(UnitId, Tick)>,
    /// The data set's fire lights (`firelight`; read with the equipping, not saved).
    pub fire_lights: firelight::FireLights,
}

/// A gun flash's light on its own ship or boat: 1 as the round leaves, falling by this
/// much a second, added whole (no weight by direction or distance;
/// `documentation/simulation/sensors-light-weather.md`).
pub const GUN_FLASH_FADE: f64 = 0.1;

/// A light's distance term: luminance × intensity × d ÷ (d + this) for a target d m from
/// the light, nothing from its range on
/// (`documentation/simulation/sensors-light-weather.md`).
pub const LIGHT_NEAR: f64 = 20.0;

/// The distance term of a light `d` m from the target ([`LIGHT_NEAR`]).
pub fn light_by_distance(d: f64) -> f64 {
    let d = d.max(0.0);
    d / (d + LIGHT_NEAR)
}

impl SensorState {
    /// Records this tick's gun flashes from `events` (the last ones, at `tick`): a ship's or
    /// boat's gun firing a round whose gun links a firing effect (`GunParams::muzzle_effect`),
    /// of any kind (deck guns, flak and machine guns alike), any round; an escort's star
    /// shell flashes her too when one of her guns that carries star shells links one
    /// (`documentation/simulation/guns.md`; star shells included). Depth-charge
    /// throwers and other launchers are no guns and give none; shore batteries (`land`) never
    /// flash.
    pub(crate) fn note_flashes(state: &mut SimState, events: &[SimEvent], tick: Tick) {
        let mut fired = Vec::new();
        let ship_or_boat = |unit: UnitId| {
            matches!(
                state.units.get(unit.index()).map(|u| u.kind),
                Some(UnitKind::Ship | UnitKind::Submarine)
            )
        };
        for e in events.iter().rev().take_while(|e| e.tick == tick) {
            match e.kind {
                crate::event::SimEventKind::GunFired { unit, mount, .. }
                    if ship_or_boat(unit)
                        && state
                            .guns
                            .mounts(unit)
                            .get(usize::from(mount))
                            .is_some_and(|m| m.gun.muzzle_effect.is_some()) =>
                {
                    fired.push(unit);
                }
                crate::event::SimEventKind::StarShell { escort, .. }
                    if ship_or_boat(escort)
                        && state.guns.mounts(escort).iter().any(|m| {
                            m.gun.muzzle_effect.is_some()
                                && m.gun
                                    .ammo
                                    .iter()
                                    .any(|a| a.kind == crate::guns::data::AmmoKind::Star)
                        }) =>
                {
                    fired.push(escort);
                }
                _ => {}
            }
        }
        let flashes = &mut state.sensors.flashes;
        let gone = (1.0 / GUN_FLASH_FADE / crate::time::DT).ceil() as u64;
        flashes.retain(|&(u, at)| tick.0.saturating_sub(at.0) < gone && !fired.contains(&u));
        for u in fired {
            if !flashes.iter().any(|&(f, _)| f == u) {
                flashes.push((u, tick));
            }
        }
    }

    /// The gun flash's light on unit `id` at `tick` (0..1, [`GUN_FLASH_FADE`]).
    pub fn gun_flash(&self, id: UnitId, tick: Tick) -> f64 {
        self.flashes
            .iter()
            .find(|&&(u, _)| u == id)
            .map_or(0.0, |&(_, at)| {
                let age = tick.0.saturating_sub(at.0) as f64 * crate::time::DT;
                (1.0 - GUN_FLASH_FADE * age).max(0.0)
            })
    }
}

impl SensorState {
    /// Puts the watches' and the acoustic sets' sweeping beams back at their start, as on a
    /// boat set up from a save (`documentation/simulation/sensors-radar.md`;
    /// [`crate::SimState::apply_load_resets`]), and marks the radar table loaded (with the
    /// packs' type depths the player's radar is off from the next tick, `radar::update`;
    /// not on a load in step, which must leave both machines equal).
    pub(crate) fn apply_load_resets(&mut self) {
        self.watch_beams.fill(detect::Beam::default());
        self.acoustic.reset_beams();
        self.radar.mark_loaded();
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        self.tracks.push_row();
        self.positions.push(DVec3::ZERO);
        self.watch_beams.push(detect::Beam::default());
        self.rounds.widen(self.positions.len());
        // Deepest reference-point depth with a raised periscope above water (submarines).
        let limit = match &class.params {
            ClassParams::Submarine(p) => {
                p.depths.reference_depth(p.depths.periscope) + PERISCOPE_MARGIN
            }
            _ => 0.0,
        };
        self.periscopes.on_spawn(class, limit);
        self.acoustic.on_spawn(class);
        self.radar.on_spawn(class);
        self.warning.on_spawn(class);
        self.decoys.on_spawn(class);
    }

    /// A unit taken out of the scenario (`mission::remove_units`, a landed aircraft): the
    /// tracks it held are freed. Units are never removed from the tables, so a patrol that
    /// streams units in and out grew these rows with the square of the units it had ever
    /// streamed in (`documentation/simulation/performance.md`, "Long patrols").
    pub fn release(&mut self, id: UnitId) {
        self.tracks.release_row(id.index());
        self.acoustic.release(id);
        self.radar.release(id);
        self.warning.release(id);
        self.decoys.release(id);
    }

    /// Drops the other observers' idle visual, hydrophone and sonar tracks of the targets
    /// `gone` names (units released for good, `SimState::release_unit`): no pass visits
    /// them again and nothing reads a track that is not held (`table::TrackTable::forget`).
    pub fn forget_released(&mut self, gone: impl Fn(usize) -> bool) {
        self.tracks.forget(&gone);
        self.acoustic.forget(&gone);
    }

    /// The contacts an observer currently holds, in target order, with bearing and range
    /// from the observer's position to the target's last known position.
    pub fn contacts_of(&self, observer: UnitId) -> Vec<ContactView> {
        let Some(row) = self.tracks.row(observer.index()) else {
            return Vec::new();
        };
        let from = self.positions[observer.index()];
        row.iter()
            .filter(|(_, t)| t.held)
            .map(|(j, t)| {
                let d = t.last_position - from;
                ContactView {
                    target: UnitId(j as u32),
                    bearing: opensh_core::angle::bearing_of(d),
                    range: (d.x * d.x + d.z * d.z).sqrt(),
                }
            })
            .collect()
    }

    /// The last visual fix of `target` held by `observer`.
    pub fn visual_fix(&self, observer: UnitId, target: UnitId) -> Option<acoustic::Fix> {
        let t = self.tracks.get(observer.index(), target.index())?;
        t.held.then_some(acoustic::Fix {
            position: t.last_position,
            velocity: t.last_velocity,
            at: t.last_seen,
        })
    }

    /// True if `observer` holds `target`.
    pub fn holds(&self, observer: UnitId, target: UnitId) -> bool {
        self.tracks
            .get(observer.index(), target.index())
            .is_some_and(|t| t.held)
    }

    /// The targets `observer` holds, in id order: exactly those [`SensorState::holds`] is
    /// true for, found among the few its tracks are busy with instead of every unit.
    pub(crate) fn held_by(&self, observer: UnitId) -> impl Iterator<Item = UnitId> + '_ {
        self.tracks
            .busy_of(observer.index())
            .into_iter()
            .flat_map(crate::broad::IdSet::iter)
            .map(|t| UnitId(t as u32))
            .filter(move |&t| self.holds(observer, t))
    }

    /// Seconds until `observer` holds `target` by any of its sensors (sight, hydrophone,
    /// active sonar): 0 when held, the mean time at the present rate (one over the rate;
    /// the enemy's rounds add their wait) while it may be detected, `None` while the target
    /// is out of every sensor's reach.
    pub fn time_to_detect(&self, observer: UnitId, target: UnitId) -> Option<f64> {
        let visual = self
            .tracks
            .get(observer.index(), target.index())
            .and_then(Track::time_to_hold);
        [visual, self.acoustic.time_to_detect(observer, target)]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)
    }

    /// Marks `target` held by `observer` (tests of the systems that read contacts).
    #[cfg(test)]
    pub(crate) fn force_hold(&mut self, observer: UnitId, target: UnitId) {
        self.tracks.track_mut(observer.index(), target.index()).held = true;
    }
}

/// A silhouette's area: fixed, or blended between side-on and end-on by the aspect.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// The same from every side (an aircraft, periscope heads).
    Fixed(f64),
    /// A hull: side-on and end-on areas (m²).
    Aspect { side: f64, end: f64 },
}

/// The observer's terms of the visual range (computed once per observer and tick).
#[derive(Debug, Clone, Copy, PartialEq)]
struct EyeTerms {
    /// The eye's height (m).
    height: f64,
    /// √eye (horizon distance).
    root: f64,
}

/// Visual detection's per-unit buffers, refilled every tick (`scratch`). Empty
/// `local_visibility`: no visibility field (the environment's everywhere).
#[derive(Default)]
pub(crate) struct VisualScratch {
    /// The units that start a detection round this tick (`begin_rounds`).
    due: Vec<UnitId>,
    /// The units that look or are seen this tick (not removed, in play), in id order.
    play: Vec<UnitId>,
    lookouts: Rows<f64>,
    glow: Rows<f64>,
    local_visibility: Vec<f64>,
    scope_eyes: Rows<Option<f64>>,
    scopes: Rows<Option<[Option<periscope::RaisedMast>; 2]>>,
    flare: Rows<f64>,
    shown: Rows<Option<Shown>>,
    velocities: Rows<DVec3>,
    /// The targets shown, by position (broad phase).
    index: SweepIndex,
    /// The targets one observer's pass visits.
    visit: IdSet,
    /// Per block of the passes: its visit buffer and events.
    lanes: Vec<(IdSet, Vec<SimEvent>)>,
    /// The player boats' tracks before this tick's passes (`terrain_mask`).
    terrain: terrain_mask::Before,
    /// The hulls that hide others from the player's sensors this tick (`blocking`).
    screens: blocking::Screens,
}

/// What a target shows this tick, whoever looks (computed once per target and tick).
#[derive(Debug, Clone, Copy)]
struct Shown {
    shape: Shape,
    /// Top height above the water (m) and its square root.
    top: f64,
    top_root: f64,
    /// The environment where the target is (its `daylight` the light without the sun's
    /// term: see `light`).
    env: SensorEnvironment,
    /// The light on the target, by the direction it is seen from.
    light: TargetLight,
    /// Its parts as the enemy's eyes count them (`sight::SeenParts`).
    seen: sight::SeenParts,
}

/// The light on a target for the detection rules (`daylight::envlight`): the ambient
/// light plus the sun's light weighted by the line of sight, then the data set's moonlight
/// factor (not for the enemy's eyes where the set's night light factor carries the moon),
/// plus the light of a fire, star shell or searchlight on it
/// (`documentation/simulation/sensors-light-weather.md`; each other light
/// adds its own luminance × intensity).
#[derive(Debug, Clone, Copy)]
struct TargetLight {
    /// Ambient luminance (or the sky's daylight without a light table).
    ambient: f64,
    /// Sun-light luminance × `SunLightMultiplication` (0 without a light table).
    sun: f64,
    /// The sun's azimuth and altitude (degrees).
    sun_azimuth: f64,
    sun_altitude: f64,
    /// The data set's moonlight factor (`pass::as_seen`).
    moonlit: Option<(factors::Moonlight, f64)>,
    /// Whether the moonlight factor acts on the enemy's eyes too (`pass::moon_reaches_enemy`).
    moon_for_enemy: bool,
    /// The fires' and star shells' light on the target (luminance × intensity × the
    /// distance term, before [`LAMP_WEIGHT`]).
    lamp: f64,
    /// The burning searchlights' light on the target, by the line of sight (`beamlight`).
    beams: beamlight::BeamLight,
    /// Her own gun flash ([`GUN_FLASH_FADE`]), added whole.
    flash: f64,
}

/// The half-cosine weight of another light: the angle between the light object's own axis
/// and the line of sight, the light's place playing no part; an upright axis and a level
/// line give ½ (A? for any model that turns its
/// light; *ours*: no light model's axis is read, all taken upright).
const LAMP_WEIGHT: f64 = 0.5;

impl TargetLight {
    /// The light on the target seen along compass bearing `bearing_deg` by an enemy eye
    /// (`ai_eye`) or the player's side.
    fn towards(&self, bearing_deg: f64, ai_eye: bool) -> f64 {
        let w = if self.sun > 0.0 {
            daylight::envlight::sun_weight(bearing_deg, self.sun_azimuth, self.sun_altitude)
        } else {
            0.0
        };
        let moonlit = self.moonlit.filter(|_| !ai_eye || self.moon_for_enemy);
        pass::as_seen(self.ambient + self.sun * w, moonlit)
            + self.lamp * LAMP_WEIGHT
            + self.beams.towards(bearing_deg)
            + self.flash
    }
}

/// Margin on the culling bound for the rounding of its different order of operations.
const CULL_MARGIN: f64 = 1.0e-6;

/// Applies the radar, warning receiver and decoy orders.
pub fn apply_electronics_order(
    state: &mut SimState,
    order: crate::command::Order,
    events: &mut Vec<SimEvent>,
) {
    use crate::command::Command;
    match order.command {
        Command::Radar(c) => radar::apply(state, order.unit, c),
        Command::RadarWarning(on) => warning::apply(state, order.unit, on),
        Command::LaunchDecoy => decoy::launch(state, order.unit, events),
        _ => {}
    }
}

/// What lights a target and where it stands in the weather (`shown_target`): its raised
/// periscopes (`periscope::exposure`), its own fire's glow, star shells over it, the
/// searchlights on it and the visibility where it is (`None`: the environment's).
#[derive(Debug, Clone, Copy)]
struct Lit {
    scope: Option<(f64, f64, f64)>,
    /// Its raised masts above the water (`periscope::masts`).
    masts: [Option<periscope::RaisedMast>; 2],
    glow: f64,
    flare: f64,
    /// The burning searchlights' light on it (`beamlight`).
    beams: beamlight::BeamLight,
    /// Her own gun flash ([`SensorState::gun_flash`]).
    flash: f64,
    visibility: Option<f64>,
    /// The data set's moonlight and the moon's weight ([`moonlit`]).
    moonlit: Option<(factors::Moonlight, f64)>,
}

/// What every observer's visual pass reads ([`update`], [`observe`]).
#[derive(Clone, Copy)]
struct Look<'a> {
    state: &'a SimState,
    tick: Tick,
    n: usize,
    cfg: &'a VisualConfig,
    /// The largest √top over the targets shown (the horizon's culling bound).
    widest_top_root: f64,
    /// The scenario seed (the detection draws).
    seed: u64,
    /// The enemy's detection rounds.
    rounds: &'a detect::Rounds,
    /// Visit every target (`SimState::set_brute_force_pairs`).
    brute: bool,
    realistic: bool,
    night_visibility: f64,
    /// The night's fog distance on the player's side's visibility
    /// (`factors::NightFogDistance::visibility_scale`; 1 without).
    night_fog: f64,
    lookouts: &'a [f64],
    local_visibility: &'a [f64],
    scope_eyes: &'a [Option<f64>],
    shown: &'a [Option<Shown>],
    velocities: &'a [DVec3],
    index: &'a SweepIndex,
    /// The hulls that hide others from the player's watch.
    screens: &'a blocking::Screens,
}

/// Fewest observers that look (alive, in play) for which the visual passes go to the
/// shared worker pool
/// (`opensh_core::parallel`, threads started once; `documentation/simulation/performance.md`,
/// "Visual passes on the worker pool").
const PARALLEL_OBSERVERS: usize = 128;
/// Observers per block of the visual passes: a block is one item of the pool's work, with
/// its own visit buffer and events (joined in block order, so in observer order).
const OBSERVERS_PER_BLOCK: usize = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_are_capped_by_their_sets() {
        // Synthetic set ranges.
        let cfg = VisualConfig {
            ai_range: 9000.0,
            watch_range: 16_000.0,
            aircraft_range: 8000.0,
            periscope_range: 6000.0,
            ..VisualConfig::default()
        };
        assert_eq!(cfg.eye_cap(false, false, false), 9000.0);
        assert_eq!(cfg.eye_cap(false, true, false), 8000.0);
        assert_eq!(cfg.eye_cap(true, false, false), 16_000.0);
        assert_eq!(cfg.eye_cap(true, false, true), 6000.0);
    }

    #[test]
    fn night_and_fog_lower_the_enemy_eyes_rate() {
        // Stock keys, a 626 m² target at 2 km.
        let cfg = VisualConfig::default();
        let sight = |daylight, visibility| Sighting {
            distance: 2000.0,
            band: (0.0, 8000.0),
            env: SensorEnvironment {
                daylight,
                visibility,
                sea_state: 2.0,
            },
            area: 626.0,
            seen: 626.0,
            min_surface: 0.0,
            target_speed: 0.0,
            own_speed: 0.0,
            target_share: 0.0,
            own_share: 0.0,
            eye: 10.0,
            top: 12.0,
            waves: 0.2,
            wave_height: 0.1,
        };
        let day = cfg.ai_rate(&sight(1.0, 20_000.0), 0.0);
        assert!(day > 0.0);
        assert!(cfg.ai_rate(&sight(0.14, 20_000.0), 0.0) < day);
        assert_eq!(cfg.ai_rate(&sight(1.0, 1500.0), 0.0), 0.0);
        // The crew's watch: no threshold, slower by night.
        let watch = cfg.crew_rate(&sight(1.0, 20_000.0), &cfg.watch, true, None);
        let night = cfg.crew_rate(&sight(0.14, 20_000.0), &cfg.watch, true, None);
        assert!(watch > 0.0 && night < watch, "{watch} {night}");
    }

    /// The crew's haze dims a target by its distance over the visibility at every distance
    /// and in every visibility: no step where the visibility passes the set's range.
    #[test]
    fn the_crews_haze_has_no_step_at_the_sets_range() {
        let cfg = VisualConfig::default();
        let rate = |distance: f64, visibility: f64| {
            let sight = Sighting {
                distance,
                band: (0.0, 8000.0),
                env: SensorEnvironment {
                    daylight: 1.0,
                    visibility,
                    sea_state: 2.0,
                },
                area: 6000.0,
                seen: 6000.0,
                min_surface: 0.0,
                target_speed: 0.0,
                own_speed: 0.0,
                target_share: 0.0,
                own_share: 0.0,
                eye: 10.0,
                top: 12.0,
                waves: 0.2,
                wave_height: 0.1,
            };
            cfg.crew_rate(&sight, &cfg.watch, true, None)
        };
        let clear = rate(6000.0, 1.0e12);
        assert!(clear > 0.0);
        let (under, over) = (rate(6000.0, 7999.0), rate(6000.0, 8001.0));
        assert!((over / under - 1.0).abs() < 0.01, "{under} {over}");
        for visibility in [8001.0, 12_000.0, 20_000.0] {
            let share = rate(6000.0, visibility) / clear;
            let haze = 1.0 - 6000.0 / visibility * cfg.family_fog;
            assert!(
                (share - haze).abs() < 1e-6,
                "{visibility} m: {share} {haze}"
            );
        }
    }
}
