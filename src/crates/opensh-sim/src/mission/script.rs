//! The mission script: objectives, triggers and events of a `.mis` file evaluated while the
//! mission runs (design: `documentation/simulation/missions.md`, "Mission script"; layouts and
//! evidence: `notes/formats/mis/README.md`).
//!
//! [`MissionScript::new`] resolves the file's names (zones, objectives, triggers, units,
//! groups) once at load; [`update`] runs once per tick after the crew and before attention
//! (`step.rs`, ADR 0016). Each tick it:
//!
//! 1. notes the player's hits of the tick (torpedoes, shells, aircraft shot down, rams)
//!    and every ship, boat or aircraft that died since the last tick ([`KillRecord`]);
//! 2. wakes dormant units whose start delay ran out, and takes out the units whose route
//!    ended that leave at its end (`DeleteOnLastWaypoint`);
//! 3. completes objectives whose own goal is met (class destroyed, zone reached, tonnage);
//! 4. fires triggers (latched: once fired, they stay fired) and runs every event whose
//!    triggers have all fired (once each, in file order), repeating 3-4 until nothing
//!    changes, so an objective completed by an event can fire the triggers that wait for
//!    it in the same tick;
//! 5. delivers messages (a message to be repeated until received waits until the boat can
//!    listen: surfaced or at periscope depth);
//! 6. settles the mission's status (boat lost, failed, accomplished).
//!
//! Everything iterates in file or id order; no randomness: the script is deterministic.
//! Outputs are [`SimEventKind`] mission events and the script's own state, read by
//! [`super::debrief::Debriefing`].

mod save;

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
/// `Trigger` `ObjState` of a completed objective (every value in the data but one is 0,
/// and the events waiting on it congratulate the player: *Likely*).
pub const OBJ_STATE_COMPLETE: i64 = 0;
/// `Trigger` `ObjState` of a failed objective (*guess*; never in the data).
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
    /// 2: hidden until an event shows it; optional (*ours*).
    Hidden,
    /// 3: optional, shown once completed (*Likely*: the data's type-3 objectives are
    /// completed by "show and complete" events).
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

/// A ship, boat or aircraft that died during the mission.
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct MissionMessage {
    /// When it was received.
    pub tick: Tick,
    /// The text (`|` = line break).
    pub text: String,
    /// `Critical`.
    pub critical: bool,
}

/// Crew health counts (Mission Summary: "23 healthy, 0 wounded, 0 dead").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
    /// Minutes since the start, in ticks.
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
    /// Tons per class id from the class cfg (`None`: the hull mass is used).
    pub class_tonnage: Vec<Option<f64>>,
    /// The class cfg's `RenownAwarded` per class id (missing: 0).
    pub class_renown: Vec<f64>,
    /// Deaths in order.
    pub kills: Vec<KillRecord>,
    /// Messages received, in order.
    pub messages: Vec<MissionMessage>,
    /// Messages waiting for the boat to listen (event index).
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

    /// Units destroyed of a class (case-insensitive).
    fn destroyed_of_class(&self, class_lower: &str) -> u32 {
        self.kills
            .iter()
            .filter(|k| k.class.eq_ignore_ascii_case(class_lower))
            .count() as u32
    }

    fn tonnage_of(&self, state: &SimState, unit: UnitId) -> f64 {
        let class_id = state.units[unit.index()].class;
        if let Some(Some(t)) = self.class_tonnage.get(class_id.0 as usize) {
            return *t;
        }
        match &state.classes[class_id.0 as usize].params {
            ClassParams::Ship(p) => p.mass / 1000.0,
            ClassParams::Submarine(p) => p.ship.mass / 1000.0,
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

impl Scan<'_> {
    /// Counts a kind of record the script does not understand.
    fn unknown(&mut self, what: String) {
        *self.report.unknown_kinds.entry(what).or_default() += 1;
    }

    fn objectives(&mut self) -> Vec<Objective> {
        let file = self.file;
        file.objectives
            .iter()
            .map(|o| {
                match &o.kind {
                    ObjectiveKind::Other(code) => self.unknown(format!("Objective Obj={code}")),
                    ObjectiveKind::ReachZone { zone }
                        if !file.zones.iter().any(|z| z.name == *zone) =>
                    {
                        self.unresolved.push(format!("objective zone '{zone}'"));
                    }
                    _ => {}
                }
                let importance = Importance::from_code(o.importance);
                if let Importance::Other(code) = importance {
                    self.unknown(format!("Objective ObjType={code}"));
                }
                Objective {
                    name: o.name.clone(),
                    kind: o.kind.clone(),
                    importance,
                    renown: o.renown,
                    status: ObjectiveStatus::Incomplete,
                    shown: importance.shown_at_start(),
                    settled_at: None,
                }
            })
            .collect()
    }

    fn triggers(&mut self) -> Vec<Trigger> {
        let file = self.file;
        let names = self.names;
        let zone_index = |name: &str| file.zones.iter().position(|z| z.name == name);
        let objective_index = |name: &str| file.objectives.iter().position(|o| o.name == name);
        file.triggers
            .iter()
            .map(|t| {
                let condition = match &t.kind {
                    TriggerKind::ReachZone { zone } => match zone_index(zone) {
                        Some(i) => Condition::Zone(i),
                        None => {
                            self.unresolved.push(format!("trigger zone '{zone}'"));
                            Condition::Never
                        }
                    },
                    TriggerKind::Time { minutes } => {
                        let ticks = (minutes.max(0.0) * 60.0 * TICKS_PER_SECOND as f64).round();
                        Condition::Time(ticks as u64)
                    }
                    TriggerKind::Objective { objective, state } => {
                        if ![OBJ_STATE_COMPLETE, OBJ_STATE_FAILED, OBJ_STATE_UNSET].contains(state)
                        {
                            self.unknown(format!("Trigger ObjState={state}"));
                        }
                        match objective_index(objective) {
                            Some(i) => Condition::Objective(i, *state),
                            None => {
                                self.unresolved
                                    .push(format!("trigger objective '{objective}'"));
                                Condition::Never
                            }
                        }
                    }
                    TriggerKind::UnitDestroyed { unit } => match names.lookup(unit) {
                        Some(ids) if !ids.is_empty() => Condition::Unit(ids.clone()),
                        _ => {
                            self.unresolved.push(format!("trigger unit '{unit}'"));
                            Condition::Never
                        }
                    },
                    TriggerKind::ClassDestroyed { class, count } => Condition::Class(
                        class.to_ascii_lowercase(),
                        u32::try_from((*count).max(1)).unwrap_or(1),
                    ),
                    TriggerKind::Tonnage {
                        tonnage,
                        tonnage_type,
                    } => Condition::Tonnage(*tonnage, *tonnage_type),
                    TriggerKind::Other(code) => {
                        self.unknown(format!("Trigger Type={code}"));
                        Condition::Never
                    }
                };
                Trigger {
                    name: t.name.clone(),
                    condition,
                    fired: None,
                }
            })
            .collect()
    }

    fn events(&mut self) -> Vec<Event> {
        let file = self.file;
        let names = self.names;
        let objective_index = |name: &str| file.objectives.iter().position(|o| o.name == name);
        file.events
            .iter()
            .map(|e| {
                let triggers = e
                    .triggers
                    .iter()
                    .map(|name| {
                        let i = file.triggers.iter().position(|t| &t.name == name);
                        if i.is_none() {
                            self.unresolved.push(format!("event trigger '{name}'"));
                        }
                        i
                    })
                    .collect();
                let action = match &e.action {
                    EventAction::Message {
                        text,
                        repeated,
                        critical,
                    } => Action::Message {
                        text: text.clone(),
                        repeated: *repeated,
                        critical: *critical,
                    },
                    EventAction::Objective { objective, command } => {
                        let i = objective_index(objective);
                        if i.is_none() {
                            self.unresolved
                                .push(format!("event objective '{objective}'"));
                        }
                        if command & !(CMD_SHOW | CMD_FAIL | CMD_COMPLETE) != 0 {
                            self.unknown(format!("Event objective Cmd={command}"));
                        }
                        Action::Objective(i, *command)
                    }
                    EventAction::Instance { instance, command } => {
                        if command & !(CMD_SPAWN | CMD_DELETE) != 0 {
                            self.unknown(format!("Event instance Cmd={command}"));
                        }
                        match names.lookup(instance) {
                            Some(ids) => Action::Instance(ids.clone(), *command),
                            None => {
                                self.unresolved.push(format!("event instance '{instance}'"));
                                Action::Nothing
                            }
                        }
                    }
                    EventAction::Other(code) => {
                        self.unknown(format!("Event Type={code}"));
                        Action::Nothing
                    }
                };
                Event {
                    name: e.name.clone(),
                    triggers,
                    action,
                    done: false,
                }
            })
            .collect()
    }
}

/// The zones of `file` in the mission frame of `origin`.
fn zones(file: &MisFile, origin: WorldPos) -> Vec<Zone> {
    file.zones
        .iter()
        .map(|z| Zone {
            name: z.name.clone(),
            centre: if z.long.is_finite() && z.lat.is_finite() {
                let mut c = mission_frame_position(origin, z.long, z.lat, 0.0);
                c.y = 0.0;
                c
            } else {
                DVec3::splat(f64::INFINITY)
            },
            radius: z.radius_km.max(0.0) * 1000.0,
            heights: z.heights,
        })
        .collect()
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

/// The tick's mission step (see the module documentation). Does nothing without a script.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let Some(mut script) = state.mission.take() else {
        return;
    };
    run(&mut script, state, events);
    state.mission = Some(script);
}

fn emit(events: &mut Vec<SimEvent>, tick: Tick, kind: SimEventKind) {
    events.push(SimEvent { tick, kind });
}

fn run(s: &mut MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let n = state.units.len();
    if s.crew_start.is_none() {
        s.start = tick;
        s.player = state.player();
        s.crew_start = Some(CrewCount::of(state, s.player));
    }
    s.dead.resize(n, false);

    note_hits(s, state, events);
    note_deaths(s, state);

    if s.ended.is_some() {
        return;
    }

    // Dormant units whose delay ran out.
    for d in 0..s.dormant.len() {
        if !s.dormant[d].woken && s.dormant[d].at <= tick {
            wake(s, state, d, events);
        }
    }
    leave(s, state, events);

    // Objectives, triggers and events until nothing changes (bounded: each pass either
    // runs an event, which runs once, or stops).
    for _ in 0..=s.events.len() {
        settle_objectives(s, state, events);
        fire_triggers(s, state);
        if !run_events(s, state, events) {
            break;
        }
    }

    deliver(s, state, events);
    settle_status(s, state, events);
}

/// The player's hits of this tick (events of the current tick, read back from the end;
/// `crate::credit`).
fn note_hits(s: &mut MissionScript, state: &SimState, events: &[SimEvent]) {
    let Some(player) = s.player else {
        return;
    };
    let now = state.tick;
    let first = events.len() - events.iter().rev().take_while(|e| e.tick == now).count();
    s.credit.note(state, player, &events[first..]);
}

/// Every ship, boat or aircraft that is dead and was not counted yet (removed units —
/// dormant, landed, streamed out — are not deaths).
fn note_deaths(s: &mut MissionScript, state: &SimState) {
    for (i, u) in state.units.iter().enumerate() {
        if u.alive
            || u.removed
            || s.dead[i]
            || !matches!(
                u.kind,
                UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
            )
        {
            continue;
        }
        s.dead[i] = true;
        let id = UnitId(i as u32);
        let class = state.class_of(id);
        let tonnage = if matches!(u.kind, UnitKind::Aircraft) {
            0.0
        } else {
            s.tonnage_of(state, id)
        };
        s.kills.push(KillRecord {
            unit: id,
            name: u.name.clone(),
            class: class.name.clone(),
            kind: u.kind,
            category: class.category(),
            side: u.side,
            tonnage,
            tick: state.tick,
            by_player: !u.player && s.credit.hit(id),
        });
    }
}

/// Wakes dormant entry `d`: its units enter the mission where they were placed.
fn wake(s: &mut MissionScript, state: &mut SimState, d: usize, events: &mut Vec<SimEvent>) {
    let entry = &mut s.dormant[d];
    if entry.woken {
        return;
    }
    entry.woken = true;
    let mut woken = Vec::new();
    for &id in &entry.units {
        if let Some(u) = state.units.get_mut(id.index())
            && u.removed
            && !u.player
        {
            u.alive = true;
            u.removed = false;
            u.spawned = state.tick;
            woken.push(id);
        }
    }
    if !woken.is_empty() {
        state.refresh_live();
    }
    if let Some((ids, leader, date)) = entry.convoy.take() {
        crate::convoy::form(state, &ids, leader, date);
    }
    if !woken.is_empty() {
        tracing::debug!(units = woken.len(), "mission: units entered");
        emit(
            events,
            state.tick,
            SimEventKind::MissionUnitsEntered { units: woken },
        );
    }
}

/// Takes out the units whose mission route has ended and that leave at its end
/// (`DeleteOnLastWaypoint`): a unit keeping station in a convoy when the convoy's route
/// ended, any other when its helmsman finished the mission route. Removed, not sunk
/// (`remove_units`); `MissionUnitsLeft`. A route that loops for ever never ends.
fn leave(s: &MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut gone = Vec::new();
    for l in &s.leave_at_end {
        let Some(u) = state.units.get(l.unit.index()) else {
            continue;
        };
        if !u.alive || u.removed || u.player {
            continue;
        }
        let ended = if state.convoy.steers(l.unit) {
            state
                .convoy
                .convoy_of(l.unit)
                .is_some_and(|c| state.convoy.route_finished(c))
        } else {
            state.ai.helmsman(l.unit).is_some_and(|h| {
                h.finished && h.route.waypoints.last().map(|w| w.position) == Some(l.last)
            })
        };
        if ended {
            gone.push(l.unit);
        }
    }
    if !gone.is_empty() {
        super::remove_units_unless(state, &gone, |id| s.may_return(id));
        tracing::debug!(
            units = gone.len(),
            "mission: units left at their last waypoint"
        );
        emit(
            events,
            state.tick,
            SimEventKind::MissionUnitsLeft { units: gone },
        );
    }
}

/// Spawns (wakes) or deletes `units` for an instance event.
fn instance(
    s: &mut MissionScript,
    state: &mut SimState,
    units: &[UnitId],
    command: i64,
    events: &mut Vec<SimEvent>,
) {
    if command & CMD_SPAWN != 0 {
        let entries: Vec<usize> = (0..s.dormant.len())
            .filter(|&d| s.dormant[d].units.iter().any(|u| units.contains(u)))
            .collect();
        for d in entries {
            wake(s, state, d, events);
        }
    }
    if command & CMD_DELETE != 0 {
        super::remove_units_unless(state, units, |id| s.may_return(id));
    }
}

/// Whether the player's boat is inside zone `z`.
fn in_zone(state: &SimState, player: Option<UnitId>, z: &Zone) -> bool {
    let Some(p) = player.filter(|p| state.units[p.index()].alive) else {
        return false;
    };
    let pos = state.bodies[p.index()].position;
    let (dx, dz) = (pos.x - z.centre.x, pos.z - z.centre.z);
    if dx * dx + dz * dz > z.radius * z.radius {
        return false;
    }
    z.heights.is_none_or(|(lo, hi)| pos.y >= lo && pos.y <= hi)
}

fn settle(
    s: &mut MissionScript,
    i: usize,
    status: ObjectiveStatus,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let o = &mut s.objectives[i];
    if o.status != ObjectiveStatus::Incomplete || status == ObjectiveStatus::Incomplete {
        return;
    }
    o.status = status;
    o.settled_at = Some(tick);
    if status == ObjectiveStatus::Complete && o.importance == Importance::Bonus {
        o.shown = true;
    }
    tracing::info!(objective = %o.name, ?status, "mission: objective");
    emit(
        events,
        tick,
        SimEventKind::ObjectiveChanged {
            objective: i as u16,
            name: o.name.clone(),
            status,
            shown: o.shown,
        },
    );
}

/// Completes the objectives whose own goal is met.
fn settle_objectives(s: &mut MissionScript, state: &SimState, events: &mut Vec<SimEvent>) {
    for i in 0..s.objectives.len() {
        if s.objectives[i].status != ObjectiveStatus::Incomplete {
            continue;
        }
        let done = match &s.objectives[i].kind {
            ObjectiveKind::DestroyClass { class, count } => {
                i64::from(s.destroyed_of_class(class)) >= (*count).max(1)
            }
            ObjectiveKind::ReachZone { zone } => s
                .zones
                .iter()
                .find(|z| z.name == *zone)
                .is_some_and(|z| in_zone(state, s.player, z)),
            ObjectiveKind::SinkTonnage {
                tonnage,
                tonnage_type,
            } => *tonnage > 0.0 && s.tonnage(*tonnage_type) >= *tonnage,
            ObjectiveKind::Other(_) => false,
        };
        if done {
            settle(s, i, ObjectiveStatus::Complete, state.tick, events);
        }
    }
}

/// Fires (latches) the triggers whose condition holds.
fn fire_triggers(s: &mut MissionScript, state: &SimState) {
    let elapsed = state.tick.0.saturating_sub(s.start.0);
    for t in 0..s.triggers.len() {
        if s.triggers[t].fired.is_some() {
            continue;
        }
        let holds = match &s.triggers[t].condition {
            Condition::Zone(z) => in_zone(state, s.player, &s.zones[*z]),
            Condition::Time(ticks) => elapsed >= *ticks,
            Condition::Objective(i, want) => {
                let status = s.objectives[*i].status;
                match *want {
                    OBJ_STATE_COMPLETE => status == ObjectiveStatus::Complete,
                    OBJ_STATE_FAILED => status == ObjectiveStatus::Failed,
                    _ => false,
                }
            }
            Condition::Unit(ids) => ids.iter().any(|u| s.dead.get(u.index()) == Some(&true)),
            Condition::Class(class, count) => s.destroyed_of_class(class) >= *count,
            Condition::Tonnage(tons, kind) => *tons > 0.0 && s.tonnage(*kind) >= *tons,
            Condition::Never => false,
        };
        if holds {
            tracing::debug!(trigger = %s.triggers[t].name, "mission: trigger fired");
            s.triggers[t].fired = Some(state.tick);
        }
    }
}

/// Runs the events whose triggers have all fired; true if any ran.
fn run_events(s: &mut MissionScript, state: &mut SimState, events: &mut Vec<SimEvent>) -> bool {
    let mut any = false;
    for e in 0..s.events.len() {
        let ev = &s.events[e];
        if ev.done
            || ev.triggers.is_empty()
            || !ev
                .triggers
                .iter()
                .all(|t| t.is_some_and(|t| s.triggers[t].fired.is_some()))
        {
            continue;
        }
        s.events[e].done = true;
        any = true;
        tracing::debug!(event = %s.events[e].name, "mission: event");
        match s.events[e].action.clone() {
            Action::Message { .. } => s.pending.push(e),
            Action::Objective(Some(i), command) => {
                if command & CMD_SHOW != 0 && !s.objectives[i].shown {
                    s.objectives[i].shown = true;
                    emit(
                        events,
                        state.tick,
                        SimEventKind::ObjectiveChanged {
                            objective: i as u16,
                            name: s.objectives[i].name.clone(),
                            status: s.objectives[i].status,
                            shown: true,
                        },
                    );
                }
                if command & CMD_FAIL != 0 {
                    settle(s, i, ObjectiveStatus::Failed, state.tick, events);
                }
                if command & CMD_COMPLETE != 0 {
                    settle(s, i, ObjectiveStatus::Complete, state.tick, events);
                }
            }
            Action::Objective(None, _) | Action::Nothing => {}
            Action::Instance(units, command) => instance(s, state, &units, command, events),
        }
    }
    any
}

/// Whether the player can receive radio messages: surfaced or at periscope depth (the
/// career's rule, *ours*). Without a boat, always. Also the packs' "near the surface" for
/// fog slowing time compression (`attention`).
pub(crate) fn can_listen(state: &SimState, player: Option<UnitId>) -> bool {
    let Some(p) = player else {
        return true;
    };
    let body = &state.bodies[p.index()];
    let periscope = match &state.class_of(p).params {
        ClassParams::Submarine(sp) => sp.depths.reference_depth(sp.depths.periscope),
        _ => 0.0,
    };
    SubmarineParams::surfaced(body) || body.depth() <= periscope.max(0.0) + 1.0
}

/// Whether the player's radio receives: [`can_listen`] (the radio aerial does not matter:
/// `fittings`).
pub fn can_receive(state: &SimState, player: Option<UnitId>) -> bool {
    can_listen(state, player)
}

/// Delivers the waiting messages: at once, or (repeated until received) when the boat
/// can listen.
fn deliver(s: &mut MissionScript, state: &SimState, events: &mut Vec<SimEvent>) {
    if s.pending.is_empty() {
        return;
    }
    let listen = can_receive(state, s.player);
    let mut waiting = Vec::new();
    for e in std::mem::take(&mut s.pending) {
        let Action::Message {
            text,
            repeated,
            critical,
        } = &s.events[e].action
        else {
            continue;
        };
        if *repeated && !listen {
            waiting.push(e);
            continue;
        }
        tracing::info!(text = %text, "mission: message");
        s.messages.push(MissionMessage {
            tick: state.tick,
            text: text.clone(),
            critical: *critical,
        });
        emit(
            events,
            state.tick,
            SimEventKind::MissionMessage {
                text: text.clone(),
                critical: *critical,
            },
        );
    }
    s.pending = waiting;
}

/// The mission's status: boat lost (ends the mission), a primary failed, or every
/// primary complete (at least one primary objective).
fn settle_status(s: &mut MissionScript, state: &SimState, events: &mut Vec<SimEvent>) {
    let lost = s
        .player
        .is_some_and(|p| !state.units[p.index()].alive && !state.units[p.index()].removed);
    let primaries = || {
        s.objectives
            .iter()
            .filter(|o| o.importance == Importance::Primary)
    };
    let status = if lost {
        MissionStatus::BoatLost
    } else if primaries().any(|o| o.status == ObjectiveStatus::Failed) {
        MissionStatus::Failed
    } else if primaries().next().is_some()
        && primaries().all(|o| o.status == ObjectiveStatus::Complete)
    {
        MissionStatus::Accomplished
    } else {
        s.status
    };
    if status != s.status {
        s.status = status;
        tracing::info!(?status, "mission: status");
        emit(
            events,
            state.tick,
            SimEventKind::MissionStatusChanged { status },
        );
    }
    if lost {
        s.end(EndReason::BoatLost, state.tick);
    }
}
