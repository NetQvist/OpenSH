//! The per-tick motion of ships and submarines: engines and drive mode, snorkel, steering,
//! heel and the position update (part of [`super`]).

use super::*;

pub(super) fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
    let handling = Handling::for_ship(p);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.turn_drag = handling.turn_drag;
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // GWX's wind cut of the order (`heavy_weather`); the order itself stands.
    let held = super::heavy_weather::limit_order(&p.telegraph, p.max_speed(), row);
    step_ship_engine(
        &p.telegraph,
        &dynamics,
        p.max_speed(),
        p.max_force,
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
    let fresh = !row.ready;
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));
    // A boat spawned under way keeps the data's way, but her engines answer the telegraph
    // step it shows (the nearest one), not a hidden exact speed: at Stop her screws stand
    // and she coasts against the resistance ahead (twoteam/diving_spec_two_team.md 4.1,
    // 9.4 (A); the start's engine order is open, our reading; the observer, 2026-12-18:
    // the telegraph at Stop and 1 kt held with the screws turning).
    if fresh && max_speed > 0.0 {
        row.telegraph_ordered = true;
        row.throttle = ship.telegraph.fraction(row.helm.telegraph) * model::STEADY_SPEED_SHARE;
    }

    // Engines: diesels on the surface, electric motors below (no push on a flat battery);
    // on the snorkel the diesels drive (the submerged hull's resistance).
    let immersion = screw_immersion(p, row, body);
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
    // GWX's wind cut of a computer-controlled boat's order (`heavy_weather`; set only for
    // them); the order stands.
    if row.telegraph_ordered
        && let Some(held) = super::heavy_weather::limit_order(&ship.telegraph, max_speed, row)
    {
        capped.get_or_insert(held);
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
    follow_telegraph(
        &ship.telegraph,
        Plant {
            step_share: model::STEADY_SPEED_SHARE,
        },
        max_speed,
        row,
    );
    if let Some(ordered) = capped {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    row.diesels = diesel_drive || row.snorkelling;
    let cap = revolutions_cap(p, row, &hurt, &drive);
    // The shafts follow the plant's power at the throttle a second behind: they wind down
    // as the diesels fade and stand still while nothing drives her (the observer,
    // 2026-12-14); flat battery: nothing.
    let rated = p.rated_rpm(row.diesels);
    let shaft_power = if cap > 0.0 { drive.power } else { 0.0 };
    let target = row.throttle.clamp(-1.0, 1.0) * shaft_power * rated;
    row.shaft_rpm = model::lag(row.shaft_rpm, target, dive::SHAFT_TAU, DT);
    // Run down, the shafts stand (no endless crawl of the revolutions, so no screw wash).
    if target == 0.0 && row.shaft_rpm.abs() < REST_RPM {
        row.shaft_rpm = 0.0;
    }
    row.declutched = drive.charge_half;
    // Fully submerged the boat goes back to recharge mode, so she surfaces on it.
    if !surfaced && !row.snorkelling {
        row.standard_propulsion = false;
    }
    // A charge runs on the diesels in recharge mode; a diesel at half damage or more never
    // charges (twoteam/behaviour_spec_two_team.md 1.3 (A)): with one damaged the other
    // charges and drives, its charge following its screw's revolutions
    // ([`charge_revolutions`]).
    let charging = row.diesels && !row.standard_propulsion && hurt.diesels_charge;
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
            charge_revs: charge_revolutions(p, row, hurt.diesels_whole, cap),
            revs: motor_revs(p, row, cap),
        },
    );
    // Both screws' push of the step before drives the stern planes' wash (3.1 (A), round 6).
    let wash_push = row.push;
    surge(p, row, body, &hurt, &drive, cap, immersion);
    // The screws' wash over the rudder (the observer, 2026-12-12):
    // none from screws without power or out of the water.
    let wash = model::wash_speed(row.throttle * drive.power * immersion, max_speed * cap);
    let handling = p.handling.turning(ship.max_rudder, body.speed, wash);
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
    step_vertical(p, row, body, hurt, wash_push);
    step_heel(body, !SubmarineParams::surfaced(body));
}

/// The screws' push is divided by the speed through the water, taken as no less than this
/// (m/s; twoteam/diving_spec_two_team.md 3.1 (A), round 6).
pub const MIN_PUSH_SPEED: f64 = 0.1;

/// Shaft revolutions (rpm) below which run-down shafts stand still (*ours*: the lag of
/// [`dive::SHAFT_TAU`] alone never reaches 0).
const REST_RPM: f64 = 0.01;

/// The share of the engaged plant's revolutions the screws can reach (0..): the crew and
/// damage (`Hurt::plant`, `Hurt::speed_factor`), on the motors the battery's charge and
/// health (twoteam/behaviour_spec_two_team.md 1.1 (A); nothing on a flat battery), on the
/// diesels the fitted diesels' upgrade (`SpeedBoost`).
fn revolutions_cap(p: &SubmarineParams, row: &Row, hurt: &Hurt, drive: &Drive) -> f64 {
    let mut cap = hurt.speed_factor * hurt.plant;
    if !row.diesels && p.electric.max_speed > 0.0 {
        if row.battery <= 0.0 {
            return 0.0;
        }
        // The charge as a share of what the damaged battery holds (only with limited
        // batteries); battery damage always.
        let held = model::battery_cap(hurt.battery_health);
        let charge = if hurt.battery_drain && held > 0.0 {
            (row.battery / held).min(1.0)
        } else {
            1.0
        };
        cap *= model::battery_speed_factor(charge, hurt.battery_health);
    }
    if drive.diesel_drive {
        cap *= hurt.boost.diesel_speed;
    }
    cap.max(0.0)
}

/// The motion along the hull (twoteam/diving_spec_two_team.md 3.1, 4.1, 9.4, 9.5 (A), round
/// 6): the screws' push against the six sections' resistance ahead `k·u·(1 + u)` with her
/// moving mass, no fitted terms. The screws turn at the revolutions that hold the ordered
/// speed (the throttle's share of the engaged plant's top speed, astern
/// [`handling::SUBMARINE_ASTERN_SPEED`] of it) against that plant's own resistance law, so
/// their power is the plant's power × r³ (r within `cap`), × the plant's share now (the
/// diesels fading, nothing in the gap, half while one diesel charges); the power follows a
/// second behind ([`dive::SHAFT_TAU`]), the push is it over the speed (at least
/// [`MIN_PUSH_SPEED`]), capped by the `.sim`'s `max_force` when that is not 0, and a screw
/// out of the water gives none (`immersion`). In a turn the rudder's drag, the sideways
/// flow and the side-by-side sections take way off ([`rudder_force`], [`turn_sway`]); no
/// turning term.
fn surge(
    p: &SubmarineParams,
    row: &mut Row,
    body: &mut Body,
    hurt: &Hurt,
    drive: &Drive,
    cap: f64,
    immersion: f64,
) {
    let k = vertical::ahead_coefficients(p);
    let (power, k_plant) = if row.diesels {
        (p.ship.propulsion.power, k[0])
    } else {
        (p.electric.power, k[1])
    };
    let power = vertical::plant_power(power, drive.max_speed, k_plant);
    let t = row.throttle.clamp(-1.0, 1.0);
    let astern = if t < 0.0 {
        handling::SUBMARINE_ASTERN_SPEED
    } else {
        1.0
    };
    let ordered = t.abs() * drive.max_speed * astern;
    let r3 = if power > 0.0 && k_plant > 0.0 {
        k_plant * ordered * ordered * (1.0 + ordered) / power
    } else {
        t.abs().powi(3)
    };
    let r = r3.cbrt().min(cap);
    // The plant's share now: the diesels' fade or the gap (`Drive::power`), one diesel off
    // the screws while a charge runs with both whole, or the charge's take with one damaged.
    let share = drive.power
        * if drive.charge_half {
            CHARGING_POWER_SHARE
        } else if on_diesels_charging(row, hurt) {
            1.0 - charge_power_share(p, row, cap)
        } else {
            1.0
        };
    let target = t.signum() * share * power.max(0.0) * r * r * r;
    if !row.screws_ready {
        row.screws_ready = true;
        row.screw_watts = target;
    }
    row.screw_watts = model::lag(row.screw_watts, target, dive::SHAFT_TAU, DT);
    let u = body.speed;
    let water = {
        let reserve = p.reserve();
        let tank = vertical::DIVE_TANK_SHARE * reserve;
        reserve * (row.flood + hurt.heavy)
            + row.pumped
            + dive::dive_tank_weight(row.negative, 0.5 * tank)
    };
    let mass = vertical::moving_mass(p, water);
    let mut push = row.screw_watts * immersion / u.abs().max(MIN_PUSH_SPEED);
    if p.max_force > 0.0 {
        let most = p.max_force * mass * model::G;
        push = push.clamp(-most, most);
    }
    // The turn takes way off three ways (twoteam/answers_round7_dive.md r6dive DIV 9.4 the
    // turn's speed loss (A; A? the sizes); no turning term): the hull's momentum does not
    // turn with her, so speed comes to lie across her axis and the sideways resistance takes
    // it ([`turn_sway`]); the rudder's force along its normal works against the way by the
    // sine of its angle ([`rudder_force`]); and the side-by-side sections' forward flows
    // differ by the turn rate times a quarter of the beam.
    let r = body.turn_rate;
    let side = r * 0.25 * p.ship.hull.beam;
    let mut resist = 0.0;
    for (i, sec) in vertical::sections_at(p, body.depth(), body.pitch)
        .iter()
        .enumerate()
    {
        let c = vertical::section_ahead(sec, k);
        let flow = u + SIDE_BY_SIDE[i] * side;
        resist += vertical::no_overshoot(c * flow * (1.0 + flow.abs()), u, mass * sec.share, DT);
    }
    let rudder = rudder_force(p, row, body, hurt.steering);
    let along = if u > 0.0 {
        vertical::no_overshoot(rudder * row.helm.rudder.sin(), u, mass, DT)
    } else {
        0.0
    };
    let sway = row.sway;
    let next = u + (push - resist - along) / mass * DT + sway * r * DT;
    row.sway = turn_sway(p, body, sway, rudder * row.helm.rudder.cos(), mass);
    body.position += starboard(body.heading) * row.sway * DT;
    body.speed = if t == 0.0 && row.screw_watts.abs() < 1.0 && next.abs() < model::REST_SPEED {
        0.0
    } else {
        next
    };
    row.push = push;
}

/// Which side of the centre line each of the six hull sections lies on (+1 starboard, −1
/// port, 0 on it; `vertical::hull_sections`' order: the two side by side forward and aft).
const SIDE_BY_SIDE: [f64; vertical::HULL_SECTIONS] = [0.0, 1.0, -1.0, 1.0, -1.0, 0.0];

/// The rudder's place along the hull (m forward of the centre of gravity) where the boat's
/// model gives no stern planes: near the stern. *Ours* (the rudders hang beside the stern
/// planes in every stock boat).
const RUDDER_PLACE_SHARE: f64 = 0.43;

/// The horizontal unit vector to starboard of compass heading `heading`.
fn starboard(heading: f64) -> glam::DVec3 {
    glam::DVec3::new(heading.cos(), 0.0, heading.sin())
}

/// The rudder's force along its normal (N, + turning her to starboard with the rudder to
/// starboard): the cross-flow at its place, `u·sin δ + v_r·cos δ` (`v_r` the stern's sideways
/// speed there, + starboard), by the planes' law with the `.sim`'s `Rudders.drag` × the mass,
/// plus both screws' push of the step before × `Rudders.prop_fact` × sin δ, × the steering's
/// health (twoteam/answers_round7_dive.md r6dive DIV 9.4 (A; A? the sizes); the planes' law,
/// twoteam/diving_spec_two_team.md 3.1 (A), applied to the rudder: *ours*). Its place is the
/// stern planes' (else [`RUDDER_PLACE_SHARE`] of the length aft; *ours*). Ahead only.
fn rudder_force(p: &SubmarineParams, row: &Row, body: &Body, health: f64) -> f64 {
    let (u, delta) = (body.speed, row.helm.rudder);
    if u <= 0.0 || delta == 0.0 || p.ship.rudder_drag <= 0.0 {
        return 0.0;
    }
    let place = p.plane_places[1]
        .map(|[x, _]| x)
        .filter(|x| *x < 0.0)
        .unwrap_or(-RUDDER_PLACE_SHARE * p.ship.hull.length);
    let stern = row.sway + body.turn_rate * place;
    let cross = u * delta.sin() + stern * delta.cos();
    let lift = vertical::plane_force(cross, p.ship.rudder_drag, p.ship.mass.max(1.0));
    let wash = row.push * p.ship.rudder_prop_fact * delta.sin();
    (lift + wash) * health.clamp(0.0, 1.0)
}

/// The hull's sideways speed (m/s, + starboard) a step on: her momentum does not turn with
/// her (`−u·r`), the rudder's sideways part `side` (N, + to port) pushes her stern out, and
/// each section's sideways resistance `c·m·share·w(1 + |w|)` at its own sideways speed `w`
/// (with the turn's share, `r × place`) takes it, `c` the `.sim`'s `LR` line passing from
/// surfaced to submerged through the band as the resistance ahead's does
/// (twoteam/answers_round7_dive.md r6dive DIV 9.4 (A; A? the sizes); twoteam/
/// diving_spec_two_team.md 9.4 (A)).
fn turn_sway(p: &SubmarineParams, body: &Body, sway: f64, side: f64, mass: f64) -> f64 {
    let (lr_up, lr_down) = (p.ship.drag_surfaced.lr, p.ship.drag_submerged.lr);
    let m_lines = p.ship.mass.max(1.0);
    let r = body.turn_rate;
    let mut force = -side;
    for sec in vertical::sections_at(p, body.depth(), body.pitch) {
        let c = (lr_up + (lr_down - lr_up) * sec.under) * sec.wet;
        let w = sway + r * sec.place;
        force -= vertical::no_overshoot(
            c * m_lines * sec.share * w * (1.0 + w.abs()),
            w,
            mass * sec.share,
            DT,
        );
    }
    sway + (force / mass - body.speed * r) * DT
}

/// The battery counts as full within this share of what it holds (the charge's taper never
/// quite reaches it; *ours*).
const CHARGE_FULL_MARGIN: f64 = 1.0e-4;

/// The diesels' share of the power while one charges ([`Drive::charge_half`]): half.
pub const CHARGING_POWER_SHARE: f64 = 0.5;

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

/// What drives a submarine this tick ([`drive_mode`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Drive {
    /// The diesels are engaged (surfaced, or still in the first seconds below the engines' line):
    /// their power, their fuel, their sound.
    diesel_drive: bool,
    /// Share of the engaged plant's power available (0..1): the diesels fading as she goes
    /// under ([`dive::diesel_power`]), 0 with nothing engaged, 1 otherwise.
    power: f64,
    /// The engaged plant's data top speed (m/s): the diesels' (surfaced, fading or on the
    /// snorkel) or the motors'; the telegraph's steps and speed orders are shares of it. What
    /// the boat makes follows from the hull's resistance as it lies (`surge`).
    max_speed: f64,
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
    // The plant's own top speed; the hull's resistance where she lies sets what it makes
    // (on the snorkel the submerged hull's, 6.2 (A); the motors on the surfaced hull,
    // [`surfaced_motor_speed`]).
    let max_speed = if row.snorkelling || diesel_drive {
        ship.max_speed()
    } else {
        p.electric.max_speed
    };
    // One diesel charges and only the other drives while a charge runs (recharge mode,
    // the battery short of its full nominal capacity) with both whole; with one damaged the
    // charging one drives too, the charge taking its power first
    // (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4; [`charge_revolutions`]). The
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
        power,
        max_speed,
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

/// Steady speed of the motors at flank driving the surfaced hull (m/s): the motors' power
/// against the surfaced resistance `k·u·(1 + u)` the diesels' data implies
/// ([`speed_at_power`]; twoteam/diving_spec_two_team.md 4.1, 9.4 (A); `surge` gives it by
/// itself); the electric flank speed without power data.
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
/// whose resistance `k·u·(1 + u)` the motors' data implies ([`speed_at_power`]; `surge`
/// gives it by itself), at least the motors' flank speed; the motors' flank speed without
/// power data. Stock limits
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

/// The motors' screws' revolution share for the battery's drain (twoteam/
/// behaviour_spec_two_team.md 1.2 (A)): the revolutions that hold the ordered speed (the
/// throttle's share of the motors' top speed, astern [`handling::SUBMARINE_ASTERN_SPEED`]
/// of it) against the submerged hull's law, within the revolutions' cap `cap`, as `surge`
/// turns them.
fn motor_revs(p: &SubmarineParams, row: &Row, cap: f64) -> f64 {
    let t = row.throttle.clamp(-1.0, 1.0);
    let astern = if t < 0.0 {
        handling::SUBMARINE_ASTERN_SPEED
    } else {
        1.0
    };
    let top = p.electric.max_speed;
    model::motor_revolutions(t.abs() * top * astern, top).min(cap)
}

/// The charging diesel's revolutions over the motors' rated ones (r of the charge law,
/// [`model::charge_power`]): the motors' rated revolutions are the diesels' × ∛(P_e/P_d), so
/// a diesel at full revolutions gives r₀ = ∛(P_d/P_e) (both diesels whole: the declutched
/// one, `whole`), and with one damaged the charging diesel's screw at a share x of its full
/// revolutions (the shaft's, within the revolutions' cap `cap`) gives x·r₀
/// (twoteam/behaviour_spec_two_team.md 1.3 (A), round 6). 1 without power data.
pub(super) fn charge_revolutions(p: &SubmarineParams, row: &Row, whole: bool, cap: f64) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    if d.power <= 0.0 || e.power <= 0.0 {
        return 1.0;
    }
    let r0 = (d.power / e.power).cbrt();
    if whole {
        return r0;
    }
    let rated = p.rated_rpm(true);
    let x = if rated > 0.0 {
        (row.shaft_rpm.abs() / rated).min(cap.min(1.0))
    } else {
        0.0
    };
    x * r0
}

/// The charging diesel's power share the charge takes first with one diesel damaged: the
/// charge's power ([`model::charge_power`]) over that diesel's (half the diesels'), at
/// most 0.9 (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4).
pub(super) fn charge_power_share(p: &SubmarineParams, row: &Row, cap: f64) -> f64 {
    let (d, e) = (&p.ship.propulsion, &p.electric);
    if d.power <= 0.0 || e.power <= 0.0 {
        return 0.0;
    }
    let r = charge_revolutions(p, row, false, cap);
    let charge = model::charge_power(e.power, r, row.battery);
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
/// the snorkel head stands above the calm sea, the keel no deeper than the head's line
/// ([`SubmarineParams::snorkel_line`]); the waves at the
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
    row.snorkelling = row.snorkel_ordered && !no_fuel && !surfaced && keel <= p.snorkel_line();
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
