//! Wakes on the sea: the CPU side (`documentation/rendering.md`, "Effects", "Wakes").
//!
//! Each wake becomes a small record for the ocean shader (`shaders/ocean.wgsl`,
//! `sample_wakes`): the bow position and heading for the analytic parts (Kelvin waves, bow
//! wave, side wash) and a polyline of stern positions with a half width and an intensity
//! per point for the foam trail. Positions are relative to the camera (the shader's
//! surface coordinates), so they stay exact far from the render origin.
//!
//! Trail model (our choice, tuned by eye against `notes/observed/environment.md` and
//! `exterior-rendering.md`: a white wash at the stern 2–3 beams wide fading into a long
//! narrow pale band): the turbulent wake widens slowly with distance behind the stern
//! (`∝ d^0.4`, between the `d^(1/5)` … `d^(1/2)` growth of far and near turbulent ship
//! wakes reported in the literature, e.g. Milgram, Peltzer and Griffin, "Turbulent ship
//! wakes", 1993) and its intensity decays exponentially with age.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use std::f32::consts::TAU;

use super::particles::{Particle, emitted, smoothstep};
use super::sprites::SpriteLayer;
use super::{OwnedWake, WakeKind, hash_triple, heading_forward, rand3};
use crate::sinking::{MAX_PATCHES, Patch};

/// Most wakes drawn at once (the nearest are kept).
pub(crate) const MAX_WAKES: usize = 32;
/// Trail points of all wakes together.
pub(crate) const MAX_WAKE_POINTS: usize = 512;
/// Trail points per wake (the stern and up to `MAX_TRAIL_POINTS` history points, plus an
/// interpolated end).
pub(crate) const MAX_POINTS_PER_WAKE: usize = 48;
/// Points of a synthesised straight trail.
const STRAIGHT_POINTS: usize = 12;
/// Standard gravity (m/s²).
const G: f32 = 9.81;
/// Kelvin wave height next to the hull per `U²/g` (low: the observed wakes show no wave
/// pattern in a moderate sea, `notes/observed/wake.md`).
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
/// through those three (`documentation/rendering.md`, "Wakes").
pub(crate) fn strip_time(length: f32) -> f32 {
    (30.0 * (length.max(1.0) / 67.0).powf(1.3)).clamp(15.0, 180.0)
}

/// Seconds a torpedo's bubble trail lasts: its oldest end has faded to nothing by then
/// ([`trail_intensity`]). *Open value*: observed only that the steam torpedo's trail is a
/// thin white line on the sea (`notes/observed/torpedo-camera.md`), not how long it stays;
/// chosen so the line is plain for about half a minute and gone within a minute and a
/// half (was 180 s with a 45 s decay: the old track stood for minutes in play).
pub const BUBBLE_LIFETIME: f32 = 90.0;
/// Decay time (s) of a bubble trail's brightness with age (*open value*, see
/// [`BUBBLE_LIFETIME`]).
pub const BUBBLE_DECAY: f32 = 25.0;

/// Lifetime (s) of a wake's trail: points older than this are dropped. A surface hull's
/// white strip lasts [`strip_time`]; a faint smoother band stays for four times that.
fn lifetime(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => 4.0 * strip_time(w.length),
        WakeKind::Submerged { .. } => 300.0,
        WakeKind::Bubbles { .. } => BUBBLE_LIFETIME,
    }
}

/// Opacity of a surface hull's foam at `speed` (m/s): none at rest, full from about 9 kn,
/// a little brighter still towards flank speed. The data's strips fade in linearly with
/// speed (`GlobalTransparency`, in a speed unit we do not know); the 4.6 m/s of full
/// opacity is fitted to the observed wakes at 5, 11 and 15 kn
/// (`notes/observed/wake.md`).
pub(crate) fn foam_opacity(speed: f32) -> f32 {
    let full = ((speed - 0.1) / 4.5).clamp(0.0, 1.0);
    full * (1.0 + 0.25 * ((speed - 4.6) / 3.0).clamp(0.0, 1.0))
}

/// Speed factor of the submerged and bubble trails: slow hulls leave little.
fn speed_factor(speed: f32) -> f32 {
    (speed / 7.0).clamp(0.0, 1.3)
}

/// Half width (m) of the trail at age `a` (s), `d` metres behind the stern. A surface
/// hull's strip starts about two and a half beams wide, as wide as the foam band round the
/// hull it continues (its band is about half a beam each side amidships, wider aft), and
/// spreads by another 1.2 beams (at most 11 m) over its life: the data's strip texture is
/// full width from about a third of its length; observed, the band of white water round
/// the hull runs on into a soft trail widening slowly to two or three beams, narrower
/// relative to the big ships (`notes/observed/wake.md`).
pub(crate) fn trail_half_width(w: &OwnedWake, a: f32, d: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a.max(0.0) / strip_time(w.length);
            0.5 * w.beam + w.beam.min(9.0) * (0.75 + 0.6 * (1.0 - (-f / 0.3).exp()))
        }
        WakeKind::Submerged { .. } => 0.5 * w.beam * (1.5 + 1.2 * (d / w.length).powf(0.4)),
        WakeKind::Bubbles { .. } => 0.4 + 0.12 * d.sqrt(),
    }
}

/// Trail intensity at age `a` (s) where the hull passed at `speed` (m/s): for a surface
/// hull about 0 … 1.3, white foam above about 0.1, fading over the strip time (faster
/// at first: observed, the trail breaks up within a few hull lengths), then a faint
/// smoother band; for submerged hulls and bubbles see the shader.
pub(crate) fn trail_intensity(w: &OwnedWake, a: f32, speed: f32) -> f32 {
    let a = a.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a / strip_time(w.length);
            foam_opacity(speed) * ((1.0 - f).max(0.0).powf(1.3) + 0.07 * (-f / 1.5).exp())
        }
        WakeKind::Submerged { depth } => {
            0.5 * speed_factor(speed) * (-depth.max(0.0) / 12.0).exp() * (-a / 90.0).exp()
        }
        WakeKind::Bubbles { visibility } => {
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
    let mut out = Vec::with_capacity(MAX_POINTS_PER_WAKE);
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
        if out.len() == MAX_POINTS_PER_WAKE {
            break;
        }
    }
    out
}

/// Packs the wakes for the shader, relative to `camera` (render frame). Wakes are taken
/// nearest first until [`MAX_WAKES`] or the point budget is used. `kelvin` switches the
/// wave pattern. Returns the uniforms and the number of wakes packed.
pub(crate) fn pack(wakes: &[OwnedWake], camera: Vec3, kelvin: bool) -> (WakeUniforms, u32) {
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
        let trail = stern_trail(w);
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
        for (k, &(p, age, d, speed)) in trail.iter().enumerate() {
            let rel = p - cam;
            let hw = trail_half_width(w, age, d);
            lo = lo.min(rel - Vec2::splat(2.0 * hw));
            hi = hi.max(rel + Vec2::splat(2.0 * hw));
            u.points[used + k] = [rel.x, rel.y, hw, trail_intensity(w, age, speed)];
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
/// (`documentation/rendering.md`, "Wakes", "Hull wash"): foam heaped against the sides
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
/// half a beam amidships at standard speed (`notes/observed/wake.md`), more aft.
fn band_margin(w: &OwnedWake, x: f32, strength: f32) -> f32 {
    let l = w.length;
    let along = (x / l).clamp(0.0, 1.0);
    let entry = 0.25 + 0.75 * smoothstep(0.0, 0.15 * l, x);
    w.beam.min(9.0) * (0.45 + 0.4 * along) * entry * (0.4 + 0.6 * strength.min(1.0))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::TrailPoint;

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
        // About two and a half beams wide at the stern, under four at the end of the strip.
        assert!((trail_half_width(&w, 0.0, 0.0) - 1.25 * w.beam).abs() < 1e-4);
        assert!(trail_half_width(&w, t, 0.0) < 1.9 * w.beam);
        // White at the stern of a fast hull, fading over the strip time, then faint.
        assert!(trail_intensity(&w, 0.0, w.speed) > 1.0);
        assert!(trail_intensity(&w, 0.5 * t, w.speed) < 0.6);
        assert!(trail_intensity(&w, 1.2 * t, w.speed) < 0.08);
        assert!(trail_intensity(&w, 1.2 * t, w.speed) > 0.0);
        // Slow: fainter.
        assert!(trail_intensity(&w, 0.0, 2.6) < 0.7 * trail_intensity(&w, 0.0, w.speed));
        let t = OwnedWake {
            kind: WakeKind::Bubbles { visibility: 1.0 },
            ..hull(20.0)
        };
        assert_eq!(trail_intensity(&t, 0.0, 20.0), 0.0, "bubbles still rising");
        assert!(trail_intensity(&t, 10.0, 20.0) > 0.5);
        let electric = OwnedWake {
            kind: WakeKind::Bubbles { visibility: 0.05 },
            ..t.clone()
        };
        assert!(trail_intensity(&electric, 10.0, 20.0) < 0.1);
    }

    #[test]
    fn bubble_trails_fade_from_their_old_end_and_end() {
        let t = OwnedWake {
            kind: WakeKind::Bubbles { visibility: 1.0 },
            ..hull(20.0)
        };
        let i = |a: f32| trail_intensity(&t, a, 20.0);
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
        let (u, n) = pack(std::slice::from_ref(&w), Vec3::ZERO, false);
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
        assert!(t.len() <= MAX_POINTS_PER_WAKE);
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
        let (u, n) = pack(&wakes, cam, true);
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
        let (_, none) = pack(&[], cam, true);
        assert_eq!(none, 0);
        let (off, _) = pack(&wakes[..1], cam, false);
        assert_eq!(off.wakes[2][0], 0.0, "no Kelvin amplitude when off");
    }
}
