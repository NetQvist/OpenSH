//! The run of a torpedo (pure functions): gyro turn, depth keeping, range, and the hit
//! test against hull boxes. Model: `documentation/simulation/weapons.md`, "Weapons".

use std::f64::consts::PI;

use glam::DVec3;

use super::TorpedoParams;
use super::pattern::{self, Program, Steering};
use super::reliability::{Faults, MAGNETIC_RANGE, Pistol};
use crate::physics::HullDims;
use crate::state::{Body, UnitId};

/// A hull as an oriented box around the unit's reference point, which is taken to be the
/// hull centre at the waterline: ±length/2 along the heading, ±beam/2 across,
/// from `draught` below to `freeboard` above the reference point. Pitch and roll of the
/// target are ignored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hull {
    /// Length in metres.
    pub length: f64,
    /// Beam in metres.
    pub beam: f64,
    /// Draught in metres (below the reference point).
    pub draught: f64,
    /// Height of the box above the reference point in metres.
    pub freeboard: f64,
}

impl Hull {
    /// The box of physics hull dimensions; the height above the reference point is a
    /// GUESS equal to the draught (torpedoes never run above 3 m depth, so it matters only
    /// for submerged submarines).
    pub fn from_dims(dims: &HullDims) -> Self {
        Self {
            length: dims.length,
            beam: dims.beam,
            draught: dims.draught,
            freeboard: dims.draught,
        }
    }
}

/// The run state of one torpedo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "TorpedoRun::blank")]
pub struct TorpedoRun {
    /// The boat that fired it.
    pub shooter: UnitId,
    /// Gyro course to turn to (compass radians).
    pub course: f64,
    /// Running depth in metres.
    pub depth: f64,
    /// Running speed in m/s.
    pub speed: f64,
    /// Range of the speed setting in metres.
    pub range: f64,
    /// Distance run so far in metres.
    pub travelled: f64,
    /// Steering programme after the gyro turn (pattern or homing).
    pub program: Program,
    /// Progress through the programme.
    pub steering: Steering,
    /// Pistol setting at launch.
    pub pistol: Pistol,
    /// Failures decided at launch (`reliability`); [`Faults::NONE`] for a sound torpedo.
    pub faults: Faults,
    /// Seconds the torpedo still slides out of its tube (the boat's eject time at launch):
    /// until then it moves with the boat and does not run (twoteam/behaviour_spec_two_team.md
    /// 3.4 (A)).
    pub ejecting: f64,
    /// The game date (`YYYYMMDD`) its tube was loaded on, which sets its pistol, dud
    /// chances and arming (twoteam/behaviour_spec_two_team.md B 2.6 (A)); 0: the mission's.
    pub dated: u32,
}

/// A unit a torpedo can hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// The unit.
    pub id: UnitId,
    /// Its pose.
    pub body: Body,
    /// Its hull box.
    pub hull: Hull,
}

/// What happened to a torpedo in one step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// Still running.
    Running,
    /// Range spent.
    RanOut,
    /// Touched a hull.
    Contact {
        /// The unit touched.
        target: UnitId,
        /// Contact point (mission frame).
        position: DVec3,
        /// The pistol was armed (run distance at contact ≥ arming distance).
        armed: bool,
    },
    /// An armed magnetic pistol sensed a hull above it and fired under the keel.
    UnderKeel {
        /// The unit above.
        target: UnitId,
        /// Detonation point (mission frame).
        position: DVec3,
    },
    /// A magnetic pistol fired early ([`Faults::premature_at`]).
    Premature {
        /// Detonation point (mission frame).
        position: DVec3,
    },
}

use opensh_core::angle::wrap_pi;

/// Advances a torpedo by `dt` seconds in `substeps` equal steps: turn as its programme
/// steers (toward the gyro course, pattern turns, homing; [`pattern::steer`]) at most at
/// `speed / turn_radius` (a circular runner turns at that rate for good once past
/// [`Faults::circular_at`]), change depth at most at `max_dive_angle`, move along the
/// heading and test the swept segment against every target box (the earliest contact
/// wins; the shooter is ignored until the torpedo is armed). An armed magnetic pistol that
/// works fires when the torpedo ends a step under a hull within [`MAGNETIC_RANGE`] below
/// its keel; a premature fires at [`Faults::premature_at`]. The last step is shortened so
/// the run ends exactly at the range.
pub fn advance(
    body: &mut Body,
    run: &mut TorpedoRun,
    params: &TorpedoParams,
    targets: &[Target],
    dt: f64,
    substeps: u32,
) -> Outcome {
    let h = dt / substeps as f64;
    let max_turn = if params.turn_radius > 0.0 {
        run.speed / params.turn_radius * h
    } else {
        PI
    };
    for _ in 0..substeps {
        let step = (run.speed * h).min(run.range - run.travelled);
        if step <= 0.0 {
            return Outcome::RanOut;
        }
        let fraction = step / (run.speed * h);
        let limit = max_turn * fraction;
        let armed = run.travelled >= params.arming_on(run.dated);
        if run.faults.premature_at.is_some_and(|d| run.travelled >= d) && armed {
            return Outcome::Premature {
                position: body.position,
            };
        }
        let turn = if run.faults.circular_at.is_some_and(|d| run.travelled >= d) {
            let side = if run.faults.circle_starboard {
                1.0
            } else {
                -1.0
            };
            run.course = wrap_pi(body.heading + side * limit);
            side * limit
        } else {
            let at = pattern::Step {
                body,
                shooter: run.shooter,
                travelled: run.travelled,
                armed,
                targets,
            };
            pattern::steer(&run.program, &mut run.steering, &mut run.course, &at, limit)
        };
        body.heading = wrap_pi(body.heading + turn);
        body.turn_rate = turn / h;
        let max_dz = step * params.max_dive_angle.sin();
        let dz = (run.depth - body.depth()).clamp(-max_dz, max_dz);
        let horizontal = (step * step - dz * dz).max(0.0).sqrt();
        let start = body.position;
        let end = start + body.forward() * horizontal - DVec3::Y * dz;
        body.pitch = (-dz).atan2(horizontal);
        body.vertical_speed = -dz / h;
        let armed_at = params.arming_on(run.dated);
        let mut best: Option<(f64, UnitId)> = None;
        for t in targets {
            let Some(s) = segment_box(start, end, &t.body, &t.hull) else {
                continue;
            };
            // The shooter cannot be hit before the torpedo is armed.
            if t.id == run.shooter && run.travelled + step * s < armed_at {
                continue;
            }
            if best.is_none_or(|(b, _)| s < b) {
                best = Some((s, t.id));
            }
        }
        if let Some((s, target)) = best {
            let position = start + (end - start) * s;
            let at = run.travelled + step * s;
            body.position = position;
            run.travelled = at;
            return Outcome::Contact {
                target,
                position,
                armed: at >= armed_at,
            };
        }
        body.position = end;
        run.travelled += step;
        if run.pistol == Pistol::Magnetic
            && run.faults.magnetic_works
            && run.travelled >= armed_at
            && let Some(target) = targets.iter().find(|t| under_keel(end, t))
        {
            return Outcome::UnderKeel {
                target: target.id,
                position: end,
            };
        }
    }
    if run.travelled >= run.range {
        Outcome::RanOut
    } else {
        Outcome::Running
    }
}

/// The point lies under a target's hull box, within [`MAGNETIC_RANGE`] below its keel.
pub fn under_keel(p: DVec3, t: &Target) -> bool {
    let forward = t.body.forward();
    let starboard = DVec3::new(t.body.heading.cos(), 0.0, t.body.heading.sin());
    let d = p - t.body.position;
    let below = -t.hull.draught - d.y;
    d.dot(starboard).abs() <= t.hull.beam / 2.0
        && d.dot(forward).abs() <= t.hull.length / 2.0
        && (0.0..=MAGNETIC_RANGE).contains(&below)
}

/// How far (radians, 0..π) a torpedo running on `heading` (compass) strikes off square to
/// the face of a target's hull box at the contact point `p`: 0 square on, past π/2 running
/// along or away from the face (the target overtook it). The face is the side or the end
/// the point lies nearest to, relative to the box's half extents.
pub fn off_square(p: DVec3, heading: f64, body: &Body, hull: &Hull) -> f64 {
    let outward = face_outward(p, body, hull);
    let track = DVec3::new(heading.sin(), 0.0, -heading.cos());
    track.dot(-outward).clamp(-1.0, 1.0).acos()
}

/// The horizontal unit normal pointing out of the face of a target's hull box the contact
/// point `p` lies nearest to (the side or the end, relative to the half extents).
pub fn face_outward(p: DVec3, body: &Body, hull: &Hull) -> DVec3 {
    let forward = body.forward();
    let starboard = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let d = p - body.position;
    let (x, z) = (d.dot(starboard), d.dot(forward));
    let side = x.abs() / (hull.beam / 2.0).max(1e-6);
    let end = z.abs() / (hull.length / 2.0).max(1e-6);
    let outward = if end > side {
        forward * z.signum()
    } else {
        starboard * x.signum()
    };
    DVec3::new(outward.x, 0.0, outward.z).normalize_or_zero()
}

/// A dud that runs on (twoteam/behaviour_spec_two_team.md B 2.7 (A; A? for the exact
/// speed)): the torpedo's speed into the hull face, relative to the target, is below this
/// (m/s).
pub const SOFT_GRAZE_SPEED: f64 = 0.4;
/// Share of the speed into the struck face (relative to the ship) a soft graze keeps, moving
/// off the face (twoteam/behaviour_spec_two_team.md 2.7 (A), round 4: 0.3).
pub const GRAZE_BOUNCE: f64 = 0.3;

/// The speed (m/s) at which a torpedo on `heading` at `speed` closes on the hull face with
/// outward normal `outward` of a target moving with `target` (relative velocity into the
/// face; negative when the face runs away from it).
pub fn closing_speed(heading: f64, speed: f64, target: &Body, outward: DVec3) -> f64 {
    let own = DVec3::new(heading.sin(), 0.0, -heading.cos()) * speed;
    let theirs = target.forward() * target.speed;
    (own - theirs).dot(-outward)
}

/// A soft graze off the face of normal `outward` of `target` (hull box `hull`)
/// (twoteam/behaviour_spec_two_team.md 2.7 (A), round 4): measured relative to the ship, the
/// torpedo's motion into the face is reversed at [`GRAZE_BOUNCE`] of its size and its motion
/// along the face kept; it is set back exactly onto the face by the depth its nose had gone
/// in, square to the face (no clearance). The torpedo keeps its own running speed: its
/// heading becomes that of the new motion over the ground, nearly along the face (the
/// heading's small turn by the hit's geometry is A? in the item; along the face is its
/// stand-in), and the gyro course with it.
pub fn graze(body: &mut Body, run: &mut TorpedoRun, outward: DVec3, target: &Body, hull: &Hull) {
    let n = DVec3::new(outward.x, 0.0, outward.z).normalize_or_zero();
    let own = DVec3::new(body.heading.sin(), 0.0, -body.heading.cos()) * body.speed;
    let theirs = target.forward() * target.speed;
    let rel = own - theirs;
    let into = rel.dot(-n).max(0.0);
    let along = rel - n * rel.dot(n);
    let ground = theirs + along + n * (GRAZE_BOUNCE * into);
    if ground.length() > 1e-9 {
        body.heading = wrap_pi(ground.x.atan2(-ground.z));
        run.course = body.heading;
    }
    body.position += n * penetration(body.position, target, hull, n);
}

/// How far (m) point `p` lies inside the face of normal `n` of a hull box, square to the
/// face (0 outside).
fn penetration(p: DVec3, target: &Body, hull: &Hull, n: DVec3) -> f64 {
    let forward = target.forward();
    let starboard = DVec3::new(target.heading.cos(), 0.0, target.heading.sin());
    let d = p - target.position;
    if n.dot(forward).abs() > n.dot(starboard).abs() {
        (hull.length / 2.0 - d.dot(forward).abs()).max(0.0)
    } else {
        (hull.beam / 2.0 - d.dot(starboard).abs()).max(0.0)
    }
}

/// First parameter s in [0, 1] at which the segment `a → b` lies inside the hull box of a
/// body, if any (slab test in the hull's frame).
pub fn segment_box(a: DVec3, b: DVec3, body: &Body, hull: &Hull) -> Option<f64> {
    let forward = body.forward();
    let starboard = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let local = |p: DVec3| {
        let d = p - body.position;
        DVec3::new(d.dot(starboard), d.y, d.dot(forward))
    };
    let (la, lb) = (local(a), local(b));
    let d = lb - la;
    let min = DVec3::new(-hull.beam / 2.0, -hull.draught, -hull.length / 2.0);
    let max = DVec3::new(hull.beam / 2.0, hull.freeboard, hull.length / 2.0);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for axis in 0..3 {
        let (o, v, lo, hi) = (la[axis], d[axis], min[axis], max[axis]);
        if v.abs() < 1e-12 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let (mut e, mut x) = ((lo - o) / v, (hi - o) / v);
            if e > x {
                std::mem::swap(&mut e, &mut x);
            }
            t0 = t0.max(e);
            t1 = t1.min(x);
            if t0 > t1 {
                return None;
            }
        }
    }
    // A segment that only touches the box (a torpedo set back onto a face moving off it)
    // is no contact.
    if (t1 - t0) * d.length() < 1e-6 {
        return None;
    }
    Some(t0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_at(x: f64, z: f64, heading: f64) -> Body {
        Body {
            position: DVec3::new(x, 0.0, z),
            heading,
            ..Body::default()
        }
    }

    #[test]
    fn wrap() {
        assert!((wrap_pi(3.0 * PI / 2.0) + PI / 2.0).abs() < 1e-12);
        assert!((wrap_pi(-PI) - PI).abs() < 1e-12);
    }

    #[test]
    fn off_square_to_the_struck_face() {
        let hull = Hull {
            length: 100.0,
            beam: 10.0,
            draught: 6.0,
            freeboard: 5.0,
        };
        // Target heading north at the origin; a torpedo running east strikes the port side
        // square on, one running north-east 45 degrees off; one running north into the
        // stern end square on; a bow overtaking a torpedo running north meets it from behind.
        let t = body_at(0.0, 0.0, 0.0);
        let port = DVec3::new(-5.0, -3.0, 0.0);
        assert!(off_square(port, PI / 2.0, &t, &hull).abs() < 1e-9);
        assert!((off_square(port, PI / 4.0, &t, &hull) - PI / 4.0).abs() < 1e-9);
        assert!(off_square(DVec3::new(0.0, -3.0, 50.0), 0.0, &t, &hull).abs() < 1e-9);
        let bow = DVec3::new(0.0, -3.0, -50.0);
        assert!((off_square(bow, 0.0, &t, &hull) - PI).abs() < 1e-9);
    }

    #[test]
    fn a_soft_graze_turns_along_the_face() {
        let hull = Hull {
            length: 100.0,
            beam: 10.0,
            draught: 6.0,
            freeboard: 5.0,
        };
        let t = body_at(0.0, 0.0, 0.0);
        let port = DVec3::new(-5.0, -3.0, 0.0);
        let outward = face_outward(port, &t, &hull);
        assert!((outward - DVec3::new(-1.0, 0.0, 0.0)).length() < 1e-9);
        // 20 m/s running 1 degree off parallel towards the port side: 0.35 m/s into the hull.
        let heading = 1.0f64.to_radians();
        assert!(closing_speed(heading, 20.0, &t, outward) < SOFT_GRAZE_SPEED);
        // 3 degrees off parallel is too hard.
        assert!(closing_speed(3.0f64.to_radians(), 20.0, &t, outward) > SOFT_GRAZE_SPEED);
        let mut body = Body {
            position: port,
            heading,
            speed: 20.0,
            ..Body::default()
        };
        let mut run = TorpedoRun {
            shooter: UnitId(0),
            course: heading,
            depth: 3.0,
            speed: 20.0,
            range: 5000.0,
            travelled: 400.0,
            program: Program::Straight,
            steering: Steering::start(&Program::Straight),
            pistol: Pistol::Impact,
            faults: Faults::NONE,
            ejecting: 0.0,
            dated: 0,
        };
        // The nose 0.2 m into the port side: set back onto the face, heading north and a
        // little out, at 0.3 of the 0.35 m/s it came in with.
        body.position.x = -4.8;
        let into = closing_speed(heading, 20.0, &t, outward);
        graze(&mut body, &mut run, outward, &t, &hull);
        assert!((body.position.x + 5.0).abs() < 1e-9, "on the face");
        let out = -(20.0 * body.heading.sin());
        assert!((out - GRAZE_BOUNCE * into).abs() < 1e-3, "{out}");
        assert!(body.heading.abs() < 0.01, "about north, along the hull");
        assert_eq!(run.course, body.heading);
        // Moving off the face from it, the next step does not strike again.
        let next = body.position + DVec3::new(body.heading.sin(), 0.0, -body.heading.cos());
        assert!(segment_box(body.position, next, &t, &hull).is_none());
    }

    #[test]
    fn segment_hits_box_side() {
        // Target heading north at the origin; segment running east at 5 m depth.
        let hull = Hull {
            length: 100.0,
            beam: 10.0,
            draught: 6.0,
            freeboard: 5.0,
        };
        let t = body_at(0.0, 0.0, 0.0);
        let s = segment_box(
            DVec3::new(-20.0, -5.0, 0.0),
            DVec3::new(0.0, -5.0, 0.0),
            &t,
            &hull,
        )
        .unwrap();
        assert!((s - 0.75).abs() < 1e-9, "{s}");
        // Same track 7 m deep passes under.
        assert!(
            segment_box(
                DVec3::new(-20.0, -7.0, 0.0),
                DVec3::new(20.0, -7.0, 0.0),
                &t,
                &hull
            )
            .is_none()
        );
        // Turned east: the box is now 100 m along X, 10 m along Z.
        let e = body_at(0.0, 0.0, PI / 2.0);
        assert!(
            segment_box(
                DVec3::new(0.0, -5.0, -30.0),
                DVec3::new(0.0, -5.0, -6.0),
                &e,
                &hull
            )
            .is_none()
        );
        assert!(
            segment_box(
                DVec3::new(45.0, -5.0, -30.0),
                DVec3::new(45.0, -5.0, 0.0),
                &e,
                &hull
            )
            .is_some()
        );
    }
}
