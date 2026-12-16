//! Torpedo launches (`documentation/game/rendering.md`, "Effects"; `documentation/rendering/moving-parts.md`,
//! "Torpedo launches"): what the renderer draws while a torpedo leaves its tube, and where
//! the torpedo is drawn meanwhile.
//!
//! [`record`] keeps each `TorpedoFired` event (the effects tracker calls it, so the window
//! and the headless run see the same launches). Each frame:
//! - [`visuals`]: per launch of the last [`LAUNCH_LIFE`] seconds the tube mouth of the
//!   shooter's model (`World::tube_mouth`, the tube door's middle) in the render frame, the
//!   way the torpedo leaves (the tube's axis raised by [`opensh_render::launch::LAUNCH_RISE`]),
//!   the boat's velocity, the torpedo's speed and the shooter's data eject effect: the
//!   renderer's eject cloud. And per running torpedo (the nearest [`MAX_TRAILS`] within
//!   [`TRAIL_RANGE`]) with a data trail generator, its screws' recent path: the renderer's
//!   bubble trail.
//! - [`adjust_poses`]: the simulation launches the torpedo at once from the bow's centre
//!   line at its running speed; for the first seconds the torpedo is drawn instead coming
//!   out of its tube mouth along the launch path ([`opensh_render::launch::travel`]),
//!   blended back onto the simulated track between [`BLEND_START`] and [`BLEND_END`]
//!   seconds. Only the picture moves: the simulation's track and hits are untouched.

use glam::{DVec3, Vec3};
use opensh_render::DataEffectId;
use opensh_render::launch::{
    LAUNCH_LIFE, LaunchFrame, LaunchVisual, MAX_TRAILS, TrackPoint, TrailVisual, launch_direction,
    travel,
};
use opensh_sim::UnitKind;
use opensh_sim::snapshot::UnitView;

use crate::effects::EffectsTracker;

use crate::world::{TORPEDO_HALF, World};
use opensh_sim::pose::UnitPose;
use opensh_sim::pose::{pose_point, pose_rotation};

/// Seconds after the shot when the drawn torpedo starts to blend from the launch path onto
/// its simulated track, and when it is fully on it (*our choice*: it has passed the
/// observed camera ahead of the bow by 1.5 s; the torpedo camera follows from 2.25 s).
pub const BLEND_START: f64 = 1.5;
/// See [`BLEND_START`].
pub const BLEND_END: f64 = 2.5;

pub use opensh_present::launch::{Launch, record};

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

/// What the renderer draws of the launches and running torpedoes this frame
/// ([`visuals`]); [`LaunchBuffers::frame`] lends it as the renderer's frame.
#[derive(Debug, Clone, Default)]
pub struct LaunchBuffers {
    pub launches: Vec<LaunchVisual>,
    pub trails: Vec<TrailVisual>,
    pub track: Vec<TrackPoint>,
}

impl LaunchBuffers {
    /// The renderer's frame of these buffers.
    pub fn frame(&self) -> LaunchFrame<'_> {
        LaunchFrame {
            launches: &self.launches,
            trails: &self.trails,
            track: &self.track,
        }
    }
}

/// Running torpedoes farther than this from the render origin leave no drawn trail (m;
/// *our bound*: the bubbles are a few decimetres wide and under water).
pub const TRAIL_RANGE: f64 = 600.0;
/// Seconds of path kept behind a torpedo's screws for its trail (*our bound*: the data's
/// longest trail bubble lives 4.5 s, the packs' steam torpedoes').
const TRAIL_SPAN: f64 = 6.0;
/// Seconds between two path points of a trail (*our choice*).
const TRAIL_STEP: f64 = 0.1;

/// The renderer's launches and torpedo trails at simulation time `time` (render frame
/// about `origin`), with the data's bubbles kept by `effects`.
pub fn visuals(
    effects: &EffectsTracker,
    time: f64,
    units: &[UnitView],
    poses: &[UnitPose],
    origin: DVec3,
    world: &World,
) -> LaunchBuffers {
    let bubbles = effects.torpedo_bubbles();
    let launches = effects.launches();
    let surface = Some(-origin.y as f32);
    let mut out = LaunchBuffers::default();
    for l in launches {
        let age = (time - l.time) as f32;
        if !(0.0..LAUNCH_LIFE).contains(&age) {
            continue;
        }
        let Some(tube) = tube_of(l, units, poses, world) else {
            continue;
        };
        let eject = units
            .get(l.shooter.index())
            .filter(|u| u.id == l.shooter)
            .and_then(|u| bubbles.eject_of(&u.model));
        out.launches.push(LaunchVisual {
            mouth: (tube.mouth - origin).as_vec3(),
            direction: tube.direction,
            age,
            velocity: tube.velocity,
            speed: torpedo_speed(l, units),
            length: 2.0 * TORPEDO_HALF.z,
            surface,
            seed: l.torpedo.0.wrapping_mul(0x9E37_79B9) ^ u32::from(l.tube),
            eject,
        });
    }
    // The running torpedoes nearest the origin with a trail generator.
    let mut running: Vec<(f64, &UnitView, &UnitPose, DataEffectId)> = poses
        .iter()
        .filter_map(|pose| {
            let u = units.get(pose.id.index()).filter(|u| {
                u.id == pose.id && u.kind == UnitKind::Torpedo && u.alive && !u.removed
            })?;
            let d = (pose.position - origin).length();
            let effect = bubbles.trail_of(&u.class)?;
            (d <= TRAIL_RANGE).then_some((d, u, pose, effect))
        })
        .collect();
    running.sort_by(|a, b| a.0.total_cmp(&b.0));
    running.truncate(MAX_TRAILS);
    for (_, u, pose, effect) in running {
        let launch = launches.iter().find(|l| l.torpedo == u.id);
        let tube = launch.and_then(|l| tube_of(l, units, poses, world).map(|t| (l, t)));
        let samples: Vec<(f64, DVec3, f64)> = std::iter::once((time, u.position, u.heading))
            .chain(effects.track(u.id).filter(|s| s.0 < time))
            .collect();
        // Emitting since the screws left the tube, else since the torpedo was first seen.
        let start = match launch {
            Some(l) => l.time + f64::from(screws_out(torpedo_speed(l, units))),
            None => samples.last().map_or(time, |s| s.0),
        };
        if start >= time {
            continue;
        }
        let first = out.track.len() as u32;
        // Now: the drawn torpedo's screws.
        let tail_now = pose_point(pose, Vec3::new(0.0, 0.0, TORPEDO_HALF.z));
        out.track.push(TrackPoint {
            ago: 0.0,
            position: (tail_now - origin).as_vec3(),
        });
        let mut ago = TRAIL_STEP;
        while ago <= TRAIL_SPAN && time - ago >= start {
            let at = time - ago;
            let Some(mut tail) = sim_tail(&samples, at) else {
                break;
            };
            // While leaving the tube the torpedo is drawn along the launch path.
            if let Some((l, tube)) = &tube {
                let since = at - l.time;
                if since < BLEND_END {
                    let mouth = tube.mouth - (tube.velocity * (time - at) as f32).as_dvec3();
                    let along = f64::from(travel(since as f32, torpedo_speed(l, units)))
                        - 2.0 * f64::from(TORPEDO_HALF.z);
                    let drawn = mouth + tube.direction.as_dvec3() * along;
                    tail = drawn.lerp(
                        tail,
                        smooth((since - BLEND_START) / (BLEND_END - BLEND_START)),
                    );
                }
            }
            out.track.push(TrackPoint {
                ago: ago as f32,
                position: (tail - origin).as_vec3(),
            });
            ago += TRAIL_STEP;
        }
        out.trails.push(TrailVisual {
            effect,
            now: time,
            start,
            first,
            count: out.track.len() as u32 - first,
            surface,
            seed: u.id.0.wrapping_mul(0x85EB_CA6B) ^ 0x7472_6169,
        });
    }
    out
}

/// Seconds after the shot when a torpedo running at `speed` has its screws out of the tube
/// (its nose a torpedo length beyond the mouth on [`travel`]'s path).
fn screws_out(speed: f32) -> f32 {
    let length = 2.0 * TORPEDO_HALF.z;
    let mut t = opensh_render::launch::EJECT_DELAY;
    while travel(t, speed) < length && t < LAUNCH_LIFE {
        t += 0.01;
    }
    t
}

/// The simulated torpedo's screws at simulation time `at` (mission frame), between the
/// samples of its track (newest first: time, reference point, heading); `None` before the
/// oldest.
fn sim_tail(samples: &[(f64, DVec3, f64)], at: f64) -> Option<DVec3> {
    let back = |p: DVec3, h: f64| {
        let (s, c) = h.sin_cos();
        p - DVec3::new(s, 0.0, -c) * f64::from(TORPEDO_HALF.z)
    };
    let first = samples.first()?;
    if at >= first.0 {
        return Some(back(first.1, first.2));
    }
    samples.windows(2).find_map(|w| {
        let (n, o) = (w[0], w[1]);
        (at >= o.0 && at <= n.0).then(|| {
            let s = (at - o.0) / (n.0 - o.0).max(1e-6);
            back(o.1.lerp(n.1, s), o.2 + wrap(n.2 - o.2) * s)
        })
    })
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

// An angle wrapped into −π..π.
use opensh_core::angle::wrap_pi_shifted as wrap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_paths_wrap_and_blend_smoothly() {
        assert!((wrap(3.5 * std::f64::consts::PI) + 0.5 * std::f64::consts::PI).abs() < 1e-9);
        assert!((smooth(0.5) - 0.5).abs() < 1e-12);
    }
}
