//! Parsing a mission file's sections into its records.

use super::*;

/// A section path such as `Group 1.Unit 2.Waypoint 3`, split into `(kind, index)` parts.
pub(super) fn split_path(name: &str) -> Option<Vec<(&str, u32)>> {
    name.split('.')
        .map(|part| {
            let (kind, index) = part.trim().rsplit_once(' ')?;
            Some((kind.trim(), index.trim().parse().ok()?))
        })
        .collect()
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

pub(super) fn small(s: &Section, key: &str, default: u32, max: u32) -> u32 {
    u32::try_from(s.int_or(key, i64::from(default)))
        .unwrap_or(default)
        .min(max)
}

pub(super) fn parse_header(s: &Section) -> MisHeader {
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

pub(super) fn parse_unit(s: &Section) -> MisUnit {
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
        route_ended: false,
        waypoints: Vec::new(),
        next_wp: 0,
    }
}

/// A `CfgDate` value as a date code, if it is one (year 1900..2099, month 1..12, day 1..31).
pub(super) fn config_date(code: i64) -> Option<u32> {
    let (year, month, day) = (code / 10_000, code / 100 % 100, code % 100);
    ((1900..2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| u32::try_from(code).ok())
        .flatten()
}

pub(super) fn parse_waypoint(s: &Section) -> MisWaypoint {
    let loop_to = s.int_or("Loop", -1);
    MisWaypoint {
        // No `Speed` key: NaN, the unit keeps its speed; 0 stops it.
        speed_kn: s.float_or("Speed", f64::NAN),
        radius: s.float_or("Radius", 0.0),
        loop_to: (loop_to >= 0).then_some(loop_to),
        loop_probability: s.int_or("LoopProbability", 100),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
    }
}

pub(super) fn parse_objective(s: &Section) -> MisObjective {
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

pub(super) fn parse_zone(s: &Section) -> MisZone {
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

pub(super) fn parse_trigger(s: &Section) -> MisTrigger {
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

pub(super) fn parse_event(s: &Section) -> MisEvent {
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
