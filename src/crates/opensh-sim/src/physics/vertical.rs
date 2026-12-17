//! The submarine's vertical plane: buoyancy, ballast, planes-set pitch and HP air
//! (`documentation/simulation/physics-review-submarine.md` items 1 and 2; `documentation/simulation/physics.md`,
//! "Physics").
//!
//! Forces are written as masses (kg-equivalent weight, + = up). The boat floats on its
//! reserve buoyancy `R = m_sub − m_surf`: flooding the main ballast tanks removes `R·flood`
//! and the boat settles until the reserve still above water matches what is left. Once
//! under, a trimmed boat with flooded tanks is neutral: only the planes (which set the path
//! angle γ, `w = u·sin γ`) or out-of-trim weight (damage flooding, the negative tank) move
//! it. The hull's pitch follows the path up to its own caps ([`hull_pitch`]): the observed
//! depth rates (2026-12-12) need a path steeper than the historical hull angles.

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
/// (`notes/observed/handling/diving.md`): the boat's path is steeper than her hull ([`hull_pitch`]).
pub const PATH_CAP: f64 = 19.5 * DEG;
/// Steepest path coming up (rad). *Tuning* to the recorded rises at 7 kn shown (from 145 m
/// and from 58 m, 6-7 m per 5.1 s, 1.22-1.25 m/s; `notes/observed/handling/diving.md`):
/// the planes' drag leaves 6.8 kn, so 20.5° (the dive's [`PATH_CAP`] gives 1.17 m/s).
pub const RISE_PATH_CAP: f64 = 20.5 * DEG;
/// Fastest vertical speed the depth helmsman orders (m/s), whatever the speed: a fast boat
/// glides at a flatter path. Observed (2026-12-12, `notes/observed/handling/diving.md`): 1.2-1.24 m/s
/// in every dive, crash dive and rise of a stock Type VIIC; *tuning* above 7.6 kt, where
/// nothing is observed, so that a dive from the surface still on the diesels (the observer,
/// 2026-12-13, `notes/observed/handling/dive-sequence.md`) does not gather a faster rate than the
/// observed curves allow (maintain depth pressed at 10 and 23 m in a dive from the surface
/// at flank, `notes/observed/handling/handling-response.md`); 1.28 brings the agent's rise from 145 m within its
/// observed series (`notes/observed/handling/diving.md`; 1.25 left it 3.3 m behind at 122 s, 2026-12-13).
pub const MAX_DEPTH_RATE: f64 = 1.28;

/// Largest bow-down hull angle in a normal dive (12°). *Historical*: "12-15° down
/// normally" (`notes/history/submarine-hydrodynamics.md` §4), the low end; the observed
/// crash dive (below) shows the same 11-12°.
pub const DIVE_PITCH_CAP: f64 = 12.0 * DEG;
/// Largest bow-up hull angle coming up (12.5°). Observed (2026-12-12): 11° and 12-13° bow
/// up in the side view of a VIIC rising at 1.2 m/s from 60 m to periscope depth (was 8°,
/// history's "5-10°" and the user's playtest of 15°).
pub const RISE_PITCH_CAP: f64 = 12.5 * DEG;
/// Largest bow-up hull angle blowing to the surface (15°). The observer, 2026-12-13,
/// screenshots: a VIIC blown from 60 m rises at about 15° bow-up (14-16°) through 47 and
/// 18 m, the bow breaking the surface first.
pub const BLOW_PITCH_CAP: f64 = 15.0 * DEG;
/// Largest bow-down hull angle in a crash dive (12°). Observed (2026-12-12): 11-12° bow
/// down in the side view of a VIIC crash-diving at 1.2 m/s (was 15°, the top of history's
/// 12-15°).
pub const CRASH_PITCH_CAP: f64 = 12.0 * DEG;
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
/// Share of the planes' full pitch-rate deceleration the depth helmsman counts on when he
/// checks the boat before the ordered depth. *Tuning* (no overshoot past the depth).
pub const BRAKE_SHARE: f64 = 0.35;
/// The same share when he levels off a crash dive at [`crash_level`]: later and harder.
/// *Tuning*. The stock VIIC's crash dive settles at 70 m on the gauge, slowing from
/// about 58 m (1.0 m/s there in the agent's run, `notes/observed/handling/diving.md`; the
/// observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`); the proportional approach
/// ([`super::model::DEPTH_TAU`]) does most of the easing, so the share changes little.
pub const CRASH_BRAKE_SHARE: f64 = 1.0;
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
/// Weight of a full negative tank as a share of the submerged mass. *Historical*: 2-4 t on a
/// Type VIIC (3.5 t / 865 t).
pub const NEGATIVE_SHARE: f64 = 0.004;
/// Time to flood the negative tank (s). *Tuning.*
pub const NEGATIVE_FLOOD_TIME: f64 = 5.0;
/// Time to blow the negative tank (s). *Tuning.*
pub const NEGATIVE_BLOW_TIME: f64 = 10.0;
/// Time to flood the main ballast tanks at their full rate (s), the stock VIIC's; they
/// fill at [`super::dive::flood_share`] of it (a third surfaced, faster as she goes down);
/// other boats scale it with their main ballast over `ManBT_flood_speed`
/// ([`SubmarineHandling::flood_time`](super::handling::SubmarineHandling::flood_time)).
/// *Tuning* to the crash dives from speed observed by an agent playing the original stock
/// game (2026-12-12; `notes/observed/handling/diving.md`, "Crash dives from speed"): a VIIC from
/// 16 kn at 5, 6, 8, 14, 25, 36 m every 10 s, from 13 kn 5, 5, 5, 6, 7, 9, 14 m every 5 s,
/// a IXC from 18 kn 5 ... 10 m for 35 s then 12, 14, 17, 22 m, a IIA from 13 kn 4 ... 7 m for
/// 30 s then 11, 15 m (fitted with the diesels stopping 10 s after the order, before
/// [`super::dive::step_changeover`], and
/// [`super::dive::PLANE_DRAG`]; 2026-12-14, was 4.29 s fitted to one crash dive 65 s after
/// surfacing, `notes/observed/handling/diving.md`, whose tanks were not yet blown dry: the
/// gauge read 6 m, not the 5 m of a fresh surfaced boat). Close to the observer's reading of
/// the data (2026-12-13, `notes/observed/handling/dive-sequence.md`: the OAE VIIC "about 12 s
/// at full rate", 10.4 s here).
pub const FLOOD_TIME: f64 = 7.9;
/// Share of the main tanks the HP air blows per second at the reference depth
/// [`BLOW_DEPTH`] (70 % in 60 s); deeper the same air moves less water, shallower more
/// (Boyle: × (10 + 6)/(10 + d), 1.6 at the surface; the HP air leaves the bottles at a
/// choked rate, so the water it moves goes with the tank's pressure). Observed
/// (2026-12-12): a VIIC at periscope depth stopped and ordered up rises only about 3 m per
/// 10 s (12, 9, 6 m at 10, 20, 30 s; `notes/observed/handling/orders.md`); was 70 % in a
/// 20 s *tuning*.
pub const AIR_BLOW_RATE: f64 = 0.7 / 60.0;
/// The HP-air blow (an ordinary surfacing and the emergency blow alike) stops once the
/// tanks are down to where she floats this far (m) below her surfaced trim
/// ([`float_depth`]; 30 % flooded); the diesel exhaust (low-pressure blower) finishes on
/// the surface ([`exhaust_rate`]). *Tuning.*
pub const EXHAUST_FLOAT: f64 = 0.39;
/// Rise of her waterline (m/s) while the exhaust blows the tanks, easing off within
/// [`EXHAUST_EASE`] of her trim. *Tuning* to the recorded surfacing (the agent's run,
/// `notes/observed/handling/diving.md`: from 12 m at 4 kt, surface and ahead full, the gauge
/// at 12, 11, 8, 7, 6, 6, 6 m every 10 s; the observer, 2026-12-13,
/// `notes/observed/handling/surfacing.md`: back at her normal waterline within about
/// 30-40 s of the order, anything left under about 0.5 m) and to the agent's crash dive
/// 65 s after it (barely deeper for 10 s, as a nearly blown boat). The exhaust goes by
/// time, not by way or sea. Was 30 % → empty in 1 min.
pub const EXHAUST_RISE: f64 = 0.05;
/// Within this of her trim (m) the rise eases off (`√(sinkage / ease)` of its rate): the
/// last water leaves slowly.
pub const EXHAUST_EASE: f64 = 1.3;
/// HP air in free m³ per m³ of reserve buoyancy. *Historical*: Type VIIC 800 m³ free air
/// (3.9 m³ at 205 atm) for 101 m³ of reserve.
pub const AIR_PER_RESERVE: f64 = 800.0 / 101.5;
/// HP-air recharge on the surface as a share of the capacity per second. *Historical*:
/// 2 m³/min of free air (U-570's compressor) on 800 m³.
pub const AIR_RECHARGE: f64 = 2.0 / 60.0 / 800.0;
/// Surfacing: the helmsman blows the main tanks once the reference depth is above this
/// (m; about periscope depth on a Type VIIC), rising on the planes until then. *Tuning*
/// (the usual practice: come up to periscope depth, look, then blow).
pub const BLOW_DEPTH: f64 = 6.0;
/// ... or at once when the planes give less than this rise (m/s) or the boat sinks faster.
pub const BLOW_PLANE_RATE: f64 = 0.2;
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
/// Suction coefficient C_s. *Tuning* (`documentation/simulation/physics-review-submarine.md` item 8).
pub const SUCTION_COEFF: f64 = 1.0;
/// Below this speed (m/s) the planes do nothing.
pub const PLANE_MIN_SPEED: f64 = 0.1;

/// Fastest speed with the snorkel raised (m/s). *Historical* (`documentation/simulation/physics-review-submarine.md`
/// item 4: faster tore the mast).
pub const SNORKEL_MAX_SPEED: f64 = 6.0 * KNOT;
/// Deepest keel depth for the snorkel: the class's `SnorkelDepth` plus this (m). *Data +
/// tuning* (review item 4).
pub const SNORKEL_DEPTH_MARGIN: f64 = 1.0;
/// Height of the snorkel head above the calm sea when the keel is at the class's snorkel
/// depth (m). *Tuning* (review item 4).
pub const SNORKEL_HEAD: f64 = 1.5;
/// The diesels stop after the head valve stayed shut this long (s). *Tuning* (review).
pub const SNORKEL_SHUT_TIME: f64 = 10.0;

/// Whether a crash dive may be ordered at keel depth `keel`: not from deeper than the
/// data's `CrashDepth`, the crash dive's target (the observer, 2026-12-13: "the game won't
/// start a crash dive if she's already deeper").
pub fn crash_allowed(depths: &super::params::Depths, keel: f64) -> bool {
    keel <= depths.crash
}

/// The keel depth (the depth gauge's datum) a crash dive settles at: the data's
/// `CrashDepth` itself (the observer, 2026-12-13: a stock crash dive goes all the way to the
/// ordered 70 m on the gauge and settles there, slowing as she nears it), no shallower
/// than 10 m below periscope depth (odd data).
pub fn crash_level(depths: &super::params::Depths) -> f64 {
    depths.crash.max(depths.periscope + 10.0).min(depths.max)
}

/// In a crash dive the planes are back to level this far above the ordered crash depth
/// (m), while she keeps sinking to it. Observed (the observer, 2026-12-13, screenshots,
/// `notes/observed/handling/dive-sequence.md`): a stock VIIC's bow planes hard over at 12
/// and 41 m, nearly in line at 57 m, straight at 60 m of the 70 m crash depth.
pub const CRASH_PLANES_LEVEL: f64 = 10.0;
/// ... easing back from hard over across this many metres before that (m). *Tuning* to
/// the same screenshots.
pub const CRASH_PLANES_EASE: f64 = 10.0;

/// Share of the planes' full dive in a crash dive to keel depth `target` at keel depth
/// `keel`: 1 down to [`CRASH_PLANES_EASE`] + [`CRASH_PLANES_LEVEL`] above the target,
/// falling linearly to 0 at [`CRASH_PLANES_LEVEL`] above it.
pub fn crash_plane_share(target: f64, keel: f64) -> f64 {
    ((target - CRASH_PLANES_LEVEL - keel) / CRASH_PLANES_EASE).clamp(0.0, 1.0)
}

/// Rigged for silent running, the crew pumps anyway once the boat sinks this far past the
/// ordered depth (m). *Guess.*
pub const SILENT_PUMP_SLIP: f64 = 20.0;

/// Silent-running depth creep (`Tuning::silent_depth_creep`): the ordered depth follows a
/// boat sinking past it only while she is within this many metres beyond the
/// depth-reached band (a fresh order further off stands). *Guess.*
pub const CREEP_WINDOW: f64 = 2.0;

/// The creep's gauge fault (the pack's add-on, a known defect): rigged for silent running
/// with the gauge's ordered depth below the seepage depth, a depth order shallower than it
/// by up to this many metres is not taken (the pack's example: 190 m after 200 m). *Our
/// choice* (the example's 10 m).
pub const CREEP_REFUSE_WINDOW: f64 = 10.0;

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

    /// Weight of the full negative tank (kg).
    pub fn negative_weight(&self) -> f64 {
        NEGATIVE_SHARE * self.mass
    }

    /// Mean upward suction of a seaway on a hull whose axis is `axis_depth` metres down
    /// (kg-equivalent): `C_s·ρ·L·B·k_p·(H_s/4)²·exp(−2·k_p·d)` (second-order wave force,
    /// `documentation/simulation/physics-review-submarine.md` item 8). The boat rises at periscope depth in a
    /// seaway unless trimmed heavy or held down by the planes.
    pub fn suction(&self, hs: f64, kp: f64, axis_depth: f64) -> f64 {
        let a = hs / 4.0;
        SUCTION_COEFF
            * WATER_DENSITY
            * self.length
            * self.beam
            * kp
            * a
            * a
            * (-2.0 * kp * axis_depth.max(0.0)).exp()
    }
}

/// The suction the crew trims the boat for at reference depth `depth` with the ordered
/// reference depth `target` (m below the surfaced trim): the suction (`at`, by reference
/// depth) at the deeper of the two. On the way down the trim tanks take in only what the
/// ordered depth needs, not the stronger suction just under the surface: taken in there,
/// the water left her heavy at the ordered depth for minutes while the pumps
/// ([`PUMP_RATE`]) put it out, held bow-up on the planes (a stock VIIC to periscope depth
/// in an 8 m/s sea: 2-3° for a minute and more), stopped sinking on past it. Coming up
/// she is trimmed for where she is, lighter than the ordered depth needs until she gets
/// there (the valves flood in seconds, [`TRIM_FLOOD_RATE`]). *Our choice*: the crew trims
/// for the depth being made.
pub fn trim_suction(depth: f64, target: f64, at: impl Fn(f64) -> f64) -> f64 {
    at(depth.max(target))
}

/// Share of the reserve buoyancy under water at reference depth `depth` (m below the
/// surfaced trim): `d / AWASH_DEPTH`, all of it once the deck is under; above the trim
/// negative (the hull out of the water pushes down).
pub fn reserve_under(depth: f64) -> f64 {
    (depth / AWASH_DEPTH).min(1.0)
}

/// Lift (share of the reserve) the usual blow must leave a heavy boat for the chief to stop
/// there ([`blow_stop`]). *Our choice*: about 10 t on a Type VIIC, a rise of some 0.7 m/s.
pub const BLOW_MARGIN: f64 = 0.1;

/// Where the HP-air blow stops (share of the main tanks still flooded): at the exhaust
/// share ([`EXHAUST_FLOAT`]), unless the boat's out-of-trim weight `heavy` (damage water,
/// trim and dive tank; kg) leaves her less than [`BLOW_MARGIN`] of the reserve (`reserve`
/// kg) of lift with the tanks blown that far: then the chief blows them dry, the air's
/// whole lift (*our choice*; physics: the usual blow would leave her sinking, or hanging
/// neutral below the surface).
pub fn blow_stop(heavy: f64, reserve: f64) -> f64 {
    let usual = reserve_under(EXHAUST_FLOAT);
    if heavy + BLOW_MARGIN * reserve >= reserve * (1.0 - usual) {
        0.0
    } else {
        usual
    }
}

/// Where a boat with the main tanks `flood` full floats (m below her surfaced trim): the
/// inverse of [`reserve_under`], 0 ..= [`AWASH_DEPTH`].
pub fn float_depth(flood: f64) -> f64 {
    flood.clamp(0.0, 1.0) * AWASH_DEPTH
}

/// The exhaust blow's rate (share of the main tanks per second) with the tanks `flood`
/// full: her waterline rises at [`EXHAUST_RISE`], easing off within [`EXHAUST_EASE`] of her
/// trim.
pub fn exhaust_rate(flood: f64) -> f64 {
    let sink = float_depth(flood);
    EXHAUST_RISE * (sink / EXHAUST_EASE).sqrt().min(1.0) / AWASH_DEPTH
}

/// The pumps' rate at reference depth `depth` (kg/s): [`PUMP_RATE`]`·max(0, 1 − d/d_pump)`.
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

/// The hull's pitch for the path angle `path` (+ = up): the path, but no steeper than the
/// hull caps ([`DIVE_PITCH_CAP`], [`CRASH_PITCH_CAP`] in a crash dive, [`RISE_PITCH_CAP`]
/// up, [`BLOW_PITCH_CAP`] blowing to the surface).
pub fn hull_pitch(path: f64, crash: bool, surfacing: bool) -> f64 {
    let down = if crash {
        CRASH_PITCH_CAP
    } else {
        DIVE_PITCH_CAP
    };
    let up = if surfacing {
        BLOW_PITCH_CAP
    } else {
        RISE_PITCH_CAP
    };
    path.clamp(-down, up)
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

/// The path angle the depth helmsman wants for the vertical speed `wanted` (+ = up) when
/// the buoyancy alone gives `drift`: `asin(clamp((w* − w_b)/u, −sin γ_down, sin γ_up))`.
pub fn wanted_pitch(wanted: f64, drift: f64, u: f64, (down, up): (f64, f64)) -> f64 {
    if u.abs() < PLANE_MIN_SPEED || (down <= 0.0 && up <= 0.0) {
        return 0.0;
    }
    ((wanted - drift) / u.abs())
        .clamp(-down.max(0.0).sin(), up.max(0.0).sin())
        .asin()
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

/// The depth helmsman's wanted vertical speed (m/s, up positive) for a depth error `error`
/// (m, positive when the ordered depth is deeper) at vertical speed `w` and speed `u`:
/// `−error / DEPTH_TAU`, but no faster than he can still check before the depth. He takes
/// the angle off at `brake` ([`BRAKE_SHARE`], [`CRASH_BRAKE_SHARE`]) × [`PITCH_RATE`] ×
/// `authority` (a deceleration of about `u·θ̇`) after the vertical lag, so the cap is
/// `√(2·a·(|error| − w_closing·VERTICAL_TAU))`.
pub fn helmsman_rate(error: f64, w: f64, u: f64, authority: f64, brake: f64) -> f64 {
    use super::model::{DEPTH_TAU, VERTICAL_TAU};
    // Never more than the planes' steepest path gives: the helmsman takes out-of-trim
    // drift (the negative tank) off the angle instead of adding it.
    let down = (u.abs() * PATH_CAP.sin()).min(MAX_DEPTH_RATE);
    let up = (u.abs() * RISE_PATH_CAP.sin()).min(MAX_DEPTH_RATE);
    let wanted = (-error / DEPTH_TAU).clamp(-down, up);
    let closing = (-w * error.signum()).max(0.0);
    let brake =
        brake * u.abs().max(PLANE_MIN_SPEED) * PITCH_RATE * authority.clamp(PITCH_RATE_FLOOR, 1.0);
    let reach = (error.abs() - closing * VERTICAL_TAU).max(0.0);
    let cap = (2.0 * brake * reach).sqrt();
    wanted.clamp(-cap, cap)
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
    fn angle_caps() {
        let fast = 8.0 * KNOT;
        assert_eq!(path_limits(fast * fast, 1.0), (PATH_CAP, RISE_PATH_CAP));
        const { assert!(CRASH_PITCH_CAP <= 20.0 * DEG && RISE_PITCH_CAP <= 13.0 * DEG) };
        // The hull keeps its own caps while the path is steeper.
        assert_eq!(hull_pitch(-PATH_CAP, false, false), -DIVE_PITCH_CAP);
        assert_eq!(hull_pitch(-PATH_CAP, true, false), -CRASH_PITCH_CAP);
        assert_eq!(hull_pitch(PATH_CAP, false, false), RISE_PITCH_CAP);
        assert_eq!(hull_pitch(PATH_CAP, false, true), BLOW_PITCH_CAP);
        assert_eq!(hull_pitch(-5.0 * DEG, false, false), -5.0 * DEG);
        assert!((afloat_pitch(0.0) - 2.0 * DEG).abs() < 1e-12);
        assert!((afloat_pitch(1.0) - 10.0 * DEG).abs() < 1e-12);
        // A wanted rise is clamped at the cap.
        let up = wanted_pitch(5.0, 0.0, fast, path_limits(fast * fast, 1.0));
        assert!((up - RISE_PATH_CAP).abs() < 1e-9);
        // Rate-limited: at most 1.5°/s whatever the lag asks.
        let p = pitch_step(0.0, 15.0 * DEG, 1.0, 0.1, 1.0);
        assert!((p - PITCH_RATE).abs() < 1e-12);
        // Damaged planes are slow, not frozen.
        assert!(pitch_step(0.0, 15.0 * DEG, 0.0, 0.1, 1.0) > 0.0);
    }

    #[test]
    fn suction_at_periscope_depth() {
        let v = viic();
        // 10 m/s wind: H_s about 2 m, T_p about 7 s.
        let kp = (std::f64::consts::TAU / 7.0f64).powi(2) / G;
        let at = |d: f64| v.suction(2.0, kp, d);
        println!(
            "suction, H_s 2 m: axis 9 m {:.1} t, 15 m {:.1} t, 30 m {:.2} t",
            at(9.0) / 1e3,
            at(15.0) / 1e3,
            at(30.0) / 1e3
        );
        assert!(at(9.0) > 1.0e3 && at(30.0) < 0.1 * at(9.0));
    }

    #[test]
    fn crash_planes_ease_to_level_ten_metres_short() {
        assert_eq!(crash_plane_share(70.0, 41.0), 1.0);
        assert!((crash_plane_share(70.0, 55.0) - 0.5).abs() < 1e-12);
        assert_eq!(crash_plane_share(70.0, 60.0), 0.0);
        assert_eq!(crash_plane_share(70.0, 68.0), 0.0);
    }

    #[test]
    fn lift_holds_ten_tonnes_at_six_knots() {
        let v = viic();
        assert!(v.lift(6.0 * KNOT) >= 9.9e3);
        assert!(v.lift(2.0 * KNOT) < 2.0e3);
    }

    #[test]
    fn a_heavy_boat_is_blown_dry() {
        let v = viic();
        let usual = reserve_under(EXHAUST_FLOAT);
        // Trimmed or a little heavy: the usual blow, then the exhaust.
        assert_eq!(blow_stop(0.0, v.reserve), usual);
        assert_eq!(blow_stop(0.5 * v.reserve, v.reserve), usual);
        // Neutral at the usual stop (she would hang there): dry.
        assert_eq!(blow_stop(0.69 * v.reserve, v.reserve), 0.0);
        // Heavier than the usual blow lifts: dry.
        assert_eq!(blow_stop(0.77 * v.reserve, v.reserve), 0.0);
    }
}
