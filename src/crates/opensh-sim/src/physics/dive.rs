//! The make-depth sequence of a submarine (`documentation/simulation/physics.md`, "Physics", the
//! dive sequence): the diving planes and their rates, the bow planes rigged out and folded,
//! the dive (negative) tank's depth keeping, the main ballast flooding faster as the tanks go deeper, and the change between
//! the diesels and the motors as she passes her engines' line ([`step_changeover`]).
//!
//! The tanks and planes follow twoteam/diving_spec_two_team.md 2 to 4 (A): the dive tank
//! (a tenth of the reserve) is filled and emptied by the slow pumps in ordinary depth
//! keeping ([`ordinary_tank_wanted`]) and through its vent and with compressed air in the
//! fast mode of a crash dive or a reset ([`fast_tank_flow`]); the bow planes steer the
//! depth and the stern planes the hull's angle (`vertical::bow_plane_share`,
//! `vertical::stern_plane_share`). The observer's account of the sequence
//! (`notes/observed/handling/dive-sequence.md`) gives the bow planes' unfolding (about 8 s)
//! and the changeover's times, which the specification confirms; where the two differ the
//! specification is built and the account stays recorded there. The data has no plane
//! rate, plane stop, unfolding time or dive-tank value (`notes/formats/sim/README.md`: the
//! planes' `drag` and `prop_fact` only).

use std::f64::consts::PI;

use super::KNOT;

const DEG: f64 = PI / 180.0;

/// Rate of the stern planes (rad/s, 3°/s; twoteam/diving_spec_two_team.md 3.1 (A); the
/// observer, 2026-12-13: "about 3°/s, about 10 s to their 30° stop",
/// [`super::MAX_PLANE_ANGLE`]).
pub const STERN_PLANE_RATE: f64 = 3.0 * DEG;
/// Rate of the bow planes once rigged out (rad/s): 3°/s, one fixed rate for both pairs in
/// every boat (twoteam/diving_spec_two_team.md 3.1, 3.3 (A); was 6°/s, *tuning* to the
/// observed maintain-depth overshoot and dive dead time, `notes/observed/handling/`).
pub const BOW_PLANE_RATE: f64 = 3.0 * DEG;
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
/// The bow planes fold only once level (rad: within this of zero, the planes' slew landing
/// exactly on it) and the main ballast completely empty; they rig out again as soon as the
/// main ballast takes any water (twoteam/diving_spec_two_team.md 3.7 (A); was within 1°,
/// a *guess*).
pub const BOW_FOLD_ANGLE: f64 = 1.0e-6;
/// Changing between the diesels and the motors (twoteam/diving_spec_two_team.md 4.1 (A),
/// whose times agree with the observer's account, `notes/observed/handling/dive-sequence.md`):
/// the clock runs while the keel is deeper than the engines' line
/// (`SubmarineParams::engines_line`) and back while she is shallower, between 0 (fully
/// surfaced) and this (fully submerged, s).
pub const SUBMERGE_TIME: f64 = 8.0;
/// The diesels' power fades evenly from full to none over this much of the clock (s): the
/// exhaust going under, like a governor closing. Back above the engines' line the clock runs
/// back and the power returns below it (more than halfway back to surfaced). *Estimate.*
pub const DIESEL_FADE: f64 = 4.0;
/// Fully submerged, the crew waits this long with nothing driving her before the motors
/// are engaged (s); back above the engines' line meanwhile the wait starts over. *Estimate.*
pub const MOTOR_WAIT: f64 = 5.0;
/// The shafts follow their target revolutions (the plant's power at the throttle) about
/// this far behind (s; a first-order lag: about 3 s to spin up or wind down). *Estimate.*
pub const SHAFT_TAU: f64 = 1.0;

/// The diesels' share of their power at changeover clock `clock` (s): full surfaced,
/// fading evenly to none over [`DIESEL_FADE`].
pub fn diesel_power(clock: f64) -> f64 {
    (1.0 - clock / DIESEL_FADE).clamp(0.0, 1.0)
}

/// The plant's changeover after `dt` with the keel `below` the boat's engines' line:
/// `clock` towards [`SUBMERGE_TIME`] below, towards 0 above; on the diesels, once fully
/// submerged the crew waits [`MOTOR_WAIT`] (`wait`, s) and then engages the motors
/// (`motors`); on the motors, the diesels take over the moment she is fully surfaced.
/// Surfacing has no wait. Back above the line during the wait the wait starts over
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
/// tank's swing ([`super::vertical::Vertical::negative_weight`]), empty light by as much
/// (twoteam/diving_spec_two_team.md 2.1 (A)).
pub const DIVE_TANK_TRIM: f64 = 0.5;
/// The depth keeping's signal is full at this depth error (m) ... (twoteam/diving_spec_two_team.md
/// 4.4 (A) for the crash dive's fast dive tank; the ordinary depth keeping, 3.5 (A), names
/// no figure: *our reading*, the same law)
pub const KEEPING_FULL_ERROR: f64 = 20.0;
/// ... and against this vertical speed (m/s).
pub const KEEPING_FULL_RATE: f64 = 1.0;
/// In ordinary depth keeping a signal within this (a twentieth of its range) leaves the
/// dive tank's wanted fill as it is (twoteam/diving_spec_two_team.md 3.5 (A)) ...
pub const KEEPING_DEAD_BAND: f64 = 0.05;
/// ... in the fast mode within this (a tenth; 4.4 (A)).
pub const FAST_DEAD_BAND: f64 = 0.1;
/// "Maintain current depth" brings the dive tank back to half fast when it is more than
/// this share of its range away (twoteam/diving_spec_two_team.md 3.6 (A?)).
pub const MAINTAIN_FAST_SHARE: f64 = 0.2;
/// "Maintain current depth" is an order to the depth she is at, within this (m; *our
/// reading* of "exactly": the gauge's reading when the key is pressed, a tick before).
pub const MAINTAIN_MATCH: f64 = 0.25;

/// The depth keeping's signal (−1..1, + = heavier) for a depth error `error` (m, + = the
/// ordered depth deeper) at vertical speed `w` (m/s, + = up): `error / 20 m + w / 1 m/s`
/// ([`KEEPING_FULL_ERROR`], [`KEEPING_FULL_RATE`]).
pub fn keeping_signal(error: f64, w: f64) -> f64 {
    (error / KEEPING_FULL_ERROR + w / KEEPING_FULL_RATE).clamp(-1.0, 1.0)
}

/// The ordinary depth keeping's weight by speed `speed` (m/s): `1 / (1 + 2·kt)`, a fifth
/// at 2 kt, a ninth at 4 kt, a fifteenth at 7 kt of the stopped value
/// (twoteam/diving_spec_two_team.md 3.5 (A); the law through the three figures is ours).
pub fn keeping_speed_factor(speed: f64) -> f64 {
    1.0 / (1.0 + 2.0 * speed.abs() / KNOT)
}

/// The ordinary depth keeping's weight by keel depth `keel` (m): full to 10 m, then 10 m
/// over the depth (twoteam/diving_spec_two_team.md 3.5 (A)).
pub fn keeping_depth_factor(keel: f64) -> f64 {
    if keel > 10.0 { 10.0 / keel } else { 1.0 }
}

/// The dive tank's wanted fill (0..1) in ordinary depth keeping, from the last `wanted`:
/// it moves with the depth error and the vertical speed ([`keeping_signal`]), half
/// ([`DIVE_TANK_TRIM`]) plus half the signal times the weights by speed and depth; a
/// signal within [`KEEPING_DEAD_BAND`] leaves it (twoteam/diving_spec_two_team.md 3.5 (A)).
/// The order itself set it full (deeper) or empty (shallower) (2.4 (A)).
pub fn ordinary_tank_wanted(wanted: f64, error: f64, w: f64, speed: f64, keel: f64) -> f64 {
    let c = keeping_signal(error, w);
    if c.abs() <= KEEPING_DEAD_BAND {
        return wanted;
    }
    DIVE_TANK_TRIM + 0.5 * c * keeping_speed_factor(speed) * keeping_depth_factor(keel)
}

/// The fast mode's flow (−1..1 of the vent's or the air's full rate, + = flood) for a
/// depth error `error` and vertical speed `w`: [`keeping_signal`], none within
/// [`FAST_DEAD_BAND`] (twoteam/diving_spec_two_team.md 4.4 (A)).
pub fn fast_tank_flow(error: f64, w: f64) -> f64 {
    let c = keeping_signal(error, w);
    if c.abs() <= FAST_DEAD_BAND { 0.0 } else { c }
}

/// Keel depth that halves the vents' share of the full flood rate (m): the share is
/// `keel / (keel + this)`, the sea pressure's share (twoteam/diving_spec_two_team.md 2.2 (A):
/// about 1/3 at 5 m, 1/2 at 12 m, 2/3 at 20 m, 3/4 at 30 m, 0.85 at 60 m, 0.9 at 100 m). A
/// crash dive and an ordinary dive flood at the same rate (2.2 (A)). The observer's
/// estimates (1/3 surfaced, 1/2 at periscope depth, 3/4 by 30 m,
/// `notes/observed/handling/dive-sequence.md`) agree.
pub const FLOOD_SHARE_DEPTH: f64 = 10.3;

/// Share of the main tanks' full flooding rate (`1 / flood_time`) with the keel at `keel`
/// metres: `keel / (keel + 10.3 m)` ([`FLOOD_SHARE_DEPTH`]).
pub fn flood_share(keel: f64) -> f64 {
    let k = keel.max(0.0);
    k / (k + FLOOD_SHARE_DEPTH)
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
/// overshoots after "maintain depth" (`notes/observed/handling/handling-response.md`). 2.75 s
/// since the path follows the bow planes and the hull's angle of
/// twoteam/diving_spec_two_team.md 3.2, 3.3 (was 1.5 s behind the helmsman's path): the
/// recorded dive from periscope depth, the rise from 145 m and the planes level near the
/// crash depth.
pub const PATH_TAU: f64 = 2.75;

/// One plane angle after `dt` towards `target` at `rate` (rad, rad/s), within
/// ±[`super::MAX_PLANE_ANGLE`].
pub fn slew(angle: f64, target: f64, rate: f64, dt: f64) -> f64 {
    let m = super::MAX_PLANE_ANGLE;
    let step = rate.max(0.0) * dt;
    angle + (target.clamp(-m, m) - angle).clamp(-step, step)
}

/// The bow planes' share of their force at rigging `bow_out` (0 folded .. 1 out): none
/// until fully out (twoteam/diving_spec_two_team.md 3.7 (A): partly folded planes give no
/// force; from folded about 8 s).
pub fn bow_force(bow_out: f64) -> f64 {
    if bow_out >= 1.0 { 1.0 } else { 0.0 }
}

/// The planes' deflection as a share of their stop (−1..1, + = rise), weighted by the lift
/// each set gives: `flows` `[bow, stern]` from
/// [`SubmarineHandling::plane_flows`](super::handling::SubmarineHandling::plane_flows),
/// the bow planes' share only once rigged out ([`bow_force`]). 0 with no flow.
pub fn deflection(planes: [f64; 2], flows: [f64; 2], bow_out: f64) -> f64 {
    let wb = flows[0].max(0.0) * bow_force(bow_out);
    let ws = flows[1].max(0.0);
    let total = wb + ws;
    if total <= 0.0 {
        return 0.0;
    }
    ((wb * planes[0] + ws * planes[1]) / (total * super::MAX_PLANE_ANGLE)).clamp(-1.0, 1.0)
}

/// The bow planes' rigging after `dt`: towards out (1) when `wanted` or the main ballast
/// holds any water (`flood` > 0), else towards folded (0) once the planes are level
/// ([`BOW_FOLD_ANGLE`]), at 1 / [`BOW_UNFOLD_TIME`] per second (twoteam/diving_spec_two_team.md
/// 3.7 (A): 81° at 10°/s, about 8 s).
pub fn rig_bow_planes(out: f64, wanted: bool, bow_angle: f64, flood: f64, dt: f64) -> f64 {
    let step = dt / BOW_UNFOLD_TIME;
    if wanted || flood > 0.0 {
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
    fn bow_planes_unfold_in_eight_seconds_and_fold_only_level_and_dry() {
        let dt = 0.1;
        let mut out = 0.0;
        for _ in 0..40 {
            out = rig_bow_planes(out, true, 0.0, 0.0, dt);
        }
        assert!((out - 0.5).abs() < 1e-9);
        for _ in 0..41 {
            out = rig_bow_planes(out, true, 0.0, 0.0, dt);
        }
        assert_eq!(out, 1.0);
        // Not folded while still set, not even a little (3.7 (A): exactly level) ...
        assert_eq!(rig_bow_planes(out, false, 10.0 * DEG, 0.0, dt), 1.0);
        assert_eq!(rig_bow_planes(out, false, 0.5 * DEG, 0.0, dt), 1.0);
        // ... nor with any water left in the main ballast; level and dry they fold.
        assert_eq!(rig_bow_planes(out, false, 0.0, 0.01, dt), 1.0);
        assert!(rig_bow_planes(out, false, 0.0, 0.0, dt) < 1.0);
        // Folded, they rig out as soon as the main ballast takes water.
        assert!(rig_bow_planes(0.0, false, 0.0, 0.01, dt) > 0.0);
    }

    #[test]
    fn deflection_weights_the_planes_by_their_flow() {
        let full = MAX_PLANE_ANGLE;
        // Folded bow planes: the stern planes alone.
        assert_eq!(deflection([0.0, -full], [1.0, 1.0], 0.0), -1.0);
        // Partly rigged out: still no force from them (spec 3.7 (A)).
        assert_eq!(deflection([0.0, -full], [1.0, 1.0], 0.9), -1.0);
        // Out and level: half the authority from the stern planes at full.
        assert!((deflection([0.0, -full], [1.0, 1.0], 1.0) + 0.5).abs() < 1e-12);
        assert_eq!(deflection([full, full], [1.0, 1.0], 1.0), 1.0);
        assert_eq!(deflection([full, full], [0.0, 0.0], 1.0), 0.0);
    }

    #[test]
    fn flooding_quickens_as_she_settles() {
        // The observer's estimates on a VIIC (draught 4.5 m): surfaced, periscope depth (12 m),
        // 30 m, deeper.
        assert!((flood_share(5.0) - 1.0 / 3.0).abs() < 0.01);
        assert!((flood_share(12.0) - 0.54).abs() < 0.01);
        assert!((flood_share(30.0) - 0.75).abs() < 0.01);
        assert!((flood_share(100.0) - 0.9).abs() < 0.01);
        assert_eq!(flood_share(-3.0), 0.0);
    }

    #[test]
    fn dive_tank_depth_keeping() {
        // Stopped and shallow: the whole signal; full 20 m short, half at the depth.
        assert_eq!(ordinary_tank_wanted(0.5, 20.0, 0.0, 0.0, 5.0), 1.0);
        assert_eq!(ordinary_tank_wanted(0.5, -20.0, 0.0, 0.0, 5.0), 0.0);
        // A small signal leaves it where the order put it.
        assert_eq!(ordinary_tank_wanted(1.0, 0.5, 0.0, 0.0, 5.0), 1.0);
        // Sinking at 1 m/s 20 m short: no change of weight wanted.
        assert_eq!(ordinary_tank_wanted(0.7, 20.0, -1.0, 0.0, 5.0), 0.7);
        // Weaker with speed (a fifth at 2 kt, a ninth at 4, a fifteenth at 7) and depth.
        assert!((keeping_speed_factor(2.0 * KNOT) - 0.2).abs() < 1e-12);
        assert!((keeping_speed_factor(4.0 * KNOT) - 1.0 / 9.0).abs() < 1e-12);
        assert!((keeping_speed_factor(7.0 * KNOT) - 1.0 / 15.0).abs() < 1e-12);
        assert!((ordinary_tank_wanted(0.5, 40.0, 0.0, 0.0, 40.0) - 0.625).abs() < 1e-12);
        // The fast mode: nothing within a tenth, full at 20 m to go.
        assert_eq!(fast_tank_flow(1.0, 0.0), 0.0);
        assert_eq!(fast_tank_flow(30.0, 0.0), 1.0);
        assert_eq!(fast_tank_flow(10.0, -1.0), -0.5);
        assert_eq!(dive_tank_weight(DIVE_TANK_TRIM, 5.2e3), 0.0);
        assert_eq!(dive_tank_weight(1.0, 5.2e3), 5.2e3);
        assert_eq!(dive_tank_weight(0.0, 5.2e3), -5.2e3);
    }
}
