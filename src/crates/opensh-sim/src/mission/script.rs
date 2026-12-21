//! The mission script: objectives, triggers and events of a `.mis` file evaluated while the
//! mission runs (design: `documentation/simulation/mission-script.md`; layouts and
//! evidence: `notes/formats/mis/README.md`).
//!
//! [`MissionScript::new`] resolves the file's names (zones, objectives, triggers, units,
//! groups) once at load; [`update`] runs once per tick after the crew and before attention
//! (`step.rs`). Each tick it:
//!
//! 1. notes the player's hits of the tick (torpedoes, shells, aircraft shot down, rams)
//!    and every ship, boat or aircraft that died since the last tick ([`KillRecord`]);
//!    with several player boats (multiplayer) the hits of any of them, each
//!    kill credited to one boat ([`MissionScript::killer`]);
//! 2. wakes dormant units whose start delay ran out, and takes out the units whose route
//!    ended that leave at its end (`DeleteOnLastWaypoint`);
//! 3. completes objectives whose own goal is met (class destroyed, zone reached, tonnage);
//!    an objective once complete or failed never changes again (`settle::settle`);
//! 4. fires triggers (latched: once fired, they stay fired) and runs every event whose
//!    triggers have all fired (once each, in file order), repeating 3-4 until nothing
//!    changes, so an objective completed by an event can fire the triggers that wait for
//!    it in the same tick;
//! 5. delivers messages (a message to be repeated until received waits until the boat can
//!    listen: surfaced or at periscope depth; every message waiting is delivered on the
//!    first tick she can, all together);
//! 6. settles the mission's status (boat lost, failed, accomplished).
//!
//! The player boats are the units flagged `player` at the first tick: the first is the
//! player's boat of single play; with several (multiplayer seats) a zone is reached when
//! any boat is in it, a repeated message waits until any boat can listen, and the boat is
//! lost when every one is.
//!
//! Everything iterates in file or id order; no randomness: the script is deterministic.
//! Outputs are [`SimEventKind`] mission events and the script's own state, read by
//! [`super::debrief::Debriefing`].

mod run;
mod save;
mod scan;
mod settle;

use scan::*;

pub use run::*;
pub use settle::*;

use std::collections::BTreeMap;

use glam::DVec3;
use opensh_core::coords::WorldPos;

use super::mis::{EventAction, MisFile, ObjectiveKind, TonnageType, TriggerKind};
use super::mission_frame_position;
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, ShipCategory, Side, SimState, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};

/// `Event` objective command bit: show the objective.
pub const CMD_SHOW: i64 = 1;
/// `Event` objective command bit: fail the objective (*Likely*: the manual's second box;
/// never in the data).
pub const CMD_FAIL: i64 = 2;
/// `Event` objective command bit: complete the objective.
pub const CMD_COMPLETE: i64 = 4;
/// `Event` instance command bit: spawn the unit or group.
pub const CMD_SPAWN: i64 = 1;
/// `Event` instance command bit: delete the unit or group (*Likely*; never in the data).
pub const CMD_DELETE: i64 = 2;
/// `Trigger` `ObjState` of a completed objective (*reference*; every value in the data but
/// one is 0, and the events waiting on it congratulate the player).
pub const OBJ_STATE_COMPLETE: i64 = 0;
/// `Trigger` `ObjState` of a failed objective (*reference*; never in the data).
pub const OBJ_STATE_FAILED: i64 = 1;
/// `Trigger` `ObjState` left unset (*Likely*: the only -1 in the data, one GWX multiplayer
/// mission, sits on a trigger whose objective name is the mission's title, not an
/// objective: an editor default never filled in). Such a trigger never fires.
pub const OBJ_STATE_UNSET: i64 = -1;

/// A map zone's centre (mission frame, sea level), radius in metres and optional height
/// band (`MinHeight`, `MaxHeight`), as [`MissionScript::zone`] gives it.
pub type ZoneShape = (DVec3, f64, Option<(f64, f64)>);

/// How much an objective matters (`ObjType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Importance {
    /// 0: must be completed for the mission to be accomplished.
    Primary,
    /// 1: optional.
    Secondary,
    /// 2: a hidden primary: counts nothing until an event shows it, then a primary
    /// (*reference*).
    Hidden,
    /// 3: a hidden secondary (bonus): optional; an event shows it as a secondary
    /// (*reference*), and completing it shows it too (*Likely*: the data's type-3 objectives
    /// are completed by "show and complete" events).
    Bonus,
    /// Any other value (treated as secondary).
    Other(i64),
}

impl Importance {
    /// From the file's `ObjType`.
    pub fn from_code(code: i64) -> Self {
        match code {
            0 => Importance::Primary,
            1 => Importance::Secondary,
            2 => Importance::Hidden,
            3 => Importance::Bonus,
            other => Importance::Other(other),
        }
    }

    /// Shown from the start.
    pub fn shown_at_start(self) -> bool {
        !matches!(self, Importance::Hidden | Importance::Bonus)
    }
}

/// State of an objective (menu strings 579..581: Incomplete, Complete, Failed).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum ObjectiveStatus {
    /// Not done yet.
    #[default]
    Incomplete,
    /// Done.
    Complete,
    /// Failed.
    Failed,
}

/// The mission's state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum MissionStatus {
    /// Running, primary objectives open.
    #[default]
    InProgress,
    /// Every primary objective is complete (the player may play on).
    Accomplished,
    /// A primary objective failed.
    Failed,
    /// The player's boat was lost.
    BoatLost,
}

/// Why the mission ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum EndReason {
    /// The player's boat was lost.
    BoatLost,
    /// The player left the mission (from the menu or the debriefing).
    Quit,
}

/// One objective while the mission runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Objective {
    /// The text (`ObjName`, in the mission file's language).
    pub name: String,
    /// The goal.
    pub kind: ObjectiveKind,
    /// How much it matters.
    pub importance: Importance,
    /// `RenownAwarded` on completion.
    pub renown: f64,
    /// Its state.
    pub status: ObjectiveStatus,
    /// Shown to the player.
    pub shown: bool,
    /// When it was completed or failed.
    pub settled_at: Option<Tick>,
}

impl Objective {
    /// Counts for the mission's status and is listed as a primary: type 0, or a hidden
    /// type-2 objective once an event has shown it (twoteam/behaviour_spec_two_team.md 9.2a
    /// (A)); hidden, it counts nothing.
    pub fn counts_as_primary(&self) -> bool {
        match self.importance {
            Importance::Primary => true,
            Importance::Hidden => self.shown,
            _ => false,
        }
    }
}

/// A ship, boat or aircraft that died during the mission.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct KillRecord {
    /// The unit.
    pub unit: UnitId,
    /// Its name.
    pub name: String,
    /// Its class name.
    pub class: String,
    /// What it was.
    pub kind: UnitKind,
    /// Merchant, warship, submarine or other.
    pub category: ShipCategory,
    /// Its side.
    pub side: Side,
    /// Tons (ships and boats; 0 for aircraft): the class cfg `Displacement`, else the
    /// hull mass.
    pub tonnage: f64,
    /// When.
    pub tick: Tick,
    /// Credited to the player: the player's torpedo, shell or ram hit it, or the player
    /// shot it down (*ours*: the sim has no other attribution).
    pub by_player: bool,
}

/// A message delivered to the player.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MissionMessage {
    /// When it was received.
    pub tick: Tick,
    /// The text (`|` = line break).
    pub text: String,
    /// `Critical`.
    pub critical: bool,
}

/// Crew health counts (Mission Summary: "23 healthy, 0 wounded, 0 dead").
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(default)]
pub struct CrewCount {
    /// Healthy men.
    pub healthy: u32,
    /// Wounded men.
    pub wounded: u32,
    /// Dead men.
    pub dead: u32,
}

impl CrewCount {
    /// The counts of `unit`'s crew (zero without a crew).
    pub fn of(state: &SimState, unit: Option<UnitId>) -> CrewCount {
        let mut c = CrewCount::default();
        if let Some(crew) = unit.and_then(|u| state.crew.get(u)) {
            for m in &crew.members {
                match m.health {
                    crate::crew::Health::Healthy => c.healthy += 1,
                    crate::crew::Health::Wounded => c.wounded += 1,
                    crate::crew::Health::Dead => c.dead += 1,
                }
            }
        }
        c
    }
}

/// A trigger's condition with its names resolved.
#[derive(Debug, Clone, PartialEq)]
enum Condition {
    /// Inside a zone (index into `zones`).
    Zone(usize),
    /// Minutes since the script's first tick, in ticks: the clock's time of day plays no
    /// part, so a time past midnight fires on its tick like any other.
    Time(u64),
    /// An objective (index) in a state (`ObjState`).
    Objective(usize, i64),
    /// Any of these units destroyed.
    Unit(Vec<UnitId>),
    /// `count` units of a class (lower case) destroyed.
    Class(String, u32),
    /// The player sank this tonnage.
    Tonnage(f64, TonnageType),
    /// Cannot fire (unknown kind or a name that resolves to nothing).
    Never,
}

#[derive(Debug, Clone, PartialEq)]
struct Trigger {
    name: String,
    condition: Condition,
    fired: Option<Tick>,
}

/// An event's action with its names resolved.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    Message {
        text: String,
        repeated: bool,
        critical: bool,
    },
    Objective(Option<usize>, i64),
    Instance(Vec<UnitId>, i64),
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
struct Event {
    name: String,
    /// Trigger indices; `None` for a name that is not a trigger (the event never runs).
    triggers: Vec<Option<usize>>,
    action: Action,
    done: bool,
}

/// A map zone in the mission frame.
#[derive(Debug, Clone, PartialEq)]
struct Zone {
    name: String,
    centre: DVec3,
    radius: f64,
    heights: Option<(f64, f64)>,
}

/// Units waiting to enter the mission (`DelayMin`, or an instance event).
#[derive(Debug, Clone, PartialEq)]
pub struct Dormant {
    /// The units (a group's units or one unit).
    pub units: Vec<UnitId>,
    /// When they wake by themselves (`DelayMin` after the start).
    pub at: Tick,
    /// Woken.
    pub woken: bool,
    /// The group's formation, made when it enters (`convoy::form`: members, command
    /// unit, date `YYYYMMDD`).
    pub convoy: Option<(Vec<UnitId>, UnitId, u32)>,
}

/// A unit that leaves the mission when its route ends (`DeleteOnLastWaypoint`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeaveAtEnd {
    /// The unit.
    pub unit: UnitId,
    /// The last waypoint of its mission route (mission frame): a helmsman that finished
    /// another route (a merchant running from the boat) does not take it out.
    pub last: DVec3,
}

/// Units that leave the mission when their exit date and time come during play
/// (`GameExitDate`, `GameExitTime`): a group on its command unit's, whatever it is doing,
/// stopped or not (twoteam/behaviour_spec_two_team.md 9.4 (A)).
#[derive(Debug, Clone, PartialEq)]
pub struct ExitAt {
    /// The units (a group's units or one unit).
    pub units: Vec<UnitId>,
    /// When they leave (the exit time after the mission's start).
    pub at: Tick,
}

/// What the script could not understand, for load reports and the real-data tests.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScriptReport {
    /// Unknown kinds, as `Trigger Type=N`, `Objective Obj=N`, `Event Type=N`, counted.
    pub unknown_kinds: BTreeMap<String, usize>,
    /// Names that resolve to nothing, as `trigger zone 'X'`, `event objective 'Y'`,
    /// `event trigger 'Z'` (an event waiting on a trigger the file does not define never
    /// runs), ...
    pub unresolved: Vec<String>,
    /// Triggers that no event lists (`TrigName`s, file order): they still fire (see
    /// [`MissionScript::fired_triggers`]) but nothing follows (GWX: 13 single missions,
    /// one multiplayer mission; `notes/formats/mis/sections.md`).
    pub unreferenced_triggers: Vec<String>,
}

/// Units known by name: unit `Name`s and group `GroupName`s with the ids they spawned as.
#[derive(Debug, Clone, Default)]
pub struct NameTable {
    /// Unit names (several units may share one).
    pub units: BTreeMap<String, Vec<UnitId>>,
    /// Group names.
    pub groups: BTreeMap<String, Vec<UnitId>>,
}

impl NameTable {
    fn lookup(&self, name: &str) -> Option<&Vec<UnitId>> {
        self.units.get(name).or_else(|| self.groups.get(name))
    }
}

/// The running mission script (in [`SimState::mission`]).
#[derive(Debug, Clone, Default)]
pub struct MissionScript {
    /// Mission title.
    pub title: String,
    /// Objectives in file order.
    pub objectives: Vec<Objective>,
    triggers: Vec<Trigger>,
    events: Vec<Event>,
    zones: Vec<Zone>,
    /// Dormant units and groups.
    pub dormant: Vec<Dormant>,
    /// Units that leave at the end of their route (set by the loader).
    pub leave_at_end: Vec<LeaveAtEnd>,
    /// Units that leave on their exit date and time (set by the loader).
    pub exits: Vec<ExitAt>,
    /// Tons per class id from the class cfg (`None`: the hull mass is used).
    pub class_tonnage: Vec<Option<f64>>,
    /// The class cfg's `RenownAwarded` per class id (missing: 0).
    pub class_renown: Vec<f64>,
    /// Deaths in order.
    pub kills: Vec<KillRecord>,
    /// Messages received, in order.
    pub messages: Vec<MissionMessage>,
    /// Messages waiting for the boat to listen (event index, file order), all delivered on
    /// the first tick she can.
    pending: Vec<usize>,
    /// The mission's state.
    pub status: MissionStatus,
    /// Set when the mission ended, with the tick.
    pub ended: Option<(EndReason, Tick)>,
    /// The player's crew when the mission started (set at the first tick).
    pub crew_start: Option<CrewCount>,
    /// What could not be understood.
    pub report: ScriptReport,
    start: Tick,
    dead: Vec<bool>,
    credit: crate::credit::PlayerCredit,
    player: Option<UnitId>,
    /// The player boats beside `player` (multiplayer seats, in id order; set at the first
    /// tick); empty in single play.
    others: Vec<UnitId>,
    /// Their crews when the mission started (same order as `others`).
    others_crew_start: Vec<CrewCount>,
    /// The boat each kill of [`Self::kills`] is credited to when several boats play
    /// (`credit::PlayerCredit::by`; same order as the kills; empty in single play).
    kill_by: Vec<Option<UnitId>>,
}

impl MissionScript {
    /// The script of `file` for a scenario whose mission frame has `origin`; `names`
    /// gives the ids the units and groups spawned as; `dormant` the units held back.
    pub fn new(file: &MisFile, origin: WorldPos, names: &NameTable, dormant: Vec<Dormant>) -> Self {
        let mut scan = Scan {
            file,
            names,
            report: ScriptReport::default(),
            unresolved: Vec::new(),
        };
        let objectives = scan.objectives();
        let zones = zones(file, origin);
        let triggers = scan.triggers();
        let events = scan.events();
        let Scan {
            mut report,
            unresolved,
            ..
        } = scan;
        report.unresolved = unresolved;
        report.unreferenced_triggers = file
            .triggers
            .iter()
            .filter(|t| !file.events.iter().any(|e| e.triggers.contains(&t.name)))
            .map(|t| t.name.clone())
            .collect();
        MissionScript {
            title: file.header.title.clone(),
            objectives,
            triggers,
            events,
            zones,
            dormant,
            report,
            ..MissionScript::default()
        }
    }

    /// Whether the script can still bring unit `id` back after it is removed: a unit held
    /// back (dormant) whose group has not entered yet, which a spawn event or its delay
    /// wakes even after a delete event took it out. Every other removal is for good
    /// (`SimState::release_unit`).
    pub fn may_return(&self, id: UnitId) -> bool {
        self.dormant
            .iter()
            .any(|d| !d.woken && d.units.contains(&id))
    }

    /// The units whose exit time has come by `tick` ([`ExitAt`]).
    pub fn exited_by(&self, tick: Tick) -> Vec<UnitId> {
        self.exits
            .iter()
            .filter(|e| e.at <= tick)
            .flat_map(|e| e.units.iter().copied())
            .collect()
    }

    /// Ends the mission (the player quits); the status stays as it is. A mission already
    /// ended keeps its first reason.
    pub fn end(&mut self, reason: EndReason, tick: Tick) {
        self.ended.get_or_insert((reason, tick));
    }

    /// Renown of the completed objectives (`RenownAwarded`).
    pub fn renown(&self) -> f64 {
        self.objectives
            .iter()
            .filter(|o| o.status == ObjectiveStatus::Complete)
            .fold(0.0, |sum, o| sum + o.renown)
    }

    /// Tons the player sank of ships of `kind`.
    pub fn tonnage(&self, kind: TonnageType) -> f64 {
        self.kills
            .iter()
            .filter(|k| k.by_player && tonnage_counts(kind, k))
            .fold(0.0, |sum, k| sum + k.tonnage)
    }

    /// The class cfg's `RenownAwarded` of `unit`'s class (0 when unknown).
    pub fn renown_awarded(&self, state: &SimState, unit: UnitId) -> f64 {
        state
            .units
            .get(unit.index())
            .and_then(|u| self.class_renown.get(u.class.0 as usize))
            .copied()
            .unwrap_or(0.0)
    }

    /// The centre (mission frame, sea level), radius in metres and height band (`MinHeight`,
    /// `MaxHeight`) of map zone `name`.
    pub fn zone(&self, name: &str) -> Option<ZoneShape> {
        self.zones
            .iter()
            .find(|z| z.name == name)
            .map(|z| (z.centre, z.radius, z.heights))
    }

    /// Names of the triggers fired so far, with the tick (for logs and tests).
    pub fn fired_triggers(&self) -> Vec<(&str, Tick)> {
        self.triggers
            .iter()
            .filter_map(|t| t.fired.map(|f| (t.name.as_str(), f)))
            .collect()
    }

    /// Names of the events run so far (for logs and tests).
    pub fn events_run(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter(|e| e.done)
            .map(|e| e.name.as_str())
            .collect()
    }

    /// The player boats: the player's boat, then the others of a multiplayer battle in id
    /// order (set at the first tick; none before it).
    pub fn players(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.player.into_iter().chain(self.others.iter().copied())
    }

    /// The player boat kill `i` of [`Self::kills`] is credited to: with several boats the
    /// last to hit it (`credit::PlayerCredit::by`), in single play the player's boat;
    /// `None` when it is not the player's.
    pub fn killer(&self, i: usize) -> Option<UnitId> {
        let k = self.kills.get(i)?;
        if !k.by_player {
            return None;
        }
        self.kill_by.get(i).copied().flatten().or(self.player)
    }

    /// The crew of player boat `boat` when the mission started (`None` before the first
    /// tick or for a unit that is no player boat).
    pub fn crew_start_of(&self, boat: UnitId) -> Option<CrewCount> {
        if Some(boat) == self.player {
            return self.crew_start;
        }
        let i = self.others.iter().position(|&b| b == boat)?;
        self.others_crew_start.get(i).copied()
    }

    /// Units destroyed of a class (case-insensitive) that a class count takes
    /// ([`counts_for_class`]: no land units or uncounted types), whatever destroyed them
    /// (A?: any cause, not only the player's kills).
    fn destroyed_of_class(&self, state: &SimState, class_lower: &str) -> u32 {
        self.kills
            .iter()
            .filter(|k| k.class.eq_ignore_ascii_case(class_lower))
            .filter(|k| counts_for_class(unit_type_of(state, k.unit)))
            .count() as u32
    }

    fn tonnage_of(&self, state: &SimState, unit: UnitId) -> f64 {
        let class_id = state.units[unit.index()].class;
        if let Some(Some(t)) = self.class_tonnage.get(class_id.0 as usize) {
            return *t;
        }
        match &state.classes[class_id.0 as usize].params {
            ClassParams::Ship(p) => p.mass / crate::physics::params::LONG_TON,
            ClassParams::Submarine(p) => p.ship.mass / crate::physics::params::LONG_TON,
            _ => 0.0,
        }
    }
}

/// What `MissionScript::new` collects while resolving the file's names.
struct Scan<'a> {
    file: &'a MisFile,
    names: &'a NameTable,
    report: ScriptReport,
    unresolved: Vec<String>,
}

/// Unit types a class-destroyed count never takes (*reference*): the cfg `UnitType` codes
/// 105 (environmental props: icebergs, buoys, a lightship), 203 (environmental
/// "submarines": wrecks, dolphins, whales), 500 (mine field) and 501 (anti-submarine net);
/// `notes/content/units/unit-folders.md`.
pub const UNCOUNTED_UNIT_TYPES: [i32; 4] = [105, 203, 500, 501];

/// Whether a destroyed unit of cfg `UnitType` `unit_type` (-1: none) counts for a
/// class-destroyed objective or trigger: never a land unit (`land::is_land_type`) or one of
/// [`UNCOUNTED_UNIT_TYPES`] (*reference*). Aircraft count (A?, *data*: the academy's flak
/// course, stock and GWX, completes its objectives and fires its triggers by class-destroyed
/// counts of fighter, torpedo-bomber and patrol-aircraft classes).
pub fn counts_for_class(unit_type: i32) -> bool {
    !super::land::is_land_type(i64::from(unit_type)) && !UNCOUNTED_UNIT_TYPES.contains(&unit_type)
}

/// The cfg `UnitType` of `unit`'s class (-1 when the class has none or the unit is unknown).
fn unit_type_of(state: &SimState, unit: UnitId) -> i32 {
    let Some(u) = state.units.get(unit.index()) else {
        return -1;
    };
    match state.classes.get(u.class.0 as usize).map(|c| &c.params) {
        Some(ClassParams::Ship(p)) => p.unit_type,
        Some(ClassParams::Submarine(p)) => p.ship.unit_type,
        Some(ClassParams::Aircraft(p)) => p.unit_type,
        _ => -1,
    }
}

/// Whether a kill counts for a tonnage of `kind`: ships and boats only.
fn tonnage_counts(kind: TonnageType, k: &KillRecord) -> bool {
    if !matches!(k.kind, UnitKind::Ship | UnitKind::Submarine) {
        return false;
    }
    match kind {
        TonnageType::Any => true,
        TonnageType::Merchant => k.category == ShipCategory::Merchant,
        TonnageType::Warship => {
            matches!(k.category, ShipCategory::Warship | ShipCategory::Submarine)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_counts_skip_land_units_and_the_uncounted_types() {
        for t in [102, 4, 200, 300, 303, 304, -1] {
            assert!(counts_for_class(t), "{t}");
        }
        for t in [306, 404, 406, 407] {
            assert!(!counts_for_class(t), "land type {t}");
        }
        for t in UNCOUNTED_UNIT_TYPES {
            assert!(!counts_for_class(t), "{t}");
        }
    }
}
