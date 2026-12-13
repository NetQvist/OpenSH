//! Torpedo launches seen under water (`documentation/rendering/moving-parts.md`, "Torpedo launches"):
//! the puff of air at the tube mouth growing into a burst of bubbles, and the stream of
//! bubbles the torpedo leaves from its tail back to the mouth as it leaves the tube slanted
//! a little upward.
//!
//! Engine-neutral and stateless like [`crate::screws`]: the caller (the game) describes each
//! launch of the last seconds in plain values ([`crate::Renderer::set_launches`]); every
//! bubble is a closed-form function of the launch's age and seeded random numbers.
//!
//! Timeline (observed by an agent playing the original stock game, 2026-12-13,
//! `notes/observed/combat/torpedo-camera.md`, from a camera ahead of and below the bow looking
//! back): at 0 s a small bright white patch at the mouth, at 0.25 s a puff, at 0.5 s a burst
//! of bubbles spreading from it; at 0.75 s the torpedo's nose pushes out, slanted upward; at
//! 1.0–1.25 s the whole torpedo is out with a white stream from its tail back to the mouth;
//! by 1.5–2 s a long white trail stands from the mouth up and away, slowly thinning. The
//! sizes, speeds and times below are *our fit* to those pictures. The data names a particle
//! effect for the launch (`wpn_SubTorpedoSys.eject_effect`, the library's `torpedo_eject`
//! generator, `notes/formats/sim/README.md`); its parameters are not read yet.

use std::f32::consts::TAU;

use glam::Vec3;

use crate::effects::particles::{Particle, random_dir, scaled, smoothstep};
use crate::effects::rand3;
use crate::effects::sprites::SpriteLayer;
use crate::refill;

/// Seconds after the shot when the torpedo's nose reaches the mouth (observed: it shows
/// at 0.75 s).
pub const EJECT_DELAY: f32 = 0.65;
/// Seconds the torpedo takes from rest in the tube to its running speed (*our fit*: the
/// whole 7 m torpedo out by 1.0–1.25 s, past a camera a few metres off by 1.5 s, so it is
/// at speed almost as soon as it shows).
pub const EJECT_ACCEL: f32 = 0.3;
/// The torpedo leaves this much above the tube's axis (rad, 6°; *our fit*: "slanted
/// upward").
pub const LAUNCH_RISE: f32 = 0.105;
/// Seconds after the shot a launch is drawn at all (its bubbles have faded by then).
pub const LAUNCH_LIFE: f32 = 9.0;
/// Seconds after the shot the torpedo's tail stops feeding the launch's stream (the
/// torpedo is clear of the boat; its own track takes over).
const STREAM_END: f32 = 2.2;
/// Bubbles per second along the stream (*guess*).
const STREAM_RATE: f32 = 45.0;
/// Rise speed of the small bubbles (m/s, as the propeller wash's).
const RISE: f32 = 0.3;

/// Metres the torpedo's nose has gone beyond the tube mouth `age` seconds after the shot
/// at running speed `speed` (m/s): nothing until [`EJECT_DELAY`], then it gathers way over
/// [`EJECT_ACCEL`] seconds and runs on at `speed`. The game draws the torpedo along this
/// path while it leaves.
pub fn travel(age: f32, speed: f32) -> f32 {
    let t = (age - EJECT_DELAY).max(0.0);
    if t < EJECT_ACCEL {
        0.5 * speed * t * t / EJECT_ACCEL
    } else {
        speed * (t - 0.5 * EJECT_ACCEL)
    }
}

/// The way a torpedo leaves a tube whose axis is `axis` (unit, render frame): raised by
/// [`LAUNCH_RISE`] towards the vertical.
pub fn launch_direction(axis: Vec3) -> Vec3 {
    let flat = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::NEG_Z);
    let (s, c) = LAUNCH_RISE.sin_cos();
    (flat * c + Vec3::Y * s).normalize()
}

/// One torpedo launch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaunchVisual {
    /// The tube mouth now (render frame, metres).
    pub mouth: Vec3,
    /// The way the torpedo leaves (unit; [`launch_direction`] of the tube's axis).
    pub direction: Vec3,
    /// Seconds since the shot.
    pub age: f32,
    /// The boat's velocity (m/s): the bubbles stay where the water was.
    pub velocity: Vec3,
    /// The torpedo's running speed (m/s).
    pub speed: f32,
    /// The torpedo's length (m): the stream starts at its tail.
    pub length: f32,
    /// The sea level above (render frame y): bubbles burst there. `None`: no sea.
    pub surface: Option<f32>,
    /// Picks the random variation; keep it fixed for the launch.
    pub seed: u32,
}

/// The launches of one frame ([`crate::Renderer::set_launches`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchFrame<'a> {
    /// The launches of the last [`LAUNCH_LIFE`] seconds.
    pub launches: &'a [LaunchVisual],
}

/// The launches kept between frames.
#[derive(Debug, Clone, Default)]
pub(crate) struct LaunchState {
    pub launches: Vec<LaunchVisual>,
}

impl LaunchState {
    /// Replaces this copy with `frame` (`None`: no launches), dropping launches out of
    /// their life or with non-finite values; the buffer is reused.
    pub fn refill(&mut self, frame: Option<&LaunchFrame<'_>>) {
        let launches = frame.map_or(&[][..], |f| f.launches);
        refill::copy_filtered(&mut self.launches, launches, |l| {
            (0.0..LAUNCH_LIFE).contains(&l.age)
                && l.mouth.is_finite()
                && l.direction.is_finite()
                && l.velocity.is_finite()
                && l.speed.is_finite()
        });
    }

    pub fn is_empty(&self) -> bool {
        self.launches.is_empty()
    }
}

/// The particle groups of the launches (one group per launch).
pub(crate) fn particles(state: &LaunchState, density: f32) -> Vec<Vec<Particle>> {
    state
        .launches
        .iter()
        .map(|l| {
            let mut group = Vec::new();
            launch(l, density, &mut group);
            group
        })
        .filter(|g| !g.is_empty())
        .collect()
}

/// Where the water at `p` (render frame) was `a` seconds ago relative to the boat now:
/// the boat moved on, the bubble stayed.
fn left_behind(p: Vec3, velocity: Vec3, a: f32) -> Vec3 {
    p - velocity * a
}

/// Fades a bubble near the sea surface and keeps it below it.
fn at_surface(pos: &mut Vec3, size: f32, surface: Option<f32>) -> f32 {
    let Some(s) = surface else { return 1.0 };
    let top = s - 0.5 * size;
    let fade = 1.0 - smoothstep(top - 1.0, top, pos.y);
    pos.y = pos.y.min(top);
    fade
}

/// The particles of one launch.
fn launch(l: &LaunchVisual, density: f32, out: &mut Vec<Particle>) {
    let age = l.age;
    let seed = l.seed;
    let dir = l.direction;
    // The bright patch at the mouth: compressed air meeting the sea as the tube opens to
    // fire, a small white spot that swells into the puff.
    if age < 0.45 {
        let grow = 0.35 + 1.6 * smoothstep(0.0, 0.4, age);
        let mut p = Particle::new(l.mouth + dir * 0.2, 0.7 * grow, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.95);
        p.emissive = Vec3::splat(0.35) * (1.0 - smoothstep(0.1, 0.45, age));
        p.opacity = 0.95 * (1.0 - smoothstep(0.3, 0.45, age));
        p.forward = 0.4;
        p.extinction = 0.1;
        p.occlusion = 0.5;
        out.push(p);
    }
    // The puff and the burst: bubbles blown out of the mouth along the tube and to all
    // sides, slowing in the water, then rising and spreading as they fade.
    for j in 0..scaled(56, density) {
        let r = |k| rand3(seed ^ 0x7075_6666, j, k);
        let born = 0.06 + 0.5 * r(0) * r(0);
        let a = age - born;
        if a <= 0.0 {
            continue;
        }
        let side = random_dir(seed ^ 0x7075_6666, j, 1);
        let out_dir = (dir * (0.8 + 0.8 * r(3)) + side * (0.5 + 0.4 * r(4))).normalize_or(dir);
        let v0 = 1.2 + 2.0 * r(5);
        // Drag: the throw stops within about half a second.
        let tau = 0.35;
        let thrown = out_dir * v0 * tau * (1.0 - (-a / tau).exp());
        let rise = Vec3::Y * (RISE * (0.6 + 0.8 * r(6)) * a);
        let start = left_behind(l.mouth, l.velocity, a);
        let mut pos = start + thrown + rise + side * (0.12 * a);
        let size = (0.25 + 0.3 * r(7)) * (1.0 + 0.9 * smoothstep(0.0, 0.8, a) + 0.15 * a);
        let life = 3.5 + 2.5 * r(8);
        let fade = at_surface(&mut pos, size, l.surface);
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.92);
        p.opacity =
            0.75 * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4 * life, life, a)) * fade;
        p.forward = 0.4;
        p.extinction = 0.08;
        p.rotation = TAU * r(9);
        out.push(p);
    }
    // The stream: bubbles shed at the torpedo's tail as it leaves (at the mouth while the
    // tail is still in the tube), left where the water was, rising and thinning.
    let first = EJECT_DELAY;
    let last = age.min(STREAM_END);
    if last <= first {
        return;
    }
    let step = 1.0 / (STREAM_RATE * density.max(0.05));
    let count = (((last - first) / step).ceil() as u32).min(240);
    for k in 0..count {
        let emitted = first + k as f32 * step;
        let a = age - emitted;
        if a < 0.0 {
            continue;
        }
        let r = |n| rand3(seed ^ 0x7374_7265, k, n);
        let tail = (travel(emitted, l.speed) - l.length).max(0.0);
        let jitter = random_dir(seed ^ 0x7374_7265, k, 1) * (0.15 + 0.1 * a);
        let start = left_behind(l.mouth + dir * tail, l.velocity, a);
        let mut pos = start + jitter + Vec3::Y * (RISE * (0.7 + 0.6 * r(2)) * a);
        let size = (0.3 + 0.3 * r(3)) * (1.0 + 0.35 * a);
        let life = 5.0 + 2.0 * r(4);
        let fade = at_surface(&mut pos, size, l.surface);
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.9);
        p.opacity = 0.6 * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.3 * life, life, a)) * fade;
        p.forward = 0.4;
        p.extinction = 0.06;
        p.rotation = TAU * r(5);
        out.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch_at(age: f32) -> LaunchVisual {
        LaunchVisual {
            mouth: Vec3::new(0.5, -2.0, -30.0),
            direction: launch_direction(Vec3::NEG_Z),
            age,
            velocity: Vec3::ZERO,
            speed: 15.4,
            length: 7.0,
            surface: Some(0.0),
            seed: 7,
        }
    }

    fn group(age: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        launch(&launch_at(age), 1.0, &mut out);
        out
    }

    #[test]
    fn the_torpedo_waits_then_gathers_way() {
        assert_eq!(travel(0.0, 15.0), 0.0);
        assert_eq!(travel(EJECT_DELAY, 15.0), 0.0);
        let out = travel(EJECT_DELAY + EJECT_ACCEL, 15.0);
        assert!((out - 0.5 * 15.0 * EJECT_ACCEL).abs() < 1e-4);
        // Then the running speed, continuously.
        let later = travel(EJECT_DELAY + EJECT_ACCEL + 1.0, 15.0);
        assert!((later - out - 15.0).abs() < 1e-3);
        // Observed: the whole torpedo (7 m) out by about 1.25 s.
        let at = travel(1.25, 15.4);
        assert!((5.0..12.0).contains(&at), "{at}");
        // Slanted upward, still forward.
        let d = launch_direction(Vec3::NEG_Z);
        assert!(d.y > 0.05 && d.z < -0.99, "{d}");
    }

    #[test]
    fn a_patch_grows_into_a_burst_and_a_stream_follows() {
        let spread = |g: &[Particle]| {
            let m = launch_at(0.0).mouth;
            g.iter().map(|p| p.pos.distance(m)).fold(0.0, f32::max)
        };
        let g0 = group(0.02);
        assert!(
            !g0.is_empty() && g0.len() < 10,
            "a small patch: {}",
            g0.len()
        );
        let (g1, g2) = (group(0.25), group(0.5));
        assert!(g1.len() > g0.len() && g2.len() > g1.len());
        assert!(spread(&g2) > spread(&g1), "the burst spreads");
        // By 2 s a stream reaches well ahead of the mouth, rising.
        let g = group(2.0);
        let ahead = g
            .iter()
            .map(|p| launch_at(0.0).mouth.z - p.pos.z)
            .fold(0.0, f32::max);
        assert!(ahead > 8.0, "{ahead}");
        // Nothing above the sea; everything gone at the end.
        assert!(g.iter().all(|p| p.pos.y <= 0.0));
        assert!(group(LAUNCH_LIFE).iter().all(|p| p.opacity < 1e-3));
        // Deterministic.
        let (a, b) = (group(1.3), group(1.3));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(x, y)| x.pos == y.pos));
    }
}
