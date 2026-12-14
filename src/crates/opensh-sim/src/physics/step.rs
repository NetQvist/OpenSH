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
        on_diesels,
        on_motors,
        diesel_drive,
        surfaced_motors,
        dive_motors,
        max_speed,
    } = drive;
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));

    // Engines: diesels on the surface, electric motors below (no thrust on a flat battery);
    // on the snorkel the diesels drive (the submerged hull's drag, at most 6 kt).
    let dynamics = submarine_dynamics(p, row, &hurt, &drive);
    let h = &p.handling;
    // In a wind that restricts the snorkel to slow (`Tuning::snorkel_wind`) the engine
    // room answers at most Ahead Slow while snorkelling; the order itself stands.
    let mut capped = None;
    if row.snorkelling && hurt.snorkel == SnorkelLimit::Slow && row.telegraph_ordered {
        let wanted = match row.helm.ordered_speed {
            Some(v) => speed_fraction(&ship.telegraph, v, max_speed),
            None => ship.telegraph.fraction(row.helm.telegraph),
        };
        if wanted > ship.telegraph.fraction(EngineOrder::Slow) {
            capped = Some((row.helm.telegraph, row.helm.ordered_speed));
            row.helm.telegraph = EngineOrder::Slow;
            row.helm.ordered_speed = None;
        }
    }
    // A crash dive rings flank, yet on the diesels until the changeover she only keeps the
    // way she had (observed: a VIIC crash-diving from 10 kn reads 10, 10, 9, 7 kn every
    // 5 s, `notes/observed/handling/diving.md`).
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
            power_ramp: (surfaced_motors || dive_motors || !(diesel_drive || row.snorkelling))
                .then_some(model::MOTOR_POWER_RAMP),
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
    row.diesels = (on_diesels && !on_motors) || row.snorkelling;
    // Fully submerged the boat goes back to recharge mode, so she surfaces on it.
    if !surfaced && !row.snorkelling {
        row.standard_propulsion = false;
    }
    let charging = row.diesels && !row.standard_propulsion;
    step_battery(
        p,
        row,
        row.diesels,
        charging,
        hurt.battery_drain,
        hurt.boost.battery,
    );
    // The screws' wash over the rudder and the stern planes (the observer, 2026-12-12).
    let wash = model::wash_speed(row.throttle, dynamics.max_speed);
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
    /// The diesels run (surfaced once restarted, or still in a dive from the surface).
    on_diesels: bool,
    /// The motors drive the surfaced hull on the battery.
    on_motors: bool,
    /// The diesels' drive.
    diesel_drive: bool,
    /// The motors drive the surfaced hull (also a dive from the surface still on the
    /// surface once the diesels have stopped).
    surfaced_motors: bool,
    /// A dive from the surface after the changeover, the hull still on the surface: the
    /// motors at their submerged revolutions against the surfaced hull's drag
    /// ([`dive::DIESEL_CHANGEOVER`]).
    dive_motors: bool,
    /// The plant's undamaged top speed (m/s).
    max_speed: f64,
}

/// Diesels or motors: a dive from the surface goes on on the diesels for
/// [`dive::DIESEL_CHANGEOVER`] after the order, then the motors drive at their submerged
/// revolutions; surfacing the motors drive until [`dive::DIESEL_RESTART`] after the hull is
/// up, dry tanks put the motors on the surfaced hull; and the top speed of the drive.
pub(super) fn drive_mode(
    p: &SubmarineParams,
    row: &mut Row,
    body: &Body,
    hurt: &Hurt,
    surfaced: bool,
) -> Drive {
    let ship = &p.ship;
    // Diving from the surface (vents open, or the crash-dive alarm), ordinary or crash, she
    // goes on on the diesels for [`dive::DIESEL_CHANGEOVER`] after the order: the
    // original stops gaining way about 10 s after it, and the speed then falls towards
    // the motors' submerged speed while she is still on the surface (observed by an agent
    // playing the original stock game, 2026-12-12, `notes/observed/handling/diving.md`).
    // Surfacing, the motors drive until [`dive::DIESEL_RESTART`] after the hull is up
    // (the surfaced hull's drag, [`surfaced_motor_speed`]).
    let going_down =
        row.crash || (row.flood > 0.0 && row.helm.ordered_depth > p.depths.surface + 0.5);
    let diving_from_surface = going_down && (surfaced || row.under_for > 0.0);
    if diving_from_surface {
        row.under_for += DT;
    } else {
        row.under_for = 0.0;
    }
    let diesel_dive = diving_from_surface && !hurt.no_fuel && p.electric.max_speed > 0.0;
    row.diesel_dive = diesel_dive && row.under_for < dive::DIESEL_CHANGEOVER;
    // Settling back a little just after she is up does not start the wait over.
    if body.depth() > model::SURFACED_TOLERANCE + dive::RESTART_DIP {
        row.restart_wait = dive::DIESEL_RESTART;
    } else if surfaced || row.restart_wait < dive::DIESEL_RESTART {
        row.restart_wait = (row.restart_wait - DT).max(0.0);
    }
    let restarting = row.restart_wait > 0.0 && p.electric.max_speed > 0.0;
    // The diesels drive: surfaced (once restarted), or still in a dive from the surface.
    let on_diesels = (surfaced && !restarting) || row.diesel_dive;
    // After the changeover the motors drive the hull still on the surface.
    let afloat = body.depth() < vertical::AWASH_DEPTH;
    let dive_motors = afloat && going_down && !row.diesel_dive && p.electric.max_speed > 0.0;
    // Dry tanks: the motors drive the surfaced hull on the battery (`supplies`).
    let on_motors =
        dive_motors || (surfaced && (hurt.no_fuel || restarting) && p.electric.max_speed > 0.0);
    let diesel_drive = on_diesels && !on_motors;
    let surfaced_motors = on_motors && !dive_motors;
    let max_speed = if dive_motors || surfaced_motors {
        surfaced_motor_speed(p)
    } else if diesel_drive {
        ship.max_speed()
    } else if row.snorkelling {
        p.electric.max_speed.min(vertical::SNORKEL_MAX_SPEED)
    } else {
        p.electric.max_speed
    };
    Drive {
        on_diesels,
        on_motors,
        diesel_drive,
        surfaced_motors,
        dive_motors,
        max_speed,
    }
}

/// The speed dynamics of the drive: the surfaced hull on the motors, the diesels (the
/// surfaced hull's drag) or the motors submerged; no thrust on a flat battery; damage, the
/// diesel upgrade and the bollard pull.
pub(super) fn submarine_dynamics(
    p: &SubmarineParams,
    row: &Row,
    hurt: &Hurt,
    drive: &Drive,
) -> SpeedDynamics {
    let ship = &p.ship;
    let Drive {
        on_motors,
        diesel_drive,
        surfaced_motors,
        dive_motors,
        max_speed,
        ..
    } = *drive;
    let h = &p.handling;
    let mut dynamics = if surfaced_motors || dive_motors {
        SpeedDynamics::new(
            &Propulsion {
                max_speed,
                ..p.electric
            },
            ship.mass,
        )
    } else if diesel_drive {
        // The surfaced hull drags more than the power implies (the observed coast).
        let mut d = SpeedDynamics::new(&ship.propulsion, ship.mass);
        d.kappa *= model::SURFACED_DRAG;
        d.lambda = d.kappa * model::SURFACED_LOW_SPEED_DRAG;
        d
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
        d
    };
    if row.snorkelling {
        dynamics.max_speed = max_speed;
    } else if (surfaced_motors || !diesel_drive) && row.battery <= 0.0 {
        dynamics.max_speed = 0.0;
    }
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // A diesel upgrade (`SpeedBoost`) raises the diesels' top speed, not the snorkel's.
    if diesel_drive && !on_motors && !row.snorkelling {
        dynamics.max_speed *= hurt.boost.diesel_speed;
    }
    dynamics.astern_speed = handling::SUBMARINE_ASTERN_SPEED;
    if diesel_drive && !on_motors {
        dynamics.bollard = h.surfaced_bollard;
        dynamics.bollard_follows_order = true;
        dynamics.thrust_exponent = model::SURFACED_THRUST_EXPONENT;
    } else {
        dynamics.bollard = h.submerged_bollard;
    }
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
    body.heading = model::wrap_heading(body.heading + body.turn_rate * DT);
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
