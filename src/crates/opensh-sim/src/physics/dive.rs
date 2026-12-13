//! The make-depth sequence of a submarine (`documentation/simulation/physics.md`, "Physics", the
//! dive sequence): the diving planes and their rates, the bow planes rigged out and folded,
//! the dive (negative) tank flooded to go down and pumped back to its trim level at the
//! depth, the main ballast flooding faster as the tanks go deeper, and the diesels' change
//! to the motors once the boat is under.
//!
//! The order of events follows the owner's account of the original (the owner,
//! 2026-12-13, `notes/observed/handling/dive-sequence.md`): a periscope-depth order from the surface
//! opens the vents and floods the dive tank at once, the stern planes swing to full dive at
//! about 3°/s, the bow planes (folded flat against the hull surfaced) unfold at about 10°/s
//! and come into play after about 8 s; flooding is slow at first and quickens as she
//! settles; the diesels stop about 5 s after she is fully submerged; at the depth the planes
//! ease off and the dive tank is pumped back to half. From deeper, the order brings her up
//! on the planes and by emptying the dive tank, the main ballast not blown. The data has no
//! plane rate, plane stop, unfolding time or dive-tank value (`notes/formats/sim/README.md`: the
//! planes' `drag` and `prop_fact` only): those are the owner's figures.

use std::f64::consts::PI;

const DEG: f64 = PI / 180.0;

/// Rate of the stern planes (rad/s, 3°/s). The owner, 2026-12-13: "about 3°/s, about 10 s
/// to their 30° stop" ([`super::MAX_PLANE_ANGLE`]).
pub const STERN_PLANE_RATE: f64 = 3.0 * DEG;
/// Rate of the bow planes once rigged out (rad/s). *Tuning* (the owner gives only their
/// unfolding rate, about 10°/s): 6°/s lets the planes reverse a 1.2 m/s dive as the owner's
/// "maintain depth" runs show (`notes/observed/handling/handling-response.md`: 17 m past 42 m) with the observed
/// dead time of a dive from periscope depth (`notes/observed/handling/diving.md`); with 3°/s the two need dead
/// times 2 s apart (2026-12-13).
pub const BOW_PLANE_RATE: f64 = 6.0 * DEG;
/// Time to rig the bow planes out from flat against the hull, or to fold them (s). The
/// owner, 2026-12-13: they unfold at about 10°/s and "take about 8 s to come into play".
pub const BOW_UNFOLD_TIME: f64 = 8.0;
/// The bow planes fold only once within this angle of level (rad). *Guess.*
pub const BOW_FOLD_ANGLE: f64 = 1.0 * DEG;
/// The diesels stop and the motors take over this long after the boat is fully submerged
/// (the tower top under) in an ordinary dive (s). The owner, 2026-12-13: "about 5 s after
/// that: diesels stop, electric motors take over". A crash dive too, but from its order she
/// makes no more than the motors would (`physics::surfaced_motor_speed`, observed
/// 2026-12-12).
pub const DIESEL_CHANGEOVER: f64 = 5.0;
/// Surfacing, the diesels take over again this long after the hull is up (s); the motors
/// drive until then. The owner, 2026-12-13 (engine sound): "only once she's fully up,
/// about 8 s after the hull clears".
pub const DIESEL_RESTART: f64 = 8.0;
/// A freshly surfaced boat that settles back below the surfaced depth by less than this
/// (m) while her tanks are still being blown keeps counting down to [`DIESEL_RESTART`].
/// *Guess.*
pub const RESTART_DIP: f64 = 1.0;
/// The dive tank's trim level: half full the boat is neutral; full she is heavy by the
/// tank's weight ([`super::vertical::Vertical::negative_weight`]), empty light by as much.
/// The owner, 2026-12-13: the dive tank "floods fully to push her down", at the depth "is
/// pumped back to half to stop the sinking", and from deeper the boat comes up "by
/// emptying the dive tank".
pub const DIVE_TANK_TRIM: f64 = 0.5;
/// The dive tank is full (or empty) for a depth change of more than this (m) still to go
/// ([`dive_tank_target`]). *Tuning.*
pub const DIVE_TANK_BAND: f64 = 3.0;
/// The chief brings the dive tank back to its trim this long before the boat reaches the
/// ordered depth at her present vertical speed (s): the tank's own time to half plus the
/// boat's vertical lag. *Tuning* (overshoot about 1 m stopped: the owner, 2026-12-13,
/// "expect about 1 m overshoot past the depth and settle back").
pub const DIVE_TANK_LEAD: f64 = 12.0;
/// An ordinary dive floods the main tanks at this share of a crash dive's rate (the vents
/// opened in turn, not all at once). *Tuning* to the owner's account (2026-12-13): the hull
/// goes under about 20-30 s after a periscope-depth order from the surface, while a crash
/// dive "floods everything" (a crash-diving VIIC is awash after about 15 s, observed
/// 2026-12-12). 0.3 of the 4.29 s [`super::vertical::FLOOD_TIME`] is the rate 0.4 gave of
/// the earlier 5.72 s: the near-surface refit of the crash dive leaves ordinary dives as
/// they were.
pub const ORDINARY_FLOOD_SHARE: f64 = 0.3;
/// Share of the main tanks' full flooding rate with the boat just surfaced (the tanks just
/// under water). The owner, 2026-12-13: about 1/3.
pub const FLOOD_SHARE_SURFACED: f64 = 1.0 / 3.0;
/// Depth scale of the flooding share's approach to the full rate (m, keel below its
/// surfaced draught). Through the owner's estimates (2026-12-13) on a VIIC (draught 4.5 m):
/// about 1/2 at periscope depth (12 m keel, 7.5 m below the draught) and 3/4 by 30 m keel
/// (25.5 m below): `1 − (2/3)·e^(−d/26 m)` meets both to 0.01.
pub const FLOOD_SHARE_DEPTH: f64 = 26.0;

/// Share of the main tanks' full flooding rate (`1 / flood_time`) with the keel `depth`
/// metres below its surfaced draught: `1 − (1 − s₀)·e^(−d/d₀)`, `s₀` =
/// [`FLOOD_SHARE_SURFACED`], `d₀` = [`FLOOD_SHARE_DEPTH`]; 1/3 surfaced, 1/2 at periscope
/// depth, 3/4 by 30 m, approaching full deeper (the owner, 2026-12-13: "the tanks fill
/// slowly near the surface, faster as she goes down"; ordinary and crash dives alike).
pub fn flood_share(depth: f64) -> f64 {
    1.0 - (1.0 - FLOOD_SHARE_SURFACED) * (-depth.max(0.0) / FLOOD_SHARE_DEPTH).exp()
}

/// Out-of-trim weight of the dive tank at `fill` (0..1, + = heavy, kg-equivalent):
/// `(fill − trim) · 2 · weight` with `weight` the tank's swing (full: heavy by `weight`).
pub fn dive_tank_weight(fill: f64, weight: f64) -> f64 {
    (fill - DIVE_TANK_TRIM) * 2.0 * weight
}

/// A depth order given while the tower top is still out of the water (a dive from the
/// surface under way) reaches the planes after this share of
/// [`super::orders::PLANES_DELAY`]; on the surface at once. *Tuning* to the owner's runs of
/// 2026-12-12 (`notes/observed/handling/handling-response.md`): maintain depth pressed at 10 m in a
/// dive from the surface at flank, deepest about 9 m further after about 20 s.
pub const TOWER_OUT_DELAY_SHARE: f64 = 0.5;

/// Lag of the boat's path behind the angle the planes set (s). *Tuning* (was the 3 s pitch
/// lag behind the planes' order, `model::PITCH_TAU`, before the planes had their own
/// rate): keeps the observed start of a dive from periscope depth (12.5 s) and the
/// overshoots after "maintain depth" (`notes/observed/handling/handling-response.md`).
pub const PATH_TAU: f64 = 1.5;

/// Where the chief wants the dive tank (0..1) for an ordered keel depth `error` metres
/// deeper than the boat (+ = go down) at vertical speed `w` (m/s, + = up): going down
/// between the trim and full, coming up between empty and the trim, by the depth still to
/// go [`DIVE_TANK_LEAD`] seconds ahead (`error + w·lead`): full (or empty) more than
/// [`DIVE_TANK_BAND`] from the depth, back to the trim as she reaches it. The tank never
/// brakes past the trim (the owner, 2026-12-13: flooded fully to go down, pumped back to
/// half at the depth; emptied to come up).
pub fn dive_tank_target(error: f64, w: f64) -> f64 {
    let ahead = error + w * DIVE_TANK_LEAD;
    let fill = DIVE_TANK_TRIM + 0.5 * ahead / DIVE_TANK_BAND;
    if error >= 0.0 {
        fill.clamp(DIVE_TANK_TRIM, 1.0)
    } else if w < 0.0 {
        // Still going down: the planes check her first.
        DIVE_TANK_TRIM
    } else {
        fill.clamp(0.0, DIVE_TANK_TRIM)
    }
}

/// One plane angle after `dt` towards `target` at `rate` (rad, rad/s), within
/// ±[`super::MAX_PLANE_ANGLE`].
pub fn slew(angle: f64, target: f64, rate: f64, dt: f64) -> f64 {
    let m = super::MAX_PLANE_ANGLE;
    let step = rate.max(0.0) * dt;
    angle + (target.clamp(-m, m) - angle).clamp(-step, step)
}

/// The planes' deflection as a share of their stop (−1..1, + = rise), weighted by the lift
/// each set gives: `flows` `[bow, stern]` from
/// [`SubmarineHandling::plane_flows`](super::handling::SubmarineHandling::plane_flows),
/// the bow planes' share × `bow_out`. 0 with no flow.
pub fn deflection(planes: [f64; 2], flows: [f64; 2], bow_out: f64) -> f64 {
    let wb = flows[0].max(0.0) * bow_out.clamp(0.0, 1.0);
    let ws = flows[1].max(0.0);
    let total = wb + ws;
    if total <= 0.0 {
        return 0.0;
    }
    ((wb * planes[0] + ws * planes[1]) / (total * super::MAX_PLANE_ANGLE)).clamp(-1.0, 1.0)
}

/// The bow planes' rigging after `dt`: towards out (1) when `wanted`, else towards folded
/// (0) once the planes are within [`BOW_FOLD_ANGLE`] of level, at 1 / [`BOW_UNFOLD_TIME`]
/// per second.
pub fn rig_bow_planes(out: f64, wanted: bool, bow_angle: f64, dt: f64) -> f64 {
    let step = dt / BOW_UNFOLD_TIME;
    if wanted {
        (out + step).min(1.0)
    } else if bow_angle.abs() <= BOW_FOLD_ANGLE {
        (out - step).max(0.0)
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::MAX_PLANE_ANGLE;
    use super::*;

    #[test]
    fn stern_planes_reach_their_stop_in_ten_seconds() {
        let dt = 0.1;
        let mut a = 0.0;
        let mut t = 0.0;
        while a > -MAX_PLANE_ANGLE + 1e-9 {
            a = slew(a, -MAX_PLANE_ANGLE, STERN_PLANE_RATE, dt);
            t += dt;
        }
        assert!((t - 10.0).abs() < 0.11, "{t}");
        // Never past the stop.
        assert_eq!(slew(a, -2.0, STERN_PLANE_RATE, dt), -MAX_PLANE_ANGLE);
    }

    #[test]
    fn bow_planes_unfold_in_eight_seconds_and_fold_only_level() {
        let dt = 0.1;
        let mut out = 0.0;
        for _ in 0..40 {
            out = rig_bow_planes(out, true, 0.0, dt);
        }
        assert!((out - 0.5).abs() < 1e-9);
        for _ in 0..41 {
            out = rig_bow_planes(out, true, 0.0, dt);
        }
        assert_eq!(out, 1.0);
        // Not folded while still set.
        assert_eq!(rig_bow_planes(out, false, 10.0 * DEG, dt), 1.0);
        assert!(rig_bow_planes(out, false, 0.0, dt) < 1.0);
    }

    #[test]
    fn deflection_weights_the_planes_by_their_flow() {
        let full = MAX_PLANE_ANGLE;
        // Folded bow planes: the stern planes alone.
        assert_eq!(deflection([0.0, -full], [1.0, 1.0], 0.0), -1.0);
        // Out and level: half the authority from the stern planes at full.
        assert!((deflection([0.0, -full], [1.0, 1.0], 1.0) + 0.5).abs() < 1e-12);
        assert_eq!(deflection([full, full], [1.0, 1.0], 1.0), 1.0);
        assert_eq!(deflection([full, full], [0.0, 0.0], 1.0), 0.0);
    }

    #[test]
    fn flooding_quickens_as_she_settles() {
        // The owner's estimates on a VIIC (draught 4.5 m): surfaced, periscope depth (12 m),
        // 30 m, deeper.
        assert!((flood_share(0.0) - 1.0 / 3.0).abs() < 1e-12);
        assert!((flood_share(7.5) - 0.5).abs() < 0.01);
        assert!((flood_share(25.5) - 0.75).abs() < 0.01);
        assert!(flood_share(100.0) > 0.98 && flood_share(100.0) < 1.0);
        assert_eq!(flood_share(-3.0), flood_share(0.0));
    }

    #[test]
    fn dive_tank_full_down_empty_up_half_at_the_depth() {
        assert_eq!(dive_tank_target(20.0, 0.0), 1.0);
        assert_eq!(dive_tank_target(-20.0, 0.0), 0.0);
        assert_eq!(dive_tank_target(0.0, 0.0), DIVE_TANK_TRIM);
        // Sinking at 1 m/s with 8 m to go: back at the trim, never lighter.
        assert_eq!(dive_tank_target(8.0, -1.0), DIVE_TANK_TRIM);
        assert_eq!(dive_tank_target(-8.0, 1.0), DIVE_TANK_TRIM);
        // Coming up: emptied once she no longer sinks.
        assert_eq!(dive_tank_target(-20.0, -0.5), DIVE_TANK_TRIM);
        assert_eq!(dive_tank_target(-20.0, 0.1), 0.0);
        // Rising towards a deeper depth: full.
        assert_eq!(dive_tank_target(8.0, 1.0), 1.0);
        assert_eq!(dive_tank_weight(DIVE_TANK_TRIM, 3.5e3), 0.0);
        assert_eq!(dive_tank_weight(1.0, 3.5e3), 3.5e3);
        assert_eq!(dive_tank_weight(0.0, 3.5e3), -3.5e3);
    }
}
