//! Ship and submarine motion (owner: physics; model in `documentation/simulation/physics.md`,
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

pub mod dive;
pub mod handling;
pub mod model;
pub mod orders;
pub mod params;
mod save;
pub mod vertical;
pub mod waves;

pub use params::{
    Depths, Endurance, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
    SubmarineParams, Telegraph,
};

use crate::attention::AttentionReason;
use crate::command::{Command, EngineOrder, Order};
use crate::crew::{self, System};
use crate::damage::BoatSystem;
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;
use crate::tuning::SnorkelLimit;

pub use handling::{Handling, Machinery};
use model::SpeedDynamics;
pub use waves::{HullResponse, WavePose, WaveView};

/// Largest diving-plane angle (30°): the plane dials' range (`notes/formats/interior.md`,
/// dials 6 and 7, Likely).
pub const MAX_PLANE_ANGLE: f64 = 30.0 * std::f64::consts::PI / 180.0;

/// A unit's helm: the orders and the rudder. [`PhysicsState::helm`] gives the orders as
/// given (the player's order indicators, set at once); [`PhysicsState::answered`] the
/// orders the crew has answered and the machinery follows.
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
    /// Path (glide) angle the planes hold, rad, + = up (submarines; the hull's pitch
    /// follows it up to its caps, `vertical::hull_pitch`).
    path: f64,
    /// Depth the planesmen still steer for while a new depth order reaches the planes
    /// (`planes_wait` > 0; `orders::PLANES_DELAY`).
    planes_target: f64,
    /// Seconds until the planes answer the last depth order (0 = they steer for the
    /// ordered depth).
    planes_wait: f64,
    /// Seconds a surfacing order's HP blow still waits ([`orders::BLOW_DELAY`]).
    blow_wait: f64,
    /// Blowing ballast ([`Command::BlowBallast`]): the HP blow at any depth, up at the full
    /// angle until the bow breaks.
    blowing: bool,
    /// The planes are held hard over for a crash dive, or still coming back from it: the
    /// path follows the helmsman, not the planes.
    crash_hold: bool,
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
    /// Negative tank flooded, 0..1 (submarines).
    negative: f64,
    /// HP air left as a share of the capacity (submarines).
    air: f64,
    /// Water the crew has pumped (kg, + = taken into the trim tanks, − = pumped out),
    /// trimming against suction and damage water.
    pumped: f64,
    /// The trim was set for the spawn depth and sea (the crew starts trimmed).
    trimmed: bool,
    /// Time spent at stop waiting for the engines to reverse (s).
    reversing: f64,
    /// The snorkel is ordered up.
    snorkel_ordered: bool,
    /// The diesels run on the snorkel this tick.
    snorkelling: bool,
    /// The diesels run this tick (surfaced on diesels, or on the snorkel): they charge the
    /// battery and may be overloaded (`damage::overload`).
    diesels: bool,
    /// Time the snorkel head valve has been shut (s).
    valve_shut: f64,
    /// The pumps discharged water overboard this tick (noise).
    pumping: bool,
    /// Rigged for silent running but pumping anyway: the boat is sinking past the ordered
    /// depth or too heavy (`pumps_anyway`).
    pumps_anyway: bool,
    /// Damage water pumped overboard since damage last took it, as a share of the boat's
    /// reserve buoyancy (`damage` removes it from the compartments).
    pumped_out: f64,
    /// Diving planes `[bow, stern]` (rad, + = rise; [`dive`]).
    planes: [f64; 2],
    /// Bow planes rigged out, 0 (folded) ..= 1 ([`dive::rig_bow_planes`]).
    bow_out: f64,
    /// An ordinary dive from the surface still on the diesels ([`dive::DIESEL_CHANGEOVER`]).
    diesel_dive: bool,
    /// Seconds the boat has been fully submerged in that dive.
    under_for: f64,
    /// Seconds until the diesels take over again after surfacing
    /// ([`dive::DIESEL_RESTART`]); the motors drive meanwhile.
    restart_wait: f64,
    /// The last depth order was given on the surface: the dive tank may push her down
    /// all the way to the depth ([`dive::dive_tank_target`]).
    surface_dive: bool,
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
            path: 0.0,
            planes_target: 0.0,
            planes_wait: 0.0,
            blow_wait: 0.0,
            blowing: false,
            crash_hold: false,
            ready: false,
            telegraph_ordered: false,
            depth_ordered: false,
            depth_pending: false,
            waves: waves::WaveRow::default(),
            engine_dir: 0.0,
            negative: dive::DIVE_TANK_TRIM,
            air: 1.0,
            pumped: 0.0,
            trimmed: false,
            reversing: 0.0,
            snorkel_ordered: false,
            snorkelling: false,
            diesels: false,
            valve_shut: 0.0,
            pumping: false,
            pumps_anyway: false,
            pumped_out: 0.0,
            planes: [0.0; 2],
            bow_out: 0.0,
            diesel_dive: false,
            under_for: 0.0,
            restart_wait: 0.0,
            surface_dive: false,
        }
    }
}

/// Physics table: one row per unit.
#[derive(Debug, Clone)]
pub struct PhysicsState {
    rows: Vec<Row>,
    /// Orders given to the player's crew and not yet carried out ([`orders`]), in the
    /// order given.
    pending: Vec<orders::PendingOrder>,
    /// The player's orders wait for the crew ([`orders`]); off, they act at once.
    crew_orders: bool,
}

impl Default for PhysicsState {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            pending: Vec::new(),
            crew_orders: true,
        }
    }
}

impl PhysicsState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let mut row = Row::default();
        row.waves.response = match &class.params {
            ClassParams::Ship(p) => Some(HullResponse::for_ship(p, false)),
            ClassParams::Submarine(p) => Some(HullResponse::for_ship(&p.ship, true)),
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => None,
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

    /// Whether the player's orders wait for the crew to acknowledge them ([`orders`];
    /// on by default). Off, every order acts at once (tests, tools).
    pub fn set_crew_orders(&mut self, on: bool) {
        self.crew_orders = on;
        if !on {
            self.pending.clear();
        }
    }

    /// Orders of unit `id` given to the crew and not yet acknowledged (oldest first; the
    /// order indicators already show them, [`Self::helm`]; the machinery does not follow
    /// them yet, [`Self::answered`]).
    pub fn pending_orders(&self, id: UnitId) -> impl Iterator<Item = &orders::PendingOrder> {
        self.pending.iter().filter(move |p| p.unit == id)
    }

    /// The helm of a unit as ordered: the order indicators (ordered telegraph, speed,
    /// course and depth) show the player's newest orders at once, even while the crew has
    /// not yet answered them; `rudder` is the rudder's actual angle.
    pub fn helm(&self, id: UnitId) -> Helm {
        let mut helm = self.rows[id.index()].helm;
        for p in self.pending_orders(id) {
            indicate(&mut helm, &p.shown, &p.command);
        }
        helm
    }

    /// The helm as the crew has answered it (the answering telegraph needle and what the
    /// machinery follows; equal to [`Self::helm`] when no order waits).
    pub fn answered(&self, id: UnitId) -> Helm {
        self.rows[id.index()].helm
    }

    /// The rudder angle ordered (radians, + = starboard), shown at once; `None` while a
    /// course is ordered (the helmsman sets the rudder).
    pub fn ordered_rudder(&self, id: UnitId) -> Option<f64> {
        let row = self.rows.get(id.index())?;
        let mut ordered = row
            .helm
            .ordered_course
            .is_none()
            .then_some(row.rudder_order);
        for p in self.pending_orders(id) {
            match p.command {
                Command::Rudder(r) => ordered = Some(r),
                Command::Course(_) => ordered = None,
                _ => {}
            }
        }
        ordered
    }

    /// The diving planes' angles `[bow, stern]` (radians, + = set to rise: the bow planes'
    /// leading edge up, the stern planes' trailing edge up; 0 for units without planes).
    /// The planes set the path the boat holds ([`dive`]): the stern planes turn at
    /// [`dive::STERN_PLANE_RATE`], the bow planes only once rigged out.
    pub fn planes(&self, id: UnitId) -> [f64; 2] {
        self.rows.get(id.index()).map_or([0.0; 2], |r| r.planes)
    }

    /// How far the bow planes are rigged out, 0 (folded against the hull) ..= 1 (out).
    /// Folded flat against the hull surfaced, rigged out in [`dive::BOW_UNFOLD_TIME`] when
    /// a dive is ordered ([`dive::rig_bow_planes`]).
    pub fn bow_planes_out(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.bow_out)
    }

    /// Battery charge 0..1 (1 for units without a battery).
    pub fn battery(&self, id: UnitId) -> f64 {
        self.rows[id.index()].battery
    }

    /// Sets the battery charge 0..1 (scenario scripts and tests).
    pub fn set_battery(&mut self, id: UnitId, charge: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.battery = charge.clamp(0.0, 1.0);
        }
    }

    /// HP air left as a share of the capacity (1 for units without tanks; `supplies`).
    pub fn air(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(1.0, |r| r.air)
    }

    /// Sets the HP air left, 0..1 (`supplies`: torpedo launches, diesel starts, resupply).
    pub fn set_air(&mut self, id: UnitId, share: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.air = share.clamp(0.0, 1.0);
        }
    }

    /// Main ballast tanks flooded, 0 (surfaced trim) ..1 (diving trim; 0 for ships).
    pub fn main_flooded(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.flood)
    }

    /// The dive (negative) tank flooded, 0..1; [`dive::DIVE_TANK_TRIM`] is neutral (ships
    /// keep it there).
    pub fn dive_tank(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .map_or(dive::DIVE_TANK_TRIM, |r| r.negative)
    }

    /// True while a crash dive is in progress.
    pub fn crash_diving(&self, id: UnitId) -> bool {
        self.rows[id.index()].crash
    }

    /// Engine output as a signed fraction of flank speed (follows the telegraph).
    pub fn throttle(&self, id: UnitId) -> f64 {
        self.rows[id.index()].throttle
    }

    /// The snorkel is ordered up (it may not be working: too deep, too fast, valve shut).
    pub fn snorkel_ordered(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.snorkel_ordered)
    }

    /// The diesels run on the snorkel (submerged, head valve open).
    pub fn snorkelling(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.snorkelling)
    }

    /// The diesels run (surfaced on diesels, or on the snorkel; submarines only).
    pub fn diesels_running(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.diesels)
    }

    /// The snorkel head valve is shut by the sea (seconds so far; 0 when open or not
    /// snorkelling). After [`vertical::SNORKEL_SHUT_TIME`] the diesels stop.
    pub fn snorkel_valve_shut(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.valve_shut)
    }

    /// Rigged for silent running, the crew pumps anyway: the boat sank more than
    /// [`vertical::SILENT_PUMP_SLIP`] past the ordered depth or lost
    /// [`crate::damage::SILENT_PUMP_LIMIT`] of its reserve (until back within a quarter of
    /// the slip and under half the limit).
    pub fn pumps_anyway(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumps_anyway)
    }

    /// The pumps are discharging water overboard (heard by the enemy's hydrophones).
    pub fn pumping(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumping)
    }

    /// Takes the damage water pumped overboard since the last call, as a share of the
    /// boat's reserve buoyancy (`damage` empties the compartments by it).
    pub(crate) fn take_pumped_out(&mut self, id: UnitId) -> f64 {
        self.rows
            .get_mut(id.index())
            .map_or(0.0, |r| std::mem::take(&mut r.pumped_out))
    }
}

impl SubmarineParams {
    /// Keel depth (what the depth gauge shows) of a boat whose reference point is at
    /// `body` ([`Depths::keel_depth`]).
    pub fn keel_depth(&self, body: &Body) -> f64 {
        self.depths.keel_depth(body.depth())
    }

    /// True if the boat at `body` is on the surface (diesel propulsion).
    pub fn surfaced(body: &Body) -> bool {
        body.depth() <= model::SURFACED_TOLERANCE
    }
}

/// Takes a helm/engine/depth order (fire orders are the weapons module's). The player's
/// orders show on the order indicators at once ([`PhysicsState::helm`]) and go to the crew,
/// who acknowledge them and set the machinery going after their delay ([`orders`]; a newer
/// order for the same station replaces the waiting one, the crew already on its way); AI
/// units' orders act at once.
pub fn apply_order(state: &mut SimState, order: Order) {
    let Some(station) = orders::Station::of(&order.command) else {
        return;
    };
    let crewed = state.physics.crew_orders
        && state
            .units
            .get(order.unit.index())
            .is_some_and(|u| u.player && matches!(u.kind, UnitKind::Submarine | UnitKind::Ship));
    if !crewed {
        execute_order(state, order);
        return;
    }
    let eff = crew::efficiency(state, order.unit, station.system());
    let delay = orders::delay(&order.command, eff);
    let shown = shown_order(state, order);
    let pending = &mut state.physics.pending;
    if let Some(p) = pending
        .iter_mut()
        .find(|p| p.unit == order.unit && p.station == station)
    {
        p.command = order.command;
        p.shown = shown;
        p.remaining = p.remaining.min(delay);
        p.logged = false;
    } else {
        pending.push(orders::PendingOrder {
            unit: order.unit,
            command: order.command,
            station,
            remaining: delay,
            shown,
            logged: false,
        });
    }
}

/// The order indicators' reading for `order` (as [`execute_order`] will set the helm,
/// without changing anything): what [`PhysicsState::helm`] shows while it waits.
fn shown_order(state: &SimState, order: Order) -> orders::Shown {
    let body = &state.bodies[order.unit.index()];
    let (telegraph, plant_max, crash) = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => {
            let max = if SubmarineParams::surfaced(body) {
                p.ship.max_speed()
            } else {
                p.electric.max_speed
            };
            (
                &p.ship.telegraph,
                max,
                match crash_target(state, order.unit) {
                    Some(CrashTarget::Level(d)) => Some(d),
                    _ => None,
                },
            )
        }
        ClassParams::Ship(p) => (&p.telegraph, p.max_speed(), None),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return orders::Shown::default(),
    };
    let mut shown = orders::Shown::default();
    match order.command {
        Command::Telegraph(t) => shown.telegraph = Some(t),
        Command::Speed(v) if v.is_finite() => {
            shown.telegraph = Some(nearest_step(
                telegraph,
                speed_fraction(telegraph, v, plant_max),
            ));
        }
        Command::Course(c) => shown.course = Some(model::wrap_heading(c)),
        Command::Depth(d) => shown.depth = Some(d.max(0.0)),
        Command::BlowBallast => shown.depth = Some(0.0),
        Command::CrashDive => {
            if let Some(depth) = crash {
                shown.depth = Some(depth);
                shown.telegraph = Some(EngineOrder::Flank);
            }
        }
        _ => {}
    }
    shown
}

/// Overlays a waiting order on the helm's indicators.
fn indicate(helm: &mut Helm, shown: &orders::Shown, command: &Command) {
    if let Some(t) = shown.telegraph {
        helm.telegraph = t;
    }
    if let Some(d) = shown.depth {
        helm.ordered_depth = d;
    }
    match *command {
        Command::Telegraph(_) | Command::CrashDive => helm.ordered_speed = None,
        Command::Speed(v) if v.is_finite() => helm.ordered_speed = Some(v),
        Command::Course(_) => helm.ordered_course = shown.course,
        Command::Rudder(_) => helm.ordered_course = None,
        _ => {}
    }
}

/// Gives the crew's reply to each new order at once (an
/// [`SimEventKind::OrderAcknowledged`] in the tick it arrives) and carries out the orders
/// whose delay ran out this tick (the machinery starts to follow them); orders of dead
/// units are dropped.
fn carry_out_orders(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.physics.pending.is_empty() {
        return;
    }
    let mut due = Vec::new();
    let units = &state.units;
    let tick = state.tick;
    state.physics.pending.retain_mut(|p| {
        if !units.get(p.unit.index()).is_some_and(|u| u.alive) {
            return false;
        }
        if !p.logged {
            p.logged = true;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::OrderAcknowledged {
                    unit: p.unit,
                    command: p.command,
                },
            });
        }
        p.remaining -= DT;
        if p.remaining <= 1e-9 {
            due.push(*p);
            false
        } else {
            true
        }
    });
    for p in due {
        // A depth order reaches the planes only after the planesmen's own delay: until
        // then the planes stay as they are and the ballast works for the depth they had.
        // A newer order while they wait keeps them waiting at least
        // `orders::PLANES_REORDER_DELAY`.
        let depth_order = match p.command {
            Command::Depth(d) => Some(d),
            Command::BlowBallast => Some(0.0),
            _ => None,
        };
        if let Some(d) = depth_order {
            // On the surface the vents open and the planes swing at once (the owner,
            // 2026-12-13, `notes/observed/handling/dive-sequence.md`); with the tower still out the
            // planesmen, already at work, answer in part of their delay.
            let body = &state.bodies[p.unit.index()];
            let delay = match &state.class_of(p.unit).params {
                ClassParams::Submarine(q) if SubmarineParams::surfaced(body) => 0.0,
                ClassParams::Submarine(q)
                    if q.keel_depth(body) < q.depths.datum() + q.tower_height() =>
                {
                    orders::PLANES_DELAY * dive::TOWER_OUT_DELAY_SHARE
                }
                ClassParams::Submarine(q) if q.depths.surfaces(d) => orders::SURFACE_PLANES_DELAY,
                _ => orders::PLANES_DELAY,
            };
            let surfaces = matches!(&state.class_of(p.unit).params,
                ClassParams::Submarine(q) if q.depths.surfaces(d));
            let row = &mut state.physics.rows[p.unit.index()];
            if surfaces && delay > 0.0 {
                row.blow_wait = orders::BLOW_DELAY;
            }
            row.planes_wait = if delay <= 0.0 {
                0.0
            } else if row.planes_wait <= 0.0 {
                row.planes_target = row.helm.ordered_depth;
                delay
            } else {
                row.planes_wait.max(orders::PLANES_REORDER_DELAY.min(delay))
            };
        }
        execute_order(
            state,
            Order {
                unit: p.unit,
                command: p.command,
            },
        );
    }
}

/// Carries out a helm/engine/depth order at once.
fn execute_order(state: &mut SimState, order: Order) {
    let sub = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => Some(p.clone()),
        _ => None,
    };
    let body = state.bodies[order.unit.index()];
    let snorkel_fitted = state.snorkel_fitted(order.unit);
    let crash_level = match crash_target(state, order.unit) {
        Some(CrashTarget::Level(d)) => Some(d),
        _ => None,
    };
    // A depth order is "pending" (reported when reached) if it moves the boat.
    let moves = |depth: f64| {
        sub.as_ref().is_some_and(|p| {
            let to = depth.clamp(p.depths.surface, p.depths.max);
            if p.depths.surfaces(to) {
                !SubmarineParams::surfaced(&body)
            } else {
                (to - p.keel_depth(&body)).abs() > model::DEPTH_REACHED
            }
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
            row.surface_dive = SubmarineParams::surfaced(&body);
            row.helm.ordered_depth = d.max(0.0);
            row.crash = false;
            row.blowing = false;
            row.depth_ordered = true;
            row.depth_pending = moves(row.helm.ordered_depth);
        }
        Command::BlowBallast => {
            if sub.is_some() {
                row.surface_dive = false;
                row.helm.ordered_depth = 0.0;
                row.crash = false;
                row.blowing = true;
                row.depth_ordered = true;
                row.depth_pending = moves(0.0);
            }
        }
        Command::CrashDive => {
            row.planes_wait = 0.0;
            // No crash dive from deeper than `CrashDepth` (the owner, 2026-12-13; the data
            // has no line for it, the order is ignored).
            // In shallow water a data set may level it off higher or refuse it
            // (`crash_target`).
            if let Some(depth) = crash_level {
                row.helm.ordered_depth = depth;
                row.helm.telegraph = EngineOrder::Flank;
                row.helm.ordered_speed = None;
                row.depth_pending = moves(depth);
                row.crash = true;
                row.blowing = false;
                row.depth_ordered = true;
                row.telegraph_ordered = true;
            }
        }
        // A boat whose fit has no snorkel cannot raise one (`SimState::fit`).
        Command::Snorkel(up) => row.snorkel_ordered = up && sub.is_some() && snorkel_fitted,
        Command::Fire { .. }
        | Command::Tdc(_)
        | Command::SilentRunning(_)
        | Command::SonarPing { .. }
        | Command::Crew(_)
        | Command::Guns(_)
        | Command::Weapons(_)
        | Command::Periscope { .. }
        | Command::Radar(_)
        | Command::RadarWarning(_)
        | Command::LaunchDecoy => {}
    }
}

/// Integrates one tick of motion for every live ship and submarine. Emits an attention
/// event when the player's boat reaches an ordered depth.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    carry_out_orders(state, events);
    let sea = WaveSea::new(state);
    let clock = waves::SeaClock::new(&state.sea, state.tick);
    for i in 0..state.units.len() {
        let info = &state.units[i];
        if !info.alive || matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft) {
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
                    sea.mode_submarine(p, body, player)
                };
                row.waves.step(i as u32, state.tick, body, mode, &clock);
                if row.depth_pending && depth_reached(p, row, body) {
                    row.depth_pending = false;
                    if player {
                        let depth = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
                        let depth = if p.depths.surfaces(depth) { 0.0 } else { depth };
                        events.push(
                            AttentionReason::DepthReached { depth }
                                .event_with(state.tick, &state.tuning.attention),
                        );
                    }
                }
            }
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => {}
        }
    }
}

/// What physics needs of the sea this tick.
struct WaveSea {
    /// Waves to ride.
    waves: bool,
    hs: f64,
    peak_period: Option<f64>,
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
            peak_period: state.sea.peak_period(),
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

    /// Whether the floating hull at `body` is sampled, and how it rides.
    fn mode(&self, body: &Body, player: bool) -> waves::Mode {
        let gain = self.amplitude * self.config.depth_factor_in(body.depth(), self.peak_period);
        self.sampled(body, player, gain, waves::Ride::surface(gain))
    }

    /// [`WaveSea::mode`] of a boat: the surface ride by the share of its waterplane out of
    /// the water, the orbital motion at its hull's centre (half the surfaced draught below
    /// the reference point) for the rest.
    fn mode_submarine(&self, p: &SubmarineParams, body: &Body, player: bool) -> waves::Mode {
        let depth = body.depth();
        let waterplane =
            waves::waterplane_share(depth, model::SURFACED_TOLERANCE, p.tower_height());
        if waterplane >= 1.0 {
            return self.mode(body, player);
        }
        let centre = (depth + 0.5 * p.depths.keel).max(0.0);
        let surface = self.amplitude * self.config.depth_factor_in(depth, self.peak_period);
        let orbital = self.amplitude * self.config.depth_factor_in(centre, self.peak_period);
        let ride = waves::Ride {
            surface_gain: surface * waterplane,
            orbital_gain: self.amplitude * (1.0 - waterplane),
            waterplane,
            depth: centre,
            floor: self.config.attenuation,
        };
        let estimate = surface * waterplane + orbital * (1.0 - waterplane);
        self.sampled(body, player, estimate, ride)
    }

    /// Sampled with `ride` when near enough and the motion (`estimate` × `H_s`) is visible.
    fn sampled(&self, body: &Body, player: bool, estimate: f64, ride: waves::Ride) -> waves::Mode {
        if !self.waves {
            return waves::Mode::Free;
        }
        let near = player
            || self.player.is_none_or(|p| {
                waves::horizontal_distance(p, body.position) <= waves::DETAIL_RANGE
            });
        if near && estimate * self.hs >= waves::MIN_MOTION {
            waves::Mode::Sampled(ride)
        } else {
            waves::Mode::Free
        }
    }
}

/// True when the boat is at its ordered depth (surfaced for an order to the surface).
fn depth_reached(p: &SubmarineParams, row: &Row, body: &Body) -> bool {
    let to = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
    if p.depths.surfaces(to) {
        SubmarineParams::surfaced(body)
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
        row.bow_out = 1.0;
    }
    row.path = body.pitch;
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
    /// Blowing the tanks uses HP air (`Realism::limited_compressed_air`).
    air_limited: bool,
    /// Health of the compressor, 0..1 (scales the HP-air recharge; `supplies`).
    compressor: f64,
    /// The fuel is gone: no diesels (`supplies`).
    no_fuel: bool,
    /// What the wind allows on the snorkel (`Tuning::snorkel_wind`; stock: no limit).
    snorkel: SnorkelLimit,
    /// Silent running: no pumps.
    silent: bool,
    /// Rigged for silent running under a data set's depth creep
    /// (`Tuning::silent_depth_creep`): the keel depth below which the ordered depth
    /// follows the sinking boat (the seepage depth).
    creep_below: Option<f64>,
    /// Health of the pumps, 0..1.
    pumps: f64,
    /// The sea's significant height (m) and peak wavenumber (1/m), for the suction near
    /// the surface.
    sea: (f64, f64),
    /// The fitted systems' factors (`fit::Boost`; the player's boat only).
    boost: crate::fit::Boost,
}

impl Hurt {
    /// Crew efficiency (`crew::efficiency`, 1.0 without a crew) and boat system health
    /// (`DamageState::system_health`, 1.0 for ships) for unit `id`.
    fn of(state: &SimState, id: UnitId) -> Self {
        let health = |s| state.damage.system_health(id, s);
        let eff = |s| crew::efficiency(state, id, s);
        let snorkel = state.physics.snorkelling(id);
        let surfaced = SubmarineParams::surfaced(&state.bodies[id.index()]) || snorkel;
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
            air_limited: state.realism.limited_compressed_air,
            compressor: crate::supplies::compressor_health(state, id),
            no_fuel: state.supplies.out_of_fuel(id),
            snorkel: state.tuning.snorkel_wind.map_or(SnorkelLimit::Free, |w| {
                w.limit(state.sea.sea_state().map_or(0.0, |s| s.wind.speed))
            }),
            silent: state.sensors.acoustic.silent_running(id),
            creep_below: state
                .tuning
                .silent_seepage
                .filter(|_| {
                    state.tuning.silent_depth_creep && state.sensors.acoustic.silent_running(id)
                })
                .map(|s| s.depth),
            pumps: health(BoatSystem::Pumps),
            sea: if state.sea.has_waves() {
                (
                    state.sea.significant_height(),
                    crate::sea::peak_wavenumber(state.sea.peak_period()),
                )
            } else {
                (0.0, 0.0)
            },
            boost: if state.units[id.index()].player {
                state.boost
            } else {
                crate::fit::Boost::NONE
            },
        }
    }
}

fn step_ship(p: &ShipParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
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
    step_engine(
        &p.telegraph,
        &dynamics,
        Plant {
            machinery: handling.machinery,
            power_ramp: handling::power_ramp(p),
        },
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
fn step_ship_heel(body: &mut Body, hull: &HullResponse, draught: f64, steady_rate: f64) {
    let lever = (hull.kg - 0.5 * draught).max(0.0) / (model::G * hull.gm.max(1e-3));
    let heel = |rate: f64| (body.speed * rate * lever).atan();
    let outward = heel(body.turn_rate);
    let inward = model::INWARD_HEEL * heel(steady_rate - body.turn_rate);
    // Positive roll = starboard down; a starboard turn heels the ship to port (outward).
    let target = (-(outward - inward)).clamp(-model::MAX_SHIP_HEEL, model::MAX_SHIP_HEEL);
    body.roll = model::lag(body.roll, target, model::ROLL_TAU, DT);
}

fn step_submarine(p: &SubmarineParams, row: &mut Row, body: &mut Body, hurt: Hurt) {
    let ship = &p.ship;
    let surfaced = SubmarineParams::surfaced(body);
    step_snorkel(p, row, body, surfaced, hurt.snorkel, hurt.no_fuel);
    // Diving from the surface (vents open, or the crash-dive alarm), ordinary or crash, she
    // goes on on the diesels until [`dive::DIESEL_CHANGEOVER`] after she is fully
    // submerged (the owner, 2026-12-13, engine sound). Surfacing, the motors drive until
    // [`dive::DIESEL_RESTART`] after the hull is up (the surfaced hull's drag,
    // [`surfaced_motor_speed`]).
    let going_down =
        row.crash || (row.flood > 0.0 && row.helm.ordered_depth > p.depths.surface + 0.5);
    let diesel_dive =
        going_down && !hurt.no_fuel && (surfaced || row.diesel_dive) && p.electric.max_speed > 0.0;
    if diesel_dive && p.keel_depth(body) >= p.depths.datum() + p.tower_height() {
        row.under_for += DT;
    } else {
        row.under_for = 0.0;
    }
    row.diesel_dive = diesel_dive && row.under_for < dive::DIESEL_CHANGEOVER;
    if surfaced {
        row.restart_wait = (row.restart_wait - DT).max(0.0);
    } else {
        row.restart_wait = dive::DIESEL_RESTART;
    }
    let restarting = row.restart_wait > 0.0 && p.electric.max_speed > 0.0;
    // The diesels drive: surfaced (once restarted), or still in a dive from the surface.
    let on_diesels = (surfaced && !restarting) || row.diesel_dive;
    // Dry tanks: the motors drive the surfaced hull on the battery (`supplies`).
    let on_motors = surfaced
        && ((going_down && !row.diesel_dive) || hurt.no_fuel || restarting)
        && p.electric.max_speed > 0.0;
    // A crash dive: the diesels run on until after she is under (heard), yet she makes no
    // more than the motors would: the speed falls at the order to what the surfaced hull
    // makes on the motors (observed in the original stock game: a VIIC at 10 kt holds 10 kt
    // until awash, then 6-7; from 15 kt 12 at 5 s and 8 under; a IXC 18 to 10-11 kt, a IIA
    // 13 to 8; `notes/observed/handling/diving.md`, `dive-sequence.md`), never more on the
    // flank the crash dive rings.
    let crash_drive = row.crash && row.diesel_dive && row.battery > 0.0;
    let diesel_drive = on_diesels && !crash_drive;
    let surfaced_motors = on_motors || (crash_drive && surfaced);
    let max_speed = if surfaced_motors {
        surfaced_motor_speed(p)
    } else if diesel_drive {
        ship.max_speed()
    } else if row.snorkelling {
        p.electric.max_speed.min(vertical::SNORKEL_MAX_SPEED)
    } else {
        p.electric.max_speed
    };
    init_row(row, body, &ship.telegraph, max_speed, p.keel_depth(body));

    // Engines: diesels on the surface, electric motors below (no thrust on a flat battery);
    // on the snorkel the diesels drive (the submerged hull's drag, at most 6 kt).
    let h = &p.handling;
    let mut dynamics = if surfaced_motors {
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
    dynamics.astern = Machinery::Submarine.astern_factor();
    if diesel_drive && !on_motors {
        dynamics.bollard = h.surfaced_bollard;
        dynamics.thrust_exponent = model::SURFACED_THRUST_EXPONENT;
    } else {
        dynamics.bollard = h.submerged_bollard;
    }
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
    step_engine(
        &ship.telegraph,
        &dynamics,
        Plant {
            machinery: Machinery::Submarine,
            // The electric motors raise their power gradually; the diesels at once.
            power_ramp: (surfaced_motors || !(diesel_drive || row.snorkelling))
                .then_some(model::MOTOR_POWER_RAMP),
        },
        max_speed,
        ship.hull.length,
        row,
        body,
    );
    if let Some(ordered) = capped {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    row.diesels = (on_diesels && !on_motors) || row.snorkelling;
    step_battery(p, row, row.diesels, hurt.battery_drain, hurt.boost.battery);
    // The screws' wash over the rudder and the stern planes (the owner, 2026-12-12).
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
fn step_snorkel(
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

/// The vertical plane (`vertical`): ballast, negative tank and HP air, planes-set pitch and
/// the buoyancy drift; the depth helmsman orders a vertical speed ([`vertical::helmsman_rate`]).
///
/// `wash`: the screws' wash speed ([`model::wash_speed`]) for the stern planes
/// ([`handling::SubmarineHandling::plane_flow`]).
fn step_vertical(p: &SubmarineParams, row: &mut Row, body: &mut Body, hurt: Hurt, wash: f64) {
    use vertical as v;
    let ship = &p.ship;
    let vert = v::Vertical::new(
        ship.mass,
        p.submerged_mass,
        ship.hull.length,
        ship.hull.beam,
    );
    let depth = body.depth();
    // The stern planes in the screws' wash, the bow planes as far as rigged out.
    let flows = p.handling.plane_flows(body.speed, wash);
    let plane_flow = flows[1] + flows[0] * row.bow_out;
    // Until a new depth order reaches the planes they stay where they are (the dead time
    // of `orders::PLANES_DELAY`). Under water the vents and the air answer the order at
    // once; on the surface the dive itself (opening the vents) waits with the planes.
    let holding = row.planes_wait > 0.0;
    if holding {
        row.planes_wait -= DT;
    }
    if row.blow_wait > 0.0 {
        row.blow_wait -= DT;
    }
    // A data set's silent-running creep: sinking slowly past the ordered depth below the
    // seepage depth, the ordered depth on the gauge follows her down, so the crew does not
    // start the pumps (a fresh order further off is left alone).
    if let Some(below) = hurt.creep_below
        && !holding
        && !row.crash
        && !row.blowing
        && body.vertical_speed < 0.0
    {
        let keel = p.keel_depth(body);
        let past = keel - row.helm.ordered_depth;
        if keel > below
            && past > model::DEPTH_REACHED
            && past < model::DEPTH_REACHED + v::CREEP_WINDOW
        {
            row.helm.ordered_depth = keel;
        }
    }
    let ordered = if holding && SubmarineParams::surfaced(body) {
        row.planes_target
    } else {
        row.helm.ordered_depth
    };
    let to = ordered.clamp(p.depths.surface, p.depths.max);
    let surfacing = p.depths.surfaces(to);
    let target = if surfacing {
        0.0
    } else {
        p.depths.reference_depth(to).max(0.0)
    };
    let diving = hurt.diving.max(0.0);
    // The bow planes rig out for any dive and stay out submerged; surfaced with the
    // surface ordered they fold once level.
    row.bow_out = dive::rig_bow_planes(
        row.bow_out,
        row.crash || !surfacing || !SubmarineParams::surfaced(body),
        row.planes[0],
        DT,
    );
    // Surfacing: the helmsman comes up on the planes and blows near the surface (or at
    // once when the planes cannot lift her: too slow, or sinking).
    let planes_lift = v::plane_rate(
        body.speed,
        v::path_limits(plane_flow, hurt.planes * diving.min(1.0)).1,
    );
    // Sinking: the drift of her out-of-trim weight that the hull's lift does not carry
    // (not the planes' own dive, which the helmsman is already taking off).
    let heavy = hurt.heavy * vert.reserve
        + row.pumped
        + dive::dive_tank_weight(row.negative, vert.negative_weight());
    let sinking = if depth >= v::AWASH_DEPTH {
        vert.drift(-(heavy - vert.lift(body.speed)).max(0.0))
    } else {
        0.0
    };
    let blow = row.blowing
        || depth < v::BLOW_DEPTH
        || planes_lift < v::BLOW_PLANE_RATE
        || sinking < -v::BLOW_PLANE_RATE;
    if surfacing {
        // HP air down to the exhaust share (Boyle: more air per tank volume at depth),
        // then the diesel exhaust finishes on the surface. The blow waits
        // `orders::BLOW_DELAY` after the order (the owner, 2026-12-12: every depth order
        // starts with a delay; stopped at periscope depth the gauge does not move for about
        // 10 s).
        if !blow || row.blow_wait > 0.0 {
        } else if row.flood > v::EXHAUST_SHARE && (row.air > 0.0 || !hurt.air_limited) {
            // Deeper than the usual blow the same air moves less water (Boyle).
            let pressure = ((10.0 + v::BLOW_DEPTH) / (10.0 + depth.max(0.0))).min(1.0);
            let step = (diving * DT * pressure * (1.0 - v::EXHAUST_SHARE) / v::AIR_BLOW_TIME)
                .min(row.flood - v::EXHAUST_SHARE);
            let cost = if hurt.air_limited {
                step * (1.0 + depth.max(0.0) / 10.0) / v::AIR_PER_RESERVE
            } else {
                0.0
            };
            let share = if cost > 0.0 {
                (row.air / cost).min(1.0)
            } else {
                1.0
            };
            row.flood -= step * share;
            row.air = (row.air - cost * share).max(0.0);
        } else if depth < v::AWASH_DEPTH {
            row.flood = (row.flood - DT * v::EXHAUST_SHARE / v::EXHAUST_TIME).max(0.0);
        }
    } else {
        let share = if row.crash {
            1.0
        } else {
            dive::ORDINARY_FLOOD_SHARE
        };
        row.flood = (row.flood
            + diving * share * DT * dive::flood_share(depth) / p.handling.flood_time)
            .min(1.0);
    }
    // The dive (negative) tank: full in a crash dive down to periscope depth, then back to
    // its trim; in an ordinary depth change full to go down, empty to come up, back to the
    // trim near the depth ([`dive::dive_tank_target`]).
    let keel = p.keel_depth(body);
    let tank = if holding && !row.crash {
        // The chief answers with the planesmen.
        row.negative
    } else if row.crash {
        if keel < p.depths.periscope {
            1.0
        } else {
            dive::DIVE_TANK_TRIM
        }
    } else if surfacing {
        // Surfacing blows the main tanks; the dive tank stays at its trim.
        dive::DIVE_TANK_TRIM
    } else {
        // Flooded to push her down only in a dive ordered on the surface, and only to about
        // periscope depth: deeper she goes on the planes alone.
        let tank = dive::dive_tank_target(to - keel, body.vertical_speed);
        let reach =
            p.depths.periscope.max(p.depths.datum() + p.tower_height()) + dive::DIVE_TANK_BAND;
        if !row.surface_dive || keel >= reach {
            tank.min(dive::DIVE_TANK_TRIM)
        } else {
            tank
        }
    };
    row.negative = if tank > row.negative {
        (row.negative + DT / v::NEGATIVE_FLOOD_TIME).min(tank)
    } else {
        // Blown with HP air like the main tanks, by its volume (out of air it stays).
        let step = (row.negative - tank).min(DT / v::NEGATIVE_BLOW_TIME);
        let cost = if hurt.air_limited && vert.reserve > 0.0 {
            step * vert.negative_weight() / vert.reserve * (1.0 + depth.max(0.0) / 10.0)
                / v::AIR_PER_RESERVE
        } else {
            0.0
        };
        let share = if cost > 0.0 {
            (row.air / cost).min(1.0)
        } else {
            1.0
        };
        row.air = (row.air - cost * share).max(0.0);
        row.negative - step * share
    };
    // The compressors run surfaced and on the snorkel (the diesels' air), a damaged one
    // at its health's share.
    if SubmarineParams::surfaced(body) || row.snorkelling {
        row.air = (row.air + DT * v::AIR_RECHARGE * hurt.compressor).min(1.0);
    }

    // Net force: buoyancy less out-of-trim weight (damage water, negative tank); under
    // way submerged, the hull and planes carry part of that weight when it works against
    // the helmsman.
    // A heavier hull pitches slower (yaw/pitch inertia; never quicker than the VIIC).
    let inertia = p.handling.yaw_inertia.max(1.0);
    // Surfacing he aims to bring the deck out ([`vertical::AWASH_DEPTH`] above the
    // surfaced trim); a crash dive is levelled off harder.
    let aim = if surfacing { -v::AWASH_DEPTH } else { target };
    let brake = if row.crash {
        v::CRASH_BRAKE_SHARE
    } else {
        v::BRAKE_SHARE
    };
    let wanted = v::helmsman_rate(
        aim - depth,
        body.vertical_speed,
        body.speed,
        hurt.planes * diving.min(1.0) / inertia,
        brake,
    );
    // Near-surface suction in a seaway pulls the boat up (item 8).
    let suction = if depth >= v::AWASH_DEPTH {
        vert.suction(hurt.sea.0, hurt.sea.1, depth + 0.5 * ship.hull.draught)
    } else {
        0.0
    };
    // The crew trims submerged: trim tanks against suction, bilge pumps against damage
    // water (not while running silent; the pumps lose rate with depth and with their
    // damage). Damage water pumped overboard leaves the damage model's compartments.
    let damage_water = hurt.heavy * vert.reserve;
    let limit = crate::damage::SILENT_PUMP_LIMIT;
    let slip = depth - target;
    row.pumps_anyway = hurt.silent
        && if row.pumps_anyway {
            slip > 0.25 * v::SILENT_PUMP_SLIP || hurt.heavy > 0.5 * limit
        } else {
            slip > v::SILENT_PUMP_SLIP || hurt.heavy > limit
        };
    row.pumping = false;
    if !surfacing && depth >= v::AWASH_DEPTH && (!hurt.silent || row.pumps_anyway) {
        let tanks = v::TRIM_CAPACITY * vert.mass;
        let wanted = (suction - damage_water).clamp(-damage_water - tanks, tanks);
        row.pumped = if !row.trimmed {
            // Spawned trimmed for the sea, not for damage water.
            suction.clamp(-tanks, tanks)
        } else if wanted > row.pumped {
            // Taking water in is quick (flood valves); pumping out is slow.
            model::approach(row.pumped, wanted, v::TRIM_FLOOD_RATE * DT)
        } else {
            let before = row.pumped;
            let after = model::approach(row.pumped, wanted, v::pump_rate(depth) * hurt.pumps * DT);
            let out = before - after;
            row.pumping = out > 0.0;
            // What goes overboard of the damage water is taken from the compartments
            // (`damage`), so the pumped account keeps only the trim-tank share.
            let removed = out.min(damage_water).max(0.0);
            row.pumped_out += removed / vert.reserve.max(1.0);
            after + removed
        };
    }
    row.trimmed = true;
    let mut trim =
        damage_water + row.pumped + dive::dive_tank_weight(row.negative, vert.negative_weight());
    if !surfacing && depth >= v::AWASH_DEPTH && (-trim).signum() != wanted.signum() {
        trim = trim.signum() * (trim.abs() - vert.lift(body.speed)).max(0.0);
    }
    let drift = vert.drift(vert.buoyancy(depth, row.flood, trim) + suction);

    // Planes: the helmsman's path angle within its cap (up to rise to the surface while
    // blowing); afloat the waterplane holds her nearly level until the tanks fill; the
    // angle changes no faster than the planes can turn the hull, and the hull's pitch
    // follows the path up to its own caps.
    let authority = hurt.planes * diving.min(1.0);
    let (mut down, mut up) = v::path_limits(plane_flow, authority);
    if depth < v::AWASH_DEPTH {
        let afloat = v::afloat_pitch(row.flood);
        down = down.min(afloat);
        up = up.min(afloat);
    }
    // The bow's reference depth: out of the water once above the awash depth.
    let bow_out = depth - body.pitch.sin() * 0.5 * ship.hull.length < v::AWASH_DEPTH;
    let wanted_pitch = if surfacing && row.blowing {
        // Blowing ballast she comes up at the full angle, the bow breaking first, then
        // levels (the owner, 2026-12-13, screenshots: about 15° bow-up from 60 m to the
        // surface, level within about 7 s of the bow breaking).
        if bow_out || depth <= v::AWASH_DEPTH {
            0.0
        } else {
            up
        }
    } else if surfacing {
        // Up on the planes, easing towards the surface as the helmsman does towards any
        // depth (the blow's lift counts); level once the deck is out.
        if depth > v::AWASH_DEPTH {
            v::wanted_pitch(wanted, drift, body.speed, (down, up)).max(0.0)
        } else {
            0.0
        }
    } else {
        v::wanted_pitch(wanted, drift, body.speed, (down, up))
    };
    let pitching = authority / inertia;
    // The planesmen put the planes over by the share of the steepest path they want (both
    // sets alike; the bow planes only once rigged out), held while the order waits; the
    // planes turn at their own rates and the path follows what they set.
    let share = |want: f64, limit: f64| if limit > 0.0 { want / limit } else { 0.0 };
    // A crash dive holds the planes at full dive, easing them back to level about 10 m
    // above the target while she keeps sinking to it (the owner, 2026-12-13, screenshots:
    // hard over at 12 and 41 m, nearly level at 57 m, straight at 60 m; she settles at
    // `CrashDepth`, 70 m; [`v::crash_plane_share`]).
    let cruising = wanted <= 1e-6 - (body.speed.abs() * v::PATH_CAP.sin()).min(v::MAX_DEPTH_RATE);
    if row.crash && cruising {
        row.crash_hold = true;
    }
    let command = if row.crash {
        -MAX_PLANE_ANGLE * v::crash_plane_share(row.helm.ordered_depth, keel)
    } else {
        MAX_PLANE_ANGLE
            * if wanted_pitch >= 0.0 {
                share(wanted_pitch, up)
            } else {
                share(wanted_pitch, down)
            }
    };
    let rate = authority.clamp(v::PITCH_RATE_FLOOR, 1.0);
    let stern = if holding { row.planes[1] } else { command };
    let bow = if row.bow_out < 1.0 {
        0.0
    } else if holding {
        row.planes[0]
    } else {
        command
    };
    row.planes = [
        dive::slew(row.planes[0], bow, dive::BOW_PLANE_RATE * rate, DT),
        dive::slew(row.planes[1], stern, dive::STERN_PLANE_RATE * rate, DT),
    ];
    let set = dive::deflection(row.planes, flows, row.bow_out);
    let mut path_target = if set >= 0.0 { set * up } else { set * down };
    // A new order ends the crash dive; until it reaches the planes (`holding`) they stay
    // where the crash dive left them and so does her path: the observed boat ordered to
    // periscope depth at 58 m went on down 7 m and turned only after about 15 s
    // (`notes/observed/handling/diving.md`).
    if row.crash_hold && (row.crash || !holding) {
        // Hard over, she still goes down no faster than the observed crash dives (about
        // 1.2 m/s; `vertical::MAX_DEPTH_RATE`): the flooded tanks already carry her; and
        // as the planes come back she answers the helmsman, easing in to the crash depth,
        // until the crash dive ends there.
        path_target = if row.crash && cruising {
            path_target.max(wanted_pitch)
        } else {
            wanted_pitch
        };
        if !row.crash && (row.planes[1] - command).abs() < 1f64.to_radians() {
            row.crash_hold = false;
        }
    }
    row.path = v::pitch_step(row.path, path_target, pitching, dive::PATH_TAU, DT);
    // Near the surface she pitches about her stern: the bow goes down no further than
    // keeps the screws' hub in the water (the owner, 2026-12-13: the stern never rears out
    // while the bow is still up; from flank only the tips break the surface for a moment).
    let stern_cap = v::stern_pitch_cap(depth, p.screws);
    body.pitch = v::pitch_step(
        body.pitch,
        v::hull_pitch(row.path, row.crash, surfacing && row.blowing).max(-stern_cap),
        pitching,
        DT,
        DT,
    );
    // Floating (deck not yet under): the planes only add their lift to the buoyancy (all
    // of it at the largest afloat angle); under water the boat glides along its path.
    let rate = if depth < v::AWASH_DEPTH {
        let planes = vert.lift(body.speed) * row.path.sin() / v::AFLOAT_PITCH_MAX.sin();
        vert.drift(vert.buoyancy(depth, row.flood, trim) + planes)
    } else {
        v::plane_rate(body.speed, row.path) + drift
    };
    body.vertical_speed = model::lag(body.vertical_speed, rate, model::VERTICAL_TAU, DT);
    advance(body, true);
    if body.position.y > v::AWASH_DEPTH {
        body.position.y = v::AWASH_DEPTH;
        body.vertical_speed = body.vertical_speed.min(0.0);
    }
    if row.blowing && SubmarineParams::surfaced(body) && body.pitch.abs() < 1f64.to_radians() {
        row.blowing = false;
    }
    if row.crash && (p.keel_depth(body) - v::crash_level(&p.depths)).abs() < model::CRASH_REACHED {
        row.crash = false;
    }
}

/// Throttle follows the telegraph (or the ordered speed as a fraction of the current plant's
/// undamaged maximum `plant_max`); speed follows the throttle, less the turn drag.
/// A unit's main machinery for [`step_engine`]: the kind and, for merchants, the power
/// ramp (`handling::power_ramp`).
#[derive(Debug, Clone, Copy)]
struct Plant {
    machinery: Machinery,
    power_ramp: Option<f64>,
}

fn step_engine(
    telegraph: &Telegraph,
    dynamics: &SpeedDynamics,
    plant: Plant,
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
    let previous = row.throttle;
    let Plant {
        machinery,
        power_ramp,
    } = plant;
    row.throttle = engine_step(row, wanted, machinery);
    // A plant with a power ramp raises its power (∝ rpm³) ahead at most 1/ramp per second
    // (`handling::MERCHANT_POWER_RAMP`).
    if let Some(ramp) = power_ramp.filter(|r| *r > 0.0)
        && row.throttle > 0.0
        && row.throttle > previous.max(0.0)
    {
        let p = previous.max(0.0);
        let at_once = handling::power_at_once(body.speed, dynamics.max_speed);
        let cap = (p * p * p + DT / ramp).max(at_once).cbrt();
        row.throttle = row.throttle.min(cap);
    }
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

/// Battery: drains while the motors drive, with their output (throttle × the electric
/// flank speed; nothing at stop, so a coasting boat draws nothing), the data's endurance
/// (`Ranges.Submerged`) reproduced exactly; charges while the diesels run (surfaced or on
/// the snorkel) with a tapering finish. One diesel charges while the other drives, so the
/// charge does not depend on the speed and charging does not slow the boat (the owner,
/// 2026-12-12; [`model::battery_drain`], [`model::battery_charge`]). A larger battery
/// (`capacity`, the fitted batteries' `Energy`) drains that much slower; its charge rate
/// is the same fraction per second (*ours*: the data gives no charge rule for it).
fn step_battery(p: &SubmarineParams, row: &mut Row, diesels: bool, drain: bool, capacity: f64) {
    if diesels {
        row.battery = (row.battery + DT * model::battery_charge(row.battery)).min(1.0);
    } else if drain {
        let motors = row.throttle.abs() * p.electric.max_speed;
        let rate = model::battery_drain(&p.range_submerged, p.electric.max_speed, motors)
            / capacity.max(1e-3);
        row.battery = (row.battery - rate * DT).max(0.0);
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

/// Drops the dive orders (a depth below the surface, a crash dive) of surfaced boats whose
/// torpedoes are coming in from a deck container while the data set wants it
/// (`Tuning::dive_waits_for_transfer`, the packs): the boat reports the time left
/// ([`SimEventKind::DiveRefused`]) and stays up until the transfer is done (the owner,
/// 2026-12-13, `notes/observed/handling/dive-sequence.md`: "We must wait … minutes to dive"; the
/// order does nothing). Runs before the orders are applied.
///
/// Under a data set's deck-reload rule (`Tuning::external_reload`) a crash dive is an
/// alarm: it breaks the transfer off and the boat waits the crew's securing time
/// (`weapons::interrupt_transfer`); any dive waits while the deck is being secured. A
/// crash dive with too little water under the keel (`Tuning::crash_dive_keel`) is refused
/// with the depth under the keel ([`crate::crew::CrewRefusal::ShallowCrashDive`]).
pub fn refuse_dives(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    if !state.tuning.dive_waits_for_transfer && state.tuning.crash_dive_keel.is_none() {
        return;
    }
    let tick = state.tick;
    let mut kept = Vec::with_capacity(orders.len());
    for o in orders.drain(..) {
        let i = o.unit.index();
        let ClassParams::Submarine(p) = &state.class_of(o.unit).params else {
            kept.push(o);
            continue;
        };
        let crash = matches!(o.command, Command::CrashDive);
        let dive = crash || matches!(o.command, Command::Depth(d) if d > p.depths.surface);
        if crash && let Some(CrashTarget::TooShallow(under_keel)) = crash_target(state, o.unit) {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::OrderRefused {
                    unit: o.unit,
                    reason: crate::crew::CrewRefusal::ShallowCrashDive {
                        under_keel: under_keel.max(0.0).round() as u32,
                    },
                },
            });
            continue;
        }
        if !state.tuning.dive_waits_for_transfer
            || !dive
            || !SubmarineParams::surfaced(&state.bodies[i])
        {
            kept.push(o);
            continue;
        }
        let stores = state.weapons.stores(o.unit);
        let wait = if stores.securing > 0.0 {
            Some(stores.securing)
        } else if let Some(transfer) = stores.transfer {
            let alarm = crash
                .then(|| crate::weapons::interrupt_transfer(state, o.unit))
                .flatten();
            Some(alarm.unwrap_or(transfer.seconds_left))
        } else {
            None
        };
        let Some(seconds) = wait else {
            kept.push(o);
            continue;
        };
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DiveRefused {
                unit: o.unit,
                seconds: seconds.max(0.0),
                crash,
            },
        });
    }
    *orders = kept;
}

/// Where a crash dive of a boat would level off.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CrashTarget {
    /// The keel depth (m).
    Level(f64),
    /// Too little water: the depth under the keel now (m).
    TooShallow(f64),
}

/// The crash dive of `unit` now: `None` if not a boat or deeper than its `CrashDepth`.
/// With a data set's least water under the keel (`Tuning::crash_dive_keel`, OAE's tuning
/// file) and a known floor, the dive levels off at floor − periscope depth − that minimum
/// when that is shallower than the class's own level (the file's own example: 50 m of
/// sea, periscope depth 13 m, minimum 7 m: 30 m); not deeper than periscope depth at all:
/// refused.
fn crash_target(state: &SimState, unit: UnitId) -> Option<CrashTarget> {
    let ClassParams::Submarine(p) = &state.class_of(unit).params else {
        return None;
    };
    let body = &state.bodies[unit.index()];
    let keel = p.keel_depth(body);
    if !vertical::crash_allowed(&p.depths, keel) {
        return None;
    }
    let level = vertical::crash_level(&p.depths);
    let Some(min) = state.tuning.crash_dive_keel else {
        return Some(CrashTarget::Level(level));
    };
    let Some(floor) = state.seabed.depth_at(body.position.x, body.position.z) else {
        return Some(CrashTarget::Level(level));
    };
    let corrected = floor - p.depths.periscope - min;
    if corrected <= p.depths.periscope {
        return Some(CrashTarget::TooShallow(floor - keel));
    }
    Some(CrashTarget::Level(level.min(corrected)))
}
