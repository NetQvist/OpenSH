//! The submarine's vertical plane: buoyancy, ballast, planes-set pitch and HP air
//! (`documentation/simulation/physics-review-submarine.md` items 1 and 2; `documentation/simulation/physics.md`,
//! "Physics").
//!
//! Forces are written as masses (kg-equivalent weight, + = up). The boat floats on its
//! reserve buoyancy `R = m_sub − m_surf`: flooding the main ballast tanks removes `R·flood`
//! and the boat settles until the reserve still above water matches what is left. Once
//! under, a trimmed boat with flooded tanks is neutral: the planes' forces
//! ([`plane_force`]), out-of-trim weight (damage flooding, the dive tank) and the hull's
//! own up-and-down resistance ([`section_resistance`]) move her, and the stern planes'
//! moment meets the hull's righting ([`righting_moment`]); no limit on the path angle or
//! the vertical speed (twoteam/diving_spec_two_team.md 3.1, 3.3, 9.4 (A), round 4).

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
/// The steepest hull angle the stern planes order, bow down or up, in any depth change
/// (crash dives and blows included): 14° at 20 m or more from the ordered depth, in
/// proportion to the depth error below that ([`ordered_pitch`]; twoteam/diving_spec_two_team.md
/// 3.3 (A)). The hull settles short of it, where the planes' force meets her righting
/// ([`stern_plane_share`], [`righting_moment`]).
pub const ORDERED_PITCH: f64 = 14.0 * DEG;
/// Depth error (m) at which the stern planes order the full [`ORDERED_PITCH`]
/// (twoteam/diving_spec_two_team.md 3.3 (A)).
pub const ORDERED_PITCH_ERROR: f64 = 20.0;
/// The stern planes' order per unit of the angle gap's sine: about 13⅓, so full plane at
/// about 4.3° of gap with the hull still (twoteam/diving_spec_two_team.md 3.3 (A), round 4) ...
pub const STERN_GAP_GAIN: f64 = 40.0 / 3.0;
/// ... eased by the pitch rate (rad/s) times this: a pitch rate counts as about 7½ s of
/// gap (3.3 (A)).
pub const STERN_RATE_GAIN: f64 = 100.0;
/// The bow planes are full over at this depth error (m) with the boat not moving
/// vertically (twoteam/diving_spec_two_team.md 3.2 (A)) ...
pub const BOW_FULL_ERROR: f64 = 4.0;
/// ... and back to level when she sinks or rises at the remaining error over this many
/// seconds (3.2 (A): about a sixteenth of the error per second).
pub const BOW_LEVEL_TIME: f64 = 16.0;

/// The hull angle the stern planes order (rad, + = bow up) for a depth error `error` (m;
/// positive with the ordered depth deeper): [`ORDERED_PITCH`] in proportion to the error, full at
/// [`ORDERED_PITCH_ERROR`] (twoteam/diving_spec_two_team.md 3.3 (A)). The hull settles short
/// of it where the stern planes' moment meets the hull's righting ([`righting_moment`]).
pub fn ordered_pitch(error: f64) -> f64 {
    -ORDERED_PITCH * (error / ORDERED_PITCH_ERROR).clamp(-1.0, 1.0)
}

/// The bow planes' share of full over (−1..1, + = rise) for a depth error `error` (m, + =
/// the ordered depth deeper) at vertical speed `w` (m/s, + = up): full at
/// [`BOW_FULL_ERROR`] with no vertical speed, level when she closes at the error over
/// [`BOW_LEVEL_TIME`] (twoteam/diving_spec_two_team.md 3.2 (A)).
pub fn bow_plane_share(error: f64, w: f64) -> f64 {
    -((error + BOW_LEVEL_TIME * w) / BOW_FULL_ERROR).clamp(-1.0, 1.0)
}

/// The stern planes' share of full over (−1..1, + = rise) holding the hull at `wanted`
/// pitch (rad) at pitch `pitch` turning at `rate` (rad/s, + = bow up): the gap's sine times
/// [`STERN_GAP_GAIN`] less the pitch rate times [`STERN_RATE_GAIN`], within full plane
/// (twoteam/diving_spec_two_team.md 3.3 (A), round 4: the easing is part of the rule). A
/// rise (+) pitches the bow up.
pub fn stern_plane_share(wanted: f64, pitch: f64, rate: f64) -> f64 {
    (STERN_GAP_GAIN * (wanted - pitch).sin() - STERN_RATE_GAIN * rate).clamp(-1.0, 1.0)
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
/// The planes' place along the hull as a share of the length from midships: the bow planes
/// this far forward ... *Ours* (A?: the spec takes it from each boat's planes, a question for
/// our own parser; twoteam/diving_spec_two_team.md 3.3). *Tuning* with [`HEAVE_MASS_SHARE`]
/// to the observed VIIC dives (`notes/observed/handling/diving.md`, round 4): 0.2 rather
/// than the bow's true place (about 0.42) keeps the rise from 62 m to periscope depth near
/// the observed 12-13° bow up and the dive from periscope depth closest to the observed.
pub const BOW_PLANE_PLACE: f64 = 0.2;
/// ... the stern planes this far aft (by the screws).
pub const STERN_PLANE_PLACE: f64 = 0.48;
/// A plane or a hull section out of the water keeps this share of its force or resistance
/// (twoteam/diving_spec_two_team.md 3.1, 9.4 (A): "a small share", about an eight-hundredth).
pub const OUT_OF_WATER_SHARE: f64 = 1.0 / 800.0;
/// The hull is taken as this many sections along its length for the up-and-down
/// resistance and the resistance band (twoteam/diving_spec_two_team.md 4.1, 9.4 (A); the
/// number is *ours*).
pub const HULL_SECTIONS: usize = 8;
/// The boat moves up and down and pitches (about a slender rod's inertia, length² / 12)
/// with this share of her submerged mass. *Tuning* (the specification names no inertia):
/// with the reserve buoyancy over the band this meets the recorded VIIC crash dives and
/// maintain-depth catches (`notes/observed/handling/diving.md`, round 4 follow-up); her own
/// mass and the water carried with her (about 2) would meet the observer's 40-60 s to
/// periscope depth but take the catches at 23 and 42 m 5-9 m further; a question for the
/// analysis team.
pub const HEAVE_MASS_SHARE: f64 = 0.5;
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
/// The diesels' exhaust blows the main ballast with the keel shallower than this (m, two
/// atmospheres; twoteam/diving_spec_two_team.md 5.1 (A), round 4) ...
pub const EXHAUST_DEPTH: f64 = 10.3;
/// ... at this (l/s, kg/s) for each diesel-driven screw at full ordered revolutions, over
/// the sea pressure in atmospheres (5.1 (A): about 1 200 l/s for both near the surface, 600
/// at 10 m) ...
pub const EXHAUST_PER_SCREW: f64 = 600.0;
/// ... and while it gives more than this (kg/s) the compressed air stops
/// (twoteam/diving_spec_two_team.md 5.1 (A)).
pub const EXHAUST_AIR_STOP: f64 = 300.0;
/// An emergency blow's fast blow at the store's full pressure stops once the main ballast
/// passes this share on its way down (twoteam/diving_spec_two_team.md 5.2 (A)).
pub const EMERGENCY_FAST_SHARE: f64 = 0.9;
/// The store is sized so that the whole main ballast blown at this keel depth (m) takes it
/// from [`AIR_STORE_PRESSURE`] down to the sea pressure there (twoteam/diving_spec_two_team.md
/// 5.3 (A), round 4: fixed for every boat, not data).
pub const AIR_COST_DEPTH: f64 = 80.0;
/// Keel depth (m) of one more atmosphere of sea pressure: 10.3 m, about 0.097 atm a metre
/// (twoteam/diving_spec_two_team.md 5.1, 5.3 (A); the vents' [`super::dive::FLOOD_SHARE_DEPTH`]).
pub const SEA_ATM_DEPTH: f64 = 10.3;

/// The sea pressure (atm, absolute) at keel depth `keel` (m): 1 + d / [`SEA_ATM_DEPTH`].
pub fn sea_pressure(keel: f64) -> f64 {
    1.0 + keel.max(0.0) / SEA_ATM_DEPTH
}

/// Atmospheres of the store the whole main ballast costs per atmosphere of sea pressure:
/// (205 − p(80 m)) / p(80 m), about 22.4 (twoteam/diving_spec_two_team.md 5.3 (A): "about
/// 22.5"; whole main ballast about 22 atm at the surface, 44 at 10 m, 196 at 80 m).
pub fn air_cost_factor() -> f64 {
    let p = sea_pressure(AIR_COST_DEPTH);
    (AIR_STORE_PRESSURE - p) / p
}

/// The diesels' exhaust (kg/s) at keel depth `keel` with the diesel-driven screws at
/// `screws` (the sum of their ordered revolution shares, 0..2): [`EXHAUST_PER_SCREW`] each
/// over the sea pressure; none deeper than [`EXHAUST_DEPTH`] (5.1 (A)).
pub fn exhaust_rate(screws: f64, keel: f64) -> f64 {
    if keel >= EXHAUST_DEPTH {
        return 0.0;
    }
    EXHAUST_PER_SCREW * screws.max(0.0) / sea_pressure(keel)
}

/// Litres (kg) a second air at `supply` atm blows against the sea at keel depth `keel`:
/// [`BLOW_RATE_PER_ATM`] × (supply − sea) / sea, none when the supply is below the sea.
pub fn air_blow_rate(supply: f64, keel: f64) -> f64 {
    let sea = sea_pressure(keel);
    (BLOW_RATE_PER_ATM * (supply - sea) / sea).max(0.0)
}

/// The share of the store (0..1) that blowing `kg` of water costs at keel depth `keel` for
/// a boat of reserve `reserve` (kg): its share of the main ballast times
/// [`air_cost_factor`] times the sea pressure, in atmospheres of the store's 205
/// (twoteam/diving_spec_two_team.md 5.3 (A), round 4).
pub fn air_cost(kg: f64, keel: f64, reserve: f64) -> f64 {
    kg / reserve.max(1.0) * air_cost_factor() * sea_pressure(keel) / AIR_STORE_PRESSURE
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

/// The force across one pair of planes (N, along the plane's normal, + = up on a level
/// plane): the cross-flow `cross` (m/s) times one plus it, times the `.sim`'s plane `drag`
/// times the boat's mass `mass` (kg; twoteam/diving_spec_two_team.md 3.1 (A), round 4).
pub fn plane_force(cross: f64, drag: f64, mass: f64) -> f64 {
    cross * (1.0 + cross.abs()) * drag * mass
}

/// The water's flow across a plane at `angle` (rad, + = rise, leading edge up) on a hull
/// moving ahead at `u` (m/s) with the hull's normal speed `normal` at the plane (m/s, + =
/// up in the hull's frame: her sinking or rising and pitching together): `u·sin δ −
/// v·cos δ` (m/s; + pushes the plane up).
pub fn cross_flow(u: f64, normal: f64, angle: f64) -> f64 {
    u * angle.sin() - normal * angle.cos()
}

/// The hull's resistance at one section to its normal speed `v` (m/s) with the coefficient
/// `coeff` (the `.sim`'s `drag` `UD` line, blended by the section's depth) over a section
/// of `mass` (kg): `−c·m·v·(1 + |v|)` (N; twoteam/diving_spec_two_team.md 9.4 (A)).
pub fn section_resistance(v: f64, coeff: f64, mass: f64) -> f64 {
    -coeff * mass * v * (1.0 + v.abs())
}

/// The hull's righting moment (N·m, + = bow up) at pitch `pitch` (rad): the submerged
/// buoyancy at half the submerged draught `draught` above the keel against the weight at
/// the centre of gravity `gc` (m above the keel; the `.sim`'s `gc_height`), `−W·(T/2 −
/// gc)·sin θ` for a boat of submerged mass `mass` (kg); nothing when the centre of gravity
/// is no lower than the buoyancy's (twoteam/diving_spec_two_team.md 3.3 (A), the figure per
/// boat A?).
pub fn righting_moment(mass: f64, draught: f64, gc: f64, pitch: f64) -> f64 {
    -mass * G * (0.5 * draught - gc).max(0.0) * pitch.sin()
}

/// A hull section's share of its surfaced and submerged values at the section's own keel
/// depth `d` (m) between the surfaced draught `surfaced` and the submerged `submerged`:
/// `(wet, under)`: `wet` rises from [`OUT_OF_WATER_SHARE`] out of the water to 1 at the
/// surfaced draught, `under` from 0 there to 1 at the submerged draught
/// (twoteam/diving_spec_two_team.md 4.1, 9.4 (A), round 4).
pub fn section_band(d: f64, surfaced: f64, submerged: f64) -> (f64, f64) {
    let wet = if surfaced > 0.0 {
        (d / surfaced).clamp(OUT_OF_WATER_SHARE, 1.0)
    } else if d > 0.0 {
        1.0
    } else {
        OUT_OF_WATER_SHARE
    };
    let span = submerged - surfaced;
    let under = if span > 0.0 {
        ((d - surfaced) / span).clamp(0.0, 1.0)
    } else if d > surfaced {
        1.0
    } else {
        0.0
    };
    (wet, under)
}

/// Where section `i` of [`HULL_SECTIONS`] lies along a hull of `length` (m from midships, +
/// forward).
pub fn section_place(i: usize, length: f64) -> f64 {
    length * ((i as f64 + 0.5) / HULL_SECTIONS as f64 - 0.5)
}

/// The hull's share of the submerged resistance ahead (0..1), the mean over its sections of
/// [`section_band`]'s `under` with the keel at `keel` (m) amidships and the hull pitched
/// `pitch` (rad, bow up shallower; twoteam/diving_spec_two_team.md 4.1 (A), round 4: full
/// submerged resistance once every section's keel is at the submerged draught).
pub fn submerged_share(keel: f64, pitch: f64, length: f64, surfaced: f64, submerged: f64) -> f64 {
    let s = pitch.sin();
    (0..HULL_SECTIONS)
        .map(|i| section_band(keel - section_place(i, length) * s, surfaced, submerged).1)
        .sum::<f64>()
        / HULL_SECTIONS as f64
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
    fn plane_laws() {
        // The bow planes: full dive at 4 m to go with no vertical speed, level sinking at a
        // sixteenth of the error a second, rise when sinking faster (spec 3.2).
        assert_eq!(bow_plane_share(4.0, 0.0), -1.0);
        assert!(bow_plane_share(20.0, -1.25).abs() < 1e-12);
        assert!(bow_plane_share(20.0, -1.5) > 0.0);
        assert_eq!(bow_plane_share(-30.0, 0.0), 1.0);
        // The stern planes: 14° ordered at 20 m or more, in proportion below; full at
        // about 4.3° off with the hull still, eased by the pitch rate (3.3, round 4).
        assert_eq!(ordered_pitch(40.0), -ORDERED_PITCH);
        assert!((ordered_pitch(-10.0) - 0.5 * ORDERED_PITCH).abs() < 1e-12);
        assert_eq!(stern_plane_share(-ORDERED_PITCH, 0.0, 0.0), -1.0);
        assert!(stern_plane_share(-4.0 * DEG, 0.0, 0.0) > -1.0);
        assert_eq!(stern_plane_share(-4.4 * DEG, 0.0, 0.0), -1.0);
        // Turning towards the angle at 1°/s takes off as much as 7½° of gap adds.
        let eased = stern_plane_share(-7.5 * DEG, 0.0, -DEG);
        assert!(eased.abs() < 0.01, "{eased}");
        assert!((afloat_pitch(0.0) - 2.0 * DEG).abs() < 1e-12);
        assert!((afloat_pitch(1.0) - 10.0 * DEG).abs() < 1e-12);
    }

    #[test]
    fn forces_of_planes_and_hull() {
        // A VIIC's pair (`drag` 0.025, mass 761 t) at 30° and 7.6 kt: about 110 kN.
        let u = 7.6 * KNOT;
        let f = plane_force(cross_flow(u, 0.0, 30.0 * DEG), 0.025, 761.0e3);
        assert!((100.0e3..120.0e3).contains(&f), "{f}");
        // Rising at the plane takes off the cross-flow; astern the sense reverses.
        assert!(cross_flow(u, 0.5, 30.0 * DEG) < cross_flow(u, 0.0, 30.0 * DEG));
        assert!(cross_flow(-u, 0.0, 30.0 * DEG) < 0.0);
        // The up-and-down resistance against the motion, `v·(1 + |v|)`.
        assert_eq!(section_resistance(1.0, 0.15, 1000.0), -300.0);
        assert_eq!(section_resistance(-1.0, 0.15, 1000.0), 300.0);
        // Righting: buoyancy at half the submerged draught over the weight at `gc_height`;
        // bow down, she is pushed bow up.
        assert!(righting_moment(865.0e3, 6.4, 2.4, -0.2) > 0.0);
        assert_eq!(righting_moment(865.0e3, 4.0, 2.4, -0.2), 0.0);
        // The band: out of the water a small share, the surfaced value at the surfaced
        // draught, the submerged one at the submerged draught.
        assert_eq!(section_band(-1.0, 4.8, 6.4), (OUT_OF_WATER_SHARE, 0.0));
        assert_eq!(section_band(4.8, 4.8, 6.4), (1.0, 0.0));
        assert!((section_band(5.6, 4.8, 6.4).1 - 0.5).abs() < 1e-12);
        assert_eq!(section_band(8.0, 4.8, 6.4), (1.0, 1.0));
        assert!((submerged_share(5.6, 0.0, 67.0, 4.8, 6.4) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn blowing_by_pressure() {
        // Ordinary 12 atm: about 700 l/s near the surface, 500 at 10 m, 300 at 20 m.
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 5.0) - 700.0).abs() < 15.0);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 10.0) - 500.0).abs() < 15.0);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 20.0) - 300.0).abs() < 15.0);
        // A full store at 60 m: about 2 900 l/s; nothing below the sea's pressure.
        let deep = air_blow_rate(AIR_STORE_PRESSURE, 60.0);
        assert!((2800.0..3000.0).contains(&deep), "{deep}");
        assert_eq!(air_blow_rate(5.0, 60.0), 0.0);
        // The whole main ballast: about 196 atm at 80 m, 22 at the surface, 44 at 10 m
        // (5.3, round 4).
        let r = 104.0e3;
        let atm = |keel: f64| air_cost(r, keel, r) * AIR_STORE_PRESSURE;
        assert!((atm(80.0) - 196.0).abs() < 1.0, "{}", atm(80.0));
        assert!((atm(0.0) - 22.4).abs() < 0.5, "{}", atm(0.0));
        assert!((atm(10.0) - 44.0).abs() < 1.0, "{}", atm(10.0));
        // The exhaust: 600 l/s a screw at full over the sea pressure, none from 10.3 m.
        assert!((exhaust_rate(2.0, 0.0) - 1200.0).abs() < 1e-9);
        assert!((exhaust_rate(2.0, 4.0) - 864.0).abs() < 1.0);
        assert_eq!(exhaust_rate(2.0, 10.3), 0.0);
        assert_eq!(exhaust_rate(0.0, 0.0), 0.0);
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
}
