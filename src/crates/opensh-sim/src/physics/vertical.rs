//! The submarine's vertical plane: buoyancy, ballast, planes-set pitch and HP air
//! (`documentation/physics-review-submarine.md` items 1 and 2; `documentation/simulation.md`,
//! "Physics").
//!
//! Forces are written as masses (kg-equivalent weight, + = up). The boat floats on its
//! reserve buoyancy `R = m_sub − m_surf`: flooding the main ballast tanks removes `R·flood`
//! and the boat settles until the reserve still above water matches what is left. Once
//! under, a trimmed boat with flooded tanks is neutral: only the planes (which set the pitch,
//! `w = u·sin θ`) or out-of-trim weight (damage flooding, the negative tank) move it.

use std::f64::consts::PI;

use super::KNOT;
use super::model::G;

const DEG: f64 = PI / 180.0;

/// Sea-water density (kg/m³).
pub const WATER_DENSITY: f64 = 1025.0;
/// Reference depth (m below the surfaced trim) at which the deck goes under and the reserve
/// above water is gone. *Historical*: Type VIIC about 1.3 m from the surfaced waterline to
/// the deck (`physics-review-submarine.md` item 1).
pub const AWASH_DEPTH: f64 = 1.3;
/// Reserve buoyancy as a share of the surfaced mass when the class has no submerged mass.
/// *Historical*: Type VIIC 104 t on 769 t.
pub const RESERVE_SHARE: f64 = 0.135;
/// Largest pitch the planes hold in a normal depth change (15°). *Historical* 12-15°.
pub const PITCH_CAP: f64 = 15.0 * DEG;
/// Largest pitch in a crash dive (25°). *Historical* (up to 30°).
pub const CRASH_PITCH_CAP: f64 = 25.0 * DEG;
/// Pitch the planes reach at [`PLANE_SPEED_REF`]; it grows with the square of the speed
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
/// Time to flood the main ballast tanks with the vents open (s). *Tuning* to the manual's
/// crash dive (Type VIIC 27 s to periscope depth, *data*); the review's shared default.
pub const FLOOD_TIME: f64 = 26.0;
/// Time to blow the main tanks with HP air down to [`EXHAUST_SHARE`] at the surface (s).
/// *Tuning.*
pub const AIR_BLOW_TIME: f64 = 20.0;
/// The HP-air blow stops at this flooded share; the diesel exhaust (low-pressure blower)
/// finishes. *Tuning.*
pub const EXHAUST_SHARE: f64 = 0.3;
/// Time for the exhaust blow from [`EXHAUST_SHARE`] to empty (s, 3 min). *Tuning.*
pub const EXHAUST_TIME: f64 = 180.0;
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
/// 30-80 m³/h, trim pump 18-21.5 m³/h (`physics-review-submarine.md` item 2); about
/// 55 m³/h.
pub const PUMP_RATE: f64 = 15.0;
/// Depth (m) at which the pumps no longer work against the sea pressure. *Tuning.*
pub const PUMP_DEPTH: f64 = 200.0;
/// Water the trim and compensating tanks can take in to make the boat heavier, as a share
/// of the submerged mass. *Guess* (about 13 t on a Type VIIC).
pub const TRIM_CAPACITY: f64 = 0.015;
/// Rate of flooding the trim/compensating tanks through their valves (kg/s). *Guess*
/// (gravity flooding is much quicker than pumping out).
pub const TRIM_FLOOD_RATE: f64 = 100.0;
/// Suction coefficient C_s. *Tuning* (`physics-review-submarine.md` item 8).
pub const SUCTION_COEFF: f64 = 1.0;
/// Below this speed (m/s) the planes do nothing.
pub const PLANE_MIN_SPEED: f64 = 0.1;

/// Fastest speed with the snorkel raised (m/s). *Historical* (`physics-review-submarine.md`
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

/// Rigged for silent running, the crew pumps anyway once the boat sinks this far past the
/// ordered depth (m). *Guess.*
pub const SILENT_PUMP_SLIP: f64 = 20.0;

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
    /// `flood` full and `trim` kg out of trim (+ = heavy): `R·(1 − flood) − R·above(d) −
    /// trim`. Above the surfaced trim the hull out of the water pushes down.
    pub fn buoyancy(&self, depth: f64, flood: f64, trim: f64) -> f64 {
        let above = ((AWASH_DEPTH - depth) / AWASH_DEPTH).max(0.0);
        self.reserve * (1.0 - flood) - self.reserve * above - trim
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
    /// `physics-review-submarine.md` item 8). The boat rises at periscope depth in a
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

/// The pumps' rate at reference depth `depth` (kg/s): [`PUMP_RATE`]`·max(0, 1 − d/d_pump)`.
pub fn pump_rate(depth: f64) -> f64 {
    PUMP_RATE * (1.0 - depth.max(0.0) / PUMP_DEPTH).max(0.0)
}

/// Largest pitch the planes can hold at speed `u` (rad): `min(cap, θ_ref·(u/u_ref)²)`,
/// times `authority` (plane health × diving crew, 0..1).
pub fn pitch_limit(u: f64, crash: bool, authority: f64) -> f64 {
    let cap = if crash { CRASH_PITCH_CAP } else { PITCH_CAP };
    let r = u / PLANE_SPEED_REF;
    cap.min(PLANE_PITCH_REF * r * r) * authority.clamp(0.0, 1.0)
}

/// The pitch the depth helmsman wants for the vertical speed `wanted` (+ = up) when the
/// buoyancy alone gives `drift`: `asin(clamp((w* − w_b)/u, ±sin θ_max))`.
pub fn wanted_pitch(wanted: f64, drift: f64, u: f64, limit: f64) -> f64 {
    if u.abs() < PLANE_MIN_SPEED || limit <= 0.0 {
        return 0.0;
    }
    let s = limit.sin();
    ((wanted - drift) / u.abs()).clamp(-s, s).asin()
}

/// Settled vertical speed from the planes at speed `u` and pitch `pitch`: `u·sin θ`.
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
        // Half flooded: settles half-way to awash.
        assert!(v.buoyancy(0.5 * AWASH_DEPTH, 0.5, 0.0).abs() < 1e-6);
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
        for kt in [1.0, 2.0, 4.0, 6.0] {
            let u = kt * KNOT;
            let w = plane_rate(u, pitch_limit(u, false, 1.0));
            println!(
                "{kt} kt: pitch {:.1}°, w {w:.2} m/s",
                pitch_limit(u, false, 1.0) / DEG
            );
        }
        let w4 = plane_rate(4.0 * KNOT, pitch_limit(4.0 * KNOT, false, 1.0));
        let w2 = plane_rate(2.0 * KNOT, pitch_limit(2.0 * KNOT, false, 1.0));
        assert!((0.40..0.55).contains(&w4) && w2 < 0.1, "{w4} {w2}");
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
    fn lift_holds_ten_tonnes_at_six_knots() {
        let v = viic();
        assert!(v.lift(6.0 * KNOT) >= 9.9e3);
        assert!(v.lift(2.0 * KNOT) < 2.0e3);
    }
}
