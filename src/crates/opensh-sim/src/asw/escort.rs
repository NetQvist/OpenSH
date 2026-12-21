//! The escort AI (owner: asw), after twoteam/ai_escorts_spec_two_team.md: patrol (the
//! helmsman's route or the convoy's station); an attack on a contact held by any sensor
//! (steering for the lead point, an offset approach, one escort running in while the
//! others wait, depth charges, K-guns and the hedgehog over the boat); a search of a
//! remembered datum (after a hit, a sighted torpedo or a lost contact: run there, then a
//! widening spiral); and give up. What each part does follows the escort doctrine's table
//! ([`Tactics`]: Faithful or Hard). Model, numbers and sources:
//! `documentation/simulation/escorts/README.md`, "Escorts and depth charges".

use glam::DVec3;
use opensh_core::angle::{angle_diff, bearing_of, heading_vector, horizontal_hypot};

use super::doctrine::{Lead, Pace, Releases, Skill, Tactics};
use super::{Launcher, LauncherKind, launch, launch_contact, roll};
use crate::air::RadarSet;
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};
use approach::*;
use friends::*;
pub(crate) use think::*;
mod approach;
mod friends;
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
/// The offset approach: chance skill − this (4.2 (A): green 10 %, elite 90 %) ...
pub const OFFSET_CHANCE_LESS: f64 = 0.1;
/// ... the target kept this far off the bow (degrees, drawn evenly; 4.2 (A)) ...
pub const OFFSET_DEG: (f64, f64) = (9.0, 30.0);
/// ... only this far from the lead point (m; 4.2 (A)).
pub const OFFSET_BAND: (f64, f64) = (500.0, 3000.0);
/// Full speed while the remembered contact is farther than this (m; 4.3 (A), *reference*:
/// the distance to the contact, not to the lead point). Hard escorts measure it to the lead
/// point.
pub const FULL_SPEED_BEYOND: f64 = 2000.0;
/// The least speed of an attack run (m/s; 4.3 (A): "never below 12 kt").
pub const LISTEN_MIN: f64 = 12.0 * KNOT;
/// Within [`FULL_SPEED_BEYOND`] on hydrophone or sonar alone a faithful escort closes at the
/// contact's remembered speed plus this, at least [`LISTEN_MIN`] (m/s; 4.3 (A), *reference*:
/// 5 kt; [`measured_speed`]).
pub const CLOSE_OVER: f64 = 5.0 * KNOT;
/// The faithful lead: the remembered course × depth × skill × speed ÷ this (s per m of
/// depth: about a charge's sink rate in m/s, so an elite crew leads by the sink time; 4.1
/// (A), *reference*; [`skill_lead`]).
pub const LEAD_DIVISOR: f64 = 3.0;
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
/// A point of the racks' stick the stern passed more than this ago is skipped (m; the half
/// of 4.5 (A)'s 200 m window, "The size of one pass") ...
pub const RACK_REACH: f64 = 100.0;
/// ... the escort makes more than this (m/s; 4.5 (A): "more than 6 kt") ...
pub const RACK_MIN_SPEED: f64 = 6.0 * KNOT;
/// No charges are dropped in water shallower than this (m; 4.5 (A): "deeper than 15 m";
/// twoteam/behaviour_spec_two_team.md 2.4 (A)).
pub const SHALLOW_WATER: f64 = 15.0;
/// Each rack's mean interval: max([`RACK_SPAN`] / (n × speed) − [`RACK_LESS`],
/// [`RACK_MIN_INTERVAL`]) s, n [`RACK_N_FRESH`] when a sensor of the ship itself detected
/// the boat within [`RACK_FRESH`], else [`RACK_N_OLD`] (4.5 (A); 15 kt: about 6 s fresh,
/// 12 s old): they give the charges of a rack's stick ([`rack_pass_mean`]).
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
/// A thrower fires while the aim is within this ahead or behind (Hard escorts: behind its
/// slot, [`KGUN_SPACING`]; m; 4.5 (A), *reference*) ...
pub const KGUN_ALONG: f64 = 50.0;
/// ... and within this to the side (Hard escorts: its longest throw plus this; m; 4.5 (A),
/// *reference*); it then reloads (its data `reload_time`).
pub const KGUN_SIDE: f64 = 150.0;
/// Each loaded thrower in its window fires on a random clock of this rate per m/s of own
/// speed (per s; 4.5 (A), *reference*: 0.04) ...
pub const KGUN_RATE: f64 = 0.04;
/// ... at most this often (per s; 4.5 (A), *reference*).
pub const KGUN_RATE_MAX: f64 = 2.0;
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
/// Searching under Hard escorts ([`Pace::Driven`]), the escort stops to listen for
/// [`LISTEN_STOP`] of every this many seconds and spirals on at her sonar's listening speed
/// for the rest. *Ours* (the user's rule that a
/// destroyer slows so that her hydrophone and sonar work: the hydrophone's own-speed term
/// leaves a slow boat unheard at any way on).
pub const LISTEN_CYCLE: f64 = 120.0;
/// See [`LISTEN_CYCLE`] (s).
pub const LISTEN_STOP: f64 = 30.0;
/// Running to a datum under Hard escorts, the escort goes at flank speed until it is this
/// much farther than
/// [`SEARCH_START`] from it, then at her sonar's listening speed (m). *Ours* (the user's
/// rule that destroyers are aggressive).
pub const SEARCH_SLOW: f64 = 1000.0;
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
/// Hard escorts ([`Tactics::track_reckon`]): while hunting (any mode but patrol), a contact
/// no sensor holds is dead-reckoned along its last course at its last speed for this long
/// (s), then by the spec's bleeding speed ([`reckon`]): an escort running in at flank speed is deaf, and her sonar loses a close
/// boat in its blind spot, so the run is aimed by the track taken before it, and a datum
/// with a known course is run to and searched where the boat has gone. *Ours* (the user's
/// rule that a boat does not escape a destroyer that knows where she is just by running
/// ahead; departs from twoteam/ai_escorts_spec_two_team.md 2.9 (A), whose 0.3 kt a second
/// bleed applies to every remembered contact). As long as stock's lost-contact time, so a boat
/// lost between runs is looked for where her track puts her for the whole of it.
pub const TRACK_RECKON: f64 = 900.0;
/// Margin kept beyond a charge's damage reach (its record's `MaxRadius`, *data*) between a
/// ship's own hull and her own charges when they go off (m). *Ours* (the user's rule that a
/// ship never hurts herself with her own charges).
pub const SELF_MARGIN: f64 = 5.0;
/// The thrower pattern of Hard escorts ([`Releases::Stick`]): the loaded throwers of a run
/// fire one after another as the aim comes abeam, this far apart along the track and centred on the aim (m). *Ours* (departs
/// from 4.5 (A)'s random clock over a 100 m window: the user's rule that destroyers are
/// deadly).
pub const KGUN_SPACING: f64 = 15.0;
/// The racks' stick of Hard escorts ([`Releases::Stick`]): its points lie at least this far
/// apart along the track (m), centred
/// on the aim. *Ours* (departs from 4.5 (A)'s random clocks over a 200 m window: the user's
/// rule that destroyers are deadly).
pub const RACK_SPACING: f64 = 12.0;
/// Over the boat the escort keeps steering for her aim until the point is this close ahead
/// (m), then holds her helm. *Ours* (4.5 (A) holds the helm over the whole box; a flank run
/// that held from 200 m out would pass wide of a moving boat).
pub const HOLD_INSIDE: f64 = 100.0;
/// A hydrophone bearing at least this long after an earlier datum on the boat (told or
/// held, no course known) gives her course and speed from the run between them (s) ...
/// *Ours* (the user's rule that a boat does not escape by running ahead).
pub const TRACK_GAP: f64 = 60.0;
/// ... when that speed is no more than this (m/s; *guess*: about a dived boat's best).
pub const TRACK_SPEED_MAX: f64 = 8.0 * KNOT;
/// A run in on hydrophone bearings is committed only while the track's last range-giving
/// fix is no older than this (s); after it she closes at flank to where her sonar can find
/// the boat and runs in on the sonar's fix. *Ours* (a stale track aimed runs off the boat).
pub const FIRM_TRACK_AGE: f64 = 180.0;
/// Reacquiring a lost boat under Hard escorts, the escort works in a band round her
/// reckoned position, in and
/// out between these multiples of the range at which the sonar's beam (its data
/// `MaxElevation`) just reaches her remembered depth, so the boat stays in the beam instead
/// of under it. *Ours* (the user's rule that a destroyer reacquires a boat lost after a run
/// by hydrophone and sonar).
pub const REGAIN_BAND: (f64, f64) = (1.1, 1.7);
/// ... coming to the band at flank speed while more than this outside it (m; time to slow
/// to the listening speed, *ours*) ...
pub const BAND_SLOW: f64 = 300.0;
/// ... closing on a spiral with the boat this far off her bow (inside the sonar's arc) and
/// drawing off with her this far off it (inside the hydrophone's), rad (*ours*).
pub const REGAIN_ANGLES: (f64, f64) = (
    55.0 * std::f64::consts::PI / 180.0,
    120.0 * std::f64::consts::PI / 180.0,
);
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
/// twoteam/ai_escorts_spec_two_team.md 3.7 (A): "on average every 10 minutes", in every
/// hunting mode), ...
pub const STAR_INTERVAL: f64 = 600.0;
/// ... towards the hunted contact, this far from the escort (m; 3.7 (A): 1–2.5 km).
pub const STAR_DISTANCE: (f64, f64) = (1000.0, 2500.0);
/// Under Hard escorts an attacking escort fires one this often instead (s; the default of
/// `Tunable::AswAttackStarInterval`, *guess*: two shells within about 70 s).
pub const STAR_INTERVAL_ENGAGED: f64 = 60.0;
/// No escort fires a new star shell while one burns within this of its aim point (m; 5.3
/// (A), *reference*), whatever the rule that fires it ([`flare_holds_back`]).
pub const STAR_HOLD_BACK: f64 = 1000.0;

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
    /// The contact's remembered velocity (m/s, horizontal) and when it was last fixed.
    pub velocity: DVec3,
    pub fix_at: Option<Tick>,
    /// A run in is committed, and the aim of the run over the boat if one is on.
    pub committed: bool,
    pub aim: Option<DVec3>,
    /// It has a radar.
    pub radar: bool,
    /// Crew skill (0.2 .. 1).
    pub skill: f64,
    /// It is the attack plan's listener ([`LISTENER_CHANCE`]): it holds near the contact and
    /// listens while the others attack.
    pub listener: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Phase {
    Approach,
    /// Running out past the lead point (this far) before the next run.
    Opening(DVec3, f64),
}

/// A run over the boat: the lead point, the charges rolled and whether the hedgehog fired
/// on this pass. The racks lay their stick and the K-guns throw by their slots
/// ([`run_patterns`]); a thrower's reload is [`Escort::reloads`].
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Run {
    aim: DVec3,
    dropped: u32,
    hedgehog: bool,
    /// The racks' stick ([`run_patterns`], *ours*): the next drop point, the points of the
    /// stick (0 before its first charge) and their spacing along the track (m).
    slot: u32,
    slots: u32,
    spacing: f64,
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
    /// The run in (Hard escorts): started at flank speed on a held contact, it goes on to
    /// the aim on the track dead-reckoned before it however deaf the ship is, until it has
    /// passed the aim (*ours*, the user's rule).
    committed: bool,
    /// The remembered course and speed come from a fix that gives a range (sonar, eyes,
    /// radar) or a held contact passed on, not from rough hydrophone estimates: a run may be
    /// committed on it (*ours*).
    track_firm: bool,
    /// When a fix last gave the boat's range (sonar, eyes, radar, a held contact passed on):
    /// a run on hydrophone bearings needs one no older than [`FIRM_TRACK_AGE`] (*ours*).
    firm_at: Option<Tick>,
    /// The bearing-placed position the track was last corrected from, and when
    /// ([`TRACK_GAP`]; *ours*).
    track_from: Option<(Tick, DVec3)>,
    /// Reacquiring, she is drawing off from the reckoned boat ([`REGAIN_BAND`]; *ours*).
    regain_out: bool,
    /// The attack plan's listener: she holds within [`LISTENER_HOLD`] of the contact and
    /// listens while the others attack ([`LISTENER_CHANCE`]).
    listener: bool,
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
            committed: false,
            track_firm: false,
            firm_at: None,
            track_from: None,
            regain_out: false,
            listener: false,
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
            velocity: self.velocity,
            fix_at: self.fix_at,
            committed: self.committed,
            aim: self.run.map(|r| r.aim),
            radar: self.radar.is_some(),
            skill: self.skill.0,
            listener: self.listener,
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
            self.committed = false;
            self.regain_out = false;
            self.listener = false;
            if mode != EscortMode::Sweep {
                self.sweep = None;
            }
        }
    }

    /// The contact's position now by the enemy's dead reckoning (2.9 (A)): from the last
    /// fix along its course, the remembered speed bleeding off at [`SPEED_BLEED`]; with
    /// the speed left (m/s).
    /// Hunting under Hard escorts, the contact runs on along its track first
    /// ([`reckon_track`], [`Tactics::track_reckon`]).
    fn reckoned(&self, tick: Tick, tactics: &Tactics) -> (DVec3, f64) {
        self.reckoned_after(tick, 0.0, tactics)
    }

    /// [`Self::reckoned`] `later` seconds after `tick`.
    fn reckoned_after(&self, tick: Tick, later: f64, tactics: &Tactics) -> (DVec3, f64) {
        let t = self.fix_at.map_or(0.0, |at| age(tick, at)) + later.max(0.0);
        if self.mode != EscortMode::Patrol {
            reckon_track(self.datum, self.velocity, t, tactics.track_reckon)
        } else {
            reckon(self.datum, self.velocity, t)
        }
    }
}

/// Dead reckoning of a hunted contact `t` seconds after its fix: straight on at its
/// course and speed for `straight` seconds (Hard escorts: [`TRACK_RECKON`], *ours*), then
/// bleeding off as [`reckon`]. Returns the position and the speed.
pub(crate) fn reckon_track(datum: DVec3, velocity: DVec3, t: f64, straight: f64) -> (DVec3, f64) {
    let t = t.max(0.0);
    let straight = straight.max(0.0);
    if t <= straight {
        return (flat(datum) + flat(velocity) * t, horizontal_hypot(velocity));
    }
    reckon(
        flat(datum) + flat(velocity) * straight,
        velocity,
        t - straight,
    )
}

/// How far a charge's blast can hurt a hull (m): its damage record's `MaxRadius` (*data*)
/// plus [`SELF_MARGIN`].
pub fn blast_reach(charge: &super::DepthChargeParams) -> f64 {
    charge.damage.max_radius.max(0.0) + SELF_MARGIN
}

/// The shallowest setting (m) at which a charge put in the water `lateral` m to the side of
/// a ship's centre line and `behind` m ahead of her stern (0: off the stern; half her length:
/// thrown abeam of her middle) cannot reach her own hull (`hull`: length, beam, draught)
/// when it goes off, the ship running straight on at `speed` m/s: the setting less the
/// charge's `depth_precision` (its shallowest burst, never above 2 m) sinks at its
/// `fall_speed` while she runs on, and the burst must lie farther than [`blast_reach`] from
/// her hull box (all *data* but the margin). *Ours* (the user's rule; the spec's 0 m floor,
/// 4.6 (A), let a ship sink herself).
pub fn self_safe_setting(
    charge: &super::DepthChargeParams,
    speed: f64,
    lateral: f64,
    behind: f64,
    hull: &crate::damage::HullProfile,
) -> f64 {
    let mut setting = 0.0;
    while setting < super::LOST_DEPTH {
        let burst = (setting - charge.depth_precision).max(2.0);
        if burst_clear(charge, speed, lateral, behind, hull, burst) {
            return setting;
        }
        setting += 0.5;
    }
    setting
}

/// Whether a charge put in the water as for [`self_safe_setting`] and going off at `burst`
/// m lies farther than [`blast_reach`] from the ship's own hull then.
fn burst_clear(
    charge: &super::DepthChargeParams,
    speed: f64,
    lateral: f64,
    behind: f64,
    hull: &crate::damage::HullProfile,
    burst: f64,
) -> bool {
    let fall = charge.fall_speed.max(0.1);
    let side = (lateral.abs() - hull.beam / 2.0).max(0.0);
    let along = (speed.max(0.0) * burst / fall - behind).max(0.0);
    let below = (burst - hull.draft).max(0.0);
    (side * side + along * along + below * below).sqrt() > blast_reach(charge)
}

/// Whether a charge put in the water as for [`self_safe_setting`] and set to `setting` m
/// could strike the hunted boat, `contact` m deep at the last detection, above where it is
/// clear of the ship's own hull: it goes off at once on her hull (`tick::on_hull`), whose
/// top lies [`super::tick::BOAT_HULL_TOP`] above her depth, whatever its setting. A charge
/// whose deepest burst (the setting plus its `depth_precision`) lies above her top goes off
/// at its setting first; no contact depth known, no such strike reckoned. *Ours* (the ship
/// never hurts herself).
pub fn strike_clear(
    charge: &super::DepthChargeParams,
    speed: f64,
    lateral: f64,
    behind: f64,
    hull: &crate::damage::HullProfile,
    setting: f64,
    contact: Option<f64>,
) -> bool {
    let Some(depth) = contact else {
        return true;
    };
    let top = (depth - super::tick::BOAT_HULL_TOP).max(2.0);
    let deepest = (setting + charge.depth_precision).max(2.0);
    top >= deepest || burst_clear(charge, speed, lateral, behind, hull, top)
}

/// The throw (m) of thrower `l` for a charge wanted `want` m to the side: of its data
/// `ranges`, those whose charge lands clear of the ship's own hull (beam `beam`) by
/// [`blast_reach`] whatever its depth, the one nearest `want`; with none clear, its
/// longest (its settings are then kept deep, [`self_safe_setting`]). *Ours* (4.5 (A) throws
/// to the point's side distance, any distance, so a point dead ahead put the charge under
/// the ship's own keel).
pub fn kgun_throw(l: &Launcher, want: f64, beam: f64) -> f64 {
    let reach = blast_reach(&l.charge);
    let safe = l
        .ranges
        .iter()
        .copied()
        .filter(|r| r - beam / 2.0 > reach)
        .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()));
    safe.unwrap_or_else(|| l.ranges.iter().copied().fold(0.0, f64::max))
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

/// The free escorts of `convoy` (on patrol, no alarm waiting, not damaged:
/// `DamageState::ship_damaged`, 8.2 (A)), but `except`. Ammunition is not considered: an
/// escort with no charges left is still free and still sent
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
        .filter(|&u| !state.damage.ship_damaged(u))
        .collect()
}

/// [`free_escorts`] and the undamaged escorts of `convoy` only searching a remembered datum
/// (`Investigate`, `Search`): a held boat is better than a datum (*ours*, the user's rule
/// that destroyers are aggressive).
pub(super) fn attack_free(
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
            (r.mode == EscortMode::Patrol && r.queued_alarm.is_none())
                || matches!(r.mode, EscortMode::Investigate | EscortMode::Search)
        })
        .filter(|&u| !state.damage.ship_damaged(u))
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
/// (voice radio). An escort alone plans for itself. Any year. The helpers join the attack at
/// once on the caller's knowledge of the boat, and escorts only searching a datum count as
/// free ([`attack_free`]; *ours*: the spec sends them to search the caller's datum, which
/// left them creeping about at the search speed while the caller ran in). With two or more
/// attackers the plan may make its last helper the listener ([`pick_listener`]).
fn call_help(state: &mut SimState, caller: UnitId, events: &mut Vec<SimEvent>) {
    let Some(convoy) = state.convoy.convoy_of(caller) else {
        return;
    };
    let from = state.bodies[caller.index()].position;
    let tick = state.tick;
    let c = &state.asw.rows[caller.index()];
    let (target, datum, velocity, firm_track, fix_at, depth, firm_at) = (
        c.target,
        c.datum,
        c.velocity,
        c.track_firm,
        c.fix_at,
        c.depth,
        c.firm_at,
    );
    let mut free: Vec<(f64, UnitId)> = attack_free(state, convoy, Some(caller))
        .into_iter()
        .map(|u| (horizontal_hypot(state.bodies[u.index()].position - from), u))
        .collect();
    free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.0.cmp(&b.1.0)));
    let helpers = attackers_for(free.len() + 1) - 1;
    let attackers: Vec<UnitId> = std::iter::once(caller)
        .chain(free.iter().take(helpers).map(|&(_, u)| u))
        .collect();
    let listener = pick_listener(state, &attackers, target);
    for &(_, helper) in free.iter().take(helpers) {
        let r = &mut state.asw.rows[helper.index()];
        r.partner = Some(caller);
        r.set_mode(EscortMode::Attack, tick);
        r.plan_since = tick;
        r.target = target;
        r.datum = datum;
        r.velocity = velocity;
        r.track_firm = firm_track;
        r.firm_at = firm_at;
        r.track_from = None;
        r.fix_at = fix_at.or(Some(tick));
        r.depth = depth;
        r.alarm = None;
        r.queued_alarm = None;
        r.listener = Some(helper) == listener;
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

/// Drops the depth charges and fires the K-guns of the runs over the boat
/// (twoteam/ai_escorts_spec_two_team.md 4.5 (A)), and the hedgehog salvos decided this tick,
/// as the doctrine's table releases them ([`Tactics::releases`]). Faithful
/// ([`Releases::Clocks`]): above [`RACK_MIN_SPEED`] each rack fires on its own random clock
/// ([`rack_fires`]) while the aim lies within [`RACK_REACH`] of the stern along the hull and
/// [`OVER_BOX`] to the side; each loaded K-gun on its own clock ([`kgun_fires`]) while the aim
/// lies within [`KGUN_ALONG`] ahead or behind and [`KGUN_SIDE`] to the side, thrown to the
/// side the aim is on ([`kgun_throw`]). Hard ([`Releases::Stick`], *ours*): the racks lay a
/// stick centred on the aim ([`RACK_SPACING`]) and the K-guns fire one after another as the
/// aim comes abeam ([`KGUN_SPACING`]). K-guns then reload (their data `reload_time`). None in
/// water shallower than [`SHALLOW_WATER`]. Each charge is set to the contact's depth (the
/// boat's real depth at the last detection, else the remembered one; without one, the
/// charge's default depth) ± [`DEPTH_SPREAD`], kept within [`DEPTH_SETTING`] (4.6 (A)) and
/// no shallower than the ship's own safe setting ([`self_safe_setting`]); its own precision
/// comes in [`super::launch`]. No charge goes in the water while a ship of her own side could
/// be within its reach when it goes off ([`friend_in_reach`]). With the data set's
/// out-of-charges rule every rack and K-gun fire call goes to its count ([`fire_calls`]): an
/// empty launcher calls when a loaded one in its place would fire by the clocks above.
pub(crate) fn run_patterns(
    state: &mut SimState,
    launches: &mut Vec<(DVec3, usize, f64, f64)>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let tactics = Tactics::in_force(state);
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
        let hull = state.damage.hull(id).unwrap_or(crate::damage::HullProfile {
            length: 0.0,
            beam: 0.0,
            draft: 0.0,
            height: 0.0,
            displacement: 0.0,
        });
        // No charge that could reach a ship of her own side when it goes off: she holds her
        // releases this tick (*ours*, [`friend_in_reach`]).
        if friend_in_reach(state, id, body.speed.abs(), &hull) {
            continue;
        }
        let length = hull.length;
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
        // Each launcher's draw of its random clock this tick (faithful releases).
        let draws: Vec<f64> = match tactics.releases {
            Releases::Clocks => (0..nl)
                .map(|k| roll(state, tick, id, 0xD6_0000 + k as u64))
                .collect(),
            Releases::Stick => Vec::new(),
        };
        // The empty launchers' clocks, for the fire calls that find no charge (only with the
        // data set's out-of-charges rule; the same draws as a loaded launcher's).
        let empty_draws: Vec<(usize, f64)> = if state.tuning.sensor_factors.out_of_charges.is_some()
        {
            (0..nl)
                .filter(|&k| state.asw.rows[i].launchers[k].ammo == 0)
                .map(|k| {
                    let r = draws
                        .get(k)
                        .copied()
                        .unwrap_or_else(|| roll(state, tick, id, 0xD6_0000 + k as u64));
                    (k, r)
                })
                .collect()
        } else {
            Vec::new()
        };
        launches.clear();
        let row = &mut state.asw.rows[i];
        if row.reloads.len() < nl {
            row.reloads.resize(nl, Tick(0));
        }
        let rack = |l: &Launcher| l.kind == LauncherKind::Rack && l.ammo > 0;
        let racks_on = row.launchers.iter().any(rack);
        let from_stern = flat(run.aim) - stern;
        let along = from_stern.dot(fwd);
        // The pass's planned charges: as many a rack as the clocks drop on average
        // ([`rack_pass_mean`]); Hard escorts lay exactly these as their stick.
        let racks: Vec<usize> = (0..nl).filter(|&k| rack(&row.launchers[k])).collect();
        let each = rack_pass_mean(speed, fresh).round().max(1.0) as u32;
        let planned = if run.slots > 0 {
            run.slots
        } else {
            racks.iter().map(|&k| each.min(row.launchers[k].ammo)).sum()
        };
        let beside = from_stern.dot(right).abs() <= OVER_BOX;
        // The fire calls of the empty launchers this tick: each in its window, its clock due
        // (both doctrines; a K-gun reloaded).
        let mut calls: Vec<(usize, bool)> = empty_draws
            .iter()
            .filter(|&&(k, r)| match row.launchers[k].kind {
                LauncherKind::Rack => {
                    along.abs() <= RACK_REACH
                        && beside
                        && speed > RACK_MIN_SPEED
                        && rack_fires(speed, fresh, r)
                }
                LauncherKind::Thrower => {
                    ahead.abs() <= KGUN_ALONG
                        && side.abs() <= KGUN_SIDE
                        && tick >= row.reloads[k]
                        && kgun_fires(speed, r)
                }
                LauncherKind::Hedgehog => false,
            })
            .map(|&(k, _)| (k, false))
            .collect();
        match tactics.releases {
            Releases::Clocks => {
                // The racks: the aim within [`RACK_REACH`] of the stern along the hull and
                // [`OVER_BOX`] to the side, above [`RACK_MIN_SPEED`].
                if along.abs() <= RACK_REACH && beside && speed > RACK_MIN_SPEED {
                    for &k in &racks {
                        if row.launchers[k].ammo > 0 && rack_fires(speed, fresh, draws[k]) {
                            row.launchers[k].ammo -= 1;
                            // Off the stern: no lateral offset, nothing behind.
                            launches.push((stern, k, 0.0, 0.0));
                            run.dropped += 1;
                        }
                    }
                }
                // The throwers: the aim within [`KGUN_ALONG`] ahead or behind and
                // [`KGUN_SIDE`] to the side; each loaded one on its own clock, thrown to the
                // data range nearest the aim's side distance that lands clear of the ship.
                if ahead.abs() <= KGUN_ALONG && side.abs() <= KGUN_SIDE {
                    let sign = if side < 0.0 { -1.0 } else { 1.0 };
                    for (k, &draw) in draws.iter().enumerate() {
                        let l = &row.launchers[k];
                        if l.kind != LauncherKind::Thrower
                            || l.ammo == 0
                            || tick < row.reloads[k]
                            || !kgun_fires(speed, draw)
                        {
                            continue;
                        }
                        let l = &mut row.launchers[k];
                        let throw = kgun_throw(l, side.abs(), hull.beam);
                        l.ammo -= 1;
                        row.reloads[k] = Tick(tick.0 + (l.reload / DT).round() as u64);
                        launches.push((
                            flat(body.position + right * sign * throw),
                            k,
                            throw,
                            length / 2.0,
                        ));
                        run.dropped += 1;
                    }
                }
            }
            Releases::Stick => {
                // The racks (*ours*, in place of 4.5 (A)'s random clocks over the 200 m window):
                // the planned charges fall as a stick centred on the aim, the racks taking turns,
                // the points [`RACK_SPACING`] apart or as far as each rack's
                // [`RACK_MIN_INTERVAL`] at this speed allows.
                if run.slots == 0 && !racks.is_empty() && speed > RACK_MIN_SPEED {
                    let slots = planned;
                    let spacing = RACK_SPACING.max(speed * RACK_MIN_INTERVAL / racks.len() as f64);
                    if along <= f64::from(slots.saturating_sub(1)) / 2.0 * spacing {
                        (run.slots, run.spacing) = (slots, spacing);
                    }
                }
                while run.slot < run.slots && !racks.is_empty() {
                    let off = (f64::from(run.slot) - f64::from(run.slots - 1) / 2.0) * run.spacing;
                    if along > -off {
                        break;
                    }
                    let k = racks[run.slot as usize % racks.len()];
                    run.slot += 1;
                    if beside && along >= -off - RACK_REACH && row.launchers[k].ammo > 0 {
                        row.launchers[k].ammo -= 1;
                        // Off the stern: no lateral offset, nothing behind.
                        launches.push((stern, k, 0.0, 0.0));
                        run.dropped += 1;
                    }
                }
                // The throwers (*ours*, [`KGUN_SPACING`], [`kgun_throw`]): the loaded ones fire one
                // after another as the aim comes abeam, centred on it; each throws to the data range
                // nearest the aim's side distance that lands clear of the ship (with racks on the
                // track, its shortest clear range to alternate sides).
                let throwers: Vec<usize> = (0..nl)
                    .filter(|&k| {
                        row.launchers[k].kind == LauncherKind::Thrower && row.launchers[k].ammo > 0
                    })
                    .collect();
                let reach = throwers
                    .iter()
                    .map(|&k| row.launchers[k].ranges.iter().copied().fold(0.0, f64::max))
                    .fold(0.0, f64::max);
                if side.abs() <= reach + KGUN_SIDE.min(OVER_BOX) {
                    let n = throwers.len() as f64;
                    for (j, &k) in throwers.iter().enumerate() {
                        let slot = (j as f64 - (n - 1.0) / 2.0) * KGUN_SPACING;
                        if tick < row.reloads[k] || ahead > slot || ahead < slot - KGUN_ALONG {
                            continue;
                        }
                        let l = &mut row.launchers[k];
                        let (want, sign) = if racks_on {
                            (0.0, if j % 2 == 0 { 1.0 } else { -1.0 })
                        } else {
                            (side.abs(), if side < 0.0 { -1.0 } else { 1.0 })
                        };
                        let throw = kgun_throw(l, want, hull.beam);
                        l.ammo -= 1;
                        row.reloads[k] = Tick(tick.0 + (l.reload / DT).round() as u64);
                        launches.push((
                            flat(body.position + right * sign * throw),
                            k,
                            throw,
                            length / 2.0,
                        ));
                        run.dropped += 1;
                    }
                }
            }
        }
        let attacks = u64::from(row.attacks);
        let depth = row.depth;
        let salted = run.dropped;
        // The settings first: a charge that could strike the boat's hull within reach of her
        // own stays aboard and counts as not dropped (*ours*, [`strike_clear`]).
        let mut fired = Vec::with_capacity(launches.len());
        for (n, &(pos, k, lateral, behind)) in launches.iter().enumerate() {
            let params = state.asw.rows[i].launchers[k].charge.clone();
            let salt = (attacks * 256 + u64::from(salted)) * 64 + n as u64;
            let r = roll(state, tick, id, 0xD5_0000_0000 + salt);
            let setting = depth_setting(
                depth.unwrap_or(params.default_depth),
                r,
                self_safe_setting(&params, speed, lateral, behind, &hull),
                charge_depth_limit(state, id),
            );
            if strike_clear(&params, speed, lateral, behind, &hull, setting, depth) {
                fired.push((pos, setting, params, salt));
                calls.push((k, true));
            } else {
                state.asw.rows[i].launchers[k].ammo += 1;
                run.dropped -= 1;
            }
        }
        let row = &mut state.asw.rows[i];
        // The run's first charges in the water: `DepthChargesInWater` with the charges of the
        // pass (the racks' stick plus the K-guns), at least those already dropped.
        if run.dropped > 0 && run.dropped as usize == fired.len() {
            let throwers = row
                .launchers
                .iter()
                .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
                .count() as u32;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::DepthChargesInWater {
                    escort: id,
                    count: (planned + throwers).max(run.dropped),
                },
            });
        }
        row.run = Some(run);
        for (pos, setting, params, salt) in fired {
            launch(state, id, pos, setting, &params, salt, events);
        }
        fire_calls(state, &mut calls, events);
    }
}

/// One escort's rack and K-gun fire calls of this tick (`calls`: launcher index, whether it
/// released a charge), in launcher order, to the enemy impairment's out-of-charges count
/// (`sensors::impairment::ImpairmentState::fire_call`; only with the data set's rule): an
/// empty call adds one, a release sets it back to 0. When the blinding starts and the
/// data's message id is not 0, [`SimEventKind::EscortsOutOfCharges`].
fn fire_calls(state: &mut SimState, calls: &mut [(usize, bool)], events: &mut Vec<SimEvent>) {
    let Some(rule) = state.tuning.sensor_factors.out_of_charges else {
        return;
    };
    calls.sort_by_key(|&(k, _)| k);
    let tick = state.tick;
    for &(_, released) in calls.iter() {
        if state
            .sensors
            .acoustic
            .impairment
            .fire_call(released, &rule, tick)
            && rule.message != 0
        {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::EscortsOutOfCharges {
                    message: rule.message,
                },
            });
        }
    }
}

/// The depth a rack or K-gun sets a charge to (m) for the contact's depth `depth` and a draw
/// `r` in `[0, 1)`: ± [`DEPTH_SPREAD`], no shallower than [`DEPTH_SETTING`]'s floor and the
/// ship's own safe setting `floor` ([`self_safe_setting`], *ours*) and no deeper than the
/// ship's `limit` ([`charge_depth_limit`]; twoteam/ai_escorts_spec_two_team.md 4.6 (A)). A
/// floor deeper than the limit wins: a ship never sets a charge that can reach her.
pub fn depth_setting(depth: f64, r: f64, floor: f64, limit: f64) -> f64 {
    let floor = floor.max(DEPTH_SETTING.0);
    (depth + DEPTH_SPREAD * (2.0 * r - 1.0)).clamp(floor, limit.max(floor))
}

/// The deepest setting of a ship's charges (m), fixed when she was set up in play: [`DEPTH_SETTING`]'s
/// 100 m when the game's running date then lay in 1941 or earlier, [`DEEP_SETTING`] in 1942 or
/// later; only the year counts (twoteam/ai_escorts_spec_two_team.md 4.6 (A),
/// twoteam/behaviour_spec_two_team.md 2.4 (A), settled; no data key, the same in every set).
/// Without a mission date the scenario's date ([`super::AswState::date`]) stands in.
pub fn charge_depth_limit(state: &SimState, id: UnitId) -> f64 {
    let spawned = state.units[id.index()].spawned;
    let date = crate::weapons::running_date_at(state, spawned).unwrap_or(state.asw.date);
    depth_limit_for_year(date / 10_000)
}

/// The deepest setting (m) of a ship set up in play in `year`: [`DEPTH_SETTING`]'s 100 m in
/// 1941 or earlier, [`DEEP_SETTING`] from [`DEEP_SETTING_FROM_YEAR`] (4.6 (A)).
pub fn depth_limit_for_year(year: u32) -> f64 {
    if year >= DEEP_SETTING_FROM_YEAR {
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

/// Whether a rack whose clock runs fires in this tick, for a draw `r` in `[0, 1)`: its
/// random clock (exponential, mean gap [`rack_interval`] at own `speed`, `fresh` or not)
/// gives a release within one tick with the chance 1 − e^(−[`DT`] ÷ mean)
/// (twoteam/ai_escorts_spec_two_team.md 4.5 (A), *reference*).
pub fn rack_fires(speed: f64, fresh: bool, r: f64) -> bool {
    r < 1.0 - (-DT / rack_interval(speed, fresh)).exp()
}

/// A loaded K-gun's rate of release in its window (per s): [`KGUN_RATE`] × own `speed`
/// (m/s), at most [`KGUN_RATE_MAX`] (4.5 (A), *reference*).
pub fn kgun_rate(speed: f64) -> f64 {
    (KGUN_RATE * speed.max(0.0)).min(KGUN_RATE_MAX)
}

/// Whether a loaded K-gun in its window fires in this tick, for a draw `r` in `[0, 1)`: its
/// exponential clock at [`kgun_rate`] gives a release within one tick with the chance
/// 1 − e^(−rate × [`DT`]).
pub fn kgun_fires(speed: f64, r: f64) -> bool {
    r < 1.0 - (-kgun_rate(speed) * DT).exp()
}

/// The faithful aim ([`Lead::Skill`]; 4.1 (A), *reference*): the remembered `contact` plus
/// its remembered course (the direction of `velocity`) × `skill` × its remembered `speed`
/// (m/s) × its remembered `depth` (m, none above the surface) ÷ [`LEAD_DIVISOR`]: an elite
/// crew leads by about the charges' sink time, a green one aims almost at the boat, a
/// surfaced boat gets no lead. No random aim error.
pub fn skill_lead(contact: DVec3, velocity: DVec3, speed: f64, depth: f64, skill: f64) -> DVec3 {
    let dir = flat(velocity).normalize_or_zero();
    flat(contact) + dir * (skill.max(0.0) * speed.max(0.0) * depth.max(0.0) / LEAD_DIVISOR)
}

/// The faithful attack speed ([`Pace::Measured`]; 4.3 (A), *reference*) of a ship whose top
/// speed is `top` (m/s): full while eyes or radar hold the contact, while it lies farther
/// than [`FULL_SPEED_BEYOND`] (`distance`: to the remembered contact) or while the aim is
/// over the boat (`over`); else the contact's remembered `boat_speed` + [`CLOSE_OVER`], at
/// least [`LISTEN_MIN`]. A waiting escort stops (the caller's rule).
pub fn measured_speed(
    top: f64,
    boat_speed: f64,
    distance: f64,
    eyes_or_radar: bool,
    over: bool,
) -> f64 {
    if eyes_or_radar || over || distance > FULL_SPEED_BEYOND {
        top
    } else {
        (boat_speed.max(0.0) + CLOSE_OVER).max(LISTEN_MIN).min(top)
    }
}

/// Whether a star shell aimed at `at` is held back at `tick`: a shell burning
/// (`flares`), or one fired this tick (`pending`), lies within [`STAR_HOLD_BACK`] of it
/// (5.3 (A), *reference*; the same for every rule that fires one).
pub fn flare_holds_back(
    flares: &[super::Flare],
    pending: impl IntoIterator<Item = DVec3>,
    at: DVec3,
    tick: Tick,
) -> bool {
    flares
        .iter()
        .filter(|f| f.until > tick)
        .map(|f| f.position)
        .chain(pending)
        .any(|p| horizontal_hypot(p - at) <= STAR_HOLD_BACK)
}

/// The mean number of charges one rack rolls over a pass straight across at `speed` (m/s):
/// the window's 2 × [`RACK_REACH`] over the mean gap in metres, `speed` × [`rack_interval`]
/// (twoteam/ai_escorts_spec_two_team.md 4.5 (A), "The size of one pass": about 4.5 for a
/// fresh contact and 2.1 for an older one at 12 m/s). The count of one pass is random about
/// it (a Poisson clock).
pub fn rack_pass_mean(speed: f64, fresh: bool) -> f64 {
    2.0 * RACK_REACH / (speed.max(0.1) * rack_interval(speed, fresh))
}

/// The escort commander's rough fix after `torpedo` struck `victim` ([`alarm_fix`]): from
/// the victim's own heading towards the shooter (without a shooter, back along the
/// torpedo's track); no convoy term (twoteam/behaviour_spec_two_team.md 2.3 (A), with the
/// bearing *reference*).
fn hit_fix(state: &SimState, torpedo: UnitId, victim: UnitId) -> DVec3 {
    let tick = state.tick;
    let body = &state.bodies[victim.index()];
    let at = flat(body.position);
    let back = state.bodies[torpedo.index()].heading + std::f64::consts::PI;
    let toward = state
        .weapons
        .run(torpedo)
        .and_then(|r| state.bodies.get(r.shooter.index()))
        .map(|b| flat(b.position) - at)
        .filter(|d| d.length() > 1.0)
        .map_or(back, bearing_of);
    let salt = 0x7F_0000 + 4 * u64::from(torpedo.0);
    alarm_fix(
        at,
        body.heading,
        toward,
        (
            roll(state, tick, victim, salt),
            roll(state, tick, victim, salt + 1),
        ),
    )
}

/// The torpedo alarm's datum for a victim at `at` heading `heading` (rad) with its attacker
/// on bearing `toward`, for two draws in `[0, 1)`: [`FIX_DISTANCE`] out (the second draw,
/// evenly), on a bearing drawn evenly between her own heading and the attacker's bearing
/// the shorter way round (the first; *reference*).
pub fn alarm_fix(at: DVec3, heading: f64, toward: f64, (share, r): (f64, f64)) -> DVec3 {
    let bearing = heading + share.clamp(0.0, 1.0) * angle_diff(toward, heading);
    flat(at) + heading_vector(bearing) * fix_distance(r)
}

/// [`FIX_DISTANCE`] for a draw in `[0, 1)`.
fn fix_distance(r: f64) -> f64 {
    FIX_DISTANCE.0 + (FIX_DISTANCE.1 - FIX_DISTANCE.0) * r
}

/// A hedgehog salvo: [`HEDGEHOG_BOMBS`] bombs on a ring of the launcher's diameter round
/// `aim` (a circle here; the *reference* pattern is an ellipse).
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
    fn empty_fire_calls_count_in_launcher_order_and_a_message_marks_the_blinding() {
        let rule = |message| crate::sensors::impairment::OutOfCharges {
            attempts: 3,
            hours: 2.0,
            message,
        };
        let mut state = SimState::new(1);
        let mut events = Vec::new();
        // Without the data's rule nothing is counted.
        fire_calls(
            &mut state,
            &mut [(0, false), (1, false), (2, false)],
            &mut events,
        );
        assert_eq!(state.sensors.acoustic.impairment.empty_calls(), 0);
        // In launcher order: launcher 0's release comes before 1's and 2's empty calls.
        state.tuning.sensor_factors.out_of_charges = Some(rule(0));
        fire_calls(
            &mut state,
            &mut [(2, false), (0, true), (1, false)],
            &mut events,
        );
        assert_eq!(state.sensors.acoustic.impairment.empty_calls(), 2);
        // The third empty call blinds the escorts; message id 0: no event.
        fire_calls(&mut state, &mut [(4, false)], &mut events);
        assert!(state.sensors.acoustic.impairment.blind(state.tick));
        assert!(events.is_empty());
        // Another mod's id: the event as the blinding starts.
        let mut state = SimState::new(1);
        state.tuning.sensor_factors.out_of_charges = Some(rule(4321));
        fire_calls(
            &mut state,
            &mut [(0, false), (1, false), (2, false)],
            &mut events,
        );
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].kind,
            SimEventKind::EscortsOutOfCharges { message: 4321 }
        );
    }

    /// An escort over the boat with every rack and K-gun empty makes fire calls in her run
    /// under either doctrine: at the rule's attempts the escorts are blinded, with the
    /// message's event once; no charge goes in the water.
    #[test]
    fn an_empty_escort_over_the_boat_calls_until_the_escorts_are_blinded() {
        use crate::fidelity::EscortDoctrine;
        use crate::state::{Body, Side};
        for doctrine in [EscortDoctrine::Faithful, EscortDoctrine::Hard] {
            let mut state = SimState::new(5);
            state.fidelity.escorts = doctrine;
            state.tuning.sensor_factors.out_of_charges =
                Some(crate::sensors::impairment::OutOfCharges {
                    attempts: 5,
                    hours: 1.0,
                    message: 7,
                });
            let c = state.add_class(crate::asw::stand_in_escort_class());
            let id = state.spawn(
                "escort",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    speed: 15.0 * KNOT,
                    ..Body::default()
                },
            );
            let length = state.damage.hull(id).expect("hull").length;
            let body = state.bodies[id.index()];
            let row = &mut state.asw.rows[id.index()];
            assert!(
                row.launchers
                    .iter()
                    .any(|l| matches!(l.kind, LauncherKind::Rack | LauncherKind::Thrower))
            );
            for l in &mut row.launchers {
                l.ammo = 0;
            }
            row.mode = EscortMode::Attack;
            row.run = Some(Run {
                // Right over her stern: the racks' and the K-guns' windows both hold it.
                aim: body.position - body.forward() * (length / 2.0),
                ..Run::default()
            });
            let (mut launches, mut events) = (Vec::new(), Vec::new());
            for _ in 0..60 * 20 {
                run_patterns(&mut state, &mut launches, &mut events);
                if state.sensors.acoustic.impairment.blind(state.tick) {
                    break;
                }
                state.tick = Tick(state.tick.0 + 1);
            }
            assert!(
                state.sensors.acoustic.impairment.blind(state.tick),
                "{doctrine:?}: blinded within a minute over the boat"
            );
            let kinds: Vec<_> = events.iter().map(|e| &e.kind).collect();
            assert_eq!(
                kinds,
                [&SimEventKind::EscortsOutOfCharges { message: 7 }],
                "{doctrine:?}"
            );
        }
    }

    #[test]
    fn own_charges_are_set_and_thrown_clear_of_the_ship() {
        let charge = crate::asw::DepthChargeParams::default();
        let hull = crate::damage::HullProfile {
            length: 100.0,
            beam: 10.0,
            draft: 4.0,
            height: 20.0,
            displacement: 1500.0,
        };
        // Off the stern at 30 kn the stock charge (3 m/s, ±5 m, 40 m reach) must be set
        // about 13 m deep; slower, deeper; stopped, below her keel by the reach.
        let fast = self_safe_setting(&charge, 30.0 * KNOT, 0.0, 0.0, &hull);
        let slow = self_safe_setting(&charge, 8.0 * KNOT, 0.0, 0.0, &hull);
        let still = self_safe_setting(&charge, 0.0, 0.0, 0.0, &hull);
        assert!((8.0..20.0).contains(&fast), "{fast}");
        assert!(slow > fast && still > slow, "{slow} {still}");
        assert!(still >= 4.0 + blast_reach(&charge) + charge.depth_precision - 0.5);
        // Thrown 75 m abeam: clear at any setting.
        assert_eq!(self_safe_setting(&charge, 0.0, 75.0, 50.0, &hull), 0.0);
        // A K-gun never throws a charge under her: of 50/75/120 m the nearest clear one (50 m
        // lands 45 m from her side, inside the reach).
        let k = Launcher::stock_thrower();
        assert_eq!(kgun_throw(&k, 0.0, 10.0), 75.0);
        assert_eq!(kgun_throw(&k, 80.0, 10.0), 75.0);
        assert_eq!(kgun_throw(&k, 300.0, 10.0), 120.0);
        // Set below a boat at 20 m, a charge off the stern of a ship at 8 kn would strike
        // her deck at 17 m, within reach of the ship's own hull: kept aboard; at 30 kn, or
        // thrown 75 m abeam, or set to go off above the deck (10 ± 5 m), clear; no depth
        // known, nothing reckoned.
        let deep = self_safe_setting(&charge, 8.0 * KNOT, 0.0, 0.0, &hull).max(25.0);
        assert!(!strike_clear(
            &charge,
            8.0 * KNOT,
            0.0,
            0.0,
            &hull,
            deep,
            Some(20.0)
        ));
        assert!(strike_clear(
            &charge,
            30.0 * KNOT,
            0.0,
            0.0,
            &hull,
            deep,
            Some(20.0)
        ));
        assert!(strike_clear(
            &charge,
            8.0 * KNOT,
            75.0,
            50.0,
            &hull,
            deep,
            Some(20.0)
        ));
        assert!(strike_clear(
            &charge,
            8.0 * KNOT,
            0.0,
            0.0,
            &hull,
            10.0,
            Some(20.0)
        ));
        assert!(!strike_clear(
            &charge,
            8.0 * KNOT,
            0.0,
            0.0,
            &hull,
            15.0,
            Some(20.0)
        ));
        assert!(strike_clear(
            &charge,
            8.0 * KNOT,
            0.0,
            0.0,
            &hull,
            deep,
            None
        ));
    }

    #[test]
    fn an_attacked_boat_is_reckoned_straight_on_along_her_track_under_hard_escorts() {
        let v = DVec3::new(4.0 * KNOT, 0.0, 0.0);
        let hard = Tactics::HARD.track_reckon;
        let (p, s) = reckon_track(DVec3::ZERO, v, 100.0, hard);
        assert!((p.x - 400.0 * KNOT).abs() < 1e-9 && (s - 4.0 * KNOT).abs() < 1e-12);
        let (far, s) = reckon_track(DVec3::ZERO, v, 10_000.0, hard);
        assert_eq!(s, 0.0);
        assert!(far.x > TRACK_RECKON * 4.0 * KNOT, "{far}");
        // Faithful: the remembered speed bleeds off at once, so the datum stops close to
        // where she was lost (4 kt: 13.3 s, about 13.7 m on).
        let faithful = Tactics::FAITHFUL.track_reckon;
        let (stop, s) = reckon_track(DVec3::ZERO, v, 600.0, faithful);
        assert_eq!(s, 0.0);
        assert_eq!(stop, reckon(DVec3::ZERO, v, 600.0).0);
        assert!(stop.x < 15.0, "{stop}");
    }

    /// Releases of one straight pass of a faithful escort at `speed` over the windows: each
    /// rack's clock for the 2 × [`RACK_REACH`] window, each K-gun's for 2 × [`KGUN_ALONG`]
    /// (loaded throughout), seeded per pass.
    fn pass_counts(seed: u64, speed: f64, fresh: bool, racks: u64, kguns: u64) -> (u32, u32) {
        let rack_ticks = (2.0 * RACK_REACH / speed / DT).round() as u64;
        let kgun_ticks = (2.0 * KGUN_ALONG / speed / DT).round() as u64;
        let draw =
            |t: u64, k: u64| crate::rng::unit_random(seed, Tick(t), UnitId(1), 0xD6_0000 + k);
        let mut n = (0, 0);
        for t in 0..rack_ticks {
            n.0 += (0..racks)
                .filter(|&k| rack_fires(speed, fresh, draw(t, k)))
                .count() as u32;
        }
        for t in 0..kgun_ticks {
            n.1 += (racks..racks + kguns)
                .filter(|&k| kgun_fires(speed, draw(t, k)))
                .count() as u32;
        }
        n
    }

    #[test]
    fn faithful_releases_follow_the_clocks_rates_and_vary_from_pass_to_pass() {
        // 4.5 (A): at 12 m/s about 4.5 charges a rack on a fresh contact, 2.1 on an old
        // one, the count random about it; K-guns 0.04 × speed per second (at most 2).
        let speed = 12.0;
        let seeds = 400u64;
        for (fresh, mean) in [
            (true, rack_pass_mean(speed, true)),
            (false, rack_pass_mean(speed, false)),
        ] {
            let counts: Vec<u32> = (0..seeds)
                .map(|s| pass_counts(s, speed, fresh, 2, 0).0)
                .collect();
            let got = counts.iter().sum::<u32>() as f64 / seeds as f64;
            assert!(
                (got - 2.0 * mean).abs() < 0.12 * 2.0 * mean,
                "fresh {fresh}: {got:.2} against {:.2}",
                2.0 * mean
            );
            let (lo, hi) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
            assert!(hi - lo >= 4, "the count varies: {lo}..{hi}");
        }
        assert!((rack_pass_mean(speed, true) - 4.5).abs() < 0.3);
        assert!((kgun_rate(speed) - 0.48).abs() < 1e-12);
        assert_eq!(kgun_rate(80.0), KGUN_RATE_MAX);
        let kguns: u32 = (0..seeds)
            .map(|s| pass_counts(s, speed, true, 0, 2).1)
            .sum();
        let want = 2.0 * kgun_rate(speed) * 2.0 * KGUN_ALONG / speed;
        let got = kguns as f64 / seeds as f64;
        assert!(
            (got - want).abs() < 0.15 * want,
            "{got:.2} against {want:.2}"
        );
        // Seeded: the same pass gives the same count.
        assert_eq!(
            pass_counts(9, speed, true, 2, 2),
            pass_counts(9, speed, true, 2, 2)
        );
    }

    #[test]
    fn the_faithful_lead_scales_with_skill_and_none_for_a_surfaced_boat() {
        // 4.1 (A): course × depth × skill × speed ÷ 3: a boat 90 m down at 3 m/s heading east.
        let v = DVec3::new(3.0, 0.0, 0.0);
        let at = DVec3::new(100.0, -90.0, 50.0);
        let lead = |skill: f64| skill_lead(at, v, 3.0, 90.0, skill).x - 100.0;
        assert!((lead(1.0) - 90.0).abs() < 1e-9);
        assert!((lead(0.8) - 72.0).abs() < 1e-9);
        assert!((lead(0.2) - 18.0).abs() < 1e-9);
        assert!(lead(0.2) < lead(0.6) && lead(0.6) < lead(1.0));
        // Along the course only, at the surface level.
        let p = skill_lead(at, v, 3.0, 90.0, 0.6);
        assert_eq!((p.y, p.z), (0.0, 50.0));
        // Surfaced (or above it), stopped, or no course: no lead.
        assert_eq!(
            skill_lead(at, v, 3.0, 0.0, 1.0),
            DVec3::new(100.0, 0.0, 50.0)
        );
        assert_eq!(
            skill_lead(at, v, 3.0, -2.0, 1.0),
            DVec3::new(100.0, 0.0, 50.0)
        );
        assert_eq!(
            skill_lead(at, v, 0.0, 90.0, 1.0),
            DVec3::new(100.0, 0.0, 50.0)
        );
        assert_eq!(
            skill_lead(at, DVec3::ZERO, 3.0, 90.0, 1.0),
            DVec3::new(100.0, 0.0, 50.0)
        );
    }

    #[test]
    fn the_faithful_speed_in_each_case() {
        let top = 30.0 * KNOT;
        // Eyes or radar hold her, she is beyond 2 km, or the aim is over the boat: full.
        assert_eq!(measured_speed(top, 2.0, 800.0, true, false), top);
        assert_eq!(measured_speed(top, 2.0, 2500.0, false, false), top);
        assert_eq!(measured_speed(top, 2.0, 150.0, false, true), top);
        // Within 2 km on hydrophone or sonar alone: her speed + 5 kt, at least 12 kt.
        assert!((measured_speed(top, 0.0, 1500.0, false, false) - 12.0 * KNOT).abs() < 1e-12);
        let fast = measured_speed(top, 8.0 * KNOT, 1500.0, false, false);
        assert!((fast - 13.0 * KNOT).abs() < 1e-12, "{fast}");
        // Never above her top speed.
        assert_eq!(
            measured_speed(10.0 * KNOT, 0.0, 1500.0, false, false),
            10.0 * KNOT
        );
    }

    #[test]
    fn the_set_depth_limit_goes_by_the_year_with_no_floor() {
        assert_eq!(depth_limit_for_year(1939), 100.0);
        assert_eq!(depth_limit_for_year(1941), 100.0);
        assert_eq!(depth_limit_for_year(1942), 500.0);
        assert_eq!(depth_limit_for_year(1945), 500.0);
        // Remembered depth ± 25 m, from the surface (no 20 m floor) to the year's limit.
        for year in [1941, 1943] {
            let limit = depth_limit_for_year(year);
            assert_eq!(depth_setting(5.0, 0.0, 0.0, limit), 0.0);
            assert!((depth_setting(5.0, 0.4, 0.0, limit) - 0.0).abs() < 1e-12);
            assert_eq!(depth_setting(150.0, 1.0, 0.0, limit), (175.0f64).min(limit));
        }
    }

    #[test]
    fn no_star_shell_while_one_burns_within_a_kilometre() {
        let flare = |x: f64, until: u64| crate::asw::Flare {
            escort: UnitId(0),
            position: DVec3::new(x, 0.0, 0.0),
            until: Tick(until),
            height: 300.0,
        };
        let now = Tick(100);
        let aim = DVec3::new(0.0, 0.0, 0.0);
        assert!(flare_holds_back(&[flare(900.0, 200)], [], aim, now));
        assert!(!flare_holds_back(&[flare(1100.0, 200)], [], aim, now));
        // Burnt out: no hold-back.
        assert!(!flare_holds_back(&[flare(100.0, 100)], [], aim, now));
        // One fired this tick counts.
        assert!(flare_holds_back(
            &[],
            [DVec3::new(0.0, 0.0, 999.0)],
            aim,
            now
        ));
        assert!(!flare_holds_back(&[], [], aim, now));
    }

    #[test]
    fn the_alarm_datum_lies_between_own_heading_and_the_attacker() {
        let at = DVec3::new(500.0, 0.0, -200.0);
        let heading = 10f64.to_radians();
        let toward = 300f64.to_radians(); // 70° to port, the shorter way
        for k in 0..=20 {
            let share = f64::from(k) / 20.0;
            for r in [0.0, 0.37, 0.999] {
                let p = alarm_fix(at, heading, toward, (share, r));
                let d = horizontal_hypot(p - at);
                assert!((FIX_DISTANCE.0 - 1e-6..=FIX_DISTANCE.1).contains(&d), "{d}");
                let b = angle_diff(bearing_of(p - at), heading);
                assert!(
                    b <= 1e-9 && b >= angle_diff(toward, heading) - 1e-9,
                    "{}",
                    b.to_degrees()
                );
            }
        }
        // The ends of the draws.
        let p = alarm_fix(at, heading, toward, (0.0, 0.0));
        assert!((horizontal_hypot(p - at) - FIX_DISTANCE.0).abs() < 1e-6);
        assert!(angle_diff(bearing_of(p - at), heading).abs() < 1e-9);
        let p = alarm_fix(at, heading, toward, (1.0, 0.0));
        assert!(angle_diff(bearing_of(p - at), toward).abs() < 1e-9);
    }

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
        assert_eq!(depth_setting(12.0, 0.0, 0.0, 100.0), 0.0);
        assert!((depth_setting(12.0, 0.5, 0.0, 100.0) - 12.0).abs() < 1e-12);
        assert!((depth_setting(12.0, 1.0, 0.0, 100.0) - 37.0).abs() < 1e-12);
        // Deep boats: 100 m at most up to 1941, 500 m from 1942.
        assert_eq!(depth_setting(200.0, 0.5, 0.0, 100.0), 100.0);
        assert!((depth_setting(200.0, 0.5, 0.0, DEEP_SETTING) - 200.0).abs() < 1e-12);
        // The ship's own safe floor comes first.
        assert_eq!(depth_setting(12.0, 0.0, 9.0, 100.0), 9.0);
    }
}
