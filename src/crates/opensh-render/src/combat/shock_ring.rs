//! The shock ring of a burst at or near the sea surface (`documentation/rendering/gunfire.md`,
//! "Shock ring"): a pale ring flat on the sea, racing out from the burst and gone within
//! about a second. No set's data has one for the bombs or charges (their links' flat
//! sprites are white patches, not rings), so every value here is *ours*.

use super::*;
use crate::effects::data_effect::{FLAT_LIFT, FLAT_SOFT};

/// Seconds a ring is drawn.
pub const RING_LIFE: f32 = 1.2;
/// Radius the ring tends to at scale 1 (m): a torpedo warhead's charge at the surface.
pub const RING_REACH: f32 = 40.0;
/// Time constant of the ring's spread (s): most of its reach within the first half second.
const RING_RISE: f32 = 0.3;
/// The ring's width: a share of its radius plus a floor (m).
const RING_WIDTH: (f32, f32) = (0.12, 0.8);
/// Opacity at its start, and the pale white of churned water it is lit with.
const RING_OPACITY: f32 = 0.55;
const RING_WHITE: f32 = 0.8;
/// Flat pieces round the ring (before the density setting; at least [`RING_MIN_PIECES`]).
pub const RING_PIECES: u32 = 32;
const RING_MIN_PIECES: u32 = 12;
/// How far the pieces overlap along the ring (1: end to end), so it reads as one band.
const RING_OVERLAP: f32 = 2.6;
/// Smallest splash (projectile size, m) that throws a ring in the combat frame: bombs and
/// depth charges (0.3–0.45 m), and the heaviest shells (280 mm and up).
pub const RING_MIN_SIZE: f32 = 0.25;

/// The ring at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingShape {
    /// Radius to the middle of the band (m).
    pub radius: f32,
    /// Width of the band (m).
    pub width: f32,
    /// Opacity of the band (0 … 1).
    pub opacity: f32,
}

/// The ring `age` s after a burst of `scale` (1: [`RING_REACH`]); `None` before the burst,
/// once it is gone, or for a scale of nothing.
pub fn ring_shape(age: f32, scale: f32) -> Option<RingShape> {
    // A NaN age fails the range test.
    if !((0.0..RING_LIFE).contains(&age) && scale.is_finite() && scale > 0.0) {
        return None;
    }
    let radius = RING_REACH * scale * (1.0 - (-age / RING_RISE).exp());
    let width = RING_WIDTH.0 * radius + RING_WIDTH.1 * scale;
    let fade = 1.0 - age / RING_LIFE;
    let opacity = RING_OPACITY * smoothstep(0.0, 0.04, age) * fade * fade;
    Some(RingShape {
        radius,
        width,
        opacity,
    })
}

/// Ring scale of a splash of projectile `size` (m) in the combat frame: a 0.3 m bomb as the
/// effects' bomb (a quarter of a torpedo warhead, cube root 0.63).
pub(super) fn ring_scale(size: f32) -> f32 {
    (2.1 * size).clamp(0.3, 1.0)
}

/// The ring's flat pieces `age` s after a burst of `scale` at `centre` (on the sea).
pub(crate) fn shock_ring(
    centre: Vec3,
    (age, scale): (f32, f32),
    seed: u32,
    density: f32,
    out: &mut Vec<Particle>,
) {
    let Some(s) = ring_shape(age, scale) else {
        return;
    };
    if s.opacity <= 1e-3 || s.radius <= 0.0 {
        return;
    }
    let n = scaled(RING_PIECES, density).max(RING_MIN_PIECES);
    let turn = std::f32::consts::TAU * rand3(seed ^ 0x7269_6e67, 0, 0);
    let half = RING_OVERLAP * std::f32::consts::PI * s.radius / n as f32;
    for k in 0..n {
        let r = |j| rand3(seed ^ 0x7269_6e67, k + 1, j);
        let th = turn + std::f32::consts::TAU * k as f32 / n as f32;
        let radial = Vec3::new(th.cos(), 0.0, th.sin());
        let tangent = Vec3::new(-th.sin(), 0.0, th.cos());
        // A little ragged: the sea does not answer evenly all round.
        let rad = s.radius * (1.0 + 0.05 * (r(0) - 0.5));
        let mut p = Particle::new(
            centre + radial * rad + Vec3::Y * FLAT_LIFT,
            FLAT_SOFT,
            SpriteLayer::Puff,
        );
        p.streak = tangent * half;
        p.sheet = radial * (0.5 * s.width);
        p.albedo = Vec3::splat(RING_WHITE);
        p.opacity = s.opacity * (0.85 + 0.3 * r(1));
        p.forward = 0.3;
        p.extinction = 0.1;
        out.push(p);
    }
}
