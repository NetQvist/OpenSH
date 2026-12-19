//! The escort AI (owner: asw), after twoteam/ai_escorts_spec_two_team.md: patrol (the
//! helmsman's route or the convoy's station); an attack on a contact held by any sensor
//! (steering for the lead point, an offset approach, one escort running in while the
//! others wait, depth charges, K-guns and the hedgehog over the boat); a search of a
//! remembered datum (after a hit, a sighted torpedo or a lost contact: run there, then a
//! widening spiral); and give up. Model, numbers and sources:
//! `documentation/simulation/escorts/README.md`, "Escorts and depth charges".

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, heading_vector, horizontal_hypot};

use super::doctrine::Skill;
use super::{Launcher, LauncherKind, launch, launch_contact, roll};
use crate::air::RadarSet;
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};
use approach::*;
pub(crate) use think::*;
mod approach;
mod plan;
mod regain;
mod save;
mod share;
mod think;
pub use plan::*;
pub use regain::*;
pub(crate) use share::*;

/// Course changes below this are not re-ordered (radians, 0.5°).
const COURSE_EPSILON: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// A fix counts as current for this long after the last detection (s); about one
/// detection round (twoteam/ai_escorts_spec_two_team.md 2.1 (A): rounds 0.7–1.3 s apart)
/// with room for the sensors' own update steps.
const FRESH: f64 = 5.0;
/// Hydrophone range estimate: the true range × (0.6 .. 1.4), redrawn every 30 s. *Guess.*
const HYDRO_RANGE_SPREAD: (f64, f64) = (0.6, 0.8);
/// Hydrophone range estimates are redrawn this often (ticks).
const HYDRO_ESTIMATE_TICKS: u64 = 600;
/// The telegraph setting (−1 full astern .. 1 full ahead) for an `asked` speed at `present`
/// speed of a ship whose top speed is `top` (m/s; twoteam/ai_escorts_spec_two_team.md 4.5
/// (A), "The sign": present ÷ top + (asked − present) ÷ [`HUNT_SPEED_STEP`], held between
/// full astern and full ahead).
pub fn hunt_setting(asked: f64, present: f64, top: f64) -> f64 {
    if top <= 0.0 {
        return 0.0;
    }
    (present / top + (asked - present) / HUNT_SPEED_STEP).clamp(-1.0, 1.0)
}

/// The telegraph setting of a hedgehog escort's brake at `present` speed (`top` its top
/// speed): asked [`HEDGEHOG_BRAKE`] − present (4.5 (A)): full astern from any fair speed,
/// easing below about 0.8 m/s.
pub fn hedgehog_brake(present: f64, top: f64) -> f64 {
    hunt_setting(HEDGEHOG_BRAKE - present, present, top)
}

/// How long a hedgehog salvo takes to leave the launcher (s; 4.5 (A), "How long"): its
/// [`HEDGEHOG_PAIRS`] pairs spread evenly over the difference in flight time between a round
/// thrown to `max_range` and one thrown to `max_range` less `diameter` (the weapon's data).
/// The flight: a round in vacuum at the one launch speed that reaches `max_range` at 45°, the
/// shorter throw on the flatter path (*ours*, A?: no flight law is given; about 2.3 s for a
/// 250 m throw and a 40 m pattern, the item's "about 2 s").
pub fn hedgehog_release(max_range: f64, diameter: f64) -> f64 {
    const G: f64 = 9.81;
    if max_range <= 0.0 {
        return 0.0;
    }
    let v = (G * max_range).sqrt();
    let flight = |range: f64| {
        let r = range.clamp(0.0, max_range);
        let angle = 0.5 * (r / max_range).asin();
        2.0 * v * angle.sin() / G
    };
    flight(max_range) - flight(max_range - diameter.max(0.0))
}

/// A remembered contact's speed bleeds off this fast (m/s per s): the enemy's dead
/// reckoning brings the lost boat to a stop close to where it was lost
/// (twoteam/ai_escorts_spec_two_team.md 2.9 (A): "about 0.3 kt every second").
pub const SPEED_BLEED: f64 = 0.3 * KNOT;
/// Divisor of the lead distance: depth (m) × skill × speed (m/s) / this
/// (twoteam/ai_escorts_spec_two_team.md 4.1 (A)).
pub const LEAD_DIVISOR: f64 = 3.0;
/// The offset approach: chance skill − this (4.2 (A): green 10 %, elite 90 %) ...
pub const OFFSET_CHANCE_LESS: f64 = 0.1;
/// ... the target kept this far off the bow (degrees, drawn evenly; 4.2 (A)) ...
pub const OFFSET_DEG: (f64, f64) = (9.0, 30.0);
/// ... only this far from the lead point (m; 4.2 (A)).
pub const OFFSET_BAND: (f64, f64) = (500.0, 3000.0);
/// Full speed while the lead point is farther than this (m; 4.3 (A)).
pub const FULL_SPEED_BEYOND: f64 = 2000.0;
/// Inside [`FULL_SPEED_BEYOND`] on hydrophone or sonar alone: the boat's speed plus this
/// (m/s; 4.3 (A): "plus 5 kt") ...
pub const LISTEN_MARGIN: f64 = 5.0 * KNOT;
/// ... never below this (m/s; 4.3 (A): "never below 12 kt").
pub const LISTEN_MIN: f64 = 12.0 * KNOT;
/// The lead of an attack: the first escort within this of the lead point (m) ...
pub const LEAD_RANGE: f64 = 600.0;
/// ... with the point this far ahead of it (m; 4.4 (A): 50–500 m) takes the lead; the
/// others with the point so placed stop while it holds it.
pub const LEAD_AHEAD: (f64, f64) = (50.0, 500.0);
/// The lead is given up once the leader has passed the point by this much (m; 4.4 (A)).
pub const LEAD_PASSED: f64 = 50.0;
/// "Over the boat": the lead point within this to either side and ahead or behind (m;
/// 4.5 (A)); full speed for the run across.
pub const OVER_BOX: f64 = 200.0;
/// A boat in sight and shallower than this is not depth-charged (m; 4.5 (A): "about 7 m");
/// the escort keeps steering through the lead point at full speed (no ramming run, 7.5
/// (A)).
pub const NO_CHARGE_DEPTH: f64 = 7.0;
/// Racks roll while the lead point lies within this ahead or behind her stern, measured
/// along her length, and within [`OVER_BOX`] to the side: a fixed 200 m stretch of the run
/// centred where her stern passes the point, not a span of time (m; 4.5 (A), "The size of
/// one pass") ...
pub const RACK_REACH: f64 = 100.0;
/// ... the escort makes more than this (m/s; 4.5 (A): "more than 6 kt") ...
pub const RACK_MIN_SPEED: f64 = 6.0 * KNOT;
/// No charges are dropped in water shallower than this (m; 4.5 (A): "deeper than 15 m";
/// twoteam/behaviour_spec_two_team.md 2.4 (A)).
pub const SHALLOW_WATER: f64 = 15.0;
/// Each rack's mean interval: max([`RACK_SPAN`] / (n × speed) − [`RACK_LESS`],
/// [`RACK_MIN_INTERVAL`]) s, n [`RACK_N_FRESH`] when a sensor of the ship itself detected
/// the boat within [`RACK_FRESH`], else [`RACK_N_OLD`] (4.5 (A); 15 kt: about 6 s fresh,
/// 12 s old; every rack on its own random clock).
pub const RACK_SPAN: f64 = 200.0;
/// See [`RACK_SPAN`].
pub const RACK_LESS: f64 = 0.5;
/// See [`RACK_SPAN`].
pub const RACK_MIN_INTERVAL: f64 = 2.0;
/// See [`RACK_SPAN`].
pub const RACK_N_FRESH: f64 = 4.0;
/// See [`RACK_SPAN`].
pub const RACK_N_OLD: f64 = 2.0;
/// See [`RACK_SPAN`] (s).
pub const RACK_FRESH: f64 = 60.0;
/// The K-guns fire while the lead point is within this ahead or behind (m) ...
pub const KGUN_ALONG: f64 = 50.0;
/// ... and within this to the side (m), thrown out to that side distance (4.5 (A)) ...
pub const KGUN_SIDE: f64 = 150.0;
/// ... each loaded thrower on its own random clock at this rate per m/s of own speed (per
/// s) ...
pub const KGUN_RATE: f64 = 0.04;
/// ... at most this many a second (4.5 (A)); a thrower then reloads (its data
/// `reload_time`).
pub const KGUN_MAX_RATE: f64 = 2.0;
/// The hedgehog fires with the lead point within this to the side, and its distance ahead
/// within this of the weapon's throw distance (m; 4.5 (A)).
pub const HEDGEHOG_WINDOW: f64 = 30.0;
/// While its hedgehog salvo leaves the launcher an escort holds its course and asks for this
/// minus its present speed, astern from any fair speed (m/s; twoteam/ai_escorts_spec_two_team.md
/// 4.5 (A), "The sign"; answers_round9_tactics confA1 AI 4.5 (A)), turned into a telegraph
/// setting by [`hunt_setting`] ([`hedgehog_brake`]).
pub const HEDGEHOG_BRAKE: f64 = 0.5;
/// The speed step of an escort's hunting telegraph: setting = present ÷ top + (asked −
/// present) ÷ this (m/s; 4.5 (A): "about 1.03 m/s (2 kt)").
pub const HUNT_SPEED_STEP: f64 = 1.03;
/// The pairs a hedgehog salvo leaves the launcher in (4.5 (A): twelve pairs).
pub const HEDGEHOG_PAIRS: u32 = 12;
/// Each charge is set to the contact's depth plus or minus up to this (m;
/// twoteam/ai_escorts_spec_two_team.md 4.6 (A)), kept within [`DEPTH_SETTING`]; its own
/// `depth_precision` comes on top ([`super::launch`]).
pub const DEPTH_SPREAD: f64 = 25.0;
/// Racks and K-guns set no charge shallower than the first (the surface: a boat at
/// periscope depth gets settings spread from 0 m, the charge's own precision and its 2 m
/// floor coming on top in [`super::launch`]); the second is the deepest setting of a ship set
/// up in play in 1941 or earlier (m; 100 m; later ships [`DEEP_SETTING`],
/// [`charge_depth_limit`]).
pub const DEPTH_SETTING: (f64, f64) = (0.0, 100.0);
/// The deepest setting of a ship set up in play from [`DEEP_SETTING_FROM_YEAR`] on (m;
/// twoteam/ai_escorts_spec_two_team.md 4.6 (A), settled); charges below [`super::LOST_DEPTH`]
/// never go off, so in practice they reach a boat to about 300 m.
pub const DEEP_SETTING: f64 = 500.0;
/// The year from which a ship set up in play takes [`DEEP_SETTING`] (4.6 (A)).
pub const DEEP_SETTING_FROM_YEAR: u32 = 1942;
/// An attack lasts at most this long (s; twoteam/ai_escorts_spec_two_team.md 3.8 (A):
/// one hour, one plan's cap, not the hunt's: a new plan follows while the boat is still
/// remembered, `replan`); the hunt ends the data's `Lost contact time` after the last
/// detection.
pub const ATTACK_LIMIT: f64 = 3600.0;
/// A search lasts this long (s; 3.5, 3.8 (A): 20 minutes), counted from the plan, the run to
/// the datum included (answers_round9_tactics confA1 AI 3.5 (A)); the spiral alone would last
/// 40 minutes, so this always ends it. A new plan follows while the boat is remembered
/// (3.8 (A), `replan`).
pub const SEARCH_LIMIT: f64 = 20.0 * 60.0;
/// The search: the escort runs to the datum at this speed (m/s; 3.5 (A): 15 kt) and
/// spirals at it ...
pub const SEARCH_SPEED: f64 = 15.0 * KNOT;
/// ... once within this of the datum (m; 3.5 (A)) ...
pub const SEARCH_START: f64 = 300.0;
/// ... from full rudder, easing off evenly over this (s; 3.5 (A): 40 minutes).
pub const SPIRAL_EASE: f64 = 40.0 * 60.0;
/// The escort commander's rough fix on the attacker lies this far from the victim (m;
/// twoteam/ai_escorts_spec_two_team.md 6.1, 6.3 (A): 1.5–2.5 km).
pub const FIX_DISTANCE: (f64, f64) = (1500.0, 2500.0);
/// Another group hears of a contact through its leader within this (m; 2.11 (A): 20 km).
pub const SHARE_RANGE: f64 = 20_000.0;
/// Bombs in a hedgehog salvo: [`HEDGEHOG_PAIRS`] pairs (4.5 (A); *historical* 24 as well,
/// \[HH\], `notes/history/asw.md`).
pub const HEDGEHOG_BOMBS: u32 = 2 * HEDGEHOG_PAIRS;
/// An approach that has not come over the boat after this long runs out and tries again
/// (s). *Guess* (no escort circles a datum it cannot reach).
const APPROACH_LIMIT: f64 = 600.0;
/// Night for the escorts' plans and star shells: the sky's own sunlight
/// (`sensors::daylight::night_light`) below this (0..1; twoteam/ai_escorts_spec_two_team.md
/// 3.4, 3.6 (A) "night", taken at the level 6.2 (A) names for the searchlights, about 0.21).
/// An overcast day stays day.
pub const NIGHT: f64 = 0.21;

/// Whether it is night for the escorts ([`NIGHT`]).
pub fn is_night(state: &SimState) -> bool {
    crate::sensors::daylight::night_light(state) < NIGHT
}
/// One illumination round per hunting escort on average this often, at random (s;
/// twoteam/ai_escorts_spec_two_team.md 3.7 (A): "on average every 10 minutes"), ...
const STAR_INTERVAL: f64 = 600.0;
/// ... towards the hunted contact, this far from the escort (m; 3.7 (A): 1–2.5 km).
pub const STAR_DISTANCE: (f64, f64) = (1000.0, 2500.0);
/// One a minute while the escort attacks: two shells within about 70 s. Tuned for the
/// interval itself.
const STAR_INTERVAL_ENGAGED: f64 = 60.0;

/// What an escort is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum EscortMode {
    /// Following its route or convoy station (the helmsman or the convoy steers).
    Patrol,
    /// Running to a remembered datum (a torpedoed ship's fix, a sighted torpedo, a lost
    /// contact, another unit's report) to search it (3.5 (A)); sonar pinging.
    Investigate,
    /// Attack runs on a contact held by any sensor (4 (A)); sonar pinging.
    Attack,
    /// The search's spiral at the datum (3.5 (A)); sonar pinging.
    Search,
    /// The night sweep ahead of the convoy (3.6 (A)); sonar pinging.
    Sweep,
}

/// An escort's state for tests and the HUD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EscortView {
    /// Mode.
    pub mode: EscortMode,
    /// The contact hunted.
    pub target: Option<UnitId>,
    /// Estimated contact position (or the datum searched).
    pub datum: DVec3,
    /// Remembered contact depth, if any.
    pub depth: Option<f64>,
    /// Runs over the boat started.
    pub attacks: u32,
    /// Hedgehog salvos fired.
    pub hedgehog_salvos: u32,
    /// It is over the boat (charges may roll).
    pub laying: bool,
    /// The escort that called it to the attack, or the first it called.
    pub partner: Option<UnitId>,
    /// It holds the lead of the attack (4.4 (A)).
    pub lead: bool,
    /// It has a radar.
    pub radar: bool,
    /// Crew skill (0.2 .. 1).
    pub skill: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Phase {
    Approach,
    /// Running out past the lead point (this far) before the next run.
    Opening(DVec3, f64),
}

/// A run over the boat: the lead point, the charges rolled and whether the hedgehog fired
/// on this pass. The racks and K-guns roll on their own random clocks
/// ([`run_patterns`]); a thrower's reload is [`Escort::reloads`].
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Run {
    aim: DVec3,
    dropped: u32,
    hedgehog: bool,
}

/// One row of the ASW table.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "Escort::blank")]
pub(crate) struct Escort {
    pub(crate) launchers: Vec<Launcher>,
    pub(crate) mode: EscortMode,
    pub(crate) skill: Skill,
    #[serde(skip)]
    pub(crate) radar: Option<RadarSet>,
    pub(crate) radar_tracks: Vec<super::radar::RadarTrack>,
    /// The unit's eyes (`.sns` visual link; not saved: derived from the date like the
    /// radar).
    #[serde(skip)]
    pub(crate) eye: super::data::EyeFit,
    target: Option<UnitId>,
    datum: DVec3,
    velocity: DVec3,
    depth: Option<f64>,
    fix_at: Option<Tick>,
    since: Tick,
    pub(crate) alarm: Option<DVec3>,
    /// An alarm on its way to this escort: when it arrives, and the datum.
    queued_alarm: Option<(Tick, DVec3)>,
    phase: Phase,
    run: Option<Run>,
    attacks: u32,
    sonar_range: Option<f64>,
    last_course: Option<f64>,
    last_speed: Option<f64>,
    /// The rudder last ordered while spiralling (not saved: ordered again on resuming).
    #[serde(skip)]
    last_rudder: Option<f64>,
    partner: Option<UnitId>,
    /// It holds the lead of the attack on its target (4.4 (A)).
    lead: bool,
    approach_since: Tick,
    hedgehog_ready: Tick,
    hedgehog_salvos: u32,
    stars_fired: u32,
    next_star: Tick,
    pending_salvo: Option<(DVec3, Launcher)>,
    /// When each launcher (by index) is loaded again: a K-gun reloads after each throw
    /// (its data `reload_time`, 4.5 (A)); empty or short: all loaded.
    reloads: Vec<Tick>,
    /// The ship has been damaged (8.2 (A)): it left its hunt once, when first damaged.
    damaged: bool,
    /// When the hunt's plan began (the search's 20 minutes run from it, 3.5 (A)).
    plan_since: Tick,
    /// When its last hedgehog salvo started to leave the launcher (the brake lasts the
    /// salvo's release, [`hedgehog_release`]).
    salvo_at: Option<Tick>,
    /// The night sweep's points (3.6 (A)).
    sweep: Option<SweepPlan>,
    /// The hostile boat the unit's own sensors held at the last tick (a new one is offered
    /// to its group's leader and shared, 2.11, 3.2 (A)).
    holding: Option<UnitId>,
}

impl Escort {
    pub(crate) fn new(launchers: Vec<Launcher>) -> Self {
        Self {
            launchers,
            mode: EscortMode::Patrol,
            skill: Skill::default(),
            radar: None,
            radar_tracks: Vec::new(),
            eye: super::data::EyeFit::Config,
            target: None,
            datum: DVec3::ZERO,
            velocity: DVec3::ZERO,
            depth: None,
            fix_at: None,
            since: Tick(0),
            alarm: None,
            queued_alarm: None,
            phase: Phase::Approach,
            run: None,
            attacks: 0,
            sonar_range: None,
            last_course: None,
            last_speed: None,
            last_rudder: None,
            partner: None,
            lead: false,
            approach_since: Tick(0),
            hedgehog_ready: Tick(0),
            hedgehog_salvos: 0,
            stars_fired: 0,
            next_star: Tick(0),
            pending_salvo: None,
            reloads: Vec::new(),
            damaged: false,
            plan_since: Tick(0),
            salvo_at: None,
            sweep: None,
            holding: None,
        }
    }

    pub(crate) fn view(&self) -> EscortView {
        EscortView {
            mode: self.mode,
            target: self.target,
            datum: self.datum,
            depth: self.depth,
            attacks: self.attacks,
            hedgehog_salvos: self.hedgehog_salvos,
            laying: self.run.is_some(),
            partner: self.partner,
            lead: self.lead,
            radar: self.radar.is_some(),
            skill: self.skill.0,
        }
    }

    /// The debug view's reading of the attack run (`crate::debug_view`, read only): whether
    /// the escort is running out past its lead point for the next run, and how many of its
    /// launchers are still reloading at `tick`.
    pub(crate) fn debug_run(&self, tick: Tick) -> (bool, usize) {
        let opening = matches!(self.phase, Phase::Opening(..));
        let reloading = self.reloads.iter().filter(|&&r| tick < r).count();
        (opening, reloading)
    }

    /// The hunt's plan for the inspector (`crate::inspect`, read only): when the plan began,
    /// when the target was last fixed and the sonar range it holds, if any.
    pub(crate) fn debug_plan(&self) -> (Tick, Option<Tick>, Option<f64>) {
        (self.plan_since, self.fix_at, self.sonar_range)
    }

    /// Sets the row hunting `target` at `datum` (unit tests of other modules).
    #[cfg(test)]
    pub(crate) fn force_hunt(&mut self, target: UnitId, datum: DVec3) {
        self.mode = EscortMode::Attack;
        self.target = Some(target);
        self.datum = datum;
    }

    /// Drops the salvo held back for a unit released for good ([`super::AswState::release`]).
    pub(crate) fn release(&mut self) {
        self.pending_salvo = None;
        self.queued_alarm = None;
    }

    /// The hedgehog with a salvo left.
    fn hedgehog(&self) -> Option<&Launcher> {
        self.launchers
            .iter()
            .find(|l| l.kind == LauncherKind::Hedgehog && l.ammo > 0)
    }

    fn set_mode(&mut self, mode: EscortMode, tick: Tick) {
        if self.mode != mode {
            self.mode = mode;
            self.since = tick;
            self.phase = Phase::Approach;
            self.approach_since = tick;
            self.run = None;
            self.lead = false;
            self.last_rudder = None;
            self.last_course = None;
            if mode != EscortMode::Sweep {
                self.sweep = None;
            }
        }
    }

    /// The contact's position now by the enemy's dead reckoning (2.9 (A)): from the last
    /// fix along its course, the remembered speed bleeding off at [`SPEED_BLEED`]; with
    /// the speed left (m/s).
    fn reckoned(&self, tick: Tick) -> (DVec3, f64) {
        let t = self.fix_at.map_or(0.0, |at| age(tick, at));
        reckon(self.datum, self.velocity, t)
    }
}

/// Dead reckoning of a remembered contact `t` seconds after its fix at `datum` with
/// velocity `velocity`: its speed bleeds off at [`SPEED_BLEED`] to a stop
/// (twoteam/ai_escorts_spec_two_team.md 2.9 (A)). Returns the position and the speed left.
pub(crate) fn reckon(datum: DVec3, velocity: DVec3, t: f64) -> (DVec3, f64) {
    let v0 = horizontal_hypot(velocity);
    if v0 <= 1e-9 || t <= 0.0 {
        return (flat(datum), v0);
    }
    let stop = v0 / SPEED_BLEED;
    let run = if t >= stop {
        0.5 * v0 * stop
    } else {
        v0 * t - 0.5 * SPEED_BLEED * t * t
    };
    let dir = flat(velocity) / v0;
    (flat(datum) + dir * run, (v0 - SPEED_BLEED * t).max(0.0))
}

fn flat(p: DVec3) -> DVec3 {
    DVec3::new(p.x, 0.0, p.z)
}

fn age(tick: Tick, at: Tick) -> f64 {
    tick.0.saturating_sub(at.0) as f64 * DT
}

/// True for units the escort AI runs: live AI ships of an escort type (`UnitType` 0–4,
/// *data*; twoteam/ai_escorts_spec_two_team.md 1.1 (A): only escorts hunt; a class without
/// a type, the test stand-ins, by its fit) with launchers or a sonar, still in the fight
/// ([`super::dropped_out`]).
fn is_escort(state: &SimState, i: usize) -> bool {
    let info = &state.units[i];
    let id = UnitId(i as u32);
    let escort_type = match &state.class_of(id).params {
        crate::state::ClassParams::Ship(p) => p.unit_type < 0 || (0..=4).contains(&p.unit_type),
        _ => false,
    };
    info.alive
        && !info.player
        && !info.docked
        && info.kind == UnitKind::Ship
        && escort_type
        && (!state.asw.rows[i].launchers.is_empty()
            || state.sensors.acoustic.sonar_set(id).is_some())
        && !super::dropped_out(state, id)
}

/// True if knowledge `a` is better than `b`: higher quality, or as good and newer.
fn better(a: (UnitId, Fix, u8), b: Option<(UnitId, Fix, u8)>) -> bool {
    b.is_none_or(|(_, bf, bq)| a.2 > bq || (a.2 == bq && a.1.at > bf.at))
}

/// A later contact replaces the main target only when it is at least this much nearer (m;
/// twoteam/ai_escorts_spec_two_team.md 3.2 (A)).
pub const TARGET_NEARER: f64 = 100.0;

/// The escort's own knowledge of its main target among the hostile submarines it holds:
/// (target, fix, quality 2 sonar, 1 visual or radar, 0 hydrophone with an estimated range
/// or the boat's radar heard). Per boat the best fix (higher quality, then newer); among
/// the boats (twoteam/ai_escorts_spec_two_team.md 3.2 (A); only submarines are hunted, so
/// the kinds' preference, [`crate::ai::target_preference`], ties): the one the fewest
/// other escorts already hunt, then the nearest, the present target kept unless another
/// is [`TARGET_NEARER`] nearer.
/// `hunting`: the rows whose mode is not patrol (any order).
fn best_fix(state: &SimState, id: UnitId, hunting: &[usize]) -> Option<(UnitId, Fix, u8)> {
    let from = state.bodies[id.index()].position;
    let current = state.asw.rows[id.index()].target;
    // (hunters, distance, knowledge) of the best boat so far.
    let mut best: Option<(usize, f64, (UnitId, Fix, u8))> = None;
    for t in state.live_ids() {
        let info = &state.units[t.index()];
        if t == id
            || !info.alive
            || info.kind != UnitKind::Submarine
            || !super::hostile_units(state, id, t)
        {
            continue;
        }
        let Some(k) = own_fix(state, id, t) else {
            continue;
        };
        let hunters = hunting
            .iter()
            .filter(|&&j| j != id.index() && state.asw.rows[j].target == Some(t))
            .count();
        // The present target counts as nearer by the margin.
        let d = horizontal_hypot(k.1.position - from)
            - if Some(t) == current {
                TARGET_NEARER
            } else {
                0.0
            };
        if best.is_none_or(|(bh, bd, _)| hunters < bh || (hunters == bh && d < bd)) {
            best = Some((hunters, d, k));
        }
    }
    best.map(|(_, _, k)| k)
}

/// `id`'s own best knowledge of boat `t` by its sensors (higher quality, then newer):
/// sonar 2, eyes or radar 1, hydrophone (range estimated) or the boat's radar heard 0.
fn own_fix(state: &SimState, id: UnitId, t: UnitId) -> Option<(UnitId, Fix, u8)> {
    let from = state.bodies[id.index()].position;
    let a = &state.sensors.acoustic;
    // The fixes come by falling quality and `better` never takes a lower quality over a
    // higher one, so once a quality has a fix the lower ones (pure reads and stateless
    // rolls) cannot change the result and are not looked at.
    let mut known: Option<(UnitId, Fix, u8)> = None;
    let take = |known: &mut Option<(UnitId, Fix, u8)>, f: Option<Fix>, q: u8| {
        if let Some(f) = f
            && better((t, f, q), *known)
        {
            *known = Some((t, f, q));
        }
    };
    take(&mut known, a.sonar_fix(id, t), 2);
    if known.is_some() {
        return known;
    }
    take(&mut known, state.sensors.visual_fix(id, t), 1);
    take(&mut known, super::radar::fix(state, id, t), 1);
    if known.is_some() {
        return known;
    }
    // The boat's own radar heard (`sensors::intercept`: bearing, rough range).
    take(&mut known, state.sensors.intercept.fix(id, t), 0);
    take(
        &mut known,
        a.hydrophone_fix(id, t).map(|f| {
            let d = f.position - from;
            let r = roll(
                state,
                Tick(f.at.0 / HYDRO_ESTIMATE_TICKS),
                id,
                u64::from(t.0),
            );
            let k = HYDRO_RANGE_SPREAD.0 + HYDRO_RANGE_SPREAD.1 * r;
            let est = from + DVec3::new(d.x, 0.0, d.z) * k;
            Fix {
                position: est,
                velocity: DVec3::ZERO,
                at: f.at,
            }
        }),
        0,
    );
    known
}

/// Star shells a unit's guns carry (`SS` slots; the escort AI counts what it fires).
fn star_stock(state: &SimState, id: UnitId) -> u32 {
    state
        .guns
        .mounts(id)
        .iter()
        .map(|m| {
            m.gun
                .ammo
                .iter()
                .zip(&m.ammo)
                .filter(|(slot, _)| slot.kind == crate::guns::data::AmmoKind::Star)
                .map(|(_, n)| *n)
                .sum::<u32>()
        })
        .sum()
}

/// The free escorts of `convoy` (on patrol, no alarm waiting), but `except`. Ammunition
/// is not considered: an escort with no charges left is still free and still sent
/// (twoteam/ai_escorts_spec_two_team.md 3.3 (A)).
fn free_escorts(
    state: &SimState,
    convoy: crate::convoy::ConvoyId,
    except: Option<UnitId>,
) -> Vec<UnitId> {
    state
        .convoy
        .members(convoy)
        .into_iter()
        .filter(|&u| Some(u) != except && is_escort(state, u.index()))
        .filter(|&u| {
            let r = &state.asw.rows[u.index()];
            r.mode == EscortMode::Patrol && r.queued_alarm.is_none()
        })
        .collect()
}

/// How many escorts an attack plan takes for `free` free escorts, the finder included:
/// 1 when one is free, 2 when two or three are, 3 when four or more are
/// (twoteam/ai_escorts_spec_two_team.md 3.4 (A)).
pub fn attackers_for(free: usize) -> usize {
    match free {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 3,
    }
}

/// The attack plan of the caller's group (twoteam/ai_escorts_spec_two_team.md 3.1, 3.3,
/// 3.4 (A)): a convoy escort that starts an attack brings the nearest free escorts of its
/// convoy, so that [`attackers_for`] of them attack; each shares the caller's best fix
/// (voice radio). An escort alone plans for itself. Any year.
fn call_help(state: &mut SimState, caller: UnitId, events: &mut Vec<SimEvent>) {
    let Some(convoy) = state.convoy.convoy_of(caller) else {
        return;
    };
    let from = state.bodies[caller.index()].position;
    let datum = state.asw.rows[caller.index()].datum;
    let mut free: Vec<(f64, UnitId)> = free_escorts(state, convoy, Some(caller))
        .into_iter()
        .map(|u| (horizontal_hypot(state.bodies[u.index()].position - from), u))
        .collect();
    free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.0.cmp(&b.1.0)));
    let helpers = attackers_for(free.len() + 1) - 1;
    for &(_, helper) in free.iter().take(helpers) {
        let r = &mut state.asw.rows[helper.index()];
        r.partner = Some(caller);
        r.alarm = Some(datum);
        let c = &mut state.asw.rows[caller.index()];
        if c.partner.is_none() {
            c.partner = Some(helper);
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::EscortCalled {
                escort: helper,
                by: caller,
            },
        });
    }
}

/// A sighting of a hostile submarine at `position` by another unit of side `side` (an
/// aircraft, `air`): the side's escorts on patrol within `range` of it, with no alarm
/// waiting, get it as a datum and investigate it as they do a torpedoed ship's
/// (`Investigate`). Returns how many were told.
pub(crate) fn report_sighting(
    state: &mut SimState,
    side: crate::state::Side,
    position: DVec3,
    range: f64,
) -> usize {
    let mut told = 0;
    for i in state.live_ids().map(|id| id.index()) {
        if state.units[i].side != side || !is_escort(state, i) {
            continue;
        }
        let r = &state.asw.rows[i];
        if r.mode != EscortMode::Patrol || r.alarm.is_some() {
            continue;
        }
        if horizontal_hypot(state.bodies[i].position - position) <= range {
            state.asw.rows[i].alarm = Some(flat(position));
            told += 1;
        }
    }
    told
}

/// Gives escort `id` a datum to investigate, as a report of a hostile boat there would (the
/// headless script's `alarm`). `Err` says why not: not an escort, or busy (not on patrol, or
/// an alarm already waiting).
pub fn tell_datum(state: &mut SimState, id: UnitId, datum: DVec3) -> Result<(), &'static str> {
    let i = id.index();
    if i >= state.units.len() || !is_escort(state, i) {
        return Err("not an escort");
    }
    let r = &mut state.asw.rows[i];
    if r.mode != EscortMode::Patrol || r.alarm.is_some() {
        return Err("busy with an earlier alarm or a hunt");
    }
    r.alarm = Some(flat(datum));
    Ok(())
}

/// Rolls the depth charges and fires the K-guns of the runs over the boat
/// (twoteam/ai_escorts_spec_two_team.md 4.5 (A)), and the hedgehog salvos decided this
/// tick. Racks: while the lead point is within [`RACK_REACH`] ahead or behind the stern
/// along her length and [`OVER_BOX`] to the side, and the escort makes more than
/// [`RACK_MIN_SPEED`], every rack with charges rolls one on its own random clock (a chance
/// per tick of the tick over the [`rack_interval`]: the same small chance every moment, the
/// first charge included; nothing drops at the window's start, 4.5 (A), "The size of one
/// pass"). K-guns: while the point is within [`KGUN_ALONG`] ahead or behind and
/// [`KGUN_SIDE`] to the side, every loaded thrower fires on its own random clock at
/// [`KGUN_RATE`] per m/s (at most [`KGUN_MAX_RATE`] a second), thrown to the point's side
/// distance, then reloads (its data `reload_time`). None in water shallower than
/// [`SHALLOW_WATER`]. Each charge is set to the contact's depth (the boat's real depth at
/// the last detection, else the remembered one; without one, the charge's default depth)
/// ± [`DEPTH_SPREAD`], kept within [`DEPTH_SETTING`] (4.6 (A)); its own precision comes in
/// [`super::launch`].
pub(crate) fn run_patterns(
    state: &mut SimState,
    launches: &mut Vec<(DVec3, usize)>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    for i in 0..state.units.len() {
        if let Some((aim, h)) = state.asw.rows[i].pending_salvo.take() {
            fire_hedgehog(state, UnitId(i as u32), aim, &h, events);
        }
        let Some(mut run) = state.asw.rows[i].run else {
            continue;
        };
        let id = UnitId(i as u32);
        let body = state.bodies[i];
        if !state.units[i].alive || state.asw.rows[i].mode != EscortMode::Attack {
            state.asw.rows[i].run = None;
            continue;
        }
        let shallow = state
            .seabed
            .depth_at(body.position.x, body.position.z)
            .is_some_and(|d| d < SHALLOW_WATER);
        if shallow {
            continue;
        }
        let length = state.damage.hull(id).map_or(0.0, |h| h.length);
        let fwd = body.forward();
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        let to = flat(run.aim - body.position);
        let (ahead, side) = (to.dot(fwd), to.dot(right));
        let speed = body.speed.abs();
        let stern = flat(body.position - fwd * (length / 2.0));
        // "Old" is no detection of the boat by any sensor of this ship for 60 s (4.5 (A)):
        // a partner's fix does not count.
        let target = state.asw.rows[i].target;
        let fresh = target
            .and_then(|t| own_fix(state, id, t))
            .is_some_and(|(_, f, _)| age(tick, f.at) < RACK_FRESH);
        let nl = state.asw.rows[i].launchers.len();
        let rolls: Vec<f64> = (0..nl)
            .map(|k| roll(state, tick, id, 0xD6_0000 + k as u64))
            .collect();
        launches.clear();
        let row = &mut state.asw.rows[i];
        if row.reloads.len() < nl {
            row.reloads.resize(nl, Tick(0));
        }
        let rack = |l: &Launcher| l.kind == LauncherKind::Rack && l.ammo > 0;
        let from_stern = flat(run.aim) - stern;
        let in_window =
            from_stern.dot(fwd).abs() <= RACK_REACH && from_stern.dot(right).abs() <= OVER_BOX;
        if in_window && speed > RACK_MIN_SPEED {
            let chance = DT / rack_interval(speed, fresh);
            for (k, r) in rolls.iter().enumerate() {
                if rack(&row.launchers[k]) && *r < chance {
                    row.launchers[k].ammo -= 1;
                    launches.push((stern, k));
                    run.dropped += 1;
                }
            }
        }
        if ahead.abs() <= KGUN_ALONG && side.abs() <= KGUN_SIDE {
            let chance = (KGUN_RATE * speed).min(KGUN_MAX_RATE) * DT;
            for (k, r) in rolls.iter().enumerate() {
                let l = &mut row.launchers[k];
                if l.kind == LauncherKind::Thrower
                    && l.ammo > 0
                    && tick >= row.reloads[k]
                    && *r < chance
                {
                    l.ammo -= 1;
                    row.reloads[k] = Tick(tick.0 + (l.reload / DT).round() as u64);
                    launches.push((flat(body.position + right * side), k));
                    run.dropped += 1;
                }
            }
        }
        // The run's first charges: `DepthChargesInWater` with the charges a run straight
        // across puts in on average (each rack's mean over the window at this speed,
        // [`rack_pass_mean`], plus the K-guns), at least those already dropped.
        if run.dropped > 0 && run.dropped as usize == launches.len() {
            let racks: Vec<u32> = row
                .launchers
                .iter()
                .filter(|l| rack(l))
                .map(|l| l.ammo)
                .collect();
            let throwers = row
                .launchers
                .iter()
                .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
                .count() as u32;
            let across = rack_pass_mean(speed, fresh);
            let from_racks: f64 = racks.iter().map(|&n| across.min(f64::from(n))).sum();
            events.push(SimEvent {
                tick,
                kind: SimEventKind::DepthChargesInWater {
                    escort: id,
                    count: (from_racks.round() as u32 + throwers).max(run.dropped),
                },
            });
        }
        row.run = Some(run);
        let attacks = u64::from(row.attacks);
        let depth = row.depth;
        for (n, &(pos, k)) in launches.iter().enumerate() {
            let params = state.asw.rows[i].launchers[k].charge.clone();
            let salt = (attacks * 256 + u64::from(run.dropped)) * 64 + n as u64;
            let r = roll(state, tick, id, 0xD5_0000_0000 + salt);
            let setting = depth_setting(
                depth.unwrap_or(params.default_depth),
                r,
                charge_depth_limit(state, id),
            );
            launch(state, id, pos, setting, &params, salt, events);
        }
    }
}

/// The depth a rack or K-gun sets a charge to (m) for the contact's depth `depth` and a draw
/// `r` in `[0, 1)`: ± [`DEPTH_SPREAD`], no shallower than [`DEPTH_SETTING`]'s floor and no
/// deeper than the ship's `limit` ([`charge_depth_limit`]; twoteam/ai_escorts_spec_two_team.md
/// 4.6 (A)).
pub fn depth_setting(depth: f64, r: f64, limit: f64) -> f64 {
    (depth + DEPTH_SPREAD * (2.0 * r - 1.0)).clamp(DEPTH_SETTING.0, limit.max(DEPTH_SETTING.0))
}

/// The deepest setting of a ship's charges (m), fixed when she was set up in play: [`DEPTH_SETTING`]'s
/// 100 m when the game's running date then lay in 1941 or earlier, [`DEEP_SETTING`] in 1942 or
/// later; only the year counts (twoteam/ai_escorts_spec_two_team.md 4.6 (A),
/// twoteam/behaviour_spec_two_team.md 2.4 (A), settled; no data key, the same in every set).
/// Without a mission date the scenario's date ([`super::AswState::date`]) stands in.
pub fn charge_depth_limit(state: &SimState, id: UnitId) -> f64 {
    let spawned = state.units[id.index()].spawned;
    let date = crate::weapons::running_date_at(state, spawned).unwrap_or(state.asw.date);
    if date / 10_000 >= DEEP_SETTING_FROM_YEAR {
        DEEP_SETTING
    } else {
        DEPTH_SETTING.1
    }
}

/// Each rack's mean interval (s) at own `speed` (m/s), the boat detected by the ship's own
/// sensors within [`RACK_FRESH`] or not (twoteam/ai_escorts_spec_two_team.md 4.5 (A)).
pub fn rack_interval(speed: f64, fresh: bool) -> f64 {
    let n = if fresh { RACK_N_FRESH } else { RACK_N_OLD };
    (RACK_SPAN / (n * speed.max(0.1)) - RACK_LESS).max(RACK_MIN_INTERVAL)
}

/// The mean number of charges one rack rolls over a pass straight across at `speed` (m/s):
/// the window's 2 × [`RACK_REACH`] over the mean gap in metres, `speed` × [`rack_interval`]
/// (twoteam/ai_escorts_spec_two_team.md 4.5 (A), "The size of one pass": about 4.5 for a
/// fresh contact and 2.1 for an older one at 12 m/s). The count of one pass is random about
/// it (a Poisson clock).
pub fn rack_pass_mean(speed: f64, fresh: bool) -> f64 {
    2.0 * RACK_REACH / (speed.max(0.1) * rack_interval(speed, fresh))
}

/// The escort commander's rough fix after `torpedo` struck `victim`
/// (twoteam/behaviour_spec_two_team.md 2.3 (A)): [`FIX_DISTANCE`] from the victim, on a
/// bearing between "towards the shooter" and "away from the convoy" (from the middle of
/// her convoy's other ships; without a convoy, towards the shooter; without a shooter,
/// back along the torpedo's track).
fn hit_fix(state: &SimState, torpedo: UnitId, victim: UnitId) -> DVec3 {
    let tick = state.tick;
    let at = flat(state.bodies[victim.index()].position);
    let back = state.bodies[torpedo.index()].heading + std::f64::consts::PI;
    let toward = state
        .weapons
        .run(torpedo)
        .and_then(|r| state.bodies.get(r.shooter.index()))
        .map(|b| flat(b.position) - at)
        .filter(|d| d.length() > 1.0)
        .map_or(back, bearing_of);
    let away = state.convoy.convoy_of(victim).and_then(|c| {
        let (sum, n) = state
            .live_ids()
            .filter(|&u| u != victim && state.units[u.index()].alive)
            .filter(|&u| state.convoy.convoy_of(u) == Some(c))
            .fold((DVec3::ZERO, 0usize), |(sum, n), u| {
                (sum + flat(state.bodies[u.index()].position), n + 1)
            });
        let out = at - sum / n.max(1) as f64;
        (n > 0 && out.length() > 1.0).then(|| bearing_of(out))
    });
    let away = away.unwrap_or(toward);
    let salt = 0x7F_0000 + 4 * u64::from(torpedo.0);
    let share = roll(state, tick, victim, salt);
    let bearing = toward + share * angle_diff(away, toward);
    at + heading_vector(bearing) * fix_distance(roll(state, tick, victim, salt + 1))
}

/// [`FIX_DISTANCE`] for a draw in `[0, 1)`.
fn fix_distance(r: f64) -> f64 {
    FIX_DISTANCE.0 + (FIX_DISTANCE.1 - FIX_DISTANCE.0) * r
}

/// A hedgehog salvo: [`HEDGEHOG_BOMBS`] bombs on a ring of the launcher's diameter round
/// `aim` (an ellipse in the original's pattern; a circle here).
fn fire_hedgehog(
    state: &mut SimState,
    escort: UnitId,
    aim: DVec3,
    h: &Launcher,
    events: &mut Vec<SimEvent>,
) {
    let r = 0.5 * h.spread.max(1.0);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::HedgehogFired {
            escort,
            position: aim,
            count: HEDGEHOG_BOMBS,
        },
    });
    for k in 0..HEDGEHOG_BOMBS {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(HEDGEHOG_BOMBS);
        let p = aim + heading_vector(a) * r;
        launch_contact(state, escort, p, &h.charge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_racks_roll_by_speed_and_contact_age() {
        // twoteam/ai_escorts_spec_two_team.md 4.5 (A): at 15 kt about 6 s on a fresh
        // contact, 12 s on an old one; never under 2 s.
        let v = 15.0 * KNOT;
        assert!((rack_interval(v, true) - 6.0).abs() < 0.1);
        assert!((rack_interval(v, false) - 12.5).abs() < 0.5);
        assert_eq!(rack_interval(40.0 * KNOT, true), RACK_MIN_INTERVAL);
    }

    #[test]
    fn the_hedgehog_brakes_full_astern_for_the_salvo_release_only() {
        // 4.5 (A): asked 0.5 − v, full astern from any fair speed, easing below ~0.8 m/s.
        let top = 18.0;
        assert_eq!(hedgehog_brake(8.0, top), -1.0);
        assert_eq!(hedgehog_brake(1.0, top), -1.0);
        assert!(hedgehog_brake(0.5, top) > -1.0 && hedgehog_brake(0.5, top) < 0.0);
        // About 2 s for a 250 m throw and a 40 m pattern.
        let t = hedgehog_release(250.0, 40.0);
        assert!((1.5..3.0).contains(&t), "{t}");
        assert_eq!(hedgehog_release(0.0, 40.0), 0.0);
    }

    #[test]
    fn the_plan_takes_one_two_or_three_and_reckoning_bleeds_to_a_stop() {
        // 3.4 (A): 1 free → 1, 2–3 → 2, 4+ → 3.
        let n: Vec<usize> = (1..=6).map(attackers_for).collect();
        assert_eq!(n, [1, 2, 2, 3, 3, 3]);
        // 2.9 (A): a boat lost at 6 kt stops after 20 s, 61.7 m on.
        let v = DVec3::new(6.0 * KNOT, 0.0, 0.0);
        let (p, s) = reckon(DVec3::ZERO, v, 10.0);
        assert!((s - 3.0 * KNOT).abs() < 1e-9 && p.x > 0.0);
        let (far, s) = reckon(DVec3::ZERO, v, 600.0);
        assert_eq!(s, 0.0);
        assert!((far.x - 0.5 * 6.0 * KNOT * 20.0).abs() < 1e-6, "{far}");
    }

    #[test]
    fn charge_settings_spread_from_the_surface_to_the_ships_limit() {
        // A boat at periscope depth: settings from 0 m (no 20 m floor) to 37 m.
        assert_eq!(depth_setting(12.0, 0.0, 100.0), 0.0);
        assert!((depth_setting(12.0, 0.5, 100.0) - 12.0).abs() < 1e-12);
        assert!((depth_setting(12.0, 1.0, 100.0) - 37.0).abs() < 1e-12);
        // Deep boats: 100 m at most up to 1941, 500 m from 1942.
        assert_eq!(depth_setting(200.0, 0.5, 100.0), 100.0);
        assert!((depth_setting(200.0, 0.5, DEEP_SETTING) - 200.0).abs() < 1e-12);
    }
}
