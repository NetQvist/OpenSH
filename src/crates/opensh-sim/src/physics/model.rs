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
/// Mass a submerged boat moves, as a share of its submerged displacement: the water in the
/// free-flooding casing and tanks moves with it. *Historical*: Type VIIC total about 1070 t
/// against 865 t submerged (`physics-review-submarine.md` item 6).
pub const FREE_FLOODING_MASS: f64 = 1.24;
/// Time to 90 % speed from rest for units without power data (s). *Tuning.*
pub const DEFAULT_T90: f64 = 90.0;
/// Low-speed drag term `κ·u_f·u` (u_f in m/s): proportional to the quadratic coefficient,
/// so it never outweighs the power-derived drag at service speed (5 % on a Liberty ship)
/// but still ends a coast in finite time. *Guess* (`physics-review-ships.md`, "Surge").
pub const LOW_SPEED_DRAG: f64 = 0.3;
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
/// Nomoto gain K′ (non-dimensional) at rest (Froude number 0): steady turn rate
/// r = K′(Fn)·(u/L)·δ with `K′(Fn) = NOMOTO_K / (1 + TURN_FROUDE_SLOPE·Fn)`, so the steady
/// turning diameter `2L·(1 + β·Fn)/(K′₀·δ)` grows with the Froude number `Fn = u/√(g·L)`.
/// *Historical calibration* (`notes/history/uboat-performance.md`, with
/// [`TURN_FROUDE_SLOPE`], [`TURN_SPEED_LOSS`] and [`NOMOTO_T`]): the stock Type VIIC (67.4 m)
/// at hard over turns a 270 m circle entering at flank and 230 m entering at slow, as in
/// the 1940 trials (AK / KF).
pub const NOMOTO_K: f64 = 1.17;
/// Growth of the turning diameter with the Froude number (β above). *Historical
/// calibration* (the VIIC's 270 m at full vs 230 m at slow).
pub const TURN_FROUDE_SLOPE: f64 = 1.15;
/// Speed loss in a turn: an added drag `κ·c·(r·L)²` (κ the plant's quadratic drag
/// coefficient), so a steady turn at drift ratio `L/R` runs at `1/√(1 + c·(L/R)²)` of the
/// straight speed. *Historical calibration*: the VIIC's 1 min 10 s from flank and 2 min 23 s
/// from slow to the reciprocal heading, hard over (with [`NOMOTO_K`]; the source gives no
/// speed in the turn, only that the rpm drops).
pub const TURN_SPEED_LOSS: f64 = 3.0;
/// Nomoto time constant T′ (non-dimensional): T = T′·L/u. *Historical calibration* (time
/// to the reciprocal heading, see [`TURN_SPEED_LOSS`]).
pub const NOMOTO_T: f64 = 1.0;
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

/// Depth helmsman: ordered vertical speed = depth error / this (s). *Tuning.*
pub const DEPTH_TAU: f64 = 16.0;
/// Lag of the vertical speed behind the ordered one (s); `DEPTH_TAU ≥ 4·VERTICAL_TAU`
/// keeps the approach critically damped. *Tuning.*
pub const VERTICAL_TAU: f64 = 4.0;
/// Reference-point depth (m) below which a submarine counts as submerged (electric
/// propulsion, submerged mass).
pub const SURFACED_TOLERANCE: f64 = 0.5;
/// Crash dive ends when the keel is this close to the crash depth (m).
pub const CRASH_REACHED: f64 = 1.0;
/// An ordered depth counts as reached (attention report) within this many metres.
pub const DEPTH_REACHED: f64 = 1.0;

/// Pitch lag behind the planes' order (s). *Tuning.*
pub const PITCH_TAU: f64 = 3.0;
/// Heel per unit of lateral acceleration over g in a steady turn. *Tuning.*
pub const HEEL_GAIN: f64 = 1.0;
/// Largest cosmetic roll (10°).
pub const MAX_ROLL: f64 = 10.0 * PI / 180.0;
/// Roll lag (s).
pub const ROLL_TAU: f64 = 4.0;
/// Largest heel of a surface ship in a turn (*guess*, `physics-review-ships.md`).
pub const MAX_SHIP_HEEL: f64 = 20.0 * PI / 180.0;
/// Inward heel while the rudder leads the turn, share of the outward heel of the rate
/// still to come (*naval architecture, guess*: about −0.2 φ for a few seconds).
pub const INWARD_HEEL: f64 = 0.2;

/// Peukert exponent of the battery. *Historical* (U-570 capacity at the 8 / 5 / 1.5 h
/// rates; `physics-review-submarine.md` item 3).
pub const PEUKERT: f64 = 1.25;
/// Hotel load as a share of the motor rating. *Tuning* (matches the IXC 2 kt / 4 kt
/// endurance ratio).
pub const HOTEL_LOAD: f64 = 0.06;
/// Recharge rate on the bulk charge (share per second): 0 → 80 % in 4.4 h. *Historical*.
pub const CHARGE_RATE: f64 = 0.8 / (4.4 * 3600.0);
/// Above this charge the rate falls with the charge still missing (the slow finish).
pub const CHARGE_TAPER: f64 = 0.8;
/// The finishing rate never falls below this share of [`CHARGE_RATE`], so the battery is
/// full in about 7 h. *Tuning* to the history's 7 h ± 0.5.
pub const CHARGE_FLOOR: f64 = 0.25;

/// Battery drain (share per second) at speed `v`: `(P_e)^k / t_ref` with
/// `P_e = h + (v/v_max)³` and `t_ref` such that the data's endurance (range at its speed)
/// comes out exactly. 0 without endurance data.
pub fn battery_drain(e: &super::params::Endurance, v_max: f64, v: f64) -> f64 {
    if e.range <= 0.0 || e.speed <= 0.0 {
        return 0.0;
    }
    let v_max = if v_max > 0.0 { v_max } else { e.speed };
    let power = |s: f64| {
        let r = (s.abs() / v_max).min(1.5);
        HOTEL_LOAD + r * r * r
    };
    let t_ref = (e.range / e.speed) * power(e.speed).powf(PEUKERT);
    power(v).powf(PEUKERT) / t_ref
}

/// Battery recharge rate (share per second) at charge `soc`: [`CHARGE_RATE`], tapering
/// above [`CHARGE_TAPER`] in proportion to the charge still missing (floor
/// [`CHARGE_FLOOR`]).
pub fn battery_charge(soc: f64) -> f64 {
    let taper = ((1.0 - soc) / (1.0 - CHARGE_TAPER)).clamp(CHARGE_FLOOR, 1.0);
    CHARGE_RATE * taper
}

/// Involuntary speed loss in waves: share of the maximum speed lost per `H_s²/L` (m) in
/// head seas. *Guess*, chosen so that in the strongest mission wind (15 m/s, `H_s` 5 m) a
/// Type VIIC (67 m) loses about a third of its speed head to sea and a 140 m freighter
/// about a sixth (the added resistance of waves grows with the wave height squared and
/// falls with the length).
pub const WAVE_SPEED_LOSS: f64 = 0.9;
/// Largest speed loss in waves (share of the maximum speed).
pub const MAX_WAVE_SPEED_LOSS: f64 = 0.6;
/// Share of the head-sea speed loss left in following seas (beam seas: halfway).
pub const FOLLOWING_SEA_LOSS: f64 = 0.1;

/// Share of the maximum speed a surface hull of `length` keeps heading `heading` (compass
/// radians) in a sea of significant height `hs` (m) whose waves travel along `waves`
/// (world `(x, z)` unit vector; zero = no direction, treated as beam seas):
/// `1 − c·f·H_s²/L` with the heading weight `f` = 1 head to sea, 0.55 abeam, 0.1 running
/// before it ([`WAVE_SPEED_LOSS`]).
pub fn wave_speed_factor(hs: f64, length: f64, heading: f64, waves: glam::DVec2) -> f64 {
    if hs <= 0.0 {
        return 1.0;
    }
    let forward = glam::DVec2::new(heading.sin(), -heading.cos());
    let head = (1.0 - forward.dot(waves)) / 2.0;
    let weight = FOLLOWING_SEA_LOSS + (1.0 - FOLLOWING_SEA_LOSS) * head.clamp(0.0, 1.0);
    let loss = WAVE_SPEED_LOSS * weight * hs * hs / length.max(1.0);
    1.0 - loss.min(MAX_WAVE_SPEED_LOSS)
}

/// Longitudinal dynamics of one plant: per-mass drag `κ·v|v| + λ·v`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedDynamics {
    /// Quadratic coefficient κ (1/m).
    pub kappa: f64,
    /// Linear coefficient λ (1/s): `κ·`[`LOW_SPEED_DRAG`].
    pub lambda: f64,
    /// Maximum speed (m/s).
    pub max_speed: f64,
    /// Astern thrust as a share of the ahead thrust at the same throttle (machinery).
    pub astern: f64,
    /// Turn drag coefficient c ([`TURN_SPEED_LOSS`] by default; per type).
    pub turn_drag: f64,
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
            lambda: kappa * LOW_SPEED_DRAG,
            max_speed: v,
            astern: 1.0,
            turn_drag: TURN_SPEED_LOSS,
        }
    }

    /// The speed whose drag is `drag` (the inverse of [`drag`](Self::drag)).
    pub fn speed_for(&self, drag: f64) -> f64 {
        if self.kappa <= 0.0 {
            return if self.lambda > 0.0 {
                drag / self.lambda
            } else {
                0.0
            };
        }
        let f = drag.abs();
        let s = (-self.lambda + (self.lambda * self.lambda + 4.0 * self.kappa * f).sqrt())
            / (2.0 * self.kappa);
        s * drag.signum()
    }

    /// Thrust per unit mass at throttle `throttle`: the drag at `throttle·max_speed`,
    /// × [`astern`](Self::astern) astern.
    pub fn thrust(&self, throttle: f64) -> f64 {
        let t = self.drag(throttle * self.max_speed);
        if throttle < 0.0 { t * self.astern } else { t }
    }

    /// Drag deceleration per unit mass at speed `v` (signed like `v`).
    pub fn drag(&self, v: f64) -> f64 {
        self.kappa * v * v.abs() + self.lambda * v
    }

    /// Speed after one step of `dt` with the engines at `throttle` (signed fraction of
    /// flank). Thrust balances the drag at `throttle·max_speed`, so that is the steady
    /// speed (propeller thrust ∝ rpm², rpm ∝ telegraph fraction).
    pub fn step(&self, v: f64, throttle: f64, dt: f64) -> f64 {
        self.step_turning(v, throttle, 0.0, 0.0, dt)
    }

    /// Like [`step`](Self::step) while turning at `rate` (rad/s) with hull length `length`:
    /// adds the turn drag `κ·c·(r·L)²` against the motion ([`TURN_SPEED_LOSS`]).
    pub fn step_turning(&self, v: f64, throttle: f64, rate: f64, length: f64, dt: f64) -> f64 {
        let thrust = self.thrust(throttle);
        let target = if throttle < 0.0 && self.astern != 1.0 {
            self.speed_for(thrust)
        } else {
            throttle * self.max_speed
        };
        let sweep = rate * length;
        let turn = self.kappa * self.turn_drag * sweep * sweep * v.signum();
        let turn = if v == 0.0 { 0.0 } else { turn };
        let next = v + (thrust - self.drag(v) - turn) * dt;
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

/// Froude number `|u|/√(g·L)`.
pub fn froude(speed: f64, length: f64) -> f64 {
    speed.abs() / (G * length.max(1.0)).sqrt()
}

/// Speed-dependent Nomoto gain K′ (non-dimensional), see [`NOMOTO_K`].
pub fn nomoto_k(speed: f64, length: f64) -> f64 {
    NOMOTO_K / (1.0 + TURN_FROUDE_SLOPE * froude(speed, length))
}

/// Nomoto first-order yaw: steady rate per radian of rudder, `K′(Fn)·u/L` (1/s).
pub fn yaw_gain(speed: f64, length: f64) -> f64 {
    nomoto_k(speed, length) * speed / length.max(1.0)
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

/// Steady turning-circle diameter (m) at the turning speed `speed` and rudder `δ`:
/// `2u/r = 2L/(K′(Fn)·δ)`. The speed is the one in the turn (lower than the approach speed,
/// see [`TURN_SPEED_LOSS`]).
pub fn turning_diameter_at(length: f64, rudder: f64, speed: f64) -> f64 {
    2.0 * length / (nomoto_k(speed, length) * rudder.abs())
}

/// Steady turning-circle diameter (m) in the low-speed limit (Froude number 0); see
/// [`turning_diameter_at`].
pub fn turning_diameter(length: f64, rudder: f64) -> f64 {
    turning_diameter_at(length, rudder, 0.0)
}

/// Steady speed ratio in a turn at drift ratio `L/R` (turn rate × length / speed):
/// `1/√(1 + c·(L/R)²)` (quadratic drag only).
pub fn turn_speed_ratio(length_over_radius: f64) -> f64 {
    1.0 / (1.0 + TURN_SPEED_LOSS * length_over_radius * length_over_radius).sqrt()
}
