//! The run of a torpedo (pure functions): gyro turn, depth keeping, range, and the hit
//! test against hull boxes. Model: `documentation/simulation/weapons/firing-and-runs.md`, "Weapons".

use std::f64::consts::PI;

use glam::DVec3;

use super::TorpedoParams;
use super::pattern::{self, Program, Steering};
use super::reliability::{Faults, MAGNETIC_FALL, MAGNETIC_REACH, MAGNETIC_STEEP, Pistol};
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
    /// The highest reading the magnetic pistol has had on this run (0..1; 2.18 (A)).
    pub magnetic_peak: f64,
    /// The hull (or `None`: the sea bed) the magnetic pistol last felt within its reach.
    pub magnetic_on: Option<UnitId>,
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
    /// How hard her screws drive her against her engines' rating (0 stopped .. 1 full), what
    /// an acoustic seeker hears (`pattern::listen`; twoteam/behaviour_spec_two_team.md 2.19
    /// (A?) for the measure: her speed over her top speed).
    pub loudness: f64,
    /// One box of her collision shape (its own pose and box), what a torpedo strikes and its
    /// pistol feels; `None`: the hull box `body`, `hull` itself
    /// (twoteam/behaviour_spec_two_team.md 2.20 (A): the strike is tested against the
    /// target's own collision shape, its `.zon`; a unit is listed once per box).
    pub part: Option<(Body, Hull)>,
}

impl Target {
    /// The pose and box a torpedo strikes: the part, else the hull box.
    pub fn struck(&self) -> (Body, Hull) {
        self.part.unwrap_or((self.body, self.hull))
    }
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
        /// The box struck (pose and box): its face gives the angle of the hit.
        part: (Body, Hull),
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
    /// Ran into the sea bed or the shore (the bottom's depth under it, `floor`, at or above
    /// its own): the contact pistol, if armed, may fire there by the angle it strikes at;
    /// otherwise the torpedo is lost.
    Grounded {
        /// Where it struck (mission frame).
        position: DVec3,
        /// The pistol was armed.
        armed: bool,
    },
}

use opensh_core::angle::wrap_pi;

/// The circle of a pattern's turns between legs (m; twoteam/behaviour_spec_two_team.md 2.20
/// (A): about 105 m, not the gyro's 95 m), for every type, with no data key.
pub const PATTERN_TURN_RADIUS: f64 = 105.0;
/// Rate at which the torpedo approaches its setting after clearing the tube (m/s²).
pub const ACCELERATION: f64 = 5.15;
/// The depth error (m) from which the nose takes its full `max_dive_angle` (2.20 (A): 10 m;
/// less error, a proportional share).
pub const DEPTH_FULL_ANGLE: f64 = 10.0;
/// The fastest the pitch changes while holding depth (rad/s; 2.20 (A): 5 degrees a second).
pub const PITCH_RATE: f64 = 5.0 * PI / 180.0;
/// The run (m) before the gyro turn starts (twoteam/behaviour_spec_two_team.md 2.8 (A), round
/// 7, "How the turn runs": about 10 m from where the torpedo leaves the tube).
pub const GYRO_TURN_AFTER: f64 = 10.0;

/// Advances a torpedo by `dt` seconds in `substeps` equal steps
/// (twoteam/behaviour_spec_two_team.md 2.20 (A)): it gains speed at [`ACCELERATION`] up to
/// its setting, turns as its programme steers (toward the gyro course and homing at most at
/// the set speed ÷ `turn_radius`, a pattern's turns at the set speed ÷
/// [`PATTERN_TURN_RADIUS`]; [`pattern::steer`]; a rate fixed by the setting, so the path is
/// tighter while the torpedo still gathers speed, 2.8 (A), round 7; no turn before
/// [`GYRO_TURN_AFTER`]), aims its nose up or down at `max_dive_angle` × the depth error ÷
/// [`DEPTH_FULL_ANGLE`] (the full angle beyond), allowing room to level at [`PITCH_RATE`],
/// moves along its pitched heading and tests the swept segment against every
/// target box (the earliest contact wins; the shooter is ignored until the torpedo is
/// armed). An armed magnetic pistol fires as its reading of the nearest surface in reach
/// falls ([`magnetic_reading`], 2.18 (A)), under a hull or, `floor` being the sea bed's depth
/// under it, at the bottom (2.18 (A?)); a premature fires at [`Faults::premature_at`]. A
/// torpedo that comes down to `floor` (or meets the shore, a negative `floor`) has
/// [`Outcome::Grounded`]. The last step is shortened so the run ends exactly at the range.
pub fn advance(
    body: &mut Body,
    run: &mut TorpedoRun,
    params: &TorpedoParams,
    targets: &[Target],
    floor: Option<f64>,
    (dt, substeps): (f64, u32),
) -> Outcome {
    let h = dt / substeps as f64;
    for _ in 0..substeps {
        let dv = ACCELERATION * h;
        body.speed = run.speed.clamp(body.speed - dv, body.speed + dv).max(0.0);
        let full = body.speed * h;
        let step = full.min(run.range - run.travelled);
        if step <= 0.0 || full <= 0.0 {
            return if run.travelled >= run.range {
                Outcome::RanOut
            } else {
                Outcome::Running
            };
        }
        let fraction = step / full;
        let rate = |radius: f64| {
            if run.travelled < GYRO_TURN_AFTER {
                0.0
            } else if radius > 0.0 {
                run.speed / radius * h * fraction
            } else {
                PI
            }
        };
        let (limit, pattern_limit) = (rate(params.turn_radius), rate(PATTERN_TURN_RADIUS));
        let armed = run.travelled >= params.arming_on(run.dated);
        if run.faults.premature_at.is_some_and(|d| run.travelled >= d) && armed {
            return Outcome::Premature {
                position: body.position,
            };
        }
        let at = pattern::Step {
            body,
            shooter: run.shooter,
            travelled: run.travelled,
            armed,
            targets,
            dt: h,
            pattern_limit,
        };
        let turn = pattern::steer(&run.program, &mut run.steering, &mut run.course, &at, limit);
        body.heading = wrap_pi(body.heading + turn);
        body.turn_rate = turn / h;
        // Depth keeping: + pitch = nose up; a torpedo too shallow (error > 0) noses down.
        let error = run.depth - body.depth();
        let want = -params.max_dive_angle * (error / DEPTH_FULL_ANGLE).clamp(-1.0, 1.0);
        let dp = PITCH_RATE * h;
        // Leave enough depth to level out. At pitch p, this step and the turn back
        // to level take at most v * (p*h + p²/(2*PITCH_RATE)) vertically, since
        // sin(p) <= p for p >= 0. Use the higher speed even during acceleration.
        let v = run.speed.max(body.speed);
        let limit = ((dp * dp + 2.0 * PITCH_RATE * error.abs() / v).sqrt() - dp).max(0.0);
        let want = want.clamp(-limit, limit);
        body.pitch += (want - body.pitch).clamp(-dp, dp);
        let (rise, horizontal) = (step * body.pitch.sin(), step * body.pitch.cos());
        let start = body.position;
        let end = start + body.forward() * horizontal + DVec3::Y * rise;
        body.vertical_speed = rise / h;
        let armed_at = params.arming_on(run.dated);
        let mut best: Option<(f64, UnitId, (Body, Hull))> = None;
        for t in targets {
            let part = t.struck();
            let Some(s) = segment_box(start, end, &part.0, &part.1) else {
                continue;
            };
            // The shooter cannot be hit before the torpedo is armed.
            if t.id == run.shooter && run.travelled + step * s < armed_at {
                continue;
            }
            if best.is_none_or(|(b, ..)| s < b) {
                best = Some((s, t.id, part));
            }
        }
        if let Some((s, target, part)) = best {
            let position = start + (end - start) * s;
            let at = run.travelled + step * s;
            body.position = position;
            run.travelled = at;
            return Outcome::Contact {
                target,
                position,
                armed: at >= armed_at,
                part,
            };
        }
        body.position = end;
        run.travelled += step;
        if floor.is_some_and(|f| -end.y >= f) {
            return Outcome::Grounded {
                position: end,
                armed: run.travelled >= armed_at,
            };
        }
        if run.pistol == Pistol::Magnetic && run.travelled >= armed_at {
            let (reading, on) = magnetic_reading(end, targets, floor);
            if reading + MAGNETIC_FALL < run.magnetic_peak {
                return match run.magnetic_on {
                    Some(target) => Outcome::UnderKeel {
                        target,
                        position: end,
                    },
                    None => Outcome::Premature { position: end },
                };
            }
            if reading > run.magnetic_peak {
                run.magnetic_peak = reading;
                run.magnetic_on = on.flatten();
            }
        }
    }
    if run.travelled >= run.range {
        Outcome::RanOut
    } else {
        Outcome::Running
    }
}

/// What the magnetic pistol at `p` reads (twoteam/behaviour_spec_two_team.md 2.18 (A)): the
/// nearest surface within [`MAGNETIC_REACH`] of it, among the targets' hull boxes and, at
/// `floor` m deep, the sea bed (2.18 (A?)); when the vertical part of the direction to that
/// surface exceeds [`MAGNETIC_STEEP`], how steep its direction is (1 straight overhead), else 0.
/// With the reading the surface felt: `Some(Some(unit))` a hull, `Some(None)` the sea bed,
/// `None` nothing in reach.
pub fn magnetic_reading(
    p: DVec3,
    targets: &[Target],
    floor: Option<f64>,
) -> (f64, Option<Option<UnitId>>) {
    let mut nearest: Option<(f64, f64, Option<UnitId>)> = None;
    for t in targets {
        let (b, h) = t.struck();
        let d = nearest_on_box(p, &b, &h) - p;
        let dist = d.length();
        if dist <= MAGNETIC_REACH && nearest.is_none_or(|(n, ..)| dist < n) {
            let steep = if dist > 1e-9 { d.y.abs() / dist } else { 1.0 };
            nearest = Some((dist, steep, Some(t.id)));
        }
    }
    if let Some(floor) = floor {
        let dist = (floor + p.y).abs();
        if dist <= MAGNETIC_REACH && nearest.is_none_or(|(n, ..)| dist < n) {
            nearest = Some((dist, 1.0, None));
        }
    }
    match nearest {
        Some((_, steep, on)) => {
            let reading = if steep > MAGNETIC_STEEP { steep } else { 0.0 };
            (reading, Some(on))
        }
        None => (0.0, None),
    }
}

/// The point of a target's hull box nearest to `p` (`p` itself inside it).
fn nearest_on_box(p: DVec3, body: &Body, hull: &Hull) -> DVec3 {
    let forward = body.forward();
    let starboard = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let d = p - body.position;
    let x = d.dot(starboard).clamp(-hull.beam / 2.0, hull.beam / 2.0);
    let z = d.dot(forward).clamp(-hull.length / 2.0, hull.length / 2.0);
    let y = d.y.clamp(-hull.draught, hull.freeboard);
    body.position + starboard * x + forward * z + DVec3::Y * y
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
            magnetic_peak: 0.0,
            magnetic_on: None,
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
    fn magnetic_pistol_fires_under_the_far_side_of_a_flat_bottom() {
        let hull = Hull {
            length: 100.0,
            beam: 10.0,
            draught: 6.0,
            freeboard: 5.0,
        };
        let ship = Target {
            id: UnitId(1),
            body: body_at(0.0, 0.0, 0.0),
            hull,
            loudness: 0.0,
            part: None,
        };
        let params = TorpedoParams {
            speeds: vec![(15.0, 5000.0)],
            ..TorpedoParams::default()
        };
        let run_at = |depth: f64| {
            let mut body = Body {
                position: DVec3::new(-40.0, -depth, 0.0),
                heading: PI / 2.0,
                speed: 15.0,
                ..Body::default()
            };
            let mut run = TorpedoRun {
                shooter: UnitId(0),
                course: PI / 2.0,
                depth,
                speed: 15.0,
                range: 5000.0,
                travelled: 1000.0,
                program: Program::Straight,
                steering: Steering::start(&Program::Straight),
                pistol: Pistol::Magnetic,
                faults: Faults::NONE,
                ejecting: 0.0,
                dated: 0,
                magnetic_peak: 0.0,
                magnetic_on: None,
            };
            for _ in 0..100 {
                match advance(&mut body, &mut run, &params, &[ship], None, (0.1, 4)) {
                    Outcome::Running => {}
                    other => return Some((other, body.position.x)),
                }
            }
            None
        };
        // 1 m under the keel: fires as the bottom falls away past the far (east) side.
        let (outcome, x) = run_at(7.0).expect("fires");
        assert!(matches!(
            outcome,
            Outcome::UnderKeel {
                target: UnitId(1),
                ..
            }
        ));
        assert!((5.0..6.0).contains(&x), "{x}");
        // 3 m under it: out of reach, passes under.
        assert!(run_at(9.0).is_none());
        // Reading: straight overhead 1, beside the hull 0, nothing out of reach.
        let below = magnetic_reading(DVec3::new(0.0, -7.0, 0.0), &[ship], None);
        assert_eq!(below, (1.0, Some(Some(UnitId(1)))));
        let beside = magnetic_reading(DVec3::new(6.5, -3.0, 0.0), &[ship], None);
        assert_eq!(beside.0, 0.0);
        assert_eq!(
            magnetic_reading(DVec3::new(0.0, -9.0, 0.0), &[ship], None).1,
            None
        );
        // The sea bed 1.5 m under it reads straight below.
        assert_eq!(
            magnetic_reading(DVec3::new(500.0, -20.0, 0.0), &[ship], Some(21.5)),
            (1.0, Some(None))
        );
    }

    #[test]
    fn a_torpedo_runs_aground_on_a_bottom_above_its_depth() {
        let params = TorpedoParams {
            speeds: vec![(15.0, 5000.0)],
            ..TorpedoParams::default()
        };
        let run_on = |travelled: f64, floor: Option<f64>| {
            let mut body = Body {
                position: DVec3::new(0.0, -5.0, 0.0),
                speed: 15.0,
                ..Body::default()
            };
            let mut run = TorpedoRun {
                shooter: UnitId(0),
                course: 0.0,
                depth: 5.0,
                speed: 15.0,
                range: 5000.0,
                travelled,
                program: Program::Straight,
                steering: Steering::start(&Program::Straight),
                pistol: Pistol::Impact,
                faults: Faults::NONE,
                ejecting: 0.0,
                dated: 0,
                magnetic_peak: 0.0,
                magnetic_on: None,
            };
            advance(&mut body, &mut run, &params, &[], floor, (0.05, 4))
        };
        // Armed or not as the run decides; deeper water lets it run on.
        assert!(matches!(
            run_on(1000.0, Some(4.0)),
            Outcome::Grounded { armed: true, .. }
        ));
        assert!(matches!(
            run_on(20.0, Some(5.0)),
            Outcome::Grounded { armed: false, .. }
        ));
        assert!(matches!(
            run_on(1000.0, Some(-3.0)),
            Outcome::Grounded { .. }
        ));
        assert_eq!(run_on(1000.0, Some(30.0)), Outcome::Running);
        assert_eq!(run_on(1000.0, None), Outcome::Running);
    }

    #[test]
    fn a_torpedo_gains_5_15_m_s_each_second() {
        assert_eq!(ACCELERATION, 5.15);
        let params = TorpedoParams {
            speeds: vec![(15.0, 5000.0)],
            ..TorpedoParams::default()
        };
        let mut body = Body {
            position: DVec3::new(0.0, -5.0, 0.0),
            ..Body::default()
        };
        let mut run = TorpedoRun {
            shooter: UnitId(0),
            course: 0.0,
            depth: 5.0,
            speed: 15.0,
            range: 5000.0,
            travelled: 0.0,
            program: Program::Straight,
            steering: Steering::start(&Program::Straight),
            pistol: Pistol::Impact,
            faults: Faults::NONE,
            ejecting: 0.0,
            dated: 0,
            magnetic_peak: 0.0,
            magnetic_on: None,
        };
        advance(&mut body, &mut run, &params, &[], None, (1.0, 20));
        assert!((body.speed - 5.15).abs() < 1e-9, "{}", body.speed);
        // Up to its set speed, never beyond: under 3 s to 15 m/s.
        advance(&mut body, &mut run, &params, &[], None, (2.0, 40));
        assert_eq!(body.speed, 15.0);
    }

    #[test]
    fn the_magnetic_pistol_reads_steep_surfaces_and_fires_on_a_fall_of_0_05() {
        let hull = Hull {
            length: 100.0,
            beam: 10.0,
            draught: 6.0,
            freeboard: 5.0,
        };
        let ship = Target {
            id: UnitId(1),
            body: body_at(0.0, 0.0, 0.0),
            hull,
            loudness: 0.0,
            part: None,
        };
        // Below and beside the keel's starboard edge (x 5, depth 6): the direction to it is
        // steep enough above 0.7 of the vertical, not below.
        assert_eq!(MAGNETIC_STEEP, 0.7);
        let (steep, on) = magnetic_reading(DVec3::new(6.0, -7.0, 0.0), &[ship], None);
        assert!((steep - 0.5f64.sqrt()).abs() < 1e-12 && on == Some(Some(UnitId(1))));
        let (flat, on) = magnetic_reading(DVec3::new(6.03, -7.0, 0.0), &[ship], None);
        assert_eq!((flat, on), (0.0, Some(Some(UnitId(1)))));
        // The pistol fires once the reading falls more than 0.05 below its peak, whatever the
        // peak: in open water (reading 0) a peak of 0.06 fires, one of 0.04 does not.
        assert_eq!(MAGNETIC_FALL, 0.05);
        let params = TorpedoParams {
            speeds: vec![(15.0, 5000.0)],
            ..TorpedoParams::default()
        };
        let fire_from = |peak: f64| {
            let mut body = Body {
                position: DVec3::new(500.0, -7.0, 0.0),
                speed: 15.0,
                ..Body::default()
            };
            let mut run = TorpedoRun {
                shooter: UnitId(0),
                course: 0.0,
                depth: 7.0,
                speed: 15.0,
                range: 5000.0,
                travelled: 1000.0,
                program: Program::Straight,
                steering: Steering::start(&Program::Straight),
                pistol: Pistol::Magnetic,
                faults: Faults::NONE,
                ejecting: 0.0,
                dated: 0,
                magnetic_peak: peak,
                magnetic_on: Some(UnitId(1)),
            };
            advance(&mut body, &mut run, &params, &[ship], None, (0.05, 1))
        };
        assert!(matches!(
            fire_from(0.06),
            Outcome::UnderKeel {
                target: UnitId(1),
                ..
            }
        ));
        assert_eq!(fire_from(0.04), Outcome::Running);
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
