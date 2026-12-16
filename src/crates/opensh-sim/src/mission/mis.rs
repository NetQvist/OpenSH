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
    /// Speed from this waypoint on, knots.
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
    /// 2: an objective reached a state (`ObjState`: 0 = completed, *Likely*).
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

/// Keys (`Kind.Key`, the kinds of [`MisFile::unread_keys`]) and section kinds (as in
/// [`MisFile::ignored`]) that the mission loader knows and leaves to other readers or does
/// not apply, with the reason. Survey and counts: `notes/formats/mis/sections.md`
/// ("Mission script survey"); real-data test `real_missions_keys_explained`.
pub const UNAPPLIED: &[(&str, &str)] = &[
    (
        "Mission.Briefing",
        "read by the front end's mission list (opensh-ui missions)",
    ),
    ("EditorParams.InitLongOff", "editor view state"),
    ("EditorParams.InitLatOff", "editor view state"),
    ("EditorParams.ZoomIndex", "editor view state"),
    (
        "Group.DeleteOnLastWaypoint",
        "each unit carries its own DeleteOnLastWaypoint, which is applied",
    ),
    (
        "Group.EvolveFromEntryDate",
        "equal to each of its units' own EvolveFromEntryDate in every group of the three \
         sets; the units' keys are applied",
    ),
    (
        "Unit.ReportPosMin",
        "position reports are the campaign's (opensh-campaign world::reports); no single, \
         academy or museum unit has one, one multiplayer unit does (multiplayer is out of \
         scope)",
    ),
    ("Unit.ReportPosProbability", "with ReportPosMin"),
    (
        "Unit.SecondsUntilReport",
        "with ReportPosMin (campaign layers; one multiplayer unit)",
    ),
    (
        "Unit.NextWP",
        "always 0: the route starts at its first waypoint",
    ),
    (
        "RndGroup",
        "random groups are the campaign's (opensh-campaign: spawn radius, formations, \
         reports); among playable missions only GWX multiplayer files have them \
         (multiplayer is out of scope)",
    ),
    (
        "OrdnanceUnit",
        "read by the hazards loader (opensh-sim hazards::field)",
    ),
    (
        "MapNote",
        "author's notes for the navigation map; not shown yet",
    ),
];

/// The reason [`UNAPPLIED`] gives for a `Kind.Key` or a section kind, if listed.
pub fn unapplied_reason(key: &str) -> Option<&'static str> {
    UNAPPLIED
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, why)| *why)
}

/// Keys the parser takes, per section kind.
const MISSION_KEYS: &[&str] = &[
    "Title",
    "MissionType",
    "MissionDataType",
    "Year",
    "Month",
    "Day",
    "Hour",
    "Minute",
    "Fog",
    "Clouds",
    "Precip",
    "WindHeading",
    "WindSpeed",
    "SeaType",
    "FogRand",
    "CloudsRand",
    "PrecipRand",
    "WindRand",
    "WeatherRndInterval",
];
const GROUP_KEYS: &[&str] = &[
    "GroupName",
    "CommandUnitName",
    "RandStartRadius",
    "Category",
];
const UNIT_KEYS: &[&str] = &[
    "Name",
    "Class",
    "Type",
    "Origin",
    "Side",
    "Commander",
    "GameEntryDate",
    "GameEntryTime",
    "GameExitDate",
    "GameExitTime",
    "Long",
    "Lat",
    "Height",
    "Heading",
    "Speed",
    "DelayMin",
    "DeleteOnLastWaypoint",
    "DockedShip",
    "CrewRating",
    "Loadout",
    "CargoInt",
    "CargoExt",
    "RandStartRadius",
    "CfgDate",
    "EvolveFromEntryDate",
];
const WAYPOINT_KEYS: &[&str] = &[
    "Speed",
    "Radius",
    "Loop",
    "LoopProbability",
    "Long",
    "Lat",
    "Height",
];
const OBJECTIVE_KEYS: &[&str] = &[
    "ObjName",
    "Obj",
    "ObjType",
    "RenownAwarded",
    "ClassName",
    "Class",
    "No",
    "ZoneName",
    "Tonnage",
    "TonnageType",
];
const ZONE_KEYS: &[&str] = &[
    "Name",
    "Radius",
    "MinHeight",
    "MaxHeight",
    "Long",
    "Lat",
    "Height",
];
const TRIGGER_KEYS: &[&str] = &[
    "TrigName",
    "Type",
    "ZoneName",
    "Time",
    "ObjName",
    "ObjState",
    "UnitName",
    "ClassName",
    "Class",
    "No",
    "Tonnage",
    "TonnageType",
];
const EVENT_KEYS: &[&str] = &[
    "EventName",
    "Type",
    "TriggersNo",
    "Message",
    "RepeatedUntilReceived",
    "Critical",
    "Obj",
    "Cmd",
    "Inst",
];

/// Whether `key` is one of `known`, or (events) a `TriggerK` key.
fn key_taken(kind: &str, key: &str, known: &[&str]) -> bool {
    known.iter().any(|k| k.eq_ignore_ascii_case(key))
        || (kind == "Event"
            && key.len() > 7
            && key[..7].eq_ignore_ascii_case("Trigger")
            && key[7..].bytes().all(|b| b.is_ascii_digit()))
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

/// A section path such as `Group 1.Unit 2.Waypoint 3`, split into `(kind, index)` parts.
fn split_path(name: &str) -> Option<Vec<(&str, u32)>> {
    name.split('.')
        .map(|part| {
            let (kind, index) = part.trim().rsplit_once(' ')?;
            Some((kind.trim(), index.trim().parse().ok()?))
        })
        .collect()
}

/// Where a section belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// `[Group g.Unit u]`.
    GroupUnit(u32, u32),
    /// `[Unit u]`.
    Unit(u32),
}

/// Parses a mission file from its bytes (cp1252).
pub fn parse(bytes: &[u8]) -> Result<MisFile, MisError> {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let mission = ini.section("Mission").ok_or(MisError::NoMissionSection)?;
    let mut file = MisFile {
        header: parse_header(mission),
        ..MisFile::default()
    };

    let mut groups: BTreeMap<u32, MisGroup> = BTreeMap::new();
    let mut units: BTreeMap<Owner, MisUnit> = BTreeMap::new();
    let mut waypoints: BTreeMap<(Owner, u32), MisWaypoint> = BTreeMap::new();
    let mut objectives: BTreeMap<u32, MisObjective> = BTreeMap::new();
    let mut zones: BTreeMap<u32, MisZone> = BTreeMap::new();
    let mut triggers: BTreeMap<u32, MisTrigger> = BTreeMap::new();
    let mut events: BTreeMap<u32, MisEvent> = BTreeMap::new();
    let mut ignore = |kind: &str| *file.ignored.entry(kind.to_string()).or_default() += 1;
    let mut unread: BTreeMap<String, usize> = BTreeMap::new();
    let mut note_keys = |kind: &str, section: &Section, known: &[&str]| {
        for e in &section.entries {
            if !key_taken(kind, &e.key, known) {
                *unread.entry(format!("{kind}.{}", e.key)).or_default() += 1;
            }
        }
    };

    for section in &ini.sections {
        let name = section.name.as_str();
        if name.eq_ignore_ascii_case("Mission") {
            note_keys("Mission", section, MISSION_KEYS);
            continue;
        }
        if name.eq_ignore_ascii_case("EditorParams") {
            note_keys("EditorParams", section, &[]);
            continue;
        }
        let Some(path) = split_path(name) else {
            ignore("malformed");
            continue;
        };
        match path.as_slice() {
            [("Group", g)] => {
                note_keys("Group", section, GROUP_KEYS);
                let group = groups.entry(*g).or_default();
                group.name = section.text("GroupName");
                group.command_unit_name = section.text("CommandUnitName");
                group.start_radius_km = section.float_or("RandStartRadius", 0.0).max(0.0);
                group.category = section.int_or("Category", 0);
            }
            [("Group", g), ("Unit", u)] => {
                note_keys("Unit", section, UNIT_KEYS);
                units.insert(Owner::GroupUnit(*g, *u), parse_unit(section));
            }
            [("Unit", u)] => {
                note_keys("Unit", section, UNIT_KEYS);
                units.insert(Owner::Unit(*u), parse_unit(section));
            }
            [("Group", g), ("Unit", u), ("Waypoint", k)] => {
                note_keys("Waypoint", section, WAYPOINT_KEYS);
                waypoints.insert((Owner::GroupUnit(*g, *u), *k), parse_waypoint(section));
            }
            [("Unit", u), ("Waypoint", k)] => {
                note_keys("Waypoint", section, WAYPOINT_KEYS);
                waypoints.insert((Owner::Unit(*u), *k), parse_waypoint(section));
            }
            [("Objective", n)] => {
                note_keys("Objective", section, OBJECTIVE_KEYS);
                objectives.insert(*n, parse_objective(section));
            }
            [("MapZone", n)] => {
                note_keys("MapZone", section, ZONE_KEYS);
                zones.insert(*n, parse_zone(section));
            }
            [("Trigger", n)] => {
                note_keys("Trigger", section, TRIGGER_KEYS);
                triggers.insert(*n, parse_trigger(section));
            }
            [("Event", n)] => {
                note_keys("Event", section, EVENT_KEYS);
                events.insert(*n, parse_event(section));
            }
            [(kind, _), ..] => ignore(kind),
            [] => ignore("malformed"),
        }
    }

    for ((owner, _), wp) in waypoints {
        match units.get_mut(&owner) {
            Some(unit) => unit.waypoints.push(wp),
            None => ignore("orphan waypoint"),
        }
    }
    for (owner, unit) in units {
        if unit.class.is_empty() || !unit.long.is_finite() || !unit.lat.is_finite() {
            file.dropped_units.push(unit.section.clone());
            continue;
        }
        match owner {
            Owner::GroupUnit(g, _) => groups.entry(g).or_default().units.push(unit),
            Owner::Unit(_) => file.units.push(unit),
        }
    }
    file.groups = groups
        .into_values()
        .filter(|g| !g.units.is_empty())
        .collect();
    file.objectives = objectives.into_values().collect();
    file.zones = zones.into_values().collect();
    file.triggers = triggers.into_values().collect();
    file.events = events.into_values().collect();
    file.unread_keys = unread;
    Ok(file)
}

fn small(s: &Section, key: &str, default: u32, max: u32) -> u32 {
    u32::try_from(s.int_or(key, i64::from(default)))
        .unwrap_or(default)
        .min(max)
}

fn parse_header(s: &Section) -> MisHeader {
    MisHeader {
        title: s.text("Title"),
        mission_type: s.int_or("MissionType", 0),
        data_type: s.int_or("MissionDataType", 0),
        year: s.int_or("Year", 1939).clamp(1, 9999) as i32,
        month: small(s, "Month", 1, 12).max(1),
        day: small(s, "Day", 1, 31).max(1),
        hour: small(s, "Hour", 12, 23),
        minute: small(s, "Minute", 0, 59),
        fog: s.int_or("Fog", 0),
        clouds: s.int_or("Clouds", 0),
        precip: s.int_or("Precip", 0),
        wind_heading_deg: s.float_or("WindHeading", 0.0),
        wind_speed: s.float_or("WindSpeed", 0.0),
        sea_type: s.int_or("SeaType", 0),
        weather_rand: ["FogRand", "CloudsRand", "PrecipRand", "WindRand"].map(|k| s.int_or(k, 0)),
        weather_interval_h: s.float_or("WeatherRndInterval", 0.0),
    }
}

fn parse_unit(s: &Section) -> MisUnit {
    MisUnit {
        section: s.name.clone(),
        name: s.text("Name"),
        class: s.text("Class"),
        type_code: s.int_or("Type", -1),
        origin: s.text("Origin"),
        side: s.int_or("Side", 0),
        commander: s.int_or("Commander", 0) == 1,
        entry_date: s.int_or("GameEntryDate", 0),
        exit_date: s.int_or("GameExitDate", 0),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
        heading_deg: s.float_or("Heading", 0.0),
        speed_kn: s.float_or("Speed", 0.0),
        delay_min: s.int_or("DelayMin", 0),
        entry_time: s.int_or("GameEntryTime", 0),
        exit_time: s.int_or("GameExitTime", 0),
        start_radius_km: s.float_or("RandStartRadius", 0.0).max(0.0),
        delete_on_last_waypoint: s.get_bool("DeleteOnLastWaypoint").unwrap_or(false),
        docked: s.get_bool("DockedShip").unwrap_or(false),
        crew_rating: s.int_or("CrewRating", DEFAULT_CREW_RATING),
        loadout: s
            .get("Loadout")
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string),
        cargo_int: Some(s.int_or("CargoInt", -1)).filter(|c| *c >= 0),
        cargo_ext: Some(s.int_or("CargoExt", -1)).filter(|c| *c >= 0),
        cfg_date: config_date(s.int_or("CfgDate", 0)),
        evolve: s.get_bool("EvolveFromEntryDate").unwrap_or(false),
        waypoints: Vec::new(),
    }
}

/// A `CfgDate` value as a date code, if it is one (year 1900..2099, month 1..12, day 1..31).
fn config_date(code: i64) -> Option<u32> {
    let (year, month, day) = (code / 10_000, code / 100 % 100, code % 100);
    ((1900..2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| u32::try_from(code).ok())
        .flatten()
}

fn parse_waypoint(s: &Section) -> MisWaypoint {
    let loop_to = s.int_or("Loop", -1);
    MisWaypoint {
        speed_kn: s.float_or("Speed", 0.0),
        radius: s.float_or("Radius", 0.0),
        loop_to: (loop_to >= 0).then_some(loop_to),
        loop_probability: s.int_or("LoopProbability", 100),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
    }
}

fn parse_objective(s: &Section) -> MisObjective {
    let kind = match s.int_or("Obj", -1) {
        0 => ObjectiveKind::DestroyClass {
            // Three GWX files write `Class` instead of `ClassName`.
            class: s
                .get("ClassName")
                .or_else(|| s.get("Class"))
                .unwrap_or_default()
                .to_string(),
            count: s.int_or("No", 1),
        },
        1 => ObjectiveKind::ReachZone {
            zone: s.text("ZoneName"),
        },
        2 => ObjectiveKind::SinkTonnage {
            tonnage: s.float_or("Tonnage", 0.0),
            tonnage_type: TonnageType::from_code(s.int_or("TonnageType", 0)),
        },
        other => ObjectiveKind::Other(other),
    };
    MisObjective {
        name: s.text("ObjName"),
        kind,
        importance: s.int_or("ObjType", 0),
        renown: s.float_or("RenownAwarded", 0.0),
    }
}

fn parse_zone(s: &Section) -> MisZone {
    let heights = match (s.get_f64("MinHeight"), s.get_f64("MaxHeight")) {
        (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() => Some((lo.min(hi), lo.max(hi))),
        _ => None,
    };
    MisZone {
        name: s.text("Name"),
        radius_km: s.float_or("Radius", 0.0),
        heights,
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
    }
}

fn parse_trigger(s: &Section) -> MisTrigger {
    let kind = match s.int_or("Type", -1) {
        0 => TriggerKind::ReachZone {
            zone: s.text("ZoneName"),
        },
        1 => TriggerKind::Time {
            minutes: s.float_or("Time", 0.0),
        },
        2 => TriggerKind::Objective {
            objective: s.text("ObjName"),
            state: s.int_or("ObjState", 0),
        },
        3 => TriggerKind::UnitDestroyed {
            unit: s.text("UnitName"),
        },
        4 => TriggerKind::ClassDestroyed {
            class: s
                .get("ClassName")
                .or_else(|| s.get("Class"))
                .unwrap_or_default()
                .to_string(),
            count: s.int_or("No", 1),
        },
        5 => TriggerKind::Tonnage {
            tonnage: s.float_or("Tonnage", 0.0),
            tonnage_type: TonnageType::from_code(s.int_or("TonnageType", 0)),
        },
        other => TriggerKind::Other(other),
    };
    MisTrigger {
        name: s.text("TrigName"),
        kind,
    }
}

fn parse_event(s: &Section) -> MisEvent {
    // `TriggersNo` names how many `TriggerK` keys follow (equal in 268/268 events); read
    // every `TriggerK` present so that a wrong count loses nothing.
    let declared = usize::try_from(s.int_or("TriggersNo", 0)).unwrap_or(0);
    let mut triggers = Vec::new();
    for k in 1..=declared.max(16) {
        match s.get(&format!("Trigger{k}")) {
            Some(t) if !t.trim().is_empty() => triggers.push(t.to_string()),
            Some(_) => {}
            None if k > declared => break,
            None => {}
        }
    }
    let action = match s.int_or("Type", -1) {
        0 => EventAction::Message {
            text: s.text("Message"),
            repeated: s.get_bool("RepeatedUntilReceived").unwrap_or(false),
            critical: s.get_bool("Critical").unwrap_or(false),
        },
        1 => EventAction::Objective {
            objective: s.text("Obj"),
            command: s.int_or("Cmd", 0),
        },
        2 => EventAction::Instance {
            instance: s.text("Inst"),
            command: s.int_or("Cmd", 0),
        },
        other => EventAction::Other(other),
    };
    MisEvent {
        name: s.text("EventName"),
        triggers,
        action,
    }
}
