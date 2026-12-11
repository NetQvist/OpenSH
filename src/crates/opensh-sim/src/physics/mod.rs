//! Ship and submarine motion (owner: physics; model in `documentation/simulation.md`,
//! "Physics").
//!
//! Per tick, for every live ship and submarine (torpedoes are moved by `weapons`):
//! telegraph → engine throttle → speed (thrust against quadratic + linear drag); rudder
//! (rate-limited, set by the course helmsman or held) → turn rate (Nomoto first order);
//! submarines: depth helmsman → vertical speed (ballast + dive planes, crash dive),
//! diesel on the surface and electric below, battery; cosmetic pitch and heel.
//! Plain `f64` arithmetic in unit order: deterministic.

pub mod model;
pub mod params;

pub use params::{
    Depths, Endurance, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
    SubmarineParams, Telegraph,
};

use crate::command::{Command, EngineOrder, Order};
use crate::event::SimEvent;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;

use model::SpeedDynamics;

/// The orders a unit's helm is following (what the player's instruments show).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helm {
    /// Telegraph.
    pub telegraph: EngineOrder,
    /// Course to hold (radians), if any.
    pub ordered_course: Option<f64>,
    /// Depth to hold (metres).
    pub ordered_depth: f64,
    /// Current rudder angle (radians, positive = starboard).
    pub rudder: f64,
}

impl Default for Helm {
    fn default() -> Self {
        Self {
            telegraph: EngineOrder::Stop,
            ordered_course: None,
            ordered_depth: 0.0,
            rudder: 0.0,
        }
    }
}

/// Per-unit physics state.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    helm: Helm,
    /// Rudder angle ordered (held, or set by the course helmsman).
    rudder_order: f64,
    /// Engine output as a signed fraction of flank (follows the telegraph).
    throttle: f64,
    /// A crash dive is in progress.
    crash: bool,
    /// Battery charge 0..1 (submarines).
    battery: f64,
    /// Main ballast tanks flooded, 0 (surfaced trim) ..1 (diving trim).
    flood: f64,
    /// The helm was initialised from the spawn body.
    ready: bool,
    /// Orders received before the first update (they win over the spawn defaults).
    telegraph_ordered: bool,
    depth_ordered: bool,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            helm: Helm::default(),
            rudder_order: 0.0,
            throttle: 0.0,
            crash: false,
            battery: 1.0,
            flood: 0.0,
            ready: false,
            telegraph_ordered: false,
            depth_ordered: false,
        }
    }
}

/// Physics table: one row per unit.
#[derive(Debug, Clone, Default)]
pub struct PhysicsState {
    rows: Vec<Row>,
}

impl PhysicsState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(Row::default());
    }

    /// The helm of a unit.
    pub fn helm(&self, id: UnitId) -> Helm {
        self.rows[id.index()].helm
    }

    /// Battery charge 0..1 (1 for units without a battery).
    pub fn battery(&self, id: UnitId) -> f64 {
        self.rows[id.index()].battery
    }

    /// True while a crash dive is in progress.
    pub fn crash_diving(&self, id: UnitId) -> bool {
        self.rows[id.index()].crash
    }

    /// Engine output as a signed fraction of flank speed (follows the telegraph).
    pub fn throttle(&self, id: UnitId) -> f64 {
        self.rows[id.index()].throttle
    }
}

impl SubmarineParams {
    /// Keel depth (what the depth gauge shows) of a boat whose reference point is at
    /// `body`: the reference point is at sea level when surfaced, where the keel is at
    /// [`Depths::surface`].
    pub fn keel_depth(&self, body: &Body) -> f64 {
        body.depth() + self.depths.surface
    }

    /// True if the boat at `body` is on the surface (diesel propulsion).
    pub fn surfaced(body: &Body) -> bool {
        body.depth() <= model::SURFACED_TOLERANCE
    }
}

/// Applies a helm/engine/depth order (fire orders are the weapons module's).
pub fn apply_order(state: &mut SimState, order: Order) {
    let crash_depth = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => Some(p.depths.crash),
        _ => None,
    };
    let row = &mut state.physics.rows[order.unit.index()];
    match order.command {
        Command::Telegraph(t) => {
            row.helm.telegraph = t;
            row.telegraph_ordered = true;
        }
        Command::Course(c) => row.helm.ordered_course = Some(model::wrap_heading(c)),
        Command::Rudder(r) => {
            row.helm.ordered_course = None;
            row.rudder_order = r;
        }
        Command::Depth(d) => {
            row.helm.ordered_depth = d.max(0.0);
            row.crash = false;
            row.depth_ordered = true;
        }
        Command::CrashDive => {
            if let Some(depth) = crash_depth {
                row.helm.ordered_depth = depth;
                row.helm.telegraph = EngineOrder::Flank;
                row.crash = true;
                row.depth_ordered = true;
                row.telegraph_ordered = true;
            }
        }
        Command::Fire { .. } => {}
    }
}

/// Integrates one tick of motion for every live ship and submarine.
pub fn update(state: &mut SimState, _events: &mut Vec<SimEvent>) {
    for i in 0..state.units.len() {
        let info = &state.units[i];
        if !info.alive || info.kind == UnitKind::Torpedo {
            continue;
        }
        let class = &state.classes[info.class.0 as usize];
        let id = UnitId(i as u32);
        let hurt = Hurt {
            speed_factor: state.damage.speed_factor(id).clamp(0.0, 1.0),
            sinking: state.damage.is_sinking(id),
            flooding: state.damage.flooding(id) > 0.0,
        };
        let body = &mut state.bodies[i];
        let row = &mut state.physics.rows[i];
        match &class.params {
            ClassParams::Ship(p) => step_ship(p, row, body, hurt),
            ClassParams::Submarine(p) => step_submarine(p, row, body, hurt),
            ClassParams::Torpedo(_) => {}
        }
    }
}

/// Initialises the helm from the spawn body unless orders came first: engines at the
/// spawn speed (telegraph shows the nearest step), ordered depth = spawn depth.
fn init_row(row: &mut Row, body: &Body, telegraph: &Telegraph, max_speed: f64, keel: f64) {
    if row.ready {
        return;
    }
    row.ready = true;
    if !row.telegraph_ordered && max_speed > 0.0 {
        let fraction = body.speed / max_speed;
        row.throttle = fraction.clamp(-1.0, 1.0);
        let mut best = (f64::INFINITY, EngineOrder::Stop);
        for order in ALL_ORDERS {
            let d = (telegraph.fraction(order) - fraction).abs();
            if d < best.0 {
                best = (d, order);
            }
        }
        row.helm.telegraph = best.1;
    }
    if !row.depth_ordered {
        row.helm.ordered_depth = keel;
    }
    if body.depth() > model::SURFACED_TOLERANCE {
        row.flood = 1.0;
    }
}

const ALL_ORDERS: [EngineOrder; 9] = [
    EngineOrder::FullAstern,
    EngineOrder::HalfAstern,
    EngineOrder::SlowAstern,
    EngineOrder::Stop,
    EngineOrder::Slow,
    EngineOrder::OneThird,
    EngineOrder::Standard,
    EngineOrder::Full,
    EngineOrder::Flank,
];

/// What the damage system reports for a unit this tick.
#[derive(Debug, Clone, Copy)]
struct Hurt {
    /// Share of the engines' speed still available (`DamageState::speed_factor`).
    speed_factor: f64,
    /// Sinking: damage owns the whole pose except the horizontal track.
    sinking: bool,
    /// Flooding: damage owns height, pitch and roll of surface ships.
    flooding: bool,
}

fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.max_speed *= hurt.speed_factor;
    step_engine(&p.telegraph, &dynamics, row, body);
    step_steering(p, row, body);
    // Surface ships have no heave here: height belongs to damage (flooding, sinking).
    advance(body, false);
    if !(hurt.sinking || hurt.flooding) {
        body.pitch = model::lag(body.pitch, 0.0, model::PITCH_TAU, DT);
        step_heel(body, false);
    }
}

fn step_submarine(p: &SubmarineParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    let ship = &p.ship;
    let surfaced = SubmarineParams::surfaced(body);
    let max_speed = if surfaced {
        ship.max_speed()
    } else {
        p.electric.max_speed
    };
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));

    // Engines: diesels on the surface, electric motors below (no thrust on a flat battery).
    let mut dynamics = if surfaced {
        SpeedDynamics::new(&ship.propulsion, ship.mass)
    } else {
        SpeedDynamics::new(&p.electric, p.submerged_mass.max(ship.mass))
    };
    if !surfaced && row.battery <= 0.0 {
        dynamics.max_speed = 0.0;
    }
    dynamics.max_speed *= hurt.speed_factor;
    step_engine(&ship.telegraph, &dynamics, row, body);
    step_battery(p, row, body, surfaced);
    step_steering(ship, row, body);
    if hurt.sinking {
        // Damage drives a sinking boat's depth and attitude.
        advance(body, false);
        return;
    }

    // Depth: the helmsman orders a vertical speed, ballast and planes follow with a lag.
    // Surfacing aims above sea level (positive buoyancy), so the boat reaches it.
    let target =
        match row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max) - p.depths.surface {
            0.0 => -model::SURFACE_MARGIN,
            t => t,
        };
    let error = target - body.depth();
    // Ballast: flooded to go down, blown to come up.
    row.flood = if target > 0.0 {
        let time = if row.crash {
            model::FLOOD_TIME_CRASH
        } else {
            model::FLOOD_TIME
        };
        (row.flood + DT / time).min(1.0)
    } else {
        (row.flood - DT / model::BLOW_TIME).max(0.0)
    };
    let wanted = model::depth_rate(error, body.speed, row.crash, row.flood);
    body.vertical_speed = model::lag(body.vertical_speed, wanted, model::VERTICAL_TAU, DT);
    advance(body, true);
    if body.position.y > 0.0 {
        body.position.y = 0.0;
        body.vertical_speed = body.vertical_speed.min(0.0);
    }
    if row.crash && (p.keel_depth(body) - p.depths.crash).abs() < model::CRASH_REACHED {
        row.crash = false;
    }

    let pitch = if body.depth() > 0.0 || body.vertical_speed != 0.0 {
        body.vertical_speed
            .atan2(body.speed.abs().max(model::PITCH_MIN_SPEED))
            .clamp(-model::MAX_PITCH, model::MAX_PITCH)
    } else {
        0.0
    };
    body.pitch = model::lag(body.pitch, pitch, model::PITCH_TAU, DT);
    step_heel(body, !SubmarineParams::surfaced(body));
}

/// Throttle follows the telegraph; speed follows the throttle.
fn step_engine(telegraph: &Telegraph, dynamics: &SpeedDynamics, row: &mut Row, body: &mut Body) {
    // Until the first telegraph order the engines keep the spawn speed.
    let wanted = if row.telegraph_ordered {
        telegraph.fraction(row.helm.telegraph)
    } else {
        row.throttle
    };
    row.throttle = model::approach(row.throttle, wanted, model::THROTTLE_RATE * DT);
    body.speed = dynamics.step(body.speed, row.throttle, DT);
}

/// Battery: drains submerged with the cube of the speed (endurance from `Ranges.Submerged`),
/// recharges on the surface.
fn step_battery(p: &SubmarineParams, row: &mut Row, body: &Body, surfaced: bool) {
    let e = p.range_submerged;
    if surfaced {
        row.battery = (row.battery + DT / model::RECHARGE_TIME).min(1.0);
    } else if e.range > 0.0 && e.speed > 0.0 {
        let seconds_at_ref = e.range / e.speed;
        let ratio = body.speed.abs() / e.speed;
        row.battery = (row.battery - ratio * ratio * ratio * DT / seconds_at_ref).max(0.0);
    }
}

/// Rudder (helmsman or held angle, rate-limited) and turn rate.
fn step_steering(p: &ShipParams, row: &mut Row, body: &mut Body) {
    let length = p.hull.length;
    if let Some(course) = row.helm.ordered_course {
        let error = model::angle_diff(course, body.heading);
        row.rudder_order =
            model::helm_rudder(error, body.turn_rate, body.speed, length, p.max_rudder);
    }
    let order = row.rudder_order.clamp(-p.max_rudder, p.max_rudder);
    row.helm.rudder = model::approach(row.helm.rudder, order, model::RUDDER_RATE * DT);
    body.turn_rate = model::yaw_step(body.turn_rate, row.helm.rudder, body.speed, length, DT);
}

/// Moves the reference point along the heading and turns (and up/down if `vertical`).
fn advance(body: &mut Body, vertical: bool) {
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
fn step_heel(body: &mut Body, submerged: bool) {
    let lateral = body.speed * body.turn_rate / model::G;
    let sign = if submerged { 1.0 } else { -1.0 };
    let target = (sign * model::HEEL_GAIN * lateral).clamp(-model::MAX_ROLL, model::MAX_ROLL);
    body.roll = model::lag(body.roll, target, model::ROLL_TAU, DT);
}
