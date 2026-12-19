//! Torpedo run programmes (pure functions): the course a torpedo steers after its gyro turn,
//! by guidance family. Model: `documentation/simulation/weapons/firing-and-runs.md`, "Weapons" (Patterns, Homing).
//!
//! - [`Program::Straight`]: hold the gyro course.
//! - [`Program::Ladder`]: after the straight run a 180° turn to the chosen side, then legs
//!   of `leg` metres, each followed by a 180° turn to the other side. No longer built at
//!   launch (a FaT runs as a [`Program::Zigzag`] at 90°); kept so older saves still load.
//! - [`Program::Zigzag`] (LuT, `amun_LuTorpedo`, and FaT, `amun_FaTorpedo`): after the
//!   straight run a turn onto the nearer of `base ± angle`, then legs of `leg` metres
//!   alternating between the two, so the pattern advances along `base` (a LuT's second gyro
//!   course); `angle` = 90° is a ladder across `base` (a FaT's: its legs run ahead and astern
//!   along the launch axis, "rungs of a ladder", manual p. 52, advancing to the chosen side).
//!   The first leg after the straight run is half the set leg, the later ones whole, and the
//!   turns run on a circle of `run::PATTERN_TURN_RADIUS`.
//! - [`Program::Homing`] (acoustic, `amun_AcousticTorpedo`): after the straight run (at
//!   least [`HOMING_START`]) it listens every [`LISTEN_INTERVAL`] for the loudest ship
//!   ([`listen`]) and turns at its full rate towards that ship's side until the next listen
//!   (twoteam/behaviour_spec_two_team.md 2.19 (A)).

use std::f64::consts::PI;

use glam::DVec3;

use super::run::Target;
use crate::state::{Body, UnitId};
use opensh_core::angle::wrap_pi;

/// Homing starts after the larger of the torpedo's `straight_run` and this run distance (m;
/// twoteam/behaviour_spec_two_team.md 2.19 (A); the data hold 300 m in every set, so this
/// applies, A? as read).
pub const HOMING_START: f64 = 400.0;
/// The seeker listens this often (s; 2.19 (A)).
pub const LISTEN_INTERVAL: f64 = 2.0;
/// The distance at which a ship's loudness has fallen to half (m; 2.19 (A): the loudness ÷
/// (1 + (distance ÷ about 233 m)²)).
pub const HEARING_HALF: f64 = 233.0;
/// The distance is taken to a point this share of the ship's length aft of her centre
/// (2.19 (A?): about a fifth).
pub const SCREW_AFT: f64 = 0.2;
/// The aspect weight when the torpedo is right ahead of the ship (1 right astern; 2.19 (A)).
pub const AHEAD_OF_SHIP_WEIGHT: f64 = 0.2;
/// The bearing weight of a ship right astern of the torpedo (1 dead ahead; 2.19 (A)).
pub const ASTERN_OF_TORPEDO_WEIGHT: f64 = 0.1;
/// A ship is chosen only when its score exceeds this (2.19 (A)).
pub const LISTEN_THRESHOLD: f64 = 0.1;
/// A chosen ship within this angle of dead ahead leaves the heading as it is (rad; *ours*:
/// the item's "dead ahead" taken as a tenth of a degree).
pub const DEAD_AHEAD: f64 = 0.1 * PI / 180.0;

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
    /// Seconds to the seeker's next listen.
    #[serde(default)]
    pub listen_in: f64,
    /// The side the seeker turns to until its next listen (+1 starboard, −1 port, 0 none).
    #[serde(default)]
    pub homing_side: f64,
}

impl Steering {
    /// The state at launch.
    pub fn start(program: &Program) -> Self {
        Self {
            turns: 0,
            forced: 0.0,
            next_turn_at: program.first_turn(),
            homing_on: None,
            listen_in: 0.0,
            homing_side: 0.0,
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

    /// Leg length after programmed turn number `turns` (counted from 1): the first leg after
    /// the straight run is half the set leg, the later ones whole
    /// (twoteam/behaviour_spec_two_team.md 2.20 (A)).
    fn leg(&self, turns: u32) -> f64 {
        match *self {
            Program::Ladder { leg, .. } | Program::Zigzag { leg, .. } if turns <= 1 => leg / 2.0,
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
    /// Seconds of the sub-step.
    pub dt: f64,
    /// The most a pattern's turn between legs may turn in the sub-step (rad;
    /// `run::PATTERN_TURN_RADIUS`).
    pub pattern_limit: f64,
}

/// The heading change of one sub-step of at most `limit` radians (a pattern's turns at most
/// `step.pattern_limit`), updating the held `course` and the programme state.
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
        dt,
        pattern_limit,
    } = *step;
    if steering.forced == 0.0 && travelled >= steering.next_turn_at {
        let (to, turn) = program.turn(steering.turns, *course);
        steering.turns += 1;
        steering.forced = turn;
        *course = to;
        if turn == 0.0 {
            steering.next_turn_at = travelled + program.leg(steering.turns);
        }
    }
    if steering.forced != 0.0 {
        let turn = steering.forced.clamp(-pattern_limit, pattern_limit);
        steering.forced -= turn;
        if steering.forced.abs() < 1e-12 {
            steering.forced = 0.0;
            steering.next_turn_at = travelled + program.leg(steering.turns);
        }
        return turn;
    }
    if let Program::Homing { straight_run } = *program
        && travelled >= straight_run
    {
        steering.listen_in -= dt;
        if steering.listen_in <= 1e-9 {
            steering.listen_in += LISTEN_INTERVAL;
            steering.homing_on = listen(body, shooter, armed, targets);
            steering.homing_side = steering.homing_on.map_or(0.0, |id| {
                let t = targets
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| screw_point(&t.body, &t.hull));
                let rel = t.map_or(0.0, |p| {
                    let d = p - body.position;
                    wrap_pi(d.x.atan2(-d.z) - body.heading)
                });
                if rel.abs() < DEAD_AHEAD {
                    0.0
                } else {
                    rel.signum()
                }
            });
        }
        // Full rate towards the chosen ship's side; the gyro course follows the heading.
        let turn = steering.homing_side * limit;
        *course = wrap_pi(body.heading + turn);
        return turn;
    }
    wrap_pi(*course - body.heading).clamp(-limit, limit)
}

/// The loudness scale: a ship's steady loudness is v²(1 + v) ÷ this (v in m/s).
pub const LOUDNESS_SCALE: f64 = 67.4;
/// A ship or boat below this loudness is not heard at all (2.19 (A), round 9).
pub const LOUDNESS_FLOOR: f64 = 0.1;

/// The loudness of a ship or boat at `speed` m/s through the water
/// (twoteam/behaviour_spec_two_team.md 2.19 (A), round 9): her screws' present push against
/// her main engine's rating ÷ about 67, which at a steady speed is v²(1 + v) ÷ 67 (A? for
/// that steady figure; OpenSH takes it at every speed, so a ship gathering way is no louder
/// than one holding it): 0.1 at 3 kt, 1 a little over 7 kt, 7.7 at 15 kt; below
/// [`LOUDNESS_FLOOR`] silent. A boat counts the same, dived or surfaced. No noise key.
pub fn loudness(speed: f64) -> f64 {
    let v = speed.abs();
    let l = v * v * (1.0 + v) / LOUDNESS_SCALE;
    if l < LOUDNESS_FLOOR { 0.0 } else { l }
}

/// The point a seeker takes a ship's distance to: [`SCREW_AFT`] of her length aft of her
/// centre.
fn screw_point(body: &Body, hull: &super::run::Hull) -> DVec3 {
    body.position - body.forward() * (SCREW_AFT * hull.length)
}

/// The ship an acoustic seeker on `body` picks at a listen (twoteam/behaviour_spec_two_team.md
/// 2.19 (A)): the best score of loudness ÷ (1 + (distance ÷ [`HEARING_HALF`])²) × a weight from
/// 1 with the torpedo right astern of the ship to [`AHEAD_OF_SHIP_WEIGHT`] right ahead of her ×
/// a weight from 1 for a ship dead ahead of the torpedo to [`ASTERN_OF_TORPEDO_WEIGHT`] right
/// astern of it (both smooth half-cosines), if it exceeds [`LISTEN_THRESHOLD`]. No cone and no
/// fixed range; a stopped ship is silent. The shooter counts once the torpedo is armed.
pub fn listen(body: &Body, shooter: UnitId, armed: bool, targets: &[Target]) -> Option<UnitId> {
    let mut best: Option<(f64, UnitId)> = None;
    for t in targets {
        if t.id == shooter && !armed {
            continue;
        }
        let d = screw_point(&t.body, &t.hull) - body.position;
        let dist = d.x.hypot(d.z);
        let fall = 1.0 / (1.0 + (dist / HEARING_HALF).powi(2));
        // The torpedo as the ship sees it: 0 right ahead of her, π right astern.
        let from_ship = wrap_pi((-d.x).atan2(d.z) - t.body.heading).abs();
        let aspect =
            AHEAD_OF_SHIP_WEIGHT + (1.0 - AHEAD_OF_SHIP_WEIGHT) * (1.0 - from_ship.cos()) / 2.0;
        // The ship as the torpedo sees it: 0 dead ahead, π right astern.
        let off_bow = wrap_pi(d.x.atan2(-d.z) - body.heading).abs();
        let bearing = ASTERN_OF_TORPEDO_WEIGHT
            + (1.0 - ASTERN_OF_TORPEDO_WEIGHT) * (1.0 + off_bow.cos()) / 2.0;
        let score = t.loudness.max(0.0) * fall * aspect * bearing;
        if score > LISTEN_THRESHOLD && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, t.id));
        }
    }
    best.map(|(_, id)| id)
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
    fn seeker_picks_the_loud_ship_by_distance_and_aspect() {
        let torpedo = Body::default();
        let ship = |id, x: f64, z: f64, heading: f64, loudness: f64| Target {
            id: UnitId(id),
            body: Body {
                position: DVec3::new(x, 0.0, z),
                heading,
                ..Body::default()
            },
            hull: super::super::run::Hull {
                length: 100.0,
                beam: 10.0,
                draught: 5.0,
                freeboard: 5.0,
            },
            loudness,
            part: None,
        };
        // Dead ahead 300 m, heading away (the torpedo astern of her): heard at full engines.
        let away = ship(1, 0.0, -320.0, 0.0, 1.0);
        assert_eq!(listen(&torpedo, UnitId(0), true, &[away]), Some(UnitId(1)));
        // The same ship stopped is silent; far off (2 km) she is too faint.
        assert_eq!(
            listen(&torpedo, UnitId(0), true, &[ship(1, 0.0, -320.0, 0.0, 0.0)]),
            None
        );
        assert_eq!(
            listen(
                &torpedo,
                UnitId(0),
                true,
                &[ship(1, 0.0, -2000.0, 0.0, 1.0)]
            ),
            None
        );
        // Abeam is heard too (no cone), but a ship astern of the torpedo scores less.
        let abeam = ship(2, 300.0, 20.0, PI / 2.0, 1.0);
        assert_eq!(listen(&torpedo, UnitId(0), true, &[abeam]), Some(UnitId(2)));
        let behind = ship(3, 0.0, 300.0, PI, 1.0);
        assert_eq!(
            listen(&torpedo, UnitId(0), true, &[behind, away]),
            Some(UnitId(1))
        );
        // The shooter only once armed.
        assert_eq!(listen(&torpedo, UnitId(1), false, &[away]), None);
    }

    #[test]
    fn loudness_follows_the_steady_push() {
        let kt = 1852.0 / 3600.0;
        assert_eq!(loudness(2.5 * kt), 0.0);
        assert!(
            (loudness(15.0 * kt) - 7.7).abs() < 0.1,
            "{}",
            loudness(15.0 * kt)
        );
        assert!(
            (loudness(7.2 * kt) - 1.0).abs() < 0.1,
            "{}",
            loudness(7.2 * kt)
        );
    }

    #[test]
    fn loudness_is_the_push_over_67_4() {
        // 10 m/s: 100 × 11 / 67.4.
        assert_eq!(LOUDNESS_SCALE, 67.4);
        assert!((loudness(10.0) - 1100.0 / 67.4).abs() < 1e-12);
        // 1.607 m/s pushes 6.73: under the floor at 67.4 (over it at 67); 1.61 m/s is heard.
        assert_eq!(loudness(1.607), 0.0);
        assert!((loudness(1.61) - 1.61 * 1.61 * 2.61 / 67.4).abs() < 1e-12);
    }

    #[test]
    fn first_leg_is_half() {
        let p = Program::Ladder {
            straight_run: 1000.0,
            leg: 800.0,
            starboard: true,
        };
        assert_eq!(p.leg(1), 400.0);
        assert_eq!(p.leg(2), 800.0);
    }
}
