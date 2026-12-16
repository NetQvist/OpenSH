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
mod engine;
pub mod handling;
pub mod heavy_weather;
pub mod kinematic;
pub mod model;
pub mod orders;
pub mod params;
mod save;
mod step;
pub mod vertical;
mod vertical_step;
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
use crate::time::{DT, Tick};
use crate::tuning::SnorkelLimit;

pub use handling::{Handling, Machinery};
pub use kinematic::FAR_TICKS;
use model::SpeedDynamics;
pub use waves::{HullResponse, WavePose, WaveView};

use engine::*;
pub(crate) use kinematic::settle;
pub use orders::{apply_order, crew_answers, refuse_creep_orders, refuse_dives, silent_orders};
use orders::{carry_out_orders, indicate};
pub use step::surfaced_motor_speed;
use step::*;
use vertical_step::*;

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
    /// The vents a crash dive opened: the main tanks go on flooding at the crash dive's
    /// rate until full, even once a depth order has ended the crash dive.
    crash_vents: bool,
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
    /// A dive from the surface (ordinary or crash) still on the diesels
    /// ([`dive::step_changeover`]).
    diesel_dive: bool,
    /// The changeover clock (s): 0 fully surfaced ..= [`dive::SUBMERGE_TIME`] fully
    /// submerged, running while the keel is below `SurfaceDepth` and back above it
    /// ([`dive::step_changeover`]); negative until set from the boat's depth.
    under_clock: f64,
    /// The motors are engaged (else the diesels, or nothing during the wait).
    motors: bool,
    /// Seconds waited fully submerged before the motors are engaged ([`dive::MOTOR_WAIT`]).
    motor_wait: f64,
    /// Shaft revolutions per minute now (signed; submarines), following the plant's power at
    /// the throttle [`dive::SHAFT_TAU`] behind.
    shaft_rpm: f64,
    /// The last depth order was given on the surface: the dive tank may push her down
    /// all the way to the depth ([`dive::dive_tank_target`]).
    surface_dive: bool,
    /// The ordered depth the depth gauge still shows after a blow under a data set's
    /// silent-running creep (`Tuning::silent_depth_creep`, [`orders`]: the gauge is not set
    /// to the surface); `None`: the gauge shows the ordered depth.
    gauge_held: Option<f64>,
    /// Standard propulsion ([`Command::Propulsion`]): no diesel charges the battery. Off
    /// (recharge mode) by default and again whenever the boat is fully submerged, so she
    /// surfaces on recharge (the OAE documentation: the boat goes into recharge mode on
    /// surfacing).
    standard_propulsion: bool,
    /// The master's speed limit in heavy weather, a share of the flank speed
    /// ([`heavy_weather`]; AI surface ships only); `None`: none.
    storm_cap: Option<f64>,
    /// The wave field's height scale where the unit is (`weather::local_sea`; 1: one sea
    /// everywhere), reviewed each simulated second with the storm cap.
    sea_scale: f64,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            helm: Helm::default(),
            rudder_order: 0.0,
            throttle: 0.0,
            crash: false,
            crash_vents: false,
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
            under_clock: -1.0,
            motors: false,
            motor_wait: 0.0,
            shaft_rpm: 0.0,
            surface_dive: false,
            gauge_held: None,
            standard_propulsion: false,
            storm_cap: None,
            sea_scale: 1.0,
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
    /// not yet answered them; `rudder` is the rudder's actual angle. After a blow under a
    /// data set's silent-running creep the ordered depth keeps its old reading until the
    /// next depth order ([`orders`]).
    pub fn helm(&self, id: UnitId) -> Helm {
        let row = &self.rows[id.index()];
        let mut helm = row.helm;
        if let Some(d) = row.gauge_held {
            helm.ordered_depth = d;
        }
        for p in self.pending_orders(id) {
            indicate(&mut helm, &p.shown, &p.command);
        }
        helm
    }

    /// The helm as the crew has answered it (the answering telegraph needle and what the
    /// machinery follows; equal to [`Self::helm`] when no order waits and the gauge is not
    /// held after a blow).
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

    /// Sets the main ballast flooded, 0..1 (tests and scenarios: a boat that surfaced with
    /// water still in her tanks). Takes effect after the unit's first tick, which sets the
    /// tanks from the spawn depth.
    pub fn set_main_flooded(&mut self, id: UnitId, share: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.flood = share.clamp(0.0, 1.0);
        }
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

    /// Share of the diesels' power available while they run (0..1): full surfaced and on the
    /// snorkel, fading as she passes her `SurfaceDepth` ([`dive::diesel_power`]); 0 when
    /// they do not run.
    pub fn diesel_power(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| {
            if !r.diesels {
                0.0
            } else if r.snorkelling || r.under_clock <= 0.0 {
                1.0
            } else {
                dive::diesel_power(r.under_clock)
            }
        })
    }

    /// The changeover counts the boat fully submerged: [`dive::SUBMERGE_TIME`] after she
    /// left her surfaced trim ([`SubmarineParams::surfaced`]) and stayed off it.
    pub fn counts_submerged(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.under_clock >= dive::SUBMERGE_TIME)
    }

    /// The motors are engaged (a submarine; the battery drains with them).
    pub fn motors_engaged(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.motors)
    }

    /// A submarine's shaft revolutions per minute now (signed, negative = astern): the
    /// plant's power at the throttle, [`dive::SHAFT_TAU`] behind (0 for other units).
    pub fn shaft_rpm(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.shaft_rpm)
    }

    /// The boat is on standard propulsion ([`Command::Propulsion`]; false: recharge mode).
    pub fn standard_propulsion(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.standard_propulsion)
    }

    /// The master's heavy-weather speed limit (share of the flank speed;
    /// [`heavy_weather`]), if any.
    pub fn storm_cap(&self, id: UnitId) -> Option<f64> {
        self.rows.get(id.index()).and_then(|r| r.storm_cap)
    }

    /// The wave field's height scale where the unit is (`weather::local_sea`; 1: one sea).
    pub fn sea_scale(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(1.0, |r| r.sea_scale)
    }

    /// A diesel charges the battery this tick: the diesels run in recharge mode.
    pub fn charging(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.diesels && !r.standard_propulsion)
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

    /// Rated shaft revolutions per minute of the diesels (`diesels`) or the motors: the
    /// `.sim` `Propulsion.eng_rpm` or `E_propulsion.eng_rpm`, else the plant's flank speed
    /// in knots × [`SUB_RPM_PER_KNOT`](crate::snapshot::SUB_RPM_PER_KNOT) (*our choice*).
    pub fn rated_rpm(&self, diesels: bool) -> f64 {
        let (rated, flank) = if diesels {
            (self.ship.propulsion.rpm, self.ship.max_speed())
        } else {
            (self.electric.rpm, self.electric.max_speed)
        };
        if rated > 0.0 {
            rated
        } else {
            (flank / KNOT).max(0.0) * crate::snapshot::SUB_RPM_PER_KNOT
        }
    }

    /// True if the boat at `body` is on the surface (diesel propulsion).
    pub fn surfaced(body: &Body) -> bool {
        body.depth() <= model::SURFACED_TOLERANCE
    }
}

/// Integrates one tick of motion for every live ship and submarine. Emits an attention
/// event when the player's boat reaches an ordered depth.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    carry_out_orders(state, events);
    heavy_weather::update(state);
    let sea = WaveSea::new(state);
    let tick = state.tick;
    // The hulls due a sample of the sea are sampled after the loop, side by side.
    let mut scratch = std::mem::take(&mut state.scratch.waves);
    scratch.due.clear();
    // Every step taken when comparing with the brute force (`set_brute_force_pairs`).
    if state.scratch.brute_force {
        scratch.rest.clear();
    }
    let rests = !state.scratch.brute_force;
    for i in state.live_ids().map(|id| id.index()) {
        let info = &state.units[i];
        if !info.alive || matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft) {
            continue;
        }
        let class = &state.classes[info.class.0 as usize];
        let player = info.player;
        let id = UnitId(i as u32);
        // Out of play (`detail`): a convoy's group places its members; a ship or boat alone
        // runs kinematically, without the sea's motion (a boat at the depth she is at).
        match state.detail.level(id) {
            crate::detail::Detail::Full => {}
            crate::detail::Detail::Group => continue,
            crate::detail::Detail::Kinematic => {
                let p = match &class.params {
                    ClassParams::Ship(p) => Some((p, 0.0)),
                    ClassParams::Submarine(s) => Some((&s.ship, s.keel_depth(&state.bodies[i]))),
                    _ => None,
                };
                if let Some((p, keel)) = p {
                    // Once a second (spread by unit id): far off only where it goes counts.
                    if !(tick.0 + i as u64).is_multiple_of(kinematic::FAR_TICKS) {
                        continue;
                    }
                    let body = &mut state.bodies[i];
                    let row = &mut state.physics.rows[i];
                    let factor = state.damage.speed_factor(id).clamp(0.0, 1.0)
                        * sea.speed_factor(p, body, row.sea_scale);
                    body.vertical_speed = 0.0;
                    let dt = kinematic::FAR_TICKS as f64 * crate::time::DT;
                    kinematic::step_ship_far(p, row, body, factor, keel, dt);
                    continue;
                }
            }
        }
        let hurt = Hurt {
            speed_factor: state.damage.speed_factor(id).clamp(0.0, 1.0),
            sinking: state.damage.is_sinking(id),
            flooding: state.damage.flooding(id) > 0.0,
            ..Hurt::of(state, id)
        };
        let body = &mut state.bodies[i];
        let row = &mut state.physics.rows[i];
        let scale = row.sea_scale;
        match &class.params {
            ClassParams::Ship(p) => {
                let hurt = Hurt {
                    speed_factor: hurt.speed_factor * sea.speed_factor(p, body, scale),
                    ..hurt
                };
                if rests {
                    step_ship_unless_at_rest(p, row, body, hurt, &mut scratch.rest, i);
                } else {
                    step_ship(p, row, body, hurt);
                }
                let mode = if hurt.sinking || hurt.flooding {
                    waves::Mode::Off
                } else {
                    sea.mode(body, player, scale)
                };
                ride_waves(row, i, tick, mode, &mut scratch.due);
            }
            ClassParams::Submarine(p) => {
                let hurt = if SubmarineParams::surfaced(body) {
                    Hurt {
                        speed_factor: hurt.speed_factor * sea.speed_factor(&p.ship, body, scale),
                        ..hurt
                    }
                } else {
                    hurt
                };
                step_submarine(p, row, body, hurt);
                let mode = if hurt.sinking {
                    waves::Mode::Off
                } else {
                    sea.mode_submarine(p, body, player, scale)
                };
                ride_waves(row, i, tick, mode, &mut scratch.due);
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
    sample_waves(state, &mut scratch);
    state.scratch.waves = scratch;
}

/// The physics' per-tick buffers (`crate::scratch`): the hulls due a sample of the sea.
#[derive(Debug, Default)]
pub(crate) struct WaveScratch {
    /// (unit index, its ride, the detailed surface) of each hull due a sample, in unit
    /// order.
    due: Vec<(usize, waves::Mode, bool)>,
    /// Their samples and, from the detailed sea, the displacement found (the next warm
    /// start), in the same order.
    samples: Vec<Option<(waves::Excitation, Option<[glam::Vec2; 3]>)>>,
    /// The hulls sampled in one pass: (place in `due`, stations, warm start).
    hulls: Vec<(usize, waves::Stations, [glam::Vec2; 3])>,
    /// Their stations' points with the warm starts, the surface there and the
    /// displacement found.
    points: Vec<(glam::DVec2, glam::Vec2)>,
    heights: Vec<(f32, glam::Vec2)>,
    drawn: Vec<glam::Vec2>,
    /// The hulls in a cross-fade between two wave-length levels ([`waves::Stations::second`]):
    /// (place in `hulls`, their stations at the second level, warm start), and the surface
    /// and displacement there (the displacement is not kept).
    seconds: Vec<(usize, waves::Stations, [glam::Vec2; 3])>,
    heights2: Vec<(f32, glam::Vec2)>,
    drawn2: Vec<glam::Vec2>,
    /// Each ship's rest ([`step_ship_unless_at_rest`]): the row (its waves aside), body and
    /// allowance a step left unchanged. A cloned or loaded state starts without, and only
    /// steps once more.
    rest: Vec<Option<(Row, Body, Hurt)>>,
}

/// A ship's step, skipped while she is at rest: when a step changed nothing (to the bit),
/// and her row (its waves aside: they step on their own), body and allowance are still
/// those, the next step would change nothing either (`step_ship` reads nothing else). A
/// moored ship costs nothing; anything that moves her (an order, a push, damage) steps
/// her again.
fn step_ship_unless_at_rest(
    p: &ShipParams,
    row: &mut Row,
    body: &mut Body,
    hurt: Hurt,
    rest: &mut Vec<Option<(Row, Body, Hurt)>>,
    i: usize,
) {
    // The waves' running state is theirs; only the hull's response is read here.
    let key = |row: &Row| Row {
        waves: waves::WaveRow::of(row.waves.response),
        ..*row
    };
    if rest.len() <= i {
        rest.resize(i + 1, None);
    }
    if let Some((r, b, h)) = &rest[i]
        && h == &hurt
        && same_bits(b, body)
        && same_row(r, &key(row))
    {
        return;
    }
    let (row0, body0) = (key(row), *body);
    step_ship(p, row, body, hurt);
    let row1 = key(row);
    rest[i] = (same_bits(&body0, body) && same_row(&row0, &row1)).then_some((row1, *body, hurt));
}

/// The bodies are the same to the bit (`-0.0` is not `0.0`).
fn same_bits(a: &Body, b: &Body) -> bool {
    let f = |b: &Body| {
        [
            b.position.x,
            b.position.y,
            b.position.z,
            b.heading,
            b.speed,
            b.vertical_speed,
            b.turn_rate,
            b.pitch,
            b.roll,
        ]
        .map(f64::to_bits)
    };
    f(a) == f(b)
}

/// The rows are equal, and to the bit in what a ship's step writes.
fn same_row(a: &Row, b: &Row) -> bool {
    let f = |r: &Row| {
        [
            r.helm.rudder,
            r.helm.ordered_speed.unwrap_or(f64::NAN),
            r.rudder_order,
            r.throttle,
            r.engine_dir,
            r.reversing,
        ]
        .map(f64::to_bits)
    };
    a == b && f(a) == f(b)
}

/// The waves' tick of the hull of `row` (unit index `i`), or its place in `due` when it
/// is due a sample of the sea (taken by [`sample_waves`]).
fn ride_waves(
    row: &mut Row,
    i: usize,
    tick: Tick,
    mode: waves::Mode,
    due: &mut Vec<(usize, waves::Mode, bool)>,
) {
    match row.waves.sample_due(i as u32, tick, mode) {
        Some(fine) => due.push((i, mode, fine)),
        None => row.waves.step(tick, mode, None),
    }
}

/// Takes the samples of the sea the hulls in `scratch.due` are due (one evaluation of each
/// surface for all; the stations of several hulls through the components together,
/// [`waves::sample_stations`], the detailed sea's cold and warm starts in passes of their
/// own) and steps their waves. Each sample is to the bit what a sample of its hull alone
/// gives.
fn sample_waves(state: &mut SimState, scratch: &mut WaveScratch) {
    let WaveScratch {
        due,
        samples,
        hulls,
        points,
        heights,
        drawn,
        seconds,
        heights2,
        drawn2,
        ..
    } = scratch;
    if due.is_empty() {
        return;
    }
    let tick = state.tick;
    let rate = |mode: waves::Mode| match mode {
        waves::Mode::Ride(r) => r.rate,
        waves::Mode::Off => 0,
    };
    let clock = waves::SeaClock::new(
        &state.sea,
        tick,
        std::array::from_fn(|r| due.iter().any(|d| !d.2 && rate(d.1) == r)),
        due.iter().any(|d| d.2),
    );
    samples.clear();
    samples.resize(due.len(), None);
    let (rows, bodies) = (&state.physics.rows, &state.bodies);
    // The cheap sea at each rate's time, then the detailed one's cold and warm starts.
    let passes = (0..waves::RATES.len())
        .map(|r| (waves::Pass::Coarse, r))
        .chain([(waves::Pass::Cold, 0), (waves::Pass::Warm, 0)]);
    for (pass, r) in passes {
        let Some(at) = clock.get(pass.fine(), r) else {
            continue;
        };
        hulls.clear();
        hulls.extend(due.iter().enumerate().filter_map(|(j, &(i, mode, fine))| {
            let warm = fine.then(|| rows[i].waves.warm_start(tick)).flatten();
            let this = match (fine, warm) {
                (false, _) => waves::Pass::Coarse,
                (true, None) => waves::Pass::Cold,
                (true, Some(_)) => waves::Pass::Warm,
            };
            (this == pass && (fine || rate(mode) == r))
                .then(|| rows[i].waves.stations(&bodies[i], mode))
                .flatten()
                .map(|st| (j, st, warm.unwrap_or_default()))
        }));
        waves::sample_stations(
            at,
            pass,
            hulls.iter().map(|h| (h.1, h.2)),
            points,
            heights,
            drawn,
        );
        // The hulls in a cross-fade sample the second level too, from the first's warm
        // start.
        seconds.clear();
        seconds.extend(
            hulls
                .iter()
                .enumerate()
                .filter_map(|(k, h)| h.1.second().map(|st| (k, st, h.2))),
        );
        if !seconds.is_empty() {
            waves::sample_stations(
                at,
                pass,
                seconds.iter().map(|h| (h.1, h.2)),
                points,
                heights2,
                drawn2,
            );
        }
        let mut second = seconds.iter().enumerate().peekable();
        for (k, (j, st, _)) in hulls.iter().enumerate() {
            let h = &heights[3 * k..3 * k + 3];
            let h2 = second.next_if(|(_, s)| s.0 == k).map(|(m, _)| {
                let h = &heights2[3 * m..3 * m + 3];
                [h[0], h[1], h[2]]
            });
            let d = pass
                .fine()
                .then(|| [drawn[3 * k], drawn[3 * k + 1], drawn[3 * k + 2]]);
            samples[*j] = Some((st.excitation([h[0], h[1], h[2]], h2), d));
        }
    }
    for (&(i, mode, _), sample) in due.iter().zip(samples.iter()) {
        let waves = &mut state.physics.rows[i].waves;
        if let Some((_, d)) = sample {
            waves.set_drawn(*d);
        }
        waves.step(tick, mode, sample.map(|s| s.0));
    }
}

/// What physics needs of the sea this tick.
struct WaveSea {
    /// Waves to ride.
    waves: bool,
    hs: f64,
    peak_period: Option<f64>,
    direction: glam::DVec2,
    config: crate::sea::WaveConfig,
    /// The player's boat position (detail range centre).
    player: Option<glam::DVec3>,
    /// Hulls farther than this from the player are out of sight (m): not sampled.
    sight: f64,
}

impl WaveSea {
    fn new(state: &SimState) -> Self {
        let config = state.sea.config();
        let player = state.player().map(|p| state.bodies[p.index()].position);
        Self {
            waves: state.sea.has_waves(),
            hs: state.sea.significant_height(),
            peak_period: state.sea.peak_period(),
            direction: state.sea.wave_direction(),
            config,
            player,
            sight: player.map_or(waves::DETAIL_RANGE, |p| {
                let visibility = crate::weather::visibility_at(state, p) * waves::SIGHT_MARGIN;
                if visibility > 0.0 {
                    visibility.min(waves::DETAIL_RANGE)
                } else {
                    waves::DETAIL_RANGE
                }
            }),
        }
    }

    /// Share of the maximum speed kept in this sea (surface hulls; `scale`: the field's
    /// height scale where the hull is, `weather::local_sea`).
    fn speed_factor(&self, p: &ShipParams, body: &Body, scale: f64) -> f64 {
        model::wave_speed_factor(self.hs * scale, p.hull.length, body.heading, self.direction)
    }

    /// How the floating hull at `body` rides: it follows the drawn sea in full (the
    /// reference point's depth factor is about 1 afloat).
    fn mode(&self, body: &Body, player: bool, scale: f64) -> waves::Mode {
        let gain = self.config.depth_factor_in(body.depth(), self.peak_period);
        let ride = waves::Ride {
            scale,
            ..waves::Ride::surface(gain)
        };
        self.sampled(body, player, ride)
    }

    /// [`WaveSea::mode`] of a boat: the surface ride by the share of its waterplane out of
    /// the water, none once dived (the observer: submerged, the boat is not affected by the
    /// waves). A dived boat shallow enough for its periscopes or tower to reach the waves
    /// ([`waves::sensing_depth`]) still has the water over it sampled, for its sensors.
    fn mode_submarine(
        &self,
        p: &SubmarineParams,
        body: &Body,
        player: bool,
        scale: f64,
    ) -> waves::Mode {
        let depth = body.depth();
        let waterplane =
            waves::waterplane_share(depth, model::SURFACED_TOLERANCE, p.tower_height());
        if waterplane >= 1.0 {
            return self.mode(body, player, scale);
        }
        let gain = self.config.depth_factor_in(depth, self.peak_period) * waterplane;
        let ride = waves::Ride {
            gain,
            waterplane,
            sense: depth <= waves::sensing_depth(p, self.hs * scale),
            fine: false,
            scale,
            rate: 0,
        };
        self.sampled(body, player, ride)
    }

    /// `ride` when in the player's sight and the motion (gain × `H_s`) is visible or the
    /// hull senses the water, sampled less often the farther it is
    /// ([`waves::RATES`]); otherwise idle (not sampled).
    fn sampled(&self, body: &Body, player: bool, ride: waves::Ride) -> waves::Mode {
        let distance = match self.player {
            Some(p) if !player => waves::horizontal_distance(p, body.position),
            _ => 0.0,
        };
        let near = distance <= self.sight;
        // The player's boat rides the detailed sea (every hull when there is no player):
        // its periscopes and the bridge meet the very waves drawn. Other hulls ride the
        // cheap one (a quarter of the components; `documentation/simulation/sea.md`).
        let ride = waves::Ride {
            fine: player || self.player.is_none(),
            rate: waves::rate_at(distance),
            ..ride
        };
        let ride = if !self.waves || !near {
            ride.idle()
        } else if ride.gain * ride.scale * self.hs < waves::MIN_MOTION {
            waves::Ride { gain: 0.0, ..ride }
        } else {
            ride
        };
        waves::Mode::Ride(ride)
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

const ALL_ORDERS: [EngineOrder; 10] = [
    EngineOrder::EmergencyAstern,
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
#[derive(Debug, Clone, Copy, PartialEq)]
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
            creep_below: orders::creep_depth(state, id),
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
