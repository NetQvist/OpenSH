//! The lessons: one for each academy course the data names (`data/NavalAcademy/<course>`,
//! [`opensh_ui::screens::academy::COURSES`]) and the guided first patrol of a new career.
//! Every text is a line of OpenSH's own string table (ids [`FIRST_ID`]..=[`LAST_ID`]); the
//! keys come from the key table by the data's command names.

use opensh_ui::hud::{MapTool, Station};
use opensh_ui::screens::academy::{COURSE_STRING, COURSES};

use super::steps::{Condition as C, Highlight as H, Step};

/// The first id of the overlays' own lines.
pub const FIRST_ID: u32 = 91750;
/// The last id the overlays may use.
pub const LAST_ID: u32 = 91899;

/// "Lesson: %s" (the lesson's name).
pub const TITLE: u32 = 91750;
/// "Step %d of %d".
pub const PROGRESS: u32 = 91751;
/// "Keys: %s" (the keys bound now).
pub const KEYS: u32 = 91752;
/// A command without a key now.
pub const NO_KEY: u32 = 91753;
/// The guided first patrol's name.
pub const FIRST_PATROL: u32 = 91754;
/// Every lesson's closing step: done, close the panel.
pub const COMPLETE: u32 = 91755;
/// The academy page's check box: the teaching overlays on.
pub const TOGGLE: u32 = opensh_ui::screens::own::TEACHING;
/// The "what is this" lines of the stations, by the station's place in [`Station::ALL`].
pub const STATION_NOTES: u32 = 91760;
/// The "what is this" lines of the map tools, by the tool's place in [`MAP_TOOLS`].
pub const TOOL_NOTES: u32 = 91780;

/// The map tools with a "what is this" line, in the order of their lines.
pub const MAP_TOOLS: [MapTool; 14] = [
    MapTool::ZoomIn,
    MapTool::ZoomOut,
    MapTool::Centre,
    MapTool::Pointer,
    MapTool::Mark,
    MapTool::Ruler,
    MapTool::Compass,
    MapTool::Protractor,
    MapTool::Erase,
    MapTool::Course,
    MapTool::Speed,
    MapTool::ClearMap,
    MapTool::Help,
    MapTool::Bearing,
];

/// The lessons a game can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LessonSet {
    /// The lesson of an academy course (menu order, [`COURSES`]), training or exam alike.
    Course(usize),
    /// The guided first patrol of a new career: leave port, set a course, dive, surface.
    FirstPatrol,
}

/// A lesson's name: the data's menu line of its course, or OpenSH's own line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    /// A menu string of the data (the course buttons, strings 1350..1354).
    Menu(u32),
    /// A line of OpenSH's own table.
    Own(u32),
}

/// One lesson: its name and its steps in order (the last is the closing [`C::Read`] step).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lesson {
    /// The name.
    pub title: Title,
    /// The steps.
    pub steps: &'static [Step],
}

const fn step(text: u32, highlight: Option<H>, keys: &'static [&'static str], done: C) -> Step {
    Step {
        text,
        highlight,
        keys,
        done,
    }
}

/// The closing step of every lesson.
const CLOSE: Step = step(COMPLETE, None, &[], C::Read);

/// Navigation: the map tools.
const NAVIGATION: &[Step] = &[
    step(
        91800,
        Some(H::Station(Station::NavigationMap)),
        &["Navigation_map"],
        C::AtStation(Station::NavigationMap),
    ),
    step(
        91801,
        Some(H::MapTool(MapTool::Course)),
        &["Plot_course"],
        C::CoursePlotted,
    ),
    step(91802, Some(H::MapTool(MapTool::Ruler)), &[], C::MapMeasured),
    step(91803, Some(H::MapTool(MapTool::Mark)), &[], C::MapMark),
    step(91804, None, &["Ahead_standard"], C::UnderWay),
    CLOSE,
];

/// Naval artillery: the deck gun.
const NAVAL_ARTILLERY: &[Step] = &[
    step(
        91810,
        Some(H::Station(Station::DeckGun)),
        &["Deckgun_camera"],
        C::AtStation(Station::DeckGun),
    ),
    step(91811, None, &["Lock_guns_target"], C::GunTargetSet),
    step(91812, None, &["DGuns_Fire_at_will"], C::GunFired),
    CLOSE,
];

/// Flak artillery: the flak gun.
const FLAK_ARTILLERY: &[Step] = &[
    step(
        91820,
        Some(H::Station(Station::FlakGun)),
        &["Flakgun_camera"],
        C::AtStation(Station::FlakGun),
    ),
    step(91821, None, &["AAGuns_Fire_at_will"], C::GunFired),
    CLOSE,
];

/// Torpedoes: manual targeting step by step.
const TORPEDOES: &[Step] = &[
    step(
        91830,
        Some(H::Station(Station::AttackPeriscope)),
        &["Periscope_camera"],
        C::AtStation(Station::AttackPeriscope),
    ),
    step(91831, None, &["Rise_periscope"], C::PeriscopeRaised),
    step(91832, None, &["Recognition_manual"], C::TargetIdentified),
    step(91833, Some(H::Item("Get angle")), &[], C::StadimeterRange),
    step(91834, None, &[], C::TdcAngleOnBow),
    step(
        91835,
        Some(H::Station(Station::AttackMap)),
        &["Attack_map"],
        C::TdcSpeed,
    ),
    step(91836, None, &["Fire_torpedo"], C::TorpedoFired),
    CLOSE,
];

/// Convoy attack: find, close, attack, escape.
const CONVOY_ATTACK: &[Step] = &[
    step(
        91840,
        Some(H::Station(Station::NavigationMap)),
        &["Navigation_map"],
        C::AtStation(Station::NavigationMap),
    ),
    step(
        91841,
        Some(H::MapTool(MapTool::Course)),
        &["Plot_course"],
        C::CoursePlotted,
    ),
    step(91842, None, &["Periscope_depth"], C::Submerged),
    step(91843, None, &["Toggle_lock_target"], C::TargetLocked),
    step(91844, None, &["Fire_torpedo"], C::TorpedoFired),
    step(91845, None, &["Toggle_silent_running"], C::SilentRunning),
    CLOSE,
];

/// The guided first patrol of a new career.
const FIRST_PATROL_STEPS: &[Step] = &[
    step(91850, None, &["Ahead_slow"], C::UnderWay),
    step(
        91851,
        Some(H::Station(Station::NavigationMap)),
        &["Navigation_map", "Plot_course"],
        C::CoursePlotted,
    ),
    step(91852, None, &["Dive", "Periscope_depth"], C::Submerged),
    step(91853, None, &["Surface"], C::Surfaced),
    CLOSE,
];

/// The lesson of a set; `None` for a course index the data does not name.
pub fn lesson(set: LessonSet) -> Option<Lesson> {
    match set {
        LessonSet::FirstPatrol => Some(Lesson {
            title: Title::Own(FIRST_PATROL),
            steps: FIRST_PATROL_STEPS,
        }),
        LessonSet::Course(i) => {
            let steps = match *COURSES.get(i)? {
                "Navigation" => NAVIGATION,
                "Naval Artillery" => NAVAL_ARTILLERY,
                "Flak Artillery" => FLAK_ARTILLERY,
                "Torpedoes" => TORPEDOES,
                "Convoy Attack" => CONVOY_ATTACK,
                _ => return None,
            };
            Some(Lesson {
                title: Title::Menu(COURSE_STRING + i as u32),
                steps,
            })
        }
    }
}

/// Where a hovered HUD control sits, for [`what_is_this`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlPlace {
    /// In the stations column (`Group shortcuts`).
    StationsColumn,
    /// On a map page (navigation or attack map shown).
    MapPage,
    /// Anywhere else.
    Elsewhere,
}

/// The own line that says what a HUD control is ("what is this"): a stations-column button
/// by its layout name, a map page's tool button by its name and tooltip; `None` for any
/// other control.
pub fn what_is_this(name: &str, tooltip: Option<u32>, place: ControlPlace) -> Option<u32> {
    let name = name.trim().trim_start_matches('&');
    match place {
        ControlPlace::StationsColumn => {
            let s = Station::from_button(name)?;
            let i = Station::ALL.iter().position(|&x| x == s)?;
            Some(STATION_NOTES + i as u32)
        }
        ControlPlace::MapPage => {
            let tool = MapTool::from_button(name, tooltip)?;
            let i = MAP_TOOLS.iter().position(|&t| t == tool)?;
            Some(TOOL_NOTES + i as u32)
        }
        ControlPlace::Elsewhere => None,
    }
}

/// Every lesson set (the five courses and the first patrol).
pub fn all_sets() -> Vec<LessonSet> {
    (0..COURSES.len())
        .map(LessonSet::Course)
        .chain([LessonSet::FirstPatrol])
        .collect()
}
