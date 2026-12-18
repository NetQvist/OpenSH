use super::*;
use std::f32::consts::PI;

/// Trail of stern positions with their age, distance behind the stern, the speed the
/// hull had there and its heading (rad, unwrapped from the heading now on), newest first:
/// each sample's stern half a length astern along the heading it had there, as the stern
/// now is along the heading now. The speed comes from the track itself (distance over
/// time between points), so a speed change shows at the stern first and the older trail
/// keeps the old speed's look.
#[cfg(test)]
pub(super) fn stern_trail(w: &OwnedWake) -> Vec<(Vec2, f32, f32, f32, f32)> {
    let mut out = Vec::with_capacity(MAX_TRACK_POINTS);
    stern_trail_into(w, &mut out);
    out
}

/// [`stern_trail`] into `out` (cleared first; its allocation reused from wake to wake).
pub(super) fn stern_trail_into(w: &OwnedWake, out: &mut Vec<(Vec2, f32, f32, f32, f32)>) {
    let forward = heading_forward(w.heading);
    let half = 0.5 * w.length;
    let stern = Vec2::new(w.position.x, w.position.z) - forward * half;
    let max_age = lifetime(w);
    out.clear();
    out.push((stern, 0.0, 0.0, w.speed, w.heading));
    // A torpedo's track starts at its launch: without samples it has none yet.
    if w.trail.is_empty() && !matches!(w.kind, WakeKind::Bubbles { .. }) {
        let len = w.speed * max_age;
        if len < 0.5 {
            return;
        }
        for k in 1..=STRAIGHT_POINTS {
            let f = k as f32 / STRAIGHT_POINTS as f32;
            let d = len * f * f;
            out.push((stern - forward * d, max_age * f * f, d, w.speed, w.heading));
        }
        return;
    }
    let centre = Vec2::new(w.position.x, w.position.z);
    let mut prev_centre = centre;
    let mut prev = (stern, 0.0f32, 0.0f32, w.heading);
    for p in &w.trail {
        // A sample not astern of the hull's centre now (a frame drawn between two
        // simulation steps can be given the newer step's position, a track can be stale):
        // skipped, or its stern point would lie beside the hull or ahead of the bow.
        if out.len() == 1 && (p.position - centre).dot(forward) > -0.05 * half {
            continue;
        }
        // The stern where the rigid hull had it: half a length astern along its own
        // heading there. (Taken along the chord to the newer sample it moved with every
        // new sample and every frame, and lay off the stern now by half a length times
        // the drift angle in a turn: the band's curvature, and so its sweep, jumped from
        // frame to frame.)
        let s = p.position - heading_forward(p.heading) * half;
        let heading = prev.3 + wrap_pi(p.heading - prev.3);
        let d = prev.2 + s.distance(prev.0);
        let dt = (p.age - prev.1).max(1e-3);
        let speed = (prev_centre.distance(p.position) / dt).min(4.0 * w.speed.max(1.0));
        if out.len() == 1 {
            // The stern now: the speed over the last stretch, not the newest order (the
            // wash takes some seconds to build up).
            out[0].3 = speed;
        }
        if p.age >= max_age {
            // Interpolated end at the lifetime.
            let t = ((max_age - prev.1) / (p.age - prev.1).max(1e-6)).clamp(0.0, 1.0);
            out.push((
                prev.0.lerp(s, t),
                max_age,
                prev.2 + (d - prev.2) * t,
                speed,
                prev.3 + (heading - prev.3) * t,
            ));
            break;
        }
        out.push((s, p.age, d, speed, heading));
        prev = (s, p.age, d, heading);
        prev_centre = p.position;
        if out.len() == MAX_TRACK_POINTS {
            break;
        }
    }
}

/// `a` wrapped into [−π, π).
fn wrap_pi(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// A point of a smoothed trail ([`curve_trail`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CurvePoint {
    /// Position (render frame x, z).
    pub pos: Vec2,
    /// Seconds since the stern was there.
    pub age: f32,
    /// Distance from the stern now along the curve (m).
    pub dist: f32,
    /// The hull's speed there (m/s).
    pub speed: f32,
    /// Sine of the angle between the after body and its path there (the stern swinging
    /// across as the turn changes, [`curve_trail`]).
    pub sweep: f32,
    /// Signed curvature along the path from newest to oldest (rad/m, mean over a hull length).
    pub curl: f32,
}

/// Spread churned water outwards on a bend. Shift the centre by the added
/// half-width so the inside edge stays put. The stern itself stays attached.
pub(super) fn turn_spread(path: &[CurvePoint], i: usize, beam: f32, half_width: f32) -> Vec2 {
    let c = &path[i];
    if i == 0 || c.curl.abs() <= 0.0008 {
        return Vec2::ZERO;
    }
    let tangent = path[(i + 1).min(path.len() - 1)].pos - path[i - 1].pos;
    let spread = (0.32 * beam).min(0.3 * half_width)
        * smoothstep(0.0008, 0.006, c.curl.abs())
        * smoothstep(3.0, 7.0, c.speed)
        * smoothstep(0.0, 8.0, c.age);
    tangent.normalize_or_zero().perp() * (-c.curl.signum() * spread)
}

/// Unit tangents of a polyline for a Hermite spline (Bessel tangents: the slope of the
/// parabola through each point and its two neighbours, parameterised by chord length, so
/// the nearer neighbour counts more: where a sparse straight run meets a densely sampled
/// turn the straight stays straight and the turn round, which a Catmull–Rom spline, even
/// a centripetal one, bulges by metres). The ends take the reflection of their neighbour's
/// tangent about the end chord (the end segment keeps its bend).
fn bessel_tangents(p: &[Vec2], m: &mut Vec<Vec2>) {
    let n = p.len();
    let chord = |i: usize| (p[i + 1] - p[i]) / p[i].distance(p[i + 1]).max(1e-4);
    m.clear();
    m.resize(n, Vec2::ZERO);
    for i in 1..n - 1 {
        let (d0, d1) = (p[i].distance(p[i - 1]), p[i].distance(p[i + 1]));
        let t = (chord(i - 1) * d1 + chord(i) * d0) / (d0 + d1).max(1e-4);
        m[i] = t.try_normalize().unwrap_or(chord(i));
    }
    let end = |c: Vec2, next: Vec2| (2.0 * c.dot(next) * c - next).try_normalize().unwrap_or(c);
    if n == 2 {
        m[0] = chord(0);
        m[1] = chord(0);
    } else {
        m[0] = end(chord(0), m[1]);
        m[n - 1] = end(chord(n - 2), m[n - 2]);
    }
}

/// Cubic Hermite point between `p1` and `p2` with unit tangents `m1`, `m2` at `t` ∈ [0, 1].
fn hermite(p1: Vec2, m1: Vec2, p2: Vec2, m2: Vec2, t: f32) -> Vec2 {
    let l = p1.distance(p2);
    let (t2, t3) = (t * t, t * t * t);
    p1 * (2.0 * t3 - 3.0 * t2 + 1.0)
        + m1 * (l * (t3 - 2.0 * t2 + t))
        + p2 * (-2.0 * t3 + 3.0 * t2)
        + m2 * (l * (t3 - t2))
}

/// The stern's track (`stern_trail`: newest first) as a smooth curve, resampled for the
/// shader (`documentation/rendering/effects/wakes.md`, "Wakes", "Trail curve"):
/// 1. a cubic Hermite spline through the track samples with Bessel tangents
///    ([`bessel_tangents`]), densified to about a metre;
/// 2. where the path's curvature changes, the hull's after body swings across its own
///    path (in a steady turn it follows it): with `κ₁`, `κ₂` the mean curvatures over half
///    a hull length before and after a point (the change of the hull's own heading over
///    that arc, from the samples' headings: fixed once laid, where the spline's bend
///    between sparse samples changed as each new sample came in), `sin β = x / √(1 + x²)`, `x = |κ₁ − κ₂| L/2`
///    (the yaw rate the stern has to catch up, `Δω·(L/2)/U`); most where the rudder is
///    reversed (`κ₁ = −κ₂`), none in a steady turn or on a straight;
/// 3. resampled by arc length: a new point every `step` metres, every [`MAX_STEP_TURN`]
///    of turning or every [`MAX_STEP_SWEEP`] of sweep, whichever comes first, at most `budget` points (the step grows until they
///    fit), so a fast and a slow hull, or a long and a short track, give the same curve and
///    an arc stays round. Age, speed and the distance along are carried along the curve.
#[cfg(test)]
pub(crate) fn curve_trail(
    track: &[(Vec2, f32, f32, f32, f32)],
    length: f32,
    budget: usize,
) -> Vec<CurvePoint> {
    let mut scratch = TrailScratch::default();
    curve_trail_into(track, length, budget, &mut scratch);
    scratch.curve
}

/// The working buffers of [`curve_trail_into`] and [`pack`], kept from frame to frame (the
/// curves of 40 wakes made about 500 allocations a frame).
#[derive(Debug, Default)]
pub(crate) struct TrailScratch {
    /// The wakes nearest first.
    pub(super) order: Vec<(f32, usize)>,
    /// The stern track ([`stern_trail_into`]).
    pub(super) track: Vec<(Vec2, f32, f32, f32, f32)>,
    raw: Vec<Dense>,
    pts: Vec<Vec2>,
    tangents: Vec<Vec2>,
    dense: Vec<Dense>,
    arc: Vec<f32>,
    turn: Vec<f32>,
    yaw: Vec<f32>,
    sweep: Vec<f32>,
    curl: Vec<f32>,
    keep: Vec<usize>,
    /// The curve made last.
    pub(super) curve: Vec<CurvePoint>,
}

/// [`curve_trail`] into `scratch.curve`, with the scratch buffers reused.
pub(super) fn curve_trail_into(
    track: &[(Vec2, f32, f32, f32, f32)],
    length: f32,
    budget: usize,
    scratch: &mut TrailScratch,
) {
    let TrailScratch {
        raw,
        pts,
        tangents,
        dense,
        arc,
        turn,
        yaw,
        sweep,
        curl,
        keep,
        curve,
        ..
    } = scratch;
    curve.clear();
    let budget = budget.max(2);
    // Worked relative to the first sample (the stern), so the curve and its resampling do
    // not depend on where the render origin puts the track (rounding far from it once
    // moved the resampled points by metres, and the shader's interpolation between them
    // with them).
    let base = track.first().map_or(Vec2::ZERO, |t| t.0);
    // Samples closer than 5 cm merged (no zero-length knots).
    raw.clear();
    for &(p, age, _, speed, heading) in track {
        let p = p - base;
        if raw.last().is_none_or(|q| q.0.distance(p) > 0.05) {
            raw.push((p, age, speed, heading));
        }
    }
    if raw.len() < 2 {
        curve.extend(raw.iter().map(|&(pos, age, speed, _)| CurvePoint {
            pos: pos + base,
            age,
            dist: 0.0,
            speed,
            sweep: 0.0,
            curl: 0.0,
        }));
        return;
    }
    // 1. Dense points along the spline.
    dense_spline(raw, pts, tangents, dense);
    // Arc length and accumulated turning at each dense point.
    arc_and_turn(dense, arc, turn);
    let nd = dense.len();
    // 2. Mean curvature over half a length on either side, of the hull's heading: the
    // turn along the curve from the stern on is the heading's change (the heading
    // rotates the path's direction the same way, `heading_forward`).
    yaw.clear();
    yaw.extend(dense.iter().map(|q| q.3 - dense[0].3));
    let h = 0.5 * length.max(1.0);
    curvature(arc, yaw, h, sweep, curl);
    // 3. Resample by arc length and turning.
    let total = arc[nd - 1];
    let mut step = (total / (budget - 1) as f32).max(total / 16.0).max(0.5);
    let mut max_turn = MAX_STEP_TURN;
    let mut max_sweep = MAX_STEP_SWEEP;
    loop {
        keep.clear();
        keep.push(0);
        let (mut last_arc, mut last_turn, mut last_sweep) = (0.0f32, 0.0f32, 0.0f32);
        for j in 1..nd - 1 {
            if arc[j] - last_arc >= step
                || (turn[j] - last_turn).abs() >= max_turn
                || (sweep[j] - last_sweep).abs() >= max_sweep
            {
                keep.push(j);
                last_arc = arc[j];
                last_turn = turn[j];
                last_sweep = sweep[j];
            }
        }
        keep.push(nd - 1);
        if keep.len() <= budget {
            curve.extend(keep.iter().map(|&j| CurvePoint {
                pos: dense[j].0 + base,
                age: dense[j].1,
                dist: arc[j],
                speed: dense[j].2,
                sweep: sweep[j],
                curl: curl[j],
            }));
            return;
        }
        step *= 1.3;
        max_turn *= 1.3;
        max_sweep *= 1.3;
    }
}

/// A track sample on the curve: position, age, speed and heading (unwrapped).
type Dense = (Vec2, f32, f32, f32);

/// Dense points along the Bessel-tangent spline through `raw` (about one per metre, at most
/// 48 per segment), with the age, speed and heading interpolated: into `dense`.
fn dense_spline(
    raw: &[Dense],
    pts: &mut Vec<Vec2>,
    tangents: &mut Vec<Vec2>,
    dense: &mut Vec<Dense>,
) {
    let n = raw.len();
    pts.clear();
    pts.extend(raw.iter().map(|q| q.0));
    bessel_tangents(pts, tangents);
    dense.clear();
    dense.push(raw[0]);
    for i in 0..n - 1 {
        let (p1, p2) = (raw[i], raw[i + 1]);
        let chord = p1.0.distance(p2.0);
        let m = (chord / 1.0).ceil().clamp(1.0, 48.0) as usize;
        for k in 1..=m {
            let t = k as f32 / m as f32;
            let pos = if k == m {
                p2.0
            } else {
                hermite(p1.0, tangents[i], p2.0, tangents[i + 1], t)
            };
            dense.push((
                pos,
                p1.1 + (p2.1 - p1.1) * t,
                p1.2 + (p2.2 - p1.2) * t,
                p1.3 + (p2.3 - p1.3) * t,
            ));
        }
    }
}

/// Arc length (into `arc`) and accumulated turning (into `turn`) at each dense point.
fn arc_and_turn(dense: &[Dense], arc: &mut Vec<f32>, turn: &mut Vec<f32>) {
    let nd = dense.len();
    arc.clear();
    arc.resize(nd, 0.0);
    turn.clear();
    turn.resize(nd, 0.0);
    for j in 1..nd {
        arc[j] = arc[j - 1] + dense[j].0.distance(dense[j - 1].0);
        turn[j] = turn[j - 1];
        if j >= 2 {
            let (a, b) = (dense[j - 1].0 - dense[j - 2].0, dense[j].0 - dense[j - 1].0);
            if a.length_squared() > 1e-8 && b.length_squared() > 1e-8 {
                turn[j] += a.perp_dot(b).atan2(a.dot(b));
            }
        }
    }
}

/// Mean curvature (into `curl`) over `h` metres of arc on either side of each dense point (two
/// moving bounds over the sorted arc lengths) and the sweep: where the two sides differ, the
/// after body swings out (into `sweep`).
fn curvature(arc: &[f32], turn: &[f32], h: f32, sweep: &mut Vec<f32>, curl: &mut Vec<f32>) {
    let nd = arc.len();
    sweep.clear();
    sweep.resize(nd, 0.0);
    curl.clear();
    curl.resize(nd, 0.0);
    let (mut lo, mut hi) = (0usize, 0usize);
    for j in 0..nd {
        while arc[lo] < arc[j] - h {
            lo += 1;
        }
        while hi + 1 < nd && arc[hi + 1] <= arc[j] + h {
            hi += 1;
        }
        let mean = |a: usize, b: usize| {
            let span = arc[b] - arc[a];
            if span > 1e-3 {
                (turn[b] - turn[a]) / span
            } else {
                0.0
            }
        };
        curl[j] = mean(lo, hi);
        // (At the curve's ends one side has no path to average: no sweep there. The
        // stern's own point compared a steady turn with nothing and laid a round patch
        // wider than the band behind the stern.)
        let known = ((arc[j] - arc[lo]).min(arc[hi] - arc[j]) / (0.5 * h)).clamp(0.0, 1.0);
        let k = (mean(lo, j) - mean(j, hi)).abs() * h * known * known * (3.0 - 2.0 * known);
        sweep[j] = k / (1.0 + k * k).sqrt();
    }
}
