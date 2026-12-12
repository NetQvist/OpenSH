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

use super::{OwnedWake, WakeKind, heading_forward};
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

/// Lifetime (s) of a wake's trail: points older than this are dropped.
fn lifetime(kind: WakeKind) -> f32 {
    match kind {
        WakeKind::Hull => 600.0,
        WakeKind::Submerged { .. } => 300.0,
        WakeKind::Bubbles { .. } => 180.0,
    }
}

/// Speed factor of foam and wash: slow hulls leave little.
fn speed_factor(speed: f32) -> f32 {
    (speed / 7.0).clamp(0.0, 1.3)
}

/// Half width (m) of the trail `d` metres behind the stern.
pub(crate) fn trail_half_width(w: &OwnedWake, d: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => 0.5 * w.beam * (1.1 + 1.6 * (d / w.length).powf(0.4)),
        WakeKind::Submerged { .. } => 0.5 * w.beam * (1.5 + 1.2 * (d / w.length).powf(0.4)),
        WakeKind::Bubbles { .. } => 0.4 + 0.12 * d.sqrt(),
    }
}

/// Trail intensity at age `a` (s) and `d` metres behind the stern: above about 1 the
/// water is white foam, below it pale aerated water, then only a smoother (slick) band.
pub(crate) fn trail_intensity(w: &OwnedWake, a: f32, d: f32) -> f32 {
    let a = a.max(0.0);
    let s = speed_factor(w.speed);
    match w.kind {
        // A long-lived pale band plus the white propeller wash of the first lengths.
        WakeKind::Hull => s * (0.55 * (-a / 240.0).exp() + 1.5 * (-d / (0.8 * w.length)).exp()),
        WakeKind::Submerged { depth } => {
            0.5 * s * (-depth.max(0.0) / 12.0).exp() * (-a / 90.0).exp()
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
    let base = (0.09 * u2 / G * (w.beam / 8.0).sqrt()).min(1.5);
    let amp = match w.kind {
        WakeKind::Hull => base,
        // Waves of wavenumber k decay as e^(−k z) with depth; the transverse waves have
        // k0 = g / U², the shortest in the pattern decay faster still.
        WakeKind::Submerged { depth } => base * (-(G / u2) * depth.max(0.0)).exp(),
        WakeKind::Bubbles { .. } => 0.0,
    };
    (amp, (15.0 * w.length).min(800.0))
}

/// Bow-wave foam strength (0 … 1): a white bow wash from about 3 kn up.
fn bow_strength(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => {
            let t = ((w.speed - 1.5) / 5.5).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        _ => 0.0,
    }
}

/// Trail of stern positions with their age and distance behind the stern, newest first.
fn stern_trail(w: &OwnedWake) -> Vec<(Vec2, f32, f32)> {
    let forward = heading_forward(w.heading);
    let half = 0.5 * w.length;
    let stern = Vec2::new(w.position.x, w.position.z) - forward * half;
    let max_age = lifetime(w.kind);
    let mut out = Vec::with_capacity(MAX_POINTS_PER_WAKE);
    out.push((stern, 0.0, 0.0));
    if w.trail.is_empty() {
        let len = w.speed * max_age;
        if len < 0.5 {
            return out;
        }
        for k in 1..=STRAIGHT_POINTS {
            let f = k as f32 / STRAIGHT_POINTS as f32;
            let d = len * f * f;
            out.push((stern - forward * d, max_age * f * f, d));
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
        if p.age >= max_age {
            // Interpolated end at the lifetime.
            let t = ((max_age - prev.1) / (p.age - prev.1).max(1e-6)).clamp(0.0, 1.0);
            out.push((prev.0.lerp(s, t), max_age, prev.2 + (d - prev.2) * t));
            break;
        }
        out.push((s, p.age, d));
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
        for (k, &(p, age, d)) in trail.iter().enumerate() {
            let rel = p - cam;
            let hw = trail_half_width(w, d);
            lo = lo.min(rel - Vec2::splat(2.0 * hw));
            hi = hi.max(rel + Vec2::splat(2.0 * hw));
            u.points[used + k] = [rel.x, rel.y, hw, trail_intensity(w, age, d)];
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
        assert!(trail_half_width(&w, 0.0) < trail_half_width(&w, 500.0));
        assert!(trail_intensity(&w, 0.0, 0.0) > 2.0 * trail_intensity(&w, 200.0, 1600.0));
        // The white wash ends within a few lengths; the pale band lasts.
        assert!(trail_intensity(&w, 30.0, 4.0 * w.length) < 0.8);
        assert!(trail_intensity(&w, 200.0, 1600.0) > 0.2);
        // White foam at the stern of a fast hull.
        assert!(trail_intensity(&w, 0.0, 0.0) > 1.0);
        let t = OwnedWake {
            kind: WakeKind::Bubbles { visibility: 1.0 },
            ..hull(20.0)
        };
        assert_eq!(trail_intensity(&t, 0.0, 0.0), 0.0, "bubbles still rising");
        assert!(trail_intensity(&t, 10.0, 200.0) > 0.5);
        let electric = OwnedWake {
            kind: WakeKind::Bubbles { visibility: 0.05 },
            ..t.clone()
        };
        assert!(trail_intensity(&electric, 10.0, 200.0) < 0.1);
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
        assert!((t.last().unwrap().1 - 600.0).abs() < 1e-3);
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
        assert!(t.iter().all(|p| p.1 <= 600.0));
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
