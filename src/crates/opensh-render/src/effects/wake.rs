//! Wakes on the sea: the CPU side (`documentation/rendering/effects.md`, "Effects", "Wakes").
//!
//! Each wake becomes a small record for the ocean shader (`shaders/ocean.wgsl`,
//! `sample_wakes`): the bow position and heading for the analytic parts (Kelvin waves, bow
//! wave, side wash) and a polyline of stern positions with a half width and an intensity
//! per point for the foam trail. Positions are relative to the camera (the shader's
//! surface coordinates), so they stay exact far from the render origin.
//!
//! Trail model (our choice, tuned by eye against `notes/observed/presentation/environment.md` and
//! `notes/observed/presentation/exterior-rendering.md`: a white wash at the stern 2–3 beams wide fading into a long
//! narrow pale band): the turbulent wake widens slowly with distance behind the stern
//! (`∝ d^0.4`, between the `d^(1/5)` … `d^(1/2)` growth of far and near turbulent ship
//! wakes reported in the literature, e.g. Milgram, Peltzer and Griffin, "Turbulent ship
//! wakes", 1993) and its intensity decays exponentially with age.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use std::f32::consts::TAU;

use super::particles::{Particle, emitted, smoothstep};
use super::sprites::SpriteLayer;
use super::{OwnedWake, WakeKind, WakeStrip, hash_triple, heading_forward, rand3};
use crate::sinking::{MAX_PATCHES, Patch};

/// Most wakes drawn at once (the nearest are kept).
pub(crate) const MAX_WAKES: usize = 32;
/// Trail points of all wakes together.
pub(crate) const MAX_WAKE_POINTS: usize = 1024;
/// Points of the smoothed trail packed per wake (the curve through the stern's track,
/// resampled; [`curve_trail`]).
pub(crate) const MAX_POINTS_PER_WAKE: usize = 64;
/// Track samples read per wake (the stern now, the history points and an interpolated end).
pub(crate) const MAX_TRACK_POINTS: usize = 130;
/// Largest change of direction between two packed trail points (rad, 6°): a turn keeps
/// its arc, not a polygon of long chords.
const MAX_STEP_TURN: f32 = 0.105;
/// Length of the after body that sheds foam, per hull length: swept sideways in a turn it
/// widens the band it lays ([`curve_trail`]).
const AFTER_BODY: f32 = 0.5;
/// Points of a synthesised straight trail.
const STRAIGHT_POINTS: usize = 12;
/// Standard gravity (m/s²).
const G: f32 = 9.81;
/// Kelvin wave height next to the hull per `U²/g` (low: the observed wakes show no wave
/// pattern in a moderate sea, `notes/observed/presentation/wake.md`).
const KELVIN_SCALE: f32 = 0.04;

/// `Wakes` uniform in `ocean.wgsl` (binding 4 of the ocean group).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct WakeUniforms {
    /// x: wake count (0 = no wakes: the shader skips every wake term), y: 1 = Kelvin waves.
    pub params: [f32; 4],
    /// Four vec4 per wake, see [`pack`].
    pub wakes: [[f32; 4]; 4 * MAX_WAKES],
    /// Trail points: (x, z) relative to the camera, half width (m), intensity.
    pub points: [[f32; 4]; MAX_WAKE_POINTS],
    /// The world-fixed coordinate along the trail of each point (m, [`along`]), four per
    /// vec4.
    pub along: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// Sea-surface patches of sinking ships (see [`pack_patches`]).
    pub patches: [[f32; 4]; 2 * MAX_PATCHES],
}

impl Default for WakeUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

/// Seconds the white foam strip of a surface hull lasts. The data gives one time per class
/// in its wake strips (`notes/formats/val.md`, `ShipWake.TotalWakeTime`: 30 s for a 67 m
/// boat, 60 s for a 115 m destroyer, 120 s for a 190 m battleship); this power law runs
/// through those three (`documentation/rendering/effects.md`, "Wakes").
pub(crate) fn strip_time(length: f32) -> f32 {
    (30.0 * (length.max(1.0) / 67.0).powf(1.3)).clamp(15.0, 180.0)
}

/// Seconds a torpedo's bubble trail lasts: its oldest end has faded to nothing by then
/// ([`trail_intensity`]). *Open value*: observed only that the steam torpedo's trail is a
/// thin white line on the sea (`notes/observed/combat/torpedo-camera.md`), not how long it stays;
/// chosen so the line is plain for about half a minute and gone within a minute and a
/// half (was 180 s with a 45 s decay: the old track stood for minutes in play).
pub const BUBBLE_LIFETIME: f32 = 90.0;
/// Decay time (s) of a bubble trail's brightness with age (*open value*, see
/// [`BUBBLE_LIFETIME`]).
pub const BUBBLE_DECAY: f32 = 25.0;

/// Lifetime (s) of a surface hull's trail per strip time: the white strip lasts
/// [`strip_time`], then a broad pale band fades until this many strip times (observed by an
/// agent playing the original stock game (2026-12-13): after a hard turn and back the old
/// arcs lie beside the new trail as wide faint bands, slowly fading, still there two to
/// three minutes later; `notes/observed/presentation/wake.md`).
const HULL_LIFETIME_STRIPS: f32 = 6.0;
/// Intensity of that pale band (per foam opacity; the white strip starts at 1).
const PALE_BAND: f32 = 0.5;

/// Share of the pale band left where the path curls by `curl` rad/m: a turn's band shows
/// (observed: the old arcs of a hard turn lie as broad pale bands), a straight run's
/// fades soon after the white (the owner's screenshots, 2026-12-13: at flank the white
/// trail fades into the sea within two hull lengths). The turn spreads the stirred water
/// sideways (the after body sweeps across), a straight run leaves it in a narrow lane.
/// *Guess* for the curvatures: full from a 300 m turn radius.
fn pale_share(curl: f32) -> f32 {
    0.2 + 0.8 * smoothstep(0.0008, 0.0033, curl)
}

/// Lifetime (s) of a wake's trail: points older than this are dropped.
fn lifetime(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => HULL_LIFETIME_STRIPS * strip_time(w.length),
        WakeKind::Submerged { .. } => 300.0,
        WakeKind::Bubbles { .. } => BUBBLE_LIFETIME,
    }
}

/// Opacity of a surface hull's foam at `speed` (m/s): none at rest, full from about 9 kn,
/// a little brighter still towards flank speed. The data's strips fade in linearly with
/// speed (`GlobalTransparency`, in a speed unit we do not know); the 4.6 m/s of full
/// opacity is fitted to the observed wakes at 5, 11 and 15 kn
/// (`notes/observed/presentation/wake.md`).
pub(crate) fn foam_opacity(speed: f32) -> f32 {
    let full = ((speed - 0.1) / 4.5).clamp(0.0, 1.0);
    full * (1.0 + 0.25 * ((speed - 4.6) / 3.0).clamp(0.0, 1.0))
}

/// Speed factor of the submerged and bubble trails: slow hulls leave little.
fn speed_factor(speed: f32) -> f32 {
    (speed / 7.0).clamp(0.0, 1.3)
}

/// Half width (m) of the trail at age `a` (s), `d` metres behind the stern. A surface
/// hull's strip starts about one and a half beams wide and spreads by about another 0.6
/// beam (at most 5.4 m) over its white life: observed at flank on a straight run, the trail
/// is narrow, about the hull's beam, and barely spreads (the owner's screenshots,
/// 2026-12-13); in a turn it is wider where the after body sweeps across
/// ([`sweep_width`]). Once the white has gone the pale band goes on spreading, 0.6 beam
/// (each side) per strip time: the old arcs of a turn lie as wide faint bands (observed
/// 2026-12-13, `notes/observed/presentation/wake.md`).
pub(crate) fn trail_half_width(w: &OwnedWake, a: f32, d: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a.max(0.0) / strip_time(w.length);
            0.5 * w.beam
                + w.beam.min(9.0)
                    * (0.25 + 0.35 * (1.0 - (-f / 0.5).exp()) + 0.6 * (f - 1.0).max(0.0))
        }
        WakeKind::Submerged { .. } => 0.5 * w.beam * (1.5 + 1.2 * (d / w.length).powf(0.4)),
        WakeKind::Bubbles { .. } => 0.4 + 0.12 * d.sqrt(),
    }
}

/// Trail intensity at age `a` (s) where the hull passed at `speed` (m/s): for a surface
/// hull about 0 … 1.3, white foam above about 0.1, fading over the strip time, most of it
/// in the first half (`(1 − f)^2.5`: observed at flank on a straight run, the white fades
/// into the sea within 1.5 to 2 hull lengths, the owner's screenshots, 2026-12-13), then a
/// pale band ([`PALE_BAND`], broad and plain in a turn, faint on a straight run:
/// [`pale_share`]) fading out by the lifetime; for submerged hulls and bubbles see the
/// shader.
pub(crate) fn trail_intensity(w: &OwnedWake, a: f32, speed: f32, curl: f32) -> f32 {
    let a = a.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a / strip_time(w.length);
            let white = (1.0 - f).max(0.0).powf(2.5);
            let pale =
                PALE_BAND * pale_share(curl) * (1.0 - smoothstep(2.0, HULL_LIFETIME_STRIPS, f));
            foam_opacity(speed) * white.max(pale)
        }
        WakeKind::Submerged { depth } => {
            0.5 * speed_factor(speed) * (-depth.max(0.0) / 12.0).exp() * (-a / 90.0).exp()
        }
        WakeKind::Bubbles { visibility, .. } => {
            // The bubbles rise for a few seconds before they reach the surface.
            let rise = (a / 4.0).clamp(0.0, 1.0);
            // Then they fade, the oldest end first, gone by the lifetime.
            let end = 1.0 - smoothstep(0.65 * BUBBLE_LIFETIME, BUBBLE_LIFETIME, a);
            1.2 * visibility.clamp(0.0, 1.0)
                * rise
                * rise
                * (3.0 - 2.0 * rise)
                * (-a / BUBBLE_DECAY).exp()
                * end
        }
    }
}

/// Amplitude (m) of the Kelvin waves next to the hull, and their range (m).
pub(crate) fn kelvin_amplitude(w: &OwnedWake) -> (f32, f32) {
    let u2 = w.speed * w.speed;
    if u2 < 0.25 {
        return (0.0, 0.0);
    }
    let base = (KELVIN_SCALE * u2 / G * (w.beam / 8.0).sqrt()).min(1.5);
    let amp = match w.kind {
        WakeKind::Hull => base,
        // Waves of wavenumber k decay as e^(−k z) with depth; the transverse waves have
        // k0 = g / U², the shortest in the pattern decay faster still.
        WakeKind::Submerged { depth } => base * (-(G / u2) * depth.max(0.0)).exp(),
        WakeKind::Bubbles { .. } => 0.0,
    };
    (amp, (15.0 * w.length).min(800.0))
}

/// Bow-wave and side-wash foam strength (0 … 1.25): grows with speed like the trail.
fn bow_strength(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => foam_opacity(w.speed),
        _ => 0.0,
    }
}

/// Trail of stern positions with their age, distance behind the stern and the speed the
/// hull had there, newest first. The speed comes from the track itself (distance over
/// time between points), so a speed change shows at the stern first and the older trail
/// keeps the old speed's look.
fn stern_trail(w: &OwnedWake) -> Vec<(Vec2, f32, f32, f32)> {
    let forward = heading_forward(w.heading);
    let half = 0.5 * w.length;
    let stern = Vec2::new(w.position.x, w.position.z) - forward * half;
    let max_age = lifetime(w);
    let mut out = Vec::with_capacity(MAX_TRACK_POINTS);
    out.push((stern, 0.0, 0.0, w.speed));
    // A torpedo's track starts at its launch: without samples it has none yet.
    if w.trail.is_empty() && !matches!(w.kind, WakeKind::Bubbles { .. }) {
        let len = w.speed * max_age;
        if len < 0.5 {
            return out;
        }
        for k in 1..=STRAIGHT_POINTS {
            let f = k as f32 / STRAIGHT_POINTS as f32;
            let d = len * f * f;
            out.push((stern - forward * d, max_age * f * f, d, w.speed));
        }
        return out;
    }
    let centre = Vec2::new(w.position.x, w.position.z);
    let mut prev_centre = centre;
    let mut prev = (stern, 0.0f32, 0.0f32);
    for p in &w.trail {
        // A sample not astern of the hull's centre now (a frame drawn between two
        // simulation steps can be given the newer step's position, a track can be stale):
        // skipped, or its stern point would lie beside the hull or ahead of the bow.
        if out.len() == 1 && (p.position - centre).dot(forward) > -0.05 * half {
            continue;
        }
        // The hull pointed from this point towards the newer one.
        let dir = (prev_centre - p.position)
            .try_normalize()
            .unwrap_or(forward);
        let s = p.position - dir * half;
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
            out.push((prev.0.lerp(s, t), max_age, prev.2 + (d - prev.2) * t, speed));
            break;
        }
        out.push((s, p.age, d, speed));
        prev = (s, p.age, d);
        prev_centre = p.position;
        if out.len() == MAX_TRACK_POINTS {
            break;
        }
    }
    out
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
    /// Curvature of the path there (rad/m, unsigned; mean over a hull length).
    pub curl: f32,
}

/// Unit tangents of a polyline for a Hermite spline (Bessel tangents: the slope of the
/// parabola through each point and its two neighbours, parameterised by chord length, so
/// the nearer neighbour counts more: where a sparse straight run meets a densely sampled
/// turn the straight stays straight and the turn round, which a Catmull–Rom spline, even
/// a centripetal one, bulges by metres). The ends take the reflection of their neighbour's
/// tangent about the end chord (the end segment keeps its bend).
fn bessel_tangents(p: &[Vec2]) -> Vec<Vec2> {
    let n = p.len();
    let chord = |i: usize| (p[i + 1] - p[i]) / p[i].distance(p[i + 1]).max(1e-4);
    let mut m = vec![Vec2::ZERO; n];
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
    m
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
/// shader (`documentation/rendering/effects.md`, "Wakes", "Trail curve"):
/// 1. a cubic Hermite spline through the track samples with Bessel tangents
///    ([`bessel_tangents`]), densified to about a metre;
/// 2. where the path's curvature changes, the hull's after body swings across its own
///    path (in a steady turn it follows it): with `κ₁`, `κ₂` the mean curvatures over half
///    a hull length before and after a point, `sin β = x / √(1 + x²)`, `x = |κ₁ − κ₂| L/2`
///    (the yaw rate the stern has to catch up, `Δω·(L/2)/U`); most where the rudder is
///    reversed (`κ₁ = −κ₂`), none in a steady turn or on a straight;
/// 3. resampled by arc length: a new point every `step` metres or every [`MAX_STEP_TURN`]
///    of turning, whichever comes first, at most `budget` points (the step grows until they
///    fit), so a fast and a slow hull, or a long and a short track, give the same curve and
///    an arc stays round. Age, speed and the distance along are carried along the curve.
pub(crate) fn curve_trail(
    track: &[(Vec2, f32, f32, f32)],
    length: f32,
    budget: usize,
) -> Vec<CurvePoint> {
    let budget = budget.max(2);
    // Samples closer than 5 cm merged (no zero-length knots).
    let mut raw: Vec<(Vec2, f32, f32)> = Vec::with_capacity(track.len());
    for &(p, age, _, speed) in track {
        if raw.last().is_none_or(|q| q.0.distance(p) > 0.05) {
            raw.push((p, age, speed));
        }
    }
    if raw.len() < 2 {
        return raw
            .iter()
            .map(|&(pos, age, speed)| CurvePoint {
                pos,
                age,
                dist: 0.0,
                speed,
                sweep: 0.0,
                curl: 0.0,
            })
            .collect();
    }
    // 1. Dense points along the spline.
    let n = raw.len();
    let pts: Vec<Vec2> = raw.iter().map(|q| q.0).collect();
    let tangents = bessel_tangents(&pts);
    let mut dense: Vec<(Vec2, f32, f32)> = Vec::with_capacity(n * 8);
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
            dense.push((pos, p1.1 + (p2.1 - p1.1) * t, p1.2 + (p2.2 - p1.2) * t));
        }
    }
    // Arc length and accumulated turning at each dense point.
    let nd = dense.len();
    let mut arc = vec![0.0f32; nd];
    let mut turn = vec![0.0f32; nd];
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
    // 2. Mean curvature over half a length on either side (two moving bounds over the
    //    sorted arc lengths); the after body swings out where they differ.
    let h = 0.5 * length.max(1.0);
    let mut sweep = vec![0.0f32; nd];
    let mut curl = vec![0.0f32; nd];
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
        curl[j] = mean(lo, hi).abs();
        let k = (mean(lo, j) - mean(j, hi)).abs() * h;
        sweep[j] = k / (1.0 + k * k).sqrt();
    }
    // 3. Resample by arc length and turning.
    let total = arc[nd - 1];
    let mut step = (total / (budget - 1) as f32).max(total / 16.0).max(0.5);
    let mut max_turn = MAX_STEP_TURN;
    loop {
        let mut keep = vec![0usize];
        let (mut last_arc, mut last_turn) = (0.0f32, 0.0f32);
        for j in 1..nd - 1 {
            if arc[j] - last_arc >= step || (turn[j] - last_turn).abs() >= max_turn {
                keep.push(j);
                last_arc = arc[j];
                last_turn = turn[j];
            }
        }
        keep.push(nd - 1);
        if keep.len() <= budget {
            return keep
                .into_iter()
                .map(|j| CurvePoint {
                    pos: dense[j].0,
                    age: dense[j].1,
                    dist: arc[j],
                    speed: dense[j].2,
                    sweep: sweep[j],
                    curl: curl[j],
                })
                .collect();
        }
        step *= 1.3;
        max_turn *= 1.3;
    }
}

/// Extra half width (m) of the band a hull lays where its after body swings sideways
/// (`sweep` = sine of the angle to its path): the after body, [`AFTER_BODY`] of the length,
/// sweeps a band that much wider (rudder hard over, and most where the stern swings across
/// as the rudder is reversed: observed, a broad smeared patch wider than the hull behind
/// the stern; `notes/observed/presentation/wake.md`). None for torpedoes.
fn sweep_width(w: &OwnedWake, sweep: f32) -> f32 {
    match w.kind {
        WakeKind::Bubbles { .. } => 0.0,
        _ => 0.5 * AFTER_BODY * w.length * sweep,
    }
}

/// Intensity of a torpedo's surface strip at age `a` (s) where the torpedo ran at `speed`
/// (m/s): white at the tail, fading like a hull's white strip ([`trail_intensity`]) to
/// nothing at the strip's time; faded in with speed as the data's `GlobalTransparency`
/// (Min 0.2, Full 5.0 in every set; read as m/s, a guess: a torpedo runs far faster), so
/// a spent torpedo, stopped, lays none.
fn strip_intensity(strip: &WakeStrip, a: f32, speed: f32) -> f32 {
    let laid = ((speed - 0.2) / (5.0 - 0.2)).clamp(0.0, 1.0);
    laid * (1.0 - a.max(0.0) / strip.time.max(0.1)).max(0.0).powf(1.3)
}

/// The part of a trail curve a surface strip covers: the points younger than its time and
/// the first older one (where it has faded to nothing).
fn strip_points(trail: &[CurvePoint], strip: &WakeStrip) -> usize {
    trail
        .iter()
        .position(|c| c.age >= strip.time)
        .map_or(trail.len(), |k| k + 1)
}

/// World-fixed coordinate along a trail (m) for its streaks: the time the water was laid
/// (wrapped every hour) times the speed there. A parcel of water keeps it as the hull runs
/// on, so the streaks follow the curve and stay where the foam is.
fn along(time: f64, age: f32, speed: f32) -> f32 {
    ((time - f64::from(age)).rem_euclid(3600.0) as f32) * speed.max(1.0)
}

/// Packs the wakes for the shader, relative to `camera` (render frame) at simulation
/// `time`. Wakes are taken nearest first until [`MAX_WAKES`] or the point budget is used.
/// `kelvin` switches the wave pattern. Returns the uniforms and the number of wakes packed.
pub(crate) fn pack(
    wakes: &[OwnedWake],
    camera: Vec3,
    time: f64,
    kelvin: bool,
) -> (WakeUniforms, u32) {
    let mut u = WakeUniforms::default();
    let cam = Vec2::new(camera.x, camera.z);
    let mut order: Vec<(f32, usize)> = wakes
        .iter()
        .enumerate()
        .map(|(i, w)| (Vec2::new(w.position.x, w.position.z).distance(cam), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut count = 0usize;
    let mut used = 0usize;
    for &(_, i) in &order {
        if count == MAX_WAKES {
            break;
        }
        let w = &wakes[i];
        let trail = curve_trail(&stern_trail(w), w.length, MAX_POINTS_PER_WAKE);
        if used + trail.len() > MAX_WAKE_POINTS {
            break;
        }
        let forward = heading_forward(w.heading);
        let bow = Vec2::new(w.position.x, w.position.z) + forward * (0.5 * w.length) - cam;
        let (amp, range) = if kelvin {
            kelvin_amplitude(w)
        } else {
            (0.0, 0.0)
        };
        // Bounding circle of everything the wake draws (pattern, bow wave, trail).
        let mut lo = bow - Vec2::splat(range.max(w.length * 1.5));
        let mut hi = bow + Vec2::splat(range.max(w.length * 1.5));
        if amp <= 0.0 {
            lo = bow - Vec2::splat(w.length * 1.5 + w.beam * 3.0);
            hi = bow + Vec2::splat(w.length * 1.5 + w.beam * 3.0);
        }
        for (k, c) in trail.iter().enumerate() {
            let rel = c.pos - cam;
            let hw = trail_half_width(w, c.age, c.dist) + sweep_width(w, c.sweep);
            lo = lo.min(rel - Vec2::splat(2.0 * hw));
            hi = hi.max(rel + Vec2::splat(2.0 * hw));
            u.points[used + k] = [rel.x, rel.y, hw, trail_intensity(w, c.age, c.speed, c.curl)];
            let j = used + k;
            u.along[j / 4][j % 4] = along(time, c.age, c.speed);
        }
        let centre = 0.5 * (lo + hi);
        let radius = 0.5 * (hi - lo).length();
        let kind = match w.kind {
            WakeKind::Hull => 0.0,
            WakeKind::Submerged { .. } => 1.0,
            WakeKind::Bubbles { .. } => 2.0,
        };
        let base = 4 * count;
        u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
        u.wakes[base + 1] = [w.speed, w.length, w.beam, kind];
        u.wakes[base + 2] = [amp, range, bow_strength(w), trail.len() as f32];
        u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
        used += trail.len();
        count += 1;
        // A torpedo's surface strip: its own entry (kind 3) along the young part of the
        // same curve, a thin white line over the bubbles.
        if let WakeKind::Bubbles {
            strip: Some(strip), ..
        } = w.kind
        {
            let n = strip_points(&trail, &strip);
            if count == MAX_WAKES || n < 2 || used + n > MAX_WAKE_POINTS {
                continue;
            }
            let mut lo = bow;
            let mut hi = bow;
            for (k, c) in trail[..n].iter().enumerate() {
                let rel = c.pos - cam;
                lo = lo.min(rel - Vec2::splat(4.0 * strip.half_width));
                hi = hi.max(rel + Vec2::splat(4.0 * strip.half_width));
                u.points[used + k] = [
                    rel.x,
                    rel.y,
                    strip.half_width,
                    strip_intensity(&strip, c.age, c.speed),
                ];
                let j = used + k;
                u.along[j / 4][j % 4] = along(time, c.age, c.speed);
            }
            // (Slack for the shader's widening of a line thinner than a pixel.)
            let radius = 0.5 * (hi - lo).length() + 4.0;
            let centre = 0.5 * (lo + hi);
            let base = 4 * count;
            u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
            u.wakes[base + 1] = [w.speed, w.length, w.beam, 3.0];
            u.wakes[base + 2] = [0.0, 0.0, 0.0, n as f32];
            u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
            used += n;
            count += 1;
        }
    }
    u.params = [count as f32, if kelvin { 1.0 } else { 0.0 }, 0.0, 0.0];
    (u, count as u32)
}

/// Writes the sea-surface patches of sinking ships (`sinking::derive`, at most
/// [`MAX_PATCHES`]) relative to `camera`: per patch the centre and long axis, then half
/// length, half width, kind and strength (`ocean.wgsl`, `sample_patches`).
pub(crate) fn pack_patches(u: &mut WakeUniforms, patches: &[Patch], camera: Vec3) {
    let cam = Vec2::new(camera.x, camera.z);
    let n = patches.len().min(MAX_PATCHES);
    for (i, p) in patches.iter().take(n).enumerate() {
        let c = p.centre - cam;
        u.patches[2 * i] = [c.x, c.y, p.axis.x, p.axis.y];
        u.patches[2 * i + 1] = [
            p.half_length,
            p.half_width,
            p.kind as u32 as f32,
            p.strength,
        ];
    }
    u.params[2] = n as f32;
}

/// Height of a hull-wash heap's sheet above the sea per metre of rise of the water (the
/// foam sprite fills about the lower 60 % of the sheet; the sheet's length along its lean
/// is this over the lean's sine).
const HEAP_SIZE: f32 = 1.5;
/// Depth of a heap's lower edge under the sea surface (m): the soft-particle fade blends
/// it into the water instead of a hard line.
const HEAP_DEPTH: f32 = 0.3;
/// Lean of a heap's sheet above the horizontal, outboard from its base on the waterline
/// (radians, 80°): water climbing the hull's side, spilling a little outward. Fixed in the
/// world, so it never turns with the view; seen edge-on only from nearly overhead on its
/// own side, where it fades and the sea's foam band carries the wash (a 50° lean was
/// edge-on, and gone, from a camera 50° up on its side).
const HEAP_LEAN: f32 = 1.4;
/// Mean lean of the outer puffs' sheets (radians, about 17°): foam lying on the water.
const PUFF_LEAN: f32 = 0.3;

/// Speed (m/s) whose wash needs every emission slot; slower hulls keep a share of them.
const WASH_SLOT_SPEED: f32 = 12.0;

/// Hulls whose wash is drawn as particles (the nearest).
const MAX_WASH_HULLS: usize = 8;
/// No wash particles beyond this distance from the camera (m): the sea foam carries it
/// (a 2 m puff is about a pixel there at 1080 lines).
const WASH_RANGE: f32 = 1500.0;
/// Full particle detail up to this distance from the camera (m); beyond it the count falls
/// with distance (each puff stretched along the hull to keep the cover), at least
/// [`WASH_MIN_DETAIL`] of it.
const WASH_FULL_DETAIL: f32 = 180.0;
const WASH_MIN_DETAIL: f32 = 0.2;

/// Share of a hull's wash particles drawn at `distance` m from the camera (level of
/// detail): 1 near, falling as `WASH_FULL_DETAIL / distance` (a puff's size on screen),
/// never below [`WASH_MIN_DETAIL`].
pub(crate) fn wash_detail(distance: f32) -> f32 {
    (WASH_FULL_DETAIL / distance.max(1.0)).clamp(WASH_MIN_DETAIL, 1.0)
}

/// White water thrown up along a surface hull as particle groups, one per hull
/// (`documentation/rendering/effects.md`, "Wakes", "Hull wash"): foam heaped against the sides
/// from the stem aft, rising with speed to about `1.2 U²/2g` (the stagnation height of
/// the flow, a little more for the spray; 0.4 m at 5 kn, 2.0 m at 11 kn, 3.6 m at
/// 15 kn, at most half the beam), so a low casing goes awash at
/// speed and a high freeboard does not, and a small spray at the stem. The puffs move aft
/// with the water past the hull and sit on the sea surface (`surface(x, z)`, render
/// frame). Nothing reaches ahead of the stem. Fewer, longer puffs far from the camera
/// ([`wash_detail`]). Stateless: puffs are numbered by emission slot like the other
/// particles.
pub(crate) fn wash(
    wakes: &[OwnedWake],
    time: f64,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec<Particle>> {
    let mut near: Vec<(usize, &OwnedWake, f32)> = wakes
        .iter()
        .enumerate()
        .filter(|(_, w)| matches!(w.kind, WakeKind::Hull) && w.speed > 1.0)
        .map(|(i, w)| {
            let d = Vec2::new(w.position.x - camera.x, w.position.z - camera.z).length();
            // Distance to the nearest point of the hull, roughly.
            (
                i,
                w,
                (d - 0.5 * w.length).max(0.0).hypot(camera.y - w.position.y),
            )
        })
        .filter(|(_, _, d)| *d < WASH_RANGE)
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    near.truncate(MAX_WASH_HULLS);
    near.into_iter()
        .map(|(i, w, d)| {
            let mut group = Vec::new();
            hull_wash(
                w,
                i as u32,
                time,
                density,
                wash_detail(d),
                surface,
                &mut group,
                None,
            );
            group
        })
        .filter(|g| !g.is_empty())
        .collect()
}

/// Width (m) of the foam band outboard of the waterline `x` metres behind the stem at foam
/// strength `strength` (as the ocean shader's side wash, without its ragged edge): about
/// half a beam amidships at standard speed (`notes/observed/presentation/wake.md`), more aft.
fn band_margin(w: &OwnedWake, x: f32, strength: f32) -> f32 {
    let l = w.length;
    let along = (x / l).clamp(0.0, 1.0);
    let flank = smoothstep(1.1, 1.25, foam_opacity(w.speed));
    let entry = (0.25 + 0.45 * flank)
        + (0.75 - 0.45 * flank) * smoothstep(0.0, (0.15 - 0.09 * flank) * l, x);
    w.beam.min(9.0)
        * (0.45 + (0.4 - 0.25 * flank) * along)
        * entry
        * (0.4 + 0.6 * strength.min(1.0))
}

/// The turn the hull is in, from its centre now (`c0`) and its two newest track samples:
/// the circle's centre and the signed rotation (rad per metre of path) that takes a point
/// back along it in time. `None` on a straight (or nearly straight) track.
fn turn_centre(c0: Vec2, p1: Vec2, p2: Vec2) -> Option<(Vec2, f32)> {
    let (a, b) = (p1 - c0, p2 - c0);
    let d = 2.0 * a.perp_dot(b);
    if d.abs() < 1e-6 {
        return None;
    }
    let (aa, bb) = (a.length_squared(), b.length_squared());
    let off = Vec2::new(b.y * aa - a.y * bb, a.x * bb - b.x * aa) / d;
    let radius = off.length();
    if !(radius.is_finite() && radius < 5000.0) {
        return None;
    }
    let centre = c0 + off;
    let (r0, r1) = (c0 - centre, p1 - centre);
    let sign = r0.perp_dot(r1).signum();
    Some((centre, sign / radius))
}

/// Waterline half breadth `x` metres behind the stem (as the ocean shader's side wash).
fn half_breadth(w: &OwnedWake, x: f32) -> f32 {
    let l = w.length;
    0.5 * w.beam
        * (x.max(0.0) / (0.15 * l)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * l, l, x))
}

#[allow(clippy::too_many_arguments)]
fn hull_wash(
    w: &OwnedWake,
    index: u32,
    time: f64,
    density: f32,
    detail: f32,
    surface: &dyn Fn(f32, f32) -> f32,
    out: &mut Vec<Particle>,
    mut keys: Option<&mut Vec<u64>>,
) {
    // Each puff's identity (lane, slot), for following it from frame to frame (tests).
    let mut emit = |key: u64, p: Particle| {
        out.push(p);
        if let Some(k) = keys.as_deref_mut() {
            k.push(key);
        }
    };
    let v = w.speed;
    let strength = foam_opacity(v).min(1.0);
    if strength < 0.02 {
        return;
    }
    let l = w.length;
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * l);
    let height = (1.2 * v * v / (2.0 * G)).min(0.5 * w.beam).min(4.0);
    let seed = hash_triple(w.length.to_bits(), w.beam.to_bits(), index);
    let at = |x: f32, y: f32| bow - fwd * x + side * y;
    // Foam heaped against the sides: per side a lane of low heaps of white water against
    // the hull (quads stretched along it, the foam sprite dense along its lower edge) and a
    // lane of low, looser puffs over the inner part of the foam band outboard (the band
    // itself is the sea's foam). Far away fewer puffs, each stretched over the gap. Every
    // heap is at least as long as it is tall and jittered in place, length and height, so
    // side-on they merge into a ragged bank, never a row of upright stakes.
    // Fixed in the world: each heap and puff is a sheet spanned by its length along the
    // hull and a direction leaning outboard from its base on the waterline, so nothing
    // moves or turns when only the camera does. Emission does not depend on the camera
    // either: far away a hash thins the puffs out (fading at the cut) and the kept ones
    // grow longer, both continuously with distance.
    // The emission clock does not depend on the speed either: puffs are numbered on a
    // fixed interval (as many as the fastest hull needs) and a hash keeps the share the
    // present speed needs (`v / WASH_SLOT_SPEED`), so a puff's age, and with it its place,
    // never jumps when the speed changes (an interval of `spacing / v` renumbered every
    // puff with the slightest change of speed: at 1000 s of simulation time 0.01 m/s moved
    // them 10 m, racing along the hull in a turn).
    let spacing = (0.2 * w.beam).max(1.2);
    let rate = density.max(0.1);
    let gap = spacing / detail;
    let life = 1.6 * l / v;
    let interval = spacing / WASH_SLOT_SPEED / rate;
    let share = (v / WASH_SLOT_SPEED).min(1.0);
    let count = ((life / interval).ceil() as u32 + 1).min(4000);
    // Behind the stern the water stays where the stern passed: puffs follow the stern's
    // path (world-fixed), not the hull's present heading (which swept them sideways in a
    // turn). The path is the circle through the hull's centre now and its two newest
    // track samples (exact in a steady turn, and the same circle whichever frame of it is
    // drawn; a chord to the newest sample swung with the hull).
    let track = stern_trail(w);
    let centre = Vec2::new(w.position.x, w.position.z);
    let turn = match (w.trail.first(), w.trail.get(1)) {
        (Some(p1), Some(p2)) => turn_centre(centre, p1.position, p2.position),
        _ => None,
    };
    let place = |x: f32, y: f32| -> (Vec2, Vec2, Vec2) {
        if x <= l {
            return (at(x, y), fwd, side);
        }
        let s = x - l;
        match turn {
            Some((c, back)) => {
                // Where the water left the hull at the stern, turned back along the circle
                // (`back`: rotation per metre of the centre's path going back in time).
                let r = at(l, y) - c;
                let (sn, cs) = (back * s).sin_cos();
                let q = Vec2::new(r.x * cs - r.y * sn, r.x * sn + r.y * cs);
                // Forward along the path: against the rotation going back.
                let t = (Vec2::new(-q.y, q.x) * -back.signum())
                    .try_normalize()
                    .unwrap_or(fwd);
                (c + q, t, Vec2::new(-t.y, t.x))
            }
            None => (at(l, y) - fwd * s, fwd, side),
        }
    };
    // How far the water has run past the stem in `a` seconds: the speed integrated over the
    // track's history (the present speed now, the track's own speeds further back), so a
    // change of speed moves no puff that is already out (only the newest stretch).
    let speeds: Vec<(f32, f32)> = std::iter::once((0.0, v))
        .chain(track.iter().skip(1).map(|p| (p.1, p.3)))
        .collect();
    let travel = |a: f32| -> f32 {
        let mut d = 0.0;
        for pair in speeds.windows(2) {
            let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
            if a <= t0 {
                return d;
            }
            let t = a.min(t1);
            let vt = v0 + (v1 - v0) * (t - t0) / (t1 - t0).max(1e-3);
            d += 0.5 * (v0 + vt) * (t - t0);
            if a <= t1 {
                return d;
            }
        }
        let (t_last, v_last) = speeds[speeds.len() - 1];
        d + v_last * (a - t_last).max(0.0)
    };
    // Half the longest reach of a heap or puff along the hull: their front edges stay
    // behind the stem.
    let heap_max = (HEAP_SIZE * height + HEAP_DEPTH).max(0.5);
    let front = 0.5 * heap_max.max(0.52 + 0.52 * height);
    let (lean_sin, lean_cos) = HEAP_LEAN.sin_cos();
    for lane in 0..4u32 {
        let sign = if lane % 2 == 0 { 1.0 } else { -1.0 };
        let outer = lane >= 2;
        // Lanes start at different phases so the puffs do not line up across the hull.
        let phase = f64::from(lane) * 0.25 * f64::from(interval);
        for (k, a) in emitted(time + phase, interval, life, count) {
            let r = |j| rand3(seed ^ lane.wrapping_mul(0x9e37_79b9), k, j);
            // Level of detail and speed share: kept while the slot's rank is under the
            // share, faded at the cut. The rank is a golden-ratio sequence, not a hash: any
            // share keeps evenly spread slots (a hash left clumps and gaps, upright
            // streaks seen broadside), and a higher share keeps a superset (a change of
            // speed adds or drops a few, moves none).
            let rank = (f64::from(k) * 0.618_033_988_75 + 0.37 * f64::from(lane)).fract() as f32;
            let keep = ((detail * share - rank) / 0.05).clamp(0.0, 1.0);
            if keep <= 0.0 {
                continue;
            }
            // Half length of the puff along the hull; its front end starts at the stem.
            let half = if outer {
                (0.6 + 0.5 * r(5)) * gap
            } else {
                // At least 1.2 times as long as the tallest heap.
                ((1.0 + 1.2 * r(3)) * gap).max(0.6 * heap_max * (1.0 + 0.5 * r(6)))
            };
            // A whole spacing of jitter: no two heaps a fixed step apart.
            let x = travel(a) + half + front + 1.2 * spacing * r(0);
            // Highest at the stem, low amidships, a little up again at the stern quarter.
            let profile = (1.0 - smoothstep(0.0, 0.25 * l, x)) * 0.3
                + 0.7
                + 0.2 * smoothstep(0.6 * l, 0.95 * l, x);
            let margin = band_margin(w, x, strength);
            let fade = smoothstep(0.0, 0.25, a) * (1.0 - smoothstep(1.0 * l, 1.6 * l, x));
            let breadth = half_breadth(w, x);
            let (_, along, across) = place(x, 0.0);
            let dir = -along * half;
            let outward = across * sign;
            let at = |x: f32, y: f32| place(x, y).0;
            if outer {
                // Over the inner half of the foam band, denser near the hull; low, nearly
                // flat on the water.
                let out_share = r(1) * r(1);
                let size = (0.4 + 0.4 * height * profile).min(0.3 * w.beam) * (0.7 + 0.6 * r(3));
                let base = at(x, sign * (breadth + 0.1 + 0.5 * margin * out_share));
                let (s_, c_) = (PUFF_LEAN * (0.6 + 0.8 * r(2))).sin_cos();
                let lean = Vec3::new(outward.x * c_, s_, outward.y * c_) * (0.5 * size);
                let pos = Vec3::new(base.x, surface(base.x, base.y) - 0.1, base.y) + lean;
                let mut p = Particle::new(pos, size, SpriteLayer::Foam);
                p.streak = Vec3::new(dir.x, 0.0, dir.y);
                p.sheet = lean;
                p.albedo = Vec3::splat(0.95);
                p.opacity = 0.5 * strength * fade * keep * (1.0 - 0.6 * out_share);
                p.forward = 0.5;
                p.extinction = 0.05;
                p.edge_fade = 0.8;
                emit(u64::from(lane) << 32 | u64::from(k), p);
            } else {
                // Behind the stern the heaps settle into the flat foam bed of the trail.
                let settle = 1.0 - smoothstep(0.95 * l, 1.3 * l, x);
                let rise = height * profile * (0.35 + 0.65 * r(2)) * settle;
                // A heap as tall as the water climbs: the foam sprite fills the lower ~60 %
                // of its sheet, whose base is on the waterline `HEAP_DEPTH` under the sea
                // (the soft fade blends it into the water), leaning outboard.
                let size = ((HEAP_SIZE * rise + HEAP_DEPTH) / lean_sin).max(0.5);
                let base = at(x, sign * (breadth + 0.15 * margin * r(1)));
                let lean =
                    Vec3::new(outward.x * lean_cos, lean_sin, outward.y * lean_cos) * (0.5 * size);
                let pos = Vec3::new(base.x, surface(base.x, base.y) - HEAP_DEPTH, base.y) + lean;
                let mut p = Particle::new(pos, size, SpriteLayer::Foam);
                p.streak = Vec3::new(dir.x, 0.0, dir.y);
                p.sheet = lean;
                p.albedo = Vec3::splat(0.9);
                p.opacity = 0.8 * strength * fade * keep * (1.0 - smoothstep(1.0 * l, 1.3 * l, x));
                p.forward = 0.5;
                p.extinction = 0.08;
                // Seen along the hull (from ahead or astern) a heap is a thin line of
                // white: mostly faded, the sea's foam band carries it.
                p.edge_fade = 0.6;
                emit(u64::from(lane) << 32 | u64::from(k), p);
            }
        }
    }
    // Spray at the stem: drops thrown up and out, left behind as the hull runs on.
    let (interval, life) = (0.06 / rate, 1.0);
    let count = (life / interval).ceil() as u32 + 1;
    let up = (2.0 * G * 0.3 * height).sqrt();
    for (k, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(seed ^ 0x7370_7279, k, j);
        let sign = if r(0) < 0.5 { 1.0 } else { -1.0 };
        let vy = up * (0.5 + 0.5 * r(1));
        let y = vy * a - 0.5 * G * a * a;
        if y < -0.2 {
            continue;
        }
        let size = (0.4 + 0.3 * height) * (0.7 + 0.6 * r(4)) * (1.0 + a);
        // Its front edge at the stem at the earliest.
        let x = v * a + 0.03 * l * r(2) + 0.5 * size;
        let off = half_breadth(w, x) + 0.3 + (0.5 + 1.5 * r(3)) * a * up;
        let xz = at(x, sign * off);
        let mut p = Particle::new(
            Vec3::new(xz.x, surface(xz.x, xz.y) + y.max(0.0), xz.y),
            size,
            SpriteLayer::Spray,
        );
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.35 * strength * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4, 1.0, a));
        p.forward = 0.6;
        p.extinction = 0.1;
        p.rotation = TAU * r(5);
        emit(5 << 32 | u64::from(k), p);
    }
    bow_bursts(w, seed, time, rate, strength, surface, &mut emit);
}

/// Seconds a bow burst's mist lives (the data's bow spray generators: `Life` 2 s).
const BURST_LIFE: f32 = 2.0;
/// Rise of the sea at the stem above the hull's mean waterline (m) at which the bow
/// starts throwing spray, and where the burst is full. *Guess*, fitted to the owner's
/// screenshots (2026-12-13): bursts as the bow meets a crest in a light to moderate sea.
const BURST_RISE: (f32, f32) = (0.25, 0.7);

/// Bursts of spray at the stem as the bow drives into a wave crest (observed: the owner,
/// 2026-12-13, screenshots at flank in a light to moderate sea): a cloud of soft white mist
/// wider than the hull, rising 2 to 4 m above the stem and left behind as the hull runs on,
/// gone within about two seconds. The data gives each boat bow spray generators that emit
/// only while the stem is within a height window of the sea (`FastGenHeightControl`,
/// `notes/formats/val.md`). Stateless: each puff is gated by the sea's rise, now, where the
/// stem was when it was thrown (a crest moves little in its life), so a burst grows and
/// fades with the crest and never pops.
fn bow_bursts(
    w: &OwnedWake,
    seed: u32,
    time: f64,
    rate: f32,
    strength: f32,
    surface: &dyn Fn(f32, f32) -> f32,
    emit: &mut dyn FnMut(u64, Particle),
) {
    let v = w.speed;
    let l = w.length;
    if v < 2.0 {
        return;
    }
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let centre = Vec2::new(w.position.x, w.position.z);
    let bow = centre + fwd * (0.5 * l);
    // The hull's mean waterline: the sea along its middle half.
    let mean = [-0.25f32, 0.0, 0.25]
        .iter()
        .map(|f| {
            let p = centre + fwd * (f * l);
            surface(p.x, p.y)
        })
        .sum::<f32>()
        / 3.0;
    // The faster the hull, the harder it meets the crest.
    let drive = smoothstep(2.0, 7.0, v) * strength;
    let (interval, count) = (0.025 / rate, (BURST_LIFE * rate / 0.025).ceil() as u32 + 1);
    let width = w.beam.min(9.0);
    for (k, a) in emitted(time, interval, BURST_LIFE, count) {
        let r = |j| rand3(seed ^ 0x6275_7273, k, j);
        // Where the stem was when this puff was thrown.
        let thrown = bow - fwd * (v * a);
        let rise = surface(thrown.x, thrown.y) - mean;
        let gate = smoothstep(BURST_RISE.0, BURST_RISE.1, rise) * drive;
        if gate <= 0.01 {
            continue;
        }
        // Up 2 to 4 m and out to either side, slowing in the air; drifting aft.
        let t = a / BURST_LIFE;
        let up = (2.0 + 2.0 * r(1)) * (1.0 - (-3.0 * t).exp()) - 0.8 * t * t;
        let out = (r(0) - 0.5) * 2.0 * width * (0.3 + 0.9 * t);
        let xz = thrown + side * out - fwd * (0.04 * l * r(2));
        let size = (1.0 + 1.5 * r(3)) * (0.6 + 1.6 * t) * (width / 6.0).clamp(0.6, 1.5);
        let mut p = Particle::new(
            Vec3::new(xz.x, surface(xz.x, xz.y) + 0.3 + up.max(0.0), xz.y),
            size,
            SpriteLayer::Spray,
        );
        p.albedo = Vec3::splat(0.92);
        p.opacity = 0.65 * gate * smoothstep(0.0, 0.1, t) * (1.0 - smoothstep(0.4, 1.0, t));
        p.forward = 0.6;
        p.extinction = 0.05;
        p.rotation = TAU * r(5);
        emit(6 << 32 | u64::from(k), p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::TrailPoint;

    /// Curvature of a hard turn's path (rad/m: a 200 m radius).
    const TURN: f32 = 0.005;

    fn hull(speed: f32) -> OwnedWake {
        OwnedWake {
            position: Vec3::new(100.0, 0.0, -50.0),
            heading: 0.0,
            speed,
            beam: 7.0,
            length: 70.0,
            kind: WakeKind::Hull,
            trail: Vec::new(),
        }
    }

    #[test]
    fn trail_widens_and_fades() {
        let w = hull(8.0);
        let t = strip_time(w.length);
        assert!(trail_half_width(&w, 0.0, 0.0) < trail_half_width(&w, t, 500.0));
        // About one and a half beams wide at the stern, about two at the end of the strip.
        assert!((trail_half_width(&w, 0.0, 0.0) - 0.75 * w.beam).abs() < 1e-4);
        assert!(trail_half_width(&w, t, 0.0) < 1.9 * w.beam);
        // White at the stern of a fast hull, fading over the strip time, then a broad pale
        // band spreading and fading out by the lifetime.
        assert!(trail_intensity(&w, 0.0, w.speed, TURN) > 1.0);
        assert!(trail_intensity(&w, 0.5 * t, w.speed, TURN) < 0.7);
        let pale = trail_intensity(&w, 1.2 * t, w.speed, TURN);
        assert!(pale > 0.4 && pale < 0.8, "{pale}");
        assert!(trail_intensity(&w, 3.0 * t, w.speed, TURN) < pale);
        assert_eq!(trail_intensity(&w, lifetime(&w), w.speed, TURN), 0.0);
        // On a straight run the pale band is faint: the white fades into the sea.
        let straight = trail_intensity(&w, 1.2 * t, w.speed, 0.0);
        assert!(straight < 0.4 * pale, "{straight}");
        assert!(trail_intensity(&w, 0.25 * t, w.speed, 0.0) > 0.4);
        // The white has faded by about half the strip time (two hull lengths at flank).
        assert!(trail_intensity(&w, 0.5 * t, w.speed, 0.0) < 0.3);
        assert!(trail_half_width(&w, 3.0 * t, 0.0) > trail_half_width(&w, t, 0.0) + w.beam);
        // Slow: fainter.
        assert!(
            trail_intensity(&w, 0.0, 2.6, TURN) < 0.7 * trail_intensity(&w, 0.0, w.speed, TURN)
        );
        let t = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 1.0,
                strip: None,
            },
            ..hull(20.0)
        };
        assert_eq!(
            trail_intensity(&t, 0.0, 20.0, TURN),
            0.0,
            "bubbles still rising"
        );
        assert!(trail_intensity(&t, 10.0, 20.0, TURN) > 0.5);
        let electric = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 0.05,
                strip: None,
            },
            ..t.clone()
        };
        assert!(trail_intensity(&electric, 10.0, 20.0, TURN) < 0.1);
    }

    #[test]
    fn bubble_trails_fade_from_their_old_end_and_end() {
        let t = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 1.0,
                strip: None,
            },
            ..hull(20.0)
        };
        let i = |a: f32| trail_intensity(&t, a, 20.0, TURN);
        assert!(i(10.0) > i(30.0) && i(30.0) > i(60.0) && i(60.0) > 0.0);
        assert!(i(30.0) > 0.25, "plain for about half a minute: {}", i(30.0));
        assert_eq!(i(BUBBLE_LIFETIME), 0.0);
        assert_eq!(lifetime(&t), BUBBLE_LIFETIME);
        // No samples yet (just launched): no track behind it, not a straight line of a
        // whole lifetime's run.
        assert_eq!(stern_trail(&t).len(), 1);
        // Points past the lifetime are dropped.
        let trail: Vec<TrailPoint> = (1..40)
            .map(|k| TrailPoint {
                position: Vec2::new(100.0, -50.0 + 100.0 * k as f32),
                age: 5.0 * k as f32,
            })
            .collect();
        let old = OwnedWake { trail, ..t.clone() };
        let s = stern_trail(&old);
        assert!(s.iter().all(|p| p.1 <= BUBBLE_LIFETIME));
        assert!((s.last().unwrap().1 - BUBBLE_LIFETIME).abs() < 1e-3);
    }

    #[test]
    fn strip_time_follows_the_data() {
        // The data's strip times: 30 s (67 m), 60 s (115 m), 120 s (190 m).
        assert!((strip_time(67.0) - 30.0).abs() < 0.5);
        assert!((strip_time(115.0) - 60.0).abs() < 3.0);
        assert!((strip_time(190.0) - 120.0).abs() < 6.0);
        assert_eq!(foam_opacity(0.0), 0.0);
        assert!(foam_opacity(2.6) > 0.4 && foam_opacity(2.6) < 0.7);
        assert!(foam_opacity(7.7) > foam_opacity(5.7));
    }

    #[test]
    fn history_speed_lags_a_speed_change() {
        // Was at 3 m/s until now, the order just went to 8 m/s: the stern still shows 3.
        let mut w = hull(8.0);
        w.trail = (1..20)
            .map(|i| TrailPoint {
                position: Vec2::new(100.0, -50.0 + 15.0 * i as f32),
                age: 5.0 * i as f32,
            })
            .collect();
        let t = stern_trail(&w);
        assert!((t[0].3 - 3.0).abs() < 1e-3, "{:?}", t[0]);
        assert!(t.iter().skip(1).all(|p| (p.3 - 3.0).abs() < 1e-3));
    }

    #[test]
    fn wash_rises_with_speed_and_is_stable() {
        let flat = |_: f32, _: f32| 0.0;
        let top = |speed: f32| {
            let g = wash(&[hull(speed)], 100.0, 1.0, Vec3::ZERO, &flat);
            g.iter()
                .flatten()
                .filter(|p| p.opacity > 0.05)
                .map(|p| p.pos.y + 0.5 * p.size)
                .fold(0.0f32, f32::max)
        };
        assert!(
            top(2.6) < top(5.7) && top(5.7) < top(7.7),
            "{} {} {}",
            top(2.6),
            top(5.7),
            top(7.7)
        );
        assert!(wash(&[hull(0.5)], 100.0, 1.0, Vec3::ZERO, &flat).is_empty());
        let a = wash(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
        let b = wash(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
        assert_eq!(a.len(), 1);
        assert!(
            a[0].iter()
                .zip(&b[0])
                .all(|(p, q)| p.pos == q.pos && p.size == q.size)
        );
        // Everything beside the hull, nothing far ahead of the bow.
        let w = hull(6.0);
        let bow_z = w.position.z - 0.5 * w.length;
        assert!(
            a[0].iter().all(|p| p.pos.z > bow_z - 3.0),
            "ahead of the stem"
        );
    }

    /// Along-hull distance behind the stem and signed lateral offset of a render-frame
    /// point (x, z) for the hull `w`.
    fn hull_frame(w: &OwnedWake, p: Vec2) -> (f32, f32) {
        let fwd = heading_forward(w.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
        let q = p - bow;
        (-q.dot(fwd), q.dot(side))
    }

    /// How far a puff reaches along `fwd` beyond its streak: half its size for a
    /// camera-facing quad, its sheet's own reach for a sheet fixed in the world.
    fn across_reach(p: &Particle, fwd: Vec2) -> f32 {
        if p.sheet == Vec3::ZERO {
            0.5 * p.size
        } else {
            Vec2::new(p.sheet.x, p.sheet.z).dot(fwd).abs()
        }
    }

    /// A hull at `v` m/s turning at `omega` rad/s (0: straight) since time 0, at time `t`,
    /// with its track sampled every 5 s as the game passes it.
    fn moving_hull(v: f64, omega: f64, t: f64) -> OwnedWake {
        let centre = |t: f64| -> Vec2 {
            let p = if omega.abs() < 1e-9 {
                glam::DVec2::new(0.0, -v * t)
            } else {
                let h = omega * t;
                glam::DVec2::new(1.0 - h.cos(), -h.sin()) * (v / omega)
            };
            Vec2::new(p.x as f32 + 100.0, p.y as f32 - 50.0)
        };
        let c = centre(t);
        // Samples on the 5 s grid, as the game takes them.
        let last = (t / 5.0).floor() * 5.0;
        let trail = (0..40)
            .map(|i| last - 5.0 * f64::from(i))
            .filter(|&ts| ts >= 0.0 && t - ts > 1e-6)
            .map(|ts| TrailPoint {
                position: centre(ts),
                age: (t - ts) as f32,
            })
            .collect();
        OwnedWake {
            position: Vec3::new(c.x, 0.0, c.y),
            heading: (omega * t) as f32,
            speed: v as f32,
            beam: 6.2,
            length: 67.0,
            kind: WakeKind::Hull,
            trail,
        }
    }

    /// The wash's puffs at `t` with their identities.
    fn keyed_wash(w: &OwnedWake, t: f64) -> Vec<(u64, Particle)> {
        let flat = |_: f32, _: f32| 0.0;
        let (mut ps, mut keys) = (Vec::new(), Vec::new());
        hull_wash(w, 0, t, 1.0, 1.0, &flat, &mut ps, Some(&mut keys));
        keys.into_iter().zip(ps).collect()
    }

    #[test]
    fn wash_stays_put_in_the_world_straight_and_turning() {
        // Straight and in a hard turn (about 2.5°/s), at 8 and 16 kn, frames 1/20 s apart
        // (×1) and 0.4 s apart (×8): every puff moves with the water, which stays where it
        // is behind the stern and is pushed aside alongside, never forward. Late in a long
        // run (t = 1000 s): once a puff's slot clock depended on the speed, the slightest
        // change of speed renumbered them all and they raced along the hull.
        for v in [4.1, 8.2] {
            for omega in [0.0, 0.044] {
                for dt in [0.05, 0.4] {
                    let t = 1000.0;
                    let (w1, w2) = (moving_hull(v, omega, t), moving_hull(v, omega, t + dt));
                    let a = keyed_wash(&w1, t);
                    let b: std::collections::HashMap<u64, Particle> =
                        keyed_wash(&w2, t + dt).into_iter().collect();
                    let fwd = heading_forward(w1.heading);
                    let (mut n, mut worst_fwd, mut worst_behind) = (0, f32::MIN, 0.0f32);
                    for (key, p) in &a {
                        let Some(q) = b.get(key) else { continue };
                        if key >> 32 == 5 || p.opacity < 0.05 || q.opacity < 0.05 {
                            continue;
                        }
                        let base =
                            |p: &Particle| Vec2::new(p.pos.x - p.sheet.x, p.pos.z - p.sheet.z);
                        let vel = (base(q) - base(p)) / dt as f32;
                        let (x, _) = hull_frame(&w1, base(p));
                        n += 1;
                        worst_fwd = worst_fwd.max(vel.dot(fwd));
                        if x > 1.1 * w1.length {
                            worst_behind = worst_behind.max(vel.length());
                        }
                    }
                    let msg = format!(
                        "{v} m/s, {omega} rad/s, dt {dt}: {n} puffs, forward {worst_fwd:.2} m/s, \
                         behind the stern {worst_behind:.2} m/s"
                    );
                    eprintln!("{msg}");
                    assert!(n > 50, "{msg}");
                    assert!(worst_fwd < 0.1 * v as f32, "{msg}");
                    assert!(worst_behind < 0.1 * v as f32, "{msg}");
                }
            }
        }
    }

    #[test]
    fn wash_does_not_jump_when_the_speed_changes() {
        // A slight speed change between two frames (the turn's speed loss, a wave): the
        // puffs already out stay where they are (only the newest stretch of water moves).
        let t = 1000.0;
        let w1 = moving_hull(8.2, 0.0, t);
        let w2 = OwnedWake {
            speed: 8.15,
            ..w1.clone()
        };
        let a = keyed_wash(&w1, t);
        let b: std::collections::HashMap<u64, Particle> = keyed_wash(&w2, t).into_iter().collect();
        let mut worst = 0.0f32;
        for (key, p) in &a {
            if let Some(q) = b.get(key)
                && key >> 32 != 5
            {
                worst = worst.max(p.pos.distance(q.pos));
            }
        }
        assert!(worst < 0.3, "moved {worst:.2} m");
    }

    #[test]
    fn wash_sheets_are_fixed_in_the_world() {
        // The same hull and time seen from anywhere within full detail: the very same
        // particles (nothing depends on the camera), each heap's base on the waterline
        // beside the hull, leaning outboard and up.
        let flat = |_: f32, _: f32| 0.0;
        let w = hull(7.7);
        let at = |cam: Vec3| wash(std::slice::from_ref(&w), 60.0, 1.0, cam, &flat);
        let a = at(w.position + Vec3::new(40.0, 1.5, 0.0));
        for cam in [
            Vec3::new(-30.0, 25.0, 20.0),
            Vec3::new(0.0, 60.0, -80.0),
            Vec3::new(5.0, 3.0, 90.0),
        ] {
            let b = at(w.position + cam);
            assert_eq!(a.len(), b.len());
            for (p, q) in a.iter().flatten().zip(b.iter().flatten()) {
                assert!(p.pos == q.pos && p.sheet == q.sheet && p.streak == q.streak);
                assert!(p.opacity == q.opacity && p.size == q.size);
            }
        }
        let fwd = heading_forward(w.heading);
        let heaps: Vec<&Particle> = a
            .iter()
            .flatten()
            .filter(|p| p.layer == SpriteLayer::Foam && p.sheet.y > 0.6 * p.sheet.length())
            .collect();
        assert!(heaps.len() > 20, "{}", heaps.len());
        for p in heaps {
            let base = p.pos - p.sheet;
            let (x, y) = hull_frame(&w, Vec2::new(base.x, base.z));
            let (_, yc) = hull_frame(&w, Vec2::new(p.pos.x, p.pos.z));
            assert!(
                base.y < 0.0 && p.pos.y > base.y,
                "base under the sea, top above"
            );
            assert!(yc.abs() > y.abs(), "leans outboard");
            assert!(
                y.abs() - half_breadth(&w, x) < 0.15 * w.beam.min(9.0) * 0.85 + 1e-3,
                "base on the waterline: {y} at {x}"
            );
            assert!(Vec2::new(p.streak.x, p.streak.z).dot(fwd).abs() > 0.0);
        }
    }

    #[test]
    fn wash_hugs_the_hull_and_stays_behind_the_stem() {
        let flat = |_: f32, _: f32| 0.0;
        for speed in [2.6, 5.7, 7.7] {
            for heading in [0.0, 1.1] {
                let w = OwnedWake {
                    heading,
                    ..hull(speed)
                };
                let cam = w.position + Vec3::new(20.0, 15.0, 0.0);
                for time in [40.0, 41.3, 77.7] {
                    let g = wash(std::slice::from_ref(&w), time, 1.0, cam, &flat);
                    let ps: Vec<&Particle> =
                        g.iter().flatten().filter(|p| p.opacity > 0.01).collect();
                    assert!(!ps.is_empty());
                    let fwd = heading_forward(heading);
                    for p in &ps {
                        // The front edge of each puff (streak and size) behind the stem.
                        let (x, _) = hull_frame(&w, Vec2::new(p.pos.x, p.pos.z));
                        let reach =
                            Vec2::new(p.streak.x, p.streak.z).dot(fwd).abs() + across_reach(p, fwd);
                        assert!(
                            x - reach > -0.05,
                            "{speed} m/s: puff reaches {:.2} m ahead of the stem",
                            reach - x
                        );
                    }
                    // White water against the waterline on both sides from the shoulders
                    // to the quarter: a puff whose inner edge is on the hull's waterline
                    // (within 0.5 m) in every tenth of the length.
                    for station in 1..9 {
                        let (lo, hi) = (0.1 * station as f32, 0.1 * (station + 1) as f32);
                        for sign in [-1.0f32, 1.0] {
                            let hit = ps.iter().any(|p| {
                                let (x, y) = hull_frame(&w, Vec2::new(p.pos.x, p.pos.z));
                                let reach = Vec2::new(p.streak.x, p.streak.z).dot(fwd).abs();
                                let side = Vec2::new(-fwd.y, fwd.x);
                                let inner = if p.sheet == Vec3::ZERO {
                                    0.5 * p.size
                                } else {
                                    Vec2::new(p.sheet.x, p.sheet.z).dot(side).abs()
                                };
                                x + reach >= lo * w.length
                                    && x - reach <= hi * w.length
                                    && y * sign > 0.0
                                    && y.abs() - inner <= half_breadth(&w, x) + 0.5
                            });
                            assert!(hit, "{speed} m/s, time {time}: gap at {lo} L, side {sign}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn wash_thins_out_with_distance() {
        let flat = |_: f32, _: f32| 0.0;
        let w = hull(6.0);
        let count = |d: f32| -> usize {
            let cam = w.position + Vec3::new(d, 10.0, 0.0);
            wash(std::slice::from_ref(&w), 60.0, 1.0, cam, &flat)
                .iter()
                .map(Vec::len)
                .sum()
        };
        let (near, mid, far) = (count(60.0), count(600.0), count(1400.0));
        assert!(
            near > 2 * mid && mid >= far && far > 0,
            "{near} {mid} {far}"
        );
        assert_eq!(count(3000.0), 0, "the sea's foam alone far away");
        assert_eq!(wash_detail(10.0), 1.0);
        assert!((wash_detail(10_000.0) - WASH_MIN_DETAIL).abs() < 1e-6);
    }

    #[test]
    fn trail_never_starts_ahead_of_the_stern() {
        // The newest sample is ahead of the hull's centre (a frame drawn between two
        // simulation steps given the newer step's position): skipped. The strip starts on
        // the centre line at the stern, as wide as the hull at least, and runs astern.
        let mut w = hull(6.0);
        let centre = Vec2::new(w.position.x, w.position.z);
        w.trail = std::iter::once(TrailPoint {
            position: centre + Vec2::new(0.0, -3.0),
            age: 0.5,
        })
        .chain((1..30).map(|i| TrailPoint {
            position: centre + Vec2::new(0.0, 30.0 * i as f32),
            age: 5.0 * i as f32,
        }))
        .collect();
        let t = stern_trail(&w);
        let (sx, sy) = hull_frame(&w, t[0].0);
        assert!((sx - w.length).abs() < 1e-3 && sy.abs() < 1e-3);
        assert!(trail_half_width(&w, 0.0, 0.0) > 0.5 * w.beam + 1.0);
        for p in &t[1..] {
            let (x, y) = hull_frame(&w, p.0);
            assert!(x > w.length, "a trail point {x:.1} m behind the stem");
            assert!(y.abs() < 1e-3);
        }
        let (u, n) = pack(std::slice::from_ref(&w), Vec3::ZERO, 0.0, false);
        assert_eq!(n, 1);
        let fwd = heading_forward(w.heading);
        let bow = centre + fwd * (0.5 * w.length);
        for p in &u.points[..t.len()] {
            assert!((Vec2::new(p[0], p[1]) - bow).dot(fwd) < -0.99 * w.length);
        }
    }

    #[test]
    fn kelvin_weakens_with_depth() {
        let surface = kelvin_amplitude(&hull(4.0)).0;
        let sub = kelvin_amplitude(&OwnedWake {
            kind: WakeKind::Submerged { depth: 10.0 },
            ..hull(4.0)
        })
        .0;
        assert!(surface > 0.05 && sub < 0.01 * surface, "{surface} {sub}");
        assert_eq!(kelvin_amplitude(&hull(0.1)).0, 0.0);
    }

    #[test]
    fn straight_trail_runs_astern() {
        let w = hull(5.0);
        let t = stern_trail(&w);
        assert_eq!(t.len(), STRAIGHT_POINTS + 1);
        // Heading 0 = towards −Z: the trail runs towards +Z from the stern at z = −15.
        assert!((t[0].0 - Vec2::new(100.0, -15.0)).length() < 1e-4);
        assert!(t.windows(2).all(|p| p[1].0.y > p[0].0.y && p[1].1 > p[0].1));
        assert!((t.last().unwrap().1 - lifetime(&w)).abs() < 1e-3);
    }

    #[test]
    fn history_trail_is_cut_at_the_lifetime() {
        let mut w = hull(5.0);
        w.trail = (1..100)
            .map(|i| TrailPoint {
                position: Vec2::new(100.0 + i as f32, -50.0 + 50.0 * i as f32),
                age: 10.0 * i as f32,
            })
            .collect();
        let t = stern_trail(&w);
        assert!(t.len() <= MAX_TRACK_POINTS);
        assert!(t.iter().all(|p| p.1 <= lifetime(&w)));
        assert!(t.windows(2).all(|p| p[1].2 >= p[0].2));
    }

    #[test]
    fn pack_is_camera_relative_and_bounded() {
        let wakes: Vec<_> = (0..40)
            .map(|i| OwnedWake {
                position: Vec3::new(i as f32 * 100.0, 0.0, 0.0),
                ..hull(6.0)
            })
            .collect();
        let cam = Vec3::new(1000.0, 10.0, 0.0);
        let (u, n) = pack(&wakes, cam, 0.0, true);
        assert_eq!(
            n as usize,
            (MAX_WAKE_POINTS / (STRAIGHT_POINTS + 1)).min(MAX_WAKES)
        );
        assert_eq!(u.params[0], n as f32);
        // Nearest first: the wake at x = 1000 m is the camera's own column.
        let bow = u.wakes[0];
        assert!(
            bow[0].abs() < 1e-3 && (bow[1] + 35.0).abs() < 1e-3,
            "{bow:?}"
        );
        let (_, none) = pack(&[], cam, 0.0, true);
        assert_eq!(none, 0);
        let (off, _) = pack(&wakes[..1], cam, 0.0, false);
        assert_eq!(off.wakes[2][0], 0.0, "no Kelvin amplitude when off");
    }

    /// A stern track sampled every `dt` seconds for `n` samples, newest first: positions
    /// from `at(t)` with `t` the time before now.
    fn track(
        at: impl Fn(f32) -> Vec2,
        speed: f32,
        dt: f32,
        n: usize,
    ) -> Vec<(Vec2, f32, f32, f32)> {
        (0..n)
            .map(|i| {
                let t = i as f32 * dt;
                (at(t), t, 0.0, speed)
            })
            .collect()
    }

    #[test]
    fn a_circular_stern_path_gives_a_round_arc() {
        // The stern on a circle of 140 m at 7 m/s, sampled only every 5 s (35 m chords):
        // the curve stays on the circle between the samples, and the points are close
        // enough that no chord cuts the arc by more than a few centimetres.
        let (r, v) = (140.0f32, 7.0f32);
        let at = |t: f32| {
            let a = v * t / r;
            Vec2::new(r * a.cos(), r * a.sin())
        };
        let c = curve_trail(&track(at, v, 5.0, 20), 67.0, MAX_POINTS_PER_WAKE);
        assert!(
            c.len() <= MAX_POINTS_PER_WAKE && c.len() > 20,
            "{}",
            c.len()
        );
        let mut worst = 0.0f32;
        for p in &c {
            worst = worst.max((p.pos.length() - r).abs());
        }
        assert!(worst < 0.3, "off the circle by {worst:.2} m");
        for pair in c.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            // The chord's sagitta on this circle.
            let chord = a.pos.distance(b.pos);
            assert!(chord * chord / (8.0 * r) < 0.25, "chord {chord:.1} m");
            assert!(b.age > a.age && b.dist > a.dist);
        }
        // Ages and arc length follow the stern's motion.
        let last = c.last().unwrap();
        assert!((last.age - 95.0).abs() < 1e-3);
        assert!(
            (last.dist - v * 95.0).abs() < 0.01 * v * 95.0,
            "{}",
            last.dist
        );
        // A steady turn: the after body follows the path, no sweep (away from the ends).
        let mid = c[c.len() / 2];
        assert!(mid.sweep < 0.02, "{}", mid.sweep);
        // Straight: no sweep, and few points.
        let s = curve_trail(&track(|t| Vec2::new(0.0, 7.0 * t), 7.0, 5.0, 20), 67.0, 64);
        assert!(
            s.len() <= 18 && s.iter().all(|p| p.sweep < 1e-3),
            "{}",
            s.len()
        );
    }

    #[test]
    fn reversing_the_rudder_lays_a_hook() {
        // 60 s hard to port, then 30 s hard to starboard (radius 140 m, 7 m/s), sampled
        // every 1.5 s: the trail runs back from the stern on the new arc and curls the
        // other way into the old one, an S whose two halves turn opposite ways; the
        // sweep peaks on the arcs, not on the straight inflection.
        let (r, v) = (140.0f32, 7.0f32);
        let w = v / r;
        // The path going back in time from now: starboard arc for 30 s, then port.
        let at = |t: f32| -> Vec2 {
            let t1 = t.min(30.0);
            let p1 = Vec2::new(r * (1.0 - (w * t1).cos()), -r * (w * t1).sin());
            if t <= 30.0 {
                return p1;
            }
            // On along the tangent at the reversal (going back in time), curving the other
            // way (the new arc bends left going back, the old one right).
            let h = w * 30.0;
            let tangent = Vec2::new(h.sin(), -h.cos());
            let normal = Vec2::new(tangent.y, -tangent.x);
            let a = w * (t - 30.0);
            p1 + tangent * (r * a.sin()) + normal * (r * (1.0 - a.cos()))
        };
        let c = curve_trail(&track(at, v, 1.5, 61), 67.0, MAX_POINTS_PER_WAKE);
        assert!(c.len() <= MAX_POINTS_PER_WAKE);
        let turning = |a: &CurvePoint, b: &CurvePoint, d: &CurvePoint| {
            (b.pos - a.pos).perp_dot(d.pos - b.pos)
        };
        let split = c.iter().position(|p| p.age > 30.0).unwrap();
        let new: Vec<f32> = c[..split]
            .windows(3)
            .map(|q| turning(&q[0], &q[1], &q[2]))
            .collect();
        let old: Vec<f32> = c[split..]
            .windows(3)
            .map(|q| turning(&q[0], &q[1], &q[2]))
            .collect();
        let sign = |s: &[f32]| {
            s.iter()
                .filter(|x| x.abs() > 1e-3)
                .map(|x| x.signum())
                .sum::<f32>()
        };
        assert!(
            sign(&new) * sign(&old) < 0.0,
            "both halves turn the same way"
        );
        assert!(sign(&new).abs() >= 0.8 * new.len() as f32 - 2.0);
        // Every point on its arc within a few decimetres of the exact path.
        for p in &c {
            let exact = at(p.age);
            assert!(p.pos.distance(exact) < 0.5, "{:?} vs {exact:?}", p.pos);
        }
        let inflection = c
            .iter()
            .min_by(|a, b| (a.age - 30.0).abs().total_cmp(&(b.age - 30.0).abs()))
            .unwrap();
        // The stern swings across where the rudder was reversed: the sweep peaks there (at
        // most sin β = x/√(1+x²), x = 2κ·L/2, less as the spline rounds the reversal),
        // none on the steady arcs.
        let x = 2.0 * 33.5 / r;
        let peak = c.iter().max_by(|a, b| a.sweep.total_cmp(&b.sweep)).unwrap();
        assert!((peak.age - 30.0).abs() < 3.0, "peak at {} s", peak.age);
        assert!(peak.sweep > 0.25 && peak.sweep <= x / (1.0 + x * x).sqrt() + 0.02);
        assert!(inflection.sweep > 0.25, "{}", inflection.sweep);
        assert!(c[split / 3].sweep < 0.05 && c[split + 2 * (c.len() - split) / 3].sweep < 0.05);
    }

    #[test]
    fn a_torpedo_gyro_turn_keeps_its_short_arc() {
        // A 75° turn on 35 m at 15 m/s (2.9 s), sampled every 0.25 s while turning, then
        // a straight run sampled every 5 s: the curve keeps the arc (points every 6° of
        // it), then runs straight.
        let (r, v) = (35.0f32, 15.0f32);
        let turn = 75f32.to_radians();
        let t_arc = turn * r / v;
        let run = 20.0f32;
        // Forward in time from the launch at the origin heading +y, turning to +x.
        let path = |s: f32| -> Vec2 {
            if s <= t_arc {
                let a = v * s / r;
                Vec2::new(r * (1.0 - a.cos()), r * a.sin())
            } else {
                let end = Vec2::new(r * (1.0 - turn.cos()), r * turn.sin());
                end + Vec2::new(turn.sin(), turn.cos()) * v * (s - t_arc)
            }
        };
        let now = t_arc + run;
        let mut times: Vec<f32> = (0..=12).map(|k| t_arc * k as f32 / 12.0).collect();
        times.extend((1..=4).map(|k| t_arc + 5.0 * k as f32));
        let tr: Vec<_> = times
            .iter()
            .rev()
            .map(|&s| (path(s), now - s, 0.0, v))
            .collect();
        let c = curve_trail(&tr, 7.0, MAX_POINTS_PER_WAKE);
        let on_arc = c.iter().filter(|p| now - p.age < t_arc - 0.1).count();
        assert!(on_arc >= 10, "{on_arc} points on the arc");
        for p in &c {
            // On the arc within 0.3 m; on the straight beyond it within 0.6 m (its first
            // tangent comes from the arc's last chord).
            let e = p.pos.distance(path(now - p.age));
            let tol = if now - p.age <= t_arc { 0.3 } else { 0.6 };
            assert!(e < tol, "{e:.2} m off at {:.2} s", now - p.age);
        }
    }

    #[test]
    fn a_steam_torpedo_lays_a_thin_surface_strip() {
        // A torpedo running north at 20 m/s for 40 s, a trail point every second.
        let strip = WakeStrip {
            half_width: 0.15,
            time: 5.0,
        };
        let torpedo = |strip| OwnedWake {
            position: Vec3::new(0.0, -4.0, -800.0),
            heading: 0.0,
            speed: 20.0,
            beam: 0.53,
            length: 7.2,
            kind: WakeKind::Bubbles {
                visibility: 0.2,
                strip,
            },
            trail: (1..=40)
                .map(|k| TrailPoint {
                    position: Vec2::new(0.0, -800.0 + 20.0 * k as f32),
                    age: k as f32,
                })
                .collect(),
        };
        let cam = Vec3::new(0.0, 50.0, -700.0);
        // Steam: the bubble track and, after it, the strip's own entry.
        let (u, n) = pack(&[torpedo(Some(strip))], cam, 0.0, true);
        assert_eq!(n, 2);
        assert_eq!(u.wakes[1][3], 2.0);
        assert_eq!(u.wakes[5][3], 3.0);
        let first = u.wakes[7][0] as usize;
        let count = u.wakes[6][3] as usize;
        let pts = &u.points[first..first + count];
        // Thin, white at the tail, gone by the strip time (about 100 m behind).
        assert!(pts.iter().all(|p| p[2] == 0.15));
        assert!((pts[0][3] - 1.0).abs() < 1e-6);
        assert!(pts.windows(2).all(|p| p[1][3] <= p[0][3]));
        assert_eq!(pts[count - 1][3], 0.0);
        let tail = Vec2::new(pts[0][0], pts[0][1]);
        let end = Vec2::new(pts[count - 1][0], pts[count - 1][1]);
        let reach = tail.distance(end);
        assert!((95.0..=125.0).contains(&reach), "{reach} m");
        assert!((strip_intensity(&strip, 2.5, 20.0) - 0.5f32.powf(1.3)).abs() < 1e-5);
        // A stopped (spent) torpedo lays none.
        assert_eq!(strip_intensity(&strip, 0.0, 0.0), 0.0);
        // Electric: the bubble track only.
        let (u, n) = pack(&[torpedo(None)], cam, 0.0, true);
        assert_eq!(n, 1);
        assert_eq!(u.wakes[1][3], 2.0);
    }

    #[test]
    fn the_bow_throws_spray_into_a_crest_only() {
        // A boat at flank (16 kn).
        let w = OwnedWake {
            beam: 6.2,
            length: 67.0,
            ..hull(8.5)
        };
        let fwd = heading_forward(w.heading);
        let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
        let bursts = |surface: &dyn Fn(f32, f32) -> f32| {
            let (mut ps, mut keys) = (Vec::new(), Vec::new());
            hull_wash(&w, 0, 100.0, 1.0, 1.0, surface, &mut ps, Some(&mut keys));
            keys.iter()
                .zip(&ps)
                .filter(|(k, _)| **k >> 32 == 6)
                .map(|(_, p)| *p)
                .collect::<Vec<Particle>>()
        };
        // A flat sea: none.
        assert!(bursts(&|_, _| 0.0).is_empty());
        // A 1 m crest at the stem, the hull's middle in the flat: a cloud of mist wider
        // than the hull, up to a few metres over the sea, near the stem.
        let crest = |x: f32, z: f32| {
            let d = Vec2::new(x, z).distance(bow);
            (1.0 - d / 15.0).max(0.0)
        };
        let ps = bursts(&crest);
        assert!(ps.len() > 20, "{}", ps.len());
        let top = ps.iter().map(|p| p.pos.y).fold(0.0f32, f32::max);
        assert!((1.5..=5.0).contains(&top), "{top}");
        let side = Vec2::new(-fwd.y, fwd.x);
        let spread = ps
            .iter()
            .map(|p| (Vec2::new(p.pos.x, p.pos.z) - bow).dot(side).abs())
            .fold(0.0f32, f32::max);
        assert!(spread > 0.5 * w.beam, "{spread}");
        assert!(ps.iter().all(|p| p.opacity <= 0.7));
    }
}
