//! The motion model: constants and pure per-tick functions (documented in
//! `documentation/simulation.md`, "Physics").
//!
//! Value sources (precedence: the original's data, then history, then a guess): constants
//! marked *historical* come from `notes/history/` (the data has no value for them); those
//! marked *tuning* are documented guesses. Each has a black-box measurement to be made in
//! the original (list in `simulation.md`).

use std::f64::consts::{PI, TAU};

use super::params::Propulsion;

/// Gravity in m/s².
pub const G: f64 = 9.81;
/// Seconds to 90 % of the ordered speed from rest under quadratic drag is
/// `TANH_90 / (κ·v)` (atanh 0.9).
pub const TANH_90: f64 = 1.472_219_489_583_220_2;

/// Fraction of the engine power that becomes thrust power (propulsive efficiency; public
/// naval-architecture figure, typical 0.5–0.7). *Tuning.*
pub const PROPULSIVE_EFFICIENCY: f64 = 0.6;
/// Added mass in surge as a fraction of the displacement (typical 5–10 %). *Tuning.*
pub const ADDED_MASS: f64 = 0.1;
/// Time to 90 % speed from rest for units without power data (s). *Tuning.*
pub const DEFAULT_T90: f64 = 90.0;
/// Time constant of the linear (low-speed) drag term (s): makes a stopped ship lose its
/// last knots in minutes instead of hours. *Tuning.*
pub const LINEAR_DRAG_TIME: f64 = 150.0;
/// Rate at which the engines follow a telegraph change (fraction of flank per second).
/// *Tuning.*
pub const THROTTLE_RATE: f64 = 0.2;
/// Speeds below this (m/s) with the engines stopped snap to zero.
pub const REST_SPEED: f64 = 0.005;

/// Hard-over rudder angle (32°). *Historical* (`notes/history/uboat-performance.md`): the
/// Type VIIC turning trials of 1940 use 32° as hard over (machinery limit 33° electric,
/// 35° by hand). Used for every ship (no merchant value found).
pub const MAX_RUDDER: f64 = 32.0 * PI / 180.0;
/// Rudder slew rate (rad/s, 32° in 7.3 s ≈ 4.4°/s). *Historical*
/// (`notes/history/uboat-performance.md`; the only Type VIIC put-in time found, from a table
/// headed astern running).
pub const RUDDER_RATE: f64 = 32.0 / 7.3 * PI / 180.0;
/// Nomoto gain K′ (non-dimensional): steady turn rate r = K′·(u/L)·δ. Tactical diameter at
/// hard over 2L/(K′·δmax) ≈ 4.0 L. *Historical calibration*
/// (`notes/history/uboat-performance.md`): K′ = 0.89 gives the stock Type VIIC (67.4 m)
/// 271 m at hard over, the 1940 trial's 270 m at full speed (230 m at slow: the real circle
/// shrinks a little with speed, the model's does not).
pub const NOMOTO_K: f64 = 0.89;
/// Nomoto time constant T′ (non-dimensional): T = T′·L/u. *Tuning.*
pub const NOMOTO_T: f64 = 1.5;
/// Speed floor (m/s) for the turn time constant, so it stays finite at rest.
pub const MIN_STEER_SPEED: f64 = 0.5;
/// Helmsman: the swing is checked with an angular deceleration of the hard-over rate over
/// this many lag times (turn time constant + rudder travel time); larger = earlier
/// meeting of the swing, less overshoot. *Tuning.*
pub const HELM_LEAD: f64 = 2.0;
/// Helmsman: close to the course the wanted rate is the error over this many lag times.
/// *Tuning.*
pub const HELM_TAIL: f64 = 0.8;
/// Helmsman: extra rudder per unit of turn-rate error (damping). *Tuning.*
pub const HELM_DAMPING: f64 = 2.0;
/// Heading error (rad) below which the helmsman treats the course as reached.
pub const COURSE_DEADBAND: f64 = 1.0e-4;

/// Vertical speed from the ballast alone, at rest (m/s). *Tuning.*
pub const BALLAST_RATE: f64 = 0.25;
/// Equivalent glide angle of the dive planes: vertical speed adds `u·sin(angle)`
/// (8°). *Tuning.*
pub const PLANE_ANGLE: f64 = 8.0 * PI / 180.0;
/// Vertical speed factor during a crash dive (flooding all tanks, planes hard down).
/// *Tuning.*
pub const CRASH_FACTOR: f64 = 1.6;
/// Depth helmsman: ordered vertical speed = depth error / this (s). *Tuning.*
pub const DEPTH_TAU: f64 = 16.0;
/// Lag of the vertical speed behind the ordered one (s); `DEPTH_TAU ≥ 4·VERTICAL_TAU`
/// keeps the approach critically damped. *Tuning.*
pub const VERTICAL_TAU: f64 = 4.0;
/// Reference-point depth (m) below which a submarine counts as submerged (electric
/// propulsion, submerged mass).
pub const SURFACED_TOLERANCE: f64 = 0.5;
/// Time to flood the main ballast tanks for a normal dive (s). *Tuning.*
pub const FLOOD_TIME: f64 = 90.0;
/// Time to flood them in a crash dive (s); with [`CRASH_FACTOR`] it gives the Type VIIC
/// about the manual's 27 s dive time to periscope depth (the original's manual wins; the
/// historical 25–30 s, `notes/history/uboat-performance.md`, agrees). *Tuning.*
pub const FLOOD_TIME_CRASH: f64 = 60.0;
/// Time to blow them on surfacing (s). *Tuning.*
pub const BLOW_TIME: f64 = 20.0;
/// Surfacing aims this far above sea level (m), so the boat reaches it in finite time.
pub const SURFACE_MARGIN: f64 = 1.0;
/// Crash dive ends when the keel is this close to the crash depth (m).
pub const CRASH_REACHED: f64 = 1.0;

/// Largest cosmetic pitch (15°).
pub const MAX_PITCH: f64 = 15.0 * PI / 180.0;
/// Pitch lag (s).
pub const PITCH_TAU: f64 = 3.0;
/// Speed floor (m/s) for the pitch angle from the vertical speed.
pub const PITCH_MIN_SPEED: f64 = 2.0;
/// Heel per unit of lateral acceleration over g in a steady turn. *Tuning.*
pub const HEEL_GAIN: f64 = 1.0;
/// Largest cosmetic roll (10°).
pub const MAX_ROLL: f64 = 10.0 * PI / 180.0;
/// Roll lag (s).
pub const ROLL_TAU: f64 = 4.0;

/// Time for a full battery recharge on the surface (s, 8 h). *Tuning* (no historical
/// Type VIIC figure found; `notes/history/uboat-performance.md`).
pub const RECHARGE_TIME: f64 = 8.0 * 3600.0;

/// Longitudinal dynamics of one plant: per-mass drag `κ·v|v| + λ·v`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedDynamics {
    /// Quadratic coefficient κ (1/m).
    pub kappa: f64,
    /// Linear coefficient λ (1/s).
    pub lambda: f64,
    /// Maximum speed (m/s).
    pub max_speed: f64,
}

impl SpeedDynamics {
    /// From the plant and the mass (kg). With power data, `κ = η·P / (m·(1+a)·v³)`: the
    /// power at flank speed balances the quadratic drag. Without, κ gives
    /// [`DEFAULT_T90`].
    pub fn new(plant: &Propulsion, mass: f64) -> Self {
        let v = plant.max_speed.max(0.0);
        let m = mass * (1.0 + ADDED_MASS);
        let kappa = if plant.power > 0.0 && m > 0.0 && v > 0.1 {
            PROPULSIVE_EFFICIENCY * plant.power / (m * v * v * v)
        } else {
            TANH_90 / (DEFAULT_T90 * v.max(MIN_STEER_SPEED))
        };
        Self {
            kappa,
            lambda: 1.0 / LINEAR_DRAG_TIME,
            max_speed: v,
        }
    }

    /// Drag deceleration per unit mass at speed `v` (signed like `v`).
    pub fn drag(&self, v: f64) -> f64 {
        self.kappa * v * v.abs() + self.lambda * v
    }

    /// Speed after one step of `dt` with the engines at `throttle` (signed fraction of
    /// flank). Thrust balances the drag at `throttle·max_speed`, so that is the steady
    /// speed (propeller thrust ∝ rpm², rpm ∝ telegraph fraction).
    pub fn step(&self, v: f64, throttle: f64, dt: f64) -> f64 {
        let target = throttle * self.max_speed;
        let next = v + (self.drag(target) - self.drag(v)) * dt;
        // Never step across the target (exact for small dt; guards stiff units).
        let next = if (v - target) * (next - target) < 0.0 {
            target
        } else {
            next
        };
        if throttle == 0.0 && next.abs() < REST_SPEED {
            0.0
        } else {
            next
        }
    }
}

/// Moves `value` towards `target` by at most `max_step`.
pub fn approach(value: f64, target: f64, max_step: f64) -> f64 {
    value + (target - value).clamp(-max_step, max_step)
}

/// First-order lag of `value` towards `target` with time constant `tau`.
pub fn lag(value: f64, target: f64, tau: f64, dt: f64) -> f64 {
    value + (target - value) * (dt / tau).min(1.0)
}

/// Heading normalised to [0, 2π).
pub fn wrap_heading(h: f64) -> f64 {
    let w = h.rem_euclid(TAU);
    if w >= TAU { 0.0 } else { w }
}

/// Signed angle from `from` to `to` in (−π, π].
pub fn angle_diff(to: f64, from: f64) -> f64 {
    let d = (to - from).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

/// Nomoto first-order yaw: steady rate per radian of rudder, `K′·u/L` (1/s).
pub fn yaw_gain(speed: f64, length: f64) -> f64 {
    NOMOTO_K * speed / length.max(1.0)
}

/// Nomoto time constant `T′·L/u` (s).
pub fn yaw_time(speed: f64, length: f64) -> f64 {
    NOMOTO_T * length.max(1.0) / speed.abs().max(MIN_STEER_SPEED)
}

/// Turn rate after one step: `T·ṙ + r = K·δ`.
pub fn yaw_step(rate: f64, rudder: f64, speed: f64, length: f64, dt: f64) -> f64 {
    lag(
        rate,
        yaw_gain(speed, length) * rudder,
        yaw_time(speed, length),
        dt,
    )
}

/// The course-keeping helmsman: the rudder angle to order for a heading error `error`
/// (rad, positive = turn to starboard) at turn rate `rate`.
///
/// With the lag time `t` = turn time constant + rudder travel time, it wants the turn
/// rate `min(r_max, √(2·α·|e|), |e|/(HELM_TAIL·t))` towards the course, where `r_max` is
/// the hard-over rate and `α = r_max/(HELM_LEAD·t)` a deceleration the boat can follow
/// (a braking profile: full rudder until the swing must be met), and orders the rudder
/// that gives that rate in steady state plus a damping term on the rate error, so the
/// boat settles on the course without swinging past it.
pub fn helm_rudder(error: f64, rate: f64, speed: f64, length: f64, max_rudder: f64) -> f64 {
    if error.abs() < COURSE_DEADBAND && rate.abs() < 1.0e-5 {
        return 0.0;
    }
    let gain = yaw_gain(speed, length);
    if gain.abs() < 1.0e-6 {
        // Dead in the water: put the rudder over, it bites as soon as there is way on.
        return max_rudder * error.signum();
    }
    let max_rate = gain.abs() * max_rudder;
    let lag = yaw_time(speed, length) + max_rudder / RUDDER_RATE;
    let alpha = max_rate / (HELM_LEAD * lag);
    let size = error.abs();
    let wanted = error.signum()
        * max_rate
            .min((2.0 * alpha * size).sqrt())
            .min(size / (HELM_TAIL * lag));
    ((wanted + HELM_DAMPING * (wanted - rate)) / gain).clamp(-max_rudder, max_rudder)
}

/// Tactical (steady) turning-circle diameter at speed `u` and rudder `δ` (m):
/// `2u/r = 2L/(K′·δ)`, independent of speed.
pub fn turning_diameter(length: f64, rudder: f64) -> f64 {
    2.0 * length / (NOMOTO_K * rudder.abs())
}

/// Largest vertical speed (m/s) at speed `u`: ballast plus dive planes, × crash factor.
pub fn max_vertical_speed(speed: f64, crash: bool) -> f64 {
    let v = BALLAST_RATE + speed.abs() * PLANE_ANGLE.sin();
    if crash { v * CRASH_FACTOR } else { v }
}

/// The depth helmsman: ordered vertical speed (positive = up) for a reference-point depth
/// error `error` (positive = must go deeper). The downward limit scales with the flooded
/// fraction of the main ballast tanks `flood` (a surfaced boat must flood before it can
/// go under).
pub fn depth_rate(error: f64, speed: f64, crash: bool, flood: f64) -> f64 {
    let down = max_vertical_speed(speed, crash) * flood;
    let up = max_vertical_speed(speed, false);
    -(error / DEPTH_TAU).clamp(-up, down)
}
