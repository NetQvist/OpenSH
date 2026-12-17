//! Torpedo launches (`documentation/game/rendering-effects.md`, "Effects"; `documentation/rendering/moving-parts.md`,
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
//!
//! The torpedo itself is drawn where the simulation has it: inside its tube at the shot and
//! sliding out over the eject time (`opensh_sim::weapons`), with no timing of its own. Its
//! trail starts when its screws are out of the tube mouth.

use glam::{DVec3, Vec3};
use opensh_core::angle::wrap_pi_shifted;
use opensh_render::DataEffectId;
use opensh_render::launch::{
    LAUNCH_LIFE, LaunchFrame, LaunchVisual, MAX_TRAILS, TrackPoint, TrailVisual, launch_direction,
};
use opensh_sim::UnitKind;
use opensh_sim::snapshot::{UnitView, unit_in};

use crate::effects::EffectsTracker;

use crate::world::{TORPEDO_HALF, World};
use opensh_sim::pose::{UnitPose, pose_in};
use opensh_sim::pose::{pose_point, pose_rotation};

pub use opensh_present::launch::{Launch, record};

/// A launch's tube in the mission frame: mouth and launch direction, the boat's velocity.
struct Tube {
    mouth: DVec3,
    direction: Vec3,
    velocity: Vec3,
}

/// The shooter's tube of `l` at its pose now, if its model has the tube's door.
fn tube_of(l: &Launch, units: &[UnitView], poses: &[UnitPose], world: &World) -> Option<Tube> {
    let boat = unit_in(units, l.shooter)?;
    let pose = pose_in(poses, l.shooter)?;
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
    unit_in(units, l.torpedo)
        .filter(|u| u.speed > 0.0)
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
        let eject = unit_in(units, l.shooter).and_then(|u| bubbles.eject_of(&u.model));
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
            let u = unit_in(units, pose.id).filter(|u| u.kind == UnitKind::Torpedo && u.alive)?;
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
        // Newest first: the drawn torpedo at the shown time, then its track before it. The
        // snapshot's own position is ahead of the drawn one (the display clock runs behind
        // the latest snapshot): stamped with the shown time it put the first bubbles metres
        // ahead of the screws.
        let samples: Vec<(f64, DVec3, f64)> =
            trail_samples((time, pose.position, pose.heading), effects.track(u.id));
        // Emitting since the screws left the tube, else since the torpedo was first seen.
        let start = match launch {
            Some(l) => l.time,
            None => samples.last().map_or(time, |s| s.0),
        };
        if start >= time {
            continue;
        }
        let tail_now = pose_point(pose, Vec3::new(0.0, 0.0, TORPEDO_HALF.z));
        // The screws are out of the mouth when the tail lies beyond it along the tube.
        let out_of_tube = |tail: DVec3, at: f64| {
            tube.as_ref().is_none_or(|(_, t)| {
                let mouth = t.mouth - (t.velocity * (time - at) as f32).as_dvec3();
                let d = t.direction.as_dvec3();
                (tail - mouth).dot(DVec3::new(d.x, 0.0, d.z)) >= 0.0
            })
        };
        if !out_of_tube(tail_now, time) {
            continue;
        }
        let first = out.track.len() as u32;
        // Now: the drawn torpedo's screws.
        out.track.push(TrackPoint {
            ago: 0.0,
            position: (tail_now - origin).as_vec3(),
        });
        let mut ago = TRAIL_STEP;
        while ago <= TRAIL_SPAN && time - ago >= start {
            let at = time - ago;
            let Some(tail) = sim_tail(&samples, at) else {
                break;
            };
            if !out_of_tube(tail, at) {
                break;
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

/// A torpedo's path samples, newest first (time, reference point, heading): the drawn pose
/// `drawn` at the shown time, then the tracked samples older than it (newer ones lie ahead
/// of the drawn torpedo).
fn trail_samples(
    drawn: (f64, DVec3, f64),
    track: impl Iterator<Item = (f64, DVec3, f64)>,
) -> Vec<(f64, DVec3, f64)> {
    std::iter::once(drawn)
        .chain(track.filter(|s| s.0 < drawn.0))
        .collect()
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
            back(o.1.lerp(n.1, s), o.2 + wrap_pi_shifted(n.2 - o.2) * s)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_paths_wrap() {
        assert!(
            (wrap_pi_shifted(3.5 * std::f64::consts::PI) + 0.5 * std::f64::consts::PI).abs() < 1e-9
        );
    }

    /// The trail starts at the drawn torpedo's screws, not ahead of them: the display
    /// clock runs behind the latest snapshot, whose position is ahead of the drawn one.
    #[test]
    fn trail_starts_at_the_drawn_screws() {
        // Running north (heading 0, −z) at 22 m/s; drawn at t = 10.0 s, the latest
        // snapshot at 10.1 s is 2.2 m further on, the track sampled every 0.1 s.
        let at = |t: f64| DVec3::new(0.0, -5.0, -22.0 * t);
        let track = (0..20).map(|k| {
            let t = 10.1 - 0.1 * f64::from(k);
            (t, at(t), 0.0)
        });
        let samples = trail_samples((10.0, at(10.0), 0.0), track);
        let screws = at(10.0) + DVec3::new(0.0, 0.0, f64::from(TORPEDO_HALF.z));
        for k in 0..=5 {
            let ago = 0.02 * f64::from(k);
            let tail = sim_tail(&samples, 10.0 - ago).unwrap();
            // At or behind the screws (+z), by the distance run since.
            let behind = tail.z - screws.z;
            assert!(
                (behind - 22.0 * ago).abs() < 1e-6,
                "{ago} s ago: {behind} m behind"
            );
        }
    }
}
