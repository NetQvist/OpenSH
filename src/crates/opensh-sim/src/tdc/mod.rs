//! The torpedo data computer (TDC) of each submarine (owner: weapons). Model and open
//! values: `documentation/simulation.md`, section "TDC"; behaviour from the manual
//! (`notes/manual/torpedo-attacks.md`, `notes/manual/attack-stations.md`).
//!
//! - Target data: bearing, range, angle on bow (AOB) and speed. Internally the TDC keeps the
//!   target's true course, so a new bearing from the optic corrects the AOB automatically
//!   (manual p. 40, 43). With auto-update it dead-reckons the range (and, with the optic
//!   input off, the bearing) from its own solution and the boat's motion.
//! - Lock: the TDC follows a held contact's bearing; without the `ManualTargetingSystem`
//!   realism option it also receives the contact's true range, course and speed (manual:
//!   automatic data on the lower difficulty settings).
//! - Torpedo settings (depth, speed setting, pistol), tube selection, salvo and spread.
//! - [`solve`]: the firing solution; [`TdcCommand::Fire`] launches the selected tube(s)
//!   along it through [`weapons::apply_order`].

pub mod solve;

use std::f64::consts::{PI, TAU};

use crate::command::{Command, Order};
use crate::event::SimEvent;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId};
use crate::time::DT;
use crate::weapons::{self, run::wrap_angle};

pub use solve::{Launch, Solution, Track};

/// Deepest depth dial value in metres (manual: dial 0–25 m; the torpedo runs at 3 m or
/// deeper, `weapons::MIN_RUNNING_DEPTH`).
pub const MAX_DEPTH: f64 = weapons::MAX_RUNNING_DEPTH;
/// Default depth setting in metres: the data's default running depth (`depth` = 4 in
/// every torpedo class of every set; observed dial at about 4 m).
pub const DEFAULT_DEPTH: f64 = 4.0;
/// Widest spread angle (OBSERVED: the TDC's spread dial reads 0–20 degrees,
/// `notes/observed/stations.md`).
pub const MAX_SPREAD: f64 = 20.0 * PI / 180.0;

/// Pistol setting (manual: I = impact only, M = magnetic plus impact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pistol {
    /// Impact only.
    #[default]
    Impact,
    /// Magnetic plus impact (not simulated yet: runs as impact).
    Magnetic,
}

/// Rules from the realism settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// Dead-reckon the target data each tick (`Toggle_TDC_autoupdate`).
    AutoUpdate(bool),
    /// Take the bearing from the optic (manual: the input switch); off = the bearing is set
    /// by hand and dead-reckoned.
    OpticInput(bool),
    /// Lock on a held contact, or unlock.
    Lock(Option<UnitId>),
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
    /// Salvo (true) or single shot.
    Salvo(bool),
    /// Tubes of a salvo, as a bit mask (bit n = tube n).
    SalvoTubes(u16),
    /// Spread angle of a salvo (total fan, 0..20°).
    Spread(f64),
    /// Fire the selected tube (or the salvo tubes) along the solution.
    Fire,
}

/// The TDC's dials and settings.
#[derive(Debug, Clone, Copy, PartialEq)]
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
        }
    }
}

impl Tdc {
    /// Angle on bow from the target course and the bearing, in (−π, π]; positive = the
    /// boat is on the target's starboard side. AOB = bearing + 180° − course.
    pub fn aob(&self) -> f64 {
        wrap_angle(self.bearing + PI - self.target_course)
    }

    /// Sets the target course from an AOB at the current bearing.
    pub fn set_aob(&mut self, aob: f64) {
        self.target_course = (self.bearing + PI - aob).rem_euclid(TAU);
    }

    /// The target as the TDC believes it, seen from a boat at `own`.
    pub fn track(&self, own: &Body) -> Track {
        Track {
            position: solve::plane(own.position) + solve::direction(self.bearing) * self.range,
            velocity: solve::direction(self.target_course) * self.target_speed,
        }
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
}

/// TDC table: one row per unit (submarines only).
#[derive(Debug, Clone, Default)]
pub struct TdcState {
    /// Realism rules.
    pub config: TdcConfig,
    rows: Vec<Option<Tdc>>,
}

impl TdcState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, id: UnitId, class: &UnitClass) {
        debug_assert_eq!(id.index(), self.rows.len());
        let row = matches!(class.params, ClassParams::Submarine(_)).then(Tdc::default);
        self.rows.push(row);
    }

    /// The TDC of a unit.
    pub fn get(&self, id: UnitId) -> Option<&Tdc> {
        self.rows.get(id.index())?.as_ref()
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
        max_gyro: loaded.params.max_gyro_angle,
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
    })
}

/// Applies a TDC order; [`TdcCommand::Fire`] issues one `Command::Fire` per firing tube
/// (salvo: fanned over the spread angle, in tube order from port to starboard).
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let Command::Tdc(command) = order.command else {
        return;
    };
    let unit = order.unit;
    if matches!(command, TdcCommand::Fire) {
        fire(state, unit, events);
        return;
    }
    let holds = |t: UnitId| t != unit && state.sensors.holds(unit, t);
    let lock_ok = match command {
        TdcCommand::Lock(Some(t)) => holds(t),
        _ => true,
    };
    let Some(Some(tdc)) = state.tdc.rows.get_mut(unit.index()) else {
        return;
    };
    let finite = |v: f64| v.is_finite();
    match command {
        TdcCommand::Bearing(b) if finite(b) => tdc.bearing = b.rem_euclid(TAU),
        TdcCommand::Range(r) if finite(r) => tdc.range = r.max(0.0),
        TdcCommand::AngleOnBow(a) if finite(a) => tdc.set_aob(a),
        TdcCommand::TargetSpeed(s) if finite(s) => tdc.target_speed = s.max(0.0),
        TdcCommand::AutoUpdate(on) => tdc.auto_update = on,
        TdcCommand::OpticInput(on) => tdc.optic_input = on,
        TdcCommand::Lock(target) => {
            if lock_ok {
                tdc.lock = target;
            } else {
                tracing::debug!(?unit, ?target, "TDC lock refused: not a held contact");
            }
        }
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
        TdcCommand::Salvo(on) => tdc.salvo = on,
        TdcCommand::SalvoTubes(mask) => tdc.salvo_tubes = mask,
        TdcCommand::Spread(s) if finite(s) => tdc.spread = s.clamp(0.0, MAX_SPREAD),
        _ => {}
    }
}

/// Fires the TDC's tubes along their solutions.
fn fire(state: &mut SimState, unit: UnitId, events: &mut Vec<SimEvent>) {
    let Some(tdc) = state.tdc.get(unit).copied() else {
        return;
    };
    let tubes = tdc.firing_tubes(state.weapons.tubes(unit).len());
    let n = tubes.len();
    let body = state.bodies[unit.index()];
    for (i, tube) in tubes.into_iter().enumerate() {
        let Some(launch) = launch(state, unit, tube, tdc.speed_setting) else {
            continue;
        };
        let Some(solution) = tdc.solve(&body, &launch) else {
            tracing::debug!(?unit, tube, "no firing solution: firing along the bearing");
            fire_tube(state, unit, tube, tdc.bearing, &tdc, events);
            continue;
        };
        let offset = if n > 1 && tdc.salvo {
            tdc.spread * (i as f64 / (n - 1) as f64 - 0.5)
        } else {
            0.0
        };
        fire_tube(state, unit, tube, solution.course + offset, &tdc, events);
    }
}

fn fire_tube(
    state: &mut SimState,
    unit: UnitId,
    tube: u8,
    course: f64,
    tdc: &Tdc,
    events: &mut Vec<SimEvent>,
) {
    let order = Order {
        unit,
        command: Command::Fire {
            tube,
            course,
            depth: tdc.depth,
            speed_setting: tdc.speed_setting,
        },
    };
    weapons::apply_order(state, order, events);
}

/// Per tick, after the sensors: follows locks and dead-reckons the target data.
pub fn update(state: &mut SimState) {
    let manual = state.tdc.config.manual_targeting;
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
            && !(state.units[t.index()].alive && state.sensors.holds(unit, t))
        {
            tdc.lock = None;
        }
        let truth = tdc.lock.map(|t| state.bodies[t.index()]);
        match truth {
            Some(target) if !manual => {
                let rel = solve::plane(target.position) - solve::plane(own.position);
                tdc.bearing = solve::compass(rel);
                tdc.range = rel.length();
                // Sternway reverses the true course.
                tdc.target_course =
                    (target.heading + if target.speed < 0.0 { PI } else { 0.0 }).rem_euclid(TAU);
                tdc.target_speed = target.speed.abs();
            }
            _ => {
                if tdc.auto_update {
                    let own_velocity = solve::direction(own.heading) * own.speed;
                    let target_velocity = solve::direction(tdc.target_course) * tdc.target_speed;
                    let rel = solve::direction(tdc.bearing) * tdc.range
                        + (target_velocity - own_velocity) * DT;
                    tdc.range = rel.length();
                    if !tdc.optic_input && truth.is_none() && rel.length_squared() > 0.0 {
                        tdc.bearing = solve::compass(rel);
                    }
                }
                if let Some(target) = truth {
                    tdc.bearing =
                        solve::compass(solve::plane(target.position) - solve::plane(own.position));
                }
            }
        }
        state.tdc.rows[i] = Some(tdc);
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
