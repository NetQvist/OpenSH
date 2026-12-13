//! A career (`documentation/campaign/careers.md`, "Career patrols"): the state between patrols
//! (date, flotilla, boat, crew, renown, patrol history, the next orders), the patrol cycle
//! (orders to a grid, arrival, time on station, the order to return, entering the base)
//! and what happens in base (report, renown, refit and re-arm, the next orders).
//!
//! Rules come from the data where it has them: `Flotilla.cfg` (bases, boats by date,
//! patrol pools, torpedo supply; [`crate::flotilla`]) and `Basic.cfg` (`[RENOWN]` rewards
//! and side multipliers, `[PLAYER_RENOWN]` rank levels, `[TIME]` days in base,
//! `[SUBMARINE<n>]` boat names, crew complement and days in base, `[SUBMARINE_AMMO<n>]` the
//! default torpedo load by year; `notes/content/rules/career.md`, `notes/content/rules/boats.md`).
//! Observed: the objectives "Reach grid" and "Patrol grid for 24 hours"
//! (`notes/observed/ui/stations.md`); the patrol starts in harbour, at a quay of the base
//! (`notes/observed/career/career.md`: [`Berth`], the land layer's naval base unit). *Ours*: how close to the base ends a patrol, that time
//! on station adds up while inside the grid, the hour of departure.

pub mod berths;
mod crew;
mod data;
pub mod hq;
mod patrol;
pub mod requests;
mod rules;
mod state;
#[cfg(test)]
pub(crate) mod tests;

pub use berths::{Berth, LAND_LAYER, NAVAL_BASE_TYPE, load_berths};
pub use data::CareerData;
pub use patrol::*;
pub use rules::*;
pub use state::*;
