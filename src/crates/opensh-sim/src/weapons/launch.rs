//! Launching: patterns, fire orders, doors, the shot itself and its faults (part of
//! [`super`]).

use super::*;

/// Hull box of a class from its physics hull dimensions.
pub(super) fn class_hull(class: &UnitClass) -> Option<Hull> {
    match &class.params {
        ClassParams::Ship(p) => Some(Hull::from_dims(&p.hull)),
        ClassParams::Submarine(p) => Some(Hull::from_dims(&p.ship.hull)),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => None,
    }
}

/// Straight run of a FaT in metres when neither the player nor the TDC sets one (the data
/// has none for FaT; the TDC normally sets the solution's run distance): the same 2500 m
/// as a LuT's ([`LUT_STRAIGHT_RUN`]).
pub const DEFAULT_STRAIGHT_RUN: f64 = 2500.0;
/// A LuT's straight run when none is set and its data leave `straight_run` unset (m;
/// twoteam/behaviour_spec_two_team.md 2.20 (A?)).
pub const LUT_STRAIGHT_RUN: f64 = 2500.0;
/// GUESS: LuT leg length in metres when none is set (the data has none for LuT; the FaT
/// data's short leg).
pub const DEFAULT_LEG: f64 = 800.0;
/// GUESS: LuT pattern angle when none is set: 90°, legs across the advance course.
pub const DEFAULT_PATTERN_ANGLE: f64 = std::f64::consts::FRAC_PI_2;

/// The pattern dials of the TDC (manual p. 20: Straight Run, Second Gyro Angle, Pattern
/// Leg, Pattern Angle; p. 52: FaT turn to port or starboard, legs 800 or 1600 m). Used by
/// pattern torpedoes only.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PatternSettings {
    /// Straight run in metres; `None` = automatic (the TDC solution's run distance, else
    /// the class's `straight_run`, else [`DEFAULT_STRAIGHT_RUN`]).
    pub straight_run: Option<f64>,
    /// Leg length in metres; `None` = the class's first `Ladder[].leg_length` (FaT) or
    /// [`DEFAULT_LEG`] (LuT). FaT legs snap to the nearest data leg.
    pub leg: Option<f64>,
    /// First turn (FaT) or first leg (LuT) to starboard; else port.
    pub starboard: bool,
    /// LuT advance course relative to the launch heading, radians (second gyro angle).
    pub second_gyro: f64,
    /// LuT angle of the legs to the advance course, radians (0..180°).
    pub angle: f64,
}

impl Default for PatternSettings {
    fn default() -> Self {
        Self {
            straight_run: None,
            leg: None,
            starboard: true,
            second_gyro: 0.0,
            angle: DEFAULT_PATTERN_ANGLE,
        }
    }
}

/// The programme of a torpedo class at launch. `aim_run` = the TDC solution's run
/// distance (the automatic straight run); `course` = the gyro course it runs after its gyro
/// turn; `range` = the speed setting's range.
///
/// Both pattern families run legs on either side of an advance course, and the first leg
/// after the straight run is the one of the two directions nearer the gyro course (the
/// shorter turn). A FaT's legs lie along the launch axis (ahead and astern of the tube), its
/// ladder advancing to the chosen side; a LuT's at the pattern angle either side of the
/// second gyro course (its side follows from the shorter turn alone).
pub fn program(
    guidance: &Guidance,
    settings: &PatternSettings,
    aim_run: Option<f64>,
    (launch_heading, course): (f64, f64),
    range: f64,
) -> Program {
    use opensh_core::angle::wrap_pi;
    use std::f64::consts::FRAC_PI_2;
    // The side (`starboard`) whose leg, `base` ± `angle`, lies nearer the gyro course.
    let nearer = |base: f64, angle: f64| {
        wrap_pi(base + angle - course).abs() <= wrap_pi(base - angle - course).abs()
    };
    let straight = |class: Option<f64>| {
        settings
            .straight_run
            .or(aim_run)
            .or(class)
            .unwrap_or(DEFAULT_STRAIGHT_RUN)
            .clamp(0.0, range)
    };
    match guidance {
        Guidance::Straight => Program::Straight,
        Guidance::Pattern { legs } => {
            let leg = match settings.leg {
                Some(want) => legs
                    .iter()
                    .copied()
                    .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
                    .unwrap_or(want),
                None => legs.first().copied().unwrap_or(DEFAULT_LEG),
            };
            // Legs ahead and astern along the launch axis, the ladder advancing square to it
            // on the chosen side (its turns between legs go that way).
            let side = if settings.starboard { 1.0 } else { -1.0 };
            let base = wrap_pi(launch_heading + side * FRAC_PI_2);
            Program::Zigzag {
                straight_run: straight(None),
                base,
                leg: leg.max(1.0),
                angle: FRAC_PI_2,
                starboard: nearer(base, FRAC_PI_2),
            }
        }
        Guidance::Programmed { straight_run } => {
            let base = wrap_pi(launch_heading + settings.second_gyro);
            let angle = settings.angle.clamp(0.0, std::f64::consts::PI);
            Program::Zigzag {
                straight_run: straight(Some(if *straight_run > 0.0 {
                    *straight_run
                } else {
                    LUT_STRAIGHT_RUN
                })),
                base,
                leg: settings.leg.unwrap_or(DEFAULT_LEG).max(1.0),
                angle,
                starboard: nearer(base, angle),
            }
        }
        // Homing after the larger of the data's straight run and 400 m (2.19 (A)).
        Guidance::Acoustic { straight_run } => Program::Homing {
            straight_run: straight_run.max(pattern::HOMING_START),
        },
    }
}

/// Applies a fire order: if the tube is loaded and the boat is shallow enough, spawns a
/// torpedo unit and emits [`SimEventKind::TorpedoFired`]. Pattern torpedoes use the
/// shooter's TDC pattern dials. Weapons-page orders (`Command::Weapons`) go to
/// [`stores::apply_command`]. Other orders are ignored.
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    if let Command::Weapons(command) = order.command {
        stores::apply_command(state, order.unit, command, events);
        return;
    }
    let Command::Fire {
        tube,
        course,
        depth,
        speed_setting,
    } = order.command
    else {
        return;
    };
    let (pattern, pistol) = state
        .tdc
        .get(order.unit)
        .map(|t| (t.pattern, t.pistol))
        .unwrap_or_default();
    let shot = Shot {
        tube,
        course,
        depth,
        speed_setting,
        pattern,
        aim_run: None,
        pistol,
    };
    fire(state, order.unit, &shot, events);
}

/// The boat's keel is below its `TorpLaunchMaxDepth` (`SubmarineParams::depths`): no
/// torpedo leaves and no tube door opens.
pub(crate) fn too_deep_to_launch(state: &SimState, unit: UnitId) -> bool {
    let body = state.bodies[unit.index()];
    matches!(
        &state.classes[state.units[unit.index()].class.0 as usize].params,
        ClassParams::Submarine(sub) if sub.keel_depth(&body) > sub.depths.torpedo_launch
    )
}

/// The refusal of a shot or a door order below the launch depth: "Too deep to launch
/// torpedoes, sir!" (the observer, 2026-12-13, screenshot).
pub(super) fn refuse_too_deep(state: &SimState, unit: UnitId, events: &mut Vec<SimEvent>) {
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::OrderRefused {
            unit,
            reason: crate::crew::CrewRefusal::TooDeepToLaunch,
        },
    });
}

/// Orders a tube's outer door open or shut ([`Door`]); only a loaded tube opens (an empty
/// tube or one being reloaded or unloaded stays shut: the observer, 2026-12-13), and below
/// the launch depth an open order is refused ([`refuse_too_deep`]).
pub(crate) fn order_door(
    state: &mut SimState,
    unit: UnitId,
    tube: u8,
    open: bool,
    events: &mut Vec<SimEvent>,
) {
    if open && too_deep_to_launch(state, unit) {
        refuse_too_deep(state, unit, events);
        return;
    }
    if let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index())
        && let Some(t) = l.tubes.get_mut(usize::from(tube))
    {
        t.door.open = open && t.loaded.is_some() && t.reloading.is_none();
    }
}

/// Orders a loaded tube's door open for a coming shot and returns the ticks until it is
/// fully open (0: open already, or the tube is empty: the shot will be ignored anyway).
/// The TDC times its shots with it so each torpedo leaves along a solution of its own
/// moment ([`Door`]).
pub(crate) fn open_for_shot(state: &mut SimState, unit: UnitId, tube: u8) -> u64 {
    let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) else {
        return 0;
    };
    let Some(t) = l.tubes.get_mut(usize::from(tube)) else {
        return 0;
    };
    if t.loaded.is_none() || t.reloading.is_some() {
        return 0;
    }
    t.door.open = true;
    t.door.ticks_to_open()
}

/// One torpedo launch ([`fire`]).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "Shot::blank")]
pub struct Shot {
    /// Tube index.
    pub tube: u8,
    /// Course after the gyro turn (compass radians).
    pub course: f64,
    /// Running depth in metres.
    pub depth: f64,
    /// Speed setting index.
    pub speed_setting: u8,
    /// Pattern dials.
    pub pattern: PatternSettings,
    /// Solution run distance (automatic straight run), if known.
    pub aim_run: Option<f64>,
    /// Pistol setting.
    pub pistol: Pistol,
}

/// Launches a torpedo: if the tube is loaded and the boat is shallow enough (else the
/// refusal, string 4527, `refuse_too_deep`) and its door is open,
/// spawns a torpedo unit, decides its failures ([`launch_faults`]), emits
/// [`SimEventKind::TorpedoFired`] and returns it. The torpedo slides out with the boat over
/// the eject time ([`TorpedoRun::ejecting`], the boat's `eject_time`, [`EJECT_SECONDS`] when
/// not set) and starts its run at its end; the door then shuts. With the door not fully open the shot is kept on the tube, the door
/// ordered open, and the torpedo leaves once it is (`Door`; `None` now).
pub fn fire(
    state: &mut SimState,
    shooter: UnitId,
    shot: &Shot,
    events: &mut Vec<SimEvent>,
) -> Option<UnitId> {
    let Shot {
        tube,
        course,
        depth,
        speed_setting,
        ..
    } = *shot;
    if state
        .weapons
        .launchers
        .get(shooter.index())
        .is_some_and(Option::is_some)
        && too_deep_to_launch(state, shooter)
    {
        tracing::debug!(?shooter, tube = shot.tube, "too deep to fire");
        refuse_too_deep(state, shooter, events);
        return None;
    }
    let body = state.bodies[shooter.index()];
    let realistic_reload = state.realism.realistic_reload;
    let unlimited = state.weapons.unlimited_torpedoes && state.units[shooter.index()].player;
    let today = super::flight::running_date(state).unwrap_or(0);
    let Some(Some(launcher)) = state.weapons.launchers.get_mut(shooter.index()) else {
        return None;
    };
    let t = launcher.tubes.get(tube as usize)?;
    let Some(kind) = t.loaded else {
        tracing::debug!(?shooter, tube, "fire order ignored: tube not loaded");
        return None;
    };
    let class = launcher.kinds[kind].clone();
    // The date the torpedo entered its tube sets its failures, arming distance and gyro
    // limit (B 2.6 (A)); a tube not yet stamped takes the running date.
    let entered = if t.loaded_on != 0 { t.loaded_on } else { today };
    let ClassParams::Torpedo(params) = &class.params else {
        return None;
    };
    let (speed, range) = params.setting(speed_setting)?;
    let stern = t.stern;
    let eject = launcher.eject_seconds;
    let door = &mut launcher.tubes[tube as usize].door;
    if !door.is_open() {
        // The door opens first; the shot waits for it (`flight::tick_launchers`).
        tracing::debug!(?shooter, tube, "shot waits for the tube's door");
        door.open = true;
        door.shot = Some(*shot);
        return None;
    }
    // The torpedo leaves; the door stays open while it does, then shuts.
    door.open = false;
    door.hold = eject;
    door.shot = None;
    launcher.tubes[tube as usize].loaded = None;
    if launcher.auto_loading {
        launcher.start_reload(tube as usize, realistic_reload);
    }
    if unlimited {
        // An endless stock: the fired torpedo's place is filled again (after the reload
        // took its own from the store, so the count never drops).
        stores::put_first_free(launcher.room(stern), kind);
    }

    let launch_heading = if stern {
        body.heading + std::f64::consts::PI
    } else {
        body.heading
    };
    let gyro = opensh_core::angle::wrap_pi(course - launch_heading).clamp(
        -params.gyro_limit_on(entered),
        params.gyro_limit_on(entered),
    );
    let dir = heading_vector(launch_heading);
    let (mut position, depth_below) = tube_start(state, shooter, &body, tube, stern, dir);
    // The torpedo lies in its tube with its nose at the muzzle; it slides out over the eject
    // time (`flight`), or is out at once when there is none.
    let length = params.length;
    let slid = if eject > 0.0 { 0.0 } else { length };
    position += dir * (slid - length / 2.0);
    position.y = depth_below;
    let torpedo_body = Body {
        position,
        heading: opensh_core::angle::wrap_pi(launch_heading),
        speed: if eject > 0.0 {
            super::flight::eject_velocity(&body, dir, length, eject).dot(dir)
        } else {
            speed
        },
        ..Body::default()
    };
    let program = program(
        &params.guidance,
        &shot.pattern,
        shot.aim_run,
        (launch_heading, launch_heading + gyro),
        range,
    );
    let mut run = TorpedoRun {
        shooter,
        course: opensh_core::angle::wrap_pi(launch_heading + gyro),
        depth: depth.clamp(MIN_RUNNING_DEPTH, MAX_RUNNING_DEPTH),
        speed,
        range,
        travelled: 0.0,
        program,
        steering: Steering::start(&program),
        pistol: shot.pistol,
        faults: Faults::NONE,
        ejecting: eject,
        dated: entered,
        magnetic_peak: 0.0,
        magnetic_on: None,
    };
    let class_id = torpedo_class_id(state, &class);
    let side = state.units[shooter.index()].side;
    let id = state.spawn(
        class.name.clone(),
        UnitKind::Torpedo,
        side,
        class_id,
        false,
        torpedo_body,
    );
    let date = (entered != 0).then_some(entered);
    run.faults = launch_faults_on(state, id, params, shot.pistol, range, date);
    let fired = failure_period_date(today, entered);
    run.faults.depth_error += wave_depth_fault_on(state, id, run.depth, shot.pistol, fired);
    run.depth += run.faults.depth_error;
    state.weapons.runs[id.index()] = Some(run);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::TorpedoFired {
            shooter,
            torpedo: id,
            tube,
            aimed: state.tdc.get(shooter).and_then(|t| t.lock),
        },
    });
    Some(id)
}

/// Where the nose of a torpedo in tube `tube` of `shooter` (hull `body`) lies: the tube's
/// mouth from the boat's model ([`opensh_sim` `SubmarineParams::tube_mouths`]), else the
/// hull's tip in the launch direction `dir`. Returns the point (horizontal part) and the
/// height `y` of the torpedo's axis there ([`TUBE_DEPTH`] below the boat's depth without a
/// mouth).
fn tube_start(
    state: &SimState,
    shooter: UnitId,
    body: &Body,
    tube: u8,
    stern: bool,
    dir: glam::DVec3,
) -> (glam::DVec3, f64) {
    let mouth = match &state.classes[state.units[shooter.index()].class.0 as usize].params {
        ClassParams::Submarine(sub) => sub.tube_mouths.get(usize::from(tube)).copied().flatten(),
        _ => None,
    };
    // A mouth on the wrong end for its tube (a model whose tube order differs) is not used.
    let mouth = mouth.filter(|m| (m[2] > 0.0) == stern);
    if let Some([x, y, z]) = mouth {
        let h = body.heading;
        let (fwd, right) = (heading_vector(h), glam::DVec3::new(h.cos(), 0.0, h.sin()));
        return (
            body.position + fwd * -z + right * x,
            (body.position.y + y).min(-MIN_MOUTH_DEPTH),
        );
    }
    let half_length = state.weapons.hulls[shooter.index()].map_or(0.0, |h| h.length / 2.0);
    (
        body.position + dir * half_length,
        -(body.depth().max(0.0) + TUBE_DEPTH),
    )
}

/// The shallowest a tube mouth counts as (m below the surface): a surfaced boat's mouth
/// lies under the water.
const MIN_MOUTH_DEPTH: f64 = 0.5;

/// The failures of a torpedo just spawned as `torpedo`: none without a mission date; else
/// rolled (from the seed, the tick and the torpedo) against
/// [`reliability::reliability`] for the date, the torpedo's type family and drive (a quarter
/// of the chances with the realism switch `DudTorpedoes` off), the premature hazard from
/// the sea figure ([`sea_figure`]) and the speed setting's `range` ([`Reliability::premature_hazard`]: a
/// hazard per metre of run, so a longer run is likelier to fire early).
pub fn launch_faults(
    state: &SimState,
    torpedo: UnitId,
    params: &TorpedoParams,
    pistol: Pistol,
    range: f64,
) -> Faults {
    launch_faults_on(state, torpedo, params, pistol, range, None)
}

/// [`launch_faults`] for a torpedo whose tube was loaded on `date` (`None`: the mission's).
pub fn launch_faults_on(
    state: &SimState,
    torpedo: UnitId,
    params: &TorpedoParams,
    pistol: Pistol,
    range: f64,
    date: Option<u32>,
) -> Faults {
    let Some(date) = date.or(state.weapons.config.date) else {
        return Faults::NONE;
    };
    let r = dated_reliability(state, date, params.family(), params.propulsion);
    let hazard = r.premature_hazard(sea_figure(state), range);
    let u: [f64; 6] = std::array::from_fn(|k| {
        roll(
            state.seed ^ (k as u64 + 1).wrapping_mul(0xA24B_AED4_963E_E407),
            state.tick.0,
            torpedo,
        )
    });
    Faults::roll(&r, pistol, hazard, params.arming_on(date), u)
}

/// The sea the pistols feel (m): the sea figure, the sea's mean rise or fall
/// (`sensors::detect::wave_figure`, the same figure as the escorts' waves term), of the
/// modelled sea, else of the sensors' environment's sea state.
pub(super) fn sea_figure(state: &SimState) -> f64 {
    use crate::sensors::detect;
    if state.sea.is_modelled() {
        detect::wave_figure(state.sea.significant_height())
    } else {
        detect::wave_figure_of(state.sensors.environment.sea_state)
    }
}

/// The failure chances on `date` of a torpedo of `family` and `propulsion`, a
/// quarter of them with `DudTorpedoes` off.
pub(super) fn dated_reliability(
    state: &SimState,
    date: u32,
    family: reliability::TorpedoFamily,
    propulsion: Propulsion,
) -> reliability::Reliability {
    let r = reliability::reliability(date, family, propulsion);
    if state.realism.dud_torpedoes {
        r
    } else {
        r.scaled(reliability::OPTION_OFF_SCALE)
    }
}

/// Extra running depth (m) of a torpedo set to `depth` and fired with `pistol` that fails
/// at firing under the packs' rule (`tuning::TorpedoTuning::launch_failure_chance`, with a
/// mission date and the data set's switch; not tied to `DudTorpedoes`): it then runs at
/// `tuning::WAVE_FAILURE_DEPTH`. 0 otherwise.
pub fn wave_depth_fault(state: &SimState, torpedo: UnitId, depth: f64, pistol: Pistol) -> f64 {
    wave_depth_fault_on(state, torpedo, depth, pistol, None)
}

/// The date that picks the packs' failure period at firing: the firing (running) date, or
/// the date the torpedo entered its tube without a running date (`None`: neither, the
/// mission's date then). The dated reliability keeps the tube-entry date.
fn failure_period_date(today: u32, entered: u32) -> Option<u32> {
    [today, entered].into_iter().find(|&d| d != 0)
}

/// [`wave_depth_fault`] for a torpedo fired on `date` (`None`: the mission's date).
pub fn wave_depth_fault_on(
    state: &SimState,
    torpedo: UnitId,
    depth: f64,
    pistol: Pistol,
    date: Option<u32>,
) -> f64 {
    let Some(date) = date.or(state.weapons.config.date) else {
        return 0.0;
    };
    let wind = state.sea.sea_state().map_or(0.0, |s| s.wind.speed);
    let chance =
        state
            .tuning
            .torpedo
            .launch_failure_chance(date, pistol == Pistol::Magnetic, depth, wind);
    let u = roll(state.seed ^ 0x5DEE_CE66_D1CE_4E5B, state.tick.0, torpedo);
    if u < chance {
        (crate::tuning::WAVE_FAILURE_DEPTH - depth).max(0.0)
    } else {
        0.0
    }
}

/// The registered class id of a torpedo class, adding it at its first use.
pub(super) fn torpedo_class_id(state: &mut SimState, class: &UnitClass) -> ClassId {
    let found = state.classes.iter().position(|c| {
        c.name == class.name
            && matches!(c.params, ClassParams::Torpedo(_))
            && c.model == class.model
    });
    match found {
        Some(i) => ClassId(i as u32),
        None => state.add_class(class.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    #[test]
    fn the_failure_period_at_firing_follows_the_firing_date() {
        let t = crate::tuning::TorpedoTuning {
            failure_periods: vec![
                crate::tuning::FailurePeriod {
                    from: 0,
                    impact_dud: 0.2,
                    magnetic_failure: 0.35,
                },
                crate::tuning::FailurePeriod {
                    from: 19400615,
                    impact_dud: 0.1,
                    magnetic_failure: 0.2,
                },
            ],
            wave_depth_failure: true,
        };
        // Loaded on 14 June 1940, fired on 16 June: the later period.
        let date = failure_period_date(19400616, 19400614).unwrap();
        assert_eq!(date, 19400616);
        assert_eq!(t.launch_failure_chance(date, false, 20.0, 0.0), 0.1);
        // No running date: the tube-entry date; neither: the mission's.
        assert_eq!(failure_period_date(0, 19400614), Some(19400614));
        assert_eq!(failure_period_date(0, 0), None);
    }

    #[test]
    fn a_fat_runs_2500_m_unset_and_ladders_along_the_launch_axis() {
        let fat = Guidance::Pattern {
            legs: vec![800.0, 1600.0],
        };
        let dials = PatternSettings::default();
        // Fired north, no dial and no solution: 2500 m straight, then legs north and south
        // advancing east (the starboard dial), the first leg the one nearer the gyro course.
        let ahead = program(&fat, &dials, None, (0.0, 0.0), 10_000.0);
        assert_eq!(DEFAULT_STRAIGHT_RUN, 2500.0);
        assert_eq!(
            ahead,
            Program::Zigzag {
                straight_run: 2500.0,
                base: FRAC_PI_2,
                leg: 800.0,
                angle: FRAC_PI_2,
                starboard: false,
            }
        );
        // A gyro course astern makes the first leg the one back along the axis.
        let astern = program(&fat, &dials, None, (0.0, PI), 10_000.0);
        assert!(matches!(
            astern,
            Program::Zigzag {
                starboard: true,
                ..
            }
        ));
        // The port dial advances the ladder west; the solution's run and the range bound it.
        let port = PatternSettings {
            starboard: false,
            ..dials
        };
        let p = program(&fat, &port, Some(1200.0), (0.0, 0.0), 1000.0);
        assert!(matches!(
            p,
            Program::Zigzag { straight_run, base, .. }
                if straight_run == 1000.0 && (base + FRAC_PI_2).abs() < 1e-12
        ));
    }

    #[test]
    fn a_luts_first_leg_is_the_one_nearer_its_gyro_course() {
        let lut = Guidance::Programmed { straight_run: 0.0 };
        let dials = PatternSettings {
            angle: FRAC_PI_4,
            ..PatternSettings::default()
        };
        // Legs at 45° either side of north: a gyro course of 30° turns onto 45°, of -30° onto
        // -45°, whatever the side dial says; no data run: 2500 m.
        let right = program(&lut, &dials, None, (0.0, 30f64.to_radians()), 10_000.0);
        assert_eq!(
            right,
            Program::Zigzag {
                straight_run: LUT_STRAIGHT_RUN,
                base: 0.0,
                leg: DEFAULT_LEG,
                angle: FRAC_PI_4,
                starboard: true,
            }
        );
        assert_eq!(LUT_STRAIGHT_RUN, 2500.0);
        let left = program(&lut, &dials, None, (0.0, -30f64.to_radians()), 10_000.0);
        assert!(matches!(
            left,
            Program::Zigzag {
                starboard: false,
                ..
            }
        ));
    }
}
