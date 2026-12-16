//! Visual detection and contacts (owner: damage/sensors). Model, numbers and what is a
//! guess: `documentation/simulation/sensors.md`, section "Sensors"; data: `notes/content/rules/sim.md`
//! (`Sim.cfg` `[Visual]`, `Contacts.cfg`), `notes/content/rules/sensors.md` (`Sensors.cfg`).
//!
//! Every live ship and submarine observes every other unit each tick. A target inside the
//! observer's effective visual range builds up detection progress at the rate 1/t, with
//! the detection time t growing linearly with range (`Sim.cfg`: at sensitivity × range
//! the time doubles); at 1 the contact is gained. A held contact is kept while in range and
//! lost after the precise-contact decay time (`Contacts.cfg`) out of range; within the
//! tracking-bonus time (`Sensors.cfg`) it is re-acquired almost at once. Hydrophone and
//! active sonar: [`acoustic`]. Radar comes later.
//!
//! With a modelled sea (`SimState::sea`) the sea state comes from the waves, a periscope
//! is blind while a wave covers its head, a boat below the surface is seen while its
//! tower breaks the surface, and crests hide low targets ([`wave_masking`]).

pub mod acoustic;
pub mod clutter;
pub mod daylight;
pub mod decoy;
pub mod factors;
pub mod intercept;
pub mod library;
pub mod periscope;
pub mod radar;
mod reach;
mod save;
mod table;
pub mod warning;

use glam::DVec3;
use opensh_core::units::KNOT;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::broad::{IdSet, SweepIndex};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::WaveView;
use crate::scratch::fill_live;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};
use crate::weather::local_sea;
pub(crate) use reach::{Reach, ReachLook};
use table::{TrackRow, TrackTable};

/// Geometric horizon distance per square root of height (m per √m, standard refraction).
const HORIZON_PER_SQRT_M: f64 = 3570.0;
/// Eye height that the height factor is relative to (a submarine's bridge, m).
const REFERENCE_EYE_HEIGHT: f64 = 5.0;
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
/// An aircraft's visual range is capped at its visual set's range (m): the stock
/// `AI_Visual` set of `AI_Sensors.dat` (`MaxRange` 8000, which every stock aircraft's
/// `.sns` links); only the fallback when the set's own value is missing
/// ([`VisualConfig::aircraft_range`]).
pub const AIRCRAFT_VISUAL_RANGE: f64 = 8000.0;
/// Largest loss of range at the roughest sea (sea state 9), before the waves factor.
const WAVES_MAX_LOSS: f64 = 0.5;
/// Largest loss of range for a target hidden by crests (crest height ≥ its visible
/// height), before the waves factor. *Guess.*
const WAVES_MASK_LOSS: f64 = 0.6;

/// Merchant lookouts' range against a periscope, as a share of a warship's. *Guess*, from the
/// observer's rule of thumb (2026-12-12, from play; not data): merchant lookouts are much less
/// sharp than escorts'.
pub const MERCHANT_PERISCOPE_LOOKOUT: f64 = 0.5;

/// A held contact in sight is re-evaluated every this many ticks (staggered by observer and
/// target), and taken as still in sight in between: a contact leaving sight is noticed up to
/// 0.2 s late, against the 60 s it is kept out of sight (`Contacts.cfg`). Contacts being
/// gained are evaluated every tick, so detection times are unchanged. Performance only
/// (`documentation/simulation/core.md`, "Performance").
pub const HELD_RECHECK_TICKS: u64 = 5;

/// Time (s) over which an interrupted detection's full progress fades away. *Guess.*
pub const PROGRESS_FADE: f64 = 60.0;
/// The light a hull above the water (a ship, a surfaced boat) is seen by at night, at
/// least: its silhouette against the night sky's horizon. *Fit* to the observation (by an
/// agent playing the original stock game, 2026-12-12; `documentation/simulation/README.md`,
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
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// Longest range an aircraft's eyes see (m): the `AI_Visual` set of `AI_Sensors.dat`
    /// (`MaxRange`, which every aircraft's `.sns` links; stock 8000).
    pub aircraft_range: f64,
}

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            detection_time: 0.5,
            sensitivity: 0.01,
            fog_factor: 1.0,
            light_factor: 1.0,
            waves_factor: 1.0,
            enemy_surface: 400.0,
            enemy_speed: 15.0 * KNOT,
            range_factor: 0.5,
            family_fog: 1.0,
            family_light: 0.8,
            family_waves: 0.8,
            aspect: 0.9,
            enemy_speed_weight: 0.2,
            height_factor: 0.5,
            tracking_modifier: 600.0,
            tracking_decay: 200.0,
            contact_decay: 60.0,
            nominal_range: 20_000.0,
            periscope_range: 6000.0,
            ai_min_height: 0.0,
            aircraft_range: AIRCRAFT_VISUAL_RANGE,
        }
    }
}

impl VisualConfig {
    /// Reads `data/Cfg/Sim.cfg`, `Sensors.cfg`, `Contacts.cfg` and the sensor libraries
    /// (`Sensors.dat` `Periscope`, `AI_Sensors.dat` `AI_Visual`); missing files or keys keep
    /// the stock default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let read = |path: &str| match vfs.read(path) {
            Ok(bytes) => Some(Ini::parse(&bytes, Comments::Inline)),
            Err(e) => {
                tracing::warn!("{path}: {e}; visual sensor defaults used");
                None
            }
        };
        let set = |ini: &Option<Ini>, section: &str, key: &str, field: &mut f64| match ini
            .as_ref()
            .and_then(|i| i.section(section)?.get_f64(key))
        {
            Some(v) => *field = v,
            None => tracing::warn!("[{section}] {key} missing; default {field} used"),
        };
        let sim = read("data/Cfg/Sim.cfg");
        set(&sim, "Visual", "Detection time", &mut c.detection_time);
        set(&sim, "Visual", "Sensitivity", &mut c.sensitivity);
        set(&sim, "Visual", "Fog factor", &mut c.fog_factor);
        set(&sim, "Visual", "Light factor", &mut c.light_factor);
        set(&sim, "Visual", "Waves factor", &mut c.waves_factor);
        set(&sim, "Visual", "Enemy surface factor", &mut c.enemy_surface);
        let mut knots = c.enemy_speed / KNOT;
        set(&sim, "Visual", "Enemy speed factor", &mut knots);
        c.enemy_speed = knots * KNOT;
        let sensors = read("data/Cfg/Sensors.cfg");
        let s = "SensorParameters";
        set(&sensors, s, "Visual range factor", &mut c.range_factor);
        set(&sensors, s, "Visual fog factor", &mut c.family_fog);
        set(&sensors, s, "Visual light factor", &mut c.family_light);
        set(&sensors, s, "Visual waves factor", &mut c.family_waves);
        set(&sensors, s, "Visual aspect", &mut c.aspect);
        set(&sensors, s, "Visual enemy speed", &mut c.enemy_speed_weight);
        set(
            &sensors,
            s,
            "Visual sensor height factor",
            &mut c.height_factor,
        );
        set(
            &sensors,
            s,
            "Visual already tracking modifier",
            &mut c.tracking_modifier,
        );
        set(&sensors, s, "Visual decay time", &mut c.tracking_decay);
        let contacts = read("data/Cfg/Contacts.cfg");
        set(
            &contacts,
            "ContactSettings",
            "Decay Time For Precise Sensor Contacts",
            &mut c.contact_decay,
        );
        set(&contacts, "ContactRange", "Long", &mut c.nominal_range);
        if let Some(r) = sensor_set_value(vfs, BOAT_SENSORS, "SensorData", "Periscope", "MaxRange")
            .filter(|r| *r > 0.0)
        {
            c.periscope_range = r;
        }
        if let Some(h) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "MinHeight") {
            c.ai_min_height = h.max(0.0);
        }
        if let Some(r) = sensor_set_value(vfs, AI_SENSORS, "obj_Sensor", "AI_Visual", "MaxRange")
            .filter(|r| r.is_finite() && *r > 0.0)
        {
            c.aircraft_range = r;
        }
        c
    }
}

/// The boats' sensor library.
const BOAT_SENSORS: &str = "data/Library/Sensors.dat";
/// The AI units' sensor library.
pub(crate) const AI_SENSORS: &str = "data/Library/AI_Sensors.dat";

/// One value of the sensor set `name` (controller class `class`) in the library `path`;
/// `None` (logged) when the file, the set or the value is missing.
pub(crate) fn sensor_set_value(
    vfs: &Vfs,
    path: &str,
    class: &str,
    name: &str,
    key: &str,
) -> Option<f64> {
    use opensh_formats::controllers;
    // Shared with the other readers of the library file (`opensh_assets::shared::scene`).
    let dat = opensh_assets::shared::scene(vfs, path)
        .map_err(|e| tracing::warn!("{path}: {e}; visual sensor defaults used"))
        .ok()?;
    let found = dat.controllers.iter().find_map(|c| {
        if c.class != class || !dat.name(c.target)?.trim().eq_ignore_ascii_case(name) {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        body.tree()?.number(key)
    });
    if found.is_none() {
        tracing::warn!("{path}: {name} {key} missing; default used");
    }
    found
}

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
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Track {
    /// Detection progress 0..1 while not held.
    progress: f64,
    /// Contact held.
    held: bool,
    /// Last tick the target was in sight (valid once seen).
    last_seen: Tick,
    /// Last known position.
    last_position: DVec3,
    /// Velocity when last detected (horizontal, m/s; acoustic sensors).
    last_velocity: DVec3,
    /// When the contact was last lost (tracking bonus), if ever.
    lost_at: Option<Tick>,
    /// In sight at the last evaluation (a held contact is re-evaluated every
    /// [`HELD_RECHECK_TICKS`]).
    in_view: bool,
    /// Seconds still needed to gain the contact at the present rate, while it builds up
    /// (`None` when the target is out of reach or already held). Saved with the track, so a
    /// restored patrol reports the same figure before its next evaluation.
    eta: Option<f64>,
}

impl Track {
    /// Seconds until `observer` holds the target: 0 when held, the time still needed while
    /// the detection builds up, `None` out of reach.
    fn time_to_hold(&self) -> Option<f64> {
        if self.held { Some(0.0) } else { self.eta }
    }

    /// Records one tick of progress at `rate / time` per second (sets [`Track::eta`]).
    fn note_eta(&mut self, rate: f64, time: f64) {
        self.eta =
            (rate > 0.0 && time.is_finite()).then(|| (1.0 - self.progress).max(0.0) * time / rate);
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
    /// The light by place for this light update (`daylight::place`; not saved).
    pub(crate) places: daylight::place::PlaceLights,
    /// Visual constants (stock defaults; `VisualConfig::load` for a data set).
    pub visual: VisualConfig,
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
}

impl SensorState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        self.tracks.push_row();
        self.positions.push(DVec3::ZERO);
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
    /// streamed in (`documentation/simulation/core.md`, "Long patrols").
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
    /// active sonar): 0 when held, the time still needed while a detection builds up at
    /// its present rate, `None` while the target is out of every sensor's reach.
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

/// True if sensors may hold a unit of this class (`ShipParams::contact`: props without a
/// recognition page, such as buoys, icebergs and wrecks, are never contacts).
pub(crate) fn is_contact(params: &ClassParams) -> bool {
    match params {
        ClassParams::Ship(p) => p.contact,
        ClassParams::Submarine(p) => p.ship.contact,
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => true,
    }
}

/// An observer's eye: height above the water, or `None` if it cannot see (dead, torpedo,
/// submarine without a raised periscope above the water: `scope_eye`,
/// [`periscope::eye`]).
fn eye_height(kind: UnitKind, body: &Body, height: f64, scope_eye: Option<f64>) -> Option<f64> {
    match kind {
        UnitKind::Ship => Some((0.6 * height).max(BRIDGE_EYE_HEIGHT)),
        UnitKind::Submarine => {
            if body.depth() <= SURFACED_MAX_DEPTH {
                Some(BRIDGE_EYE_HEIGHT)
            } else {
                scope_eye
            }
        }
        UnitKind::Aircraft => Some(body.position.y.max(1.0)),
        UnitKind::Torpedo => None,
    }
}

/// True while a wave covers the periscope head of a boat at `body` (calm-water pose) with
/// the wave motion `wave`. The head stands [`PERISCOPE_EYE_HEIGHT`] above mean sea level
/// at the ordered periscope depth (`periscope_limit` − margin) and moves with the boat's
/// depth and heave; the water at midship is the wave surface.
pub fn periscope_dipped(body: &Body, periscope_limit: f64, wave: &WaveView) -> bool {
    wave.active && periscope_clearance(body, periscope_limit, wave) <= 0.0
}

/// Height of the periscope head above the local water (m; negative = under water).
pub fn periscope_clearance(body: &Body, periscope_limit: f64, wave: &WaveView) -> f64 {
    let scope_depth = periscope_limit - PERISCOPE_MARGIN;
    PERISCOPE_EYE_HEIGHT + (scope_depth - body.depth()) + wave.pose.heave - wave.surface
}

/// How far a boat's tower top stands above the local water (m; negative = under water):
/// the tower top `height` above the calm-water reference point, plus heave, minus the
/// wave surface at midship. Only meaningful while the waves are sampled at the hull.
pub fn tower_exposure(body: &Body, height: f64, wave: &WaveView) -> f64 {
    height + body.position.y + wave.pose.heave - wave.surface
}

/// Range multiplier for a target whose visible height is `visible` (m) in a sea of
/// significant height `hs` (m): crests (about `H_s/2` high) hide a low target, so
/// `1 − k·WAVES_MASK_LOSS·min(1, H_s/(2·visible))` with `k` the visual waves factor
/// (`Sim.cfg` × `Sensors.cfg`, as for the sea-state term).
pub fn wave_masking(cfg: &VisualConfig, hs: f64, visible: f64) -> f64 {
    if hs <= 0.0 {
        return 1.0;
    }
    let kw = (cfg.waves_factor * cfg.family_waves).clamp(0.0, 1.0);
    let hidden = (hs / (2.0 * visible.max(0.1))).min(1.0);
    1.0 - kw * WAVES_MASK_LOSS * hidden
}

/// A target's silhouette, independent of the observer: its shape (area or side/end
/// areas), top height (m) and visible height (m), or `None` if it is not visible at all
/// (submerged submarine, torpedo, wreck under water). A boat below the surface is seen
/// while its tower breaks the waves ([`tower_exposure`]; only where the waves are sampled)
/// or by its raised periscopes (`scope`: [`periscope::exposure`], area and head height),
/// whichever shows more.
fn silhouette(
    kind: UnitKind,
    body: &Body,
    dims: &crate::damage::HullProfile,
    wave: &WaveView,
    scope: Option<(f64, f64)>,
) -> Option<(Shape, f64, f64)> {
    let tower = match kind {
        UnitKind::Submarine if body.depth() > SURFACED_MAX_DEPTH && wave.active => {
            Some(tower_exposure(body, dims.height, wave)).filter(|e| *e > 0.0)
        }
        _ => None,
    };
    let (visible, top) = match kind {
        UnitKind::Ship => (SHIP_SILHOUETTE * dims.height, dims.height + body.position.y),
        UnitKind::Submarine if body.depth() <= SURFACED_MAX_DEPTH => {
            (SUBMARINE_SILHOUETTE, dims.height + body.position.y)
        }
        UnitKind::Submarine => {
            let tower_area = tower.map_or(0.0, |e| dims.length * e.min(SUBMARINE_SILHOUETTE));
            match (tower, scope) {
                (_, Some((area, head))) if area >= tower_area => {
                    return Some((Shape::Fixed(area), head, head));
                }
                (Some(exposed), _) => (exposed.min(SUBMARINE_SILHOUETTE), exposed),
                _ => return None,
            }
        }
        _ => return None,
    };
    if top <= 0.0 {
        return None;
    }
    let shape = Shape::Aspect {
        side: dims.length * visible,
        end: dims.beam * visible,
    };
    Some((shape, top, visible))
}

/// A silhouette's area: fixed, or blended between side-on and end-on by the aspect.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// The same from every side (an aircraft, periscope heads).
    Fixed(f64),
    /// A hull: side-on and end-on areas (m²).
    Aspect { side: f64, end: f64 },
}

impl Shape {
    /// The area (m²) of a target at `body` seen from `from`, with the aspect weight
    /// `aspect_weight`.
    fn area(self, body: &Body, from: DVec3, aspect_weight: f64) -> f64 {
        match self {
            Self::Fixed(area) => area,
            Self::Aspect { side, end } => {
                let los = body.position - from;
                let bearing = los.x.atan2(-los.z);
                let aspect = (bearing - body.heading).sin().abs();
                let seen = side * aspect + end * (1.0 - aspect);
                (1.0 - aspect_weight) * side + aspect_weight * seen
            }
        }
    }

    /// An upper bound of [`Shape::area`] from any side.
    fn max_area(self, aspect_weight: f64) -> f64 {
        match self {
            Self::Fixed(area) => area,
            Self::Aspect { side, end } => {
                (1.0 - aspect_weight).abs() * side.abs() + aspect_weight.abs() * side.max(end).abs()
            }
        }
    }
}

/// The observer's terms of the visual range (computed once per observer and tick).
#[derive(Debug, Clone, Copy, PartialEq)]
struct EyeTerms {
    /// Range gain of the eye height (`(eye / 5 m)^(0.5 × height factor)`).
    gain: f64,
    /// √eye (horizon distance).
    root: f64,
}

impl EyeTerms {
    fn new(cfg: &VisualConfig, eye: f64) -> Self {
        Self {
            gain: (eye / REFERENCE_EYE_HEIGHT).powf(0.5 * cfg.height_factor),
            root: eye.max(0.0).sqrt(),
        }
    }
}

/// Effective visual range (m) of an observer with eye height `eye` against a target of
/// silhouette `area`, top height `top` and speed `speed` in `env`.
pub fn visual_range(
    cfg: &VisualConfig,
    env: &SensorEnvironment,
    eye: f64,
    area: f64,
    top: f64,
    speed: f64,
) -> f64 {
    visual_range_from(
        cfg,
        env,
        EyeTerms::new(cfg, eye),
        area,
        top.max(0.0).sqrt(),
        speed,
    )
}

/// [`visual_range`] from the observer's precomputed terms and √top (same arithmetic).
fn visual_range_from(
    cfg: &VisualConfig,
    env: &SensorEnvironment,
    eye: EyeTerms,
    area: f64,
    top_root: f64,
    speed: f64,
) -> f64 {
    let mut r = cfg.nominal_range * cfg.range_factor;
    r *= (area / cfg.enemy_surface).sqrt().clamp(0.02, 3.0);
    r *= 1.0 + cfg.enemy_speed_weight * (speed.abs() / cfg.enemy_speed).min(2.0);
    r *= eye.gain;
    let kf = (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0);
    r *= 1.0 - kf + kf * (env.visibility / r).min(1.0);
    let kl = (cfg.light_factor * cfg.family_light).clamp(0.0, 1.0);
    r *= 1.0 - kl * (1.0 - env.daylight.clamp(0.0, 1.0));
    r *= waves_term(cfg, env.sea_state);
    let horizon = HORIZON_PER_SQRT_M * (eye.root + top_root);
    r.min(horizon)
}

/// The visual range's waves term in sea state `sea_state` (WMO 0..9): `1 − k·`
/// [`WAVES_MAX_LOSS`]`·sea/9`, `k` the visual waves factor (Sim × family). The sea is the
/// observer's (`weather::local_sea::unit_sea_state`).
pub fn waves_term(cfg: &VisualConfig, sea_state: f64) -> f64 {
    let kw = (cfg.waves_factor * cfg.family_waves).clamp(0.0, 1.0);
    1.0 - kw * WAVES_MAX_LOSS * (sea_state / 9.0).clamp(0.0, 1.0)
}

/// Visual detection's per-unit buffers, refilled every tick (`scratch`). Empty
/// `local_visibility`: no visibility field (the environment's everywhere).
#[derive(Default)]
pub(crate) struct VisualScratch {
    lookouts: Vec<f64>,
    glow: Vec<f64>,
    local_visibility: Vec<f64>,
    scope_eyes: Vec<Option<f64>>,
    scopes: Vec<Option<(f64, f64)>>,
    flare: Vec<f64>,
    shown: Vec<Option<Shown>>,
    velocities: Vec<DVec3>,
    /// The targets shown, by position (broad phase).
    index: SweepIndex,
    /// The targets one observer's pass visits.
    visit: IdSet,
    /// Per block of the passes: its visit buffer and events.
    lanes: Vec<(IdSet, Vec<SimEvent>)>,
}

/// What a target shows this tick, whoever looks (computed once per target and tick).
#[derive(Debug, Clone, Copy)]
struct Shown {
    shape: Shape,
    /// Top height above the water (m) and its square root.
    top: f64,
    top_root: f64,
    /// Crest masking factor (1 for aircraft).
    masking: f64,
    /// The environment by the light on the target (night, fire, star shells).
    env: SensorEnvironment,
    /// A hull above the water: seen against the night horizon close in.
    outline: bool,
    /// The bright background it may be seen against (only where it could raise the light).
    backdrop: Option<Backdrop>,
    /// A submerged boat shown by its periscopes.
    periscope: bool,
    /// Upper bound of the range before the fog, per unit of eye gain (culling only;
    /// [`Shown::bound`]).
    reach: f64,
    /// Upper bound of the factors after the fog: light, night and crests (the waves
    /// term is the observer's sea, [`Shown::bound`]).
    post: f64,
    /// Largest light-of-night factor on the horizon-capped range.
    night_max: f64,
}

/// Margin on the culling bound for the rounding of its different order of operations.
const CULL_MARGIN: f64 = 1.0e-6;

impl Shown {
    /// Sets the culling bounds ([`Shown::reach`], [`Shown::night_max`]) for a target moving
    /// at `speed`.
    fn with_bounds(mut self, cfg: &VisualConfig, speed: f64, night_visibility: f64) -> Self {
        let (shape, masking, env, outline) = (self.shape, self.masking, self.env, self.outline);
        // Each factor of `visual_range_from` bounded alone: fog ≤ 1, area at its largest,
        // the light (and the night visibility on top) at the larger of the target's light and
        // the night outline's.
        let kl = (cfg.light_factor * cfg.family_light).clamp(0.0, 1.0);
        let night = |d: f64| 1.0 - (1.0 - night_visibility) * (1.0 - d.clamp(0.0, 1.0));
        let light = |d: f64| 1.0 - kl * (1.0 - d.clamp(0.0, 1.0));
        let levels = [
            env.daylight,
            if outline && env.daylight < SILHOUETTE_NIGHT_LIGHT {
                SILHOUETTE_NIGHT_LIGHT
            } else {
                env.daylight
            },
            self.backdrop.map_or(env.daylight, |b| b.max),
        ];
        let (mut night_max, mut lit_max) = (0.0f64, 0.0f64);
        let mut bounded = true;
        for d in levels {
            bounded &= night(d) >= 0.0;
            night_max = night_max.max(night(d));
            lit_max = lit_max.max(light(d) * night(d));
        }
        let speed_gain = 1.0 + cfg.enemy_speed_weight * (speed.abs() / cfg.enemy_speed).min(2.0);
        // Odd data (negative factors) could flip signs: no culling then.
        bounded &= cfg.nominal_range * cfg.range_factor > 0.0 && speed_gain > 0.0;
        let (reach, post) = if bounded {
            (
                cfg.nominal_range
                    * cfg.range_factor
                    * (shape.max_area(cfg.aspect) / cfg.enemy_surface)
                        .sqrt()
                        .clamp(0.02, 3.0)
                    * speed_gain,
                lit_max * masking.abs(),
            )
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        let unbounded = |x: f64| if x.is_nan() { f64::INFINITY } else { x };
        self.reach = unbounded(reach);
        self.post = unbounded(post);
        self.night_max = if bounded {
            night_max * masking.abs()
        } else {
            f64::INFINITY
        };
        self
    }

    /// An upper bound of the effective range (m) for an observer with `eye`, lookout
    /// efficiency `lookouts` and local visibility `visibility` (m; infinite without a
    /// visibility field), before the observer's caps; `kf` is the visual fog weight,
    /// `waves` the waves term of the observer's sea ([`waves_term`]).
    fn bound(&self, eye: EyeTerms, lookouts: f64, visibility: f64, kf: f64, waves: f64) -> f64 {
        range_bound(
            eye,
            lookouts,
            kf,
            [
                self.reach,
                self.post * waves,
                self.env.visibility.min(visibility),
                self.top_root,
                self.night_max,
            ],
        )
    }
}

/// The culling bound of [`Shown::bound`] from a target's terms `[reach, post, visibility,
/// √top, night_max]`. Non-decreasing in every term, so the terms' largest values over
/// several targets bound each of them (the broad phase's query radius).
fn range_bound(eye: EyeTerms, lookouts: f64, kf: f64, terms: [f64; 5]) -> f64 {
    let [reach, post, visibility, top_root, night_max] = terms;
    let r0 = eye.gain * reach;
    // `visual_range_from`'s fog term, `r·(1 − kf + kf·min(1, v/r))`, is non-decreasing in r.
    let fogged = if kf <= 0.0 {
        r0
    } else if kf >= 1.0 {
        r0.min(visibility)
    } else {
        r0 * (1.0 - kf) + kf * r0.min(visibility)
    };
    let horizon = HORIZON_PER_SQRT_M * (eye.root + top_root);
    let b = (fogged * post).min(horizon * night_max) * lookouts;
    let b = b * (1.0 + CULL_MARGIN) + CULL_MARGIN;
    if b.is_nan() { f64::INFINITY } else { b }
}

/// Time (s) to detect a target at `range` with effective range `max_range`; `None`
/// beyond it.
pub fn detection_time(cfg: &VisualConfig, range: f64, max_range: f64) -> Option<f64> {
    (range <= max_range && max_range > 0.0)
        .then(|| cfg.detection_time * (1.0 + range / (cfg.sensitivity * max_range)))
}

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

/// Runs detection.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    let mut scratch = std::mem::take(&mut state.scratch.visual);
    let VisualScratch {
        lookouts,
        glow,
        local_visibility,
        scope_eyes,
        scopes,
        flare,
        shown,
        velocities,
        index,
        visit,
        lanes,
    } = &mut scratch;
    let brute = state.scratch.brute_force;
    // Units streamed out of the patrol (`removed`) neither look nor show: their terms are
    // the ones a removed unit gets (`fill_live`), and a patrol keeps a row for every unit
    // it ever streamed in.
    // Units out of play (`detail`) are out of every observer's reach (a hostile within
    // reach brings them into play): they show nothing either.
    let gone =
        |state: &SimState, id: UnitId| state.units[id.index()].removed || !state.detail.full(id);
    // The units that look or are seen (not gone): the per-unit values below are worked out
    // for them only; every other row gets what a gone unit gets.
    let play: Vec<UnitId> = state.live_ids().filter(|&id| !gone(state, id)).collect();
    // The watch's efficiency (bridge surfaced, command room submerged; 1.0 without a crew)
    // scales the visual range.
    fill_live(lookouts, n, 1.0, play.iter().copied(), |id| {
        if gone(state, id) {
            1.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Lookouts)
        }
    });
    // A burning unit lights itself: less of the darkness loss (`fire::FIRE_NIGHT_LIGHT`).
    fill_live(glow, n, 0.0, play.iter().copied(), |id| {
        if gone(state, id) {
            0.0
        } else {
            state.fire.glow(id)
        }
    });
    // The periscopes move first; then what each boat sees through them and shows of them.
    periscope::update(state, events);
    let (env, cfg, visibility_scale) = light(state);
    // Weather by position: the visibility at each unit (`weather::visibility_at`).
    local_visibility.clear();
    if state
        .weather
        .as_ref()
        .is_some_and(|w| w.varies_by_position())
    {
        // Units streamed out of the patrol (`removed`) are never looked at.
        let visibility_at = crate::weather::visibility_field(state);
        fill_live(
            local_visibility,
            n,
            env.visibility,
            play.iter().copied(),
            |id| {
                if gone(state, id) {
                    env.visibility
                } else {
                    visibility_at(state.bodies[id.index()].position) * visibility_scale
                }
            },
        );
    }
    // `RealisticSensors` off: the player's own lookouts and periscope are not limited by
    // the weather (fog, rain, spray, waves; `documentation/simulation/sensors.md`,
    // "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let scoped = |id: UnitId| {
        let u = &state.units[id.index()];
        u.kind == UnitKind::Submarine && !gone(state, id)
    };
    fill_live(scope_eyes, n, None, play.iter().copied(), |id| {
        scoped(id).then(|| periscope::eye(state, id)).flatten()
    });
    // A periscope's feather by the sea where the boat is.
    fill_live(scopes, n, None, play.iter().copied(), |id| {
        if !scoped(id) {
            return None;
        }
        let sea = local_sea::unit_sea_state(state, id).unwrap_or(env.sea_state);
        periscope::exposure(state, id, sea)
    });
    // Star shells light the targets under them (`asw::AswState::illumination`).
    fill_live(flare, n, 0.0, play.iter().copied(), |id| {
        if gone(state, id) {
            0.0
        } else {
            state
                .asw
                .illumination(state.bodies[id.index()].position, tick)
        }
    });
    let night_visibility = state.tuning.night_visibility;
    let moonlit = moonlit(state);
    // What each target shows, whoever looks (nothing, removed or out of play).
    fill_live(shown, n, None, play.iter().copied(), |id| {
        let t = id.index();
        if gone(state, id) {
            return None;
        }
        shown_target(
            state,
            &cfg,
            env,
            t,
            Lit {
                scope: scopes[t],
                glow: glow.get(t).copied().unwrap_or(0.0),
                flare: flare.get(t).copied().unwrap_or(0.0),
                visibility: local_visibility.get(t).copied(),
                moonlit,
            },
            night_visibility,
        )
    });
    // The targets' velocities, read for the targets a pass visits: those shown (live) and
    // those an observer's track is not idle for (a held contact in view whose unit was
    // just removed keeps its last velocity until its re-check).
    let velocity = |t: usize| state.bodies[t].forward() * state.bodies[t].speed;
    fill_live(velocities, n, glam::DVec3::ZERO, state.live_ids(), |id| {
        velocity(id.index())
    });
    state.sensors.tracks.busy_targets(n, visit);
    for t in visit.iter().filter(|&t| t < n) {
        if state.units[t].removed {
            velocities[t] = velocity(t);
        }
    }
    // The broad phase: the targets shown by position, and the largest of their culling terms
    // (`range_bound`), which bound every target's.
    index.rebuild(shown.iter().enumerate().filter_map(|(t, s)| {
        s.as_ref()?;
        let p = state.bodies[t].position;
        Some((t as u32, p.x, p.z))
    }));
    let widest = shown.iter().flatten().fold([0.0f64; 5], |m, s| {
        let terms = [s.reach, s.post, s.env.visibility, s.top_root, s.night_max];
        std::array::from_fn(|k| {
            let v = if terms[k].is_nan() {
                f64::INFINITY
            } else {
                terms[k]
            };
            m[k].max(v)
        })
    });
    let kf = (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0);
    state.sensors.positions.clear();
    state
        .sensors
        .positions
        .extend(state.bodies.iter().map(|b| b.position));
    // The passes read the state and write only their own observer's row of tracks and their
    // own events: on several threads for many observers, in blocks of consecutive observers,
    // the events joined in observer order (the same as on one thread).
    let mut tracks = std::mem::take(&mut state.sensors.tracks);
    for o in 0..n {
        tracks.widen(o, n);
    }
    // The observers that look (alive, in play): the others only fade their tracks, so the
    // pool pays off by their number, not by the rows (a patrol keeps a row for every unit
    // it ever streamed in).
    let looking = || {
        (0..n)
            .filter(|&o| {
                let u = &state.units[o];
                u.alive && !u.removed && state.detail.observes(UnitId(o as u32))
            })
            .count()
    };
    let blocks = if brute || n < PARALLEL_OBSERVERS || looking() < PARALLEL_OBSERVERS {
        1
    } else {
        n.div_ceil(OBSERVERS_PER_BLOCK)
    };
    let look = Look {
        state: &*state,
        tick,
        n,
        cfg: &cfg,
        kf,
        widest,
        brute,
        realistic,
        night_visibility,
        lookouts,
        local_visibility,
        scope_eyes,
        shown,
        velocities,
        index,
    };
    let (rows, busy) = tracks.rows_mut();
    if blocks <= 1 {
        for (o, (row, busy)) in rows.iter_mut().zip(busy.iter_mut()).enumerate().take(n) {
            // A removed unit looks at nothing; with every track idle its pass visits no
            // target and leaves the row as it is.
            if !brute && state.units[o].removed && busy.is_empty() {
                continue;
            }
            observe(&look, o, row, busy, visit, events);
        }
    } else {
        let block = n.div_ceil(blocks);
        lanes.resize_with(n.div_ceil(block), Default::default);
        let look = &look;
        let parts = rows[..n]
            .chunks_mut(block)
            .zip(busy[..n].chunks_mut(block))
            .zip(lanes.iter_mut());
        opensh_core::parallel::for_each(usize::MAX, parts, |k, ((rows, busy), lane)| {
            observe_block(look, k * block, rows, busy, lane);
        });
        for lane in lanes.iter_mut() {
            events.append(&mut lane.1);
        }
    }
    state.sensors.tracks = tracks;
    state.scratch.visual = scratch;
    // Decoys move before the acoustic sets listen and ping (they may take them for the
    // boat); radars sweep before the receivers listen for them.
    decoy::update(state, events);
    acoustic::update(state, events);
    radar::update(state, events);
    warning::update(state, events);
    intercept::update(state, events);
}

/// The sensors' light and visual constants this tick (as the visual pass uses them): the
/// environment with the sea's state and the night's moonlight and fog distance, the visual
/// constants with the night's fog factor, and the night's visibility scale.
fn light(state: &SimState) -> (SensorEnvironment, VisualConfig, f64) {
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let mut cfg = state.sensors.visual;
    // Moonlight (the data set's factor, `factors::Moonlight`; stock: the sky's own light),
    // the night's visual fog factor by fog level and moon (`factors::NightFog`) and the
    // night's fog distance (`factors::NightFogDistance`, the drawn fog's too:
    // `factors::night_look`).
    let night = factors::night_look(state);
    if let Some((m, moon)) = moonlit(state) {
        if let Some(fog) = state.tuning.sensor_factors.night_fog.as_ref() {
            cfg.family_fog = fog.factor(night.fog_level, moon, env.daylight, cfg.family_fog);
        }
        env.daylight = m.lit(env.daylight, moon);
    }
    env.visibility *= night.visibility_scale;
    (env, cfg, night.visibility_scale)
}

/// The data set's moonlight on the visual detection and the moon's weight now
/// (`factors::Moonlight`; `None` without it or without the sky's light).
fn moonlit(state: &SimState) -> Option<(factors::Moonlight, f64)> {
    let m = state.tuning.sensor_factors.moonlight?;
    state
        .sensors
        .sky
        .is_some_and(|c| c.light.is_some())
        .then(|| (m, factors::night_look(state).moon))
}

/// Daylight `raw` as the visual model reads it under the data set's moonlight `moonlit`.
fn as_seen(raw: f64, moonlit: Option<(factors::Moonlight, f64)>) -> f64 {
    match moonlit {
        Some((m, moon)) => m.lit(raw, moon),
        None => raw,
    }
}

/// The bright background a hull above the water may be seen against
/// (`daylight::place`): the twilight glow over the sun, the moon's glitter path.
#[derive(Debug, Clone, Copy)]
struct Backdrop {
    sky: daylight::place::PlaceSky,
    /// The wind at the target (m/s): the glitter path's width.
    wind: f64,
    /// The largest daylight it can give (culling).
    max: f64,
    moonlit: Option<(factors::Moonlight, f64)>,
}

impl Backdrop {
    /// The daylight a hull is seen by against it along compass bearing `bearing_deg`.
    fn daylight(&self, bearing_deg: f64) -> f64 {
        as_seen(
            daylight::daylight_of_lux(self.sky.backlight_lux(bearing_deg, self.wind)),
            self.moonlit,
        )
    }
}

/// What lights a target and where it stands in the weather (`shown_target`): its raised
/// periscopes (`periscope::exposure`), its own fire's glow, star shells over it and the
/// visibility where it is (`None`: the environment's).
#[derive(Debug, Clone, Copy)]
struct Lit {
    scope: Option<(f64, f64)>,
    glow: f64,
    flare: f64,
    visibility: Option<f64>,
    /// The data set's moonlight and the moon's weight ([`moonlit`]).
    moonlit: Option<(factors::Moonlight, f64)>,
}

/// What target `t` shows this tick, whoever looks (`None`: nothing to see).
fn shown_target(
    state: &SimState,
    cfg: &VisualConfig,
    env: SensorEnvironment,
    t: usize,
    lit: Lit,
    night_visibility: f64,
) -> Option<Shown> {
    let info = &state.units[t];
    if info.removed {
        return None;
    }
    let tb = &state.bodies[t];
    let (shape, top, masking) = if info.kind == UnitKind::Aircraft {
        // An aircraft: its presented area at its height, never hidden by crests.
        let ClassParams::Aircraft(p) = &state.classes[info.class.0 as usize].params else {
            return None;
        };
        if !info.alive {
            return None;
        }
        (
            Shape::Fixed(p.presented_area()),
            tb.position.y.max(1.0),
            1.0,
        )
    } else {
        // Props without a recognition page (buoys, icebergs, wrecks) are no contacts.
        if !is_contact(&state.classes[info.class.0 as usize].params) {
            return None;
        }
        let target = UnitId(t as u32);
        let dims = state.damage.hull(target)?;
        let wave = state.physics.waves(target);
        let (shape, top, visible) = silhouette(info.kind, tb, &dims, &wave, lit.scope)?;
        // The crests where the target is.
        let hs = local_sea::unit_significant_height(state, target);
        (shape, top, wave_masking(cfg, hs, visible))
    };
    let (lit_by, flared) = (lit.glow, lit.flare);
    let mut env = env;
    if let Some(v) = lit.visibility {
        env.visibility = v;
    }
    // The light where the target is (`daylight::place`; the environment's without a
    // mission clock).
    let place = daylight::place::sky_at(state, tb.position);
    if let Some(p) = place {
        env.daylight = as_seen(p.light.daylight, lit.moonlit);
    }
    // A hull above the water stands out against the night sky's horizon (a periscope
    // head does not), and against the twilight glow and the moon's glitter behind it.
    let outline = info.kind == UnitKind::Ship
        || (info.kind == UnitKind::Submarine && tb.depth() <= SURFACED_MAX_DEPTH);
    let backdrop = place.filter(|_| outline).and_then(|sky| {
        let max = as_seen(
            daylight::daylight_of_lux(sky.backlight_max_lux()),
            lit.moonlit,
        );
        (max > env.daylight).then(|| Backdrop {
            sky,
            wind: crate::weather::wind_at(state, tb.position).unwrap_or(0.0),
            max,
            moonlit: lit.moonlit,
        })
    });
    let env = if lit_by > 0.0 || flared > 0.0 {
        let mut e = env;
        e.daylight += (1.0 - e.daylight.clamp(0.0, 1.0))
            * (crate::fire::FIRE_NIGHT_LIGHT * lit_by).max(flared);
        e
    } else {
        env
    };
    let shown = Shown {
        shape,
        top,
        top_root: top.max(0.0).sqrt(),
        masking,
        env,
        outline,
        backdrop,
        periscope: info.kind == UnitKind::Submarine
            && tb.depth() > SURFACED_MAX_DEPTH
            && lit.scope.is_some(),
        reach: f64::INFINITY,
        post: f64::INFINITY,
        night_max: f64::INFINITY,
    };
    Some(shown.with_bounds(cfg, tb.speed, night_visibility))
}

/// What every observer's visual pass reads ([`update`], [`observe`]).
#[derive(Clone, Copy)]
struct Look<'a> {
    state: &'a SimState,
    tick: Tick,
    n: usize,
    cfg: &'a VisualConfig,
    /// The visual fog weight.
    kf: f64,
    /// The largest culling terms over the targets shown (`range_bound`).
    widest: [f64; 5],
    /// Visit every target (`SimState::set_brute_force_pairs`).
    brute: bool,
    realistic: bool,
    night_visibility: f64,
    lookouts: &'a [f64],
    local_visibility: &'a [f64],
    scope_eyes: &'a [Option<f64>],
    shown: &'a [Option<Shown>],
    velocities: &'a [DVec3],
    index: &'a SweepIndex,
}

/// Fewest observers that look (alive, in play) for which the visual passes go to the
/// shared worker pool
/// (`opensh_core::parallel`, threads started once; `documentation/simulation/core.md`,
/// "Performance").
const PARALLEL_OBSERVERS: usize = 128;
/// Observers per block of the visual passes: a block is one item of the pool's work, with
/// its own visit buffer and events (joined in block order, so in observer order).
const OBSERVERS_PER_BLOCK: usize = 16;

/// The visual pass of observer `o` over its row `row` (non-idle set `busy`): the targets
/// it may see (the broad phase) and those whose track is not idle, in target order;
/// detection, the tracks, and the contact events (in target order). `visit` is a buffer.
fn observe(
    look: &Look,
    o: usize,
    row: &mut TrackRow,
    busy: &mut IdSet,
    visit: &mut IdSet,
    events: &mut Vec<SimEvent>,
) {
    let Look {
        state,
        tick,
        n,
        cfg,
        kf,
        widest,
        brute,
        realistic,
        night_visibility,
        lookouts,
        local_visibility,
        scope_eyes,
        shown,
        velocities,
        index,
    } = *look;
    let observer = UnitId(o as u32);
    let scope_eye = scope_eyes[o];
    let info = &state.units[o];
    let body = &state.bodies[o];
    let aircraft_observer = info.kind == UnitKind::Aircraft;
    let ai_observer = !info.player;
    let through_periscope = info.kind == UnitKind::Submarine && body.depth() > SURFACED_MAX_DEPTH;
    let merchant_observer = matches!(
        &state.classes[info.class.0 as usize].params,
        ClassParams::Ship(p) if p.is_merchant()
    );
    let eye = match state.damage.hull(observer) {
        // A unit out of play looks at nothing: its contacts fade as out of sight
        // (`detail`).
        _ if !state.detail.observes(observer) => None,
        _ if aircraft_observer && info.alive => Some(body.position.y.max(1.0)),
        Some(dims) if info.alive => eye_height(info.kind, body, dims.height, scope_eye),
        _ => None,
    };
    let eye_terms = eye.map(|e| EyeTerms::new(cfg, e));
    let lookout = lookouts.get(o).copied().unwrap_or(1.0);
    let unlimited = info.player && !realistic;
    let observer_visibility = local_visibility.get(o).copied();
    // The sea where the observer is (none for the player's sensors without realistic
    // sensors): its waves term.
    let observer_sea = if unlimited {
        0.0
    } else {
        local_sea::unit_sea_state(state, observer).unwrap_or(state.sensors.environment.sea_state)
    };
    let waves = waves_term(cfg, observer_sea);
    // The observer's own caps on the range.
    let mut cap = f64::INFINITY;
    if aircraft_observer {
        cap = cap.min(cfg.aircraft_range);
    }
    if through_periscope {
        cap = cap.min(cfg.periscope_range);
    }
    let visibility = observer_visibility.unwrap_or(f64::INFINITY);
    // The targets to visit: those not idle, and those the broad phase finds within the
    // widest culling bound (every target when comparing with the brute force).
    visit.reset(n);
    if brute {
        (0..n).for_each(|t| visit.insert(t));
    } else {
        visit.union_with(busy);
        if let Some(eye) = eye_terms {
            let capped = cap * (1.0 + CULL_MARGIN);
            let radius = if unlimited {
                capped
            } else {
                let mut terms = widest;
                terms[1] *= waves;
                terms[2] = terms[2].min(visibility);
                range_bound(eye, lookout, kf, terms).min(capped)
            };
            let p = body.position;
            index.query(p.x, p.z, radius, |t| visit.insert(t as usize));
        }
    }
    let mut cursor = 0;
    for t in visit.iter() {
        let target = UnitId(t as u32);
        let tb = &state.bodies[t];
        // The track, or a fresh one kept only if this visit touches it (`table`).
        let mut fresh = None;
        let track = match row.seek(&mut cursor, t) {
            Some(track) => track,
            None => fresh.insert(Track::default()),
        };
        // A held contact in sight between its re-evaluations stays in sight.
        let kept = track.held
            && track.in_view
            && eye_terms.is_some()
            && !(tick.0 + o as u64 + t as u64).is_multiple_of(HELD_RECHECK_TICKS);
        if kept {
            track.last_seen = tick;
            track.last_position = tb.position;
            track.last_velocity = velocities[t];
            continue;
        }
        let in_sight = eye_terms.filter(|_| t != o).and_then(|eye| {
            let s = shown[t].as_ref()?;
            if ai_observer && s.top < cfg.ai_min_height {
                return None;
            }
            let d = tb.position - body.position;
            let d2 = d.x * d.x + d.z * d.z;
            // Cheap early-out: beyond any range this observer could reach (exact: the
            // bound is never below the effective range).
            let bound = if unlimited {
                cap * (1.0 + CULL_MARGIN)
            } else {
                s.bound(eye, lookout, visibility, kf, waves)
                    .min(cap * (1.0 + CULL_MARGIN))
            };
            if !(bound > 0.0 && d2 <= bound * bound) {
                return None;
            }
            let range = d2.sqrt();
            let area = s.shape.area(tb, body.position, cfg.aspect);
            // The range by the light on the target (night, fire, star shells).
            let lit_range = |env: &SensorEnvironment| {
                visual_range_from(cfg, env, eye, area, s.top_root, tb.speed)
                    * (1.0 - (1.0 - night_visibility) * (1.0 - env.daylight.clamp(0.0, 1.0)))
            };
            // The weather at the observer too (the thicker of the two places; the sea
            // the observer's), or none for the player's sensors without realistic sensors.
            let target_env = if unlimited {
                SensorEnvironment {
                    visibility: f64::INFINITY,
                    sea_state: 0.0,
                    ..s.env
                }
            } else {
                let visibility = match observer_visibility {
                    Some(v) if v < s.env.visibility => v,
                    _ => s.env.visibility,
                };
                SensorEnvironment {
                    visibility,
                    sea_state: observer_sea,
                    ..s.env
                }
            };
            let mut max = lit_range(&target_env);
            // A hull above the water stands out against the night sky's horizon: close
            // in it is seen as by `SILHOUETTE_NIGHT_LIGHT`, out to
            // `SILHOUETTE_NIGHT_RANGE`.
            if s.outline && s.env.daylight < SILHOUETTE_NIGHT_LIGHT {
                let outline = lit_range(&SensorEnvironment {
                    daylight: SILHOUETTE_NIGHT_LIGHT,
                    ..target_env
                })
                .min(SILHOUETTE_NIGHT_RANGE);
                max = max.max(outline);
            }
            // Against the twilight glow over the sun or in the moon's glitter path the
            // hull is seen by the background's light, to the horizon.
            if let Some(b) = s.backdrop {
                let backlit = b.daylight(opensh_core::angle::bearing_of(d).to_degrees());
                if backlit > s.env.daylight {
                    max = max.max(lit_range(&SensorEnvironment {
                        daylight: backlit,
                        ..target_env
                    }));
                }
            }
            max *= if unlimited { 1.0 } else { s.masking } * lookout;
            if aircraft_observer {
                max = max.min(cfg.aircraft_range);
            }
            if through_periscope {
                max = max.min(cfg.periscope_range);
            }
            if merchant_observer && s.periscope {
                max *= MERCHANT_PERISCOPE_LOOKOUT;
            }
            detection_time(cfg, range, max)
        });
        match in_sight {
            Some(time) => {
                track.in_view = true;
                track.last_seen = tick;
                track.last_position = tb.position;
                track.last_velocity = velocities[t];
                if !track.held {
                    let bonus = track
                        .lost_at
                        .is_some_and(|l| (tick.0 - l.0) as f64 * DT <= cfg.tracking_decay);
                    let rate = if bonus { cfg.tracking_modifier } else { 1.0 };
                    track.progress += rate * DT / time;
                    track.note_eta(rate, time);
                    if track.progress >= 1.0 {
                        track.held = true;
                        track.progress = 0.0;
                        events.push(SimEvent {
                            tick,
                            kind: SimEventKind::ContactGained { observer, target },
                        });
                    }
                }
            }
            None => {
                track.in_view = false;
                track.eta = None;
                // Progress fades rather than resets: a lookout who half-saw something
                // keeps looking there (a periscope raised again soon is seen sooner).
                track.progress = (track.progress - DT / PROGRESS_FADE).max(0.0);
                let unseen = (tick.0 - track.last_seen.0) as f64 * DT;
                let gone = eye.is_none() && !state.units[o].alive;
                if track.held && (unseen >= cfg.contact_decay || gone) {
                    track.held = false;
                    track.lost_at = Some(tick);
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::ContactLost { observer, target },
                    });
                }
            }
        }
        let idle = track.idle();
        if let Some(fresh) = fresh {
            table::keep(row, cursor, t, fresh);
        }
        busy.set(t, !idle);
    }
}

/// [`observe`] for the consecutive observers from `first` (rows `rows`, non-idle sets
/// `busy`), with a lane's own visit buffer and events.
fn observe_block(
    look: &Look,
    first: usize,
    rows: &mut [TrackRow],
    busy: &mut [IdSet],
    lane: &mut (IdSet, Vec<SimEvent>),
) {
    let (visit, events) = lane;
    events.clear();
    for (k, (row, busy)) in rows.iter_mut().zip(busy.iter_mut()).enumerate() {
        observe(look, first + k, row, busy, visit, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_time_doubles_at_sensitivity_range() {
        let cfg = VisualConfig::default();
        let t = detection_time(&cfg, 100.0, 10_000.0).unwrap();
        assert!((t - 2.0 * cfg.detection_time).abs() < 1e-12);
        assert!(detection_time(&cfg, 10_001.0, 10_000.0).is_none());
    }

    #[test]
    fn night_and_fog_shrink_range() {
        let cfg = VisualConfig::default();
        let day = visual_range(&cfg, &SensorEnvironment::default(), 5.0, 626.0, 20.0, 4.6);
        let night = SensorEnvironment {
            daylight: 0.0,
            visibility: 2000.0,
            sea_state: 2.0,
        };
        let dark = visual_range(&cfg, &night, 5.0, 626.0, 20.0, 4.6);
        assert!(day > 8000.0, "{day}");
        assert!(dark < 1000.0, "{dark}");
    }

    #[test]
    fn the_waves_term_is_the_observers_sea() {
        let cfg = VisualConfig::default();
        assert_eq!(waves_term(&cfg, 0.0), 1.0);
        assert!(waves_term(&cfg, 5.0) < waves_term(&cfg, 3.0));
        assert!(waves_term(&cfg, 9.0) >= 1.0 - WAVES_MAX_LOSS);
        let env = |sea_state| SensorEnvironment {
            sea_state,
            ..SensorEnvironment::default()
        };
        let calm = visual_range(&cfg, &env(2.0), 10.0, 626.0, 20.0, 0.0);
        let rough = visual_range(&cfg, &env(5.0), 10.0, 626.0, 20.0, 0.0);
        assert!(rough < calm, "{calm} {rough}");
    }
}
