//! Hydrophone (passive) and active sonar for every side (owner: sensors). Model, numbers
//! and what is a guess: `documentation/simulation/sensors.md`, "Sensors", "Hydrophone and sonar".
//!
//! Data: `Sim.cfg` `[Hydrophone]`/`[Sonar]`, `Sensors.cfg` `Hydrophone ...`/`Sonar ...`,
//! `Contacts.cfg` (decay, range and speed classes) and the per-set limits of the sensor
//! libraries (AI sets: `obj_Sensor` in `data/Library/AI_Sensors.dat`; the boat's sets:
//! `SensorData` in `data/Library/Sensors.dat`; loaded by `asw::data`). The detection
//! machinery is the visual one (`super::Track`): progress at 1/t while detectable, the
//! contact kept for a decay time afterwards, a tracking bonus after a loss.

mod save;

use std::collections::BTreeMap;

use glam::DVec3;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::{KNOT, SensorEnvironment, Track};
use crate::command::{Command, Order};
use crate::damage::{BoatSystem, HullProfile};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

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
/// Noise multiplier of a boat rigged for silent running. *Guess*; the manual only says it
/// lowers the noise (`notes/manual/enemy-threats.md`).
pub const SILENT_RUNNING_NOISE: f64 = 0.25;
/// Noise of a boat's pumps discharging overboard, added to its radiated noise (as loud as
/// the boat on diesels at about a third of the reference speed). *Guess*
/// (`documentation/simulation/physics-review-submarine.md` item 2: the pumps are slow and noisy).
pub const PUMP_NOISE: f64 = 0.1;

/// Radiated noise of unit `id` as the enemy hears it: [`radiated_noise`] with the diesels'
/// noise while it snorkels, plus [`PUMP_NOISE`] while its pumps run.
pub fn unit_noise(state: &SimState, id: UnitId, keel_depth: f64) -> f64 {
    let info = &state.units[id.index()];
    let body = &state.bodies[id.index()];
    let submerged = is_submerged_boat(info.kind, body) && !state.physics.snorkelling(id);
    let pumps = if state.physics.pumping(id) || state.damage.pumping(id) {
        PUMP_NOISE
    } else {
        0.0
    };
    let cfg = &state.sensors.acoustic.config;
    let mut noise = radiated_noise(
        cfg,
        body.speed,
        submerged,
        keel_depth,
        state.sensors.acoustic.silent_running(id),
    );
    if matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_warship()) {
        noise *= warship_quiet(cfg, body.speed);
    }
    noise + pumps
}

/// A warship's noise factor at `speed` ([`WARSHIP_QUIET_EXPONENT`]).
pub fn warship_quiet(cfg: &AcousticConfig, speed: f64) -> f64 {
    let v = speed.abs() / cfg.hydrophone.speed_reference.max(0.1);
    v.min(1.0).powf(WARSHIP_QUIET_EXPONENT)
}

/// Extra exponent on a warship's radiated noise below the hydrophone reference speed:
/// noise × min(1, speed / reference)^this. Warships' fast-turning turbines are quiet when
/// slow, merchants' engines run near their top speed and are loud. *Guess*, fitted to the
/// owner's account (2026-12-12; ranks above guesses, below data and observation): a
/// destroyer at 17 kn or more is heard at the set's full range, creeping at 5 kn on a
/// search only about 3 km off; a merchant at 7–9 kn about 8–12 km off.
pub const WARSHIP_QUIET_EXPONENT: f64 = 1.45;
/// Exponent of the listener's own-speed loss: range × (1 − `Hydrophone speed factor` ×
/// (own speed / reference)^this). *Guess*, fitted to the owner's account (2026-12-12): no
/// sudden deafness; at 8 kn about a fifth of the reach lost, at 15 kn about half (stock).
pub const OWN_SPEED_EXPONENT: f64 = 1.5;
/// Sea state up to which the sea adds no noise. *Guess.*
pub const CALM_SEA_STATE: f64 = 2.0;

/// Clamp of the sonar aspect term. *Guess.*
const ASPECT_TERM: (f64, f64) = (0.3, 1.3);
/// A pinging sonar is heard by a boat within this multiple of the set's maximum range.
/// *Guess.*
pub const PING_HEARD_FACTOR: f64 = 1.5;
/// Shortest interval between two "Enemy is pinging us" reports (s). *Weak observation*:
/// repeated after about 3 game minutes in an old third-party video
/// (`notes/observed/reference/video1-message-log.md`); to be re-observed.
pub const PING_REPORT_INTERVAL: f64 = 180.0;
/// After a depth-charge explosion the water is too disturbed for hydrophone and sonar
/// within this radius (m). *Guess*; the stock manual says only "for some time"
/// (`notes/manual/enemy-threats.md`).
pub const DISTURBANCE_RADIUS: f64 = 400.0;
/// How long the disturbance lasts (s), stock default of `tuning::Tuning::disturbance_time`.
/// *Guess* for stock, taken from the OAE tuning file's value (60 s,
/// `notes/content/rules/misc.md`); the OAE profile reads that file (`opensh-app`).
pub const DISTURBANCE_TIME: f64 = 60.0;
/// Shortest interval between two reports of the same sound contact whose description
/// (speed, closing, range class) changed (s). *Guess.*
pub const REPORT_INTERVAL: f64 = 120.0;
/// Range error of the first manual ping as a share of the range; it falls as 1/n with the
/// number of pings on the same target (manual: every further ping is more accurate).
/// *Guess.*
pub const PING_RANGE_ERROR: f64 = 0.1;

/// What an acoustic set does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AcousticKind {
    /// Passive listening: bearing only.
    Hydrophone,
    /// Active sonar (echo ranging): range and bearing, betrays the sender.
    Sonar,
}

/// One hydrophone or sonar set with the limits of its library entry. Angles in radians.
#[derive(Debug, Clone, PartialEq)]
pub struct AcousticSet {
    /// Library node name (e.g. a sonar mark), or a generic name.
    pub name: String,
    /// Passive or active.
    pub kind: AcousticKind,
    /// Closest range (m; `MinRange`, 0 for the boat's sets).
    pub min_range: f64,
    /// Range against the reference target (m; `MaxRange`); never exceeded.
    pub max_range: f64,
    /// Target keel heights it detects (m, negative = below the sea; `MinHeight`,
    /// `MaxHeight`).
    pub target_heights: (f64, f64),
    /// Listener keel heights at which it works (`MinSensorHeight`, `MaxSensorHeight`;
    /// boat sets only), `None` = always.
    pub sensor_heights: Option<(f64, f64)>,
    /// Relative bearings it covers, either side of the bow (`MinBearing`..`MaxBearing`).
    pub bearings: (f64, f64),
    /// Elevations it covers: π/2 = horizontal, larger = below (`MinElevation`..
    /// `MaxElevation`; reading Likely: 90°..100° makes the historical close-range blind
    /// spot of early sonars).
    pub elevations: (f64, f64),
    /// Width of a manual ping's beam (boat sets: `SweepArc`); 0 = the whole arc.
    pub beam: f64,
    /// Raw `Sensitivity` (AI sets) — recorded, not used (meaning Unknown).
    pub raw_sensitivity: f64,
    /// Raw `RPMDetLevel` (boat sets) — recorded, not used (meaning Unknown).
    pub rpm_level: f64,
}

fn deg(d: f64) -> f64 {
    d.to_radians()
}

impl AcousticSet {
    /// The generic AI hydrophone (`AI_Hydrophone`, stock data).
    pub fn ai_hydrophone() -> Self {
        Self {
            name: "AI_Hydrophone".into(),
            kind: AcousticKind::Hydrophone,
            min_range: 10.0,
            max_range: 6000.0,
            target_heights: (-300.0, -10.0),
            sensor_heights: None,
            bearings: (0.0, deg(135.0)),
            elevations: (deg(80.0), deg(170.0)),
            beam: 0.0,
            raw_sensitivity: 0.0,
            rpm_level: 0.0,
        }
    }

    /// The generic AI sonar (`AI_Sonar`, stock data).
    pub fn ai_sonar() -> Self {
        Self {
            name: "AI_Sonar".into(),
            kind: AcousticKind::Sonar,
            min_range: 100.0,
            max_range: 4000.0,
            bearings: (0.0, deg(90.0)),
            elevations: (deg(90.0), deg(100.0)),
            ..Self::ai_hydrophone()
        }
    }

    /// The boat's first hydrophone (the `GHG` group listener, stock `Sensors.dat`).
    pub fn boat_hydrophone() -> Self {
        Self {
            name: "GHG".into(),
            kind: AcousticKind::Hydrophone,
            min_range: 0.0,
            max_range: 20_000.0,
            target_heights: (-300.0, 0.0),
            sensor_heights: Some((-500.0, -8.0)),
            bearings: (deg(10.0), deg(150.0)),
            elevations: (0.0, deg(360.0)),
            beam: 0.0,
            raw_sensitivity: 0.0,
            rpm_level: 0.25,
        }
    }

    /// The boat's active sonar upgrade (the `SGerat` set, stock `Sensors.dat`; fitted
    /// from 1942 by the upgrade tables, `notes/content/rules/boats.md`).
    pub fn boat_sonar() -> Self {
        Self {
            name: "SGerat".into(),
            kind: AcousticKind::Sonar,
            min_range: 0.0,
            max_range: 4000.0,
            target_heights: (-300.0, 0.0),
            sensor_heights: Some((-500.0, -5.0)),
            bearings: (0.0, deg(120.0)),
            elevations: (0.0, deg(360.0)),
            beam: deg(5.0),
            raw_sensitivity: 0.0,
            rpm_level: 0.0,
        }
    }
}

/// The constants of one acoustic family (`Sim.cfg` section × `Sensors.cfg` family).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcousticFamily {
    /// Shortest detection time (s).
    pub detection_time: f64,
    /// At sensitivity × effective range the detection time doubles.
    pub sensitivity: f64,
    /// `Sim.cfg` waves factor.
    pub waves: f64,
    /// `Sim.cfg` speed factor (m/s; the file gives knots): hydrophone = the speed of the
    /// reference target and of the listener's own-noise scale; sonar = the own speed at
    /// which the set is deaf (reading Likely; history agrees, see the doc).
    pub speed_reference: f64,
    /// `Sim.cfg` noise factor (hydrophone).
    pub noise: f64,
    /// `Sim.cfg` enemy surface factor (sonar, m²): reference echo area.
    pub surface_reference: f64,
    /// `Sensors.cfg` range factor.
    pub range_factor: f64,
    /// `Sensors.cfg` waves factor.
    pub family_waves: f64,
    /// `Sensors.cfg` (own) speed factor.
    pub family_speed: f64,
    /// `Sensors.cfg` aspect weight.
    pub family_aspect: f64,
    /// `Sensors.cfg` noise factor.
    pub family_noise: f64,
    /// `Sensors.cfg` already tracking modifier.
    pub tracking_modifier: f64,
    /// `Sensors.cfg` decay time (s).
    pub tracking_decay: f64,
}

/// Acoustic constants; defaults are the stock values.
#[derive(Debug, Clone, PartialEq)]
pub struct AcousticConfig {
    /// Hydrophone family.
    pub hydrophone: AcousticFamily,
    /// Active sonar family.
    pub sonar: AcousticFamily,
    /// How long a hydrophone contact is kept unheard (s; `Contacts.cfg` imprecise decay).
    pub hydrophone_decay: f64,
    /// How long a sonar contact is kept without an echo (s; `Sim.cfg [Sonar] Lose time`).
    pub sonar_decay: f64,
    /// Range class limits (m; `Contacts.cfg [ContactRange] Short`, `Medium`).
    pub short_range: f64,
    /// See `short_range`.
    pub medium_range: f64,
    /// Speed class thresholds of merchants (m/s; `[ContactSpeeds] Merchant`).
    pub merchant_speeds: [f64; 4],
    /// Speed class thresholds of warships, U-boats included (m/s; `Warship`).
    pub warship_speeds: [f64; 4],
}

impl Default for AcousticConfig {
    fn default() -> Self {
        Self {
            hydrophone: AcousticFamily {
                detection_time: 1.0,
                sensitivity: 0.03,
                waves: 0.5,
                speed_reference: 15.0 * KNOT,
                noise: 1.0,
                surface_reference: 0.0,
                range_factor: 1.0,
                family_waves: 0.2,
                family_speed: 0.5,
                family_aspect: 0.0,
                family_noise: 0.5,
                tracking_modifier: 20.0,
                tracking_decay: 150.0,
            },
            sonar: AcousticFamily {
                detection_time: 20.0,
                sensitivity: 0.03,
                waves: 0.5,
                speed_reference: 20.0 * KNOT,
                noise: 0.0,
                surface_reference: 200.0,
                range_factor: 1.0,
                family_waves: 0.0,
                family_speed: 0.0,
                family_aspect: 1.0,
                family_noise: 0.0,
                tracking_modifier: 20.0,
                tracking_decay: 150.0,
            },
            hydrophone_decay: 600.0,
            sonar_decay: 30.0,
            short_range: 1000.0,
            medium_range: 3000.0,
            merchant_speeds: [0.1 * KNOT, 8.0 * KNOT, 12.0 * KNOT, 35.0 * KNOT],
            warship_speeds: [0.1 * KNOT, 8.0 * KNOT, 19.0 * KNOT, 35.0 * KNOT],
        }
    }
}

impl AcousticConfig {
    /// Reads `Sim.cfg`, `Sensors.cfg` and `Contacts.cfg`; missing keys keep the stock
    /// default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let read = |path: &str| match vfs.read(path) {
            Ok(bytes) => Some(Ini::parse(&bytes, Comments::Inline)),
            Err(e) => {
                tracing::warn!("{path}: {e}; acoustic sensor defaults used");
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
        let knots = |ini: &Option<Ini>, section: &str, key: &str, field: &mut f64| {
            let mut kn = *field / KNOT;
            set(ini, section, key, &mut kn);
            *field = kn * KNOT;
        };
        let sim = read("data/Cfg/Sim.cfg");
        let sensors = read("data/Cfg/Sensors.cfg");
        for (section, fam) in [("Hydrophone", &mut c.hydrophone), ("Sonar", &mut c.sonar)] {
            set(&sim, section, "Detection time", &mut fam.detection_time);
            set(&sim, section, "Sensitivity", &mut fam.sensitivity);
            set(&sim, section, "Waves factor", &mut fam.waves);
            knots(&sim, section, "Speed factor", &mut fam.speed_reference);
            let p = "SensorParameters";
            set(
                &sensors,
                p,
                &format!("{section} range factor"),
                &mut fam.range_factor,
            );
            set(
                &sensors,
                p,
                &format!("{section} waves factor"),
                &mut fam.family_waves,
            );
            set(
                &sensors,
                p,
                &format!("{section} speed factor"),
                &mut fam.family_speed,
            );
            set(
                &sensors,
                p,
                &format!("{section} aspect"),
                &mut fam.family_aspect,
            );
            set(
                &sensors,
                p,
                &format!("{section} noise factor"),
                &mut fam.family_noise,
            );
            set(
                &sensors,
                p,
                &format!("{section} already tracking modifier"),
                &mut fam.tracking_modifier,
            );
            set(
                &sensors,
                p,
                &format!("{section} decay time"),
                &mut fam.tracking_decay,
            );
        }
        set(&sim, "Hydrophone", "Noise factor", &mut c.hydrophone.noise);
        set(
            &sim,
            "Sonar",
            "Enemy surface factor",
            &mut c.sonar.surface_reference,
        );
        set(&sim, "Sonar", "Lose time", &mut c.sonar_decay);
        let contacts = read("data/Cfg/Contacts.cfg");
        set(
            &contacts,
            "ContactSettings",
            "Decay Time For Imprecise Sensor Contacts",
            &mut c.hydrophone_decay,
        );
        set(&contacts, "ContactRange", "Short", &mut c.short_range);
        set(&contacts, "ContactRange", "Medium", &mut c.medium_range);
        let speeds = |key: &str, field: &mut [f64; 4]| {
            let v: Option<Vec<f64>> = contacts
                .as_ref()
                .and_then(|i| i.get("ContactSpeeds", key))
                .map(|s| {
                    s.split(',')
                        .filter_map(|x| x.trim().parse::<f64>().ok())
                        .collect()
                });
            match v {
                Some(v) if v.len() == 4 => {
                    for (f, x) in field.iter_mut().zip(v) {
                        *f = x * KNOT;
                    }
                }
                _ => tracing::warn!("[ContactSpeeds] {key} missing; default used"),
            }
        };
        speeds("Merchant", &mut c.merchant_speeds);
        speeds("Warship", &mut c.warship_speeds);
        c
    }

    /// The range class of `range` metres.
    pub fn range_class(&self, range: f64) -> RangeClass {
        if range < self.short_range {
            RangeClass::Short
        } else if range < self.medium_range {
            RangeClass::Medium
        } else {
            RangeClass::Long
        }
    }

    /// The speed class of a unit of `class` at `speed` m/s.
    pub fn speed_class(&self, class: ContactClass, speed: f64) -> SpeedClass {
        let t = match class {
            ContactClass::Merchant => &self.merchant_speeds,
            ContactClass::Warship => &self.warship_speeds,
        };
        let s = speed.abs();
        if s < t[0] {
            SpeedClass::Stationary
        } else if s < t[1] {
            SpeedClass::Slow
        } else if s < t[2] {
            SpeedClass::Medium
        } else if s < t[3] {
            SpeedClass::Fast
        } else {
            SpeedClass::VeryFast
        }
    }
}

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

/// Range words of the reports (`Contacts.cfg [ContactRange]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RangeClass {
    /// Below `Short` (1000 m).
    Short,
    /// Below `Medium` (3000 m).
    Medium,
    /// Farther.
    Long,
}

/// A sound contact as the HUD reports it: "Sound contact! <class> <speed> <closing>!
/// Bearing NNN! <range> range!".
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
    /// Range band.
    pub range: RangeClass,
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
#[derive(Debug, Clone, Default)]
pub struct AcousticState {
    /// Constants (stock defaults; `AcousticConfig::load` for a data set).
    pub config: AcousticConfig,
    hydrophones: Vec<Option<AcousticSet>>,
    sonars: Vec<Option<AcousticSet>>,
    sonar_active: Vec<bool>,
    silent: Vec<bool>,
    hydro: Vec<Vec<Track>>,
    sonar: Vec<Vec<Track>>,
    /// Depth-charge explosions (position, tick) that still disturb the water.
    disturbances: Vec<(DVec3, Tick)>,
    last_pinged: Vec<Option<Tick>>,
    /// Last report of (listener, target): description and tick.
    reports: BTreeMap<(u32, u32), (SpeedClass, bool, RangeClass, Tick)>,
    /// Manual pings on (pinger, target).
    pings: BTreeMap<(u32, u32), u32>,
}

impl AcousticState {
    pub(super) fn on_spawn(&mut self, class: &UnitClass) {
        let (h, s) = default_sets(class);
        self.hydrophones.push(h);
        self.sonars.push(s);
        self.sonar_active.push(false);
        self.silent.push(false);
        self.hydro.push(Vec::new());
        self.sonar.push(Vec::new());
        self.last_pinged.push(None);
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

    /// A unit's hydrophone set.
    pub fn hydrophone(&self, id: UnitId) -> Option<&AcousticSet> {
        self.hydrophones.get(id.index())?.as_ref()
    }

    /// A unit's sonar set.
    pub fn sonar_set(&self, id: UnitId) -> Option<&AcousticSet> {
        self.sonars.get(id.index())?.as_ref()
    }

    /// Switches a unit's active sonar on or off (AI escorts while hunting).
    pub fn set_sonar_active(&mut self, id: UnitId, on: bool) {
        if let Some(a) = self.sonar_active.get_mut(id.index()) {
            *a = on;
        }
    }

    /// True while the unit's sonar is pinging.
    pub fn sonar_active(&self, id: UnitId) -> bool {
        self.sonar_active.get(id.index()).copied().unwrap_or(false)
    }

    /// True while the unit is rigged for silent running.
    pub fn silent_running(&self, id: UnitId) -> bool {
        self.silent.get(id.index()).copied().unwrap_or(false)
    }

    /// The last hydrophone fix of `target` held by `observer` (bearing-only sensor).
    pub fn hydrophone_fix(&self, observer: UnitId, target: UnitId) -> Option<Fix> {
        fix(&self.hydro, observer, target)
    }

    /// The last sonar fix of `target` held by `observer`.
    pub fn sonar_fix(&self, observer: UnitId, target: UnitId) -> Option<Fix> {
        fix(&self.sonar, observer, target)
    }

    /// True if `observer` hears `target` on its hydrophone (contact held).
    pub fn hears(&self, observer: UnitId, target: UnitId) -> bool {
        self.hydrophone_fix(observer, target).is_some()
    }

    /// Records a depth-charge explosion that disturbs the water.
    pub fn add_disturbance(&mut self, position: DVec3, tick: Tick) {
        self.disturbances.push((position, tick));
    }

    /// `p` lies in disturbed water at `tick` (disturbances last `time` seconds).
    fn disturbed(&self, p: DVec3, tick: Tick, time: f64) -> bool {
        self.disturbances.iter().any(|(d, t)| {
            (tick.0.saturating_sub(t.0)) as f64 * DT <= time
                && horizontal(*d - p) <= DISTURBANCE_RADIUS
        })
    }
}

fn fix(table: &[Vec<Track>], observer: UnitId, target: UnitId) -> Option<Fix> {
    let t = table.get(observer.index())?.get(target.index())?;
    t.held.then_some(Fix {
        position: t.last_position,
        velocity: t.last_velocity,
        at: t.last_seen,
    })
}

/// The default sets of a class: submarines the boat hydrophone; warships of the escort
/// types (`UnitType` 0–4: patrol craft, corvette, frigate, destroyer escort, destroyer)
/// the generic AI hydrophone and sonar; everything else none. The dated sets of a unit's
/// `.sns` replace these (`asw::equip`).
pub fn default_sets(class: &UnitClass) -> (Option<AcousticSet>, Option<AcousticSet>) {
    match &class.params {
        ClassParams::Submarine(_) => (Some(AcousticSet::boat_hydrophone()), None),
        ClassParams::Ship(p) if (0..=4).contains(&p.unit_type) => (
            Some(AcousticSet::ai_hydrophone()),
            Some(AcousticSet::ai_sonar()),
        ),
        _ => (None, None),
    }
}

fn horizontal(d: DVec3) -> f64 {
    d.x.hypot(d.z)
}

fn bearing_of(d: DVec3) -> f64 {
    d.x.atan2(-d.z).rem_euclid(std::f64::consts::TAU)
}

fn angle_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(std::f64::consts::TAU);
    if d > std::f64::consts::PI {
        d - std::f64::consts::TAU
    } else {
        d
    }
}

/// Radiated noise of a unit relative to a surface ship at the hydrophone reference speed:
/// (speed / reference)², at least [`NOISE_FLOOR`]; × [`ELECTRIC_NOISE`] submerged, ×
/// [`CAVITATION_NOISE`] above the cavitation speed for its keel depth, ×
/// [`SILENT_RUNNING_NOISE`] when rigged for silent running.
pub fn radiated_noise(
    cfg: &AcousticConfig,
    speed: f64,
    submerged: bool,
    keel_depth: f64,
    silent: bool,
) -> f64 {
    let v = speed.abs() / cfg.hydrophone.speed_reference.max(0.1);
    let mut l = (v * v).max(NOISE_FLOOR);
    if submerged {
        l *= ELECTRIC_NOISE;
        if speed.abs() > cavitation_speed(keel_depth) {
            l *= CAVITATION_NOISE;
        }
    }
    if silent {
        l *= SILENT_RUNNING_NOISE;
    }
    l
}

/// Speed above which a submerged propeller cavitates at `keel_depth` metres.
pub fn cavitation_speed(keel_depth: f64) -> f64 {
    CAVITATION_SPEED * (1.0 + keel_depth.max(0.0) / 10.0).sqrt()
}

/// Effective hydrophone range (m) of `set` against a target of radiated noise `noise`,
/// for a listener moving at `own_speed` m/s with the set at `health` (0..1): set range ×
/// range factor × (noise / sea noise)^(noise factors) × own-speed term. Sea noise = 1 +
/// waves factors × (sea state − [`CALM_SEA_STATE`])² (rough seas drown the target,
/// *guess of form*); own-speed term: [`OWN_SPEED_EXPONENT`].
pub fn hydrophone_range(
    cfg: &AcousticConfig,
    env: &SensorEnvironment,
    set: &AcousticSet,
    own_speed: f64,
    noise: f64,
    health: f64,
) -> f64 {
    let f = &cfg.hydrophone;
    let kn = (f.noise * f.family_noise).max(0.0);
    let kw = (f.waves * f.family_waves).clamp(0.0, 1.0);
    let rough = (env.sea_state.clamp(0.0, 9.0) - CALM_SEA_STATE).max(0.0);
    let sea_noise = 1.0 + kw * rough * rough;
    let loud = (noise / sea_noise).clamp(0.0, 1.0).powf(kn);
    let v = (own_speed.abs() / f.speed_reference.max(0.1)).min(2.0);
    let own = (1.0 - f.family_speed * v.powf(OWN_SPEED_EXPONENT)).max(0.0);
    set.max_range * f.range_factor * loud * own * health.clamp(0.0, 1.0)
}

/// Effective sonar range (m) of `set` against a target presenting `area` m² of hull, for
/// a sender moving at `own_speed` m/s: × (area / reference)^(¼ × aspect weight)
/// (two-way spreading), × (1 − (own speed / speed factor)⁴), × the waves term.
pub fn sonar_range(
    cfg: &AcousticConfig,
    env: &SensorEnvironment,
    set: &AcousticSet,
    own_speed: f64,
    area: f64,
    health: f64,
) -> f64 {
    let f = &cfg.sonar;
    let aspect = if f.surface_reference > 0.0 {
        (area.max(0.0) / f.surface_reference)
            .powf(0.25 * f.family_aspect)
            .clamp(ASPECT_TERM.0, ASPECT_TERM.1)
    } else {
        1.0
    };
    let own = (1.0 - (own_speed.abs() / f.speed_reference.max(0.1)).powi(4)).max(0.0);
    let kw = (f.waves * f.family_waves).clamp(0.0, 1.0);
    let waves = 1.0 - kw * (env.sea_state / 9.0).clamp(0.0, 1.0);
    (set.max_range * f.range_factor * aspect * own * waves * health.clamp(0.0, 1.0))
        .min(set.max_range * f.range_factor)
}

/// Time (s) to detect at `range` with effective range `max_range` for a family.
pub fn acoustic_detection_time(f: &AcousticFamily, range: f64, max_range: f64) -> Option<f64> {
    (range <= max_range && max_range > 0.0)
        .then(|| f.detection_time * (1.0 + range / (f.sensitivity.max(1e-6) * max_range)))
}

/// Hull area a target presents to a sonar on bearing `los_bearing` (m²): length × beam
/// side on, beam² end on (a submerged hull is about as high as it is wide).
pub fn echo_area(dims: &HullProfile, heading: f64, los_bearing: f64) -> f64 {
    let a = (los_bearing - heading).sin().abs();
    dims.length * dims.beam * a + dims.beam * dims.beam * (1.0 - a)
}

/// Where a target lies for a set: range (m), relative bearing and elevation checks.
struct Geometry {
    range: f64,
    bearing: f64,
    rel: f64,
    elevation: f64,
}

fn geometry(listener: &Body, listener_keel: f64, target: &Body, target_keel: f64) -> Geometry {
    let d = target.position - listener.position;
    let range = horizontal(d);
    let bearing = bearing_of(d);
    let rel = angle_diff(bearing, listener.heading).abs();
    let elevation = std::f64::consts::FRAC_PI_2 + (target_keel - listener_keel).atan2(range);
    Geometry {
        range,
        bearing,
        rel,
        elevation,
    }
}

fn covers(set: &AcousticSet, g: &Geometry, target_keel: f64) -> bool {
    let h = -target_keel;
    g.range >= set.min_range
        && h >= set.target_heights.0
        && h <= set.target_heights.1
        && g.rel >= set.bearings.0 - 1e-9
        && g.rel <= set.bearings.1 + 1e-9
        && g.elevation >= set.elevations.0 - 1e-9
        && g.elevation <= set.elevations.1 + 1e-9
}

fn listening(set: &AcousticSet, listener_keel: f64) -> bool {
    set.sensor_heights
        .is_none_or(|(lo, hi)| -listener_keel >= lo && -listener_keel <= hi)
}

/// Keel depth of a unit (m below the sea).
fn keel_depth(body: &Body, dims: Option<&HullProfile>) -> f64 {
    body.depth() + dims.map_or(0.0, |d| d.draft)
}

fn is_submerged_boat(kind: UnitKind, body: &Body) -> bool {
    kind == UnitKind::Submarine && body.depth() > super::SURFACED_MAX_DEPTH
}

/// Report class of a unit.
pub fn contact_class(class: &UnitClass) -> ContactClass {
    match &class.params {
        ClassParams::Ship(p) if p.is_merchant() => ContactClass::Merchant,
        _ => ContactClass::Warship,
    }
}

/// True if units of sides `a` and `b` fight each other.
pub fn hostile(a: Side, b: Side) -> bool {
    a != b && a != Side::Neutral && b != Side::Neutral
}

/// The player's (or any listener's) held sound contacts as the HUD reports them.
pub fn sound_contacts(state: &SimState, observer: UnitId) -> Vec<SoundContactView> {
    let a = &state.sensors.acoustic;
    let Some(row) = a.hydro.get(observer.index()) else {
        return Vec::new();
    };
    let from = state.bodies[observer.index()];
    row.iter()
        .enumerate()
        .filter(|(_, t)| t.held)
        .map(|(j, t)| {
            let target = UnitId(j as u32);
            describe(
                &a.config,
                contact_class(state.class_of(target)),
                &from,
                target,
                t,
            )
        })
        .collect()
}

fn describe(
    cfg: &AcousticConfig,
    class: ContactClass,
    from: &Body,
    target: UnitId,
    t: &Track,
) -> SoundContactView {
    let d = t.last_position - from.position;
    let range = horizontal(d);
    let rel_v = t.last_velocity - from.forward() * from.speed;
    let closing = range > 0.0 && rel_v.dot(d) / range < -0.05;
    SoundContactView {
        target,
        bearing: bearing_of(d),
        class,
        speed: cfg.speed_class(class, t.last_velocity.length()),
        closing,
        range: cfg.range_class(range),
    }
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
        _ => {}
    }
}

/// One ping along `bearing`: an echo from every target in the beam and range; every unit
/// with a hydrophone in hearing range detects the sender at once.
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
    for t in 0..state.units.len() {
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
        let r = sonar_range(
            &cfg,
            &env,
            &set,
            body.speed,
            echo_area(&td, tb.heading, g.bearing),
            health,
        );
        if in_beam && covers(&set, &g, tk) && g.range <= r {
            let target = UnitId(t as u32);
            let n = state
                .sensors
                .acoustic
                .pings
                .entry((pinger.0, target.0))
                .or_insert(0);
            *n += 1;
            let err = PING_RANGE_ERROR / f64::from(*n);
            let roll = crate::damage::unit_random(
                state.seed,
                tick,
                target,
                0x5_0A12 + u64::from(pinger.0),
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
    // The ping betrays the sender to every hydrophone that can hear it.
    for o in 0..state.units.len() {
        if o == i || !state.units[o].alive {
            continue;
        }
        let ob = state.bodies[o];
        if horizontal(ob.position - body.position) > set.max_range * PING_HEARD_FACTOR
            || state.sensors.acoustic.hydrophones[o].is_none()
        {
            continue;
        }
        let row = &mut state.sensors.acoustic.hydro[o];
        if row.len() <= i {
            row.resize(i + 1, Track::default());
        }
        row[i].progress = 1.0;
        row[i].last_position = body.position;
        row[i].last_velocity = body.forward() * body.speed;
    }
}

/// Runs hydrophone and sonar detection and the pinging reports (after visual detection).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let player = state.player();
    let classes: Vec<ContactClass> = state
        .ids()
        .map(|id| contact_class(state.class_of(id)))
        .collect();
    // The radio room's efficiency (1.0 without a crew) scales both sets' ranges.
    let operators: Vec<f64> = state
        .ids()
        .map(|id| crate::crew::efficiency(state, id, crate::crew::System::Hydrophone))
        .collect();
    // Radiated noise of every unit (snorkel diesels, pumps).
    let noises: Vec<f64> = state
        .ids()
        .map(|id| {
            let dims = state.damage.hull(id);
            let keel = keel_depth(&state.bodies[id.index()], dims.as_ref());
            unit_noise(state, id, keel)
        })
        .collect();
    // The data set's sensor factors (`factors`: year, near the surface, shallow water,
    // thermal layers; stock none) and the sea floor under each boat they need.
    let factors = super::factors::acoustic(state);
    let floors: Vec<Option<f64>> = state
        .bodies
        .iter()
        .zip(&state.units)
        .map(|(b, u)| {
            (factors.shallow_water.is_some() && u.kind == UnitKind::Submarine)
                .then(|| state.seabed.depth_at(b.position.x, b.position.z))
                .flatten()
        })
        .collect();
    let boats: Vec<bool> = state
        .units
        .iter()
        .map(|u| u.kind == UnitKind::Submarine)
        .collect();
    let ai: Vec<bool> = state.units.iter().map(|u| !u.player).collect();
    // `RealisticSensors` off: the player's hydrophone and sonar are not limited by the sea
    // or their own speed (`documentation/simulation/sensors.md`, "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let calm = SensorEnvironment {
        sea_state: 0.0,
        ..env
    };
    // The data set's tuning (`tuning`): disturbance time, deaf hydrophone on the snorkel.
    let disturbance_time = state.tuning.disturbance_time;
    let deaf: Vec<bool> = (0..n)
        .map(|o| {
            state.tuning.hydrophone_deaf_on_snorkel && state.physics.snorkelling(UnitId(o as u32))
        })
        .collect();
    let acoustic = &mut state.sensors.acoustic;
    // Decoys in the water may be taken for the boat that launched them (`decoy`).
    let decoys = &state.sensors.decoys;
    let any_decoys = !decoys.decoys().is_empty();
    let seed = state.seed;
    let mut taken: Vec<(UnitId, u32)> = Vec::new();
    acoustic
        .disturbances
        .retain(|(_, t)| (tick.0.saturating_sub(t.0)) as f64 * DT <= disturbance_time);
    let cfg = acoustic.config.clone();
    // Per-unit values needed as targets.
    let targets: Vec<Option<(Body, HullProfile, f64, f64)>> = (0..n)
        .map(|t| {
            let info = &state.units[t];
            if !info.alive || matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft) {
                return None;
            }
            let id = UnitId(t as u32);
            let dims = state.damage.hull(id)?;
            let body = state.bodies[t];
            let keel = keel_depth(&body, Some(&dims));
            Some((body, dims, keel, noises[t]))
        })
        .collect();
    // Target velocities (horizontal, m/s) for the tracks.
    let velocities: Vec<DVec3> = state.bodies.iter().map(|b| b.forward() * b.speed).collect();
    for o in 0..n {
        let observer = UnitId(o as u32);
        for table in [&mut acoustic.hydro[o], &mut acoustic.sonar[o]] {
            if table.len() < n {
                table.resize(n, Track::default());
            }
        }
        let alive = state.units[o].alive
            && !matches!(state.units[o].kind, UnitKind::Torpedo | UnitKind::Aircraft);
        let Some((ob, _, okeel, _)) = targets[o] else {
            drop_all(
                &mut acoustic.hydro[o],
                observer,
                tick,
                alive,
                cfg.hydrophone_decay,
                events,
            );
            drop_all(
                &mut acoustic.sonar[o],
                observer,
                tick,
                alive,
                cfg.sonar_decay,
                events,
            );
            continue;
        };
        let listener_disturbed = acoustic.disturbed(ob.position, tick, disturbance_time);
        let unlimited = !ai[o] && !realistic;
        let (lenv, lspeed) = if unlimited {
            (&calm, 0.0)
        } else {
            (&env, ob.speed)
        };
        // Hydrophone.
        let hset = acoustic.hydrophones[o]
            .as_ref()
            .filter(|s| !deaf[o] && listening(s, okeel));
        let hhealth = state.damage.system_health(observer, BoatSystem::Hydrophone) * operators[o];
        // No range beats the set's own (`hydrophone_range`: every other factor ≤ 1).
        let hreach = hset.map_or(0.0, |s| s.max_range * cfg.hydrophone.range_factor);
        for t in 0..n {
            let det = hset
                .filter(|_| t != o && !listener_disturbed)
                .and_then(|set| {
                    let (tb, _, tk, noise) = targets[t]?;
                    if beyond(&ob, &tb, hreach) {
                        return None;
                    }
                    if acoustic.disturbed(tb.position, tick, disturbance_time) {
                        return None;
                    }
                    let g = geometry(&ob, okeel, &tb, tk);
                    if !covers(set, &g, tk) {
                        return None;
                    }
                    let (fh, _) = if unlimited {
                        (1.0, 1.0)
                    } else {
                        factors.ranges(ai[o], boats[t], okeel, tk, floors[t])
                    };
                    let r = hydrophone_range(&cfg, lenv, set, lspeed, noise, hhealth) * fh;
                    let real = acoustic_detection_time(&cfg.hydrophone, g.range, r)
                        .map(|time| (time, tb.position, velocities[t]));
                    if !any_decoys {
                        return real;
                    }
                    // The bubbling can, heard as the boat for a few seconds.
                    let lure = decoys.lure(
                        seed,
                        tick,
                        observer,
                        ob.position,
                        UnitId(t as u32),
                        tb.position,
                        echo_area(&targets[t]?.1, tb.heading, g.bearing),
                        false,
                        |d| {
                            let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                            covers(set, &dg, -d.position.y)
                                .then(|| acoustic_detection_time(&cfg.hydrophone, dg.range, r))
                                .flatten()
                        },
                    );
                    lure.map(|l| (l.time, l.position, l.velocity)).or(real)
                });
            let gained = track_step(
                &mut acoustic.hydro[o][t],
                det,
                tick,
                &cfg.hydrophone,
                cfg.hydrophone_decay,
            );
            if gained && Some(observer) == player {
                let view = describe(
                    &cfg,
                    classes[t],
                    &ob,
                    UnitId(t as u32),
                    &acoustic.hydro[o][t],
                );
                acoustic.reports.insert(
                    (observer.0, t as u32),
                    (view.speed, view.closing, view.range, tick),
                );
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::SoundContact {
                        observer,
                        contact: view,
                    },
                });
            } else if Some(observer) == player && acoustic.hydro[o][t].held {
                // Re-report a held contact whose description changed.
                let view = describe(
                    &cfg,
                    classes[t],
                    &ob,
                    UnitId(t as u32),
                    &acoustic.hydro[o][t],
                );
                let key = (observer.0, t as u32);
                let changed = acoustic.reports.get(&key).is_none_or(|&(s, c, r, at)| {
                    (s, c, r) != (view.speed, view.closing, view.range)
                        && (tick.0 - at.0) as f64 * DT >= REPORT_INTERVAL
                });
                if changed {
                    acoustic
                        .reports
                        .insert(key, (view.speed, view.closing, view.range, tick));
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::SoundContact {
                            observer,
                            contact: view,
                        },
                    });
                }
            }
        }
        // Active sonar.
        let sset = acoustic.sonars[o]
            .as_ref()
            .filter(|s| acoustic.sonar_active[o] && listening(s, okeel));
        let shealth = state.damage.system_health(observer, BoatSystem::Sonar) * operators[o];
        // `sonar_range` never exceeds the set's own.
        let sreach = sset.map_or(0.0, |s| s.max_range * cfg.sonar.range_factor);
        for (t, target) in targets.iter().enumerate() {
            let det = sset
                .filter(|_| t != o && !listener_disturbed)
                .and_then(|set| {
                    let (tb, td, tk, _) = (*target)?;
                    if beyond(&ob, &tb, sreach) {
                        return None;
                    }
                    if acoustic.disturbed(tb.position, tick, disturbance_time) {
                        return None;
                    }
                    let g = geometry(&ob, okeel, &tb, tk);
                    if !covers(set, &g, tk) {
                        return None;
                    }
                    let (_, fs) = if unlimited {
                        (1.0, 1.0)
                    } else {
                        factors.ranges(ai[o], boats[t], okeel, tk, floors[t])
                    };
                    let r = sonar_range(
                        &cfg,
                        lenv,
                        set,
                        lspeed,
                        echo_area(&td, tb.heading, g.bearing),
                        shealth,
                    ) * fs;
                    let real = acoustic_detection_time(&cfg.sonar, g.range, r)
                        .map(|time| (time, tb.position, velocities[t]));
                    if !any_decoys {
                        return real;
                    }
                    // A decoy's echo taken for the boat (`decoy`).
                    let lure = decoys.lure(
                        seed,
                        tick,
                        observer,
                        ob.position,
                        UnitId(t as u32),
                        tb.position,
                        echo_area(&td, tb.heading, g.bearing),
                        true,
                        |d| {
                            let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                            if !covers(set, &dg, -d.position.y) {
                                return None;
                            }
                            let dr = sonar_range(&cfg, &env, set, ob.speed, d.surface, shealth);
                            acoustic_detection_time(&cfg.sonar, dg.range, dr)
                        },
                    );
                    match lure {
                        Some(l) => {
                            taken.push((observer, l.decoy));
                            Some((l.time, l.position, l.velocity))
                        }
                        None => real,
                    }
                });
            track_step(
                &mut acoustic.sonar[o][t],
                det,
                tick,
                &cfg.sonar,
                cfg.sonar_decay,
            );
        }
        // "Enemy is pinging us": the player hears an active sonar in range.
        if let (Some(set), Some(p)) = (sset, player)
            && p != observer
            && hostile(state.units[o].side, state.units[p.index()].side)
            && let Some((pb, ..)) = targets[p.index()]
            && horizontal(pb.position - ob.position) <= set.max_range * PING_HEARD_FACTOR
            && acoustic.last_pinged[p.index()]
                .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= PING_REPORT_INTERVAL)
        {
            acoustic.last_pinged[p.index()] = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Pinged {
                    by: observer,
                    target: p,
                },
            });
        }
    }
    for (observer, decoy) in taken {
        state.sensors.decoys.note_taken(observer, decoy, tick);
    }
}

/// A decoy as a body for the acoustic geometry (no heading, no speed).
fn decoy_body(d: &super::decoy::Decoy) -> Body {
    Body {
        position: d.position,
        ..Body::default()
    }
}

/// True when `target` lies horizontally farther from `listener` than `reach` (m), with a
/// margin for rounding: a cheap test before the exact geometry (`reach` ≤ 0: always).
fn beyond(listener: &Body, target: &Body, reach: f64) -> bool {
    let d = target.position - listener.position;
    let b = reach * (1.0 + 1.0e-6) + 1.0e-6;
    !(reach > 0.0 && d.x * d.x + d.z * d.z <= b * b)
}

/// Advances one track with a detection (time to detect, position, velocity) or none;
/// returns true when the contact is gained this tick.
fn track_step(
    track: &mut Track,
    det: Option<(f64, DVec3, DVec3)>,
    tick: Tick,
    f: &AcousticFamily,
    decay: f64,
) -> bool {
    match det {
        Some((time, position, velocity)) => {
            track.last_seen = tick;
            track.last_position = position;
            track.last_velocity = velocity;
            if !track.held {
                let bonus = track
                    .lost_at
                    .is_some_and(|l| (tick.0 - l.0) as f64 * DT <= f.tracking_decay);
                let rate = if bonus { f.tracking_modifier } else { 1.0 };
                track.progress += rate * DT / time;
                if track.progress >= 1.0 {
                    track.held = true;
                    track.progress = 0.0;
                    return true;
                }
            }
            false
        }
        None => {
            // A ping heard (progress 1 set by `manual_ping`) makes a contact on the
            // sender's last position.
            if !track.held && track.progress >= 1.0 {
                track.held = true;
                track.progress = 0.0;
                track.last_seen = tick;
                return true;
            }
            // Progress fades over one base detection time (sweeps and turns interrupt an
            // acoustic contact without losing what was built; *guess*).
            track.progress = (track.progress - DT / f.detection_time.max(DT)).max(0.0);
            if track.held && (tick.0 - track.last_seen.0) as f64 * DT >= decay {
                track.held = false;
                track.lost_at = Some(tick);
            }
            false
        }
    }
}

fn drop_all(
    row: &mut [Track],
    _observer: UnitId,
    tick: Tick,
    alive: bool,
    decay: f64,
    _events: &mut [SimEvent],
) {
    for t in row.iter_mut() {
        t.progress = 0.0;
        if t.held && (!alive || (tick.0 - t.last_seen.0) as f64 * DT >= decay) {
            t.held = false;
            t.lost_at = Some(tick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn louder_targets_are_heard_farther() {
        let cfg = AcousticConfig::default();
        let env = SensorEnvironment::default();
        let set = AcousticSet::ai_hydrophone();
        let slow = radiated_noise(&cfg, 2.0 * KNOT, true, 50.0, false);
        let fast = radiated_noise(&cfg, 7.0 * KNOT, true, 50.0, false);
        let silent = radiated_noise(&cfg, 2.0 * KNOT, true, 50.0, true);
        let r = |n| hydrophone_range(&cfg, &env, &set, 8.0 * KNOT, n, 1.0);
        assert!(r(fast) > r(slow) && r(slow) > r(silent));
        // Own speed deafens: at twice the reference speed the set hears nothing.
        assert_eq!(
            hydrophone_range(&cfg, &env, &set, 30.0 * KNOT, fast, 1.0),
            0.0
        );
    }

    #[test]
    fn sonar_deaf_at_its_speed_factor() {
        let cfg = AcousticConfig::default();
        let env = SensorEnvironment::default();
        let set = AcousticSet::ai_sonar();
        assert!(sonar_range(&cfg, &env, &set, 10.0 * KNOT, 355.0, 1.0) > 3000.0);
        assert_eq!(sonar_range(&cfg, &env, &set, 20.0 * KNOT, 355.0, 1.0), 0.0);
        let end_on = sonar_range(&cfg, &env, &set, 0.0, 28.0, 1.0);
        let side_on = sonar_range(&cfg, &env, &set, 0.0, 355.0, 1.0);
        assert!(end_on < 0.7 * side_on);
    }

    #[test]
    fn classes_follow_contacts_cfg() {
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
