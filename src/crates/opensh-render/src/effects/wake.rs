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

/// Lifetime (s) of a wake's trail: points older than this are dropped. A surface hull's
/// white strip lasts [`strip_time`]; a faint smoother band stays for four times that.
fn lifetime(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => 4.0 * strip_time(w.length),
        WakeKind::Submerged { .. } => 300.0,
        WakeKind::Bubbles { .. } => 180.0,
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
/// hull's strip starts about three beams wide, as wide as the foam band round the hull it
/// continues (at most a beam plus 20 m), and spreads by another 1.2 beams (at most 11 m)
/// over its life: the data's strip texture is full width from about a third of its
/// length; observed, the band of white water round the hull runs on into a broad soft
/// trail at about its width, narrower relative to the big ships.
pub(crate) fn trail_half_width(w: &OwnedWake, a: f32, d: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a.max(0.0) / strip_time(w.length);
            0.5 * w.beam + w.beam.min(9.0) * (1.1 + 0.6 * (1.0 - (-f / 0.3).exp()))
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
            1.2 * visibility.clamp(0.0, 1.0) * rise * rise * (3.0 - 2.0 * rise) * (-a / 45.0).exp()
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
    if w.trail.is_empty() {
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
    let mut prev_centre = Vec2::new(w.position.x, w.position.z);
    let mut prev = (stern, 0.0f32, 0.0f32);
    for p in &w.trail {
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

/// Hulls whose wash is drawn as particles (the nearest).
const MAX_WASH_HULLS: usize = 8;
/// No wash particles beyond this distance from the camera (m): the sea foam carries it.
const WASH_RANGE: f32 = 2500.0;

/// White water thrown up along a surface hull as particle groups, one per hull
/// (`documentation/rendering.md`, "Wakes", "Hull wash"): foam heaped against the sides
/// from the stem aft, rising with speed to about `1.2 U²/2g` (the stagnation height of
/// the flow, a little more for the spray; 0.4 m at 5 kn, 2.0 m at 11 kn, 3.6 m at
/// 15 kn, at most half the beam), so a low casing goes awash at
/// speed and a high freeboard does not, and a small spray at the stem. The puffs move aft
/// with the water past the hull and sit on the sea surface (`surface(x, z)`, render
/// frame). Stateless: puffs are numbered by emission slot like the other particles.
pub(crate) fn wash(
    wakes: &[OwnedWake],
    time: f64,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec<Particle>> {
    let mut near: Vec<(usize, &OwnedWake)> = wakes
        .iter()
        .enumerate()
        .filter(|(_, w)| matches!(w.kind, WakeKind::Hull) && w.speed > 1.0)
        .filter(|(_, w)| {
            Vec2::new(w.position.x - camera.x, w.position.z - camera.z).length()
                < WASH_RANGE + w.length
        })
        .collect();
    near.sort_by(|a, b| {
        a.1.position
            .distance_squared(camera)
            .total_cmp(&b.1.position.distance_squared(camera))
            .then(a.0.cmp(&b.0))
    });
    near.truncate(MAX_WASH_HULLS);
    near.into_iter()
        .map(|(i, w)| {
            let mut group = Vec::new();
            hull_wash(w, i as u32, time, density, surface, &mut group);
            group
        })
        .filter(|g| !g.is_empty())
        .collect()
}

/// Waterline half breadth `x` metres behind the stem (as the ocean shader's side wash).
fn half_breadth(w: &OwnedWake, x: f32) -> f32 {
    let l = w.length;
    0.5 * w.beam
        * (x.max(0.0) / (0.15 * l)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * l, l, x))
}

fn hull_wash(
    w: &OwnedWake,
    index: u32,
    time: f64,
    density: f32,
    surface: &dyn Fn(f32, f32) -> f32,
    out: &mut Vec<Particle>,
) {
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
    // Foam heaped against the sides: per side a sheet of white water (billboards
    // stretched along the hull) and two lanes of lower, looser puffs spread over the foam
    // band outboard of it (denser near the hull).
    let spacing = (0.2 * w.beam).max(1.2);
    let life = 1.6 * l / v;
    let interval = spacing / v / density.max(0.1);
    let count = ((life / interval).ceil() as u32 + 1).min(400);
    for lane in 0..6u32 {
        let sign = if lane % 2 == 0 { 1.0 } else { -1.0 };
        let outer = lane >= 2;
        // Lanes start at different phases so the puffs do not line up across the hull.
        let phase = f64::from(lane) * (1.0 / 6.0) * f64::from(interval);
        for (k, a) in emitted(time + phase, interval, life, count) {
            let r = |j| rand3(seed ^ lane.wrapping_mul(0x9e37_79b9), k, j);
            let x = v * a - 0.02 * l + spacing * (r(0) - 0.5);
            let along = (x / l).clamp(0.0, 1.0);
            // Highest at the stem, low amidships, a little up again at the stern quarter.
            let profile = (1.0 - smoothstep(0.0, 0.25 * l, x)) * 0.3
                + 0.7
                + 0.2 * smoothstep(0.6 * l, 0.95 * l, x);
            let entry = 0.25 + 0.75 * smoothstep(0.0, 0.15 * l, x);
            let margin = w.beam.min(9.0) * (0.8 + 0.8 * along) * entry * (0.4 + 0.6 * strength);
            let fade = smoothstep(0.0, 0.25, a) * (1.0 - smoothstep(1.0 * l, 1.6 * l, x));
            let breadth = half_breadth(w, x);
            if outer {
                // Spread over the foam band beside the hull, denser and higher near it.
                let out_share = r(1) * r(1);
                let off = breadth + 0.2 + margin * (0.05 + 0.9 * out_share);
                let rise = 0.3 * height * profile * (0.4 + 0.6 * r(2)) * (1.0 - 0.6 * out_share);
                let xz = at(x, sign * off);
                // Flat: a low sheet stretched along the hull, not a billowing puff.
                let size = (0.5 + 0.5 * height * profile).min(0.35 * w.beam) * (0.7 + 0.6 * r(3));
                // Above the water by a third of its height at least (soft particles fade
                // where they meet the sea).
                let lift = (0.4 * rise).max(0.3 * size);
                let pos = Vec3::new(xz.x, surface(xz.x, xz.y) + lift, xz.y);
                let mut p = Particle::new(pos, size, SpriteLayer::Puff);
                let dir = -fwd * (0.8 + 0.8 * r(5)) * spacing.max(0.4 * margin);
                p.streak = Vec3::new(dir.x, 0.0, dir.y);
                p.albedo = Vec3::splat(0.9);
                p.opacity = 0.65 * strength * fade * (1.0 - 0.6 * out_share);
                p.forward = 0.5;
                p.extinction = 0.1;
                p.rotation = TAU * r(4);
                out.push(p);
            } else {
                let off = breadth + 0.15 + 0.25 * margin * r(1);
                let rise = height * profile * (0.5 + 0.5 * r(2));
                let xz = at(x, sign * off);
                // A sheet: as tall as the water climbs, three to four spacings long.
                let size = (1.3 * rise).max(0.5);
                let pos = Vec3::new(
                    xz.x,
                    surface(xz.x, xz.y) + (0.45 * rise).max(0.3 * size),
                    xz.y,
                );
                let mut p = Particle::new(pos, size, SpriteLayer::Spray);
                let dir = -fwd * (1.6 + 0.6 * r(3)) * spacing;
                p.streak = Vec3::new(dir.x, 0.0, dir.y);
                p.albedo = Vec3::splat(0.85);
                p.opacity = 0.8 * strength * fade;
                p.forward = 0.5;
                p.extinction = 0.1;
                out.push(p);
            }
        }
    }
    // Spray at the stem: drops thrown up and out, left behind as the hull runs on.
    let (interval, life) = (0.06 / density.max(0.1), 1.0);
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
        let x = v * a + 0.03 * l * r(2);
        let off = half_breadth(w, x) + 0.3 + (0.5 + 1.5 * r(3)) * a * up;
        let xz = at(x, sign * off);
        let mut p = Particle::new(
            Vec3::new(xz.x, surface(xz.x, xz.y) + y.max(0.0), xz.y),
            (0.4 + 0.3 * height) * (0.7 + 0.6 * r(4)) * (1.0 + a),
            SpriteLayer::Spray,
        );
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.35 * strength * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4, 1.0, a));
        p.forward = 0.6;
        p.extinction = 0.1;
        p.rotation = TAU * r(5);
        out.push(p);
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
        // About two beams wide at the stern, about three at the end of the strip.
        assert!((trail_half_width(&w, 0.0, 0.0) - 1.6 * w.beam).abs() < 1e-4);
        assert!(trail_half_width(&w, t, 0.0) < 2.3 * w.beam);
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
