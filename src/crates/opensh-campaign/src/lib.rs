//! The campaign world (`documentation/campaign/README.md`): the land, random and scripted
//! layers of `data/Campaigns/Campaign` (`notes/formats/mis/campaign-layers.md`, "Campaign layers") and
//! which groups exist where at a given time.
//!
//! [`Campaign::load`] reads the layers and the roster; [`Campaign::spawns_in`] places
//! every group alive at a time inside an [`Area`] (random-group instances, scripted groups,
//! land units), dead-reckoned along their routes and deterministic for a seed; the result
//! converts to the sim's mission types ([`SpawnGroup::to_mis_group`]). [`Streamer`]
//! reports groups entering and leaving a radius around the player as time passes.
//! [`AirCover`] and [`AirPatrols`] send patrol aircraft from the air bases at the player
//! (`AirStrike.cfg` sessions). [`world`] adds the living world around a patrol: contact
//! reports, wolfpacks and generated orders, resupply, land defences.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod air;
mod area;
pub mod awards;
pub mod barracks;
mod campaign;
pub mod career;
pub mod emblems;
pub mod flotilla;
pub mod generated;
pub mod grid;
pub mod import;
pub mod layers;
pub mod office;
pub mod radio;
pub mod refit;
mod rng;
pub mod roster;
mod route;
pub mod save;
mod spawn;
mod stream;
pub mod time;
pub mod world;

pub use air::{AirBase, AirCover, AirLaunch, AirPatrols, AirStrikeSettings};
pub use area::Area;
pub use campaign::{
    CAMPAIGN_DIR, Campaign, CampaignError, CampaignReport, RADIUS_UNIT_M, RouteBranches,
};
pub use layers::{GroupCategory, Layer, UnitKind};
pub use route::{MotionState, Reroute, Reroutes};
pub use spawn::{ESCORT_SCREEN_M, GroupKey, SpawnGroup, SpawnUnit, formation, to_mis_file};
pub use stream::{
    InPlay, LEAVE_FACTOR, STOPPED_SPEED_MS, STRAGGLE_DISTANCE_M, StraggleRule, StreamUpdate,
    Streamer, UnitInPlay, stragglers,
};
pub use time::CampaignTime;
