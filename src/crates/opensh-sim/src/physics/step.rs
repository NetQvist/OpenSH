//! The per-tick motion of ships and submarines: engines and drive mode, snorkel, steering,
//! heel and the position update (part of [`super`]).

use super::*;

pub(super) fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
    let handling = Handling::for_ship(p);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.astern = handling.machinery.astern_factor();
    dynamics.turn_drag = handling.turn_drag;
    let ratio = handling.machinery.static_thrust_ratio();
    if ratio > 1.0 {
        dynamics.bollard = dynamics.max_speed / ratio;
    }
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // The master's heavy-weather limit (`heavy_weather`); the order itself stands.
    let held = super::heavy_weather::limit_order(&p.telegraph, p.max_speed(), row);
    step_engine(
        &p.telegraph,
        &dynamics,
        Plant {
            machinery: handling.machinery,
            power_ramp: handling::power_ramp(p),
            step_share: 1.0,
        },
        p.max_speed(),
        p.hull.length,
        row,
        body,
    );
    if let Some(ordered) = held {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    step_steering(&handling, p.hull.length, false, row, body, hurt.steering);
    // Surface ships have no heave here: height belongs to damage (flooding, sinking).
    advance(body, false);
    if !(hurt.sinking || hurt.flooding) {
        body.pitch = model::lag(body.pitch, 0.0, model::PITCH_TAU, DT);
        let steady = handling.steady_rate(row.helm.rudder, body.speed, p.hull.length, false);
        match row.waves.response {
            Some(r) => step_ship_heel(body, &r, p.hull.draught, steady),
            None => step_heel(body, false),
        }
    }
}

/// Heel of a surface ship in a turn: outward `atan(u·r·(KG − T/2)/(g·GM))` (the centrifugal
/// force at G against the water's pull at half draught; standard ship theory,
/// `documentation/simulation/physics-review-ships.md` item 6), with a brief inward heel while the rudder force leads
/// the turn: −0.2 × the heel of the rate still to come *(guess)*. Lag [`model::ROLL_TAU`],
/// at most [`model::MAX_SHIP_HEEL`].
pub(super) fn step_ship_heel(body: &mut Body, hull: &HullResponse, draught: f64, steady_rate: f64) {
    let lever = (hull.kg - 0.5 * draught).max(0.0) / (model::G * hull.gm.max(1e-3));
    let heel = |rate: f64| (body.speed * rate * lever).atan();
    let outward = heel(body.turn_rate);
    let inward = model::INWARD_HEEL * heel(steady_rate - body.turn_rate);
    // Positive roll = starboard down; a starboard turn heels the ship to port (outward).
    let target = (-(outward - inward)).clamp(-model::MAX_SHIP_HEEL, model::MAX_SHIP_HEEL);
    body.roll = model::lag(body.roll, target, model::ROLL_TAU, DT);
}

pub(super) fn step_submarine(p: &SubmarineParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    let ship = &p.ship;
    let surfaced = SubmarineParams::surfaced(body);
    step_snorkel(p, row, body, surfaced, hurt.snorkel, hurt.no_fuel);
    let drive = drive_mode(p, row, body, &hurt, surfaced);
    let Drive {
        diesel_drive,
        max_speed,
        ..
    } = drive;
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));

    // Engines: diesels on the surface, electric motors below (no thrust on a flat battery);
    // on the snorkel the diesels drive (the submerged hull's drag, at most 6 kt).
    let immersion = screw_immersion(p, row, body);
    let dynamics = submarine_dynamics(p, row, &hurt, &drive, immersion);
    let h = &p.handling;
    // In a wind that restricts the snorkel to slow (`Tuning::snorkel_wind`) the engine
    // room answers at most Ahead Slow while snorkelling; the order itself stands. Rigged
    // for silent running Ahead Slow is the most either way (the stock manual, p. 29; a
    // crash dive excepted, *ours*): an order above it (a speed order) is answered at Ahead
    // Slow or Slow Astern (`orders::silent_orders` rings the telegraph down).
    let mut capped = None;
    let wind_cap = row.snorkelling && hurt.snorkel == SnorkelLimit::Slow;
    let silent_cap = hurt.silent && !row.crash;
    if (wind_cap || silent_cap) && row.telegraph_ordered {
        let wanted = match row.helm.ordered_speed {
            Some(v) => speed_fraction(&ship.telegraph, v, max_speed),
            None => ship.telegraph.fraction(row.helm.telegraph),
        };
        let astern = ship.telegraph.fraction(EngineOrder::SlowAstern);
        let cap = if wanted > ship.telegraph.fraction(EngineOrder::Slow) {
            Some(EngineOrder::Slow)
        } else {
            (silent_cap && wanted < astern).then_some(EngineOrder::SlowAstern)
        };
        if let Some(cap) = cap {
            capped = Some((row.helm.telegraph, row.helm.ordered_speed));
            row.helm.telegraph = cap;
            row.helm.ordered_speed = None;
        }
    }
    // A crash dive rings flank, yet on the diesels until the changeover she only keeps the
    // way she had (observed: a VIIC crash-diving from 10 kn reads 10, 10, 9, 7 kn every
    // 5 s, `notes/observed/handling/diving.md`); the flank is there when the motors engage.
    let mut held = None;
    if row.crash && row.diesel_dive && capped.is_none() {
        held = Some((row.helm.telegraph, row.helm.ordered_speed));
        row.helm.ordered_speed = Some(body.speed.max(0.0).min(row.throttle.max(0.0) * max_speed));
    }
    step_engine(
        &ship.telegraph,
        &dynamics,
        Plant {
            machinery: Machinery::Submarine,
            // The electric motors raise their power gradually; the diesels at once.
            power_ramp: (!(diesel_drive || row.snorkelling)).then_some(model::MOTOR_POWER_RAMP),
            step_share: model::STEADY_SPEED_SHARE,
        },
        max_speed,
        ship.hull.length,
        row,
        body,
    );
    if let Some(ordered) = capped.or(held) {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    row.diesels = diesel_drive || row.snorkelling;
    // The shafts follow the plant's power at the throttle a second behind: they wind down
    // as the diesels fade and stand still while nothing drives her (the observer,
    // 2026-12-14); flat battery: nothing.
    let rated = p.rated_rpm(row.diesels);
    let shaft_power = if dynamics.max_speed > 0.0 {
        drive.power
    } else {
        0.0
    };
    let target = row.throttle.clamp(-1.0, 1.0) * shaft_power * rated;
    row.shaft_rpm = model::lag(row.shaft_rpm, target, dive::SHAFT_TAU, DT);
    // Fully submerged the boat goes back to recharge mode, so she surfaces on it.
    if !surfaced && !row.snorkelling {
        row.standard_propulsion = false;
    }
    let charging = row.diesels && !row.standard_propulsion;
    // The battery drains from the moment the motors are engaged.
    step_battery(
        p,
        row,
        row.diesels,
        charging,
        hurt.battery_drain && row.motors,
        hurt.boost.battery * hurt.battery_health.max(model::MIN_BATTERY_HEALTH),
    );
    // The screws' wash over the rudder and the stern planes (the observer, 2026-12-12):
    // none from screws without power or out of the water.
    let wash = model::wash_speed(row.throttle * dynamics.thrust_share, dynamics.max_speed);
    let handling = h.turning(ship.max_rudder, body.speed, wash);
    step_steering(
        &handling,
        ship.hull.length,
        !surfaced,
        row,
        body,
        hurt.steering,
    );
    if hurt.sinking {
        // Damage drives a sinking boat's depth and attitude.
        advance(body, false);
        return;
    }

    step_vertical(p, row, body, hurt, wash);
    step_heel(body, !SubmarineParams::surfaced(body));
}

/// What drives a submarine this tick ([`drive_mode`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Drive {
    /// The diesels are engaged (surfaced, or still in the first seconds below `SurfaceDepth`):
    /// their dynamics (the surfaced hull's drag), their fuel, their sound.
    diesel_drive: bool,
    /// The motors (or the coast during the wait) against the surfaced hull's drag: the hull
    /// still afloat off the diesels ([`surfaced_motor_speed`]).
    afloat_motors: bool,
    /// Nothing engaged (the wait before the motors): the share of the hull from the deck to
    /// the tower top under water (0..1), blending her drag from the surfaced to the
    /// submerged hull's.
    coast: Option<f64>,
    /// Share of the engaged plant's power available (0..1): the diesels fading as she goes
    /// under ([`dive::diesel_power`]), 0 with nothing engaged, 1 otherwise.
    power: f64,
    /// The plant's undamaged top speed (m/s).
    max_speed: f64,
}

/// Diesels or motors ([`dive::step_changeover`]): the clock runs while the keel is below
/// the boat's `SurfaceDepth`; the diesels fade over its first [`dive::DIESEL_FADE`], stay
/// engaged with no power until she counts as fully submerged ([`dive::SUBMERGE_TIME`]),
/// then nothing drives her for [`dive::MOTOR_WAIT`] before the motors are engaged at the
/// telegraph's setting; surfacing, the motors drive until she counts as fully surfaced,
/// then the diesels at once. Dry tanks put the motors on (also on the surfaced hull); a
/// boat without motors runs her diesels surfaced. And the top speed of the drive.
pub(super) fn drive_mode(
    p: &SubmarineParams,
    row: &mut Row,
    body: &Body,
    hurt: &Hurt,
    surfaced: bool,
) -> Drive {
    let ship = &p.ship;
    let has_motors = p.electric.max_speed > 0.0;
    // Past `SurfaceDepth`: in the original the gauge reads about `SurfaceDepth` surfaced
    // (the observer, 2026-12-14: why a VIIC's reads about 6 m), so passing it going down is
    // leaving the surfaced trim; ours reads the model's draught surfaced (`Depths::keel`),
    // so in a dive the clock runs once she is deeper than her surfaced trim
    // ([`SubmarineParams::surfaced`]). Otherwise (coming up, or no dive ordered) she
    // counts as above it within [`dive::RESTART_DIP`] of the trim, so riding low while
    // the tanks are still being blown does not run it (*our reading*).
    let going_down =
        row.crash || (row.flood > 0.0 && row.helm.ordered_depth > p.depths.surface + 0.5);
    let below = if going_down {
        !surfaced
    } else {
        body.depth() > model::SURFACED_TOLERANCE + dive::RESTART_DIP
    };
    if row.under_clock < 0.0 {
        // Spawned (or loaded from a save without the changeover): settled as she lies.
        row.under_clock = if below { dive::SUBMERGE_TIME } else { 0.0 };
        row.motors = below && has_motors;
        row.motor_wait = 0.0;
    }
    dive::step_changeover(
        &mut row.under_clock,
        &mut row.motors,
        &mut row.motor_wait,
        below,
        DT,
    );
    if !has_motors {
        row.motors = false;
    } else if hurt.no_fuel {
        // Dry tanks: the motors drive (`supplies`).
        row.motors = true;
    }
    let diesel_drive = if has_motors {
        !row.motors && row.under_clock < dive::SUBMERGE_TIME
    } else {
        surfaced
    };
    let power = if row.snorkelling || row.motors || (diesel_drive && !has_motors) {
        1.0
    } else if diesel_drive {
        dive::diesel_power(row.under_clock)
    } else {
        0.0
    };
    // A dive from the surface still on the diesels (a crash dive holds her way meanwhile).
    row.diesel_dive = diesel_drive && has_motors && going_down;
    let afloat = body.depth() < vertical::AWASH_DEPTH;
    let afloat_motors = row.motors && !row.snorkelling && afloat && has_motors;
    // Nothing engaged (the wait): she coasts on the drag of the hull as far as it is under,
    // the surfaced hull's with the deck out to the submerged hull's with the tower under.
    let coast = !diesel_drive && !row.motors && !row.snorkelling && has_motors;
    let tower = p.tower_height().max(vertical::AWASH_DEPTH + 0.1);
    let under =
        ((body.depth() - vertical::AWASH_DEPTH) / (tower - vertical::AWASH_DEPTH)).clamp(0.0, 1.0);
    let max_speed = if diesel_drive {
        ship.max_speed()
    } else if afloat_motors {
        surfaced_motor_speed(p)
    } else if row.snorkelling {
        p.electric.max_speed.min(vertical::SNORKEL_MAX_SPEED)
    } else {
        p.electric.max_speed
    };
    Drive {
        diesel_drive,
        afloat_motors,
        coast: coast.then_some(under),
        power,
        max_speed,
    }
}

/// Share of the screws' disc under water (0..1): the hub's height against the water at the
/// stern (the midship surface and its slope, `waves::WaveView`), over the blade's reach
/// (`SubmarineParams::screw_radius`, else [`vertical::SCREW_COVER`]). A screw out of the
/// water gives no push (the observer, 2026-12-14: the stern lifting in a heavy sea). 1
/// without the screws' place in the model.
pub(super) fn screw_immersion(p: &SubmarineParams, row: &Row, body: &Body) -> f64 {
    let Some([aft, height]) = p.screws else {
        return 1.0;
    };
    let view = row.waves.view();
    let pitch = body.pitch + view.pose.pitch;
    let hub = body.position.y + view.pose.heave + height * pitch.cos() - aft * pitch.sin();
    let water = if view.active {
        view.surface - aft * view.slope.tan()
    } else {
        0.0
    };
    let reach = p
        .screw_radius
        .filter(|r| *r > 0.0)
        .unwrap_or(vertical::SCREW_COVER);
    ((water - hub + reach) / (2.0 * reach)).clamp(0.0, 1.0)
}

/// The speed dynamics of the drive: the diesels (the surfaced hull's drag), the surfaced
/// hull on the motors or the motors submerged; the thrust at the plant's power share and
/// the screws' immersion; no thrust on a flat battery; damage, the diesel upgrade and the
/// bollard pull.
pub(super) fn submarine_dynamics(
    p: &SubmarineParams,
    row: &Row,
    hurt: &Hurt,
    drive: &Drive,
    immersion: f64,
) -> SpeedDynamics {
    let ship = &p.ship;
    let Drive {
        diesel_drive,
        afloat_motors,
        coast,
        power,
        max_speed,
    } = *drive;
    let h = &p.handling;
    // The surfaced hull's drag (the diesels' dynamics).
    let surfaced_hull = || {
        let mut d = SpeedDynamics::new(&ship.propulsion, ship.mass);
        d.kappa *= model::SURFACED_DRAG;
        d.lambda = d.kappa * model::SURFACED_LOW_SPEED_DRAG;
        d
    };
    let mut dynamics = if afloat_motors {
        SpeedDynamics::new(
            &Propulsion {
                max_speed,
                ..p.electric
            },
            ship.mass,
        )
    } else if diesel_drive {
        // The surfaced hull drags more than the power implies (the observed coast).
        surfaced_hull()
    } else {
        let mut d = SpeedDynamics::new(
            &p.electric,
            p.submerged_mass.max(ship.mass) * model::FREE_FLOODING_MASS,
        );
        d.kappa *= h.submerged_drag;
        d.lambda *= h.submerged_drag;
        // The planes put over to dive or rise take way off ([`dive::PLANE_DRAG`]).
        let planes = (row.planes[0].abs() * row.bow_out.clamp(0.0, 1.0)).max(row.planes[1].abs())
            / MAX_PLANE_ANGLE;
        let ordered = row.throttle.abs() * d.max_speed;
        if ordered > 0.0 {
            d.max_speed *= dive::plane_drag_speed(ordered, planes) / ordered;
        }
        if let Some(k) = coast {
            let s = surfaced_hull();
            d.kappa = s.kappa + (d.kappa - s.kappa) * k;
            d.lambda = s.lambda + (d.lambda - s.lambda) * k;
        }
        d
    };
    if row.snorkelling {
        dynamics.max_speed = max_speed;
    } else if !diesel_drive {
        // The usable motor power falls with the charge (twoteam/behaviour_spec_two_team.md
        // 1.1 (A)); a flat battery gives none. Only with limited batteries.
        if row.battery <= 0.0 {
            dynamics.max_speed = 0.0;
        } else if hurt.battery_drain {
            dynamics.max_speed *= model::battery_speed_factor(row.battery);
        }
    }
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // A diesel upgrade (`SpeedBoost`) raises the diesels' top speed, not the snorkel's.
    if diesel_drive {
        dynamics.max_speed *= hurt.boost.diesel_speed;
    }
    dynamics.astern_speed = handling::SUBMARINE_ASTERN_SPEED;
    if diesel_drive {
        dynamics.bollard = h.surfaced_bollard;
        dynamics.bollard_follows_order = true;
        dynamics.thrust_exponent = model::SURFACED_THRUST_EXPONENT;
    } else {
        dynamics.bollard = h.submerged_bollard;
    }
    dynamics.thrust_share = power * immersion;
    dynamics
}

/// Steady speed of the motors driving the surfaced hull (m/s): the diesels' flank speed ×
/// ∛(motor power / diesel power), the surfaced hull's drag being the one the diesels' data
/// implies; the electric flank speed without power data. Observed by an agent playing the
/// original stock game (2026-12-12): after a crash-dive order from flank the speed falls at
/// once while the boat is still on the surface, a Type IXC from 18 to 10-11 kt in 30 s
/// (this law: 11.2 kt), a Type IIA from 13 to 8 kt in 20 s (10.4 kt), then lower as she goes
/// under.
pub fn surfaced_motor_speed(p: &SubmarineParams) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    if d.power > 0.0 && e.power > 0.0 && d.max_speed > 0.0 {
        (d.max_speed * (e.power / d.power).cbrt()).min(d.max_speed)
    } else {
        e.max_speed
    }
}

/// The snorkel: up when ordered, the keel at most [`vertical::SNORKEL_DEPTH_MARGIN`] below
/// the class's snorkel depth and at most [`vertical::SNORKEL_MAX_SPEED`]; the head valve
/// shuts while the water at midship covers the head (its height above the calm sea at the
/// snorkel depth is [`vertical::SNORKEL_HEAD`]), and after
/// [`vertical::SNORKEL_SHUT_TIME`] shut the diesels stop until it opens.
///
/// `limit`: in a wind above the data set's limit (`Tuning::snorkel_wind`) the snorkel
/// cannot be used; `no_fuel`: with dry tanks the diesels cannot run on it.
pub(super) fn step_snorkel(
    p: &SubmarineParams,
    row: &mut Row,
    body: &Body,
    surfaced: bool,
    limit: SnorkelLimit,
    no_fuel: bool,
) {
    let usable = row.snorkel_ordered
        && !no_fuel
        && limit != SnorkelLimit::Closed
        && !surfaced
        && p.keel_depth(body) <= p.depths.snorkel + vertical::SNORKEL_DEPTH_MARGIN
        && body.speed.abs() <= vertical::SNORKEL_MAX_SPEED + 0.05;
    if !usable {
        row.snorkelling = false;
        row.valve_shut = 0.0;
        return;
    }
    let view = row.waves.view();
    let head = body.position.y
        + view.pose.heave
        + p.depths.reference_depth(p.depths.snorkel)
        + vertical::SNORKEL_HEAD;
    let water = if view.active { view.surface } else { 0.0 };
    if water > head {
        row.valve_shut += DT;
    } else {
        row.valve_shut = 0.0;
    }
    row.snorkelling = row.valve_shut < vertical::SNORKEL_SHUT_TIME;
}

/// Rudder (helmsman or held angle, rate-limited at `rate_factor` × the handling's rate:
/// steering crew × rudder health) and turn rate (submerged: the submerged gain law).
pub(super) fn step_steering(
    h: &Handling,
    length: f64,
    submerged: bool,
    row: &mut Row,
    body: &mut Body,
    rate_factor: f64,
) {
    if let Some(course) = row.helm.ordered_course {
        let error = model::angle_diff(course, body.heading);
        row.rudder_order = h.helm_rudder(error, body.turn_rate, body.speed, length, submerged);
    }
    let order = row.rudder_order.clamp(-h.max_rudder, h.max_rudder);
    row.helm.rudder = model::approach(
        row.helm.rudder,
        order,
        h.rudder_rate * rate_factor.max(0.0) * DT,
    );
    body.turn_rate = h.yaw_step(
        body.turn_rate,
        row.helm.rudder,
        body.speed,
        length,
        submerged,
        DT,
    );
}

/// Moves the reference point along the heading and turns (and up/down if `vertical`).
pub(super) fn advance(body: &mut Body, vertical: bool) {
    body.heading = opensh_core::angle::wrap_tau(body.heading + body.turn_rate * DT);
    let forward = body.forward();
    body.position.x += forward.x * body.speed * DT;
    body.position.z += forward.z * body.speed * DT;
    if vertical {
        body.position.y += body.vertical_speed * DT;
    }
}

/// Cosmetic heel in a turn: outward on the surface, inward submerged (the tower acts as a
/// keel).
pub(super) fn step_heel(body: &mut Body, submerged: bool) {
    let lateral = body.speed * body.turn_rate / model::G;
    let sign = if submerged { 1.0 } else { -1.0 };
    let target = (sign * model::HEEL_GAIN * lateral).clamp(-model::MAX_ROLL, model::MAX_ROLL);
    body.roll = model::lag(body.roll, target, model::ROLL_TAU, DT);
}
