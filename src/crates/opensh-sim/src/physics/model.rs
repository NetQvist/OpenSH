//! The motion model: constants and pure per-tick functions (documented in
//! `documentation/simulation/physics.md`, "Physics").
//!
//! Value sources (precedence: the original's data, then history, then a guess): constants
//! marked *historical* come from `notes/history/` (the data has no value for them); those
//! marked *tuning* are documented guesses. Each has a black-box measurement to be made in
//! the original (list in `documentation/simulation/tuning.md`).

use std::f64::consts::PI;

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
/// against 865 t submerged (`documentation/simulation/physics-review-submarine.md` item 6).
pub const FREE_FLOODING_MASS: f64 = 1.24;
/// Submerged drag of a submarine as a multiple of the power-derived one (the steady speeds
/// are unchanged: the electric thrust scales with it). Observed (2026-12-12): a Type VIIC
/// crash-diving from 10 kt surfaced is down to 6-7 kt within about 10 s of going under
/// (`notes/observed/handling/diving.md`); the power-derived drag alone took over a minute. *Tuning*
/// of the factor to that drop.
pub const SUBMERGED_DRAG: f64 = 6.0;
/// Time to 90 % speed from rest for units without power data (s). *Tuning.*
pub const DEFAULT_T90: f64 = 90.0;
/// Low-speed drag term `κ·u_f·u` (u_f in m/s): proportional to the quadratic coefficient,
/// so it never outweighs the power-derived drag at service speed (5 % on a Liberty ship)
/// but still ends a coast in finite time. *Guess* (`documentation/simulation/physics-review-ships.md`, "Surge").
pub const LOW_SPEED_DRAG: f64 = 0.3;
/// Rate at which a submarine's engines follow a telegraph change (fraction of flank per
/// second): stop to flank in 0.5 s. Observed (2026-12-12): after the crew's answer the
/// telegraph needle swings from stop to flank within a second, and a boat at rest already
/// shows 1 kt 0.5 s after the answer (`notes/observed/handling/orders.md`; was 1.0/s, before that a
/// 0.2/s *tuning*).
pub const THROTTLE_RATE: f64 = 2.0;
/// A submarine's steady speed as a share of the telegraph fraction × the data's flank.
/// *Tuning* to the recorded steady readings of the stock Type VIIC (an agent playing the
/// original stock game and the observer, 2026-12-12, `notes/observed/handling/orders.md`):
/// the readout rounds to whole knots, and all ten steady readings surfaced and submerged
/// fit a speed 0.74-1.3 % under the fraction × flank (ahead standard reads 13, not
/// 0.80 × 17 = 13.6; the map's waypoint labels at standard fit 13.45-13.5 kn).
pub const STEADY_SPEED_SHARE: f64 = 0.99;
/// Constant-power thrust of a submarine's electric motors (submerged): the thrust is the
/// motors' power over the speed, `P_t/max(|u|, u_b)`, no more than at this speed (m/s, the
/// bollard pull); the steady speeds are unchanged (thrust = drag at the ordered speed).
/// *Tuning* (the surfaced value of the first flank observation, kept for the motors: the
/// submerged fits of `notes/observed/handling/diving.md` were made with it).
pub const BOLLARD_SPEED: f64 = 1.7;
/// Thrust of a submarine's diesels (surfaced) below the ordered speed:
/// `T(u_t)·(u_t/max(|u|, u_b))^n` with this `u_b` (m/s) and
/// [`SURFACED_THRUST_EXPONENT`] `n`. *Tuning*, refit (2026-12-12) with [`SURFACED_DRAG`]
/// and [`SURFACED_LOW_SPEED_DRAG`] to the observer's runs on the stock game at 1×, default
/// realism, Type VIIC, 2026-12-12 (`notes/observed/handling/handling-response.md`: ahead flank from a
/// standstill 1 kn at 3 s, 7 at 6 s, 10 at 10 s, 13 at 13 s, 15 at 18 s, 16 at 31 s, then 17;
/// all stop from flank 8 kn at 30 s, 4 at 60 s, 2 at 150 s) and the agent's earlier series
/// (`notes/observed/handling/orders.md`). Was 3.3 m/s with `n` = 1.75 on the power-derived drag
/// alone, which coasted far too long (10 kn at 30 s after all stop).
pub const SURFACED_BOLLARD_SPEED: f64 = 2.3;
/// Exponent `n` of the surfaced thrust law, see [`SURFACED_BOLLARD_SPEED`] (1 = constant
/// power). *Tuning* (was 1.75).
pub const SURFACED_THRUST_EXPONENT: f64 = 1.0;
/// A surfaced submarine's hull drag as a multiple of the power-derived one
/// ([`SpeedDynamics::new`]); the steady speeds are unchanged (the thrust scales with it).
/// *Tuning* to the observer's all-stop coast from flank (the observer's runs on the stock game at
/// 1×, default realism, Type VIIC, 2026-12-12: 8 kn at 30 s, 4 kn at 60 s, still 2 kn at
/// 150 s). The data's power (3 200 hp) and mass (761 t) at [`PROPULSIVE_EFFICIENCY`] give
/// only 0.20 m/s² of drag at flank, and 10 kn 30 s after all stop; the observed coast needs
/// about 0.33 m/s², an efficiency near 1 (`notes/observed/handling/handling-response.md`).
pub const SURFACED_DRAG: f64 = 1.4;
/// The low-speed drag term `u_f` (m/s, see [`LOW_SPEED_DRAG`]) of a surfaced submarine.
/// *Tuning* with [`SURFACED_DRAG`] to the same coast (the slow tail: 4 kn at 60 s, 2 kn at
/// 150 s; the ships' 0.3 m/s left 7 kn at 60 s).
pub const SURFACED_LOW_SPEED_DRAG: f64 = 2.0;
/// Seconds a submarine's electric motors take from no power to full power when they speed
/// up: their power (∝ throttle³) rises by at most 1 / this per second, less what they give
/// at once at the boat's speed (`handling::power_at_once`, as the merchants' ramp).
/// *Tuning* to the observer's runs on the stock game at 1×, default realism, Type VIIC,
/// 2026-12-12: standard to flank at 24 m stays at 6 kn on the gauge for 7 s, then 7 (the
/// motors alone at the telegraph's rate took 4 s); a step settles in 15-30 s. The diesels
/// have no ramp: from a standstill the boat gains 2 kn/s at once.
pub const MOTOR_POWER_RAMP: f64 = 15.0;
/// Speeds below this (m/s) with the engines stopped snap to zero.
pub const REST_SPEED: f64 = 0.005;

/// Hard-over rudder angle of a submarine (40°). Observed (2026-12-12): the rudder readout
/// of a Type VIIC stops at 40 port when put hard over (`notes/observed/handling/orders.md`; was the
/// 1940 trials' 32°, *historical*). The trials' turning circles are kept: [`NOMOTO_K`] is
/// scaled so that 40° turns as the trials' 32° did.
pub const MAX_RUDDER: f64 = 40.0 * PI / 180.0;
/// The hard-over angle of the 1940 Type VIIC turning trials (32°, *historical*,
/// `notes/history/uboat-performance.md`) that [`NOMOTO_K`] was calibrated with.
pub const TRIAL_RUDDER: f64 = 32.0 * PI / 180.0;
/// Rudder slew rate (rad/s, 10°/s). Observed (2026-12-12): hard over and back to
/// amidships both at about 10°/s, 0 to 40° in about 4 s (`notes/observed/handling/orders.md`; was
/// 4.4°/s, *historical*).
pub const RUDDER_RATE: f64 = 9.7 * PI / 180.0;
/// Nomoto gain K′ (non-dimensional) at rest (Froude number 0): steady turn rate
/// r = K′(Fn)·(u/L)·δ with `K′(Fn) = NOMOTO_K / (1 + TURN_FROUDE_SLOPE·Fn)`, so the steady
/// turning diameter `2L·(1 + β·Fn)/(K′₀·δ)` grows with the Froude number `Fn = u/√(g·L)`.
/// *Historical calibration* (`notes/history/uboat-performance.md`, with
/// [`TURN_FROUDE_SLOPE`], [`TURN_SPEED_LOSS`] and [`NOMOTO_T`]): the stock Type VIIC (67.4 m)
/// at hard over turns a 270 m circle entering at flank and 230 m entering at slow, as in
/// the 1940 trials (AK / KF). The calibration (1.17 at the trials' 32°) is rescaled to the
/// observed hard over ([`MAX_RUDDER`]) so that hard over still turns the trials' circles.
pub const NOMOTO_K: f64 = 1.17 * TRIAL_RUDDER / MAX_RUDDER;
/// Growth of the turning diameter with the Froude number (β above). *Historical
/// calibration* (the VIIC's 270 m at full vs 230 m at slow).
pub const TURN_FROUDE_SLOPE: f64 = 1.15;
/// Speed loss in a turn: an added drag `κ·c·(r·L)²` (κ the plant's quadratic drag
/// coefficient), so a steady turn at drift ratio `L/R` runs at `1/√(1 + c·(L/R)²)` of the
/// straight speed. *Historical calibration*: the VIIC's 1 min 10 s from flank and 2 min 23 s
/// from slow to the reciprocal heading, hard over (with [`NOMOTO_K`]; the source gives no
/// speed in the turn, only that the rpm drops). Was 3.0, then 4.0 with the observed
/// surfaced thrust law ([`SURFACED_THRUST_EXPONENT`], 2026-12-12). Now 8.0, *fit* to the
/// observed hard turn (`OpenSHData` wake/turn_flank, an agent playing the original stock
/// game, 2026-12-13: a VIIC at 17 kn, 40° hard over, 14 kn after 10 s, 12 kn from 20 s on;
/// model 14.9 / 12.4 / 12.1 kn at 10 / 20 / 60 s, test `hard_turn_at_flank_loses_speed`).
pub const TURN_SPEED_LOSS: f64 = 8.0;
/// Nomoto time constant T′ (non-dimensional): T = T′·L/u. *Fit* (2026-12-13) with
/// [`TURN_SPEED_LOSS`] to the observed speed loss in the first 10 s of a hard turn; was
/// 1.0 (*historical calibration*, time to the reciprocal heading).
pub const NOMOTO_T: f64 = 0.5;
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
/// Lag of the vertical speed behind the planes' rate (s); `DEPTH_TAU ≥ 4·VERTICAL_TAU`
/// keeps the approach critically damped. *Tuning* (kept with the observed curves of
/// 2026-12-12, `notes/observed/handling/diving.md`).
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
/// Largest heel of a surface ship in a turn (*guess*, `documentation/simulation/physics-review-ships.md`).
pub const MAX_SHIP_HEEL: f64 = 20.0 * PI / 180.0;
/// Inward heel while the rudder leads the turn, share of the outward heel of the rate
/// still to come (*naval architecture, guess*: about −0.2 φ for a few seconds).
pub const INWARD_HEEL: f64 = 0.2;

/// Exponent of the battery drain on the motors' output: the drain grows as
/// `(u / u_ref)^3.1` (`u` = motor throttle × the electric flank speed). Fitted to the observer,
/// 2026-12-12 (stock Type VIIC, rated 80 nm at 4 kn: one-third about 16 h / 68 nm,
/// standard about 5½ h, flank about 2¾ h / 20 nm): power ∝ u³ and nearly no Peukert loss
/// (was 3 × 1.25 with a hotel load, historical; the observer's input wins).
pub const ENDURANCE_EXPONENT: f64 = 3.1;
/// The battery's usable power as a share of the motors' rating at charge `c` (0..1) and
/// battery health `health` (0..1): `health · (2 − c) · c`, full at a full undamaged battery.
/// twoteam/behaviour_spec_two_team.md 1.1 (A): the usable power is about `2·(2 − c)·c` and
/// each of the two battery zones' damage comes off the factor 2, so the battery's health
/// (`DamageState::system_health`, the zones' mean) scales it. `c` is the charge as a share
/// of what the damaged battery holds ([`battery_cap`]): damage cuts the power and the
/// capacity (1.2 (A)).
pub fn battery_power_share(c: f64, health: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    health.clamp(0.0, 1.0) * (2.0 - c) * c
}

/// Share of the rated submerged propeller speed by the battery's usable power share
/// ([`battery_power_share`]; power share, speed share), interpolated linearly between the
/// points. twoteam/behaviour_spec_two_team.md 1.1 (A), no plateau: charge 90 % about 0.99,
/// 75 % 0.96, 60 % 0.89, 50 % about 4/5, 30 % about 0.63, 20 % about 1/2, 10 % under 1/3
/// (0.30, *guess* within "under"), 5 % about 1/6; each point placed at its charge's power
/// share, so a damaged battery reads the same curve (one zone wrecked, power share 0.5:
/// about 0.62 at full charge, as the item gives).
pub const BATTERY_SPEED_CURVE: [(f64, f64); 10] = [
    (0.0, 0.0),
    (0.0975, 1.0 / 6.0),
    (0.19, 0.30),
    (0.36, 0.5),
    (0.51, 0.63),
    (0.75, 0.8),
    (0.84, 0.89),
    (0.9375, 0.96),
    (0.99, 0.99),
    (1.0, 1.0),
];

/// The share of the rated submerged top speed the motors deliver at battery charge `soc`
/// with battery health `health` ([`battery_power_share`], [`BATTERY_SPEED_CURVE`]).
pub fn battery_speed_factor(soc: f64, health: f64) -> f64 {
    let power = battery_power_share(soc, health);
    for w in BATTERY_SPEED_CURVE.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if power <= x1 {
            return y0 + (y1 - y0) * (power - x0) / (x1 - x0);
        }
    }
    1.0
}

/// The most charge (share of the undamaged battery's capacity) a battery at `health` (0..1,
/// the two battery zones' mean) holds: each zone's damage takes up to half of the capacity
/// (twoteam/behaviour_spec_two_team.md 1.2 (A), twoteam/diving_spec_two_team.md 11.2 (A)).
pub fn battery_cap(health: f64) -> f64 {
    health.clamp(0.0, 1.0)
}

/// Recharge rate on the bulk charge (share per second): flat to half in 2 h. The observer,
/// 2026-12-12 (from empty: half in about 2 h, 80 % in about 4 h, full in about 5½ h).
pub const CHARGE_RATE: f64 = 0.5 / (2.0 * 3600.0);
/// Above this charge the rate falls with the charge still missing (the tapering finish).
pub const CHARGE_TAPER: f64 = 0.5;
/// The finishing rate never falls below this share of [`CHARGE_RATE`]: fitted so the
/// battery is full 5½ h after empty (80 % after 3.8 h; the observer, 2026-12-12).
pub const CHARGE_FLOOR: f64 = 0.47;

/// Battery drain (share per second) with the motors driving at the speed equivalent `v`
/// (m/s; the motor throttle × the electric flank speed): `(v / u_ref)^`
/// [`ENDURANCE_EXPONENT`] `/ t_ref`, the data's endurance (`Ranges.Submerged`: range at
/// `u_ref`) coming out exactly. Nothing with the motors stopped; 0 without endurance data.
/// `v` is capped at 1.5 × `v_max`.
pub fn battery_drain(e: &super::params::Endurance, v_max: f64, v: f64) -> f64 {
    if e.range <= 0.0 || e.speed <= 0.0 {
        return 0.0;
    }
    let v_max = if v_max > 0.0 { v_max } else { e.speed };
    let v = v.abs().min(1.5 * v_max);
    let t_ref = e.range / e.speed;
    (v / e.speed).powf(ENDURANCE_EXPONENT) / t_ref
}

/// The motors' drain with a data set's electric floor (share per second): while the electric
/// screws turn at all (`motors` > 0, [`battery_drain`]), the first screw draws at least
/// `watts`, the others their own need, so with `screws` screws turning equally the drain is
/// `max(floor, motors / n) + motors · (n − 1) / n`; nothing while they stand.
/// twoteam/behaviour_spec_two_team.md 1.2 (A): the packs' patch raises the drain to at least
/// about 22 kW whenever the electric screws turn, with two screws 22 kW plus the second
/// screw's own need; stock has no floor. The floor's share comes from the battery's
/// capacity, which the data's submerged range sets ([`battery_drain`]): the motors' rated
/// power (`Propulsion::power`, the data's `E_propulsion` `eng_power`) at the electric flank
/// speed drains [`battery_drain`] of the battery per second, so `watts` drain
/// `watts / power` of that. Without power or endurance data, or `watts` 0: `motors`.
pub fn electric_floor_drain(
    e: &super::params::Endurance,
    electric_power: f64,
    v_max: f64,
    screws: u32,
    motors: f64,
    watts: f64,
) -> f64 {
    if motors <= 0.0 || watts <= 0.0 || electric_power <= 0.0 || v_max <= 0.0 {
        return motors.max(0.0);
    }
    let floor = watts / electric_power * battery_drain(e, v_max, v_max);
    let n = f64::from(screws.max(1));
    let each = motors / n;
    floor.max(each) + each * (n - 1.0)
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
    /// Steady astern speed as a share of the ahead speed at the same throttle; 0 = none
    /// (the astern thrust follows [`astern`](Self::astern)). Submarines:
    /// [`SUBMARINE_ASTERN_SPEED`](super::handling::SUBMARINE_ASTERN_SPEED).
    pub astern_speed: f64,
    /// Turn drag coefficient c ([`TURN_SPEED_LOSS`] by default; per type).
    pub turn_drag: f64,
    /// Constant-power thrust below the ordered speed, capped at this speed (m/s; the
    /// bollard pull, [`BOLLARD_SPEED`] for submarines); 0 = thrust ∝ rpm² (ships).
    pub bollard: f64,
    /// The bollard speed scales with the ordered speed (`bollard` is then the one at flank):
    /// every order pulls the same multiple of its steady thrust from rest.
    pub bollard_follows_order: bool,
    /// Exponent of the thrust law below the ordered speed (1 = constant power; see
    /// [`thrust_at`](Self::thrust_at) and [`SURFACED_THRUST_EXPONENT`]).
    pub thrust_exponent: f64,
    /// Share of the thrust the screws give (0..1; 1 by default): a submarine's plant at part
    /// power in the changeover, or screws out of the water.
    pub thrust_share: f64,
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
            astern_speed: 0.0,
            turn_drag: TURN_SPEED_LOSS,
            bollard: 0.0,
            bollard_follows_order: false,
            thrust_exponent: 1.0,
            thrust_share: 1.0,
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
    /// × [`astern`](Self::astern) astern, or the drag at the
    /// [`astern_speed`](Self::astern_speed) share of it.
    pub fn thrust(&self, throttle: f64) -> f64 {
        if throttle < 0.0 && self.astern_speed > 0.0 {
            return self.drag(self.ordered(throttle));
        }
        let t = self.drag(throttle * self.max_speed);
        if throttle < 0.0 { t * self.astern } else { t }
    }

    /// The steady speed the throttle aims at when it is set by speed: `throttle·max_speed`,
    /// × [`astern_speed`](Self::astern_speed) astern when that is set.
    fn ordered(&self, throttle: f64) -> f64 {
        if throttle < 0.0 && self.astern_speed > 0.0 {
            throttle * self.max_speed * self.astern_speed
        } else {
            throttle * self.max_speed
        }
    }

    /// Thrust per unit mass at throttle `throttle` and speed `v`. With a
    /// [`bollard`](Self::bollard) speed the thrust grows below the ordered speed:
    /// `thrust(throttle)·(|v_t|/max(|v|, u_b))^n` (`n` the
    /// [`thrust_exponent`](Self::thrust_exponent); 1 = constant power) while `|v| < |v_t|`
    /// in the same direction (the full [`thrust`](Self::thrust) at and above it, so the
    /// steady speed is unchanged); without, [`thrust`](Self::thrust).
    pub fn thrust_at(&self, throttle: f64, v: f64) -> f64 {
        let t = self.thrust(throttle);
        let ordered = self.ordered(throttle).abs();
        let bollard = if self.bollard_follows_order && self.max_speed > 0.0 {
            self.bollard * ordered / self.max_speed
        } else {
            self.bollard
        };
        if bollard <= 0.0 || ordered <= bollard {
            return t;
        }
        let along = if v * throttle > 0.0 { v.abs() } else { 0.0 };
        if along >= ordered {
            return t;
        }
        let ratio = ordered / along.max(bollard);
        // An exponent of 1 gives exactly `t * ratio` (`powf(1)` is the identity).
        t * ratio.powf(self.thrust_exponent)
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
    #[expect(
        clippy::float_cmp,
        reason = "an astern factor of exactly 1 is the neutral one"
    )]
    pub fn step_turning(&self, v: f64, throttle: f64, rate: f64, length: f64, dt: f64) -> f64 {
        let thrust = self.thrust_at(throttle, v) * self.thrust_share.clamp(0.0, 1.0);
        let target = if throttle < 0.0 && self.astern_speed > 0.0 {
            self.ordered(throttle)
        } else if throttle < 0.0 && self.astern != 1.0 {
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

/// Strength of the screws' wash when they turn astern, as a share of the ahead wash at the
/// same throttle. *Guess*; the observer (2026-12-12): astern the wash runs the other way and
/// is weaker, the rudder feels mushy and at times reversed.
pub const ASTERN_WASH: f64 = 0.5;

/// Wash speed of the screws over the rudder and stern planes (m/s, signed): the speed they
/// drive for, `throttle × max_speed` (the plant's current maximum: 0 on a flat battery),
/// × [`ASTERN_WASH`] astern. It follows the revolutions, not the hull's speed: ringing up
/// more revolutions gives the rudder and stern planes flow at once (the observer,
/// 2026-12-12). In steady running ahead it equals the speed through the water.
pub fn wash_speed(throttle: f64, max_speed: f64) -> f64 {
    let driven = throttle * max_speed;
    if driven < 0.0 {
        driven * ASTERN_WASH
    } else {
        driven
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

/// Signed angle from `from` to `to` in (−π, π]: `angle_diff(to, from)`.
pub use opensh_core::angle::angle_diff;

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
