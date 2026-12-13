//! Torpedo launches (`documentation/game/rendering.md`, "Effects"; `documentation/rendering/moving-parts.md`,
//! "Torpedo launches"): what the renderer draws while a torpedo leaves its tube, and where
//! the torpedo is drawn meanwhile.
//!
//! [`record`] keeps each `TorpedoFired` event (the effects tracker calls it, so the window
//! and the headless run see the same launches). Each frame:
//! - [`visuals`]: per launch of the last [`LAUNCH_LIFE`] seconds the tube mouth of the
//!   shooter's model (`World::tube_mouth`, the tube door's middle) in the render frame, the
//!   way the torpedo leaves (the tube's axis raised by [`opensh_render::launch::LAUNCH_RISE`]),
//!   the boat's velocity and the torpedo's speed: the renderer's puff, burst and stream.
//! - [`adjust_poses`]: the simulation launches the torpedo at once from the bow's centre
//!   line at its running speed; for the first seconds the torpedo is drawn instead coming
//!   out of its tube mouth along the launch path ([`opensh_render::launch::travel`]),
//!   blended back onto the simulated track between [`BLEND_START`] and [`BLEND_END`]
//!   seconds. Only the picture moves: the simulation's track and hits are untouched.

use glam::{DVec3, Vec3};
use opensh_render::LaunchVisual;
use opensh_render::launch::{LAUNCH_LIFE, launch_direction, travel};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, UnitId};

use crate::interp::UnitPose;
use crate::world::{TORPEDO_HALF, World, pose_point, pose_rotation};

/// Seconds after the shot when the drawn torpedo starts to blend from the launch path onto
/// its simulated track, and when it is fully on it (*our choice*: it has passed the
/// observed camera ahead of the bow by 1.5 s; the torpedo camera follows from 2.25 s).
pub const BLEND_START: f64 = 1.5;
/// See [`BLEND_START`].
pub const BLEND_END: f64 = 2.5;

/// One torpedo fired.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Launch {
    /// The boat that fired.
    pub shooter: UnitId,
    /// The torpedo.
    pub torpedo: UnitId,
    /// The tube.
    pub tube: u8,
    /// Simulation time of the shot (s).
    pub time: f64,
}

/// Keeps the launches of `events` in `launches` and drops those older than
/// [`LAUNCH_LIFE`] seconds.
pub fn record(launches: &mut Vec<Launch>, events: &[SimEvent]) {
    for e in events {
        if let SimEventKind::TorpedoFired {
            shooter,
            torpedo,
            tube,
        } = e.kind
        {
            launches.push(Launch {
                shooter,
                torpedo,
                tube,
                time: e.tick.seconds(),
            });
        }
    }
    if let Some(now) = events.last().map(|e| e.tick.seconds()) {
        launches.retain(|l| now - l.time < f64::from(LAUNCH_LIFE));
    }
}

/// A launch's tube in the mission frame: mouth and launch direction, the boat's velocity.
struct Tube {
    mouth: DVec3,
    direction: Vec3,
    velocity: Vec3,
}

/// The shooter's tube of `l` at its pose now, if its model has the tube's door.
fn tube_of(l: &Launch, units: &[UnitView], poses: &[UnitPose], world: &World) -> Option<Tube> {
    let boat = units.get(l.shooter.index()).filter(|u| u.id == l.shooter)?;
    let pose = poses.iter().find(|p| p.id == l.shooter)?;
    let (mouth, axis) = world.tube_mouth(boat, usize::from(l.tube))?;
    let rot = pose_rotation(pose.heading, pose.pitch, pose.roll);
    let (s, c) = pose.heading.sin_cos();
    Some(Tube {
        mouth: pose_point(pose, mouth),
        direction: launch_direction(rot * axis),
        velocity: (DVec3::new(s, 0.0, -c) * boat.speed).as_vec3(),
    })
}

/// The torpedo's running speed (m/s; its unit's, else a 30-knot torpedo).
fn torpedo_speed(l: &Launch, units: &[UnitView]) -> f32 {
    units
        .get(l.torpedo.index())
        .filter(|u| u.id == l.torpedo && u.speed > 0.0)
        .map_or(15.4, |u| u.speed as f32)
}

/// The renderer's launches at simulation time `time` (render frame about `origin`).
pub fn visuals(
    launches: &[Launch],
    time: f64,
    units: &[UnitView],
    poses: &[UnitPose],
    origin: DVec3,
    world: &World,
) -> Vec<LaunchVisual> {
    launches
        .iter()
        .filter_map(|l| {
            let age = (time - l.time) as f32;
            if !(0.0..LAUNCH_LIFE).contains(&age) {
                return None;
            }
            let tube = tube_of(l, units, poses, world)?;
            Some(LaunchVisual {
                mouth: (tube.mouth - origin).as_vec3(),
                direction: tube.direction,
                age,
                velocity: tube.velocity,
                speed: torpedo_speed(l, units),
                length: 2.0 * TORPEDO_HALF.z,
                surface: Some(-origin.y as f32),
                seed: l.torpedo.0.wrapping_mul(0x9E37_79B9) ^ u32::from(l.tube),
            })
        })
        .collect()
}

/// Draws each torpedo of the last [`BLEND_END`] seconds coming out of its tube (see the
/// module notes): its pose follows the launch path, then blends onto the simulated one.
pub fn adjust_poses(
    launches: &[Launch],
    time: f64,
    units: &[UnitView],
    poses: &mut [UnitPose],
    world: &World,
) {
    for l in launches {
        let age = time - l.time;
        if !(0.0..BLEND_END).contains(&age) {
            continue;
        }
        let Some(tube) = tube_of(l, units, poses, world) else {
            continue;
        };
        let speed = torpedo_speed(l, units);
        let Some(pose) = poses.iter_mut().find(|p| p.id == l.torpedo) else {
            continue;
        };
        // The torpedo's middle half its length behind its nose on the launch path.
        let nose = f64::from(travel(age as f32, speed));
        let along = nose - f64::from(TORPEDO_HALF.z);
        let drawn = tube.mouth + tube.direction.as_dvec3() * along;
        let d = tube.direction;
        let heading = f64::from(d.x).atan2(-f64::from(d.z));
        let pitch = f64::from(d.y.clamp(-1.0, 1.0).asin());
        let w = smooth((age - BLEND_START) / (BLEND_END - BLEND_START));
        pose.position = drawn.lerp(pose.position, w);
        pose.heading = heading + wrap(pose.heading - heading) * w;
        pose.pitch = pitch + (pose.pitch - pitch) * w;
    }
}

/// Smoothstep on 0..1.
fn smooth(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// An angle wrapped into −π..π.
fn wrap(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    #[test]
    fn launches_are_kept_for_their_life() {
        let fired = |tick: u64, torpedo: u32| SimEvent {
            tick: Tick(tick),
            kind: SimEventKind::TorpedoFired {
                shooter: UnitId(0),
                torpedo: UnitId(torpedo),
                tube: 1,
            },
        };
        let mut l = Vec::new();
        record(&mut l, &[fired(10, 5)]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].tube, 1);
        assert_eq!(l[0].time, Tick(10).seconds());
        // Much later: the old one is dropped, the new one kept.
        let later =
            10 + (f64::from(LAUNCH_LIFE + 1.0) * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64;
        record(&mut l, &[fired(later, 6)]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].torpedo, UnitId(6));
        assert!((wrap(3.5 * std::f64::consts::PI) + 0.5 * std::f64::consts::PI).abs() < 1e-9);
        assert!((smooth(0.5) - 0.5).abs() < 1e-12);
    }
}
