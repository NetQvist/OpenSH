//! The attack map's geometry (manual p. 19: the own boat, the contacts and the firing
//! solution as a red line; `notes/manual/attack-stations.md`): what the TDC believes and
//! would fire, in the plane as (east, north) metres like [`super::solve`]. The game draws
//! it on its chart; nothing here changes the state.
//!
//! - the boat (position, heading, speed) and the TDC's bearing line to the believed range;
//! - the believed target (position now, course, speed) and where it will be when the
//!   solution's torpedo arrives;
//! - per firing tube (the selected tube, or the salvo's tubes with their fan offsets) the
//!   torpedo's whole path as the simulation would run it: gyro turn, straight run and the
//!   FaT/LuT pattern with the TDC's pattern dials ([`torpedo_path`]);
//! - the boat's running torpedoes with their path ahead (sound torpedoes; the TDC knows
//!   nothing of failures).

use glam::{DVec2, DVec3};

use super::solve::{Launch, Solution, direction, plane};
use super::{fan_offset, launch};
use crate::state::{Body, ClassParams, SimState, UnitId, UnitKind};
use crate::weapons::{self, Faults, Steering, TorpedoParams, TorpedoRun, run};

/// Distance between the points of a plotted path (m).
pub const PATH_SPACING: f64 = 50.0;
/// Time step of the path prediction (s; 4 motion sub-steps each, as in the simulation).
const PATH_STEP: f64 = 1.0;

/// The believed target on the plot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetPlot {
    /// Believed position now.
    pub position: DVec2,
    /// Believed true course (compass radians).
    pub course: f64,
    /// Believed speed (m/s).
    pub speed: f64,
    /// Believed position when the selected tube's torpedo would arrive (the solution's hit
    /// point), if there is a solution.
    pub at_hit: Option<DVec2>,
}

/// One firing tube's shot on the plot.
#[derive(Debug, Clone, PartialEq)]
pub struct ShotPlot {
    /// Tube index.
    pub tube: u8,
    /// Fan offset of a salvo torpedo (radians; 0 for a single shot).
    pub offset: f64,
    /// The tube's solution (without the fan offset), if any.
    pub solution: Option<Solution>,
    /// Within the gyro limit and the speed setting's range.
    pub valid: bool,
    /// The torpedo's path from the tube mouth to the end of its range.
    pub path: Vec<DVec2>,
}

/// A running torpedo of the boat on the plot.
#[derive(Debug, Clone, PartialEq)]
pub struct RunningPlot {
    /// The torpedo.
    pub torpedo: UnitId,
    /// Where it is.
    pub position: DVec2,
    /// Its heading (compass radians).
    pub heading: f64,
    /// Its path ahead to the end of its range.
    pub ahead: Vec<DVec2>,
}

/// Everything the attack map draws for one boat.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackPlot {
    /// The boat's position.
    pub own_position: DVec2,
    /// The boat's heading (compass radians).
    pub own_heading: f64,
    /// The boat's speed (m/s).
    pub own_speed: f64,
    /// The TDC's bearing line: from the boat to the believed range along the bearing.
    pub bearing_line: (DVec2, DVec2),
    /// The believed target, if the TDC has target data (range > 0).
    pub target: Option<TargetPlot>,
    /// The tubes that would fire on `Fire`, in firing order.
    pub shots: Vec<ShotPlot>,
    /// The boat's running torpedoes.
    pub running: Vec<RunningPlot>,
}

/// The attack plot of a boat with a TDC (`None` otherwise).
pub fn attack_plot(state: &SimState, unit: UnitId) -> Option<AttackPlot> {
    let tdc = *state.tdc.get(unit)?;
    let own = state.bodies[unit.index()];
    let own_position = plane(own.position);
    let tubes = tdc.firing_tubes(state.weapons.tubes(unit).len());
    let n = tubes.len();
    let shots: Vec<ShotPlot> = tubes
        .into_iter()
        .enumerate()
        .filter_map(|(i, tube)| {
            let l = launch(state, unit, tube, tdc.speed_setting)?;
            let params = state.weapons.loaded(unit, tube)?.params;
            let offset = if tdc.salvo {
                fan_offset(i, n, tdc.spread)
            } else {
                0.0
            };
            let solution = tdc.solve(&own, &l);
            let course = solution.map_or(tdc.bearing, |s| s.course) + offset;
            let aim_run = solution
                .filter(|_| tdc.target_speed > 0.0 || tdc.range > 0.0)
                .map(|s| s.run_distance);
            Some(ShotPlot {
                tube,
                offset,
                solution,
                valid: solution.is_some_and(|s| s.gyro_ok && s.range_ok),
                path: torpedo_path(params, &l, course, &tdc.pattern, aim_run),
            })
        })
        .collect();
    let target = (tdc.range > 0.0).then(|| TargetPlot {
        position: own_position + direction(tdc.bearing) * tdc.range,
        course: tdc.target_course,
        speed: tdc.target_speed,
        at_hit: shots.first().and_then(|s| s.solution).map(|s| s.hit),
    });
    let running = state
        .ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Torpedo
        })
        .filter_map(|t| {
            let r = state.weapons.run(t).filter(|r| r.shooter == unit)?;
            let ClassParams::Torpedo(params) = &state.class_of(t).params else {
                return None;
            };
            let body = state.bodies[t.index()];
            let sound = TorpedoRun {
                faults: Faults::NONE,
                ejecting: 0.0,
                dated: 0,
                ..r.clone()
            };
            Some(RunningPlot {
                torpedo: t,
                position: plane(body.position),
                heading: body.heading,
                ahead: predict(params, body, sound),
            })
        })
        .collect();
    Some(AttackPlot {
        own_position,
        own_heading: own.heading,
        own_speed: own.speed,
        bearing_line: (
            own_position,
            own_position + direction(tdc.bearing) * tdc.range,
        ),
        target,
        shots,
        running,
    })
}

/// The path (points [`PATH_SPACING`] apart, first = the tube mouth, last = the end of the
/// range) of a torpedo of `params` leaving by `launch` for `course` with the pattern dials
/// `pattern` and the solution run `aim_run`, as the simulation would run it with nothing in
/// the way.
pub fn torpedo_path(
    params: &TorpedoParams,
    launch: &Launch,
    course: f64,
    pattern: &weapons::PatternSettings,
    aim_run: Option<f64>,
) -> Vec<DVec2> {
    let gyro = opensh_core::angle::wrap_pi(course - launch.heading)
        .clamp(-launch.max_gyro, launch.max_gyro);
    let program = weapons::program(
        &params.guidance,
        pattern,
        aim_run,
        launch.heading,
        launch.range,
    );
    let body = Body {
        position: DVec3::new(launch.origin.x, -params.default_depth, -launch.origin.y),
        heading: opensh_core::angle::wrap_pi(launch.heading),
        speed: launch.speed,
        ..Body::default()
    };
    let r = TorpedoRun {
        shooter: UnitId(u32::MAX),
        course: opensh_core::angle::wrap_pi(launch.heading + gyro),
        depth: params.default_depth,
        speed: launch.speed,
        range: launch.range,
        travelled: 0.0,
        program,
        steering: Steering::start(&program),
        pistol: weapons::Pistol::Impact,
        faults: Faults::NONE,
        ejecting: 0.0,
        dated: 0,
        magnetic_peak: 0.0,
        magnetic_on: None,
    };
    predict(params, body, r)
}

/// Runs a torpedo forward with no targets and samples its path.
fn predict(params: &TorpedoParams, mut body: Body, mut r: TorpedoRun) -> Vec<DVec2> {
    let mut out = vec![plane(body.position)];
    if r.speed <= 0.0 {
        return out;
    }
    let steps = ((r.range - r.travelled).max(0.0) / (r.speed * PATH_STEP)).ceil() as usize + 2;
    for _ in 0..steps {
        let outcome = run::advance(&mut body, &mut r, params, &[], None, (PATH_STEP, 4));
        let p = plane(body.position);
        let last = *out.last().unwrap_or(&p);
        let done = !matches!(outcome, run::Outcome::Running);
        if done || p.distance(last) >= PATH_SPACING {
            out.push(p);
        }
        if done {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;
    use crate::weapons::Guidance;

    fn launch() -> Launch {
        Launch {
            origin: DVec2::ZERO,
            heading: 0.0,
            turn_radius: 100.0,
            speed: 15.0,
            range: 3000.0,
            max_gyro: 135f64.to_radians(),
        }
    }

    #[test]
    fn straight_path_turns_then_runs_to_the_range() {
        let p = TorpedoParams::default();
        let path = torpedo_path(&p, &launch(), FRAC_PI_2, &Default::default(), None);
        let end = *path.last().unwrap();
        // 10 m straight, a quarter turn of the torpedo's turn radius, then east for the rest
        // (a few metres go into the dive to running depth and the stepped turn).
        let r = p.turn_radius;
        let straight = crate::weapons::GYRO_TURN_AFTER;
        assert!((end.y - (r + straight)).abs() < 5.0, "{end}");
        assert!(
            (end.x - (r + 3000.0 - r * FRAC_PI_2 - straight)).abs() < 5.0,
            "{end}"
        );
        assert!(
            path.windows(2)
                .all(|w| w[0].distance(w[1]) <= PATH_SPACING + 16.0)
        );
    }

    #[test]
    fn ladder_path_comes_back() {
        let p = TorpedoParams {
            guidance: Guidance::Pattern {
                legs: vec![800.0, 1600.0],
            },
            ..TorpedoParams::default()
        };
        let path = torpedo_path(&p, &launch(), 0.0, &Default::default(), Some(1000.0));
        let far = path.iter().map(|q| q.y).fold(f64::MIN, f64::max);
        let end = *path.last().unwrap();
        // After the straight run a 180° turn, half a leg back (400 m), a turn, a whole leg
        // out (800 m): the third turn reaches half a leg and one pattern turn radius past the
        // straight run (twoteam/behaviour_spec_two_team.md 2.20 (A)).
        let r = crate::weapons::run::PATTERN_TURN_RADIUS;
        assert!(
            (far - (1000.0 + 400.0 + r)).abs() < 10.0,
            "the ladder's far end: {far}"
        );
        // Back along the gyro course: the second turn's low point, half a leg and one radius
        // short of the straight run's end; the run ends in the third turn.
        let first = path.iter().position(|q| q.y > 1000.0).unwrap_or(0);
        let back = path[first..].iter().map(|q| q.y).fold(f64::MAX, f64::min);
        assert!(
            (back - (600.0 - r)).abs() < 10.0,
            "turned back along the gyro course: {back}"
        );
        assert!(end.y > 1000.0, "{end}");
    }
}
