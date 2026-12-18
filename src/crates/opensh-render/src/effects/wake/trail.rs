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
    stern_trail_into(w, lifetime(w), &mut out);
    out
}

/// [`stern_trail`] into `out` (cleared first; its allocation reused from wake to wake), the
/// history kept back to `keep` seconds (the foam's [`lifetime`], or longer for the calm band,
/// [`CalmBand`]). A hull without history yet gets a straight trail of its foam's lifetime.
pub(super) fn stern_trail_into(
    w: &OwnedWake,
    keep: f32,
    out: &mut Vec<(Vec2, f32, f32, f32, f32)>,
) {
    let forward = heading_forward(w.heading);
    let half = 0.5 * w.length;
    let stern = Vec2::new(w.position.x, w.position.z) - forward * half;
    let max_age = keep.max(lifetime(w));
    out.clear();
    out.push((stern, 0.0, 0.0, w.speed, w.heading));
    // A torpedo's track starts at its launch: without samples it has none yet.
    if w.trail.is_empty() && !matches!(w.kind, WakeKind::Bubbles { .. }) {
        let max_age = lifetime(w);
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
    /// Width (m) the hull's after body sweeps beyond the stern's path, to the left and the
    /// right of the curve (left of its direction from the stern on, towards the older
    /// points; [`curve_trail`], step 2).
    pub swept: [f32; 2],
    /// Signed curvature along the path from newest to oldest (rad/m, mean over a hull length).
    pub curl: f32,
}

/// Distance from a turning hull's pivot point to its stern per hull length: the pivot lies
/// a third to a sixth of the length from the bow (IMO MSC/Circ.1053; `wake-physics.md`,
/// section 5); OpenSH's boat in a hard turn has it a quarter of the length from the bow
/// (drift 7.5° at the centre, 21° at the stern).
const PIVOT_TO_STERN: f32 = 2.0 / 3.0;

/// The width (m) a hull of `length` sweeps inside its stern's path where that path bends by
/// `curl` (rad/m): the stern runs outside the pivot's path, on a circle of radius `R =
/// 1/|κ|` round a pivot path of `√(R² − x_s²)` (`x_s` = [`PIVOT_TO_STERN`] × length), so the
/// after body sweeps `R − √(R² − x_s²) ≈ x_s² κ / 2` of water between the two (at most
/// `x_s`): the band laid at the stern reaches in to the hull's own track, and seen from the
/// hull's track it is wider on the outside of the turn only (`wake-physics.md`, section 5,
/// "The width a turning hull sweeps"; for the boat on 117 m about 8.5 m, 1.4 beams).
pub(crate) fn swept_width(length: f32, curl: f32) -> f32 {
    let xs = PIVOT_TO_STERN * length.max(0.0);
    let k = curl.abs();
    let q = (xs * k).min(1.0);
    (xs * xs * k / (1.0 + (1.0 - q * q).sqrt())).min(xs)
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
/// shader (`documentation/rendering/effects/wake-foam-trail.md`, "Trail curve"):
/// 1. a cubic Hermite spline through the track samples with Bessel tangents
///    ([`bessel_tangents`]), densified to about a metre (a few metres past the foam's life);
/// 2. the mean curvature over half a hull length before and after each point (the change of
///    the hull's own heading over that arc, from the samples' headings: fixed once laid,
///    where the spline's bend between sparse samples changed as each new sample came in),
///    and the width the after body sweeps inside the stern's path there ([`swept_width`]),
///    each side's the most of the points up to the after body's length younger (the
///    stern swings out over the water it has just laid: where the rudder goes over the
///    band widens a little before the path bends, and where it is reversed both sides
///    are swept for that length, the kick's patch);
/// 3. resampled by arc length: a new point every `step` metres, every [`MAX_STEP_TURN`]
///    of turning or every [`MAX_STEP_WIDEN`] lengths of change in the swept width, whichever
///    comes first, at most `budget` points (the step grows until they fit), so a fast and a
///    slow hull, or a long and a short track, give the same curve and an arc stays round.
///    The part older than `foam_life` (the calm band's, [`CalmBand`]) is resampled on its own,
///    coarser, after the foam's, with the points the foam's left (at least
///    [`CALM_MIN_POINTS`], at most [`CALM_MAX_POINTS`]). Age, speed and the distance along
///    are carried along the curve.
#[cfg(test)]
pub(crate) fn curve_trail(
    track: &[(Vec2, f32, f32, f32, f32)],
    length: f32,
    budget: usize,
) -> Vec<CurvePoint> {
    let mut scratch = TrailScratch::default();
    curve_trail_into(track, (length, f32::INFINITY), budget, &mut scratch);
    scratch.curve
}

/// Least and most points of a trail's calm part ([`curve_trail`], step 3).
const CALM_MIN_POINTS: usize = 6;
const CALM_MAX_POINTS: usize = 20;
/// The calm part's own step: at least its length over this many points, and twice the
/// foam's turning and widening steps.
const CALM_STEPS: f32 = 10.0;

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
    curl: Vec<f32>,
    /// The swept width inside the path at each dense point, left and right, then each
    /// side's most over the after body's length ([`curve_trail`], step 2).
    inside: [Vec<f32>; 2],
    swept: [Vec<f32>; 2],
    window: std::collections::VecDeque<usize>,
    keep: Vec<usize>,
    /// The curve made last.
    pub(super) curve: Vec<CurvePoint>,
}

/// [`curve_trail`] into `scratch.curve`, with the scratch buffers reused: `(length,
/// foam_life)` the hull's length and the age past which only the calm band is left
/// (infinite: none).
pub(super) fn curve_trail_into(
    track: &[(Vec2, f32, f32, f32, f32)],
    (length, foam_life): (f32, f32),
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
        curl,
        inside,
        swept,
        window,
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
            swept: [0.0; 2],
            curl: 0.0,
        }));
        return;
    }
    // 1. Dense points along the spline.
    dense_spline(raw, foam_life, pts, tangents, dense);
    // Arc length and accumulated turning at each dense point.
    arc_and_turn(dense, arc, turn);
    let nd = dense.len();
    // 2. Mean curvature over half a length on either side, of the hull's heading: the
    // turn along the curve from the stern on is the heading's change (the heading
    // rotates the path's direction the same way, `heading_forward`).
    yaw.clear();
    yaw.extend(dense.iter().map(|q| q.3 - dense[0].3));
    curvature(arc, yaw, 0.5 * length.max(1.0), curl);
    // The after body sweeps the inside of the bend (left of the curve where it turns
    // left going back in time, `curl` > 0): each side's width, then its most over the
    // after body's length of younger path.
    for (side, sign) in inside.iter_mut().zip([1.0f32, -1.0]) {
        side.clear();
        side.extend(curl.iter().map(|&k| {
            if k * sign > 0.0 {
                swept_width(length, k)
            } else {
                0.0
            }
        }));
    }
    let after_body = PIVOT_TO_STERN * length.max(0.0);
    for (from, to) in inside.iter().zip(swept.iter_mut()) {
        most_over_younger(arc, from, after_body, to, window);
    }
    let widen = |j: usize| swept[0][j] + swept[1][j];
    // 3. Resample by arc length, turning and widening: the foam's part, then the calm
    // band's.
    let split = if foam_life.is_finite() {
        dense
            .iter()
            .position(|q| q.1 > foam_life)
            .map_or(nd - 1, |j| j.clamp(1, nd - 1))
    } else {
        nd - 1
    };
    let calm = split < nd - 1;
    let foam_points = (if calm {
        budget.saturating_sub(CALM_MIN_POINTS).max(2)
    } else {
        budget
    }) - 1;
    let widen_step = MAX_STEP_WIDEN * length.max(1.0);
    let total = arc[split];
    let steps = Steps {
        arc: (total / foam_points as f32).max(total / 16.0).max(0.5),
        turn: MAX_STEP_TURN,
        widen: widen_step,
    };
    keep.clear();
    keep.push(0);
    resample((arc, turn, &widen), (0, split), foam_points, steps, keep);
    if calm {
        let points = (budget - keep.len()).clamp(1, CALM_MAX_POINTS);
        let total = arc[nd - 1] - arc[split];
        let steps = Steps {
            arc: (total / points as f32).max(total / CALM_STEPS).max(0.5),
            turn: 2.0 * MAX_STEP_TURN,
            widen: 2.0 * widen_step,
        };
        resample((arc, turn, &widen), (split, nd - 1), points, steps, keep);
    }
    curve.extend(keep.iter().map(|&j| CurvePoint {
        pos: dense[j].0 + base,
        age: dense[j].1,
        dist: arc[j],
        speed: dense[j].2,
        swept: [swept[0][j], swept[1][j]],
        curl: curl[j],
    }));
}

/// The resampling's thresholds: arc length (m), turning (rad) and swept width (m) between
/// two kept points.
#[derive(Clone, Copy)]
struct Steps {
    arc: f32,
    turn: f32,
    widen: f32,
}

/// Keeps the dense points of `from + 1 ..= to` where the arc, the turning or the swept width
/// (`widen`) has changed by its step since the last kept one (and `to`), at most `points`
/// of them: the steps grow by 1.3 until they fit.
fn resample(
    (arc, turn, widen): (&[f32], &[f32], &dyn Fn(usize) -> f32),
    (from, to): (usize, usize),
    points: usize,
    mut steps: Steps,
    keep: &mut Vec<usize>,
) {
    let start = keep.len();
    loop {
        keep.truncate(start);
        let (mut last_arc, mut last_turn, mut last_widen) = (arc[from], turn[from], widen(from));
        for j in from + 1..to {
            if arc[j] - last_arc >= steps.arc
                || (turn[j] - last_turn).abs() >= steps.turn
                || (widen(j) - last_widen).abs() >= steps.widen
            {
                keep.push(j);
                last_arc = arc[j];
                last_turn = turn[j];
                last_widen = widen(j);
            }
        }
        if to > from {
            keep.push(to);
        }
        if keep.len() - start <= points.max(1) {
            return;
        }
        steps.arc *= 1.3;
        steps.turn *= 1.3;
        steps.widen *= 1.3;
    }
}

/// Each value of `v` replaced by the most of `v` over the points up to `h` metres of arc
/// before it (younger; `arc` ascending): a monotone queue, one pass.
fn most_over_younger(
    arc: &[f32],
    v: &[f32],
    h: f32,
    out: &mut Vec<f32>,
    window: &mut std::collections::VecDeque<usize>,
) {
    out.clear();
    window.clear();
    for j in 0..v.len() {
        while window.back().is_some_and(|&b| v[b] <= v[j]) {
            window.pop_back();
        }
        window.push_back(j);
        while window.front().is_some_and(|&f| arc[f] < arc[j] - h) {
            window.pop_front();
        }
        out.push(window.front().map_or(0.0, |&f| v[f]));
    }
}

/// A track sample on the curve: position, age, speed and heading (unwrapped).
type Dense = (Vec2, f32, f32, f32);

/// Dense points along the Bessel-tangent spline through `raw` (about one per metre, at most
/// 48 per segment; past `foam_life` one per [`CALM_DENSE_STEP`] metres, at most 12), with
/// the age, speed and heading interpolated: into `dense`.
fn dense_spline(
    raw: &[Dense],
    foam_life: f32,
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
        let m = if p1.1 > foam_life {
            (chord / CALM_DENSE_STEP).ceil().clamp(1.0, 12.0)
        } else {
            chord.ceil().clamp(1.0, 48.0)
        } as usize;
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

/// Spacing (m) of the dense points past the foam's life (the calm band's coarser curve,
/// drawn with at most [`CALM_MAX_POINTS`]: ten minutes of a convoy's trails at a metre
/// spacing were most of the wakes' packing time).
const CALM_DENSE_STEP: f32 = 10.0;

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

/// Mean curvature (into `curl`) over `h` metres of arc on either side of each dense point
/// (two moving bounds over the sorted arc lengths).
fn curvature(arc: &[f32], turn: &[f32], h: f32, curl: &mut Vec<f32>) {
    let nd = arc.len();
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
        let span = arc[hi] - arc[lo];
        curl[j] = if span > 1e-3 {
            (turn[hi] - turn[lo]) / span
        } else {
            0.0
        };
    }
}
