//! Hydrophone (passive) and active sonar for every side (owner: sensors). Model, numbers
//! and what is a guess: `documentation/simulation/sensors.md`, "Sensors", "Hydrophone and sonar".
//!
//! Data: `Sim.cfg` `[Hydrophone]`/`[Sonar]`, `Sensors.cfg` `Hydrophone ...`/`Sonar ...`,
//! `Contacts.cfg` (decay, range and speed classes) and the per-set limits of the sensor
//! libraries (AI sets: `obj_Sensor` in `data/Library/AI_Sensors.dat`; the boat's sets:
//! `SensorData` in `data/Library/Sensors.dat`; loaded by `asw::data`). The detection
//! machinery is the visual one (`super::Track`): progress at 1/t while detectable, the
//! contact kept for a decay time afterwards, a tracking bonus after a loss.

mod config;
mod detection;
mod model;
mod save;

use std::collections::BTreeMap;

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, horizontal_hypot};
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::{KNOT, SensorEnvironment, Track, TrackTable};
use crate::command::{Command, Order};
use crate::damage::{BoatSystem, HullProfile};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

pub use config::*;
pub use detection::*;
pub use model::*;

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
/// observer's account (2026-12-12; ranks above guesses, below data and observation): a
/// destroyer at 17 kn or more is heard at the set's full range, creeping at 5 kn on a
/// search only about 3 km off; a merchant at 7–9 kn about 8–12 km off.
pub const WARSHIP_QUIET_EXPONENT: f64 = 1.45;
/// Exponent of the listener's own-speed loss: range × (1 − `Hydrophone speed factor` ×
/// (own speed / reference)^this). *Guess*, fitted to the observer's account (2026-12-12): no
/// sudden deafness; at 8 kn about a fifth of the reach lost, at 15 kn about half (stock).
pub const OWN_SPEED_EXPONENT: f64 = 1.5;
/// Sea state up to which the sea adds no noise. *Guess.*
pub const CALM_SEA_STATE: f64 = 2.0;

/// Clamp of the sonar aspect term. *Guess.*
const ASPECT_TERM: (f64, f64) = (0.3, 1.3);
/// A pinging sonar is heard by a boat within this multiple of the set's maximum range.
/// *Guess.*
pub const PING_HEARD_FACTOR: f64 = 1.5;
/// Whether an active sonar that last pinged at `last` (`None`: not yet) pings again at
/// `tick`: one ping per `interval` seconds, the first at once. The interval is the data's
/// sonar `Detection time` (`Sim.cfg` `[Sonar]`: stock 20 s, OAE 12 s, GWX 10 s), *our
/// reading*: the only timing the data gives the active sonar (no set has a sweep period).
pub fn ping_due(last: Option<Tick>, tick: Tick, interval: f64) -> bool {
    last.is_none_or(|t| tick.0.saturating_sub(t.0) as f64 * DT >= interval.max(DT) - 1e-9)
}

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
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, Default)]
pub struct AcousticState {
    /// Constants (stock defaults; `AcousticConfig::load` for a data set).
    pub config: AcousticConfig,
    hydrophones: Vec<Option<AcousticSet>>,
    sonars: Vec<Option<AcousticSet>>,
    sonar_active: Vec<bool>,
    silent: Vec<bool>,
    hydro: TrackTable,
    sonar: TrackTable,
    /// Depth-charge explosions (position, tick) that still disturb the water.
    disturbances: Vec<(DVec3, Tick)>,
    last_pinged: Vec<Option<Tick>>,
    /// Per unit: its active sonar's last ping (`None` while it does not ping): one ping
    /// every [`AcousticFamily::detection_time`] ([`ping_due`]).
    last_ping: Vec<Option<Tick>>,
    /// Last report of (listener, target): description and tick.
    reports: BTreeMap<(u32, u32), (SpeedClass, bool, RangeClass, Tick)>,
    /// Manual pings on (pinger, target).
    pings: BTreeMap<(u32, u32), u32>,
    /// What the player's hydrophone hears this tick ([`HydrophoneSignal`]): the first
    /// player boat's ([`SimState::player`]).
    heard: Vec<HydrophoneSignal>,
    /// What the other player boats' hydrophones hear this tick (multiplayer, ADR 0025),
    /// by boat; empty in single play.
    heard_others: Vec<(UnitId, HydrophoneSignal)>,
}

impl AcousticState {
    pub(super) fn on_spawn(&mut self, class: &UnitClass) {
        let (h, s) = default_sets(class);
        self.hydrophones.push(h);
        self.sonars.push(s);
        self.sonar_active.push(false);
        self.silent.push(false);
        self.hydro.push_row();
        self.sonar.push_row();
        self.last_pinged.push(None);
        self.last_ping.push(None);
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
                && horizontal_hypot(*d - p) <= DISTURBANCE_RADIUS
        })
    }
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
        Command::EchoSounding => {
            let heard = echo_sounder_heard(state, order.unit);
            betray_ping(state, order.unit, heard);
        }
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
    betray_ping(state, pinger, set.max_range * PING_HEARD_FACTOR);
}

/// How far the echo sounder's ping is heard (m): as the boat's own sonar's ping, else as
/// the AI sonar's (*guess*: no set in any data set describes the echo sounder).
fn echo_sounder_heard(state: &SimState, unit: UnitId) -> f64 {
    let range = state
        .sensors
        .acoustic
        .sonar_set(unit)
        .map_or_else(|| AcousticSet::ai_sonar().max_range, |s| s.max_range);
    range * PING_HEARD_FACTOR
}

/// A ping betrays its sender to every hydrophone within `heard` metres.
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
