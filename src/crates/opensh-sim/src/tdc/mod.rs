//! The torpedo data computer (TDC) of each submarine (owner: weapons). Model and open
//! values: `documentation/simulation/tdc.md`, section "TDC".
//!
//! - Target data: bearing, range, angle on bow (AOB) and speed. Internally the TDC keeps the
//!   target's true course, so a new bearing from the optic corrects the AOB automatically
//!   With auto-update it dead-reckons the range (and, with the optic
//!   input off, the bearing) from its own solution and the boat's motion.
//! - Lock: the TDC follows a held contact's bearing only. Range, course and speed come in
//!   when the attack card's tick sends them ([`TdcCommand::Estimate`]: the crew's estimate
//!   of a held contact, refused under the `ManualTargetingSystem` realism option, where the
//!   player's own notepad figures go in instead). Observed by an agent playing the
//!   original stock game (2026-12-12, realism 29 %): torpedoes aimed with the lock but
//!   without the card's data ticked missed; with the card ticked they hit a 7 kn ship.
//! - Torpedo settings (depth, speed setting, pistol), tube selection, salvo (shots
//!   `SALVO_INTERVAL` apart) and spread, FaT/LuT pattern dials ([`PatternSettings`]).
//! - [`solve`]: the firing solution; [`TdcCommand::Fire`] launches the selected tube(s)
//!   along it through [`weapons::fire`].
//! - [`notepad`]: the notepad's measurements (stadimeter, reticle, timed fixes, AOB).
//! - [`plot`]: the attack map's geometry (solution lines, torpedo paths with patterns,
//!   the believed target track, running torpedoes).

pub mod notepad;
pub mod plot;
mod save;
pub mod sight;
pub mod solve;

use std::f64::consts::{PI, TAU};

use crate::command::{Command, Order};
use crate::event::SimEvent;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId};
use crate::time::{DT, TICKS_PER_SECOND, Tick};
use crate::weapons::{self, PatternSettings, SalvoPreset, Shot};
use opensh_core::angle::wrap_pi;

pub use solve::{Launch, Solution, Track};

/// Deepest depth dial value in metres (manual: dial 0–25 m; the torpedo runs at 1 m or
/// deeper, `weapons::MIN_RUNNING_DEPTH`).
pub const MAX_DEPTH: f64 = weapons::MAX_RUNNING_DEPTH;
/// Fallback depth setting in metres for a boat without torpedo classes (a set whose
/// classes lack `depth`): the dial of a boat with torpedoes starts at its carried class's
/// `depth` ([`TdcState::set_start_depth`]; 4 in every torpedo class of every set; the
/// dial starts at about 4 m).
pub const DEFAULT_DEPTH: f64 = 4.0;
/// Widest spread angle (the TDC's spread dial reads 0–20 degrees).
pub const MAX_SPREAD: f64 = 20.0 * PI / 180.0;
/// Seconds between the torpedoes of a salvo from one torpedo room: 3 s
/// (`documentation/open-values/weapons.md`; the data and the manual give none; no observation of
/// the interval yet; replaces the historical 2.5 s of `notes/history/torpedoes.md` \[R\]). The bow
/// and the stern room fire independently of each other.
pub const SALVO_INTERVAL: f64 = 3.0;

/// Salvo presets the TDC shows: the salvo knob's eight positions (`Dials.cfg`
/// `DIAL_TUBES_SALVO_SEL`, `RealVal=0.5,8.5`); no boat of the data has more `[Salvo]` rows.
pub const SALVO_PRESETS: usize = 8;

pub use crate::weapons::Pistol;

/// Rules from the realism settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TdcConfig {
    /// `ManualTargetingSystem`: a lock gives the bearing only; range, AOB and speed must be
    /// entered by the player.
    pub manual_targeting: bool,
}

/// One TDC order (inside [`Command::Tdc`]). Angles in radians, distances in metres,
/// speeds in m/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TdcCommand {
    /// Target bearing (compass, true); keeps the target course, so the AOB follows.
    Bearing(f64),
    /// Target range.
    Range(f64),
    /// Angle on bow, signed: positive = the boat is on the target's starboard side.
    AngleOnBow(f64),
    /// Target speed (0 = point and shoot along the bearing).
    TargetSpeed(f64),
    /// Target true course (compass); the AOB follows from it and the bearing (the attack
    /// map's course tool).
    TargetCourse(f64),
    /// Dead-reckon the target data each tick (`Toggle_TDC_autoupdate`).
    AutoUpdate(bool),
    /// Take the bearing from the optic (manual: the input switch); off = the bearing is set
    /// by hand and dead-reckoned.
    OpticInput(bool),
    /// The input switch (`Toggle_TDC_autoupdate`, the TDC page's `Autoupdate` switch, the
    /// packs' type 56 dial: "0-auto or 1-manuel"): manual (true) stops the auto-update and
    /// the optic input, so the dials hold what the player sets; auto (false) turns both on.
    ManualInput(bool),
    /// Lock on a held contact or a ship in plain sight (`sight`), or unlock. The TDC then follows the contact's bearing only.
    Lock(Option<UnitId>),
    /// The crew's estimate of a held contact (the attack card's tick): the TDC takes its
    /// bearing, range, course and speed once; auto-update dead-reckons them afterwards.
    /// Refused under manual targeting and for a contact not held.
    Estimate(UnitId),
    /// Expert targeting (true: the player measures range, AOB and speed; the crew's
    /// estimate is refused) or casual targeting (false), the notepad page's button
    /// (`documentation/simulation/tdc.md`): it switches the patrol's copy of the
    /// realism option `ManualTargetingSystem` (`TdcConfig::manual_targeting`); the stored
    /// setting, the realism percentage and the renown scaling stay as they were, and each
    /// mission load sets the copy back from the setting (`SimState::set_realism`).
    ManualTargeting(bool),
    /// Clear the target data: range 0, speed 0, AOB 0, unlocked (manual: the notepad's X;
    /// speed 0 turns the optic into a point-and-shoot sight). Torpedo settings are kept.
    Reset,
    /// Running depth setting (0..25 m dial).
    Depth(f64),
    /// Speed setting index of the loaded torpedo class.
    SpeedSetting(u8),
    /// Pistol setting.
    Pistol(Pistol),
    /// Selected tube for single shots.
    Tube(u8),
    /// Salvo (true) or single shot. Salvo on with no salvo tubes set picks the boat's first
    /// salvo preset (none: the single-shot tube).
    Salvo(bool),
    /// Tubes of a salvo, as a bit mask (bit n = tube n).
    SalvoTubes(u16),
    /// Spread angle of a salvo (total fan, 0..20°).
    Spread(f64),
    /// Fire the selected tube (or the salvo tubes, [`SALVO_INTERVAL`] apart) along the
    /// solution.
    Fire,
    /// Pattern straight run in metres (`None` = automatic: the solution's run distance).
    StraightRun(Option<f64>),
    /// Pattern leg in metres (`None` = the class default; FaT snaps to its data legs).
    PatternLeg(Option<f64>),
    /// First pattern turn (FaT) or leg (LuT) to starboard (true) or port.
    PatternStarboard(bool),
    /// LuT second gyro angle: advance course relative to the launch heading (−180..180°).
    SecondGyro(f64),
    /// LuT pattern angle: angle of the legs to the advance course (0..180°).
    PatternAngle(f64),
}

/// The TDC's dials and settings.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Tdc {
    /// Target bearing (compass, true, [0, 2π)).
    pub bearing: f64,
    /// Target range in metres.
    pub range: f64,
    /// Target true course (compass) as derived from the AOB.
    pub target_course: f64,
    /// Target speed in m/s.
    pub target_speed: f64,
    /// Auto-update on (default: on; manual p. 40 describes the automatic correction).
    pub auto_update: bool,
    /// Bearing from the optic (default: on; manual "normally").
    pub optic_input: bool,
    /// Locked contact.
    pub lock: Option<UnitId>,
    /// Depth setting in metres.
    pub depth: f64,
    /// Torpedo speed setting.
    pub speed_setting: u8,
    /// Pistol setting.
    pub pistol: Pistol,
    /// Salvo mode.
    pub salvo: bool,
    /// Single-shot tube.
    pub tube: u8,
    /// Salvo tubes (bit mask).
    pub salvo_tubes: u16,
    /// Salvo spread in radians.
    pub spread: f64,
    /// Pattern dials (FaT/LuT torpedoes).
    pub pattern: PatternSettings,
}

impl Default for Tdc {
    fn default() -> Self {
        Self {
            bearing: 0.0,
            range: 0.0,
            target_course: PI,
            target_speed: 0.0,
            auto_update: true,
            optic_input: true,
            lock: None,
            depth: DEFAULT_DEPTH,
            speed_setting: 0,
            pistol: Pistol::Impact,
            salvo: false,
            tube: 0,
            salvo_tubes: 0,
            spread: 0.0,
            pattern: PatternSettings::default(),
        }
    }
}

impl Tdc {
    /// Angle on bow from the target course and the bearing, in (−π, π]; positive = the
    /// boat is on the target's starboard side. AOB = bearing + 180° − course.
    pub fn aob(&self) -> f64 {
        notepad::aob(self.bearing, self.target_course)
    }

    /// Sets the target course from an AOB at the current bearing.
    pub fn set_aob(&mut self, aob: f64) {
        self.target_course = notepad::course_from_aob(self.bearing, aob);
    }

    /// The target as the TDC believes it, seen from a boat at `own`.
    pub fn track(&self, own: &Body) -> Track {
        Track {
            position: solve::plane(own.position) + solve::direction(self.bearing) * self.range,
            velocity: solve::direction(self.target_course) * self.target_speed,
        }
    }

    /// The target's place relative to a boat at `own` (m, plane) one tick on, by the believed
    /// course and speed and the boat's own motion.
    fn dead_reckoned(&self, own: &Body) -> glam::DVec2 {
        let own_velocity = solve::direction(own.heading) * own.speed;
        let target_velocity = solve::direction(self.target_course) * self.target_speed;
        solve::direction(self.bearing) * self.range + (target_velocity - own_velocity) * DT
    }

    /// Tubes that fire on [`TdcCommand::Fire`], in order.
    pub fn firing_tubes(&self, tube_count: usize) -> Vec<u8> {
        if self.salvo {
            (0..tube_count.min(16) as u8)
                .filter(|t| self.salvo_tubes & (1 << t) != 0)
                .collect()
        } else if (self.tube as usize) < tube_count {
            vec![self.tube]
        } else {
            Vec::new()
        }
    }

    /// The solution for a launch: straight along the bearing at target speed 0, else
    /// [`solve::solve`].
    pub fn solve(&self, own: &Body, launch: &Launch) -> Option<Solution> {
        if self.target_speed <= 0.0 {
            Some(solve::straight(launch, self.bearing, self.range))
        } else {
            solve::solve(launch, &self.track(own))
        }
    }
}

/// What the instruments show: the settings plus derived values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TdcView {
    /// Dials and settings.
    pub tdc: Tdc,
    /// Angle on bow (radians, signed).
    pub aob: f64,
    /// Solution for the selected tube (salvo: the first salvo tube), if it is loaded and
    /// a solution exists.
    pub solution: Option<Solution>,
    /// Speed of the selected tube's torpedo at the speed setting (m/s), if loaded.
    pub torpedo_speed: Option<f64>,
    /// The boat's salvo presets in knob order (empty = no preset there).
    pub salvo_presets: [SalvoPreset; SALVO_PRESETS],
}

impl TdcView {
    /// The salvo knob's position (1-based) of the salvo tubes, if they are a preset.
    pub fn salvo_preset(&self) -> Option<u8> {
        let mask = self.tdc.salvo_tubes;
        (mask != 0)
            .then(|| self.salvo_presets.iter().position(|p| p.mask() == mask))
            .flatten()
            .map(|i| i as u8 + 1)
    }
}

/// A boat's salvo presets in the TDC's fixed table (the first [`SALVO_PRESETS`]).
fn presets_of(salvos: &[SalvoPreset]) -> [SalvoPreset; SALVO_PRESETS] {
    let mut out = [SalvoPreset::default(); SALVO_PRESETS];
    for (slot, p) in out.iter_mut().zip(salvos) {
        *slot = *p;
    }
    out
}

/// TDC table: one row per unit (submarines only).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TdcState {
    /// Realism rules.
    pub config: TdcConfig,
    rows: Vec<Option<Tdc>>,
    /// Torpedoes waiting for their launch tick (a salvo's later shots, or shots waiting for
    /// their doors), in launch order.
    pending: Vec<PendingShot>,
}

/// A salvo torpedo still to be launched.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct PendingShot {
    unit: UnitId,
    at: Tick,
    tube: u8,
    /// Fan offset from the tube's solution (radians).
    offset: f64,
    /// The TDC settings at the fire order, the target data kept on the target while the
    /// shot waits ([`carry_pending`]).
    tdc: Tdc,
}

impl TdcState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, id: UnitId, class: &UnitClass) {
        debug_assert_eq!(id.index(), self.rows.len());
        let row = matches!(class.params, ClassParams::Submarine(_)).then(Tdc::default);
        self.rows.push(row);
    }

    /// Sets a unit's depth dial to its torpedoes' default running depth (the data's
    /// `depth`), at spawn after the boat's torpedoes load.
    pub fn set_start_depth(&mut self, id: UnitId, depth: f64) {
        if let Some(Some(row)) = self.rows.get_mut(id.index())
            && depth.is_finite()
        {
            row.depth = depth.clamp(0.0, MAX_DEPTH);
        }
    }

    /// The TDC of a unit.
    pub fn get(&self, id: UnitId) -> Option<&Tdc> {
        self.rows.get(id.index())?.as_ref()
    }

    /// Torpedoes of a unit's salvo not yet launched.
    pub fn salvo_pending(&self, id: UnitId) -> usize {
        self.pending.iter().filter(|p| p.unit == id).count()
    }
}

/// The launch of a loaded tube of `unit` with the TDC's speed setting.
pub fn launch(state: &SimState, unit: UnitId, tube: u8, speed_setting: u8) -> Option<Launch> {
    let loaded = state.weapons.loaded(unit, tube)?;
    let (speed, range) = loaded.params.setting(speed_setting)?;
    let body = &state.bodies[unit.index()];
    let heading = if loaded.stern {
        body.heading + PI
    } else {
        body.heading
    };
    Some(Launch {
        origin: solve::plane(body.position) + solve::direction(heading) * loaded.offset,
        heading: heading.rem_euclid(TAU),
        turn_radius: loaded.params.turn_radius,
        speed,
        range,
        max_gyro: loaded.max_gyro,
    })
}

/// The instrument view of a unit's TDC.
pub fn view(state: &SimState, unit: UnitId) -> Option<TdcView> {
    let tdc = *state.tdc.get(unit)?;
    let tube = if tdc.salvo {
        tdc.firing_tubes(state.weapons.tubes(unit).len())
            .first()
            .copied()
    } else {
        Some(tdc.tube)
    };
    let launch = tube.and_then(|t| launch(state, unit, t, tdc.speed_setting));
    Some(TdcView {
        tdc,
        aob: tdc.aob(),
        solution: launch.and_then(|l| tdc.solve(&state.bodies[unit.index()], &l)),
        torpedo_speed: launch.map(|l| l.speed),
        salvo_presets: presets_of(state.weapons.salvos(unit)),
    })
}

/// Each tube's own solution with the TDC's settings: per tube the torpedo speed at the
/// speed setting and the solution from that tube's mouth and facing (no salvo fan offset);
/// `None` for an empty tube. Empty for a unit without a TDC.
pub fn tube_solutions(state: &SimState, unit: UnitId) -> Vec<(Option<f64>, Option<Solution>)> {
    let Some(tdc) = state.tdc.get(unit).copied() else {
        return Vec::new();
    };
    let body = &state.bodies[unit.index()];
    (0..state.weapons.tubes(unit).len())
        .map(|t| {
            let launch = launch(state, unit, t as u8, tdc.speed_setting);
            (
                launch.map(|l| l.speed),
                launch.and_then(|l| tdc.solve(body, &l)),
            )
        })
        .collect()
}

/// Applies a TDC order; [`TdcCommand::Fire`] launches the firing tube(s) through
/// [`weapons::fire`] (salvo: [`SALVO_INTERVAL`] apart, fanned over the spread angle in tube
/// order from port to starboard; pattern torpedoes get the TDC's pattern dials).
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let Command::Tdc(command) = order.command else {
        return;
    };
    let unit = order.unit;
    if matches!(command, TdcCommand::Fire) {
        fire(state, unit, events);
        return;
    }
    if let TdcCommand::ManualTargeting(on) = command {
        state.tdc.config.manual_targeting = on;
        return;
    }
    // A held contact, or a ship the boat has in plain sight (the optic draws it).
    let holds = |t: UnitId| {
        t != unit && (state.sensors.holds(unit, t) || sight::in_plain_sight(state, unit, t))
    };
    let lock_ok = match command {
        TdcCommand::Lock(Some(t)) => holds(t),
        TdcCommand::Estimate(t) => holds(t) && !state.tdc.config.manual_targeting,
        _ => true,
    };
    let estimate = match command {
        TdcCommand::Estimate(t) if lock_ok => {
            Some((state.bodies[unit.index()], state.bodies[t.index()]))
        }
        _ => None,
    };
    // The weapons officer's range, rounded in the packs (`Tuning::estimate_range`).
    let rounding =
        matches!(command, TdcCommand::Estimate(_)).then(|| state.tuning.estimate_range.clone());
    // Salvo on with no tubes chosen: the boat's first preset (the knob's first position).
    let first_preset = state.weapons.salvos(unit).first().map(SalvoPreset::mask);
    let Some(Some(tdc)) = state.tdc.rows.get_mut(unit.index()) else {
        return;
    };
    let finite = |v: f64| v.is_finite();
    match command {
        TdcCommand::Bearing(b) if finite(b) => tdc.bearing = b.rem_euclid(TAU),
        TdcCommand::Range(r) if finite(r) => tdc.range = r.max(0.0),
        TdcCommand::AngleOnBow(a) if finite(a) => tdc.set_aob(a),
        TdcCommand::TargetSpeed(s) if finite(s) => tdc.target_speed = s.max(0.0),
        TdcCommand::TargetCourse(c) if finite(c) => tdc.target_course = c.rem_euclid(TAU),
        TdcCommand::AutoUpdate(on) => tdc.auto_update = on,
        TdcCommand::OpticInput(on) => tdc.optic_input = on,
        TdcCommand::ManualInput(manual) => {
            tdc.auto_update = !manual;
            tdc.optic_input = !manual;
        }
        TdcCommand::Lock(target) => {
            if lock_ok {
                tdc.lock = target;
            } else {
                tracing::debug!(?unit, ?target, "TDC lock refused: not held or in sight");
            }
        }
        TdcCommand::Estimate(target) => match estimate {
            Some((own, truth)) => {
                let rel = solve::plane(truth.position) - solve::plane(own.position);
                tdc.bearing = solve::compass(rel);
                tdc.range = rounding.map_or(rel.length(), |r| r.round(rel.length()));
                // Sternway reverses the true course.
                tdc.target_course =
                    (truth.heading + if truth.speed < 0.0 { PI } else { 0.0 }).rem_euclid(TAU);
                tdc.target_speed = truth.speed.abs();
            }
            None => tracing::debug!(?unit, ?target, "TDC estimate refused"),
        },
        TdcCommand::Reset => {
            tdc.range = 0.0;
            tdc.target_speed = 0.0;
            tdc.lock = None;
            tdc.set_aob(0.0);
        }
        TdcCommand::Depth(d) if finite(d) => tdc.depth = d.clamp(0.0, MAX_DEPTH),
        TdcCommand::SpeedSetting(s) => tdc.speed_setting = s,
        TdcCommand::Pistol(p) => tdc.pistol = p,
        TdcCommand::Tube(t) => tdc.tube = t,
        TdcCommand::Salvo(on) => {
            tdc.salvo = on;
            if on && tdc.salvo_tubes == 0 {
                tdc.salvo_tubes = first_preset.unwrap_or(1 << tdc.tube.min(15));
            }
        }
        TdcCommand::SalvoTubes(mask) => tdc.salvo_tubes = mask,
        TdcCommand::Spread(s) if finite(s) => tdc.spread = s.clamp(0.0, MAX_SPREAD),
        TdcCommand::StraightRun(r) => {
            tdc.pattern.straight_run = r.filter(|r| r.is_finite()).map(|r| r.max(0.0));
        }
        TdcCommand::PatternLeg(l) => {
            tdc.pattern.leg = l.filter(|l| l.is_finite()).map(|l| l.max(1.0));
        }
        TdcCommand::PatternStarboard(on) => tdc.pattern.starboard = on,
        TdcCommand::SecondGyro(g) if finite(g) => tdc.pattern.second_gyro = wrap_pi(g),
        TdcCommand::PatternAngle(a) if finite(a) => tdc.pattern.angle = a.clamp(0.0, PI),
        _ => {}
    }
}

/// Fires the TDC's tubes: a single tube now; a salvo's first tube now and the others
/// [`SALVO_INTERVAL`] apart, each fanned over the spread (tube order = port to starboard).
/// Tubes whose doors are not open are ordered open together first and the shots wait
/// until the last of them is (`weapons::DOOR_SECONDS` from shut; the observer, 2026-12-13);
/// each torpedo is aimed when it leaves. Each torpedo room (bow, stern) fires one torpedo per
/// [`SALVO_INTERVAL`]; the rooms are independent, so a salvo of the other room may start
/// while one runs. Refused while a salvo of the same room of the unit is still running (or
/// waiting for its doors).
fn fire(state: &mut SimState, unit: UnitId, events: &mut Vec<SimEvent>) {
    let Some(tdc) = state.tdc.get(unit).copied() else {
        return;
    };
    let rooms = state.weapons.tubes(unit);
    let stern_of = |tube: u8| rooms.get(tube as usize).is_some_and(|v| v.stern);
    let tubes = tdc.firing_tubes(rooms.len());
    if state
        .tdc
        .pending
        .iter()
        .any(|p| p.unit == unit && tubes.iter().any(|&t| stern_of(t) == stern_of(p.tube)))
    {
        tracing::debug!(
            ?unit,
            "fire refused: salvo of this torpedo room still running"
        );
        return;
    }
    let n = tubes.len();
    let interval = (SALVO_INTERVAL * TICKS_PER_SECOND as f64).round() as u64;
    // Below the launch depth no door opens: the first shot is refused at once.
    let wait = if weapons::too_deep_to_launch(state, unit) {
        0
    } else {
        tubes
            .iter()
            .map(|&t| weapons::open_for_shot(state, unit, t))
            .max()
            .unwrap_or(0)
    };
    // Shots already placed in each room (bow, stern): a room fires one per interval.
    let mut placed = [0u64; 2];
    for (i, tube) in tubes.into_iter().enumerate() {
        let offset = if tdc.salvo {
            fan_offset(i, n, tdc.spread)
        } else {
            0.0
        };
        let room = usize::from(stern_of(tube));
        let nth = placed[room];
        placed[room] += 1;
        let shot = PendingShot {
            unit,
            at: Tick(state.tick.0 + wait + nth * interval),
            tube,
            offset,
            tdc,
        };
        if nth == 0 && wait == 0 {
            launch_shot(state, &shot, events);
        } else {
            state.tdc.pending.push(shot);
        }
    }
}

/// The fan offset (radians) of torpedo `i` of `n` in a salvo over `spread`: evenly from
/// −spread/2 (port, first tube) to +spread/2; 0 for a single torpedo.
pub fn fan_offset(i: usize, n: usize, spread: f64) -> f64 {
    if n > 1 {
        spread * (i as f64 / (n - 1) as f64 - 0.5)
    } else {
        0.0
    }
}

/// Launches the salvo torpedoes due at this tick (called by `weapons::update` before the
/// runs advance).
pub fn fire_due(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.tdc.pending.is_empty() {
        return;
    }
    let now = state.tick;
    let (due, later): (Vec<_>, Vec<_>) = state.tdc.pending.iter().partition(|p| p.at.0 <= now.0);
    state.tdc.pending = later;
    for shot in due {
        if state.units[shot.unit.index()].alive {
            launch_shot(state, &shot, events);
        }
    }
}

/// One torpedo along its tube's current solution plus the fan offset (along the bearing if
/// there is no solution).
fn launch_shot(state: &mut SimState, shot: &PendingShot, events: &mut Vec<SimEvent>) {
    let tdc = &shot.tdc;
    let Some(launch) = launch(state, shot.unit, shot.tube, tdc.speed_setting) else {
        return;
    };
    let solution = tdc.solve(&state.bodies[shot.unit.index()], &launch);
    if solution.is_none() {
        tracing::debug!(unit = ?shot.unit, tube = shot.tube, "no firing solution: firing along the bearing");
    }
    let course = solution.map_or(tdc.bearing, |s| s.course) + shot.offset;
    let aim_run = solution
        .filter(|_| tdc.target_speed > 0.0 || tdc.range > 0.0)
        .map(|s| s.run_distance);
    let fire = Shot {
        tube: shot.tube,
        course,
        depth: tdc.depth,
        speed_setting: tdc.speed_setting,
        pattern: tdc.pattern,
        aim_run,
        pistol: tdc.pistol,
    };
    weapons::fire(state, shot.unit, &fire, events);
}

/// Per tick, after the sensors: follows locks (bearing) and dead-reckons the target data, the
/// TDCs' and the waiting shots' ([`carry_pending`]). Without a range (cleared) there is no
/// target place to dead-reckon.
pub fn update(state: &mut SimState) {
    for i in 0..state.tdc.rows.len() {
        let Some(mut tdc) = state.tdc.rows[i] else {
            continue;
        };
        if !state.units[i].alive {
            continue;
        }
        let unit = UnitId(i as u32);
        let own = state.bodies[i];
        if let Some(t) = tdc.lock
            && !(state.units[t.index()].alive
                && (state.sensors.holds(unit, t) || sight::in_plain_sight(state, unit, t)))
        {
            tdc.lock = None;
        }
        let truth = tdc.lock.map(|t| state.bodies[t.index()]);
        if tdc.auto_update && tdc.range > 0.0 {
            let rel = tdc.dead_reckoned(&own);
            tdc.range = rel.length();
            if !tdc.optic_input && truth.is_none() && rel.length_squared() > 0.0 {
                tdc.bearing = solve::compass(rel);
            }
        }
        if let Some(target) = truth {
            tdc.bearing =
                solve::compass(solve::plane(target.position) - solve::plane(own.position));
        }
        state.tdc.rows[i] = Some(tdc);
    }
    carry_pending(state);
}

/// Keeps the target data of the shots still waiting (for their doors or their place in the
/// salvo) on the target they were ordered at: while the TDC still holds the lock of the fire
/// order, its data as they stand; else the order's data dead-reckoned, whatever the input
/// switch says and wherever the TDC points by now. A shot ordered without a range keeps its
/// bearing. Torpedo settings, pattern and fan stay the order's.
fn carry_pending(state: &mut SimState) {
    let TdcState { rows, pending, .. } = &mut state.tdc;
    for shot in pending {
        let aim = &mut shot.tdc;
        let live = rows.get(shot.unit.index()).and_then(Option::as_ref);
        match live.filter(|t| aim.lock.is_some() && t.lock == aim.lock) {
            Some(live) => {
                aim.bearing = live.bearing;
                aim.range = live.range;
                aim.target_course = live.target_course;
                aim.target_speed = live.target_speed;
            }
            None => {
                aim.lock = None;
                if aim.range > 0.0 {
                    let rel = aim.dead_reckoned(&state.bodies[shot.unit.index()]);
                    aim.range = rel.length();
                    aim.bearing = solve::compass(rel);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aob_follows_bearing_with_fixed_course() {
        let mut t = Tdc {
            bearing: 0.0,
            ..Tdc::default()
        };
        // Target dead ahead steaming east: the boat (south of it) is on its starboard side.
        t.set_aob(PI / 2.0);
        assert!((t.target_course - PI / 2.0).abs() < 1e-12);
        t.bearing = PI / 2.0;
        // Same course, target now on the beam heading away: AOB 180°.
        assert!((t.aob().abs() - PI).abs() < 1e-12);
    }

    #[test]
    fn salvo_tubes_from_mask() {
        let t = Tdc {
            salvo: true,
            salvo_tubes: 0b1011,
            ..Tdc::default()
        };
        assert_eq!(t.firing_tubes(3), vec![0, 1]);
        assert_eq!(t.firing_tubes(5), vec![0, 1, 3]);
        let single = Tdc {
            tube: 4,
            ..Tdc::default()
        };
        assert_eq!(single.firing_tubes(5), vec![4]);
        assert!(single.firing_tubes(3).is_empty());
    }
}
