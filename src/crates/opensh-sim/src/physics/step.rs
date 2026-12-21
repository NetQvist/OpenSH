//! The per-tick motion of ships and submarines: engines and drive mode, snorkel, steering,
//! heel and the position update (part of [`super`]).

use super::*;
use handling::HullSteer;

/// A surface ship's step: her engines ([`step_ship_engine`]), the rudder at the ship's rate
/// set by the course helmsman with her own response or held ([`step_rudder`]), the turn and
/// the way it costs from her steering forces ([`ship_turn`]), the move, then her buoyant
/// body ([`ship_body::step_ship`]: heave, trim and list, the turn's heel among them). A lost ship
/// (`hurt.sinking`) has her engines stopped and her rudder amidships: she carries her way
/// off by her own resistance while her body takes her down.
pub(super) fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
    if hurt.sinking {
        row.helm.telegraph = EngineOrder::Stop;
        // The stop holds even for a ship never ordered (`engine::ship_wanted` keeps the
        // spawn throttle until a first order).
        row.telegraph_ordered = true;
        row.helm.ordered_speed = None;
        row.helm.ordered_course = None;
        row.rudder_order = 0.0;
    }
    let handling = Handling::for_ship(p);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    // GWX's wind cut of the order (`heavy_weather`); the order itself stands.
    let held = super::heavy_weather::limit_order(&p.telegraph, p.max_speed(), row);
    step_ship_engine(
        &p.telegraph,
        &dynamics,
        p.max_speed(),
        p.max_force,
        row,
        body,
    );
    if let Some(ordered) = held {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    // The rudder moves at the ship's own rate; its damage weakens its force (`ship_turn`).
    step_rudder(&handling, p.hull.length, false, row, body, 1.0);
    if let Some(steer) = &handling.forces {
        ship_turn(p, steer, &dynamics, row, body, hurt.steering);
    }
    // The body moves her up and down ([`ship_body::step_ship`]).
    advance(body, false);
    let steady = handling.steady_rate(row.helm.rudder, body.speed, p.hull.length, false);
    match (hurt.ship, row.waves.response) {
        (Some(load), response) => {
            let arm = response.map_or(0.0, |r| {
                ship_body::heel_arm(body, &r, p.hull.draught, steady, load.gm)
            });
            let forward = handling
                .forces
                .map_or_else(|| HullSteer::of_ship(p).forward, |s| s.forward);
            ship_body::step_ship(p, &load, forward, arm, row, body);
        }
        (None, Some(r)) => step_ship_heel(body, &r, p.hull.draught, steady),
        (None, None) => step_heel(body, false),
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
    step_snorkel(p, row, body, surfaced, hurt.no_fuel, hurt.snorkel_line);
    let drive = drive_mode(p, row, body, &hurt, surfaced);
    let Drive {
        diesel_drive,
        max_speed,
        ..
    } = drive;
    let fresh = !row.ready;
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));
    // A boat spawned under way keeps the start's way as momentum along her heading with her
    // screws stopped; nothing sets an engine order from the start speed
    // (twoteam/answers_round9_boat.md stopcreep DIV 4.1 / B 1.13 the start's engine order
    // (A for the hull and the AI; A? for the player's telegraph)). The player's telegraph
    // shows Stop and she coasts until her first order (an order given before the first
    // tick winds the screws up from rest). A computer-controlled boat's first throttle is
    // her AI's: an exact throttle holding her mission speed, which is the start speed until
    // her AI orders another (`init_row`'s exact hold).
    if fresh && hurt.player {
        row.throttle = 0.0;
        if !row.telegraph_ordered {
            row.telegraph_ordered = true;
            row.helm.telegraph = EngineOrder::Stop;
            row.helm.ordered_speed = None;
        }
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
    // With one diesel damaged, the charging one's screw share, for the fuel burn
    // ([`PhysicsState::charge_mode`]).
    row.shared_charge = (p.electric.max_speed > 0.0 && on_diesels_charging(row, &hurt))
        .then(|| charge_screw_share(p, row, cap));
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
    // The helmsman and the rudder's own rate; the screws' wash over the rudder (the
    // observer, 2026-12-12) only sets the helmsman's expectation of the turn: none from
    // screws without power or out of the water.
    let wash = model::wash_speed(row.throttle * drive.power * immersion, max_speed * cap);
    let handling = p.handling.turning(ship.max_rudder, body.speed, wash);
    step_rudder(
        &handling,
        ship.hull.length,
        !surfaced,
        row,
        body,
        hurt.steering,
    );
    // The way, the drift and the turn from the hull's forces (no turn-rate law of its own).
    surge(p, row, body, &hurt, &drive, cap, immersion);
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
/// flow and the side-by-side sections take way off ([`rudder_force`], [`turn_motion`]); no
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
    // it ([`turn_motion`]); the rudder's force along its normal works against the way by the
    // sine of its angle ([`rudder_force`]); and the side-by-side sections' forward flows
    // differ by the turn rate times a quarter of the beam.
    let r = body.turn_rate;
    let side = r * 0.25 * p.ship.hull.beam;
    let mut resist = 0.0;
    let sections = sections_in_waves(p, row, body);
    for (i, sec) in sections.iter().enumerate() {
        let c = vertical::section_ahead(sec, k);
        let flow = u + SIDE_BY_SIDE[i] * side;
        resist += vertical::no_overshoot(c * flow * (1.0 + flow.abs()), u, mass * sec.share, DT);
    }
    let steer = handling::HullSteer::of_boat(p);
    // Out of the water the air's share: the aftmost section's wetted share.
    let wet = sections[vertical::HULL_SECTIONS - 1].wet;
    let rudder = rudder_force(
        &steer,
        u,
        row.sway,
        r,
        row.helm.rudder,
        row.push,
        wet,
        hurt.steering,
    );
    let along = if u > 0.0 {
        vertical::no_overshoot(rudder * row.helm.rudder.sin(), u, mass, DT)
    } else {
        0.0
    };
    let sway = row.sway;
    let next = u + (push - resist - along) / mass * DT + sway * r * DT;
    let (drift, turn) = turn_motion(
        &steer,
        u,
        r,
        &sections,
        sway,
        rudder * row.helm.rudder.cos(),
        mass,
    );
    row.sway = drift;
    body.turn_rate = turn;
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
pub(super) const SIDE_BY_SIDE: [f64; vertical::HULL_SECTIONS] = [0.0, 1.0, -1.0, 1.0, -1.0, 0.0];

/// The horizontal unit vector to starboard of compass heading `heading`.
fn starboard(heading: f64) -> glam::DVec3 {
    glam::DVec3::new(heading.cos(), 0.0, heading.sin())
}

/// The hull's six sections for her resistance, each by its own keel depth below the wave
/// surface at its place (twoteam/behaviour_spec_two_team.md 1.12 (A; A? for the size),
/// round 9: a section buried in a crest meets up to the submerged resistance, one lifted in a
/// trough less): the calm keel ([`vertical::sections_at`]) plus the local water the hull
/// meets (the drawn sea × `Waves amplitude` at midship and its slope,
/// `waves::WaveView::hull_surface`) less the hull's own wave motion there
/// (its heave and pitch on the calm pose). As [`vertical::sections_at`] in a calm sea or
/// with no sea sampled. The wave's vertical speed in the flow is not counted (our wave view
/// carries none; the answer's smaller term).
fn sections_in_waves(
    p: &SubmarineParams,
    row: &Row,
    body: &Body,
) -> [vertical::SectionAt; vertical::HULL_SECTIONS] {
    let mut sections = vertical::sections_at(p, body.depth(), body.pitch);
    let view = row.waves.view();
    if !view.active {
        return sections;
    }
    let (surfaced, submerged) = (p.surfaced_draught(), p.submerged_depth());
    let (tan, sin) = (view.slope.tan(), view.pose.pitch.sin());
    for sec in &mut sections {
        let water = view.hull_surface + sec.place * tan;
        let hull = view.pose.heave + sec.place * sin;
        sec.keel += water - hull;
        (sec.wet, sec.under) = vertical::section_band(sec.keel, surfaced, submerged);
    }
    sections
}

/// The rudder's force along its normal (N, + turning her to starboard with the rudder to
/// starboard) at speed `u` (m/s) with the hull's drift `sway` (m/s, + starboard) and turn
/// `rate` (rad/s) and the rudder at `delta` (rad): the cross-flow at its place, `u·sin δ +
/// v_r·cos δ` (`v_r` the sideways speed there: the drift and her turning at the rudder's
/// place), by the planes' law `c(1 + |c|)` with `Rudders.drag` × the mass, × `wet` (the
/// rudder's share in the water), the whole limited to the impulse that would stop the
/// cross-flow in one step (*reference*; it binds only for a very large drag), plus the
/// screws' push `push` (N) × `Rudders.prop_fact` × sin δ, × the rudder's `efficiency`
/// (1 less its damage; a boat's steering crew and rudder health) ([`HullSteer`];
/// twoteam/answers_round9_boat.md r7dive DIV 9.4 (A; A? for the figures)). Astern the same
/// law with the speed ahead negative, so running astern she turns the other way; the screws'
/// push counts only ahead, when their race passes the rudder (A?: astern they throw it
/// forward, away from the rudder).
#[expect(
    clippy::too_many_arguments,
    reason = "the law's inputs, one per term; the steady turn passes its own"
)]
pub(super) fn rudder_force(
    s: &HullSteer,
    u: f64,
    sway: f64,
    rate: f64,
    delta: f64,
    push: f64,
    wet: f64,
    efficiency: f64,
) -> f64 {
    if delta == 0.0 {
        return 0.0;
    }
    let stern = sway + rate * s.place;
    let cross = u * delta.sin() + stern * delta.cos();
    let lift = vertical::no_overshoot(
        vertical::plane_force(cross, s.rudder_drag, s.mass) * wet,
        cross,
        s.mass,
        DT,
    );
    let wash = push.max(0.0) * s.prop_fact * delta.sin();
    (lift + wash) * efficiency.clamp(0.0, 1.0)
}

/// The sideways force (N, + starboard) and the turning moment (N·m, + to starboard) on the
/// hull with the drift `sway` (m/s) and the turn `rate` (rad/s): the rudder's sideways part
/// `side` (N, + to port) acts as a whole at the rudder's place: it pushes the hull bodily
/// outwards and gives the moment that turns her; each section's sideways resistance
/// `c·m·share·w(1 + |w|)` at its own sideways speed `w` (the drift plus the turn rate × its
/// place) takes the drift and, by its place, resists the turn, cut so that in one step it
/// at most stops the section (its share of the moving `mass`); `c` the `.sim`'s `LR` line
/// passing from surfaced to submerged through the band as the resistance ahead's does.
pub(super) fn side_forces(
    s: &HullSteer,
    rate: f64,
    sections: &[vertical::SectionAt; vertical::HULL_SECTIONS],
    sway: f64,
    side: f64,
    mass: f64,
) -> (f64, f64) {
    let (lr_up, lr_down) = (s.lr[0], s.lr[1]);
    let mut force = -side;
    let mut moment = -side * s.place;
    for sec in sections {
        let c = (lr_up + (lr_down - lr_up) * sec.under) * sec.wet;
        let w = sway + rate * sec.place;
        let f = -vertical::no_overshoot(
            c * s.mass * sec.share * w * (1.0 + w.abs()),
            w,
            mass * sec.share,
            DT,
        );
        force += f;
        moment += f * sec.place;
    }
    (force, moment)
}

/// The hull's sideways speed (m/s, + starboard) and turn rate (rad/s, + to starboard) a step
/// on at speed `u`: her momentum does not turn with her (`−u·r`), the rudder's sideways part
/// `side` and the sections' resistance push and turn her ([`side_forces`]) against her
/// moving `mass` and the yaw inertia `m·(L² + B²)/12` ([`yaw_inertia`]). There is no
/// turn-rate law: the turn comes from these forces alone (twoteam/answers_round9_boat.md
/// r7dive DIV 9.4 (A; A? for the figures); twoteam/diving_spec_two_team.md 9.4, 9.5 (A)).
pub(super) fn turn_motion(
    s: &HullSteer,
    u: f64,
    rate: f64,
    sections: &[vertical::SectionAt; vertical::HULL_SECTIONS],
    sway: f64,
    side: f64,
    mass: f64,
) -> (f64, f64) {
    let (force, moment) = side_forces(s, rate, sections, sway, side, mass);
    let inertia = yaw_inertia(mass, s.length, s.beam);
    (
        sway + (force / mass - u * rate) * DT,
        rate + moment / inertia * DT,
    )
}

/// A surface ship's turn and the way it costs (one law with the boats', [`HullSteer`]): the
/// rudder's force ([`rudder_force`]; the screws' push this step, [`ship_push`]; the air's
/// [`handling::RUDDER_OUT_OF_WATER`] share of its drag while its point is out of the water,
/// [`ship_rudder_wet`]; × the rudder's `efficiency`) against the sections' sideways
/// resistance by the surfaced `LR` line ([`turn_motion`]). The way is lost to the rudder's
/// force by the sine of its angle, to the side-by-side sections' forward flows differing by
/// the turn rate × a quarter of the beam (the ship's own resistance law ahead) and gained
/// from the drift turning into her heading (`v·r`); no turning term. At rest with her
/// screws stopped the last of the drift and the turn die out.
fn ship_turn(
    p: &ShipParams,
    steer: &HullSteer,
    d: &SpeedDynamics,
    row: &mut Row,
    body: &mut Body,
    efficiency: f64,
) {
    let (u, r, delta) = (body.speed, body.turn_rate, row.helm.rudder);
    let mass = steer.mass;
    let push = ship_push(d, row.throttle, p.max_force, u) * mass;
    let wet = ship_rudder_wet(p, steer, row, body);
    let rudder = rudder_force(steer, u, row.sway, r, delta, push, wet, efficiency);
    let sections = steer.sections();
    let along = if u > 0.0 {
        vertical::no_overshoot(rudder * delta.sin(), u, mass, DT)
    } else {
        0.0
    };
    // The side-by-side sections' extra resistance per mass (her law ahead at each flow).
    let side = r * 0.25 * steer.beam;
    let ahead = sections
        .iter()
        .zip(SIDE_BY_SIDE)
        .map(|(sec, at)| sec.share * d.drag(u + at * side))
        .sum::<f64>()
        - d.drag(u);
    let sway = row.sway;
    let next = u - (along / mass + ahead) * DT + sway * r * DT;
    let (drift, turn) = turn_motion(steer, u, r, &sections, sway, rudder * delta.cos(), mass);
    row.sway = drift;
    body.turn_rate = turn;
    body.position += starboard(body.heading) * row.sway * DT;
    // With her screws stopped the turn's losses stop her but never carry her the other way
    // (as the engines' law, `engine::ship_way`).
    body.speed = if u == 0.0 || (row.throttle == 0.0 && next * u < 0.0) {
        0.0
    } else {
        next
    };
    let length = steer.length;
    if body.speed == 0.0
        && row.throttle == 0.0
        && row.sway.abs() < model::REST_SPEED
        && (body.turn_rate * length).abs() < model::REST_SPEED
    {
        row.sway = 0.0;
        body.turn_rate = 0.0;
    }
}

/// A surface ship's screws' push per unit of mass (m/s²) at the revolution share `r` and
/// the speed `v` (m/s): [`super::engine::ship_way`]'s law (the power that holds the
/// revolutions' steady speed over the speed, at least [`MIN_PUSH_SPEED`], astern
/// [`handling::SHIP_ASTERN`] of it, held to `max_force` × g where that is not 0).
fn ship_push(d: &SpeedDynamics, r: f64, max_force: f64, v: f64) -> f64 {
    let steady = (r * d.max_speed).abs();
    let power = d.drag(steady) * steady * d.thrust_share.clamp(0.0, 1.0);
    let mut push = r.signum() * power / v.abs().max(MIN_PUSH_SPEED);
    if r < 0.0 {
        push *= handling::SHIP_ASTERN;
    }
    if max_force > 0.0 {
        let most = max_force * model::G;
        push = push.clamp(-most, most);
    }
    if r == 0.0 { 0.0 } else { push }
}

/// A ship's rudder in the water (1) or out of it ([`handling::RUDDER_OUT_OF_WATER`]): its
/// point, [`handling::RUDDER_DEPTH_SHARE`] of her draught under her waterline at the rudder's
/// place, against the water the hull meets there (its midship height and slope less the
/// hull's own wave motion, `waves::WaveView`, as her sections and screws), her hull at her
/// body's calm heave and trim (a flooded ship trimmed by the bow lifts her rudder, also in a
/// calm sea) plus that wave motion; in the water for a hull whose data gives no draught
/// (*ours*: no height to place the rudder by).
fn ship_rudder_wet(p: &ShipParams, steer: &HullSteer, row: &Row, body: &Body) -> f64 {
    let calm = (body.position.y, body.pitch);
    rudder_wet_in(&row.waves.view(), calm, steer.place, p.hull.draught)
}

/// [`ship_rudder_wet`] for the wave view `view`, the body's calm `(heave, pitch)` (m above
/// the floating line, rad bow up), the rudder's `place` (m, + forward of midship) and the
/// hull's `draught` (m).
fn rudder_wet_in(view: &super::waves::WaveView, calm: (f64, f64), place: f64, draught: f64) -> f64 {
    if draught <= 0.0 {
        return 1.0;
    }
    let (water, wave) = if view.active {
        (view.hull_surface + place * view.slope.tan(), view.pose)
    } else {
        (0.0, super::waves::WavePose::default())
    };
    let hull = calm.0 + wave.heave + place * (calm.1 + wave.pitch).sin();
    let depth = handling::RUDDER_DEPTH_SHARE * draught + water - hull;
    if depth > 0.0 {
        1.0
    } else {
        handling::RUDDER_OUT_OF_WATER
    }
}

/// The yaw inertia (kg·m²) of a hull of `mass` (kg), `length` and `beam` (m): `m·(L² + B²)/12`,
/// a solid block (twoteam/diving_spec_two_team.md 9.5 (A), round 6).
pub fn yaw_inertia(mass: f64, length: f64, beam: f64) -> f64 {
    (mass * (length * length + beam * beam) / 12.0).max(1.0)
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
/// stern (the water the hull meets at midship and its slope,
/// `waves::WaveView::hull_surface`), over the blade's reach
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
        view.hull_surface - aft * view.slope.tan()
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
    charge_screw_share(p, row, cap) * r0
}

/// The charging diesel's screw at its share x of its full revolutions with one diesel
/// damaged (x of [`charge_revolutions`]): the shaft's revolutions over the diesels' rated
/// ones, within the revolutions' cap `cap`; 0 without rated revolutions.
fn charge_screw_share(p: &SubmarineParams, row: &Row, cap: f64) -> f64 {
    let rated = p.rated_rpm(true);
    if rated > 0.0 {
        (row.shaft_rpm.abs() / rated).min(cap.min(1.0))
    } else {
        0.0
    }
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
/// the snorkel head stands above the calm sea, the keel no deeper than the line at the
/// mast's state, `line` ([`SubmarineParams::snorkel_line_at`]); the waves at the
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
    line: f64,
) {
    let keel = p.keel_depth(body);
    row.valve_shut = 0.0;
    row.snorkelling = row.snorkel_ordered && !no_fuel && !surfaced && keel <= line;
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

/// The rudder: the course helmsman's order or the held angle, moved at `rate_factor` × the
/// handling's rate (the steering crew × the rudder's health).
pub(super) fn step_rudder(
    h: &Handling,
    length: f64,
    submerged: bool,
    row: &mut Row,
    body: &Body,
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

#[cfg(test)]
mod tests {
    use super::super::waves::{WavePose, WaveView};
    use super::*;

    /// A hull riding the water she meets (at `Waves amplitude` 0.5, half the drawn sea)
    /// keeps her rudder wet in the drawn sea's trough, as `sections_in_waves` keeps her
    /// sections there (both judged against `hull_surface`); only water falling away from
    /// her own motion bares it.
    #[test]
    fn a_ship_riding_a_half_amplitude_sea_keeps_her_rudder_wet() {
        let (draught, place) = (8.0, -60.0);
        for (drawn, slope) in [(-6.0, 0.05), (6.0, -0.05), (-6.0, -0.05)] {
            let water = 0.5 * drawn;
            let view = WaveView {
                active: true,
                pose: WavePose {
                    heave: water,
                    pitch: slope,
                    roll: 0.0,
                },
                surface: drawn,
                hull_surface: water,
                slope,
            };
            let wet = rudder_wet_in(&view, (0.0, 0.0), place, draught);
            assert_eq!(wet, 1.0, "{drawn} {slope}");
        }
        // The water falling away under a hull that does not follow it bares the rudder.
        let dry = WaveView {
            active: true,
            pose: WavePose::default(),
            surface: -12.0,
            hull_surface: -6.0,
            slope: 0.0,
        };
        assert_eq!(
            rudder_wet_in(&dry, (0.0, 0.0), place, draught),
            handling::RUDDER_OUT_OF_WATER
        );
        assert_eq!(
            rudder_wet_in(&WaveView::default(), (0.0, 0.0), place, draught),
            1.0
        );
    }

    /// A flooded ship trimmed by the bow lifts her rudder in a calm sea: 5° by the bow
    /// raises a rudder 60 m aft by about 5.2 m, more than half a 7.8 m draught; sunk deeper
    /// as well, it stays in the water.
    #[test]
    fn a_ship_trimmed_by_the_bow_bares_her_rudder_in_a_calm_sea() {
        let (draught, place) = (7.8, -60.0);
        let calm = WaveView::default();
        let by_the_bow = -5f64.to_radians();
        assert_eq!(
            rudder_wet_in(&calm, (0.0, by_the_bow), place, draught),
            handling::RUDDER_OUT_OF_WATER
        );
        assert_eq!(
            rudder_wet_in(&calm, (-2.0, by_the_bow), place, draught),
            1.0
        );
        assert_eq!(rudder_wet_in(&calm, (0.0, 0.0), place, draught), 1.0);
    }
}
