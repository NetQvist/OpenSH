//! The make-depth sequence of a submarine (`documentation/simulation/physics.md`, "Physics", the
//! dive sequence): the diving planes and their rates, the bow planes rigged out and folded,
//! the dive (negative) tank flooded to go down and pumped back to its trim level at the
//! depth, the main ballast flooding faster as the tanks go deeper, and the change between
//! the diesels and the motors as she passes her `SurfaceDepth` ([`step_changeover`]).
//!
//! The order of events follows the observer's account of the original (the observer,
//! 2026-12-13, `notes/observed/handling/dive-sequence.md`): a periscope-depth order from the surface
//! opens the vents and floods the dive tank at once, the stern planes swing to full dive at
//! about 3°/s, the bow planes (folded flat against the hull surfaced) unfold at about 10°/s
//! and come into play after about 8 s; flooding is slow at first and quickens as she
//! settles; at the depth the planes ease off and the dive tank is pumped back to half. From deeper, the order brings her up
//! on the planes and by emptying the dive tank, the main ballast not blown. The data has no
//! plane rate, plane stop, unfolding time or dive-tank value (`notes/formats/sim/README.md`: the
//! planes' `drag` and `prop_fact` only): those are the observer's figures.

use std::f64::consts::PI;

use super::KNOT;

const DEG: f64 = PI / 180.0;

/// Rate of the stern planes (rad/s, 3°/s). The observer, 2026-12-13: "about 3°/s, about 10 s
/// to their 30° stop" ([`super::MAX_PLANE_ANGLE`]).
pub const STERN_PLANE_RATE: f64 = 3.0 * DEG;
/// Rate of the bow planes once rigged out (rad/s). *Tuning* (the observer gives only their
/// unfolding rate, about 10°/s): 6°/s lets the planes reverse a 1.2 m/s dive as the observer's
/// "maintain depth" runs show (`notes/observed/handling/handling-response.md`: 17 m past 42 m) with the observed
/// dead time of a dive from periscope depth (`notes/observed/handling/diving.md`); with 3°/s the two need dead
/// times 2 s apart (2026-12-13).
pub const BOW_PLANE_RATE: f64 = 6.0 * DEG;
/// Way lost to the planes put hard over: the planes give the same lift at every speed
/// (their angle ∝ 1/v²), so their drag is about constant and takes this speed off in the
/// square, `v_d² = v² − deflection·u²` (m/s), but no more than [`PLANE_DRAG_FLOOR`] of the
/// speed. *Tuning* to the dives observed by an agent playing the original stock game
/// (2026-12-12, `notes/observed/handling/diving.md`; whole knots): a VIIC at ahead standard
/// makes 6 kn level and 5 diving (0.85 m/s down), at flank 8 level and 7 diving (1.2 m/s
/// down), at slow 3 level and 2 diving (see [`PLANE_DRAG_FLOOR`]); crash dives 6 kn under.
/// Here standard 5.2 kn diving (0.89 m/s at [`super::vertical::PATH_CAP`]), flank 6.8.
pub const PLANE_DRAG: f64 = 3.25 * KNOT;
/// The least share of the speed the planes leave (see [`PLANE_DRAG`]). *Tuning*: ahead slow
/// 3 kn level, 2 kn diving on the gauge (2.5 here), and the slow dive's 16 m at 78 s and
/// 32 m at 156 s (2/3 sinks too slowly: 25 m at 156 s; ours still about half the record's rate, open).
pub const PLANE_DRAG_FLOOR: f64 = 0.83;

/// Steady speed through the water with the planes at `deflection` (0..1 of hard over) for a
/// steady speed `v` with them level (m/s; see [`PLANE_DRAG`]).
pub fn plane_drag_speed(v: f64, deflection: f64) -> f64 {
    let k = deflection.clamp(0.0, 1.0);
    let squared = (v * v - k * PLANE_DRAG * PLANE_DRAG).max(0.0).sqrt();
    squared.max(v * (1.0 - k * (1.0 - PLANE_DRAG_FLOOR)))
}
/// Time to rig the bow planes out from flat against the hull, or to fold them (s). The
/// observer, 2026-12-13: they unfold at about 10°/s and "take about 8 s to come into play".
pub const BOW_UNFOLD_TIME: f64 = 8.0;
/// The bow planes fold only once within this angle of level (rad). *Guess.*
pub const BOW_FOLD_ANGLE: f64 = 1.0 * DEG;
/// Changing between the diesels and the motors (the observer, 2026-12-14,
/// `notes/observed/handling/dive-sequence.md`, "Diesels and motors: the changeover"; every
/// time an *estimate*): the clock runs while the keel is deeper than the boat's
/// `SurfaceDepth` (data, `Depths::surface`) and back while she is shallower, between 0
/// (fully surfaced) and this (fully submerged, s).
pub const SUBMERGE_TIME: f64 = 8.0;
/// The diesels' power fades evenly from full to none over this much of the clock (s): the
/// exhaust going under, like a governor closing. Back above `SurfaceDepth` the clock runs
/// back and the power returns below it (more than halfway back to surfaced). *Estimate.*
pub const DIESEL_FADE: f64 = 4.0;
/// Fully submerged, the crew waits this long with nothing driving her before the motors
/// are engaged (s); back above `SurfaceDepth` meanwhile the wait starts over. *Estimate.*
pub const MOTOR_WAIT: f64 = 5.0;
/// The shafts follow their target revolutions (the plant's power at the throttle) about
/// this far behind (s; a first-order lag: about 3 s to spin up or wind down). *Estimate.*
pub const SHAFT_TAU: f64 = 1.0;

/// Unless a dive is ordered, a boat within this (m) of her surfaced trim counts as above
/// `SurfaceDepth`, so riding low while her tanks are still being blown does not run the
/// changeover clock. *Guess.*
pub const RESTART_DIP: f64 = 1.0;

/// The diesels' share of their power at changeover clock `clock` (s): full surfaced,
/// fading evenly to none over [`DIESEL_FADE`].
pub fn diesel_power(clock: f64) -> f64 {
    (1.0 - clock / DIESEL_FADE).clamp(0.0, 1.0)
}

/// The plant's changeover after `dt` with the keel `below` the boat's `SurfaceDepth`:
/// `clock` towards [`SUBMERGE_TIME`] below, towards 0 above; on the diesels, once fully
/// submerged the crew waits [`MOTOR_WAIT`] (`wait`, s) and then engages the motors
/// (`motors`); on the motors, the diesels take over the moment she is fully surfaced.
/// Surfacing has no wait. Back above `SurfaceDepth` during the wait the wait starts over
/// and the diesels stay.
pub fn step_changeover(clock: &mut f64, motors: &mut bool, wait: &mut f64, below: bool, dt: f64) {
    *clock = if below {
        (*clock + dt).min(SUBMERGE_TIME)
    } else {
        (*clock - dt).max(0.0)
    };
    if *motors {
        *wait = 0.0;
        if *clock <= 0.0 {
            *motors = false;
        }
    } else if below && *clock >= SUBMERGE_TIME {
        *wait += dt;
        if *wait + 1e-9 >= MOTOR_WAIT {
            *motors = true;
            *wait = 0.0;
        }
    } else {
        *wait = 0.0;
    }
}

/// The dive tank's trim level: half full the boat is neutral; full she is heavy by the
/// tank's weight ([`super::vertical::Vertical::negative_weight`]), empty light by as much.
/// The observer, 2026-12-13: the dive tank "floods fully to push her down", at the depth "is
/// pumped back to half to stop the sinking", and from deeper the boat comes up "by
/// emptying the dive tank".
pub const DIVE_TANK_TRIM: f64 = 0.5;
/// The dive tank's fill while the boat descends under water with planes that give
/// nothing ([`descent_fill`]; the observer, 2026-12-14, `notes/observed/handling/dive-sequence.md`,
/// "Tanks and planes in a dive": below periscope depth part of the descent is "the small
/// extra weight of the diving tank, flooded while descending and trimmed back when
/// levelling"; slow, "she goes down mostly on the tanks' weight"; stopped, "she sinks only
/// as far as the extra weight carries her"): heavy by `2·(fill − trim)` of the tank's
/// weight. *Fit* to the recorded slow dive (an agent playing the original stock game,
/// 2026-12-12, `notes/observed/handling/sea-floor.md`: ahead slow, 6 m at 30 s, 16 m at
/// 78 s, 32 m at 156 s after D, about 0.2 m/s where the planes alone give 0.1).
pub const DIVE_TANK_DESCENT: f64 = 0.531;
/// The dive tank is full (or empty) for a depth change of more than this (m) still to go
/// ([`dive_tank_target`]). *Tuning.*
pub const DIVE_TANK_BAND: f64 = 3.0;
/// The chief brings the dive tank back to its trim this long before the boat reaches the
/// ordered depth at her present vertical speed (s): the tank's own time to half plus the
/// boat's vertical lag. *Tuning* (overshoot about 1 m stopped: the observer, 2026-12-13,
/// "expect about 1 m overshoot past the depth and settle back").
pub const DIVE_TANK_LEAD: f64 = 12.0;
/// An ordinary dive floods the main tanks at this share of a crash dive's rate (the vents
/// opened in turn, not all at once). *Tuning* to the ordinary dives from the surface
/// observed by an agent playing the original stock game (2026-12-12,
/// `notes/observed/handling/diving.md`): at ahead one third (10 kn) 5, 5, 5, 6, 6, 6, 7, 8, 10 m
/// every 5 s; stopped, ahead standard and dive 3 s later 5 m to 16 s, 6, 6, 7, 8, 12 m at
/// 21-41 s; at ahead slow 6 m at 30 s, 16 at 78 s. 0.655 of the 8.15 s
/// [`super::vertical::FLOOD_TIME`] (2026-12-14; was 0.3 of 4.29 s, 15 % slower).
pub const ORDINARY_FLOOD_SHARE: f64 = 0.635;
/// Share of the main tanks' full flooding rate with the boat just surfaced (the tanks just
/// under water). The observer, 2026-12-13: about 1/3.
pub const FLOOD_SHARE_SURFACED: f64 = 1.0 / 3.0;
/// Depth scale of the flooding share's approach to the full rate (m, keel below its
/// surfaced draught). Through the observer's estimates (2026-12-13) on a VIIC (draught 4.5 m):
/// about 1/2 at periscope depth (12 m keel, 7.5 m below the draught) and 3/4 by 30 m keel
/// (25.5 m below): `1 − (2/3)·e^(−d/26 m)` meets both to 0.01.
pub const FLOOD_SHARE_DEPTH: f64 = 26.0;

/// Share of the main tanks' full flooding rate (`1 / flood_time`) with the keel `depth`
/// metres below its surfaced draught: `1 − (1 − s₀)·e^(−d/d₀)`, `s₀` =
/// [`FLOOD_SHARE_SURFACED`], `d₀` = [`FLOOD_SHARE_DEPTH`]; 1/3 surfaced, 1/2 at periscope
/// depth, 3/4 by 30 m, approaching full deeper (the observer, 2026-12-13: "the tanks fill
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
/// [`super::orders::PLANES_DELAY`]; on the surface at once. *Tuning* to the observer's runs of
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
/// brakes past the trim (the observer, 2026-12-13: flooded fully to go down, pumped back to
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

/// The dive tank's fill for a descent under water when the planes hold at most `limit`
/// (rad) of path: from the trim (planes that reach [`PATH_CAP`](super::vertical::PATH_CAP))
/// to [`DIVE_TANK_DESCENT`] (no planes), by the share of the steepest path they fall
/// short. A boat fast enough for the full path goes down on the planes and the helmsman
/// would only take the weight off their angle again (*our choice*: keeps the recorded
/// overshoots after "maintain depth" at ahead standard); a slow one sinks on it.
pub fn descent_fill(limit: f64) -> f64 {
    let short = (1.0 - limit / super::vertical::PATH_CAP).clamp(0.0, 1.0);
    DIVE_TANK_TRIM + (DIVE_TANK_DESCENT - DIVE_TANK_TRIM) * short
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

    /// The changeover driven `seconds` with the keel `below` `SurfaceDepth`: the clock,
    /// motors and wait after it.
    fn changeover(state: (f64, bool, f64), below: bool, seconds: f64) -> (f64, bool, f64) {
        let (mut clock, mut motors, mut wait) = state;
        let dt = 0.05;
        for _ in 0..(seconds / dt).round() as usize {
            step_changeover(&mut clock, &mut motors, &mut wait, below, dt);
        }
        (clock, motors, wait)
    }

    #[test]
    fn diving_the_diesels_fade_then_the_wait_then_the_motors() {
        // The observer's timeline after passing `SurfaceDepth` (2026-12-14, estimates).
        let surfaced = (0.0, false, 0.0);
        let at = |t: f64| changeover(surfaced, true, t);
        assert_eq!(diesel_power(at(0.0).0), 1.0);
        assert!((diesel_power(at(2.0).0) - 0.5).abs() < 1e-9);
        assert!(diesel_power(at(4.0).0) < 1e-9);
        // Fully submerged at 8 s, nothing engaged until 13 s.
        assert!(!at(7.9).1 && !at(12.9).1);
        assert!((at(8.0).0 - SUBMERGE_TIME).abs() < 1e-9);
        assert!(at(13.0).1, "motors at 13 s");
    }

    #[test]
    fn surfacing_has_no_wait() {
        let dived = (SUBMERGE_TIME, true, 0.0);
        let (clock, motors, _) = changeover(dived, false, 7.9);
        assert!(motors && clock > 0.0, "motors until fully surfaced");
        let (clock, motors, _) = changeover(dived, false, 8.05);
        assert!(!motors && clock == 0.0);
        assert_eq!(diesel_power(clock), 1.0, "diesels at full power at once");
    }

    #[test]
    fn back_above_surface_depth_early_the_diesels_push_again() {
        // 6 s below (no power left), then back up: power again once more than halfway back
        // to surfaced (clock under 4 s), never a change to the motors.
        let down = changeover((0.0, false, 0.0), true, 6.0);
        assert_eq!(diesel_power(down.0), 0.0);
        let up = changeover(down, false, 1.9);
        assert!(diesel_power(up.0) < 1e-9);
        let up = changeover(down, false, 3.0);
        assert!(diesel_power(up.0) > 0.2 && !up.1);
        assert_eq!(diesel_power(changeover(down, false, 6.0).0), 1.0);
    }

    #[test]
    fn back_above_surface_depth_during_the_wait_starts_it_over() {
        // Fully submerged and 3 s into the wait, then above for a moment: the wait restarts
        // at its full 5 s once she is fully submerged again.
        let waiting = changeover((0.0, false, 0.0), true, 11.0);
        assert!(!waiting.1 && (waiting.2 - 3.0).abs() < 1e-6);
        let up = changeover(waiting, false, 0.5);
        assert!(!up.1 && up.2 == 0.0);
        let down = changeover(up, true, 0.5);
        assert!((down.0 - SUBMERGE_TIME).abs() < 1e-9);
        assert!(!changeover(down, true, 4.9).1);
        assert!(changeover(down, true, 5.05).1);
    }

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
        // The observer's estimates on a VIIC (draught 4.5 m): surfaced, periscope depth (12 m),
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
