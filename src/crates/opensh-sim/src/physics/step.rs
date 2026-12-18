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
    step_snorkel(p, row, body, surfaced, hurt.no_fuel);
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
    // Rigged for silent running Ahead Slow is the most (the stock manual, p. 29; a crash
    // dive excepted, *ours*): an order above it (a speed order) is answered at Ahead Slow or
    // Slow Astern (`orders::silent_orders` rings the telegraph down); the order itself
    // stands.
    let mut capped = None;
    let silent_cap = hurt.silent && !row.crash;
    if silent_cap && row.telegraph_ordered {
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
    // A data set's snorkel rule (`Tuning::snorkel_wind`; OAE, twoteam/diving_spec_two_team.md
    // 6.3 (A)): settled on the snorkel's diesels the engine room holds the telegraph to a
    // share of flank, lower in wind, nothing above the second wind; the order stands.
    let rule = (row.snorkelling && row.snorkel_time >= vertical::SNORKEL_RULE_DELAY)
        .then(|| vertical::snorkel_cap(hurt.snorkel))
        .flatten();
    if let Some(share) = rule
        && row.telegraph_ordered
    {
        let wanted = match row.helm.ordered_speed {
            Some(v) => speed_fraction(&ship.telegraph, v, max_speed),
            None => ship.telegraph.fraction(row.helm.telegraph),
        };
        if wanted.abs() > share {
            capped.get_or_insert((row.helm.telegraph, row.helm.ordered_speed));
            row.helm.ordered_speed = Some(share * max_speed * wanted.signum());
        }
    }
    // A crash dive rings ahead flank at the order: on the diesels full power until they
    // fade, then the motors at flank (twoteam/diving_spec_two_team.md 1.2, 4.1, 4.4 (A),
    // round 4); an ordinary dive leaves the telegraph as it is.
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
    if let Some(ordered) = capped {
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
    row.declutched = drive.charge_half;
    // Fully submerged the boat goes back to recharge mode, so she surfaces on it.
    if !surfaced && !row.snorkelling {
        row.standard_propulsion = false;
    }
    // A charge runs on the diesels in recharge mode; a diesel at half damage or more never
    // charges (twoteam/behaviour_spec_two_team.md 1.3 (A)): with one damaged the other
    // charges and drives, its charge following its screw's revolutions
    // ([`charge_by_revolutions`]).
    let charging = row.diesels && !row.standard_propulsion && hurt.diesels_charge;
    let charge_share = if drive.charge_half || !charging {
        1.0
    } else {
        charge_by_revolutions(p, row)
    };
    // The battery drains from the moment the motors are engaged.
    step_battery(
        p,
        row,
        &BatteryStep {
            diesels: row.diesels,
            charging,
            drain: hurt.battery_drain && row.motors,
            floor_watts: hurt.electric_floor,
            // The fitted batteries' upgrade scales the capacity; damage caps what it holds
            // (twoteam/behaviour_spec_two_team.md 1.2 (A)).
            capacity: hurt.boost.battery,
            cap: model::battery_cap(hurt.battery_health),
            charge_share,
        },
    );
    // The screws' wash over the rudder (the observer, 2026-12-12):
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

    // The screws' thrust for the stern planes' share of it (`prop_fact`): the drive's power
    // at the throttle's cube over the speed (thrust ∝ revolutions²; *ours*).
    let power = if row.diesels {
        p.ship.propulsion.power
            * if drive.charge_half {
                CHARGING_POWER_SHARE
            } else {
                1.0
            }
    } else {
        p.electric.power
    };
    let t = row.throttle.clamp(-1.0, 1.0);
    let thrust = if dynamics.max_speed > 0.0 {
        power * drive.power * immersion * t * t * t.abs() / body.speed.abs().max(1.0)
    } else {
        0.0
    };
    step_vertical(p, row, body, hurt, thrust);
    step_heel(body, !SubmarineParams::surfaced(body));
}

/// The battery counts as full within this share of what it holds (the charge's taper never
/// quite reaches it; *ours*).
const CHARGE_FULL_MARGIN: f64 = 1.0e-4;

/// The diesels' share of the power while one charges ([`Drive::charge_half`]): half.
pub const CHARGING_POWER_SHARE: f64 = 0.5;

/// The hull's resistance ahead grows with the speed times one plus the speed (m/s), its
/// coefficient the plant's power over `(V + 1)·V²` (twoteam/diving_spec_two_team.md 4.1, 9.4
/// (A), round 4): the coefficient of a plant of `power` (W) to `top` (m/s); 0 without data.
pub fn resistance_coefficient(power: f64, top: f64) -> f64 {
    if power > 0.0 && top > 0.0 {
        power / ((top + 1.0) * top * top)
    } else {
        0.0
    }
}

/// The speed (m/s) at which `share` of the power that drives the hull at `v` (m/s) against
/// the resistance `k·u·(1 + u)` drives a hull `rise` times as resistant: `rise·x²(1 + x) =
/// share·v²(1 + v)` (power = resistance × speed; Newton's steps from `v`).
pub fn speed_at_power(v: f64, share: f64, rise: f64) -> f64 {
    let v = v.abs();
    let target = share.max(0.0) * v * v * (1.0 + v) / rise.max(1e-9);
    if target <= 0.0 {
        return 0.0;
    }
    let mut x = v.max(0.1);
    for _ in 0..30 {
        let f = x * x * (1.0 + x) - target;
        let d = 2.0 * x + 3.0 * x * x;
        x = (x - f / d).max(1e-6);
    }
    x
}

/// How much the hull's resistance ahead rises from the surfaced to the submerged value:
/// the motors' coefficient over the diesels' ([`resistance_coefficient`]; stock VIIC about
/// 2⅓, twoteam/diving_spec_two_team.md 4.1, 6.2 (A), round 4); 1 without power data.
pub fn resistance_rise(p: &SubmarineParams) -> f64 {
    let surfaced = resistance_coefficient(p.ship.propulsion.power, p.ship.max_speed());
    let submerged = resistance_coefficient(p.electric.power, p.electric.max_speed);
    if surfaced > 0.0 && submerged > surfaced {
        submerged / surfaced
    } else {
        1.0
    }
}

/// What drives a submarine this tick ([`drive_mode`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Drive {
    /// The diesels are engaged (surfaced, or still in the first seconds below the engines' line):
    /// their dynamics (the surfaced hull's drag), their fuel, their sound.
    diesel_drive: bool,
    /// The motors (or the coast during the wait) against the surfaced hull's drag: the hull
    /// still afloat off the diesels ([`surfaced_motor_speed`]).
    afloat_motors: bool,
    /// Nothing engaged (the wait before the motors): the hull's share of the submerged
    /// resistance (0..1), blending her drag from the surfaced to the submerged hull's.
    coast: Option<f64>,
    /// Share of the engaged plant's power available (0..1): the diesels fading as she goes
    /// under ([`dive::diesel_power`]), 0 with nothing engaged, 1 otherwise.
    power: f64,
    /// The plant's undamaged top speed (m/s).
    max_speed: f64,
    /// The hull's share of the submerged resistance (0..1): each section's keel from the
    /// surfaced to the `.sim`'s submerged draught (`vertical::submerged_share`;
    /// twoteam/diving_spec_two_team.md 4.1 (A), round 4).
    under: f64,
    /// A charge is running with both diesels whole: one charges, only the other drives
    /// (twoteam/behaviour_spec_two_team.md 1.3, diving_spec 6.2 (A?)).
    charge_half: bool,
}

/// Diesels or motors ([`dive::step_changeover`]): the clock runs while the keel is below
/// the boat's engines' line (`SubmarineParams::engines_line`); the diesels fade over its first [`dive::DIESEL_FADE`], stay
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
    // The engines' line: the keel deeper than the submerged draught + 1.5 m counts as
    // submerged, shallower as surfaced, both ways alike with no dip
    // (twoteam/diving_spec_two_team.md 4.1 (A)).
    let below = p.depths.keel_depth(body.depth()) > p.engines_line();
    let going_down =
        row.crash || (row.flood > 0.0 && row.helm.ordered_depth > p.depths.surface + 0.5);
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
    let under = vertical::submerged_share(
        p.band_keel(body),
        body.pitch,
        ship.hull.length,
        p.surfaced_draught(),
        p.submerged_depth(),
    );
    // On the snorkel the hull meets the submerged resistance, wherever the engines' line
    // lies (twoteam/diving_spec_two_team.md 6.2 (A)).
    let max_speed = if row.snorkelling {
        snorkel_top_speed(p)
    } else if diesel_drive {
        ship.max_speed()
    } else if afloat_motors {
        surfaced_motor_speed(p)
    } else {
        p.electric.max_speed
    };
    // One diesel charges and only the other drives while a charge runs (recharge mode,
    // the battery short of its full nominal capacity) with both whole; with one damaged the
    // charging one drives too, the charge taking its power first
    // (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4; [`charge_by_revolutions`]). The
    // charge itself is [`super::engine::step_battery`]'s.
    let on_diesels = diesel_drive || row.snorkelling;
    // The step back to both screws comes at the battery's full nominal capacity: a damaged
    // battery never reaches it, so the charge and the slowdown run on until the stop
    // order or a dive (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4).
    let charge_half = on_diesels
        && has_motors
        && !row.standard_propulsion
        && hurt.diesels_whole
        && row.battery < 1.0 - CHARGE_FULL_MARGIN;
    Drive {
        diesel_drive,
        afloat_motors,
        coast: coast.then_some(under),
        power,
        max_speed,
        under,
        charge_half,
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
        under,
        charge_half,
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
        // The surfaced hull drags more than the power implies (the observed coast). Going
        // under, each section of the hull passes to the submerged resistance as its keel
        // goes from the surfaced to the submerged draught while the diesels still push: the
        // same power holds a lower speed, the resistance growing with `u·(1 + u)`: about
        // 12½ kt at a VIIC's full diesel power once under, 7½ kt from a 10 kt push
        // (twoteam/diving_spec_two_team.md 4.1 (A), round 4).
        let mut d = surfaced_hull();
        let rise = 1.0 + (resistance_rise(p) - 1.0) * under;
        d.kappa *= rise;
        d.lambda *= rise;
        let t = row.throttle.abs();
        d.max_speed = if t > 1e-6 {
            speed_at_power(t * d.max_speed, 1.0, rise) / t
        } else {
            speed_at_power(d.max_speed, 1.0, rise)
        };
        d
    } else {
        let mut d = SpeedDynamics::new(
            &p.electric,
            p.submerged_mass.max(ship.mass) * model::FREE_FLOODING_MASS,
        );
        d.kappa *= h.submerged_drag;
        d.lambda *= h.submerged_drag;
        // The planes' drag is part of their force (`vertical_step`; 9.3 (A)): no rule here.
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
        // The usable motor power falls with the charge (only with limited batteries) and
        // with battery damage (always; twoteam/behaviour_spec_two_team.md 1.1 (A)); a flat
        // battery gives none.
        if row.battery <= 0.0 {
            dynamics.max_speed = 0.0;
        } else {
            // The charge as a share of what the damaged battery holds.
            let cap = model::battery_cap(hurt.battery_health);
            let charge = if hurt.battery_drain && cap > 0.0 {
                (row.battery / cap).min(1.0)
            } else {
                1.0
            };
            dynamics.max_speed *= model::battery_speed_factor(charge, hurt.battery_health);
        }
    }
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // Half the diesels' power while one charges: the same hull at the speed half the power
    // holds against `u·(1 + u)` (stock VIIC about 13½ kt surfaced, 10 kt on the snorkel;
    // twoteam/behaviour_spec_two_team.md 1.3 (A)); with one diesel damaged the charge takes
    // its power first ([`charge_power_share`]).
    let share = if charge_half {
        CHARGING_POWER_SHARE
    } else if on_diesels_charging(row, hurt) {
        1.0 - charge_power_share(p, row)
    } else {
        1.0
    };
    if share < 1.0 && dynamics.max_speed > 0.0 {
        let t = row.throttle.abs().max(1e-3);
        let v = t * dynamics.max_speed;
        dynamics.max_speed = speed_at_power(v, share, 1.0) / t;
    }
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

/// Steady speed of the motors driving the surfaced hull (m/s): the motors' power against
/// the surfaced resistance `k·u·(1 + u)` the diesels' data implies ([`speed_at_power`];
/// twoteam/diving_spec_two_team.md 9.4 (A)); the electric flank speed without power data.
/// Observed by an agent playing the original stock game (2026-12-12): after a crash-dive
/// order from flank the speed falls at once while the boat is still on the surface, a Type
/// IXC from 18 to 10-11 kt in 30 s, a Type IIA from 13 to 8 kt in 20 s, then lower as she
/// goes under.
pub fn surfaced_motor_speed(p: &SubmarineParams) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    if d.power > 0.0 && e.power > 0.0 && d.max_speed > 0.0 {
        speed_at_power(d.max_speed, e.power / d.power, 1.0).min(d.max_speed)
    } else {
        e.max_speed
    }
}

/// The snorkel's top speed (m/s): the diesels' full power driving the submerged hull,
/// whose resistance `k·u·(1 + u)` the motors' data implies ([`speed_at_power`]), at least
/// the motors' flank speed; the motors' flank speed without power data. Stock limits
/// neither the speed nor the wind on the snorkel, the diesels giving their full power
/// (twoteam/diving_spec_two_team.md 6.2, 9.4 (A): stock VIIC about 12½ kt, of which OAE's
/// rule allows 0.45).
pub fn snorkel_top_speed(p: &SubmarineParams) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    if d.power > 0.0 && e.power > 0.0 && e.max_speed > 0.0 {
        speed_at_power(e.max_speed, d.power / e.power, 1.0).max(e.max_speed)
    } else {
        e.max_speed
    }
}

/// With one diesel damaged the healthy one charges and drives its screw: the charge
/// follows that screw's revolutions `r` over the motors' rated revolutions as `r·(r − c²)`
/// against the both-whole charge at `r₀ = ∛(P_d / P_e)` (twoteam/behaviour_spec_two_team.md
/// 1.3 (A), round 4): nothing at stop, more the faster the telegraph. The share of the
/// both-whole charge rate.
pub(super) fn charge_by_revolutions(p: &SubmarineParams, row: &Row) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    let rated = p.rated_rpm(false);
    if d.power <= 0.0 || e.power <= 0.0 || rated <= 0.0 {
        return 1.0;
    }
    let c2 = row.battery.clamp(0.0, 1.0).powi(2);
    let r0 = (d.power / e.power).cbrt();
    let r = row.shaft_rpm.abs() / rated;
    ((r * (r - c2)).max(0.0) / (r0 * (r0 - c2)).max(1e-9)).clamp(0.0, 1.0)
}

/// The charging diesel's power share the charge takes first with one diesel damaged: the
/// charge's power (half the motors' rated power × `r·(r − c²)`) over that diesel's
/// (half the diesels'; twoteam/behaviour_spec_two_team.md 1.3 (A), round 4).
pub(super) fn charge_power_share(p: &SubmarineParams, row: &Row) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    let rated = p.rated_rpm(false);
    if d.power <= 0.0 || e.power <= 0.0 || rated <= 0.0 {
        return 0.0;
    }
    let c2 = row.battery.clamp(0.0, 1.0).powi(2);
    let r = row.shaft_rpm.abs() / rated;
    let charge = 0.5 * e.power * (r * (r - c2)).max(0.0);
    (charge / (0.5 * d.power)).clamp(0.0, 0.9)
}

/// A charge runs with one diesel damaged: on the diesels in recharge mode, the battery
/// short of full, the diesels not whole but one still able to charge.
fn on_diesels_charging(row: &Row, hurt: &Hurt) -> bool {
    row.diesels
        && !row.standard_propulsion
        && !hurt.diesels_whole
        && hurt.diesels_charge
        && row.battery < 1.0 - CHARGE_FULL_MARGIN
}

/// The snorkel: up when ordered, the boat counts as surfaced and her diesels run while
/// the snorkel head stands above the calm sea, the keel at most
/// [`vertical::SNORKEL_DEPTH_MARGIN`] below the class's snorkel depth; the waves at the
/// head play no part, there is no head valve and no cut-out (twoteam/diving_spec_two_team.md
/// 6.1 (A, A? for the waves)); no speed limit (6.2 (A); a data set's rule caps the
/// telegraph instead, [`vertical::snorkel_cap`]). The time on the snorkel's diesels with
/// the gauge deeper than [`vertical::SNORKEL_RULE_DEPTH`] counts for the rule
/// (`Row::snorkel_time`).
///
/// `no_fuel`: with dry tanks the diesels cannot run on it.
pub(super) fn step_snorkel(
    p: &SubmarineParams,
    row: &mut Row,
    body: &Body,
    surfaced: bool,
    no_fuel: bool,
) {
    let keel = p.keel_depth(body);
    row.valve_shut = 0.0;
    row.snorkelling = row.snorkel_ordered
        && !no_fuel
        && !surfaced
        && keel <= p.depths.snorkel + vertical::SNORKEL_DEPTH_MARGIN;
    if !row.snorkelling {
        row.snorkel_time = 0.0;
        return;
    }
    row.snorkel_time = if row.snorkelling && keel > vertical::SNORKEL_RULE_DEPTH {
        row.snorkel_time + DT
    } else {
        0.0
    };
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
