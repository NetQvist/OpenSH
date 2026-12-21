//! Scenarios: single missions from `.mis` files and the built-in slice scenario (owner:
//! mission; design in `documentation/simulation/missions.md`, "Missions").
//!
//! [`load_mission`] reads a mission through the VFS ([`mis::parse`]), picks the mission
//! frame's origin (the player's start), converts every position with
//! [`mission_frame_position`], spawns the ships and submarines whose classes load
//! (`data::load_unit_class`, cached per class name; a missing class skips its units with a
//! warning) and gives every non-player unit an AI [`Route`]. Units with a start delay
//! are spawned dormant (out of play) and the mission's objectives, triggers and events
//! become the [`script::MissionScript`] in [`SimState::mission`]; [`debrief`] builds the
//! debriefing from it.

mod build;
mod dated;
pub mod debrief;
mod fit;
pub mod head_start;
pub mod land;
mod load;
pub mod mis;
pub mod placement;
pub mod script;
pub mod seats;
mod slice;
mod spawn;

pub use build::*;
pub use fit::*;
pub use load::*;
pub use slice::*;
pub use spawn::*;

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::DVec3;
use opensh_core::angle::heading_vector;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_vfs::{Vfs, VfsError};

use crate::ai::{Jump, PathEnd, Route, Waypoint};
use crate::data::{self, DataError, UnitCatalog};
use crate::physics::{KNOT, Propulsion, ShipParams, SubmarineParams};
use crate::sea;
use crate::sensors::daylight::SkyClock;
use crate::sensors::library::Equipment;
use crate::sides::side_of_code as side_of;
use crate::state::{Body, ClassId, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};
use crate::weapons::{self, SubmarineFit};

pub use mis::{MisFile, MisUnit};

/// A loaded scenario: the initial state plus what the world/renderer need.
#[derive(Debug, Clone)]
pub struct Scenario {
    /// Initial simulation state (units spawned, AI waypoints set).
    pub state: SimState,
    /// Mission start, UTC: (year, month, day, hour, minute, second). A mission file's start
    /// time is the local clock of its origin's nautical time zone ([`clock_zone_hours`]),
    /// converted here; built-in scenarios and patrols give theirs in UTC.
    pub start_utc: (i32, u32, u32, u32, u32, u32),
    /// Hours the mission clock (the file's start time; the HUD shows it moved by the boat's
    /// zone) runs ahead of UTC:
    /// the origin's nautical time zone for a mission file, 0 for built-in scenarios and
    /// patrols.
    pub clock_offset_h: i32,
    /// Latitude/longitude in degrees of the mission frame's origin.
    pub origin_lat_lon: (f64, f64),
    /// Mission title (empty for the built-in scenario).
    pub title: String,
    /// Weather at the start.
    pub weather: Weather,
    /// What was loaded and what was skipped.
    pub report: LoadReport,
}

/// Starting weather from the `[Mission]` header (levels as in the file).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Weather {
    /// Fog level 0..3.
    pub fog: i64,
    /// Cloud cover 0..2.
    pub clouds: i64,
    /// Precipitation 0..2.
    pub precip: i64,
    /// Wind direction, compass degrees as written (from or towards is not known).
    pub wind_heading_deg: f64,
    /// Wind speed, m/s.
    pub wind_speed: f64,
}

/// Counts of what a mission load did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadReport {
    /// Units spawned.
    pub spawned: usize,
    /// Classes that failed to load, with the number of units skipped for each.
    pub missing_classes: BTreeMap<String, usize>,
    /// Units skipped because their type is no unit's: ordnance types in unit sections (none
    /// in any set: minefields and nets are `[OrdnanceUnit N]`, read by `hazards`) and
    /// unknown codes. Land units are not counted: they become land sites
    /// ([`land_sites`](Self::land_sites)) or air bases.
    pub unsupported: usize,
    /// Land units placed as land sites ([`land::site_specs`], `crate::land`).
    pub land_sites: usize,
    /// Units not in play because the mission date lies outside their entry/exit dates
    /// (skipped), or because their route ended before the start ([`head_start`]).
    pub out_of_service: usize,
    /// Units spawned dormant: they enter after their start delay or when an event spawns
    /// them (`script`); not counted as skipped.
    pub delayed: usize,
    /// Units dropped by the parser (no class or position).
    pub malformed: usize,
    /// Sections not used, by kind (random groups, triggers, events, ...).
    pub ignored_sections: BTreeMap<String, usize>,
    /// Objectives parsed.
    pub objectives: usize,
    /// Triggers parsed.
    pub triggers: usize,
    /// Events parsed.
    pub events: usize,
    /// Units whose start or waypoints were placed by a random radius
    /// (`RandStartRadius`, waypoint `Radius`; [`placement`]).
    pub scattered: usize,
    /// Units under way at the start: moved along their route from their entry date and time
    /// ([`head_start`]).
    pub under_way: usize,
    /// Units that leave the mission at the end of their route (`DeleteOnLastWaypoint`).
    pub leave_at_end: usize,
    /// Units that leave on their exit date and time during play (`GameExitDate`,
    /// `GameExitTime`; a group on its command unit's).
    pub exit_in_play: usize,
    /// Keys of the file the parser did not take ([`mis::MisFile::unread_keys`]).
    pub unread_keys: BTreeMap<String, usize>,
}

impl LoadReport {
    /// Units skipped for any reason.
    pub fn skipped(&self) -> usize {
        self.missing_classes.values().sum::<usize>()
            + self.unsupported
            + self.out_of_service
            + self.malformed
    }
}

/// Errors while loading a mission.
#[derive(Debug, thiserror::Error)]
pub enum MissionError {
    /// The file is missing.
    #[error("mission `{0}` not found")]
    NotFound(String),
    /// Malformed or unsupported content.
    #[error("{0}")]
    Invalid(String),
}

/// A mission file position (`Long`, `Lat` in map metres, `Height` in metres) in the mission
/// frame whose origin is `origin` (map space is flat, so this is the wrapped
/// difference; `y` = height).
pub fn mission_frame_position(origin: WorldPos, long: f64, lat: f64, height: f64) -> DVec3 {
    origin.delta_to(WorldPos::from_mission(long, lat, height))
}

/// The daylight clock of a mission starting at `start_utc` with its frame's origin at
/// `origin` under `weather` (`sensors::daylight`); `None` (logged) for an invalid date.
pub fn sky_clock(
    start_utc: (i32, u32, u32, u32, u32, u32),
    origin: WorldPos,
    weather: &Weather,
) -> Option<SkyClock> {
    let clock = SkyClock::from_mission(start_utc, origin, weather.clouds, weather.precip);
    if clock.is_none() {
        tracing::warn!(
            ?start_utc,
            "invalid mission start: the sensors keep full daylight"
        );
    }
    clock
}

/// The visibility at sea level (m) under a mission's `weather` (rain in every sea and
/// month): `opensh_core::visibility`, the mapping the renderer draws with. The visual
/// sensors cap every observer's range by it.
pub fn weather_visibility(weather: &Weather) -> f64 {
    opensh_core::visibility::mission_visibility_m(weather.fog, weather.precip, weather.wind_speed)
}

/// The player's boat chosen for a mission (the single-mission menu's boat list;
/// `documentation/simulation/missions.md`, "The player's boat"): it replaces the class of
/// the mission's player submarine, which keeps its name, place, orders and crew rating,
/// and is fitted as boat version `boat` was in `year`: the year row of the version's
/// `Basic.cfg` `[SUBMARINE_AMMOn]` gives the tubes, the torpedo load, the tower, the guns
/// and the electronics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerBoat {
    /// The unit class (`SSTypeVIIC`).
    pub class: String,
    /// `[SUBMARINE<t>]` type and version (`(1, 2)`: VIIC/41).
    pub boat: (usize, usize),
    /// The fitting year (a `Year<y>` of the version's `[SUBMARINE_AMMOn]`).
    pub year: i32,
}

/// Mission `Type` code of an air base (land unit; `notes/formats/mis/README.md`: land groups hold
/// 403..408; 406 is the one whose units are airfields, reading *Likely* from the class
/// names). Aircraft without an air base of their side fly home along their spawn heading
/// (`air`).
pub const AIR_BASE_TYPE: i64 = 406;

/// `DelayMin` of 99 days (142 560 min), the data's only start delay outside random groups:
/// the mission editor's "held until an event spawns it" (`notes/formats/mis/README.md`). A unit or
/// group with it that no spawn event names enters at the start: the academy courses hold
/// their convoy or large merchant so, yet their briefings, objectives and messages need
/// them from the start (*Likely*, `documentation/simulation/missions.md`, "Missions").
pub const UNTIL_SPAWNED_MIN: i64 = 142_560;

/// The spawning loop shared by [`build_scenario`] and [`spawn_group`]: date and type
/// filters, class cache, the player (first commander submarine; every one when
/// `seated`), group routes.
struct Spawner {
    origin: WorldPos,
    /// Date code `YYYYMMDD` for the entry/exit filters.
    date: i64,
    /// Start time `HHMM` for the entry/exit times on the start date (0 for campaign groups).
    start_hhmm: i64,
    classes: HashMap<String, Option<ClassId>>,
    player_taken: bool,
    /// Every commander submarine is a player boat (multiplayer seats, [`seats`]).
    seated: bool,
    /// Units with a start delay are spawned and held back (missions); otherwise skipped.
    hold_delayed: bool,
    /// Units held back: a group whole (its delay is its command unit's) or one unit.
    dormant: Vec<script::Dormant>,
    /// Unit names and the ids they spawned as.
    named: Vec<(String, UnitId)>,
    /// Units that leave at the end of their route (`DeleteOnLastWaypoint`; missions).
    leave_at_end: Vec<script::LeaveAtEnd>,
    /// Units that leave on their exit date and time during play (missions).
    exits: Vec<script::ExitAt>,
}

/// What [`Spawner::spawn`] spawns: a group's units with its command unit's index (or one
/// single unit, no command), and whether a spawn event of the mission names the group or
/// one of its units (an [`UNTIL_SPAWNED_MIN`] delay holds only those).
#[derive(Clone, Copy)]
struct SpawnGroup<'a> {
    units: &'a [MisUnit],
    command: Option<usize>,
    /// The group's `Category` (0 for a single unit): an air group's members fly with
    /// its command unit ([`mis::AIR_CATEGORY`]).
    category: i64,
    event_spawned: bool,
}

/// How a unit's group enters ([`Spawner::admit`]): the group's start delay (its command
/// unit's; `None` for a single unit) and whether a spawn event names the group or a unit.
#[derive(Clone, Copy)]
struct GroupEntry {
    delay: Option<i64>,
    event_spawned: bool,
}

/// What [`Spawner::admit`] decided for one unit.
struct Admitted {
    class_id: ClassId,
    kind: UnitKind,
    /// Start delay in minutes (0: in at once).
    delay: i64,
    player: bool,
}
