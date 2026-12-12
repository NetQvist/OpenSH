//! Visual detection and contacts (owner: damage/sensors). Model, numbers and what is a
//! guess: `documentation/simulation.md`, section "Sensors"; data: `notes/content/rules-sim.md`
//! (`Sim.cfg` `[Visual]`, `Contacts.cfg`), `notes/content/rules-sensors.md` (`Sensors.cfg`).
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

use glam::DVec3;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::event::{SimEvent, SimEventKind};
use crate::physics::WaveView;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Metres per second in one knot.
const KNOT: f64 = 1852.0 / 3600.0;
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
const PERISCOPE_MARGIN: f64 = 0.5;
/// Visible height of a surfaced submarine's silhouette (hull and tower, m; guess between
/// the historical Type VIIC deck, 1.3 m, and tower top, 4.7 m above the waterline).
const SUBMARINE_SILHOUETTE: f64 = 2.5;
/// Visible height of a ship's silhouette as a share of its mast height.
const SHIP_SILHOUETTE: f64 = 0.4;
/// An aircraft's visual range is capped at its visual set's range (m; *data*: the
/// `AI_Visual` set of `AI_Sensors.dat`, `MaxRange` 8000, which every stock aircraft's
/// `.sns` links).
pub const AIRCRAFT_VISUAL_RANGE: f64 = 8000.0;
/// Largest loss of range at the roughest sea (sea state 9), before the waves factor.
const WAVES_MAX_LOSS: f64 = 0.5;
/// Largest loss of range for a target hidden by crests (crest height ≥ its visible
/// height), before the waves factor. *Guess.*
const WAVES_MASK_LOSS: f64 = 0.6;

/// Light, weather and sea for detection; set by the game (mission weather, time of day).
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
        }
    }
}

impl VisualConfig {
    /// Reads `data/Cfg/Sim.cfg`, `Sensors.cfg` and `Contacts.cfg`; missing files or keys
    /// keep the stock default (logged).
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
        c
    }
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
}

/// Sensor table: one row per unit (observer), each with one track per target.
#[derive(Debug, Clone, Default)]
pub struct SensorState {
    /// Light, weather and sea (set by the game).
    pub environment: SensorEnvironment,
    /// Visual constants (stock defaults; `VisualConfig::load` for a data set).
    pub visual: VisualConfig,
    tracks: Vec<Vec<Track>>,
    positions: Vec<DVec3>,
    /// Deepest reference-point depth with the periscope above water (submarines).
    periscope_limit: Vec<f64>,
    /// Hydrophone and active sonar.
    pub acoustic: acoustic::AcousticState,
}

impl SensorState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        self.tracks.push(Vec::new());
        self.positions.push(DVec3::ZERO);
        let limit = match &class.params {
            ClassParams::Submarine(p) => p.depths.periscope - p.depths.surface + PERISCOPE_MARGIN,
            _ => 0.0,
        };
        self.periscope_limit.push(limit);
        self.acoustic.on_spawn(class);
    }

    /// The contacts an observer currently holds, in target order, with bearing and range
    /// from the observer's position to the target's last known position.
    pub fn contacts_of(&self, observer: UnitId) -> Vec<ContactView> {
        let Some(row) = self.tracks.get(observer.index()) else {
            return Vec::new();
        };
        let from = self.positions[observer.index()];
        row.iter()
            .enumerate()
            .filter(|(_, t)| t.held)
            .map(|(j, t)| {
                let d = t.last_position - from;
                ContactView {
                    target: UnitId(j as u32),
                    bearing: d.x.atan2(-d.z).rem_euclid(std::f64::consts::TAU),
                    range: (d.x * d.x + d.z * d.z).sqrt(),
                }
            })
            .collect()
    }

    /// The last visual fix of `target` held by `observer`.
    pub fn visual_fix(&self, observer: UnitId, target: UnitId) -> Option<acoustic::Fix> {
        let t = self.tracks.get(observer.index())?.get(target.index())?;
        t.held.then_some(acoustic::Fix {
            position: t.last_position,
            velocity: t.last_velocity,
            at: t.last_seen,
        })
    }

    /// True if `observer` holds `target`.
    pub fn holds(&self, observer: UnitId, target: UnitId) -> bool {
        self.tracks
            .get(observer.index())
            .and_then(|r| r.get(target.index()))
            .is_some_and(|t| t.held)
    }
}

/// An observer's eye: height above the water, or `None` if it cannot see (dead, torpedo,
/// submarine below periscope depth, periscope under a wave).
fn eye_height(
    kind: UnitKind,
    body: &Body,
    height: f64,
    periscope_limit: f64,
    wave: &WaveView,
) -> Option<f64> {
    match kind {
        UnitKind::Ship => Some((0.6 * height).max(BRIDGE_EYE_HEIGHT)),
        UnitKind::Submarine => {
            let depth = body.depth();
            if depth <= SURFACED_MAX_DEPTH {
                Some(BRIDGE_EYE_HEIGHT)
            } else if depth <= periscope_limit && !periscope_dipped(body, periscope_limit, wave) {
                Some(PERISCOPE_EYE_HEIGHT)
            } else {
                None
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

/// A target's silhouette as seen from `from`: (area m², top height m, visible height m),
/// or `None` if it is not visible at all (submerged submarine, torpedo, wreck under
/// water). A boat below the surface is seen while its tower breaks the waves
/// ([`tower_exposure`]; only where the waves are sampled).
fn silhouette(
    kind: UnitKind,
    body: &Body,
    dims: &crate::damage::HullProfile,
    from: DVec3,
    aspect_weight: f64,
    wave: &WaveView,
) -> Option<(f64, f64, f64)> {
    let (visible, top) = match kind {
        UnitKind::Ship => (SHIP_SILHOUETTE * dims.height, dims.height + body.position.y),
        UnitKind::Submarine if body.depth() <= SURFACED_MAX_DEPTH => {
            (SUBMARINE_SILHOUETTE, dims.height + body.position.y)
        }
        UnitKind::Submarine if wave.active => {
            let exposed = tower_exposure(body, dims.height, wave);
            if exposed <= 0.0 {
                return None;
            }
            (exposed.min(SUBMARINE_SILHOUETTE), exposed)
        }
        _ => return None,
    };
    if top <= 0.0 {
        return None;
    }
    let side = dims.length * visible;
    let end = dims.beam * visible;
    let los = body.position - from;
    let bearing = los.x.atan2(-los.z);
    let aspect = (bearing - body.heading).sin().abs();
    let seen = side * aspect + end * (1.0 - aspect);
    let area = (1.0 - aspect_weight) * side + aspect_weight * seen;
    Some((area, top, visible))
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
    let mut r = cfg.nominal_range * cfg.range_factor;
    r *= (area / cfg.enemy_surface).sqrt().clamp(0.02, 3.0);
    r *= 1.0 + cfg.enemy_speed_weight * (speed.abs() / cfg.enemy_speed).min(2.0);
    r *= (eye / REFERENCE_EYE_HEIGHT).powf(0.5 * cfg.height_factor);
    let kf = (cfg.fog_factor * cfg.family_fog).clamp(0.0, 1.0);
    r *= 1.0 - kf + kf * (env.visibility / r).min(1.0);
    let kl = (cfg.light_factor * cfg.family_light).clamp(0.0, 1.0);
    r *= 1.0 - kl * (1.0 - env.daylight.clamp(0.0, 1.0));
    let kw = (cfg.waves_factor * cfg.family_waves).clamp(0.0, 1.0);
    r *= 1.0 - kw * WAVES_MAX_LOSS * (env.sea_state / 9.0).clamp(0.0, 1.0);
    let horizon = HORIZON_PER_SQRT_M * (eye.max(0.0).sqrt() + top.max(0.0).sqrt());
    r.min(horizon)
}

/// Time (s) to detect a target at `range` with effective range `max_range`; `None`
/// beyond it.
pub fn detection_time(cfg: &VisualConfig, range: f64, max_range: f64) -> Option<f64> {
    (range <= max_range && max_range > 0.0)
        .then(|| cfg.detection_time * (1.0 + range / (cfg.sensitivity * max_range)))
}

/// Runs detection.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    // The watch's efficiency (bridge surfaced, command room submerged; 1.0 without a crew)
    // scales the visual range.
    let lookouts: Vec<f64> = state
        .ids()
        .map(|id| crate::crew::efficiency(state, id, crate::crew::System::Lookouts))
        .collect();
    // A burning unit lights itself: less of the darkness loss (`fire::FIRE_NIGHT_LIGHT`).
    let glow: Vec<f64> = state.ids().map(|id| state.fire.glow(id)).collect();
    // Star shells light the targets under them (`asw::AswState::illumination`).
    let flare: Vec<f64> = state
        .bodies
        .iter()
        .map(|b| state.asw.illumination(b.position, tick))
        .collect();
    let sensors = &mut state.sensors;
    let cfg = sensors.visual;
    let mut env = sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let hs = state.sea.significant_height();
    sensors.positions.clear();
    sensors
        .positions
        .extend(state.bodies.iter().map(|b| b.position));
    for o in 0..n {
        let observer = UnitId(o as u32);
        let row = &mut sensors.tracks[o];
        if row.len() < n {
            row.resize(n, Track::default());
        }
        let info = &state.units[o];
        let body = &state.bodies[o];
        let aircraft_observer = info.kind == UnitKind::Aircraft;
        let eye = match state.damage.hull(observer) {
            _ if aircraft_observer && info.alive => Some(body.position.y.max(1.0)),
            Some(dims) if info.alive => eye_height(
                info.kind,
                body,
                dims.height,
                sensors.periscope_limit[o],
                &state.physics.waves(observer),
            ),
            _ => None,
        };
        for (t, track) in row.iter_mut().enumerate() {
            let target = UnitId(t as u32);
            let tb = &state.bodies[t];
            let in_sight = eye.filter(|_| t != o).and_then(|eye| {
                let (area, top, masking) = if state.units[t].kind == UnitKind::Aircraft {
                    // An aircraft: its presented area at its height, never hidden by
                    // crests.
                    let ClassParams::Aircraft(p) =
                        &state.classes[state.units[t].class.0 as usize].params
                    else {
                        return None;
                    };
                    if !state.units[t].alive {
                        return None;
                    }
                    (p.presented_area(), tb.position.y.max(1.0), 1.0)
                } else {
                    let dims = state.damage.hull(target)?;
                    let wave = state.physics.waves(target);
                    let (area, top, visible) = silhouette(
                        state.units[t].kind,
                        tb,
                        &dims,
                        body.position,
                        cfg.aspect,
                        &wave,
                    )?;
                    (area, top, wave_masking(&cfg, hs, visible))
                };
                let d = tb.position - body.position;
                let range = (d.x * d.x + d.z * d.z).sqrt();
                let lit = glow.get(t).copied().unwrap_or(0.0);
                let flared = flare.get(t).copied().unwrap_or(0.0);
                let env = if lit > 0.0 || flared > 0.0 {
                    let mut e = env;
                    e.daylight += (1.0 - e.daylight.clamp(0.0, 1.0))
                        * (crate::fire::FIRE_NIGHT_LIGHT * lit).max(flared);
                    e
                } else {
                    env
                };
                let mut max = visual_range(&cfg, &env, eye, area, top, tb.speed)
                    * masking
                    * lookouts.get(o).copied().unwrap_or(1.0);
                if aircraft_observer {
                    max = max.min(AIRCRAFT_VISUAL_RANGE);
                }
                detection_time(&cfg, range, max)
            });
            match in_sight {
                Some(time) => {
                    track.last_seen = tick;
                    track.last_position = tb.position;
                    track.last_velocity = tb.forward() * tb.speed;
                    if !track.held {
                        let bonus = track
                            .lost_at
                            .is_some_and(|l| (tick.0 - l.0) as f64 * DT <= cfg.tracking_decay);
                        let rate = if bonus { cfg.tracking_modifier } else { 1.0 };
                        track.progress += rate * DT / time;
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
                    track.progress = 0.0;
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
        }
    }
    acoustic::update(state, events);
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
}
