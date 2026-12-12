//! Per-type handling: machinery response and turning (`documentation/physics-review-ships.md`,
//! "Surge" and "Yaw"; `documentation/simulation.md`, "Physics").
//!
//! The data has no manoeuvring values (`Rudders.drag` and `drag.LR` are the same for every
//! stock ship), so the machinery and the turning come from history by type (cfg
//! `UnitType`). Submarines keep the Type VIIC calibration (surfaced trials) and get their
//! own submerged gain law.

use std::f64::consts::PI;

use super::model;
use super::params::{KNOT, ShipParams, SubmarineParams};

/// The kind of main machinery (not in the data; from the class's type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Machinery {
    /// Triple-expansion steam (tramps, Liberty ships, corvettes, frigates).
    TripleExpansion,
    /// Geared steam turbines (destroyers, cruisers, battleships, liners).
    Turbine,
    /// Turbo-electric (T2 tankers).
    TurboElectric,
    /// Diesel (motor ships, small craft).
    Diesel,
    /// Submarine diesel-electric plant (diesels surfaced, motors submerged).
    Submarine,
}

impl Machinery {
    /// Rate at which the throttle follows the telegraph (fraction of flank per second).
    /// *Guess / naval architecture* (`physics-review-ships.md`, machinery table); the
    /// submarine's is observed ([`model::THROTTLE_RATE`], 2026-12-12).
    pub fn throttle_rate(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 0.10,
            Machinery::Turbine => 0.05,
            Machinery::TurboElectric | Machinery::Diesel => 0.08,
            Machinery::Submarine => model::THROTTLE_RATE,
        }
    }

    /// Thrust at rest as a multiple of the thrust at the ordered speed, for the same
    /// throttle (surface ships; the static or bollard thrust ratio). Below the ordered
    /// speed the thrust follows the constant-power law of
    /// [`SpeedDynamics::thrust_at`](super::model::SpeedDynamics::thrust_at) with the
    /// bollard speed `max_speed / ratio`; 1 = thrust ∝ rpm² only. Steam plants: *tuning*
    /// to the observation (by an agent playing the original stock game, 2026-12-12,
    /// `notes/observed/sinking.md`) of an alerted stock C2 that made 7 kn 60 s after
    /// starting from a stop (2.0 gives 6.9 kn; the rpm² law alone 3.5 kn); turbines and
    /// turbo-electric drives keep the same (*guess*: both give high torque at low rpm).
    /// Diesels 1 (*guess*: torque-limited, no gain at low speed). Submarines have their
    /// own observed law (`model::SURFACED_BOLLARD_SPEED`).
    pub fn static_thrust_ratio(self) -> f64 {
        match self {
            Machinery::TripleExpansion | Machinery::Turbine | Machinery::TurboElectric => 2.0,
            Machinery::Diesel | Machinery::Submarine => 1.0,
        }
    }

    /// Dead time (s) at stop when the engines reverse. *Guess* (turbines: history, 90 s
    /// to half astern from 14 kt on a cruiser); electric motors reverse at once.
    pub fn reverse_time(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 10.0,
            Machinery::Turbine => 30.0,
            Machinery::TurboElectric => 15.0,
            Machinery::Diesel => 20.0,
            Machinery::Submarine => 0.0,
        }
    }
}

/// Seconds a merchant's plant takes to go from no power to full power when it speeds up
/// (the boilers' firing and steam pressure follow the order; the engine room opens up
/// gradually): the throttle's power (∝ rpm³) may rise by at most 1 / this per second.
/// *Tuning* to the owner's rule of thumb (the owner, 2026-12-12, from play: a convoy
/// visibly picks up within 1–2 min but reaches full speed only after 3–5 min, longer for
/// big tankers; 7 to 10 kn in 30 s looks wrong) and the observation (by an agent playing
/// the original stock game, 2026-12-12, `notes/observed/sinking.md`) of an alerted stock
/// C2 that made 7 kn 60 s after a stop. Low powers come quickly (from a stop the rpm
/// follows the machinery's own rate at first), the last knots slowly. Warships are not
/// limited (their plants were built to manoeuvre).
pub const MERCHANT_POWER_RAMP: f64 = 240.0;
/// Share of full power a merchant's plant gives at once at `speed` (top speed
/// `max_speed`): `1 − speed / max_speed`. Slow, the engine needs little power for its full
/// torque (the steam already raised gives it, the static thrust law limits it); towards
/// top speed it needs the full power, which follows [`MERCHANT_POWER_RAMP`]. *Tuning*, as
/// the ramp (keeps the observed C2 start from a stop).
pub fn power_at_once(speed: f64, max_speed: f64) -> f64 {
    if max_speed <= 0.0 {
        return 1.0;
    }
    (1.0 - speed.abs() / max_speed).clamp(0.0, 1.0)
}

/// The power ramp of a surface ship's plant ([`MERCHANT_POWER_RAMP`] for merchants, cfg
/// `UnitType` 100–105; `None` for the rest).
pub fn power_ramp(p: &ShipParams) -> Option<f64> {
    p.is_merchant().then_some(MERCHANT_POWER_RAMP)
}

impl Machinery {
    /// Astern thrust as a share of the ahead thrust at the same rpm fraction. *Guess*
    /// (turbines weak astern: history); the submarine's is [`SUBMARINE_ASTERN`].
    pub fn astern_factor(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 0.8,
            Machinery::Turbine => 0.5,
            Machinery::TurboElectric | Machinery::Diesel => 0.7,
            Machinery::Submarine => SUBMARINE_ASTERN,
        }
    }
}

/// A submarine's astern thrust as a share of the ahead thrust at the same telegraph
/// fraction. *Tuning* to the owner's runs on the stock game at 1×, default realism, Type
/// VIIC, 2026-12-12 (`notes/observed/handling-response.md`): Back full (data −0.53 of
/// 17 kn) makes 7 kn and Back emergency (−0.66) 9 kn, both about 0.8 of the data's
/// fraction; with the surfaced drag and thrust laws that is 0.54 of the thrust (model 7.1
/// and 8.9 kn). Was 1.0 (*guess*).
pub const SUBMARINE_ASTERN: f64 = 0.54;

/// The stock Type VIIC's data values that anchor [`SubmarineHandling`]: with them every
/// derived term equals the constant it replaces, so the VIIC keeps its observed and
/// historical fits (`documentation/simulation.md`, "Per-boat handling").
pub mod anchor {
    use super::KNOT;

    // The `.sim` holds f32 values; the anchors are those values exactly.

    /// `Rudders.drag` (0.05).
    pub const RUDDER_DRAG: f64 = 0.05_f32 as f64;
    /// `Front_diveplane.drag` + `Rear_diveplane.drag` (0.025 each).
    pub const PLANE_DRAG: f64 = 2.0 * (0.025_f32 as f64);
    /// `Submerged.drag.LR` / `Surfaced.drag.LR` (0.2 / 0.3).
    pub const DRAG_RATIO: f64 = (0.2_f32 as f64) / (0.3_f32 as f64);
    /// Surfaced flank speed (m/s; cfg and `.sim` 17.0 kt).
    pub const SURFACED_SPEED: f64 = 17.0 * KNOT;
    /// The museum's dive time (s; English museum log, 27 sec).
    pub const DIVE_TIME: f64 = 27.0;
    /// Surfaced mass (kg; `Surfaced.displacement` 761 t).
    pub const MASS: f64 = 761.0e3;
    /// Length (m; cfg 67.4).
    pub const LENGTH: f64 = 67.4;
    /// Submerged flank speed (m/s; `E_propulsion.max_speed` 7.6 kt).
    pub const SUBMERGED_SPEED: f64 = (7.6_f32 as f64) * KNOT;
    /// Seconds to flood the main tanks per second of `reserve / ManBT_flood_speed`:
    /// the VIIC's 104 t / 10 000 = 10.4 s against the fitted 13 s
    /// ([`super::super::vertical::FLOOD_TIME`]).
    pub const FLOOD_RATIO: f64 = 13.0 / 10.4;
}

/// Authority of a control surface with no propeller wash over it, from the owner
/// (2026-12-12): without the wash a boat turns about 20 times worse; the stern planes
/// lose it the same way (the bow planes do not). The data's `prop_fact` 0.05 of the
/// rudders and stern planes of the playable boats matches it and is used where present.
pub const NO_WASH_AUTHORITY: f64 = 0.05_f32 as f64;

/// Shortest and longest main-tank flood time from the data (s). *Guess* (keeps odd data
/// within reason; the three sets' boats lie within 5-48 s, the mods' Type XXIII's museum
/// 9 s would give less than 0).
const FLOOD_TIME_RANGE: (f64, f64) = (4.0, 60.0);
/// Main-tank flood time per second of the museum's dive time above the VIIC's 27 s:
/// `T_f = T_VIIC + 2.3·(t_museum − 27 s)` (`T_VIIC` = [`super::vertical::FLOOD_TIME`], 13 s). *Fit* to the crash dives from flank of a Type IXC
/// (museum 37 s; best flood time 35 s, depth within 3.6 m over 75 s) and a Type IIA (35 s;
/// best 30 s, within 4.1 m) observed by an agent playing the original stock game
/// (2026-12-12), with the VIIC's then observed 10 s: three boats, two parameters (refit
/// 2026-12-12 with the VIIC's 13 s from the owner's runs: IXC 38 s and IIA 33 s, both
/// within 0.4 m of the observed depth at 75 s, test `real_handling_response_crash_dive`;
/// refit 2026-12-13 to 2.3 under the keel datum, the owner's figures of that day: IXC 36 s
/// and IIA 31.4 s, within 1.5 m of the owner's 45-46 m at 75 s and within 3.7 / 5.3 m of
/// the agent's series, `real_handling_observed_classes`; 2.5 left the IIA's series 6.6 m
/// off, the IIA now reading 1.2 m shallower throughout); the museum time
/// reads as about 23 s of other phases plus 0.4 × the flood time. The tanks' own data
/// (`reserve / ManBT_flood_speed`) predicts 8 s and 15 s for these two, far from the fit.
pub const FLOOD_PER_DIVE_SECOND: f64 = 2.3;
/// Range of the submerged drag factor relative to the VIIC's. *Guess* (the same purpose).
const SUBMERGED_DRAG_RANGE: (f64, f64) = (0.25, 4.0);
/// Rudder flow (m/s) a kick of the screws gives a boat at rest or nearly so: the turn rate
/// then is that of the boat under way at this speed (about 3 kt). *Guess* of the size; the
/// effect is the owner's (2026-12-12).
pub const KICK_SPEED: f64 = 1.5;
/// Range of the yaw inertia factor. *Guess* (the same purpose).
const INERTIA_RANGE: (f64, f64) = (0.25, 4.0);

/// A submarine's handling terms derived from its own `.sim`/`.cfg` at load
/// (`data::load_entry`), anchored on the stock Type VIIC ([`anchor`]): the VIIC's values
/// give exactly the calibrated constants of `model` and `vertical`. A value missing from
/// the data (mod AI boats with a bare `unit_Ship` tree, synthetic test classes) keeps the
/// VIIC's term. One code path for every boat; the scaling laws are *guesses* unless noted
/// (`documentation/open-values.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmarineHandling {
    /// Rudder gain: multiplies the Nomoto gain K′ surfaced and submerged.
    /// `Rudders.drag / 0.05` (*guess*: the data's rudder coefficient as the rudder's
    /// share of the turning moment; the length enters through `K′·u/L`).
    pub rudder_gain: f64,
    /// Rudder authority with no propeller wash (share; 1 = no wash term). `Rudders.prop_fact`
    /// when in (0, 1] (*Likely*: 0.05, matching the owner's "20 times worse", 2026-12-12);
    /// 0 in the data = no wash term.
    pub rudder_no_wash: f64,
    /// Plane gain: multiplies the path angle the planes can hold at a speed.
    /// (`Front_diveplane.drag + Rear_diveplane.drag`) / 0.05 (*guess*, as the rudder).
    pub plane_gain: f64,
    /// The stern planes' share of the planes' authority (`Rear_diveplane.drag` over the
    /// sum; 0.5 without data).
    pub stern_share: f64,
    /// Stern-plane authority with no propeller wash (`Rear_diveplane.prop_fact`, as
    /// [`rudder_no_wash`](Self::rudder_no_wash)); the bow planes have no wash term
    /// (`Front_diveplane.prop_fact` is 0 in every file).
    pub stern_no_wash: f64,
    /// Surfaced bollard speed of the thrust law (m/s): [`model::SURFACED_BOLLARD_SPEED`] ×
    /// surfaced flank / 17 kt (*guess*: the same thrust curve over the speed range).
    pub surfaced_bollard: f64,
    /// Submerged bollard speed (m/s): [`model::BOLLARD_SPEED`] × submerged flank / 7.6 kt
    /// (*guess*, as above).
    pub submerged_bollard: f64,
    /// Submerged drag factor on the power-derived drag: [`model::SUBMERGED_DRAG`] ×
    /// (`Submerged.drag.LR / Surfaced.drag.LR`) / (0.2 / 0.3), within 0.25-4 × the VIIC's
    /// (*guess*: how much more the hull drags under water than on the surface).
    pub submerged_drag: f64,
    /// Yaw and pitch inertia against the VIIC's: (mass / 761 t) × (67.4 m / length), within
    /// 0.25-4 (*guess*: inertia ∝ m·L², the rudder's and planes' moments ∝ L, the length's
    /// own share already in `T = T′·L/u`). Multiplies the Nomoto time constant T′ and
    /// divides the planes' pitch rate (never above the VIIC's): big boats are heavier to
    /// swing (the owner, 2026-12-12).
    pub yaw_inertia: f64,
    /// Main-tank flood time (s): from the museum's dive time (game data) by
    /// [`FLOOD_PER_DIVE_SECOND`] (fit to the observed IXC and IIA), else
    /// [`vertical::FLOOD_TIME`](super::vertical::FLOOD_TIME) × (reserve /
    /// `ManBT_flood_speed`) / (104 t / 10 000) (the VIIC's 104 000 kg / 10 000 = 10.4 s
    /// against the fitted 13 s; *guess* for other boats), within 4-60 s.
    pub flood_time: f64,
}

impl Default for SubmarineHandling {
    fn default() -> Self {
        Self::VIIC
    }
}

impl SubmarineHandling {
    /// The anchor: the calibrated constants unchanged (the stock VIIC).
    pub const VIIC: SubmarineHandling = SubmarineHandling {
        rudder_gain: 1.0,
        rudder_no_wash: NO_WASH_AUTHORITY,
        plane_gain: 1.0,
        stern_share: 0.5,
        stern_no_wash: NO_WASH_AUTHORITY,
        surfaced_bollard: model::SURFACED_BOLLARD_SPEED,
        submerged_bollard: model::BOLLARD_SPEED,
        submerged_drag: model::SUBMERGED_DRAG,
        yaw_inertia: 1.0,
        flood_time: super::vertical::FLOOD_TIME,
    };

    /// The terms from a boat's loaded parameters (the raw `.sim` values in `p`).
    pub fn derive(p: &SubmarineParams) -> Self {
        let a = Self::VIIC;
        let ship = &p.ship;
        let ratio = |value: f64, reference: f64| (value > 0.0).then(|| value / reference);
        let no_wash = |prop_fact: f64, fallback: f64| {
            if prop_fact > 0.0 && prop_fact <= 1.0 {
                prop_fact
            } else if prop_fact == 0.0 {
                fallback
            } else {
                NO_WASH_AUTHORITY
            }
        };
        let [front, rear] = p.dive_plane_drag;
        let planes = front.max(0.0) + rear.max(0.0);
        let drag_ratio = (ship.drag_surfaced.lr > 0.0 && ship.drag_submerged.lr > 0.0)
            .then(|| ship.drag_submerged.lr / ship.drag_surfaced.lr / anchor::DRAG_RATIO);
        let reserve = p.submerged_mass - ship.mass;
        // The museum's dive time first (game data), else the tanks' size over their
        // flood rate.
        let museum = p
            .museum_dive_time
            .filter(|t| *t > 0.0)
            .map(|t| a.flood_time + FLOOD_PER_DIVE_SECOND * (t - anchor::DIVE_TIME));
        let tanks = (reserve > 0.0 && p.ballast_flood_speed > 0.0)
            .then(|| reserve / p.ballast_flood_speed * anchor::FLOOD_RATIO);
        let flood = museum
            .or(tanks)
            .map(|t| t.clamp(FLOOD_TIME_RANGE.0, FLOOD_TIME_RANGE.1));
        // A boat with no plane data keeps the VIIC's wash terms; with data, 0 = no term.
        let has_planes = planes > 0.0;
        Self {
            rudder_gain: ratio(ship.rudder_drag, anchor::RUDDER_DRAG).unwrap_or(1.0),
            rudder_no_wash: if ship.rudder_drag > 0.0 {
                no_wash(ship.rudder_prop_fact, 1.0)
            } else {
                a.rudder_no_wash
            },
            plane_gain: ratio(planes, anchor::PLANE_DRAG).unwrap_or(1.0),
            stern_share: if has_planes {
                rear.max(0.0) / planes
            } else {
                a.stern_share
            },
            stern_no_wash: if has_planes {
                no_wash(p.dive_plane_prop_fact[1], 1.0)
            } else {
                a.stern_no_wash
            },
            surfaced_bollard: ratio(ship.max_speed(), anchor::SURFACED_SPEED)
                .map_or(a.surfaced_bollard, |r| a.surfaced_bollard * r),
            submerged_bollard: ratio(p.electric.max_speed, anchor::SUBMERGED_SPEED)
                .map_or(a.submerged_bollard, |r| a.submerged_bollard * r),
            submerged_drag: drag_ratio.map_or(a.submerged_drag, |r| {
                a.submerged_drag * r.clamp(SUBMERGED_DRAG_RANGE.0, SUBMERGED_DRAG_RANGE.1)
            }),
            yaw_inertia: if ship.mass > 0.0 && ship.hull.length > 0.0 {
                (ship.mass / anchor::MASS * anchor::LENGTH / ship.hull.length)
                    .clamp(INERTIA_RANGE.0, INERTIA_RANGE.1)
            } else {
                1.0
            },
            flood_time: flood.unwrap_or(a.flood_time),
        }
    }

    /// Squared flow over a control surface behind the screws (m²/s², signed like the
    /// flow; the owner, 2026-12-12): the hull's flow `s·u|u|` plus the screws' wash
    /// `(1 − s)·w|w|`, `s` the surface's no-wash share, `u` the speed through the water and
    /// `w` the wash speed ([`model::wash_speed`]). Steady running ahead (`w = u`) gives
    /// exactly `u|u|`; with the screws stopped `s·u|u|` (a twentieth); kicked from rest
    /// `(1 − s)·w²`; astern thrust adds a weaker wash the other way.
    pub fn behind_screws(no_wash: f64, u: f64, wash: f64) -> f64 {
        if no_wash >= 1.0 || u == wash {
            return u * u.abs();
        }
        no_wash * u * u.abs() + (1.0 - no_wash) * wash * wash.abs()
    }

    /// The rudder's flow as Nomoto sees it: `(drive, response)` (m/s). The steady turn
    /// rate is `K′·drive/L·δ` and the time constant `T′·L/response`.
    ///
    /// The rudder's force goes with the squared flow `q` ([`behind_screws`](Self::behind_screws));
    /// the hull's yaw damping with its speed through the water, so `drive = q/max(|u|,
    /// 0.5 m/s)`: `u` in steady running, a twentieth of it coasting on stopped screws,
    /// weaker and reversed with the screws astern while she runs ahead. It never exceeds
    /// the hull's own speed, or [`KICK_SPEED`] (no more than `√|q|`) at low speed: a kick
    /// ahead swings a boat at rest, while in a steady turn (hull slower than the wash) the
    /// calibrated turn is unchanged. The response uses the larger of `|u|` and `√|q|`:
    /// ringing up revolutions makes the stern answer at once (the owner, 2026-12-12).
    pub fn rudder_flow(&self, u: f64, wash: f64) -> (f64, f64) {
        if self.rudder_no_wash >= 1.0 || u == wash {
            return (u, u.abs());
        }
        let q = Self::behind_screws(self.rudder_no_wash, u, wash);
        let root = q.abs().sqrt();
        let cap = u.abs().max(KICK_SPEED.min(root));
        let drive = q.signum() * (q.abs() / u.abs().max(model::MIN_STEER_SPEED)).min(cap);
        (drive, u.abs().max(root))
    }

    /// Squared flow the planes work with (m²/s², ≥ 0, × [`plane_gain`](Self::plane_gain)):
    /// the stern planes' share of [`behind_screws`](Self::behind_screws) plus, when
    /// `bow_out` (submerged; folded on the surface), the bow planes' share of the hull's
    /// own `u²` (they sit far forward, outside the wash; the owner, 2026-12-12). Steady
    /// running ahead submerged gives `u²` for the VIIC.
    pub fn plane_flow(&self, u: f64, wash: f64, bow_out: bool) -> f64 {
        let stern = Self::behind_screws(self.stern_no_wash, u, wash).abs();
        let bow = if bow_out { u * u } else { 0.0 };
        self.plane_gain * ((1.0 - self.stern_share) * bow + self.stern_share * stern)
    }

    /// The boat's turning [`Handling`] at speed `u` and wash speed `wash`, with hard-over
    /// rudder `max_rudder` (rad): [`Handling::SUBMARINE`] with the gains × the rudder gain,
    /// the time constant × the yaw inertia and the rudder's flow
    /// ([`rudder_flow`](Self::rudder_flow)).
    pub fn turning(&self, max_rudder: f64, u: f64, wash: f64) -> Handling {
        let g = self.rudder_gain;
        let base = Handling::SUBMARINE;
        Handling {
            max_rudder,
            nomoto_k: base.nomoto_k * g,
            submerged: base.submerged.map(|(k0, beta)| (k0 * g, beta)),
            nomoto_t: base.nomoto_t * self.yaw_inertia,
            flow: Some(self.rudder_flow(u, wash)),
            ..base
        }
    }
}

/// Turning and machinery of one hull.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handling {
    /// Main machinery.
    pub machinery: Machinery,
    /// Nomoto gain K′ at Froude number 0.
    pub nomoto_k: f64,
    /// Growth of the turning diameter with the Froude number (β; 0 for ships, whose
    /// [`Handling::rate_cap`] does that job).
    pub froude_slope: f64,
    /// Largest turn rate at hard over (rad/s), if the type has one.
    pub rate_cap: Option<f64>,
    /// Nomoto time constant T′ (T = T′·L/u).
    pub nomoto_t: f64,
    /// Hard-over rudder (rad).
    pub max_rudder: f64,
    /// Rudder slew rate (rad/s).
    pub rudder_rate: f64,
    /// Speed loss in a turn: the turn drag `κ·c·(r·L)²`.
    pub turn_drag: f64,
    /// Submerged gain law `K′ = k₀/(1 + β·u_kt)` (submarines): (k₀, β per knot).
    pub submerged: Option<(f64, f64)>,
    /// The rudder's `(drive, response)` flow speeds (m/s) when they differ from the speed
    /// through the water (submarines: hull flow plus the screws' wash,
    /// [`SubmarineHandling::rudder_flow`]); `None` = the speed (ships).
    pub flow: Option<(f64, f64)>,
}

/// Submerged Nomoto gain at rest (*historical calibration*: Type VIIC submerged circles at
/// 32°, port, 280 m at 8 kt and 180 m at 1.5 kt, `notes/history/uboat-performance.md`;
/// `physics-review-submarine.md` item 5), rescaled from the trials' 32° to the observed
/// 40° hard over ([`model::MAX_RUDDER`], observed 2026-12-12) so hard over keeps the circles.
pub const SUBMERGED_NOMOTO_K: f64 = 1.54 * model::TRIAL_RUDDER / model::MAX_RUDDER;
/// Fall of the submerged gain per knot (same calibration).
pub const SUBMERGED_GAIN_SLOPE: f64 = 0.098;

const DEG: f64 = PI / 180.0;

/// One row of the per-type turning table (`physics-review-ships.md`, "Yaw").
struct TypeRow {
    machinery: Machinery,
    /// Hard-over steady diameter at low speed in lengths.
    d_min: f64,
    /// Turn-rate cap at hard over (°/s).
    rate_cap: Option<f64>,
    /// Hard-over rudder (°).
    rudder: f64,
    /// Rudder rate (°/s).
    rudder_rate: f64,
    /// T′.
    nomoto_t: f64,
}

/// The type table: *history* where `physics-review-ships.md` cites it (merchants 3–4 L,
/// destroyers 3.3 L at 15 kt and about 7.6 L at 30 kt, battleships 2.6–2.8 L), else
/// *guess*; turn drag c = 5 for every ship (*guess*).
fn type_row(p: &ShipParams) -> TypeRow {
    use Machinery::*;
    let row = |machinery, d_min, rate_cap, rudder_rate, nomoto_t| TypeRow {
        machinery,
        d_min,
        rate_cap,
        rudder: 35.0,
        rudder_rate,
        nomoto_t,
    };
    match p.unit_type {
        // Patrol craft (small diesel craft).
        0 => row(Diesel, 3.0, Some(5.0), 3.0, 1.5),
        // Corvette, frigate, minesweeper, minelayer / minor warship.
        1 | 2 | 5 | 12 => row(TripleExpansion, 3.0, Some(5.0), 3.0, 1.5),
        // Destroyer escort, destroyer.
        3 | 4 => row(Turbine, 3.3, Some(1.9), 3.0, 1.5),
        // Light and heavy cruisers.
        6 | 7 => row(Turbine, 3.5, Some(1.5), 3.0, 1.7),
        // Carriers, battlecruiser, battleship.
        8..=11 => row(Turbine, 2.7, Some(2.2), 2.5, 2.0),
        // Auxiliary cruiser (converted liner), troop transport (liner).
        13 | 103 => row(Turbine, 4.0, None, 2.5, 2.0),
        // Tanker (T2: turbo-electric).
        101 => row(TurboElectric, 3.4, None, 2.3, 3.0),
        // Cargo, replenishment, coastal, environmental, unknown: slow merchant.
        _ => row(TripleExpansion, 3.5, None, 2.3, 2.0),
    }
}

impl Handling {
    /// The Type VIIC calibration used for every submarine (surfaced trials and submerged
    /// gain law, *historical*; rudder 40° at 10°/s, observed 2026-12-12).
    pub const SUBMARINE: Handling = Handling {
        machinery: Machinery::Submarine,
        nomoto_k: model::NOMOTO_K,
        froude_slope: model::TURN_FROUDE_SLOPE,
        rate_cap: None,
        nomoto_t: model::NOMOTO_T,
        max_rudder: model::MAX_RUDDER,
        rudder_rate: model::RUDDER_RATE,
        turn_drag: model::TURN_SPEED_LOSS,
        submerged: Some((SUBMERGED_NOMOTO_K, SUBMERGED_GAIN_SLOPE)),
        flow: None,
    };

    /// A surface ship's handling from its type (`K′₀ = 2/((D_min/L)·δ_max)`).
    pub fn for_ship(p: &ShipParams) -> Handling {
        let r = type_row(p);
        let max_rudder = r.rudder * DEG;
        Handling {
            machinery: r.machinery,
            nomoto_k: 2.0 / (r.d_min * max_rudder),
            froude_slope: 0.0,
            rate_cap: r.rate_cap.map(|c| c * DEG),
            nomoto_t: r.nomoto_t,
            max_rudder,
            rudder_rate: r.rudder_rate * DEG,
            turn_drag: 5.0,
            submerged: None,
            flow: None,
        }
    }

    /// Nomoto gain K′ at `speed` (submerged: the submerged law).
    pub fn nomoto(&self, speed: f64, length: f64, submerged: bool) -> f64 {
        match self.submerged {
            Some((k0, beta)) if submerged => k0 / (1.0 + beta * speed.abs() / super::KNOT),
            _ => self.nomoto_k / (1.0 + self.froude_slope * model::froude(speed, length)),
        }
    }

    /// The rudder's drive speed (signed): the first of [`flow`](Self::flow), else `speed`.
    pub fn drive(&self, speed: f64) -> f64 {
        self.flow.map_or(speed, |f| f.0)
    }

    /// The speed the time constant sees: the second of [`flow`](Self::flow), else `|speed|`.
    fn response_speed(&self, speed: f64) -> f64 {
        self.flow.map_or(speed.abs(), |f| f.1)
    }

    /// Steady turn rate for rudder `rudder` (rad/s): `K′·u_r/L·δ` with `u_r` the rudder's
    /// drive ([`drive`](Self::drive); the speed for ships), capped at `rate_cap·δ/δ_max`.
    pub fn steady_rate(&self, rudder: f64, speed: f64, length: f64, submerged: bool) -> f64 {
        let k = self.nomoto(speed, length, submerged);
        let r = k * self.drive(speed) / length.max(1.0) * rudder;
        match self.rate_cap {
            Some(cap) => {
                let limit = cap * (rudder / self.max_rudder).abs();
                r.clamp(-limit, limit)
            }
            None => r,
        }
    }

    /// Nomoto time constant `T′·L/u` (s).
    pub fn yaw_time(&self, speed: f64, length: f64) -> f64 {
        self.nomoto_t * length.max(1.0) / self.response_speed(speed).max(model::MIN_STEER_SPEED)
    }

    /// Turn rate after one step: `T·ṙ + r = r_s(δ)`.
    pub fn yaw_step(
        &self,
        rate: f64,
        rudder: f64,
        speed: f64,
        length: f64,
        submerged: bool,
        dt: f64,
    ) -> f64 {
        model::lag(
            rate,
            self.steady_rate(rudder, speed, length, submerged),
            self.yaw_time(speed, length),
            dt,
        )
    }

    /// The course helmsman ([`model::helm_rudder`]) with this handling.
    pub fn helm_rudder(
        &self,
        error: f64,
        rate: f64,
        speed: f64,
        length: f64,
        submerged: bool,
    ) -> f64 {
        if error.abs() < model::COURSE_DEADBAND && rate.abs() < 1.0e-5 {
            return 0.0;
        }
        let max_rate = self
            .steady_rate(self.max_rudder, speed, length, submerged)
            .abs();
        if max_rate < 1.0e-6 {
            return self.max_rudder * error.signum();
        }
        // Rate per radian of rudder, linear below the cap.
        let gain = max_rate / self.max_rudder;
        let lag = self.yaw_time(speed, length) + self.max_rudder / self.rudder_rate;
        let alpha = max_rate / (model::HELM_LEAD * lag);
        let size = error.abs();
        let wanted = error.signum()
            * max_rate
                .min((2.0 * alpha * size).sqrt())
                .min(size / (model::HELM_TAIL * lag));
        let sign = self.drive(speed).signum();
        (sign * (wanted + model::HELM_DAMPING * (wanted - rate)) / gain)
            .clamp(-self.max_rudder, self.max_rudder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::KNOT;

    #[test]
    fn submarine_matches_the_free_functions_surfaced() {
        let h = Handling::SUBMARINE;
        for kt in [2.0, 8.0, 17.0] {
            let u = kt * KNOT;
            let a = h.steady_rate(0.3, u, 67.4, false);
            let b = model::yaw_gain(u, 67.4) * 0.3;
            assert!((a - b).abs() < 1e-12, "{a} {b}");
        }
    }

    #[test]
    fn ship_types_differ() {
        let ship = |t| ShipParams {
            unit_type: t,
            ..ShipParams::default()
        };
        assert_eq!(Handling::for_ship(&ship(4)).machinery, Machinery::Turbine);
        assert_eq!(
            Handling::for_ship(&ship(102)).machinery,
            Machinery::TripleExpansion
        );
        let dd = Handling::for_ship(&ship(4));
        // Low speed: diameter 3.3 L at hard over.
        let u = 2.0;
        let r = dd.steady_rate(dd.max_rudder, u, 115.0, false);
        assert!((2.0 * u / r / 115.0 - 3.3).abs() < 1e-9);
    }

    #[test]
    fn submerged_circles_match_the_viic_trials() {
        let h = Handling::SUBMARINE;
        for (kt, history) in [(8.0, 280.0), (3.0, 205.0), (1.5, 180.0)] {
            let u = kt * KNOT;
            let d = 2.0 * u / h.steady_rate(h.max_rudder, u, 67.4, true);
            println!("submerged circle at {kt} kt: {d:.0} m (history {history} m)");
            assert!((d / history - 1.0).abs() < 0.1);
        }
    }

    /// The stock VIIC's raw values give the anchor exactly; another boat's scale.
    #[test]
    fn viic_values_derive_the_anchor() {
        let f = |x: f32| f64::from(x);
        let mut p = SubmarineParams::default();
        p.ship.hull.length = 67.4;
        p.ship.mass = 761.0e3;
        p.submerged_mass = 865.0e3;
        p.ship.propulsion.max_speed = 17.0 * KNOT;
        p.electric.max_speed = f(7.6) * KNOT;
        p.ship.rudder_drag = f(0.05);
        p.ship.rudder_prop_fact = f(0.05);
        p.ship.drag_surfaced.lr = f(0.3);
        p.ship.drag_submerged.lr = f(0.2);
        p.dive_plane_drag = [f(0.025); 2];
        p.dive_plane_prop_fact = [0.0, f(0.05)];
        p.ballast_flood_speed = 10_000.0;
        p.museum_dive_time = Some(27.0);
        assert_eq!(SubmarineHandling::derive(&p), SubmarineHandling::VIIC);
        // A small boat with a weaker rudder and the museum's 35 s.
        p.ship.rudder_drag = f(0.04);
        p.ship.hull.length = 40.9;
        p.ship.mass = 254.0e3;
        p.museum_dive_time = Some(35.0);
        let h = SubmarineHandling::derive(&p);
        assert!((h.rudder_gain - 0.8).abs() < 1e-6);
        assert!((h.flood_time - 31.4).abs() < 1e-9);
        assert!(h.yaw_inertia < 0.6);
        // Without the museum, the tanks over their flood rate (104 t / 10 000 → 13 s).
        p.museum_dive_time = None;
        p.ship.mass = 761.0e3;
        p.ballast_flood_speed = 5_000.0;
        assert!((SubmarineHandling::derive(&p).flood_time - 26.0).abs() < 1e-9);
        // `prop_fact` 0 on a boat with planes = no wash term.
        p.dive_plane_prop_fact = [0.0, 0.0];
        assert_eq!(SubmarineHandling::derive(&p).stern_no_wash, 1.0);
    }

    /// The owner's helm (2026-12-12): flow over the rudder = hull flow + the screws' wash.
    #[test]
    fn rudder_flow_follows_the_screws() {
        let h = SubmarineHandling::VIIC;
        let u = 5.0;
        // Steady running: exactly the speed.
        assert_eq!(h.rudder_flow(u, u), (u, u));
        // Coasting on stopped screws: a twentieth of the rate.
        let (drive, _) = h.rudder_flow(u, 0.0);
        assert!((drive / u - NO_WASH_AUTHORITY).abs() < 1e-9);
        // Kicked from rest: bites at the kick speed, answers at once.
        let (drive, response) = h.rudder_flow(0.0, model::wash_speed(1.0, 8.75));
        assert_eq!(drive, KICK_SPEED);
        assert!(response > 8.0);
        // Slowed in a steady turn (hull slower than the wash): the hull's speed, unchanged.
        assert_eq!(h.rudder_flow(0.84 * 8.75, 8.75).0, 0.84 * 8.75);
        // Screws astern while she runs ahead: weak and reversed.
        let (drive, _) = h.rudder_flow(3.0, model::wash_speed(-0.5, 8.75));
        assert!(drive < 0.0 && drive.abs() < 0.5 * 3.0, "{drive}");
        // Going astern steadily: the flow follows her, weaker than ahead.
        let w = model::wash_speed(-0.4, 8.75);
        let (drive, _) = h.rudder_flow(-3.5, w);
        assert!(drive < 0.0 && drive.abs() < 0.5 * 3.5, "{drive}");
        // Turning: kicked from rest the steady rate is that of a boat at the kick speed.
        let kicked = h.turning(model::MAX_RUDDER, 0.0, 8.75);
        let rate = kicked.steady_rate(model::MAX_RUDDER, 0.0, 67.4, false);
        assert!(rate > 0.01 && kicked.yaw_time(0.0, 67.4) < 10.0, "{rate}");
    }

    /// Bow planes outside the wash and folded on the surface; stern planes in the wash.
    #[test]
    fn planes_flow_by_position() {
        let h = SubmarineHandling::VIIC;
        let u = 3.0;
        // Steady submerged: u² (the calibrated planes).
        assert_eq!(h.plane_flow(u, u, true), u * u);
        // Surfaced: bow planes folded, the stern planes only.
        assert_eq!(h.plane_flow(u, u, false), 0.5 * u * u);
        // No way and no screws: nothing; screws turning at no way: the stern planes bite.
        assert_eq!(h.plane_flow(0.0, 0.0, true), 0.0);
        assert!(h.plane_flow(0.0, 3.0, true) > 0.45 * 9.0);
        // Drifting on stopped screws: the bow planes and a twentieth of the stern planes.
        let drift = h.plane_flow(u, 0.0, true);
        assert!((drift / (u * u) - 0.525).abs() < 1e-9);
    }

    #[test]
    fn destroyer_circle_grows_with_speed() {
        let dd = Handling::for_ship(&ShipParams {
            unit_type: 4,
            ..ShipParams::default()
        });
        // A 122 m fleet destroyer (the review's table: 3.3 L at 15 kt, about 7.6 L at 30 kt).
        let l = 122.0;
        let d = |kt: f64| {
            let u = kt * KNOT;
            2.0 * u / dd.steady_rate(dd.max_rudder, u, l, false) / l
        };
        println!(
            "destroyer circle: 5 kt {:.1} L, 15 kt {:.1} L, 30 kt {:.1} L",
            d(5.0),
            d(15.0),
            d(30.0)
        );
        assert!((d(5.0) - 3.3).abs() < 1e-9);
        assert!((3.3..4.0).contains(&d(15.0)));
        assert!((d(30.0) / 7.6 - 1.0).abs() < 0.05);
    }
}
