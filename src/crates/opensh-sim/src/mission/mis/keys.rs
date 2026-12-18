//! The keys a mission file's sections may carry, and those the simulation does not apply.

/// Keys (`Kind.Key`, the kinds of `MisFile::unread_keys`) and section kinds (as in
/// `MisFile::ignored`) that the mission loader knows and leaves to other readers or does
/// not apply, with the reason. Survey and counts: `notes/formats/mis/sections.md`
/// ("Mission script survey"); real-data test `real_missions_slow_keys_explained`.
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
pub(super) const MISSION_KEYS: &[&str] = &[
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

pub(super) const GROUP_KEYS: &[&str] = &[
    "GroupName",
    "CommandUnitName",
    "RandStartRadius",
    "Category",
];

pub(super) const UNIT_KEYS: &[&str] = &[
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

pub(super) const WAYPOINT_KEYS: &[&str] = &[
    "Speed",
    "Radius",
    "Loop",
    "LoopProbability",
    "Long",
    "Lat",
    "Height",
];

pub(super) const OBJECTIVE_KEYS: &[&str] = &[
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

pub(super) const ZONE_KEYS: &[&str] = &[
    "Name",
    "Radius",
    "MinHeight",
    "MaxHeight",
    "Long",
    "Lat",
    "Height",
];

pub(super) const TRIGGER_KEYS: &[&str] = &[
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

pub(super) const EVENT_KEYS: &[&str] = &[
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
pub(super) fn key_taken(kind: &str, key: &str, known: &[&str]) -> bool {
    known.iter().any(|k| k.eq_ignore_ascii_case(key))
        || (kind == "Event"
            && key.len() > 7
            && key[..7].eq_ignore_ascii_case("Trigger")
            && key[7..].bytes().all(|b| b.is_ascii_digit()))
}
