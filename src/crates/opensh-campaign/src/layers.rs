//! The three campaign layer files (`data/Campaigns/Campaign/Campaign_{LND,RND,SCR}.mis`,
//! `notes/formats/mis/campaign-layers.md`, "Campaign layers") as typed templates.
//!
//! Scripted and land groups and stand-alone units come from the sim's mission parser
//! ([`opensh_sim::mission::mis::parse`]); the keys it does not keep (entry/exit times,
//! `DockedShip`, group `Category`, cargo, report settings) are read here from the same INI
//! sections. Random groups and ordnance, which that parser only counts, are parsed here in
//! full. Values stay in file units; interpretation (km radii, minutes, knots) happens in
//! `crate::route` and `crate::spawn`.

use std::collections::{BTreeMap, HashMap};

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_sim::mission::mis::{self, MisUnit, MisWaypoint};

use crate::time::CampaignTime;

/// Which layer a group comes from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Layer {
    /// `_LND`: naval and air bases, coastal defences (static).
    Land,
    /// `_RND`: random group templates (all naval traffic).
    Random,
    /// `_SCR`: scripted units and groups, minefields and nets.
    Scripted,
}

impl Layer {
    /// File name suffix of the layer.
    pub fn suffix(self) -> &'static str {
        match self {
            Layer::Land => "LND",
            Layer::Random => "RND",
            Layer::Scripted => "SCR",
        }
    }

    /// Number used in deterministic roll identities.
    pub(crate) fn id(self) -> u64 {
        match self {
            Layer::Land => 1,
            Layer::Random => 2,
            Layer::Scripted => 3,
        }
    }
}

/// A group's `Category`: 0 sea, 1 air, 2 land. Confirmed from the unit types: over the
/// three sets every `Category=2` group holds only land units (type 4xx), every
/// `Category=1` group only aircraft (3xx), and `Category=0` groups ships and submarines
/// (with two GWX groups also holding an aircraft type). Two GWX random groups use -1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroupCategory {
    /// 0: ships and submarines.
    Sea,
    /// 1: aircraft.
    Air,
    /// 2: land units.
    Land,
    /// Any other value (-1 in two GWX random groups).
    Other(i64),
}

impl GroupCategory {
    /// From the file's `Category` value.
    pub fn from_code(code: i64) -> Self {
        match code {
            0 => GroupCategory::Sea,
            1 => GroupCategory::Air,
            2 => GroupCategory::Land,
            other => GroupCategory::Other(other),
        }
    }
}

/// Broad kind of a unit from its `Type` code (`notes/formats/mis/README.md`, unit-type codes,
/// grouped by the roster category folder of the class files).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    /// 0..199: surface ships (warships 0..16, merchants and environment 100..105).
    Ship,
    /// 200..299: submarines.
    Submarine,
    /// 300..305: aircraft.
    Aircraft,
    /// 306 and 400..499: land units.
    Land,
    /// 500..599: minefields and nets.
    Ordnance,
    /// Anything else.
    Other,
}

impl UnitKind {
    /// Kind of a `Type` code.
    pub fn from_type(code: i64) -> Self {
        match code {
            0..=199 => UnitKind::Ship,
            200..=299 => UnitKind::Submarine,
            300..=305 => UnitKind::Aircraft,
            306 | 400..=499 => UnitKind::Land,
            500..=599 => UnitKind::Ordnance,
            _ => UnitKind::Other,
        }
    }
}

/// Default entry: `19380101` 00:00 (the layers' default `GameEntryDate`).
pub const DEFAULT_ENTRY: CampaignTime = CampaignTime(0);

/// Active window `[entry, exit)` from the `GameEntry*` / `GameExit*` keys; a missing or
/// malformed entry opens the window at [`DEFAULT_ENTRY`], a missing or malformed exit
/// leaves it open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// First minute the unit or group exists.
    pub entry: CampaignTime,
    /// First minute it no longer exists: the minute after its exit date and time.
    pub exit: CampaignTime,
}

impl Window {
    /// Whether `t` lies in the window.
    pub fn contains(&self, t: CampaignTime) -> bool {
        self.entry <= t && t < self.exit
    }

    fn from_section(s: &Section) -> Self {
        let code = |k: &str| s.int_or(k, -1);
        Window {
            entry: CampaignTime::from_codes(code("GameEntryDate"), code("GameEntryTime").max(0))
                .unwrap_or(DEFAULT_ENTRY),
            // It stays while the clock reads up to its exit date and time, inclusive, and goes
            // from the next minute on (twoteam/behaviour_spec_two_team.md 9.4 (A)); no time
            // reads midnight, so it is gone from 00:01 of its exit date.
            exit: CampaignTime::from_codes(code("GameExitDate"), code("GameExitTime").max(0))
                .map(|t| t.plus_minutes(1.0))
                .unwrap_or(CampaignTime(i64::MAX)),
        }
    }
}

/// One `[RndGroup N.RndUnit M]`: a unit template of a random group.
#[derive(Debug, Clone, PartialEq)]
pub struct RandomUnit {
    /// `Type` code.
    pub type_code: i64,
    /// `Origin`: the country folder of the roster.
    pub origin: String,
    /// `Side` as written (0 neutral, 1 Allied, 2 Axis). Not reliable in the mod sets
    /// (OAE writes 0 for 3043 of 3520 British random units), so spawns use the country's
    /// side from `Roster/DefSide.cfg` at the date when there is one.
    pub side: i64,
    /// `CargoExt` (-1 = none).
    pub cargo_ext: i64,
    /// `CargoInt` (-1 = none).
    pub cargo_int: i64,
    /// `CfgDate` (`YYYYMMDD`).
    pub cfg_date: i64,
    /// `No`: how many copies (1..12).
    pub count: u32,
    /// `Escort`: screens the others (only on warship types 0..16, plus one merchant entry
    /// in OAE and GWX).
    pub escort: bool,
    /// `SpawnProbability`: percent chance per copy.
    pub spawn_probability: i64,
    /// `CrewRating` 0..4.
    pub crew_rating: i64,
    /// `Class`, when the template names one (stock 686 of 3383 units); otherwise the class
    /// is chosen at spawn from the roster by `Type`, `Origin` and date.
    pub class: Option<String>,
    /// `Loadout` (mod sets only).
    pub loadout: Option<String>,
}

/// One `[RndGroup N]`: a random group template with its units and route.
#[derive(Debug, Clone, PartialEq)]
pub struct RandomGroup {
    /// Section number `N` (1-based).
    pub index: u32,
    /// `GroupName`.
    pub name: String,
    /// `Category`.
    pub category: GroupCategory,
    /// `CommandEntry`: index of the leading entry in `units` (0-based; always in range).
    pub command_entry: usize,
    /// Start position, map metres east (`Long`).
    pub long: f64,
    /// Start position, map metres north (`Lat`).
    pub lat: f64,
    /// Height in metres (aircraft altitude; 0 for ships).
    pub height: f64,
    /// `DelayMin` (always 60): read but without effect on a random group; the spawn rolls
    /// count from the group's own entry date and time (twoteam/behaviour_spec_two_team.md
    /// 9.1 (A?)).
    pub delay_min: i64,
    /// `DelayMinInterv`: minutes between spawn attempts (Likely; e.g. the 1939 homeward
    /// Halifax convoy template spawns every 5.46 days, the historical mean interval).
    pub interval_min: i64,
    /// `SpawnProbability`: percent chance that an attempt spawns an instance.
    pub spawn_probability: i64,
    /// `RandStartRadius` (km, Likely, as waypoint radii).
    pub start_radius: f64,
    /// `ReportPosMin` (-1 = never).
    pub report_pos_min: i64,
    /// `ReportPosProbability` percent.
    pub report_pos_probability: i64,
    /// `Heading`: initial course (points at the first waypoint).
    pub heading_deg: f64,
    /// `Speed`: knots until the first waypoint.
    pub speed_kn: f64,
    /// `ColumnsNo`: formation columns (1..9).
    pub columns: u32,
    /// `Spacing`: metres between ships (Likely).
    pub spacing_m: f64,
    /// `DeleteOnLastWaypoint`.
    pub delete_on_last_waypoint: bool,
    /// Active window: spawn attempts happen inside it.
    pub window: Window,
    /// Unit templates in order.
    pub units: Vec<RandomUnit>,
    /// Route in order.
    pub waypoints: Vec<MisWaypoint>,
}

/// The extra keys of a scripted or land unit that the mission parser does not keep.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitExtras {
    /// Active window (`GameEntry*`/`GameExit*` with times).
    pub window: Window,
    /// `DockedShip`.
    pub docked: bool,
    /// `RandStartRadius` (km, Likely).
    pub start_radius: f64,
    /// `CargoExt`.
    pub cargo_ext: i64,
    /// `CargoInt`.
    pub cargo_int: i64,
    /// `CfgDate`.
    pub cfg_date: i64,
    /// `ReportPosMin`.
    pub report_pos_min: i64,
    /// `ReportPosProbability`.
    pub report_pos_probability: i64,
    /// `Loadout`.
    pub loadout: Option<String>,
}

/// A scripted unit: the mission parser's unit plus [`UnitExtras`].
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptedUnit {
    /// As parsed by the mission parser (positions in map metres, speeds in knots).
    pub unit: MisUnit,
    /// Keys the parser does not keep.
    pub extras: UnitExtras,
}

/// A scripted group (`[Group N]`) or a stand-alone `[Unit N]` (as a group of one) of the
/// scripted or land layer.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptedGroup {
    /// Layer.
    pub layer: Layer,
    /// `GroupName`, or the unit name for a stand-alone unit.
    pub name: String,
    /// `Category` (stand-alone units: from the unit's type).
    pub category: GroupCategory,
    /// True for a stand-alone `[Unit N]`.
    pub standalone: bool,
    /// Index of the command unit in `units`.
    pub command: usize,
    /// Units in order.
    pub units: Vec<ScriptedUnit>,
}

impl ScriptedGroup {
    /// The command unit.
    pub fn leader(&self) -> &ScriptedUnit {
        &self.units[self.command]
    }
}

/// An `[OrdnanceUnit N]`: a minefield or anti-submarine net.
#[derive(Debug, Clone, PartialEq)]
pub struct OrdnanceField {
    /// `Name`.
    pub name: String,
    /// `Class` (`Minefield` or `AntiSubNet`).
    pub class: String,
    /// `Type` (500 minefield, 501 net).
    pub type_code: i64,
    /// `Origin`.
    pub origin: String,
    /// `Side`.
    pub side: i64,
    /// Active window.
    pub window: Window,
    /// Entity position (the net's start; irrelevant for minefields), map metres.
    pub long: f64,
    /// Map metres north.
    pub lat: f64,
    /// `Height` (metres, ≤ 0): where a net's top hangs (`opensh_sim::hazards`).
    pub height: f64,
    /// `Density` (mines per area, Likely; 0 for nets).
    pub density: f64,
    /// `HeightIntervalMin` (metres, negative = depth).
    pub depth_min: f64,
    /// `HeightIntervalMax`.
    pub depth_max: f64,
    /// Geometry (`Radius` = field width at that point).
    pub waypoints: Vec<MisWaypoint>,
}

/// What a layer file parse kept and dropped.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerReport {
    /// Section kinds seen but not used, with counts.
    pub ignored: BTreeMap<String, usize>,
    /// Units dropped by the mission parser (no class or position).
    pub dropped_units: usize,
    /// Random groups dropped (no units or no waypoints).
    pub dropped_groups: usize,
}

/// A parsed layer file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerFile {
    /// Scripted groups and stand-alone units.
    pub groups: Vec<ScriptedGroup>,
    /// Random group templates.
    pub random: Vec<RandomGroup>,
    /// Minefields and nets.
    pub ordnance: Vec<OrdnanceField>,
    /// Parse report.
    pub report: LayerReport,
}

fn opt_text(s: &Section, key: &str) -> Option<String> {
    s.get(key).filter(|v| !v.is_empty()).map(str::to_string)
}

fn waypoint(s: &Section) -> MisWaypoint {
    let loop_to = s.int_or("Loop", -1);
    MisWaypoint {
        // No `Speed` key: NaN, the unit keeps its speed; 0 stops it there (twoteam/
        // behaviour_spec_two_team.md 9.4 (A): in campaign layers too).
        speed_kn: s.float_or("Speed", f64::NAN),
        radius: s.float_or("Radius", 0.0),
        loop_to: (loop_to >= 0).then_some(loop_to),
        loop_probability: s.int_or("LoopProbability", 100),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
    }
}

/// A section path such as `RndGroup 1.Waypoint 3`, split into `(kind, index)` parts.
fn split_path(name: &str) -> Option<Vec<(&str, u32)>> {
    name.split('.')
        .map(|part| {
            let (kind, index) = part.trim().rsplit_once(' ')?;
            Some((kind.trim(), index.trim().parse().ok()?))
        })
        .collect()
}

fn extras(s: &Section) -> UnitExtras {
    UnitExtras {
        window: Window::from_section(s),
        docked: s.get_bool("DockedShip").unwrap_or(false),
        start_radius: s.float_or("RandStartRadius", 0.0).max(0.0),
        cargo_ext: s.int_or("CargoExt", -1),
        cargo_int: s.int_or("CargoInt", -1),
        cfg_date: s.int_or("CfgDate", 0),
        report_pos_min: s.int_or("ReportPosMin", -1),
        report_pos_probability: s.int_or("ReportPosProbability", 100),
        loadout: opt_text(s, "Loadout"),
    }
}

/// Sections per parse chunk (see [`split_chunks`]).
const CHUNK_SECTIONS: usize = 400;

/// Splits a layer file into pieces of about [`CHUNK_SECTIONS`] sections, cut only before
/// a top-level section (a name without `.`, such as `[Group 7]` or `[RndGroup 12]`), so
/// every group stays whole in one piece. The INI reader's section lookup is linear per
/// new section, which makes one parse of a 60 000-section layer take seconds; pieces keep
/// it linear overall.
fn split_chunks(bytes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut sections = 0;
    let mut line_start = 0;
    while line_start < bytes.len() {
        let line_end = bytes[line_start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |p| line_start + p + 1);
        let line = &bytes[line_start..line_end];
        if line.first() == Some(&b'[') {
            let name_end = line.iter().position(|&b| b == b']').unwrap_or(line.len());
            let top_level = !line[..name_end].contains(&b'.');
            if top_level && sections >= CHUNK_SECTIONS {
                out.push(&bytes[start..line_start]);
                start = line_start;
                sections = 0;
            }
            sections += 1;
        }
        line_start = line_end;
    }
    out.push(&bytes[start..]);
    out
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// A scripted unit with the extras of its section.
fn scripted_unit(by_name: &HashMap<&str, &Section>, u: &MisUnit) -> ScriptedUnit {
    let extras = by_name.get(u.section.as_str()).map_or_else(
        || UnitExtras {
            window: Window {
                entry: DEFAULT_ENTRY,
                exit: CampaignTime(i64::MAX),
            },
            docked: false,
            start_radius: 0.0,
            cargo_ext: -1,
            cargo_int: -1,
            cfg_date: 0,
            report_pos_min: -1,
            report_pos_probability: 100,
            loadout: None,
        },
        |s| extras(s),
    );
    ScriptedUnit {
        unit: u.clone(),
        extras,
    }
}

/// Splits the file in chunks and parses each: the sections of all of them and the scripted
/// groups and units the mission parser finds.
fn parse_chunks(bytes: &[u8]) -> Result<(Vec<Section>, mis::MisFile), mis::MisError> {
    let mut sections: Vec<Section> = Vec::new();
    let mut mission = mis::MisFile::default();
    for (i, chunk) in split_chunks(bytes).into_iter().enumerate() {
        let ini = Ini::parse(chunk, Comments::LineOnly);
        if i == 0 && ini.section("Mission").is_none() {
            return Err(mis::MisError::NoMissionSection);
        }
        // The mission parser only where there are scripted groups or units.
        if contains(chunk, b"\n[Group ") || contains(chunk, b"\n[Unit ") {
            let piece = if i == 0 {
                mis::parse(chunk)?
            } else {
                let mut with_header = b"[Mission]\r\n".to_vec();
                with_header.extend_from_slice(chunk);
                mis::parse(&with_header)?
            };
            mission.groups.extend(piece.groups);
            mission.units.extend(piece.units);
            mission.dropped_units.extend(piece.dropped_units);
            for (k, n) in piece.ignored {
                *mission.ignored.entry(k).or_default() += n;
            }
        }
        sections.extend(ini.sections);
    }
    Ok((sections, mission))
}

/// The scripted groups of the mission and its standalone units, tagged with the layer.
fn scripted_groups(
    mission: &mis::MisFile,
    by_name: &HashMap<&str, &Section>,
    layer: Layer,
    out: &mut LayerFile,
) {
    for g in &mission.groups {
        let group_section = g
            .units
            .first()
            .and_then(|u| u.section.split_once('.'))
            .and_then(|(head, _)| by_name.get(head));
        let category = group_section.map_or(GroupCategory::Sea, |s| {
            GroupCategory::from_code(s.int_or("Category", 0))
        });
        out.groups.push(ScriptedGroup {
            layer,
            name: g.name.clone(),
            category,
            standalone: false,
            command: g.command_index(),
            units: g.units.iter().map(|u| scripted_unit(by_name, u)).collect(),
        });
    }
    for u in &mission.units {
        let category = match UnitKind::from_type(u.type_code) {
            UnitKind::Aircraft => GroupCategory::Air,
            UnitKind::Land => GroupCategory::Land,
            _ => GroupCategory::Sea,
        };
        out.groups.push(ScriptedGroup {
            layer,
            name: u.name.clone(),
            category,
            standalone: true,
            command: 0,
            units: vec![scripted_unit(by_name, u)],
        });
    }
}

/// Random groups and ordnance, which the mission parser only counts.
fn random_and_ordnance(sections: &[Section], out: &mut LayerFile) {
    let mut random: BTreeMap<u32, RandomGroup> = BTreeMap::new();
    let mut rnd_units: BTreeMap<(u32, u32), RandomUnit> = BTreeMap::new();
    let mut rnd_wps: BTreeMap<(u32, u32), MisWaypoint> = BTreeMap::new();
    let mut ordnance: BTreeMap<u32, OrdnanceField> = BTreeMap::new();
    let mut ord_wps: BTreeMap<(u32, u32), MisWaypoint> = BTreeMap::new();
    for section in sections {
        let Some(path) = split_path(&section.name) else {
            continue;
        };
        match path.as_slice() {
            [("RndGroup", g)] => {
                random.insert(*g, random_group(*g, section));
            }
            [("RndGroup", g), ("RndUnit", u)] => {
                rnd_units.insert((*g, *u), random_unit(section));
            }
            [("RndGroup", g), ("Waypoint", k)] => {
                rnd_wps.insert((*g, *k), waypoint(section));
            }
            [("OrdnanceUnit", n)] => {
                ordnance.insert(*n, ordnance_field(section));
            }
            [("OrdnanceUnit", n), ("Waypoint", k)] => {
                ord_wps.insert((*n, *k), waypoint(section));
            }
            _ => {}
        }
    }
    for ((g, _), u) in rnd_units {
        if let Some(group) = random.get_mut(&g) {
            group.units.push(u);
        }
    }
    for ((g, _), w) in rnd_wps {
        if let Some(group) = random.get_mut(&g)
            && w.long.is_finite()
            && w.lat.is_finite()
        {
            group.waypoints.push(w);
        }
    }
    for ((n, _), w) in ord_wps {
        if let Some(field) = ordnance.get_mut(&n) {
            field.waypoints.push(w);
        }
    }
    for (_, mut group) in random {
        if group.units.is_empty() || !group.long.is_finite() || !group.lat.is_finite() {
            out.report.dropped_groups += 1;
            continue;
        }
        group.command_entry = group.command_entry.min(group.units.len() - 1);
        out.random.push(group);
    }
    out.ordnance = ordnance.into_values().collect();
}

/// Parses a layer file of any of the three kinds (the kinds of section a file holds
/// decide what is filled; `layer` tags the scripted groups).
pub fn parse_layer(bytes: &[u8], layer: Layer) -> Result<LayerFile, mis::MisError> {
    let (sections, mission) = parse_chunks(bytes)?;
    let by_name: HashMap<&str, &Section> = sections.iter().map(|s| (s.name.as_str(), s)).collect();
    let mut out = LayerFile {
        report: LayerReport {
            dropped_units: mission.dropped_units.len(),
            ..LayerReport::default()
        },
        ..LayerFile::default()
    };

    scripted_groups(&mission, &by_name, layer, &mut out);

    random_and_ordnance(&sections, &mut out);
    out.report.ignored = mission
        .ignored
        .into_iter()
        .filter(|(k, _)| k != "RndGroup" && k != "OrdnanceUnit")
        .collect();
    Ok(out)
}

fn random_group(index: u32, s: &Section) -> RandomGroup {
    RandomGroup {
        index,
        name: s.text("GroupName"),
        category: GroupCategory::from_code(s.int_or("Category", 0)),
        command_entry: usize::try_from(s.int_or("CommandEntry", 0)).unwrap_or(0),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
        delay_min: s.int_or("DelayMin", 60).max(0),
        interval_min: s.int_or("DelayMinInterv", 0),
        spawn_probability: s.int_or("SpawnProbability", 100),
        start_radius: s.float_or("RandStartRadius", 0.0).max(0.0),
        report_pos_min: s.int_or("ReportPosMin", -1),
        report_pos_probability: s.int_or("ReportPosProbability", 100),
        heading_deg: s.float_or("Heading", 0.0),
        speed_kn: s.float_or("Speed", 0.0),
        columns: u32::try_from(s.int_or("ColumnsNo", 1)).unwrap_or(1).max(1),
        spacing_m: s.float_or("Spacing", 500.0).max(0.0),
        delete_on_last_waypoint: s.get_bool("DeleteOnLastWaypoint").unwrap_or(true),
        window: Window::from_section(s),
        units: Vec::new(),
        waypoints: Vec::new(),
    }
}

fn random_unit(s: &Section) -> RandomUnit {
    RandomUnit {
        type_code: s.int_or("Type", -1),
        origin: s.text("Origin"),
        side: s.int_or("Side", 0),
        cargo_ext: s.int_or("CargoExt", -1),
        cargo_int: s.int_or("CargoInt", -1),
        cfg_date: s.int_or("CfgDate", 0),
        count: u32::try_from(s.int_or("No", 1)).unwrap_or(0),
        escort: s.get_bool("Escort").unwrap_or(false),
        spawn_probability: s.int_or("SpawnProbability", 100),
        crew_rating: s.int_or("CrewRating", mis::DEFAULT_CREW_RATING),
        class: opt_text(s, "Class"),
        loadout: opt_text(s, "Loadout"),
    }
}

fn ordnance_field(s: &Section) -> OrdnanceField {
    OrdnanceField {
        name: s.text("Name"),
        class: s.text("Class"),
        type_code: s.int_or("Type", -1),
        origin: s.text("Origin"),
        side: s.int_or("Side", 0),
        window: Window::from_section(s),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
        density: s.float_or("Density", 0.0),
        depth_min: s.float_or("HeightIntervalMin", 0.0),
        depth_max: s.float_or("HeightIntervalMax", 0.0),
        waypoints: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small layer file in the format's syntax (authored here, not copied).
    pub(crate) const RND: &str = "\r\n[Mission]\r\nTitle=\r\nMissionType=0\r\nMissionDataType=1\r\n\
Year=1939\r\nMonth=1\r\nDay=1\r\nHour=12\r\nMinute=0\r\n\r\n\
[RndGroup 1]\r\nGroupName=TestConvoy\r\nCategory=0\r\nCommandEntry=0\r\nLong=0.000000\r\n\
Lat=6000000.000000\r\nHeight=0.000000\r\nDelayMin=60\r\nDelayMinInterv=1440\r\n\
SpawnProbability=100\r\nRandStartRadius=0.000000\r\nReportPosMin=-1\r\n\
ReportPosProbability=100\r\nHeading=90.000000\r\nSpeed=10.000000\r\nColumnsNo=2\r\n\
Spacing=600\r\nDeleteOnLastWaypoint=true\r\nCurrentInstanceID=0\r\nGameEntryDate=19410101\r\n\
GameEntryTime=0\r\nGameExitDate=19410201\r\nGameExitTime=0\r\nNextWP=0\r\n\r\n\
[RndGroup 1.RndUnit 1]\r\nType=102\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=0\r\n\
CfgDate=19380101\r\nNo=4\r\nEscort=false\r\nSpawnProbability=100\r\nCrewRating=2\r\n\
Class=TestFreighter\r\n\r\n\
[RndGroup 1.RndUnit 2]\r\nType=4\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
CfgDate=19380101\r\nNo=2\r\nEscort=true\r\nSpawnProbability=100\r\nCrewRating=3\r\n\r\n\
[RndGroup 1.Waypoint 1]\r\nSpeed=10.000000\r\nRadius=0.000000\r\nLoop=-1\r\n\
LoopProbability=100\r\nLong=600000.000000\r\nLat=6000000.000000\r\nHeight=0.000000\r\n\r\n\
[RndGroup 1.Waypoint 2]\r\nSpeed=10.000000\r\nRadius=0.000000\r\nLoop=-1\r\n\
LoopProbability=100\r\nLong=1200000.000000\r\nLat=6000000.000000\r\nHeight=0.000000\r\n\r\n\
[EditorParams]\r\nInitLongOff=0\r\nInitLatOff=0\r\nZoomIndex=0\r\n";

    #[test]
    fn parses_random_group() {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        assert_eq!(file.random.len(), 1);
        let g = &file.random[0];
        assert_eq!(g.name, "TestConvoy");
        assert_eq!(g.interval_min, 1440);
        assert_eq!(g.columns, 2);
        assert_eq!(g.units.len(), 2);
        assert_eq!(g.units[0].class.as_deref(), Some("TestFreighter"));
        assert_eq!(g.units[1].class, None);
        assert!(g.units[1].escort);
        assert_eq!(g.waypoints.len(), 2);
        assert_eq!(
            g.window.entry,
            CampaignTime::from_codes(19410101, 0).unwrap()
        );
        assert!(file.groups.is_empty());
    }

    #[test]
    fn chunks_keep_groups_whole() {
        let mut text = String::from("\r\n[Mission]\r\nTitle=\r\n\r\n");
        for g in 1..=300 {
            text.push_str(&format!(
                "[Group {g}]\r\nGroupName=G{g}\r\nCommandUnitName=U{g}\r\nCategory=0\r\n\r\n\
[Group {g}.Unit 1]\r\nName=U{g}\r\nClass=C\r\nType=4\r\nLong=1\r\nLat=2\r\n\r\n\
[Group {g}.Unit 1.Waypoint 1]\r\nSpeed=5\r\nLong=3\r\nLat=4\r\n\r\n\
[RndGroup {g}]\r\nGroupName=R{g}\r\nLong=1\r\nLat=2\r\n\r\n\
[RndGroup {g}.RndUnit 1]\r\nType=102\r\nOrigin=British\r\nNo=1\r\n\r\n\
[RndGroup {g}.Waypoint 1]\r\nSpeed=5\r\nLong=3\r\nLat=4\r\n\r\n"
            ));
        }
        assert!(split_chunks(text.as_bytes()).len() > 3);
        let file = parse_layer(text.as_bytes(), Layer::Scripted).unwrap();
        assert_eq!(file.groups.len(), 300);
        assert!(
            file.groups
                .iter()
                .all(|g| g.units[0].unit.waypoints.len() == 1)
        );
        assert_eq!(file.random.len(), 300);
        assert!(
            file.random
                .iter()
                .all(|g| g.waypoints.len() == 1 && g.units.len() == 1)
        );
        assert_eq!(file.groups[299].name, "G300");
    }

    #[test]
    fn parses_scripted_extras() {
        let text = "\r\n[Mission]\r\nTitle=\r\nMissionDataType=1\r\n\r\n\
[Group 1]\r\nGroupName=Patrol\r\nCommandUnitName=A#1\r\nCategory=0\r\n\r\n\
[Group 1.Unit 1]\r\nName=A#1\r\nClass=DDTest\r\nType=4\r\nOrigin=British\r\nSide=1\r\n\
DockedShip=false\r\nGameEntryDate=19400101\r\nGameEntryTime=230\r\nGameExitDate=19400301\r\n\
GameExitTime=0\r\nLong=100.0\r\nLat=200.0\r\nHeading=0\r\nSpeed=12\r\n\r\n\
[Unit 1]\r\nName=Moored#1\r\nClass=Freighter\r\nType=102\r\nOrigin=British\r\nSide=1\r\n\
DockedShip=true\r\nLong=5.0\r\nLat=6.0\r\n\r\n\
[OrdnanceUnit 1]\r\nName=Field\r\nClass=Minefield\r\nType=500\r\nDensity=20\r\n\
HeightIntervalMin=-30\r\nHeightIntervalMax=-5\r\nLong=0\r\nLat=0\r\n\r\n\
[OrdnanceUnit 1.Waypoint 1]\r\nSpeed=0\r\nRadius=100\r\nLong=1\r\nLat=2\r\n";
        let file = parse_layer(text.as_bytes(), Layer::Scripted).unwrap();
        assert_eq!(file.groups.len(), 2);
        let g = &file.groups[0];
        assert_eq!(g.category, GroupCategory::Sea);
        assert!(!g.standalone);
        assert_eq!(
            g.leader().extras.window.entry,
            CampaignTime::from_codes(19400101, 230).unwrap()
        );
        assert!(file.groups[1].standalone);
        assert!(file.groups[1].units[0].extras.docked);
        assert_eq!(file.ordnance.len(), 1);
        assert_eq!(file.ordnance[0].waypoints.len(), 1);
        assert_eq!(file.ordnance[0].depth_min, -30.0);
    }
}
