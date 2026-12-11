//! OpenSH simulation core (ADR 0016, design: `documentation/simulation.md`).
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
//! | [`snapshot`] | immutable `Snapshot` for render, UI and audio | core |
//! | [`step`] | the tick: fixed system order | core |
//! | [`data`] | unit classes from the original data (`.sim`, `.cfg`) | physics |
//! | [`physics`] | ship and submarine motion, engines, rudder, diving | physics |
//! | [`mission`] | scenarios from `.mis` files | mission |
//! | [`ai`] | AI helmsmen: waypoints, later evasion | mission |
//! | [`weapons`] | torpedo tubes, torpedo runs, hits | weapons |
//! | [`damage`] | hull integrity, flooding, sinking | damage |
//! | [`sensors`] | visual detection, contacts | damage |

pub mod ai;
pub mod command;
pub mod damage;
pub mod data;
pub mod event;
pub mod mission;
pub mod physics;
pub mod sensors;
pub mod snapshot;
pub mod state;
pub mod step;
pub mod time;
pub mod weapons;

pub use command::{Command, EngineOrder, Order};
pub use event::{SimEvent, SimEventKind};
pub use snapshot::Snapshot;
pub use state::{Body, ClassId, Side, SimState, UnitClass, UnitId, UnitInfo, UnitKind};
pub use step::step;
pub use time::{DT, TICKS_PER_SECOND, Tick};
