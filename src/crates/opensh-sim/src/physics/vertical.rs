//! The submarine's vertical plane: buoyancy, ballast, planes-set pitch and HP air
//! (`documentation/simulation/physics-review-submarine.md` items 1 and 2; `documentation/simulation/physics.md`,
//! "Physics").
//!
//! Forces are written as masses (kg-equivalent weight, + = up). The boat floats on its
//! reserve buoyancy `R = m_sub − m_surf`: flooding the main ballast tanks removes `R·flood`
//! and the boat settles until the reserve still above water matches what is left. Once
//! under, a trimmed boat with flooded tanks is neutral: only the planes (which set the path
//! angle γ, `w = u·sin γ`) or out-of-trim weight (damage flooding, the negative tank) move
//! it. The hull's pitch is the stern planes' ordered angle, settled short of it
//! ([`ordered_pitch`], [`hull_settle`]; twoteam/diving_spec_two_team.md 3.3 (A)): the
//! observed depth rates (2026-12-12) need a path steeper than the hull.

use std::f64::consts::{FRAC_PI_2, PI};

use super::KNOT;
use super::model::G;

const DEG: f64 = PI / 180.0;

/// Sea-water density (kg/m³).
pub const WATER_DENSITY: f64 = 1025.0;
/// Reference depth (m below the surfaced trim) at which the deck goes under and the reserve
/// above water is gone. *Historical*: Type VIIC about 1.3 m from the surfaced waterline to
/// the deck (`documentation/simulation/physics-review-submarine.md` item 1).
pub const AWASH_DEPTH: f64 = 1.3;
/// Reserve buoyancy as a share of the surfaced mass when the class has no submerged mass.
/// *Historical*: Type VIIC 104 t on 769 t.
pub const RESERVE_SHARE: f64 = 0.135;
/// Steepest path (glide) angle the depth helmsman orders, down and up, normal or crash dive
/// (19.5°). Observed (2026-12-12): a stock Type VIIC at flank changes depth at about
/// 1.2 m/s in a normal dive (7 kn shown, the planes' drag, [`super::dive::PLANE_DRAG`]), a
/// crash dive and coming up, `u·sin γ` with γ about 19-20° (was 18° against the level
/// 7.6 kn), while the hull in the external side view is pitched only 11-13°
/// (`notes/observed/handling/diving.md`): the boat's path is steeper than her hull ([`ordered_pitch`]).
pub const PATH_CAP: f64 = 19.5 * DEG;
/// Steepest path coming up (rad). *Tuning* to the recorded rises at 7 kn shown (from 145 m
/// and from 58 m, 6-7 m per 5.1 s, 1.22-1.25 m/s; `notes/observed/handling/diving.md`):
/// the planes' drag leaves 6.8 kn, so 20.5° (the dive's [`PATH_CAP`] gives 1.17 m/s).
pub const RISE_PATH_CAP: f64 = 20.5 * DEG;
/// Fastest vertical speed the planes let her take (m/s), whatever the speed and the
/// out-of-trim weight: a fast or heavy boat glides at a flatter path (the specification
/// leaves the planes' power open; the recorded dives decide it). Observed (2026-12-12, `notes/observed/handling/diving.md`): 1.2-1.24 m/s
/// in every dive, crash dive and rise of a stock Type VIIC; *tuning* above 7.6 kt, where
/// nothing is observed, so that a dive from the surface still on the diesels (the observer,
/// 2026-12-13, `notes/observed/handling/dive-sequence.md`) does not gather a faster rate than the
/// observed curves allow (maintain depth pressed at 10 and 23 m in a dive from the surface
/// at flank, `notes/observed/handling/handling-response.md`); 1.28 brings the agent's rise from 145 m within its
/// observed series (`notes/observed/handling/diving.md`; 1.25 left it 3.3 m behind at 122 s, 2026-12-13).
pub const MAX_DEPTH_RATE: f64 = 1.28;
/// Fastest descent the planes let her take (m/s) with out-of-trim weight helping: the
/// observed 1.1-1.2 m/s of the dives and crash dives of a stock VIIC
/// (`notes/observed/handling/diving.md`; *tuning*: the crash dive from 10 kt and the dive
/// from periscope depth; the dive tank's weight of
/// twoteam/diving_spec_two_team.md 3.5 no longer adds to it: the planes' power is open in
/// the specification). Rising, [`MAX_DEPTH_RATE`].
pub const MAX_DIVE_RATE: f64 = 1.15;

/// The steepest hull angle the stern planes order, bow down or up, in any depth change
/// (crash dives and blows included): 14° at 20 m or more from the ordered depth, in
/// proportion to the depth error below that ([`ordered_pitch`]; twoteam/diving_spec_two_team.md
/// 3.3 (A)). The hull settles short of it ([`hull_settle`]).
pub const ORDERED_PITCH: f64 = 14.0 * DEG;
/// Depth error (m) at which the stern planes order the full [`ORDERED_PITCH`]
/// (twoteam/diving_spec_two_team.md 3.3 (A)).
pub const ORDERED_PITCH_ERROR: f64 = 20.0;
/// The stern planes are full over at this much hull angle off the ordered pitch (rad;
/// twoteam/diving_spec_two_team.md 3.3 (A): about 4°).
pub const STERN_FULL_GAP: f64 = 4.0 * DEG;
/// The bow planes are full over at this depth error (m) with the boat not moving
/// vertically (twoteam/diving_spec_two_team.md 3.2 (A)) ...
pub const BOW_FULL_ERROR: f64 = 4.0;
/// ... and back to level when she sinks or rises at the remaining error over this many
/// seconds (3.2 (A): about a sixteenth of the error per second).
pub const BOW_LEVEL_TIME: f64 = 16.0;
/// The stern planes' squared flow (m²/s²) at which the hull reaches half the ordered pitch
/// ([`hull_settle`]). *Tuning*: a stock VIIC's stern planes at the submerged flank (flow
/// about 7.6) settle the hull at 12° of the ordered 14°, the observed 11-13° bow down in a
/// flank dive and up rising (`notes/observed/handling/diving.md`; twoteam/diving_spec_two_team.md
/// 3.3 (A): the hull settles short, less short at speed and with stronger stern planes).
pub const HULL_SETTLE_FLOW: f64 = 1.27;

/// The hull angle the stern planes order (rad, + = bow up) for a depth error `error` (m;
/// positive with the ordered depth deeper): [`ORDERED_PITCH`] in proportion to the error, full at
/// [`ORDERED_PITCH_ERROR`] (twoteam/diving_spec_two_team.md 3.3 (A)).
pub fn ordered_pitch(error: f64) -> f64 {
    -ORDERED_PITCH * (error / ORDERED_PITCH_ERROR).clamp(-1.0, 1.0)
}

/// Share of the ordered pitch the hull settles at with the stern planes' squared flow
/// `flow`: `q / (q + q½)` ([`HULL_SETTLE_FLOW`]), where the planes' force at the remaining
/// gap balances the hull's own righting (twoteam/diving_spec_two_team.md 3.3 (A)).
pub fn hull_settle(flow: f64) -> f64 {
    let q = flow.max(0.0);
    q / (q + HULL_SETTLE_FLOW)
}

/// The bow planes' share of full over (−1..1, + = rise) for a depth error `error` (m, + =
/// the ordered depth deeper) at vertical speed `w` (m/s, + = up): full at
/// [`BOW_FULL_ERROR`] with no vertical speed, level when she closes at the error over
/// [`BOW_LEVEL_TIME`] (twoteam/diving_spec_two_team.md 3.2 (A)).
pub fn bow_plane_share(error: f64, w: f64) -> f64 {
    -((error + BOW_LEVEL_TIME * w) / BOW_FULL_ERROR).clamp(-1.0, 1.0)
}

/// The stern planes' share of full over (−1..1, + = rise) holding the hull at `wanted`
/// pitch (rad) at pitch `pitch`: full at [`STERN_FULL_GAP`] off
/// (twoteam/diving_spec_two_team.md 3.3 (A); its easing by the pitch rate is left to the
/// hull's own lag, `pitch_step`: *our reading*).
pub fn stern_plane_share(wanted: f64, pitch: f64) -> f64 {
    ((wanted - pitch) / STERN_FULL_GAP).clamp(-1.0, 1.0)
}

/// While the boat still floats on its waterplane (deck not yet under) the angle grows from
/// this (2°) ... *Historical*: "about 2° rising to 10° as the bridge screen dips" (same
/// note).
pub const AFLOAT_PITCH_MIN: f64 = 2.0 * DEG;
/// ... to this (10°) as the main tanks fill.
pub const AFLOAT_PITCH_MAX: f64 = 10.0 * DEG;
/// With the main tanks not yet full a boat's hull this far (m) below [`AWASH_DEPTH`] still
/// hangs on her waterplane ([`afloat`]). *Tuning.*
pub const AFLOAT_MARGIN: f64 = 0.5;
/// Fastest change of the path angle with the planes hard over (rad/s, 2°/s), times the
/// planes' authority (plane health × diving crew); the hull's pitch changes no faster.
/// Observed (2026-12-12): once the planes answer, a VIIC going down at 1.2 m/s turns
/// round to 1.2 m/s up in about 20 s, and the hull went from 11-12° down to 6° down
/// within 5 s (`notes/observed/handling/diving.md`; was a 1.5°/s *guess*).
pub const PITCH_RATE: f64 = 2.0 * DEG;
/// The pitch rate never drops below this share of [`PITCH_RATE`] (a damaged plane or a
/// thin crew is slow, not frozen). *Guess.*
pub const PITCH_RATE_FLOOR: f64 = 0.25;
/// Path angle the planes reach at [`PLANE_SPEED_REF`]; it grows with the square of the speed
/// (plane lift ∝ u²). *Tuning* to the history's 0.46 m/s at about 4 kt and 12-15°. The
/// review text gives 7° at 2 m/s, which yields only 0.25 m/s and contradicts its own
/// validation table; the table wins.
pub const PLANE_PITCH_REF: f64 = 13.0 * DEG;
/// Speed of [`PLANE_PITCH_REF`] (4 kt).
pub const PLANE_SPEED_REF: f64 = 4.0 * KNOT;
/// Dynamic lift capacity of hull and planes per unit mass and u² (s²/m²): carries
/// `c_L·u²·m_sub` of out-of-trim weight. *Tuning*: a Type VIIC holds 10 t heavy at 6 kt.
pub const LIFT_COEFF: f64 = 0.0012;
/// Cross-flow drag coefficient for the vertical drift of an out-of-trim boat. *Tuning.*
pub const CROSS_FLOW_DRAG: f64 = 1.0;
/// The dive (negative) tank's volume as a share of the reserve buoyancy: one tenth, so
/// half full (her trim) she is neutral and full or empty heavy or light by a twentieth of
/// the reserve (stock VIIC about 5.2 t; twoteam/diving_spec_two_team.md 2.1 (A)).
pub const DIVE_TANK_SHARE: f64 = 0.1;
/// The dive tank's vent floods up to this (kg/s, a litre a kilogram) times the sea
/// pressure's share ([`super::dive::flood_share`]) in a fast order: a VIIC's tank from
/// half to full in about 15 s near the surface (twoteam/diving_spec_two_team.md 2.4 (A)).
pub const DIVE_VENT_RATE: f64 = 1000.0;
/// The pumps move this much (kg/s) near the surface, falling in a straight line with the
/// depth to nothing at [`PUMP_DEPTH`], times the pumps' health; they fill and empty the
/// dive tank in an ordinary order (twoteam/diving_spec_two_team.md 2.4, 2.6 (A)).
pub const DIVE_PUMP_RATE: f64 = 25.0;
/// Seconds to flood the main tanks at the full rate where the data gives no ballast
/// rate: the stock VIIC's 104 t at 10 000 l/s (twoteam/diving_spec_two_team.md 2.2 (A); the
/// boat's own `ManBT_flood_speed` otherwise,
/// [`SubmarineHandling::flood_time`](super::handling::SubmarineHandling::flood_time)).
pub const FLOOD_TIME: f64 = 10.4;
/// The compressed-air store's full pressure (atm; twoteam/diving_spec_two_team.md 5.3 (A)).
pub const AIR_STORE_PRESSURE: f64 = 205.0;
/// The ordinary blow's supply pressure (atm): the store's, but no more than this
/// (twoteam/diving_spec_two_team.md 5.1 (A)).
pub const ORDINARY_BLOW_PRESSURE: f64 = 12.0;
/// Air blows this many litres a second for each atmosphere by which the supply exceeds the
/// sea pressure, divided by the sea pressure (twoteam/diving_spec_two_team.md 5.1, 5.2 (A):
/// 700 l/s near the surface, 500 at 10 m and 300 at 20 m on the ordinary 12 atm; from a
/// full store about 2 900 l/s at 60 m).
pub const BLOW_RATE_PER_ATM: f64 = 100.0;
/// The ordinary blow uses compressed air only with the keel shallower than this many
/// times the submerged draught (twoteam/diving_spec_two_team.md 5.1 (A?): about 20-25 m for
/// a VIIC-sized hull).
pub const AIR_BLOW_LINE: f64 = 2.5;
/// The diesels' exhaust blows the main ballast with the keel shallower than this (m) ...
pub const EXHAUST_DEPTH: f64 = 10.0;
/// ... at up to this (kg/s) with both diesels at full, in proportion to the throttle ...
pub const EXHAUST_RATE: f64 = 800.0;
/// ... and while it gives more than this (kg/s) the compressed air stops
/// (twoteam/diving_spec_two_team.md 5.1 (A)).
pub const EXHAUST_AIR_STOP: f64 = 300.0;
/// An emergency blow's fast blow at the store's full pressure stops once the main ballast
/// passes this share on its way down (twoteam/diving_spec_two_team.md 5.2 (A)).
pub const EMERGENCY_FAST_SHARE: f64 = 0.9;
/// Blowing the whole main ballast at this sea pressure (atm) costs the whole store: the
/// cost is in proportion to the volume and to the sea pressure (twoteam/diving_spec_two_team.md
/// 5.3 (A): nearly the whole store at 80 m, 9 atm; 35-45 atm near the surface). *Our
/// reading* of "nearly".
pub const AIR_COST_PRESSURE: f64 = 9.5;

/// The sea pressure (atm, absolute) at keel depth `keel` (m): 1 + d / 10.
pub fn sea_pressure(keel: f64) -> f64 {
    1.0 + keel.max(0.0) / 10.0
}

/// Litres (kg) a second air at `supply` atm blows against the sea at keel depth `keel`:
/// [`BLOW_RATE_PER_ATM`] × (supply − sea) / sea, none when the supply is below the sea.
pub fn air_blow_rate(supply: f64, keel: f64) -> f64 {
    let sea = sea_pressure(keel);
    (BLOW_RATE_PER_ATM * (supply - sea) / sea).max(0.0)
}

/// The share of the store (0..1) that blowing `kg` of water costs at keel depth `keel` for
/// a boat of reserve `reserve` (kg): in proportion to the volume and the sea pressure
/// ([`AIR_COST_PRESSURE`]).
pub fn air_cost(kg: f64, keel: f64, reserve: f64) -> f64 {
    kg / reserve.max(1.0) * sea_pressure(keel) / AIR_COST_PRESSURE
}

/// Time to recharge the HP air from empty to full (s) for [`AIR_RECHARGE_RESERVE`] of
/// reserve: about 8 h for a stock VIIC; a boat's time is in proportion to her reserve
/// (twoteam/diving_spec_two_team.md 5.4 (A; A? for the 8 h, from the reserve as read)).
pub const AIR_RECHARGE_TIME: f64 = 8.0 * 3600.0;
/// The reserve (kg) [`AIR_RECHARGE_TIME`] is for: the stock VIIC's 865 − 761 t.
pub const AIR_RECHARGE_RESERVE: f64 = 104.0e3;

/// HP-air recharge as a share of the store per second for a boat of reserve `reserve` (kg):
/// the time grows with the reserve ([`AIR_RECHARGE_TIME`]).
pub fn air_recharge(reserve: f64) -> f64 {
    1.0 / (AIR_RECHARGE_TIME * (reserve / AIR_RECHARGE_RESERVE).max(0.05))
}
/// Trim and bilge pumping rate at the surface (kg/s). *Historical*: Type VIIC ballast pump
/// 30-80 m³/h, trim pump 18-21.5 m³/h (`documentation/simulation/physics-review-submarine.md` item 2); about
/// 55 m³/h.
pub const PUMP_RATE: f64 = 15.0;
/// Depth (m) at which the pumps no longer work against the sea pressure (about 180 m,
/// twoteam/behaviour_spec_two_team.md 6.16 (A)).
pub const PUMP_DEPTH: f64 = 180.0;
/// Water the trim and compensating tanks can take in to make the boat heavier, as a share
/// of the submerged mass. *Guess* (about 13 t on a Type VIIC).
pub const TRIM_CAPACITY: f64 = 0.015;
/// Rate of flooding the trim/compensating tanks through their valves (kg/s). *Guess*
/// (gravity flooding is much quicker than pumping out).
pub const TRIM_FLOOD_RATE: f64 = 100.0;
/// Below this speed (m/s) the planes do nothing.
pub const PLANE_MIN_SPEED: f64 = 0.1;

/// A data set's snorkel rule (`Tuning::snorkel_wind`; OAE, twoteam/diving_spec_two_team.md
/// 6.3 (A)): it takes hold after this long on the snorkel's diesels (s) ...
pub const SNORKEL_RULE_DELAY: f64 = 20.0;
/// ... with the gauge (keel) deeper than this (m) ...
pub const SNORKEL_RULE_DEPTH: f64 = 10.0;
/// ... and holds the telegraph to at most this share of flank in calm weather ...
pub const SNORKEL_RULE_SHARE: f64 = 0.45;
/// ... to this share above the rule's first wind (`Val20`, "slow") ...
pub const SNORKEL_WIND_SHARE: f64 = 0.25;
/// ... and to nothing above its second (`Val21`).
pub const SNORKEL_CLOSED_SHARE: f64 = 0.0;

/// The telegraph cap (share of the snorkel's flank) a data set's snorkel rule sets in
/// `limit`; `None` with no rule (stock, GWX as shipped: the diesels' full power,
/// twoteam/diving_spec_two_team.md 6.2 (A)).
pub fn snorkel_cap(limit: crate::tuning::SnorkelLimit) -> Option<f64> {
    use crate::tuning::SnorkelLimit as L;
    match limit {
        L::Free => None,
        L::Calm => Some(SNORKEL_RULE_SHARE),
        L::Slow => Some(SNORKEL_WIND_SHARE),
        L::Closed => Some(SNORKEL_CLOSED_SHARE),
    }
}

/// Height of the snorkel head above the calm sea when the keel is at the class's snorkel
/// depth (m). *Tuning* (review item 4).
pub const SNORKEL_HEAD: f64 = 1.5;
/// Deepest keel depth for the snorkel: the class's `SnorkelDepth` plus this (m): the head
/// still above the calm sea ([`SNORKEL_HEAD`]; twoteam/diving_spec_two_team.md 6.1 (A)).
pub const SNORKEL_DEPTH_MARGIN: f64 = SNORKEL_HEAD;

/// Whether a crash dive may be ordered at keel depth `keel`: not from the data's
/// `CrashDepth`, the crash dive's target, or deeper (the observer, 2026-12-13: "the game
/// won't start a crash dive if she's already deeper"; twoteam/diving_spec_two_team.md 1.2
/// (A): ignored at or below it).
pub fn crash_allowed(depths: &super::params::Depths, keel: f64) -> bool {
    keel < depths.crash
}

/// The keel depth (the depth gauge's datum) a crash dive settles at: the data's
/// `CrashDepth` itself (the observer, 2026-12-13: a stock crash dive goes all the way to the
/// ordered 70 m on the gauge and settles there, slowing as she nears it), no shallower
/// than 10 m below periscope depth (odd data).
pub fn crash_level(depths: &super::params::Depths) -> f64 {
    depths.crash.max(depths.periscope + 10.0).min(depths.max)
}

/// Rigged for silent running, the crew pumps anyway once the boat sinks this far past the
/// ordered depth (m). *Guess.*
pub const SILENT_PUMP_SLIP: f64 = 20.0;

/// A data set's silent-running creep (`Tuning::silent_depth_creep`; OAE,
/// twoteam/diving_spec_two_team.md 11.5 (A?)): rigged for silent running with the gauge
/// deeper than the seepage depth the ordered depth itself grows, by this much a second
/// (m/s) at up to [`CREEP_SLOW_SPEED`] ...
pub const CREEP_SLOW_RATE: f64 = 0.0025;
/// ... by this at up to [`CREEP_SPEED`] ...
pub const CREEP_RATE: f64 = 0.001;
/// ... (m/s, 1.8 kt; at up to this speed every shallower depth order is put back to the
/// crept depth) ...
pub const CREEP_SLOW_SPEED: f64 = 1.8 * KNOT;
/// ... (m/s, 3.3 kt; faster, nothing) ...
pub const CREEP_SPEED: f64 = 3.3 * KNOT;
/// ... no deeper than this (m).
pub const CREEP_MAX_DEPTH: f64 = 300.0;

/// The creep's step a second (m/s) at speed `speed` (m/s): [`CREEP_SLOW_RATE`],
/// [`CREEP_RATE`] or nothing.
pub fn creep_rate(speed: f64) -> f64 {
    let u = speed.abs();
    if u <= CREEP_SLOW_SPEED {
        CREEP_SLOW_RATE
    } else if u <= CREEP_SPEED {
        CREEP_RATE
    } else {
        0.0
    }
}

/// The boat's vertical constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertical {
    /// Reserve buoyancy (kg).
    pub reserve: f64,
    /// Submerged mass (kg).
    pub mass: f64,
    /// Hull length and beam (m) for the cross-flow drift.
    pub length: f64,
    pub beam: f64,
}

impl Vertical {
    /// From the surfaced and submerged masses (falls back to [`RESERVE_SHARE`]).
    pub fn new(surfaced_mass: f64, submerged_mass: f64, length: f64, beam: f64) -> Self {
        let reserve = if submerged_mass > surfaced_mass {
            submerged_mass - surfaced_mass
        } else {
            surfaced_mass * RESERVE_SHARE
        };
        Self {
            reserve,
            mass: surfaced_mass + reserve,
            length: length.max(1.0),
            beam: beam.max(0.5),
        }
    }

    /// Net upward force (kg-equivalent) at reference depth `depth` with the main tanks
    /// `flood` full and `trim` kg out of trim (+ = heavy): `R·(under(d) − flood) − trim`
    /// ([`reserve_under`]). Above the surfaced trim the hull out of the water pushes down.
    pub fn buoyancy(&self, depth: f64, flood: f64, trim: f64) -> f64 {
        self.reserve * (reserve_under(depth) - flood) - trim
    }

    /// Dynamic lift capacity at speed `u` (kg-equivalent).
    pub fn lift(&self, u: f64) -> f64 {
        LIFT_COEFF * u * u * self.mass
    }

    /// Steady vertical drift (m/s, + = up) of a net force `force` (kg-equivalent) against
    /// cross-flow drag: `±√(2·g·|F| / (ρ·C_D·L·B))`.
    pub fn drift(&self, force: f64) -> f64 {
        let area = self.length * self.beam;
        force.signum() * (2.0 * G * force.abs() / (WATER_DENSITY * CROSS_FLOW_DRAG * area)).sqrt()
    }

    /// The dive tank's volume (kg; [`DIVE_TANK_SHARE`] of the reserve).
    pub fn dive_tank_volume(&self) -> f64 {
        DIVE_TANK_SHARE * self.reserve
    }

    /// The dive tank's swing (kg): full she is heavy by this, empty light by as much
    /// (half its volume).
    pub fn negative_weight(&self) -> f64 {
        0.5 * self.dive_tank_volume()
    }
}

/// Share of the reserve buoyancy under water at reference depth `depth` (m below the
/// surfaced trim): `d / AWASH_DEPTH`, all of it once the deck is under; above the trim
/// negative (the hull out of the water pushes down).
pub fn reserve_under(depth: f64) -> f64 {
    (depth / AWASH_DEPTH).min(1.0)
}

/// Where a boat with the main tanks `flood` full floats (m below her surfaced trim): the
/// inverse of [`reserve_under`], 0 ..= [`AWASH_DEPTH`].
pub fn float_depth(flood: f64) -> f64 {
    flood.clamp(0.0, 1.0) * AWASH_DEPTH
}

/// The pumps' rate on the dive tank at keel depth `keel` (kg/s): [`DIVE_PUMP_RATE`]`·max(0,
/// 1 − d/d_pump)` (twoteam/diving_spec_two_team.md 2.6 (A)).
pub fn dive_pump_rate(keel: f64) -> f64 {
    DIVE_PUMP_RATE * (1.0 - keel.max(0.0) / PUMP_DEPTH).max(0.0)
}

/// The crew's pumps on damage water at reference depth `depth` (kg/s):
/// [`PUMP_RATE`]`·max(0, 1 − d/d_pump)`.
pub fn pump_rate(depth: f64) -> f64 {
    PUMP_RATE * (1.0 - depth.max(0.0) / PUMP_DEPTH).max(0.0)
}

/// Steepest path the planes can hold (rad): `γ_ref·q/u_ref²` (plane lift ∝ the squared
/// flow `q` over them, m²/s²), times `authority` (plane health × diving crew, 0..1). `q` is
/// the boat's plane flow ([`SubmarineHandling::plane_flow`](super::handling::SubmarineHandling::plane_flow):
/// stern planes in the screws' wash, bow planes in the hull's flow when rigged out), `u²`
/// for the VIIC running steadily submerged.
pub fn plane_authority(flow: f64, authority: f64) -> f64 {
    PLANE_PITCH_REF * flow.max(0.0) / (PLANE_SPEED_REF * PLANE_SPEED_REF)
        * authority.clamp(0.0, 1.0)
}

/// The depth helmsman's path limits `(down, up)` (rad, both ≥ 0) for the planes' squared
/// flow `flow`: [`PATH_CAP`] down, [`RISE_PATH_CAP`] up, no more than the planes can hold
/// ([`plane_authority`]).
pub fn path_limits(flow: f64, authority: f64) -> (f64, f64) {
    let planes = plane_authority(flow, authority);
    (PATH_CAP.min(planes), RISE_PATH_CAP.min(planes))
}

/// The angle limit while the boat still floats (reference depth above [`AWASH_DEPTH`]):
/// [`AFLOAT_PITCH_MIN`] rising to [`AFLOAT_PITCH_MAX`] as the main tanks `flood`.
pub fn afloat_pitch(flood: f64) -> f64 {
    AFLOAT_PITCH_MIN + (AFLOAT_PITCH_MAX - AFLOAT_PITCH_MIN) * flood.clamp(0.0, 1.0)
}

/// Whether the hull of a boat at reference depth `depth` with the main tanks `flood` full
/// still floats on her waterplane (the hull's afloat angle limit, [`afloat_pitch`]): the
/// deck out, or in a dive just under while the tanks still hold reserve, so a boat hanging
/// at the awash depth does not take the planes' full angle each time she dips under
/// (`surfacing`: the deck out only). The path keeps its own limit (by the deck alone).
pub fn afloat(depth: f64, flood: f64, surfacing: bool) -> bool {
    depth < AWASH_DEPTH || (!surfacing && flood < 1.0 && depth < AWASH_DEPTH + AFLOAT_MARGIN)
}

/// The angle (path or hull) after one tick of `dt` towards `wanted`: a first-order lag of `tau`, no faster
/// than [`PITCH_RATE`] × the planes' `authority` (at least [`PITCH_RATE_FLOOR`] of it).
pub fn pitch_step(pitch: f64, wanted: f64, authority: f64, tau: f64, dt: f64) -> f64 {
    let rate = PITCH_RATE * authority.clamp(PITCH_RATE_FLOOR, 1.0);
    let lagged = pitch + (wanted - pitch) * (dt / tau).min(1.0);
    pitch + (lagged - pitch).clamp(-rate * dt, rate * dt)
}

/// Water kept over the screws' hub as she pitches about her stern near the surface (m):
/// about a blade's reach (a VIIC's screws are about 1.6 m across), so the tips stay under
/// in a calm sea too. *Guess.*
pub const SCREW_COVER: f64 = 1.0;
/// Share of the sea's significant height added to [`SCREW_COVER`]: the screws stay under
/// the troughs (a trough is about half the significant height below the mean). *Guess.*
pub const SCREW_SEA_COVER: f64 = 0.5;

/// Steepest bow-down hull pitch (rad) at reference depth `depth` (m below the surfaced
/// waterline) that keeps the screws' hub [`SCREW_COVER`] plus [`SCREW_SEA_COVER`] × the
/// significant height `sea` (m) under: `asin((d − h − c)/a)` with `screws` =
/// [aft of midships `a`, height `h` above the surfaced waterline]
/// ([`SubmarineParams::screws`](super::SubmarineParams::screws)); no limit without them or
/// once the hub is deep enough. Near the surface the boat pitches about her stern (the
/// observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`: the screws never clear the water
/// for seconds, nor does the stern rear while the bow is still on the surface).
pub fn stern_pitch_cap(depth: f64, screws: Option<[f64; 2]>, sea: f64) -> f64 {
    let cover = SCREW_COVER + SCREW_SEA_COVER * sea.max(0.0);
    match screws {
        Some([aft, height]) if aft > 1.0 => ((depth.max(0.0) - height - cover) / aft)
            .clamp(0.0, 1.0)
            .asin(),
        _ => FRAC_PI_2,
    }
}

/// Settled vertical speed from the planes at speed `u` and path angle `pitch`: `u·sin γ`.
pub fn plane_rate(u: f64, pitch: f64) -> f64 {
    u.abs() * pitch.sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viic() -> Vertical {
        Vertical::new(769.0e3, 873.0e3, 67.1, 6.2)
    }

    #[test]
    fn floats_at_the_surfaced_trim() {
        let v = viic();
        assert!(v.buoyancy(0.0, 0.0, 0.0).abs() < 1e-9);
        // Partly flooded: floats where that share of the reserve is under.
        for f in [0.1, 0.5, 0.9] {
            assert!(v.buoyancy(float_depth(f), f, 0.0).abs() < 1e-6);
        }
        // Tanks full and under: neutral.
        assert_eq!(v.buoyancy(10.0, 1.0, 0.0), 0.0);
    }

    #[test]
    fn drift_of_an_out_of_trim_boat() {
        let v = viic();
        let one = -v.drift(-1000.0);
        let five = -v.drift(-5000.0);
        println!("drift stopped: 1 t {one:.2} m/s, 5 t {five:.2} m/s");
        assert!((0.15..0.3).contains(&one) && (0.4..0.6).contains(&five));
    }

    #[test]
    fn planes_by_speed() {
        let down = |u: f64| path_limits(u * u, 1.0).0;
        for kt in [1.0, 2.0, 4.0, 6.0] {
            let u = kt * KNOT;
            println!(
                "{kt} kt: pitch {:.1}°, w {:.2} m/s",
                down(u) / DEG,
                plane_rate(u, down(u))
            );
        }
        let w4 = plane_rate(4.0 * KNOT, down(4.0 * KNOT));
        let w2 = plane_rate(2.0 * KNOT, down(2.0 * KNOT));
        assert!((0.40..0.55).contains(&w4) && w2 < 0.1, "{w4} {w2}");
    }

    #[test]
    fn plane_laws() {
        let fast = 8.0 * KNOT;
        assert_eq!(path_limits(fast * fast, 1.0), (PATH_CAP, RISE_PATH_CAP));
        // The bow planes: full dive at 4 m to go with no vertical speed, level sinking at a
        // sixteenth of the error a second, rise when sinking faster (spec 3.2).
        assert_eq!(bow_plane_share(4.0, 0.0), -1.0);
        assert!(bow_plane_share(20.0, -1.25).abs() < 1e-12);
        assert!(bow_plane_share(20.0, -1.5) > 0.0);
        assert_eq!(bow_plane_share(-30.0, 0.0), 1.0);
        // The stern planes: 14° ordered at 20 m or more, in proportion below; full at 4° off.
        assert_eq!(ordered_pitch(40.0), -ORDERED_PITCH);
        assert!((ordered_pitch(-10.0) - 0.5 * ORDERED_PITCH).abs() < 1e-12);
        assert_eq!(stern_plane_share(-ORDERED_PITCH, 0.0), -1.0);
        assert!((stern_plane_share(-2.0 * DEG, 0.0) + 0.5).abs() < 1e-12);
        // The hull settles about 12° of the 14° at a VIIC's flank, less short faster.
        let flank = 0.5 * (7.6 * KNOT).powi(2);
        assert!((hull_settle(flank) * ORDERED_PITCH / DEG - 12.0).abs() < 0.1);
        assert!(hull_settle(4.0 * flank) > hull_settle(flank));
        assert!((afloat_pitch(0.0) - 2.0 * DEG).abs() < 1e-12);
        assert!((afloat_pitch(1.0) - 10.0 * DEG).abs() < 1e-12);
        // Rate-limited: at most 2°/s whatever the lag asks.
        let p = pitch_step(0.0, 15.0 * DEG, 1.0, 0.1, 1.0);
        assert!((p - PITCH_RATE).abs() < 1e-12);
        // Damaged planes are slow, not frozen.
        assert!(pitch_step(0.0, 15.0 * DEG, 0.0, 0.1, 1.0) > 0.0);
    }

    #[test]
    fn blowing_by_pressure() {
        // Ordinary 12 atm: about 700 l/s near the surface, 500 at 10 m, 300 at 20 m.
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 5.0) - 700.0).abs() < 1e-9);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 10.0) - 500.0).abs() < 1e-9);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 20.0) - 300.0).abs() < 1e-9);
        // A full store at 60 m: about 2 900 l/s; nothing below the sea's pressure.
        let deep = air_blow_rate(AIR_STORE_PRESSURE, 60.0);
        assert!((2800.0..3000.0).contains(&deep), "{deep}");
        assert_eq!(air_blow_rate(5.0, 60.0), 0.0);
        // The whole main ballast: nearly the whole store at 80 m, 35-45 atm near the surface.
        let r = 104.0e3;
        assert!((0.9..1.0).contains(&air_cost(r, 80.0, r)));
        let shallow = air_cost(r, 8.0, r) * AIR_STORE_PRESSURE;
        assert!((35.0..45.0).contains(&shallow), "{shallow}");
        // The dive tank: a tenth of the reserve, a twentieth either side of the trim.
        let v = viic();
        assert!((v.negative_weight() - 0.05 * v.reserve).abs() < 1e-9);
    }

    #[test]
    fn creep_by_speed() {
        assert_eq!(creep_rate(1.0 * KNOT), CREEP_SLOW_RATE);
        assert_eq!(creep_rate(3.0 * KNOT), CREEP_RATE);
        assert_eq!(creep_rate(4.0 * KNOT), 0.0);
    }

    #[test]
    fn lift_holds_ten_tonnes_at_six_knots() {
        let v = viic();
        assert!(v.lift(6.0 * KNOT) >= 9.9e3);
        assert!(v.lift(2.0 * KNOT) < 2.0e3);
    }
}
