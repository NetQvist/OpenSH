//! OpenSH simulation core (design: `documentation/simulation/README.md`).
//!
//! Deterministic and headless: a fixed step of 1/20 s counted in integer ticks
//! ([`time`]), all state in [`SimState`] (dense tables indexed by [`UnitId`]), player and
//! AI both steer through [`Order`]s, and the outside world reads [`Snapshot`]s and
//! [`SimEvent`]s only.
//!
//! | Module | Content | Owner |
//! |--------|---------|-------|
//! | [`time`] | `Tick`, step length | core |
//! | [`state`] | `SimState`, unit registry, kinematic bodies, spawning | core |
//! | [`command`] | `Order` and `Command` (helm, depth, torpedo fire) | core |
//! | [`event`] | `SimEvent` | core |
//! | [`attention`] | when to slow time compression (`SimEventKind::Attention`) | core |
//! | [`snapshot`] | immutable `Snapshot` for render, UI and audio | core |
//! | [`pose`] | `UnitPose`: a unit's position and attitude as shown; pose rotation | core |
//! | [`orders`] | the numbers behind standard orders: hard over, periscope depth | core |
//! | [`order_text`] | orders as one line of text (replays) | core |
//! | [`mod@step`] | the tick: fixed system order | core |
//! | `scratch` | reusable per-tick buffers: no state between ticks, not saved | core |
//! | [`detail`] | detail levels for the units nobody can perceive | core |
//! | [`debug`] | debug commands of the game's debug panel, applied as orders | core |
//! | [`debug_view`] | read-only debug view of every unit's state for the overlays; never saved or fed back | core |
//! | [`data`] | unit classes from the original data (`.sim`, `.cfg`) | physics |
//! | [`physics`] | ship and submarine motion, engines, rudder, diving | physics |
//! | [`supplies`] | fuel, compressed air, the air the crew breathes | physics |
//! | [`sea`] | the scenario's sea state and wave field (hull motion, sensors) | physics |
//! | [`seabed`] | the sea floor: source, keel contact, bottoming, grounding | core |
//! | [`mission`] | scenarios from `.mis` files | mission |
//! | [`mission_info`] | `MissionInfo`: a scenario's start by the mission clock, frame origin | mission |
//! | [`ai`] | AI helmsmen: waypoints, later evasion | mission |
//! | [`air`] | aircraft: flight, patrols, radar, attack runs, stores | air |
//! | [`guns`] | deck guns, flak, ships' and aircraft guns; shells | guns |
//! | [`land`] | land defences: coastal batteries, flak, searchlights firing on a surfaced boat | guns |
//! | [`searchlight`] | ships' and shore searchlights: on at night on a spotted contact within 2 km, sweeping | sensors, land |
//! | [`asw`] | escort AI, depth-charge patterns and charges | asw |
//! | [`convoy`] | convoys and formations: stations, zig-zag, emergency turns, scatter | asw |
//! | [`weapons`] | torpedo tubes, torpedo runs, hits | weapons |
//! | [`tdc`] | torpedo data computer: target data, firing solution, salvos | weapons |
//! | [`crew`] | crew, compartments, efficiency, fatigue, crew orders | crew |
//! | [`avoid`] | AI collision avoidance: closest point of approach, steer or slow clear | core |
//! | [`ram`] | no ramming decision (heavy hulls keep on, escorts run through the lead point); shared helpers | core |
//! | [`collision`] | unit-unit hull collisions on the data's `.zon` boxes: separation, impulse, damage to the struck zones | core |
//! | `broad` | the spatial broad phase of the pairwise queries: points sorted along x, id sets | core |
//! | [`realism`] | the realism switches and presets (`GameplaySettings.cfg`) | core |
//! | [`fidelity`] | the fidelity setting: profile, escort doctrine, switches | core |
//! | [`tuning`] | per-data-set values the data cannot express | core |
//! | [`tunables`] | the registry of OpenSH's own constants a run may override | core |
//! | [`damage`] | hull integrity, flooding, sinking | damage |
//! | [`credit`] | credit for deaths: which units the player's weapons or hull hit | damage |
//! | [`fire`] | fires, cargo explosions, burning oil on the sea | damage |
//! | [`hazards`] | minefields, anti-submarine nets, survivors after a sinking | damage |
//! | [`fit`] | the player's boat fit: tower, guns, equipment (career purchases) | core |
//! | [`fittings`] | the fittings the packs' keys work: radio aerial, hatches, flag, crew on deck | core |
//! | [`sensors`] | visual, hydrophone and sonar detection, contacts | damage |
//! | [`weather`] | dynamic weather: changes, conditions, the sea following the wind | weather |
//! | `rng` | the shared deterministic draws (`unit_random`) and their named salt streams | core |
//! | [`save`] | the simulation's part of a patrol save; each system's `save.rs` | core |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod ai;
pub mod air;
pub mod asw;
pub mod attention;
pub mod avoid;
mod broad;
pub mod collision;
pub mod command;
pub mod convoy;
pub mod credit;
pub mod crew;
pub mod damage;
pub mod data;
pub mod debug;
pub mod debug_view;
pub mod deck_cargo;
pub mod detail;
pub mod event;
pub mod fidelity;
pub mod fire;
pub mod fit;
pub mod fittings;
pub mod guns;
pub mod hazards;
pub mod inspect;
pub mod land;
pub mod mission;
pub mod mission_info;
pub mod order_text;
pub mod orders;
pub mod physics;
pub mod pose;
pub mod ram;
pub mod realism;
mod rng;
pub mod save;
pub mod scenario_ops;
mod scratch;
pub mod sea;
pub mod seabed;
pub mod searchlight;
pub mod sensors;
pub mod sides;
pub mod snapshot;
pub mod state;
pub mod step;
pub mod supplies;
pub mod tdc;
pub mod time;
pub mod tunables;
pub mod tuning;
pub mod weapons;
pub mod weather;

pub use attention::AttentionReason;
pub use command::{Command, EngineOrder, Order, TdcCommand};
pub use event::{SimEvent, SimEventKind};
pub use realism::Realism;
pub use snapshot::Snapshot;
pub use state::{
    Body, ClassId, LiveIds, ShipCategory, Side, SimState, UnitClass, UnitId, UnitInfo, UnitKind,
};
pub use step::{StepProbe, step, step_probed};
pub use time::{DT, TICKS_PER_SECOND, Tick};
