//! Ship and submarine motion (owner: physics; model in `documentation/simulation/physics.md`,
//! "Physics").
//!
//! Per tick, for every live ship and submarine (torpedoes are moved by `weapons`):
//! telegraph or ordered speed → engine throttle → speed (thrust against quadratic + linear
//! drag); rudder (rate-limited, set by the course helmsman or held) → the rudder's force
//! against the hull's sideways resistance → drift, turn rate and the way the turn costs
//! (`step::ship_turn`, `step::surge`; no turn-rate law);
//! submarines: depth helmsman → vertical speed (ballast + dive planes, crash dive),
//! diesel on the surface and electric below, battery; cosmetic pitch and heel; speed loss
//! in waves; ships: the buoyant body ([`ship_body`]: heave, trim and list from the hull's
//! sections against the water the damage puts in her, to the end of a lost ship's way
//! down); then the wave motion of the hull ([`waves`]: heave, pitch and roll from the sea,
//! an offset on the calm-water pose). Then the ships' shafts ([`shafts`]: the revolutions
//! law, a second behind). Before the step, the pushes of torpedo hits that are due
//! ([`impulse`]: the shove on a struck hull, again a second later, and a kick upward).
//! Plain `f64` arithmetic in unit order: deterministic.

pub mod dive;
mod engine;
pub mod handling;
pub mod heavy_weather;
pub mod impulse;
pub mod kinematic;
pub mod model;
pub mod orders;
pub mod params;
mod save;
pub mod shafts;
pub mod ship_body;
mod state_access;
mod step;
mod tick;
pub mod vertical;
mod vertical_step;
mod wave_ride;
pub mod waves;

pub use tick::*;
use wave_ride::*;

/// Applies the hits' pushes that are due ([`impulse::update`]), integrates one tick of
/// motion ([`tick::update`]: every live ship and submarine, and every lost ship still on her
/// way down), then the ships' shafts ([`shafts::update`]).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    impulse::update(state);
    tick::update(state, events);
    shafts::update(state);
}

pub use params::{
    Depths, Endurance, HullCrush, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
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

pub use handling::Handling;
pub use kinematic::FAR_TICKS;
use model::SpeedDynamics;
pub use waves::{HullResponse, WavePose, WaveView};

use engine::*;
pub(crate) use kinematic::settle;
pub use orders::{apply_order, crew_answers, refuse_dives, silent_orders};
use orders::{carry_out_orders, indicate};
use step::*;
pub use step::{snorkel_top_speed, surfaced_motor_speed};
use vertical_step::*;

/// Largest diving-plane angle (30°): the plane dials' range (`notes/formats/interior.md`,
/// dials 6 and 7, Likely).
pub const MAX_PLANE_ANGLE: f64 = 30.0 * std::f64::consts::PI / 180.0;

/// A unit's helm: the orders and the rudder. [`PhysicsState::helm`] gives the orders as
/// given (the player's order indicators, set at once); [`PhysicsState::answered`] the
/// orders the crew has answered and the machinery follows.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

/// What a boat's diesels do this tick besides driving her screws
/// ([`PhysicsState::charge_mode`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChargeMode {
    /// No charge runs.
    None,
    /// Both diesels whole: one screw is declutched and its diesel charges at full
    /// revolutions.
    Declutched,
    /// One diesel damaged: the other charges and drives, its screw at the share `x` of its
    /// full revolutions.
    Shared {
        /// The charging diesel's screw revolutions over its full ones (0..1).
        x: f64,
    },
}

/// How a computer-controlled ship's throttle answers her speed this tick
/// (twoteam/behaviour_spec_two_team.md 1.13 (A), round 9; set each tick by her AI,
/// [`PhysicsState::set_speed_law`], and used up by that tick's step).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum SpeedLaw {
    /// Carrying out an order: the share the present speed needs plus a unit of throttle per
    /// m/s of error ([`handling::SHIP_SPEED_GAIN`]).
    #[default]
    Order,
    /// Sailing her waypoints alone or as a group's leader: the fixed share of her top speed
    /// that the ordered (mission) speed needs, no error term.
    Fixed,
    /// Keeping station in a group: this throttle (0..1), the group's own law.
    Station(f64),
}

/// Per-unit physics state.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    helm: Helm,
    /// This tick's throttle law of a ship ([`SpeedLaw`]; back to [`SpeedLaw::Order`] after
    /// each step).
    law: SpeedLaw,
    /// Rudder angle ordered (held, or set by the course helmsman).
    rudder_order: f64,
    /// Engine output as a signed fraction of flank (follows the telegraph).
    throttle: f64,
    /// The power the screws turn at (W, signed; submarines): a second behind the wanted
    /// revolutions' (`step::surge`; twoteam/diving_spec_two_team.md 4.1 (A), round 6).
    screw_watts: f64,
    /// [`Row::screw_watts`] is set (a boat spawned or loaded under way starts at her wanted
    /// power).
    screws_ready: bool,
    /// Both screws' push this step (N, signed; submarines): the stern planes' wash uses the
    /// step before's (diving_spec 3.1 (A), round 6).
    push: f64,
    /// The hull's sideways speed through the water (m/s, + starboard; submarines): her
    /// momentum does not turn with her (`step::surge`; twoteam/answers_round7_dive.md r6dive
    /// DIV 9.4 (A)).
    sway: f64,
    /// A crash dive is in progress.
    crash: bool,
    /// The vents a crash dive opened (kept in saves; one flood rate for every dive and the
    /// main ballast's share from the order, twoteam/diving_spec_two_team.md 2.2, 2.3 (A)).
    crash_vents: bool,
    /// Battery charge 0..1 (submarines).
    battery: f64,
    /// Main ballast tanks flooded, 0 (surfaced trim) ..1 (diving trim).
    flood: f64,
    /// The hull's pitch rate (rad/s, + = bow up): a boat's planes, righting and resistance
    /// turn her (`vertical_step`), a ship's buoyant body ([`ship_body`]).
    pitch_rate: f64,
    /// The hull's roll rate (rad/s, + = starboard going down; ships' buoyant body).
    roll_rate: f64,
    /// A charge runs with both diesels whole: one screw is declutched and its diesel runs at
    /// full revolutions charging only (twoteam/behaviour_spec_two_team.md 1.3 (A); its
    /// exhaust counts as full, diving_spec 5.1 (A)).
    declutched: bool,
    /// A charge runs with one diesel damaged (a boat with motors): the charging diesel also
    /// drives, its screw at this share of its full revolutions ([`ChargeMode::Shared`]).
    shared_charge: Option<f64>,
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
    /// submerged, running while the keel is below the engines' line and back above it
    /// ([`dive::step_changeover`]); negative until set from the boat's depth.
    under_clock: f64,
    /// The motors are engaged (else the diesels, or nothing during the wait).
    motors: bool,
    /// Seconds waited fully submerged before the motors are engaged ([`dive::MOTOR_WAIT`]).
    motor_wait: f64,
    /// Shaft revolutions per minute now (signed; submarines), following the plant's power at
    /// the throttle [`dive::SHAFT_TAU`] behind.
    shaft_rpm: f64,
    /// The last depth order was given on the surface (kept in saves; the dive tank's
    /// depth keeping no longer depends on it, [`dive::ordinary_tank_wanted`]).
    surface_dive: bool,
    /// Standard propulsion ([`Command::Propulsion`]): no diesel charges the battery. Off
    /// (recharge mode) by default and again whenever the boat is fully submerged, so she
    /// surfaces on recharge (the OAE documentation: the boat goes into recharge mode on
    /// surfacing).
    standard_propulsion: bool,
    /// The wind's cut of the ordered speed, the share kept ([`heavy_weather`]; GWX,
    /// computer-controlled ships and boats); `None`: none.
    storm_cap: Option<f64>,
    /// The wave field's height scale where the unit is (`weather::local_sea`; 1: one sea
    /// everywhere), reviewed each simulated second with the storm cap.
    sea_scale: f64,
    /// Seconds on the snorkel's diesels with the gauge deeper than
    /// [`vertical::SNORKEL_RULE_DEPTH`] (a data set's snorkel rule, `Tuning::snorkel_wind`).
    snorkel_time: f64,
    /// The dive tank's wanted fill in ordinary depth keeping (0..1; set full or empty by a
    /// depth order, then moved by [`dive::ordinary_tank_wanted`]).
    tank_wanted: f64,
    /// The dive tank is in its fast mode (a crash dive, or the reset of "maintain"): it
    /// floods through its vent and is blown with compressed air until it is back at half
    /// (twoteam/diving_spec_two_team.md 2.4, 4.4 (A)).
    fast_tank: bool,
    /// The last depth order was "maintain current depth" (an order to the depth she was at,
    /// [`dive::MAINTAIN_MATCH`]; twoteam/diving_spec_two_team.md 2.3, 3.6 (A?)).
    maintain: bool,
    /// An emergency blow's fast blow at the store's full pressure runs while the main
    /// ballast is fuller than this (twoteam/diving_spec_two_team.md 5.2 (A)); `None`: none.
    fast_blow: Option<f64>,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            helm: Helm::default(),
            law: SpeedLaw::Order,
            rudder_order: 0.0,
            throttle: 0.0,
            screw_watts: 0.0,
            screws_ready: false,
            push: 0.0,
            sway: 0.0,
            crash: false,
            crash_vents: false,
            battery: 1.0,
            flood: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            declutched: false,
            shared_charge: None,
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
            standard_propulsion: false,
            storm_cap: None,
            sea_scale: 1.0,
            snorkel_time: 0.0,
            tank_wanted: dive::DIVE_TANK_TRIM,
            fast_tank: false,
            maintain: false,
            fast_blow: None,
        }
    }
}

/// Physics table: one row per unit.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PhysicsState {
    rows: Vec<Row>,
    /// Orders given to the player's crew and not yet carried out ([`orders`]), in the
    /// order given.
    pending: Vec<orders::PendingOrder>,
    /// The player's orders wait for the crew ([`orders`]); off, they act at once.
    crew_orders: bool,
    /// Each ship's shaft revolutions per minute now (signed; [`shafts`]), by unit index;
    /// `None` (or past the end) until her first step: she starts at her target, as does
    /// every ship of a save without them.
    ship_shafts: Vec<Option<f64>>,
    /// The pushes of torpedo hits still to come ([`impulse`]), in the order queued.
    shoves: Vec<impulse::Shove>,
}

impl Default for PhysicsState {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            pending: Vec::new(),
            crew_orders: true,
            ship_shafts: Vec::new(),
            shoves: Vec::new(),
        }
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

/// What physics needs of the sea this tick.
struct WaveSea {
    /// Waves to ride.
    waves: bool,
    hs: f64,
    config: crate::sea::WaveConfig,
    /// Each player boat's position (a detail range centre; several in multiplayer)
    /// with its sight: hulls farther than that from every boat are out of sight (m),
    /// not sampled.
    viewers: Vec<(glam::DVec3, f64)>,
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
    /// Share of the engines' speed still available: a ship's flooding
    /// (`DamageState::speed_factor`), a boat's revolution share of the engaged plant, its
    /// engines' damage or its engine room's water (`DamageState::revolution_share`).
    speed_factor: f64,
    /// Lost: a boat's whole pose but the track is the damage's; a ship goes down on her
    /// buoyant body with her engines and rudder dead.
    sinking: bool,
    /// What a ship's damage puts on her buoyant body (`damage::ShipLoad`: her model, her
    /// water as load points, her effective metacentric height); `None` for boats.
    ship: Option<crate::damage::ShipLoad>,
    /// Share of the plant's maximum speed the crew and the machinery deliver, 0..1.
    plant: f64,
    /// Crew factor on the depth rate (diving), 0..1.25.
    diving: f64,
    /// Health of the dive planes, 0..1 (scales their share of the depth rate).
    planes: f64,
    /// Crew × rudder health factor on the rudder rate.
    steering: f64,
    /// Flood water as a share of the reserve buoyancy (submarines; past 1 when more than
    /// one reserve's worth stands in her rooms): her moving mass and the crew's trim rules.
    heavy: f64,
    /// The damage's load points on the hull (submarines' room water,
    /// `DamageState::loads`): weights at their places for the vertical step.
    loads: crate::damage::Loads,
    /// The battery drains (`Realism::limited_batteries`).
    battery_drain: bool,
    /// A data set's electric floor in watts while the electric screws turn
    /// (`Tuning::electric_floor_kw`; 0: none, stock, or without limited batteries;
    /// `model::battery_drain`).
    electric_floor: f64,
    /// Health of the batteries, 0..1: scales their usable power and their capacity
    /// (`model::battery_power_share`, `model::battery_cap`).
    battery_health: f64,
    /// Blowing the tanks uses HP air (`Realism::limited_compressed_air`).
    air_limited: bool,
    /// Health of the compressor, 0..1 (scales the HP-air recharge; `supplies`).
    compressor: f64,
    /// The fuel is gone: no diesels (`supplies`).
    no_fuel: bool,
    /// What the wind allows on the snorkel (`Tuning::snorkel_wind`; stock: no limit).
    snorkel: SnorkelLimit,
    /// The snorkel's line at its mast's state (keel depth, m;
    /// `sensors::periscope::snorkel_line`).
    snorkel_line: f64,
    /// Silent running: no pumps.
    silent: bool,
    /// Rigged for silent running under a data set's depth creep
    /// (`Tuning::silent_depth_creep`): the keel depth below which the ordered depth grows
    /// (`Tuning::silent_creep_depth`).
    creep_below: Option<f64>,
    /// Health of the pumps, 0..1.
    pumps: f64,
    /// The crew trims against flood water (`vertical::crew_trim`; `None` in Faithful).
    crew_trim: Option<vertical::CrewTrim>,
    /// The sea's significant height (m; the screws' cover near the surface) and peak
    /// wavenumber (1/m, unused since the suction went, spec 10.3).
    sea: (f64, f64),
    /// The fitted systems' factors (`fit::Boost`; the player's boat only).
    boost: crate::fit::Boost,
    /// Both diesels are whole: a charge running then takes one of them off the screws
    /// (twoteam/behaviour_spec_two_team.md 1.3 (A?); diving_spec 6.2 (A?)).
    diesels_whole: bool,
    /// A diesel is still fit to charge the battery (one at half damage or more never
    /// charges; twoteam/behaviour_spec_two_team.md 1.3 (A)).
    diesels_charge: bool,
    /// The player's own boat (her start: the telegraph at Stop, [`step::step_submarine`]).
    player: bool,
}
