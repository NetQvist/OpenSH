//! Ship and submarine motion (owner: physics; model in `documentation/simulation.md`,
//! "Physics").
//!
//! Per tick, for every live ship and submarine (torpedoes are moved by `weapons`):
//! telegraph or ordered speed → engine throttle → speed (thrust against quadratic + linear
//! drag, plus the turn drag); rudder
//! (rate-limited, set by the course helmsman or held) → turn rate (Nomoto first order);
//! submarines: depth helmsman → vertical speed (ballast + dive planes, crash dive),
//! diesel on the surface and electric below, battery; cosmetic pitch and heel; speed loss
//! in waves; then the wave motion of the hull ([`waves`]: heave, pitch and roll from the
//! sea, an offset on the calm-water pose). Plain `f64` arithmetic in unit order:
//! deterministic.

pub mod handling;
pub mod model;
pub mod params;
pub mod waves;

pub use params::{
    Depths, Endurance, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
    SubmarineParams, Telegraph,
};

use crate::attention::AttentionReason;
use crate::command::{Command, EngineOrder, Order};
use crate::crew::{self, System};
use crate::damage::BoatSystem;
use crate::event::SimEvent;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;

pub use handling::{Handling, Machinery};
use model::SpeedDynamics;
pub use waves::{HullResponse, WavePose, WaveView};

/// The orders a unit's helm is following (what the player's instruments show).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helm {
    /// Telegraph (with an ordered speed: the step nearest to it).
    pub telegraph: EngineOrder,
    /// Exact speed to hold (m/s), if one was ordered (`Command::Speed`).
    pub ordered_speed: Option<f64>,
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
            ordered_speed: None,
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
    /// A depth order is under way; reported once reached (attention, player only).
    depth_pending: bool,
    /// Wave motion.
    waves: waves::WaveRow,
    /// Direction the engines last turned (+1 ahead, −1 astern, 0 not yet).
    engine_dir: f64,
    /// Time spent at stop waiting for the engines to reverse (s).
    reversing: f64,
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
            depth_pending: false,
            waves: waves::WaveRow::default(),
            engine_dir: 0.0,
            reversing: 0.0,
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
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let mut row = Row::default();
        row.waves.response = match &class.params {
            ClassParams::Ship(p) => Some(HullResponse::for_ship(p, false)),
            ClassParams::Submarine(p) => Some(HullResponse::for_ship(&p.ship, true)),
            ClassParams::Torpedo(_) => None,
        };
        self.rows.push(row);
    }

    /// A unit's wave motion and the water around it this tick (all zero in a calm or
    /// unmodelled sea, for torpedoes and for units whose pose damage owns).
    pub fn waves(&self, id: UnitId) -> WaveView {
        self.rows
            .get(id.index())
            .map_or_else(WaveView::default, |r| r.waves.view())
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
    let sub = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => Some(p.clone()),
        _ => None,
    };
    let body = state.bodies[order.unit.index()];
    // A depth order is "pending" (reported when reached) if it moves the boat.
    let moves = |depth: f64| {
        sub.as_ref().is_some_and(|p| {
            let to = depth.clamp(p.depths.surface, p.depths.max);
            (to - p.keel_depth(&body)).abs() > model::DEPTH_REACHED
        })
    };
    let row = &mut state.physics.rows[order.unit.index()];
    match order.command {
        Command::Telegraph(t) => {
            row.helm.telegraph = t;
            row.helm.ordered_speed = None;
            row.telegraph_ordered = true;
        }
        Command::Speed(v) => {
            if v.is_finite() {
                row.helm.ordered_speed = Some(v);
                row.telegraph_ordered = true;
            }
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
            row.depth_pending = moves(row.helm.ordered_depth);
        }
        Command::CrashDive => {
            if let Some(depth) = sub.as_ref().map(|p| p.depths.crash) {
                row.helm.ordered_depth = depth;
                row.helm.telegraph = EngineOrder::Flank;
                row.helm.ordered_speed = None;
                row.depth_pending = moves(depth);
                row.crash = true;
                row.depth_ordered = true;
                row.telegraph_ordered = true;
            }
        }
        Command::Fire { .. }
        | Command::Tdc(_)
        | Command::SilentRunning(_)
        | Command::SonarPing { .. }
        | Command::Crew(_) => {}
    }
}

/// Integrates one tick of motion for every live ship and submarine. Emits an attention
/// event when the player's boat reaches an ordered depth.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let sea = WaveSea::new(state);
    let clock = waves::SeaClock::new(&state.sea, state.tick);
    for i in 0..state.units.len() {
        let info = &state.units[i];
        if !info.alive || info.kind == UnitKind::Torpedo {
            continue;
        }
        let class = &state.classes[info.class.0 as usize];
        let player = info.player;
        let id = UnitId(i as u32);
        let hurt = Hurt {
            speed_factor: state.damage.speed_factor(id).clamp(0.0, 1.0),
            sinking: state.damage.is_sinking(id),
            flooding: state.damage.flooding(id) > 0.0,
            ..Hurt::of(state, id)
        };
        let body = &mut state.bodies[i];
        let row = &mut state.physics.rows[i];
        match &class.params {
            ClassParams::Ship(p) => {
                let hurt = Hurt {
                    speed_factor: hurt.speed_factor * sea.speed_factor(p, body),
                    ..hurt
                };
                step_ship(p, row, body, hurt);
                let mode = if hurt.sinking || hurt.flooding {
                    waves::Mode::Off
                } else {
                    sea.mode(body, player)
                };
                row.waves.step(i as u32, state.tick, body, mode, &clock);
            }
            ClassParams::Submarine(p) => {
                let hurt = if SubmarineParams::surfaced(body) {
                    Hurt {
                        speed_factor: hurt.speed_factor * sea.speed_factor(&p.ship, body),
                        ..hurt
                    }
                } else {
                    hurt
                };
                step_submarine(p, row, body, hurt);
                let mode = if hurt.sinking {
                    waves::Mode::Off
                } else {
                    sea.mode(body, player)
                };
                row.waves.step(i as u32, state.tick, body, mode, &clock);
                if row.depth_pending && depth_reached(p, row, body) {
                    row.depth_pending = false;
                    if player {
                        let depth = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
                        let depth = if depth <= p.depths.surface {
                            0.0
                        } else {
                            depth
                        };
                        events.push(AttentionReason::DepthReached { depth }.event(state.tick));
                    }
                }
            }
            ClassParams::Torpedo(_) => {}
        }
    }
}

/// What physics needs of the sea this tick.
struct WaveSea {
    /// Waves to ride.
    waves: bool,
    hs: f64,
    direction: glam::DVec2,
    amplitude: f64,
    config: crate::sea::WaveConfig,
    /// The player's boat position (detail range centre).
    player: Option<glam::DVec3>,
}

impl WaveSea {
    fn new(state: &SimState) -> Self {
        let config = state.sea.config();
        Self {
            waves: state.sea.has_waves(),
            hs: state.sea.significant_height(),
            direction: state.sea.wave_direction(),
            amplitude: config.amplitude,
            config,
            player: state.player().map(|p| state.bodies[p.index()].position),
        }
    }

    /// Share of the maximum speed kept in this sea (surface hulls).
    fn speed_factor(&self, p: &ShipParams, body: &Body) -> f64 {
        model::wave_speed_factor(self.hs, p.hull.length, body.heading, self.direction)
    }

    /// Whether the unit at `body` is sampled, and with which gain.
    fn mode(&self, body: &Body, player: bool) -> waves::Mode {
        if !self.waves {
            return waves::Mode::Free;
        }
        let near = player
            || self.player.is_none_or(|p| {
                waves::horizontal_distance(p, body.position) <= waves::DETAIL_RANGE
            });
        let gain = self.amplitude * self.config.depth_factor(body.depth());
        if near && gain * self.hs >= waves::MIN_MOTION {
            waves::Mode::Sampled(gain)
        } else {
            waves::Mode::Free
        }
    }
}

/// True when the boat is at its ordered depth (surfaced for an order to the surface).
fn depth_reached(p: &SubmarineParams, row: &Row, body: &Body) -> bool {
    let to = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
    if to <= p.depths.surface {
        body.position.y >= 0.0
    } else {
        (p.keel_depth(body) - to).abs() < model::DEPTH_REACHED
    }
}

/// Initialises the helm from the spawn body: engines at the spawn speed (the telegraph
/// shows the nearest step unless ordered), ordered depth = spawn depth.
fn init_row(row: &mut Row, body: &Body, telegraph: &Telegraph, max_speed: f64, keel: f64) {
    if row.ready {
        return;
    }
    row.ready = true;
    if max_speed > 0.0 {
        // A unit spawned under way has its engines running, even if an order came first.
        let fraction = body.speed / max_speed;
        row.throttle = fraction.clamp(-1.0, 1.0);
        if row.throttle != 0.0 {
            row.engine_dir = row.throttle.signum();
        }
        if !row.telegraph_ordered {
            row.helm.telegraph = nearest_step(telegraph, fraction);
        }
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

/// What the damage system and the crew allow a unit this tick.
#[derive(Debug, Clone, Copy)]
struct Hurt {
    /// Share of the engines' speed still available (`DamageState::speed_factor`).
    speed_factor: f64,
    /// Sinking: damage owns the whole pose except the horizontal track.
    sinking: bool,
    /// Flooding: damage owns height, pitch and roll of surface ships.
    flooding: bool,
    /// Share of the plant's maximum speed the crew and the machinery deliver, 0..1.
    plant: f64,
    /// Crew factor on the depth rate (diving), 0..1.25.
    diving: f64,
    /// Health of the dive planes, 0..1 (scales their share of the depth rate).
    planes: f64,
    /// Crew × rudder health factor on the rudder rate.
    steering: f64,
    /// Flooded share of the reserve buoyancy (submarines), 0..1.
    heavy: f64,
    /// The battery drains (`Realism::limited_batteries`).
    battery_drain: bool,
}

impl Hurt {
    /// Crew efficiency (`crew::efficiency`, 1.0 without a crew) and boat system health
    /// (`DamageState::system_health`, 1.0 for ships) for unit `id`.
    fn of(state: &SimState, id: UnitId) -> Self {
        let health = |s| state.damage.system_health(id, s);
        let eff = |s| crew::efficiency(state, id, s);
        let surfaced = SubmarineParams::surfaced(&state.bodies[id.index()]);
        let engines = if surfaced {
            health(BoatSystem::Diesels)
        } else {
            health(BoatSystem::ElectricMotors)
        };
        let submarine = state.units[id.index()].kind == UnitKind::Submarine;
        Self {
            speed_factor: 1.0,
            sinking: false,
            flooding: false,
            // GUESS: a crew above Normal does not push the plant past its rating.
            plant: eff(System::Propulsion).min(1.0) * engines * health(BoatSystem::Propellers),
            diving: eff(System::Diving),
            planes: 0.5 * (health(BoatSystem::BowPlanes) + health(BoatSystem::SternPlanes)),
            steering: eff(System::Steering) * health(BoatSystem::Rudder),
            heavy: if submarine {
                state.damage.flooding(id)
            } else {
                0.0
            },
            battery_drain: state.realism.limited_batteries,
        }
    }
}

fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
    let handling = Handling::for_ship(p);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.astern = handling.machinery.astern_factor();
    dynamics.turn_drag = handling.turn_drag;
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    step_engine(
        &p.telegraph,
        &dynamics,
        handling.machinery,
        p.max_speed(),
        p.hull.length,
        row,
        body,
    );
    step_steering(&handling, p.hull.length, false, row, body, hurt.steering);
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
        SpeedDynamics::new(
            &p.electric,
            p.submerged_mass.max(ship.mass) * model::FREE_FLOODING_MASS,
        )
    };
    if !surfaced && row.battery <= 0.0 {
        dynamics.max_speed = 0.0;
    }
    dynamics.max_speed *= hurt.speed_factor * hurt.plant;
    step_engine(
        &ship.telegraph,
        &dynamics,
        Machinery::Submarine,
        max_speed,
        ship.hull.length,
        row,
        body,
    );
    step_battery(p, row, body, surfaced, hurt.battery_drain);
    let handling = Handling {
        max_rudder: ship.max_rudder,
        ..Handling::SUBMARINE
    };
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

    // Depth: the helmsman orders a vertical speed, ballast and planes follow with a lag.
    // Surfacing aims above sea level (positive buoyancy), so the boat reaches it.
    let target =
        match row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max) - p.depths.surface {
            0.0 => -model::SURFACE_MARGIN,
            t => t,
        };
    let error = target - body.depth();
    // Ballast: flooded to go down, blown to come up (at the diving crew's pace).
    row.flood = if target > 0.0 {
        let time = if row.crash {
            model::FLOOD_TIME_CRASH
        } else {
            model::FLOOD_TIME
        };
        (row.flood + hurt.diving * DT / time).min(1.0)
    } else {
        (row.flood - hurt.diving * DT / model::BLOW_TIME).max(0.0)
    };
    // The helmsman's rate (planes at their health, crew factor), less the weight of the
    // water in the hull while the main tanks are flooded (blown tanks carry it).
    let wanted = hurt.diving
        * model::depth_rate_planes(error, body.speed, row.crash, row.flood, hurt.planes)
        - model::HEAVY_SINK_RATE * hurt.heavy * row.flood;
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

/// Throttle follows the telegraph (or the ordered speed as a fraction of the current plant's
/// undamaged maximum `plant_max`); speed follows the throttle, less the turn drag.
fn step_engine(
    telegraph: &Telegraph,
    dynamics: &SpeedDynamics,
    machinery: Machinery,
    plant_max: f64,
    length: f64,
    row: &mut Row,
    body: &mut Body,
) {
    // Until the first telegraph order the engines keep the spawn speed.
    let wanted = match row.helm.ordered_speed {
        Some(v) if row.telegraph_ordered => {
            let fraction = speed_fraction(telegraph, v, plant_max);
            row.helm.telegraph = nearest_step(telegraph, fraction);
            fraction
        }
        _ if row.telegraph_ordered => telegraph.fraction(row.helm.telegraph),
        _ => row.throttle,
    };
    row.throttle = engine_step(row, wanted, machinery);
    body.speed = dynamics.step_turning(body.speed, row.throttle, body.turn_rate, length, DT);
}

/// The throttle after one tick towards `wanted` at the machinery's rate; reversing passes
/// through stop and waits there the machinery's reversing time.
fn engine_step(row: &mut Row, wanted: f64, machinery: Machinery) -> f64 {
    let rate = machinery.throttle_rate() * DT;
    let t = row.throttle;
    if t != 0.0 && wanted != 0.0 && wanted.signum() != t.signum() {
        // Come down to stop first.
        return model::approach(t, 0.0, rate);
    }
    if t == 0.0 && wanted != 0.0 && row.engine_dir != 0.0 && wanted.signum() != row.engine_dir {
        row.reversing += DT;
        if row.reversing + 1e-9 < machinery.reverse_time() {
            return 0.0;
        }
        row.engine_dir = wanted.signum();
    }
    row.reversing = 0.0;
    let next = model::approach(t, wanted, rate);
    if next != 0.0 {
        row.engine_dir = next.signum();
    }
    next
}

/// The engine fraction for an exact speed `v`: `v / plant_max`, clamped to the telegraph's
/// range (full astern … flank).
fn speed_fraction(telegraph: &Telegraph, v: f64, plant_max: f64) -> f64 {
    if plant_max <= 0.0 {
        return 0.0;
    }
    let lowest = telegraph.fractions.iter().copied().fold(0.0, f64::min);
    let highest = telegraph.fractions.iter().copied().fold(0.0, f64::max);
    (v / plant_max).clamp(lowest, highest)
}

/// The telegraph step whose fraction is nearest `fraction`.
fn nearest_step(telegraph: &Telegraph, fraction: f64) -> EngineOrder {
    let mut best = (f64::INFINITY, EngineOrder::Stop);
    for order in ALL_ORDERS {
        let d = (telegraph.fraction(order) - fraction).abs();
        if d < best.0 {
            best = (d, order);
        }
    }
    best.1
}

/// Battery: drains submerged with the cube of the speed (endurance from `Ranges.Submerged`),
/// recharges on the surface.
fn step_battery(p: &SubmarineParams, row: &mut Row, body: &Body, surfaced: bool, drain: bool) {
    let e = p.range_submerged;
    if surfaced {
        row.battery = (row.battery + DT / model::RECHARGE_TIME).min(1.0);
    } else if drain && e.range > 0.0 && e.speed > 0.0 {
        let seconds_at_ref = e.range / e.speed;
        let ratio = body.speed.abs() / e.speed;
        row.battery = (row.battery - ratio * ratio * ratio * DT / seconds_at_ref).max(0.0);
    }
}

/// Rudder (helmsman or held angle, rate-limited at `rate_factor` × the handling's rate:
/// steering crew × rudder health) and turn rate (submerged: the submerged gain law).
fn step_steering(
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
