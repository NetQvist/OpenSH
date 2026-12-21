//! The raw content of a `.mis` mission file (`notes/formats/mis/README.md`): header, scripted
//! groups, stand-alone units with their waypoints, map zones, objectives, triggers and
//! events. Values stay in the file's units (knots, degrees, map metres, kilometres);
//! interpretation happens in the loader ([`super::build_scenario`]) and the mission script
//! ([`super::script`]).
//!
//! Built on the shared INI dialect (`opensh_formats::ini`, line comments only: `;` inside a
//! briefing is text). Lenient like every OpenSH parser: it never panics, missing keys take
//! the documented defaults, units without a usable position are dropped and counted, and
//! section kinds not used (random groups, ordnance, map notes) are only counted. Unknown
//! trigger, objective and event kinds are kept as `Other` with their code. Every key of a
//! section this parser reads that it does not take is counted in [`MisFile::unread_keys`];
//! [`UNAPPLIED`] lists the keys and section kinds known and deliberately left to other
//! readers or not applied, with the reason (`documentation/simulation/missions.md`,
//! "Keys").

use std::collections::BTreeMap;

use opensh_formats::ini::{Comments, Ini, Section};

mod keys;
mod parse;

pub use keys::*;
pub use parse::*;

/// Errors that make a file unusable as a mission.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MisError {
    /// No `[Mission]` section.
    #[error("no [Mission] section")]
    NoMissionSection,
}

/// The `[Mission]` header.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MisHeader {
    /// Title (may be empty).
    pub title: String,
    /// 0 = single player, 1 = multiplayer.
    pub mission_type: i64,
    /// 0 = playable mission, 1 = campaign layer.
    pub data_type: i64,
    /// Start date and time as written (`Year`, `Month`, `Day`, `Hour`, `Minute`).
    pub year: i32,
    /// Month 1..12.
    pub month: u32,
    /// Day 1..31.
    pub day: u32,
    /// Hour 0..23.
    pub hour: u32,
    /// Minute 0..59.
    pub minute: u32,
    /// Fog level 0..3.
    pub fog: i64,
    /// Cloud cover 0..2.
    pub clouds: i64,
    /// Precipitation 0..2.
    pub precip: i64,
    /// Wind direction in degrees.
    pub wind_heading_deg: f64,
    /// Wind speed in m/s.
    pub wind_speed: f64,
    /// `SeaType` (meaning unknown; 0, 80 or 150).
    pub sea_type: i64,
    /// `FogRand`, `CloudsRand`, `PrecipRand`, `WindRand`: how far each weather item may
    /// drift from the start, 0..2 (`notes/formats/mis/README.md`; `crate::weather::Variation`).
    pub weather_rand: [i64; 4],
    /// `WeatherRndInterval`: hours between weather changes as written (0..96).
    pub weather_interval_h: f64,
}

impl MisHeader {
    /// The start date as the files' `YYYYMMDD` integer.
    pub fn date_code(&self) -> i64 {
        i64::from(self.year) * 10_000 + i64::from(self.month) * 100 + i64::from(self.day)
    }
}

/// One waypoint (`[... .Waypoint K]`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MisWaypoint {
    /// Speed from this waypoint on, knots; 0 stops the unit there (twoteam/
    /// behaviour_spec_two_team.md 9.4a (A)), NaN (no `Speed` key) keeps the speed.
    pub speed_kn: f64,
    /// `Radius`: random placement radius of the waypoint, kilometres (*Likely*; applied at
    /// load by [`super::placement`]).
    pub radius: f64,
    /// `Loop`: waypoint index to jump back to, if any (`-1` = none).
    pub loop_to: Option<i64>,
    /// `LoopProbability`, percent.
    pub loop_probability: i64,
    /// Map metres east (`Long`).
    pub long: f64,
    /// Map metres north (`Lat`).
    pub lat: f64,
    /// Metres above sea level.
    pub height: f64,
}

/// `CrewRating` of a unit that has none: 3, the value of 80 % of the units
/// (`notes/formats/mis/README.md`; *data statistics*).
pub const DEFAULT_CREW_RATING: i64 = 3;

/// One unit (`[Unit N]` or `[Group N.Unit M]`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MisUnit {
    /// Section name, for messages.
    pub section: String,
    /// Instance name.
    pub name: String,
    /// Class name (roster file stem = unit `ClassName`).
    pub class: String,
    /// Numeric unit type (`Type`).
    pub type_code: i64,
    /// Nationality folder (`Origin`).
    pub origin: String,
    /// 0 neutral, 1 Allied, 2 Axis.
    pub side: i64,
    /// Player-controlled (`Commander=1`).
    pub commander: bool,
    /// `GameEntryDate` (`YYYYMMDD`), 0 if absent.
    pub entry_date: i64,
    /// `GameExitDate` (`YYYYMMDD`), 0 if absent.
    pub exit_date: i64,
    /// Map metres east (`Long`).
    pub long: f64,
    /// Map metres north (`Lat`).
    pub lat: f64,
    /// Metres above sea level (negative = depth).
    pub height: f64,
    /// Initial heading, compass degrees.
    pub heading_deg: f64,
    /// Initial speed, knots.
    pub speed_kn: f64,
    /// Start delay in minutes.
    pub delay_min: i64,
    /// `GameEntryTime` (`HHMM`, local mission time), 0 if absent.
    pub entry_time: i64,
    /// `GameExitTime` (`HHMM`), 0 if absent.
    pub exit_time: i64,
    /// `RandStartRadius`: the unit starts anywhere within this many kilometres of its
    /// position (*Likely* km, the campaign's reading: `opensh_campaign::campaign::RADIUS_UNIT_M`).
    pub start_radius_km: f64,
    /// `DeleteOnLastWaypoint`.
    pub delete_on_last_waypoint: bool,
    /// `DockedShip`: a ship moored at its berth (it stays there, `documentation/simulation/ai.md`,
    /// "Docked ships").
    pub docked: bool,
    /// `CrewRating` 0..4 (crew quality; Likely), [`DEFAULT_CREW_RATING`] if absent.
    pub crew_rating: i64,
    /// `Loadout`: the name of an equipment loadout of the unit's class (aircraft: a cfg
    /// `[Loadout N] Name` such as `6xDepth Charge`; ships: an `.eqp` `Loadout` label such
    /// as `Armed`); `None` if absent or empty.
    pub loadout: Option<String>,
    /// `CargoInt`: hold cargo kind (0 freight, 1 ammunition, 2 oil; Likely,
    /// `notes/content/rules/overview.md`); `None` if absent or negative.
    pub cargo_int: Option<i64>,
    /// `CargoExt`: index into `Sea/CargoDef.cfg` (deck cargo); `None` if absent or negative.
    pub cargo_ext: Option<i64>,
    /// `CfgDate` (`YYYYMMDD`): the date of the class's fit the unit carries; `None` if
    /// absent or not a date (one GWX file writes 7 digits).
    pub cfg_date: Option<u32>,
    /// `EvolveFromEntryDate`: the fit follows the date the unit is in play, not `CfgDate`.
    pub evolve: bool,
    /// Waypoints in order.
    pub waypoints: Vec<MisWaypoint>,
    /// Index of the waypoint the unit steers for first: 0 as read; set by the head start of
    /// a unit under way at the start ([`super::head_start`]).
    pub next_wp: usize,
}

/// A scripted group (`[Group N]`) with its units in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MisGroup {
    /// `GroupName`.
    pub name: String,
    /// `CommandUnitName`: the unit whose waypoints the group follows.
    pub command_unit_name: String,
    /// `RandStartRadius`: the whole group starts anywhere within this many kilometres of
    /// its placed position (*Likely* km).
    pub start_radius_km: f64,
    /// `Category`: 0 sea, 1 air ([`AIR_CATEGORY`]), 2 land.
    pub category: i64,
    /// Units in index order.
    pub units: Vec<MisUnit>,
}

/// A group's `Category` of aircraft: its members without waypoints fly the command
/// unit's route at their start offset (`documentation/simulation/missions.md`, "Missions").
pub const AIR_CATEGORY: i64 = 1;

impl MisUnit {
    /// The date (`YYYYMMDD`) of the fit the unit carries when it is not the mission's: its
    /// `CfgDate`, unless `EvolveFromEntryDate` lets the fit follow the date in play.
    pub fn fit_date(&self) -> Option<u32> {
        if self.evolve { None } else { self.cfg_date }
    }
}

impl MisGroup {
    /// Index of the command unit: the unit named by `CommandUnitName`, else the first.
    pub fn command_index(&self) -> usize {
        self.units
            .iter()
            .position(|u| u.name == self.command_unit_name)
            .unwrap_or(0)
    }
}

/// What an objective asks for (`Obj`).
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectiveKind {
    /// 0: destroy `count` units of a class.
    DestroyClass {
        /// Class name.
        class: String,
        /// How many.
        count: i64,
    },
    /// 1: reach a map zone.
    ReachZone {
        /// Zone name.
        zone: String,
    },
    /// 2: sink tonnage.
    SinkTonnage {
        /// Tons.
        tonnage: f64,
        /// `TonnageType`: which ships count ([`TonnageType`]).
        tonnage_type: TonnageType,
    },
    /// Any other `Obj` value.
    Other(i64),
}

/// `TonnageType` of tonnage objectives and triggers: 0 any ship, 1 merchants, 2 warships
/// (*Likely*, from the tonnages the missions ask for: `notes/content/rules/overview.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TonnageType {
    /// 0 (and any other value): every ship and boat.
    #[default]
    Any,
    /// 1: merchants.
    Merchant,
    /// 2: warships and submarines.
    Warship,
}

impl TonnageType {
    /// From the file's code.
    pub fn from_code(code: i64) -> Self {
        match code {
            1 => TonnageType::Merchant,
            2 => TonnageType::Warship,
            _ => TonnageType::Any,
        }
    }
}

/// One `[Objective N]`.
#[derive(Debug, Clone, PartialEq)]
pub struct MisObjective {
    /// `ObjName`: the identifier triggers and events use, and the text the player reads
    /// (the missions come in per-language copies).
    pub name: String,
    /// The goal.
    pub kind: ObjectiveKind,
    /// `ObjType`: 0 primary, 1 secondary, 2 hidden, 3 bonus (shown when completed;
    /// *Likely*, `notes/formats/mis/README.md`).
    pub importance: i64,
    /// `RenownAwarded` on completion.
    pub renown: f64,
}

/// One `[MapZone N]`: a named circle on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct MisZone {
    /// `Name` (triggers and objectives refer to it).
    pub name: String,
    /// `Radius`, kilometres (*Likely*).
    pub radius_km: f64,
    /// `MinHeight` / `MaxHeight` (metres; negative = depth), when the file gives them.
    pub heights: Option<(f64, f64)>,
    /// Map metres east (`Long`).
    pub long: f64,
    /// Map metres north (`Lat`).
    pub lat: f64,
}

/// What a trigger waits for (`[Trigger N] Type`).
#[derive(Debug, Clone, PartialEq)]
pub enum TriggerKind {
    /// 0: the player's boat is inside a map zone.
    ReachZone {
        /// `ZoneName`.
        zone: String,
    },
    /// 1: minutes since the mission start (`Time`; *Likely*).
    Time {
        /// Minutes.
        minutes: f64,
    },
    /// 2: an objective reached a state (`ObjState`: 0 = completed, 1 = failed, *reference*).
    Objective {
        /// `ObjName`.
        objective: String,
        /// `ObjState`.
        state: i64,
    },
    /// 3: a named unit was destroyed.
    UnitDestroyed {
        /// `UnitName`.
        unit: String,
    },
    /// 4: a number of units of a class were destroyed.
    ClassDestroyed {
        /// `ClassName`.
        class: String,
        /// `No`.
        count: i64,
    },
    /// 5: the player sank a tonnage.
    Tonnage {
        /// `Tonnage`.
        tonnage: f64,
        /// `TonnageType`.
        tonnage_type: TonnageType,
    },
    /// Any other `Type`.
    Other(i64),
}

/// One `[Trigger N]`.
#[derive(Debug, Clone, PartialEq)]
pub struct MisTrigger {
    /// `TrigName` (events list triggers by name).
    pub name: String,
    /// The condition.
    pub kind: TriggerKind,
}

/// What an event does (`[Event N] Type`).
#[derive(Debug, Clone, PartialEq)]
pub enum EventAction {
    /// 0: a message to the player (`|` = line break).
    Message {
        /// `Message`.
        text: String,
        /// `RepeatedUntilReceived`: held until the boat can receive it (*ours*).
        repeated: bool,
        /// `Critical`.
        critical: bool,
    },
    /// 1: changes an objective; `Cmd` bits 1 show, 2 fail, 4 complete (1, 4 and 5 occur;
    /// fail is the manual's third box, *Likely*).
    Objective {
        /// `Obj` (an `ObjName`).
        objective: String,
        /// `Cmd`.
        command: i64,
    },
    /// 2: spawns or removes a unit or group; `Cmd` bits 1 spawn, 2 delete (only 1 occurs).
    Instance {
        /// `Inst`: a unit `Name` or a `GroupName`.
        instance: String,
        /// `Cmd`.
        command: i64,
    },
    /// Any other `Type`.
    Other(i64),
}

/// One `[Event N]`.
#[derive(Debug, Clone, PartialEq)]
pub struct MisEvent {
    /// `EventName`.
    pub name: String,
    /// `Trigger1..TriggerN` (`TriggersNo` of them): all must have fired (*Likely*).
    pub triggers: Vec<String>,
    /// The action.
    pub action: EventAction,
}

/// A parsed mission file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MisFile {
    /// `[Mission]`.
    pub header: MisHeader,
    /// Scripted groups in index order.
    pub groups: Vec<MisGroup>,
    /// Stand-alone units in index order.
    pub units: Vec<MisUnit>,
    /// Objectives in index order.
    pub objectives: Vec<MisObjective>,
    /// Map zones in index order.
    pub zones: Vec<MisZone>,
    /// Triggers in index order.
    pub triggers: Vec<MisTrigger>,
    /// Events in index order.
    pub events: Vec<MisEvent>,
    /// Sections not used, counted by kind (`RndGroup`, `MapNote`, ... and `malformed`).
    pub ignored: BTreeMap<String, usize>,
    /// Units dropped because they lack a class or position (section names).
    pub dropped_units: Vec<String>,
    /// Keys of the sections this parser reads that it did not take, as `Kind.Key`
    /// (`Unit.NextWP`, `Event.Foo`), counted. Known ones are in [`UNAPPLIED`].
    pub unread_keys: BTreeMap<String, usize>,
}

impl MisFile {
    /// All units: group units (groups in order) then stand-alone units.
    pub fn all_units(&self) -> impl Iterator<Item = &MisUnit> {
        self.groups
            .iter()
            .flat_map(|g| g.units.iter())
            .chain(self.units.iter())
    }
}

/// Where a section belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// `[Group g.Unit u]`.
    GroupUnit(u32, u32),
    /// `[Unit u]`.
    Unit(u32),
}
