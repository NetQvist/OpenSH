//! A lesson's steps: what each says, what it points at, and what completes it, read from what
//! the game shows ([`Observed`]: the snapshot and the player's own interface state).

use opensh_map::tools::Drawing;
use opensh_sim::guns::StationView;
use opensh_sim::{EngineOrder, Snapshot, UnitId, UnitKind};
use opensh_ui::hud::{MapTool, Station};

/// What a step points at on the HUD, found by the data's own names when it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    /// A button of the stations column (its layout name, `Station::from_button`).
    Station(Station),
    /// A tool button of a map page (its layout name and tooltip, `MapTool::from_button`).
    MapTool(MapTool),
    /// An item of the drawn pages by its layout name (the periscope page's `Get angle`, the
    /// stadimeter).
    Item(&'static str),
}

/// What completes a step. A condition on a value the player changes ("entered", "placed",
/// "fired") compares the look now with the look when the step began; a condition on a
/// state ("at the station", "submerged") holds as soon as the state does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// The station shown is this one.
    AtStation(Station),
    /// The attack periscope is ordered up.
    PeriscopeRaised,
    /// A class is chosen in the recognition manual (the notepad's ship).
    TargetIdentified,
    /// The stadimeter gave a range (the notepad's range changed).
    StadimeterRange,
    /// The TDC's target course changed: an angle on the bow entered.
    TdcAngleOnBow,
    /// The TDC's target speed changed.
    TdcSpeed,
    /// The TDC holds a locked target.
    TargetLocked,
    /// A torpedo of the boat left a tube.
    TorpedoFired,
    /// A waypoint was added to the plotted course.
    CoursePlotted,
    /// A mark was placed on a map.
    MapMark,
    /// A ruler line, range circle or protractor was drawn on a map.
    MapMeasured,
    /// The telegraph is ordered ahead (or a speed ahead).
    UnderWay,
    /// The boat is under water (on the motors).
    Submerged,
    /// The boat is on the surface.
    Surfaced,
    /// The boat is rigged for silent running.
    SilentRunning,
    /// A gun station has a target ordered.
    GunTargetSet,
    /// A gun of the boat fired (its rounds went down, or it is firing).
    GunFired,
    /// Nothing: the lesson's closing step, shown until the player closes the panel.
    Read,
}

/// One step of a lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Its text: a line of OpenSH's own string table.
    pub text: u32,
    /// What it points at, if anything.
    pub highlight: Option<Highlight>,
    /// The key table's commands whose keys it names (the data's command names; the keys
    /// shown are the ones bound now).
    pub keys: &'static [&'static str],
    /// What completes it.
    pub done: Condition,
}

/// The TDC's dials as a step reads them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TdcDials {
    /// Target course (radians, from the angle on the bow).
    pub target_course: f64,
    /// Target speed (m/s).
    pub target_speed: f64,
    /// A target is locked.
    pub locked: bool,
}

/// What a lesson reads of one frame: the simulation's snapshot and the player's own
/// interface state (station, maps, notepad). Built by the game each frame; the teacher only
/// reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Observed {
    /// The station shown (`None`: none known).
    pub station: Option<Station>,
    /// On the surface.
    pub surfaced: bool,
    /// The telegraph is ordered ahead.
    pub under_way: bool,
    /// Rigged for silent running.
    pub silent_running: bool,
    /// The attack periscope is ordered up.
    pub periscope_raised: bool,
    /// The TDC's dials (`None`: no TDC).
    pub tdc: Option<TdcDials>,
    /// The torpedoes of the boat in the snapshot (running or spent).
    pub own_torpedoes: Vec<UnitId>,
    /// Torpedoes the boat has fired since the lesson began (counted by the teacher).
    pub torpedoes_fired: u32,
    /// A gun station has a target ordered.
    pub gun_target: bool,
    /// Rounds left over the gun stations.
    pub gun_rounds: u32,
    /// A gun station is firing.
    pub gun_firing: bool,
    /// A class is chosen in the recognition manual.
    pub identified: bool,
    /// The notepad's range (metres).
    pub notepad_range: Option<f64>,
    /// Waypoints of the plotted course.
    pub waypoints: usize,
    /// Marks on the maps.
    pub marks: usize,
    /// Ruler lines, range circles and protractors on the maps.
    pub measures: usize,
}

impl Observed {
    /// The simulation's part of the look: the player's boat in `snap` and its gun stations
    /// (`guns`, the game's combat view). The interface's part stays empty.
    pub fn of_snapshot(snap: &Snapshot, guns: &[StationView]) -> Observed {
        let mut o = Observed::default();
        if let Some(p) = snap.player.as_ref() {
            o.surfaced = p.surfaced;
            o.under_way = matches!(
                p.telegraph,
                EngineOrder::Slow
                    | EngineOrder::OneThird
                    | EngineOrder::Standard
                    | EngineOrder::Full
                    | EngineOrder::Flank
            ) || p.ordered_speed.is_some_and(|s| s > 0.0);
            o.silent_running = p.silent_running;
            o.periscope_raised = p.periscopes[0].ordered > 0.0;
            o.tdc = p.tdc.as_ref().map(|t| TdcDials {
                target_course: t.tdc.target_course,
                target_speed: t.tdc.target_speed,
                locked: t.tdc.lock.is_some(),
            });
            o.own_torpedoes = snap
                .units
                .iter()
                .filter(|u| u.kind == UnitKind::Torpedo && u.launcher == Some(p.id))
                .map(|u| u.id)
                .collect();
        }
        o.gun_target = guns.iter().any(|g| g.target.is_some());
        o.gun_rounds = guns.iter().flat_map(|g| g.rounds.iter().map(|r| r.1)).sum();
        o.gun_firing = guns.iter().any(|g| g.firing);
        o
    }

    /// Counts the maps' drawings: marks, and the measuring ones (ruler, circle, protractor).
    pub fn count_drawings(&mut self, drawings: &[Drawing]) {
        self.marks = drawings
            .iter()
            .filter(|d| matches!(d, Drawing::Mark(_)))
            .count();
        self.measures = drawings
            .iter()
            .filter(|d| {
                matches!(
                    d,
                    Drawing::Ruler(..) | Drawing::Circle(..) | Drawing::Protractor(..)
                )
            })
            .count();
    }
}

/// Two readings differ (exactly: a dial the player did not touch keeps its value).
fn changed(now: Option<f64>, then: Option<f64>) -> bool {
    now.map(f64::to_bits) != then.map(f64::to_bits)
}

impl Condition {
    /// Whether the condition holds for the look `now`, against `start`, the look when the
    /// step began.
    pub fn met(self, now: &Observed, start: &Observed) -> bool {
        let tdc = |f: fn(&TdcDials) -> f64| {
            now.tdc.as_ref().is_some_and(|n| {
                changed(Some(f(n)), start.tdc.as_ref().map(f)) && start.tdc.is_some()
            })
        };
        match self {
            Condition::AtStation(s) => now.station == Some(s),
            Condition::PeriscopeRaised => now.periscope_raised,
            Condition::TargetIdentified => now.identified,
            Condition::StadimeterRange => {
                now.notepad_range.is_some() && changed(now.notepad_range, start.notepad_range)
            }
            Condition::TdcAngleOnBow => tdc(|t| t.target_course),
            Condition::TdcSpeed => tdc(|t| t.target_speed),
            Condition::TargetLocked => now.tdc.is_some_and(|t| t.locked),
            Condition::TorpedoFired => now.torpedoes_fired > start.torpedoes_fired,
            Condition::CoursePlotted => now.waypoints > start.waypoints,
            Condition::MapMark => now.marks > start.marks,
            Condition::MapMeasured => now.measures > start.measures,
            Condition::UnderWay => now.under_way,
            Condition::Submerged => !now.surfaced,
            Condition::Surfaced => now.surfaced,
            Condition::SilentRunning => now.silent_running,
            Condition::GunTargetSet => now.gun_target,
            Condition::GunFired => now.gun_firing || now.gun_rounds < start.gun_rounds,
            Condition::Read => false,
        }
    }
}
