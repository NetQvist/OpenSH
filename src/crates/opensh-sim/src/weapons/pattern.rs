//! Torpedo run programmes (pure functions): the course a torpedo steers after its gyro turn,
//! by guidance family. Model: `documentation/simulation/weapons.md`, "Weapons" (Patterns, Homing).
//!
//! - [`Program::Straight`]: hold the gyro course.
//! - [`Program::Ladder`] (FaT, `amun_FaTorpedo`): after the straight run a 180° turn to the
//!   chosen side, then legs of `leg` metres, each followed by a 180° turn to the other side
//!   (manual p. 52: "rungs of a ladder").
//! - [`Program::Zigzag`] (LuT, `amun_LuTorpedo`): after the straight run, legs of `leg`
//!   metres alternating between `base ± angle`, so the pattern advances along `base` (the
//!   second gyro course); `angle` = 90° is a ladder across `base`. Our model of the manual's
//!   four LuT dials (p. 20); the manual gives no geometry.
//! - [`Program::Homing`] (acoustic, `amun_AcousticTorpedo`): after the straight run, steer at
//!   the loudest ship in the seeker's cone.

use std::f64::consts::PI;

use glam::DVec3;

use super::KNOT;
use super::run::Target;
use crate::state::{Body, UnitId};
use opensh_core::angle::wrap_pi;

/// GUESS: acquisition range of the acoustic seeker in metres for a target at or above
/// [`NOISY_SPEED`] (no figure in the data, the manual or our history notes). To be measured.
pub const SEEKER_RANGE: f64 = 500.0;
/// GUESS: half width of the seeker's cone around the torpedo's heading, radians.
pub const SEEKER_HALF_ANGLE: f64 = 30.0 * PI / 180.0;
/// Target speed at which the seeker hears a ship at full range (manual p. 52: practical only
/// against targets doing 12–15 kt or more; the lower figure). Slower ships are heard at
/// proportionally shorter range; a stopped ship not at all.
pub const NOISY_SPEED: f64 = 12.0 * KNOT;

/// The steering programme of one torpedo, fixed at launch. Distances in metres, angles in
/// radians (compass).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Program {
    /// Hold the gyro course.
    Straight,
    /// FaT ladder.
    Ladder {
        /// Run distance before the first turn.
        straight_run: f64,
        /// Leg length between turns.
        leg: f64,
        /// First turn to starboard (else port).
        starboard: bool,
    },
    /// LuT zig-zag advancing along `base`.
    Zigzag {
        /// Run distance before the first turn.
        straight_run: f64,
        /// Advance course (second gyro course, compass).
        base: f64,
        /// Leg length between turns.
        leg: f64,
        /// Angle of the legs to `base` (0..180°).
        angle: f64,
        /// First leg on the starboard side of `base` (else port).
        starboard: bool,
    },
    /// Acoustic homing.
    Homing {
        /// Run distance before the seeker is switched on.
        straight_run: f64,
    },
}

/// Progress through a programme ([`Steering::start`] at launch).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Steering {
    /// Programmed turns started so far.
    pub turns: u32,
    /// Remaining forced turn in radians (signed, positive = starboard); 0 = none.
    pub forced: f64,
    /// Run distance at which the next programmed turn starts (set when a turn ends).
    pub next_turn_at: f64,
    /// Unit the seeker is steering at.
    pub homing_on: Option<UnitId>,
}

impl Steering {
    /// The state at launch.
    pub fn start(program: &Program) -> Self {
        Self {
            turns: 0,
            forced: 0.0,
            next_turn_at: program.first_turn(),
            homing_on: None,
        }
    }
}

impl Program {
    /// Run distance of the first programmed turn (infinite for straight and homing runs).
    fn first_turn(&self) -> f64 {
        match *self {
            Program::Ladder { straight_run, .. } | Program::Zigzag { straight_run, .. } => {
                straight_run
            }
            _ => f64::INFINITY,
        }
    }

    /// Turn number `k` of the pattern from the held `course`: (new course, signed turn).
    fn turn(&self, k: u32, course: f64) -> (f64, f64) {
        let alternate = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
        match *self {
            Program::Ladder { starboard, .. } => {
                let side = if starboard { 1.0 } else { -1.0 };
                let angle = side * alternate * PI;
                (wrap_pi(course + angle), angle)
            }
            Program::Zigzag {
                base,
                angle,
                starboard,
                ..
            } => {
                let side = if starboard { 1.0 } else { -1.0 };
                let to = wrap_pi(base + side * alternate * angle);
                let turn = if k == 0 {
                    wrap_pi(to - course)
                } else {
                    2.0 * side * alternate * angle
                };
                (to, turn)
            }
            _ => (course, 0.0),
        }
    }

    /// Leg length after a turn.
    fn leg(&self) -> f64 {
        match *self {
            Program::Ladder { leg, .. } | Program::Zigzag { leg, .. } => leg,
            _ => f64::INFINITY,
        }
    }
}

/// A torpedo's sub-step as [`steer`] sees it.
#[derive(Debug, Clone, Copy)]
pub struct Step<'a> {
    /// The torpedo's body.
    pub body: &'a Body,
    /// The unit that fired it.
    pub shooter: UnitId,
    /// Run distance at the start of the step (m).
    pub travelled: f64,
    /// The pistol is armed (the seeker ignores the shooter until then).
    pub armed: bool,
    /// The units the seeker can home on.
    pub targets: &'a [Target],
}

/// The heading change of one sub-step of at most `limit` radians, updating the held
/// `course` and the programme state.
pub fn steer(
    program: &Program,
    steering: &mut Steering,
    course: &mut f64,
    step: &Step,
    limit: f64,
) -> f64 {
    let Step {
        body,
        shooter,
        travelled,
        armed,
        targets,
    } = *step;
    if steering.forced == 0.0 && travelled >= steering.next_turn_at {
        let (to, turn) = program.turn(steering.turns, *course);
        steering.turns += 1;
        steering.forced = turn;
        *course = to;
        if turn == 0.0 {
            steering.next_turn_at = travelled + program.leg();
        }
    }
    if steering.forced != 0.0 {
        let turn = steering.forced.clamp(-limit, limit);
        steering.forced -= turn;
        if steering.forced.abs() < 1e-12 {
            steering.forced = 0.0;
            steering.next_turn_at = travelled + program.leg();
        }
        return turn;
    }
    if let Program::Homing { straight_run } = *program
        && travelled >= straight_run
    {
        steering.homing_on = seek(body, shooter, armed, targets).map(|(id, bearing)| {
            *course = bearing;
            id
        });
    }
    wrap_pi(*course - body.heading).clamp(-limit, limit)
}

/// The loudest target the seeker hears: (unit, compass bearing). Heard if within the cone
/// and closer than `SEEKER_RANGE × min(1, speed / NOISY_SPEED)`; the best has the largest
/// ratio of that range to its distance. The shooter counts once the torpedo is armed.
pub fn seek(
    body: &Body,
    shooter: UnitId,
    armed: bool,
    targets: &[Target],
) -> Option<(UnitId, f64)> {
    let mut best: Option<(f64, UnitId, f64)> = None;
    for t in targets {
        if t.id == shooter && !armed {
            continue;
        }
        let heard = SEEKER_RANGE * (t.body.speed.abs() / NOISY_SPEED).min(1.0);
        let d: DVec3 = t.body.position - body.position;
        let dist = (d.x * d.x + d.z * d.z).sqrt();
        if heard <= 0.0 || dist > heard {
            continue;
        }
        let bearing = d.x.atan2(-d.z);
        if dist > 1e-6 && wrap_pi(bearing - body.heading).abs() > SEEKER_HALF_ANGLE {
            continue;
        }
        let score = heard / dist.max(1e-6);
        if best.is_none_or(|(s, _, _)| score > s) {
            best = Some((score, t.id, bearing));
        }
    }
    best.map(|(_, id, bearing)| (id, bearing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_turns_alternate() {
        let p = Program::Ladder {
            straight_run: 1000.0,
            leg: 800.0,
            starboard: true,
        };
        let (c0, t0) = p.turn(0, 0.0);
        assert!((t0 - PI).abs() < 1e-12 && (c0.abs() - PI).abs() < 1e-12);
        let (c1, t1) = p.turn(1, c0);
        assert!((t1 + PI).abs() < 1e-12 && c1.abs() < 1e-12);
    }

    #[test]
    fn zigzag_turns_through_base() {
        let p = Program::Zigzag {
            straight_run: 0.0,
            base: PI / 2.0,
            leg: 500.0,
            angle: PI / 4.0,
            starboard: false,
        };
        // From north: first leg at base − 45° = 45°.
        let (c0, t0) = p.turn(0, 0.0);
        assert!((c0 - PI / 4.0).abs() < 1e-12 && (t0 - PI / 4.0).abs() < 1e-12);
        // Then 90° to starboard onto 135°.
        let (c1, t1) = p.turn(1, c0);
        assert!((c1 - 3.0 * PI / 4.0).abs() < 1e-12 && (t1 - PI / 2.0).abs() < 1e-12);
    }

    #[test]
    fn seeker_hears_fast_ships_in_its_cone() {
        let torpedo = Body::default();
        let ship = |id, x: f64, z: f64, kn: f64| Target {
            id: UnitId(id),
            body: Body {
                position: DVec3::new(x, 0.0, z),
                speed: kn * KNOT,
                ..Body::default()
            },
            hull: super::super::run::Hull {
                length: 100.0,
                beam: 10.0,
                draught: 5.0,
                freeboard: 5.0,
            },
        };
        // Ahead at 400 m, 12 kt: heard. Abeam: outside the cone. Ahead at 400 m, 4 kt:
        // heard only within 167 m.
        let ahead = [ship(1, 50.0, -400.0, 12.0)];
        assert_eq!(
            seek(&torpedo, UnitId(0), true, &ahead).map(|s| s.0),
            Some(UnitId(1))
        );
        assert!(seek(&torpedo, UnitId(0), true, &[ship(1, 400.0, 0.0, 15.0)]).is_none());
        assert!(seek(&torpedo, UnitId(0), true, &[ship(1, 0.0, -400.0, 4.0)]).is_none());
        // The shooter only once armed.
        assert!(seek(&torpedo, UnitId(1), false, &ahead).is_none());
    }
}
