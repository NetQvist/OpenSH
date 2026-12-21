//! The debriefing (`documentation/game/patrols.md`, "Debriefing"): the layout's end-of-mission page
//! (`Page final`, group 0x20) filled from a [`DebriefModel`] (the game builds it from the
//! simulation's `opensh_sim::mission::debrief::Debriefing`; this crate does not depend on
//! the simulation).
//!
//! The page's items, as the data defines them: the title line "MISSION RESULTS" (string
//! 544), the summary text and its value column (labels string 582: "Mission ended",
//! Allied / Axis / Neutral tonnage sunk, Allied / Axis / Neutral units lost, starting and
//! ending crew; the six numbers through string 583 in the value column, the two crew lines
//! formatted like the observed page in the two-line box the layout places beside the crew
//! labels),
//! "Mission Summary" (584), "Primary Objectives" (577) and "Secondary Objectives" (578)
//! over two scroll texts listing each objective with Incomplete / Complete / Failed
//! (579..581), and the buttons "Continue mission" (575) and a second one written
//! "Return to base" (576) that the single-mission page labels "Exit To Menu"
//! (string 175).
//!
//! Continue (hidden once the mission has ended: the boat lost) resumes the game; Exit
//! ends the mission ([`Action::EndMission`]) and returns to the main menu with no mission
//! running. The page's headline (the top line, item `0x20000005`, "MISSION RESULTS" 544
//! until set) is chosen by how the patrol ended (twoteam/behaviour_spec_two_team.md 4.4 "The
//! end page's layout" (A), round 9): the game opens the page when the boat is lost, the
//! headline naming the loss ([`LostCause`]: "U-Boat destroyed." or "U-Boat destroyed by
//! collision.", strings 560 / 561, as observed); leaving at sea through the pause menu's Exit
//! Patrol ends on it too ([`Debrief::left`]), under "U-Boat lost." (569) outside a career and
//! in a career the abandoning (546) or, while the enemy has the boat detected, the surrender
//! headline (568; which career mark picks which is A?); the career's normal end (the dock
//! prompt below) reads "U-Boat returning to base." (547). The main menu's EXIT GAME opens it
//! over a running mission (`FrontEndData::mission_summary`) with no headline set. "Mission
//! completed" (33) is not on this page (it labels a button of the campaign page). The line
//! under the headline (`0x20000008`, `Text=0`) carries the mission's title (*ours*).
//!
//! The same page is the career's end-of-patrol question ([`Debrief::dock_prompt`]): docked
//! at a port where the patrol may end, its second button (the layout's "Dock at") reads
//! "Dock at: `<port>`" (string 151) and ends the patrol there ([`Action::EndPatrolAtPort`]),
//! "Continue mission" resumes. In the career's question form the objective lists and their
//! headings are hidden, and the crew lines and "Mission Summary" stand 200 units higher
//! ([`CAREER_FORM_LIFT`]; 4.4 (A), round 9).

use opensh_formats::menu::{ItemId, ItemKind};

use super::frontend::{MainMenu, text_of};
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::state::UiEvent;

/// The page.
pub const PAGE: &str = "Page final";

/// How far the objective lines stand inside their framed boxes, canvas pixels right and
/// down (ours: the layout gives the text the frame's own rectangle, and drawn there the
/// first line touched the frame's top-left corner; the frames are 1 to 4 texels wide).
pub const OBJECTIVE_INSET: (f32, f32) = (6.0, 4.0);

/// How far the crew lines and "Mission Summary" stand higher in the career's question form
/// (canvas units; twoteam/behaviour_spec_two_team.md 4.4 "The end page's layout" (A): the
/// crew lines to `275,435`, the heading to `50,570`).
pub const CAREER_FORM_LIFT: f32 = 200.0;

/// Menu strings of the page.
pub mod strings {
    /// "Exit To Menu".
    pub const EXIT_TO_MENU: u32 = 175;
    /// "Continue mission".
    pub const CONTINUE: u32 = 575;
    /// "Return to base".
    pub const RETURN_TO_BASE: u32 = 576;
    /// "Primary Objectives".
    pub const PRIMARY: u32 = 577;
    /// "Secondary Objectives".
    pub const SECONDARY: u32 = 578;
    /// "Incomplete" (then Complete 580, Failed 581).
    pub const INCOMPLETE: u32 = 579;
    /// The summary labels, `|`-separated.
    pub const SUMMARY: u32 = 582;
    /// The summary values (`%d|...`, six numbers).
    pub const VALUES: u32 = 583;
    /// "Abandon mission?" (the question on leaving a mission at sea).
    pub const ABANDON_QUESTION: u32 = 102;
    /// The abandon warning (when no enemy has the boat detected).
    pub const ABANDON_WARNING: u32 = 545;
    /// The abandoning headline (the debriefing's then).
    pub const ABANDONING: u32 = 546;
    /// Stock: the surrender warning (when the enemy has the boat
    /// detected; the packs reuse the id for their scuttling line).
    pub const SURRENDER_WARNING: u32 = 566;
    /// The surrender headline (the debriefing's then; all sets).
    pub const SURRENDERS: u32 = 568;
    /// "U-Boat returning to base.": the headline of a patrol's normal end (the dock prompt).
    pub const RETURNING: u32 = 547;
    /// "U-Boat lost.": the headline of a boat left at sea outside a career.
    pub const LOST: u32 = 569;
    /// The crew lines' template ("%2d healthy, %2d wounded, %2d dead", twice).
    pub const CREW: u32 = 513;
    /// "U-Boat destroyed." (the boat lost; then 561 "U-Boat destroyed by collision.").
    pub const DESTROYED: u32 = 560;
}

/// How the boat was lost: the line under "MISSION RESULTS" (observed: "U-Boat destroyed."
/// after gunfire, "U-Boat destroyed by collision." after running aground).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LostCause {
    /// Sunk by anything but a collision (string 560).
    Destroyed,
    /// Lost to the damage of a collision or of the sea floor (string 561).
    Collision,
}

impl LostCause {
    /// The page's line (menu string).
    pub fn string(self) -> u32 {
        match self {
            LostCause::Destroyed => strings::DESTROYED,
            LostCause::Collision => strings::DESTROYED + 1,
        }
    }
}

/// How the player left a mission at sea through the in-game menu (the observer's account of
/// the original): abandoning it, or, while an enemy has the boat detected, surrendering
/// the boat. Nothing else follows; the mission ends on the debriefing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// No enemy is aware of the boat.
    Abandon,
    /// The enemy has the boat detected.
    Surrender,
}

impl Leaving {
    /// The way out while the enemy has (`detected`) or has not the boat detected.
    pub fn of(detected: bool) -> Self {
        if detected {
            Leaving::Surrender
        } else {
            Leaving::Abandon
        }
    }

    /// The warning line in front of "Abandon mission?" (545 or 566).
    pub fn warning(self) -> u32 {
        match self {
            Leaving::Abandon => strings::ABANDON_WARNING,
            Leaving::Surrender => strings::SURRENDER_WARNING,
        }
    }

    /// The debriefing's headline: in a `career` 546 or 568, outside one "U-Boat lost."
    /// (569) whatever the way out (twoteam/behaviour_spec_two_team.md 4.4 (A), round 9).
    pub fn headline(self, career: bool) -> u32 {
        match self {
            _ if !career => strings::LOST,
            Leaving::Abandon => strings::ABANDONING,
            Leaving::Surrender => strings::SURRENDERS,
        }
    }
}

/// Stock item ids of the page (the texts the engine fills have no `Text=`).
pub mod ids {
    /// The headline (`Pos=50,673,800,38`, "MISSION RESULTS" until set).
    pub const HEADLINE: u32 = 0x2000_0005;
    /// The line under the headline (`Text=0`): the mission's title (*ours*).
    pub const TITLE: u32 = 0x2000_0008;
    /// "Primary Objectives" (577).
    pub const PRIMARY_HEADING: u32 = 0x2000_0006;
    /// "Secondary Objectives" (578).
    pub const SECONDARY_HEADING: u32 = 0x2000_0007;
    /// "Mission Summary" (584).
    pub const SUMMARY_HEADING: u32 = 0x2000_0010;
    /// The second button (`Name=Dock at`, "Return to base" 576 in the layout).
    pub const DOCK_AT: u32 = 0x2000_0004;
    /// The summary labels.
    pub const SUMMARY: u32 = 0x2000_0001;
    /// The summary values (right-aligned column): the six numbers, from the row of
    /// "Allied tonnage sunk".
    pub const VALUES: u32 = 0x2000_0002;
    /// The primary objectives (scroll text).
    pub const PRIMARY: u32 = 0x27D5_0001;
    /// The secondary objectives (scroll text).
    pub const SECONDARY: u32 = 0x27D5_0002;
    /// The crew at the start and the end: the two crew lines of string 513 (twoteam/
    /// behaviour_spec_two_team.md 4.4 "The end page's layout" (A), round 9).
    pub const CREW: u32 = 0x2000_0020;
}

/// An objective's state on the page (strings 579..581).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ObjectiveState {
    /// Incomplete.
    #[default]
    Incomplete,
    /// Complete.
    Complete,
    /// Failed.
    Failed,
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DebriefModel {
    /// Mission title.
    pub title: String,
    /// Every primary objective complete.
    pub accomplished: bool,
    /// The mission is over (boat lost or left): no Continue.
    pub ended: bool,
    /// Objectives shown to the player: text, primary, state.
    pub objectives: Vec<(String, bool, ObjectiveState)>,
    /// Allied, Axis, Neutral tons sunk; Allied, Axis, Neutral units lost.
    pub numbers: [i64; 6],
    /// Crew at the start and the end: (healthy, wounded, dead).
    pub crew: [(u32, u32, u32); 2],
    /// The player left at sea from the in-game menu: the outcome line is the headline
    /// (the abandoning or the surrender headline).
    pub left: Option<Leaving>,
    /// The boat was lost: the line under the title names how.
    pub lost: Option<LostCause>,
}

impl DebriefModel {
    /// The objective lines: `name - state` (state names of strings 579..581), primary and
    /// secondary.
    pub fn objective_lines(&self, state_names: [&str; 3]) -> (String, String) {
        let list = |primary: bool| {
            self.objectives
                .iter()
                .filter(|o| o.1 == primary)
                .map(|(name, _, st)| {
                    let s = match st {
                        ObjectiveState::Incomplete => state_names[0],
                        ObjectiveState::Complete => state_names[1],
                        ObjectiveState::Failed => state_names[2],
                    };
                    format!("{name} - {s}")
                })
                .collect::<Vec<_>>()
                .join("|")
        };
        (list(true), list(false))
    }

    /// The value column: the six numbers through string 583 (`template`; joined with `|`
    /// when missing). The layout places the column one line below the labels, so its
    /// first line stands beside "Allied tonnage sunk" (nothing beside "Mission ended").
    pub fn value_lines(&self, template: &str) -> String {
        if template.is_empty() {
            self.numbers.map(|n| n.to_string()).join("|")
        } else {
            let args: Vec<Arg<'_>> = self.numbers.iter().map(|&n| Arg::from(n)).collect();
            format(template, &args)
        }
    }

    /// The crew box's two lines, start and end ([`ids::CREW`]), through the data's string
    /// 513 (`template`, "%2d healthy, %2d wounded, %2d dead" twice); without it as the
    /// observed page writes them ("23 healthy, 0 wounded, 0 dead").
    pub fn crew_lines(&self, template: &str) -> String {
        let [(h0, w0, d0), (h1, w1, d1)] = self.crew;
        if template.trim().is_empty() {
            let crew = |(h, w, d): (u32, u32, u32)| format!("{h} healthy, {w} wounded, {d} dead");
            return format!("{}|{}", crew(self.crew[0]), crew(self.crew[1]));
        }
        let args: Vec<Arg<'_>> = [h0, w0, d0, h1, w1, d1]
            .iter()
            .map(|&n| Arg::from(i64::from(n)))
            .collect();
        format(template, &args)
    }
}

/// The debriefing screen.
#[derive(Debug)]
pub struct Debrief {
    model: DebriefModel,
    /// The dock prompt's line ("Dock at: `<port>`"): the page is the dock prompt.
    dock: Option<String>,
    /// The model carries the mission's figures (a game without a mission script, such as
    /// a career patrol, has none: the value column stays empty).
    figures: bool,
    /// A career patrol's page (the headline of a boat left at sea, the question form).
    career: bool,
}

impl Debrief {
    /// The screen for `model`.
    pub fn new(model: DebriefModel) -> Self {
        Debrief {
            model,
            dock: None,
            figures: true,
            career: false,
        }
    }

    /// The page after leaving the mission at sea (`leaving`): the mission's `summary` as it
    /// stands (none without a mission script), ended, under the headline; `career`: a
    /// career patrol is left (its question form and headline).
    pub fn left(summary: Option<DebriefModel>, leaving: Leaving, career: bool) -> Self {
        let figures = summary.is_some();
        let model = DebriefModel {
            ended: true,
            accomplished: false,
            left: Some(leaving),
            ..summary.unwrap_or_default()
        };
        Debrief {
            model,
            dock: None,
            figures,
            career,
        }
    }

    /// The dock prompt: `model` as the patrol stands, `line` the "Dock at: `<port>`" line.
    pub fn dock_prompt(model: DebriefModel, line: String) -> Self {
        let model = DebriefModel {
            ended: false,
            ..model
        };
        Debrief {
            model,
            dock: Some(line),
            figures: true,
            career: true,
        }
    }
}

impl Screen for Debrief {
    fn name(&self) -> &'static str {
        "debriefing"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec![PAGE]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again {
            return;
        }
        // The headline by how the patrol ended (the loss, the way out); none set, the
        // layout's "MISSION RESULTS".
        let headline = if let Some(cause) = self.model.lost {
            Some(cx.string(cause.string()))
        } else if self.dock.is_some() {
            // The normal end: "U-Boat returning to base." (547).
            Some(cx.string(strings::RETURNING))
        } else {
            self.model
                .left
                .map(|leaving| cx.string(leaving.headline(self.career)))
        };
        if let Some(h) = headline {
            let item = cx.item(ids::HEADLINE);
            cx.set_text(item, h.trim().to_string());
        }
        let title = cx.item(ids::TITLE);
        cx.set_text(title, self.model.title.clone());
        let summary = cx.item(ids::SUMMARY);
        let labels = if self.figures {
            cx.string(strings::SUMMARY)
        } else {
            String::new()
        };
        cx.set_text(summary, labels);
        let values = cx.item(ids::VALUES);
        let template = cx.string(strings::VALUES);
        let crew_template = cx.string(strings::CREW);
        let (column, crew) = if self.figures {
            (
                self.model.value_lines(&template),
                self.model.crew_lines(&crew_template),
            )
        } else {
            (String::new(), String::new())
        };
        cx.set_text(values, column);
        let crew_box = cx.item(ids::CREW);
        cx.set_text(crew_box, crew);
        let names = [
            cx.string(strings::INCOMPLETE),
            cx.string(strings::INCOMPLETE + 1),
            cx.string(strings::INCOMPLETE + 2),
        ];
        let (primary, secondary) =
            self.model
                .objective_lines([names[0].as_str(), names[1].as_str(), names[2].as_str()]);
        let p = cx.item(ids::PRIMARY);
        cx.set_text(p, primary);
        let s = cx.item(ids::SECONDARY);
        cx.set_text(s, secondary);
        // The objective lines stand clear of their boxes' frames.
        for id in [p, s].into_iter().flatten() {
            cx.state.set_text_inset(id, Some(OBJECTIVE_INSET));
        }
        // The career's question form: no objectives, the crew lines and "Mission Summary"
        // higher.
        if self.career {
            for id in [
                ids::PRIMARY_HEADING,
                ids::PRIMARY,
                ids::SECONDARY_HEADING,
                ids::SECONDARY,
            ] {
                let item = cx.item(id);
                cx.show(item, false);
            }
            for id in [ids::CREW, ids::SUMMARY_HEADING] {
                cx.state
                    .set_offset(ItemId(id), Some((0.0, -CAREER_FORM_LIFT)));
            }
        }
        let exit = cx.item_by_text(strings::RETURN_TO_BASE, Some(ItemKind::Button));
        let label = match &self.dock {
            // The dock line on the layout's "Dock at" button.
            Some(dock) => dock.clone(),
            None => cx.string(strings::EXIT_TO_MENU).trim().to_string(),
        };
        cx.set_text(exit, label);
        let resume = cx.item_by_text(strings::CONTINUE, Some(ItemKind::Button));
        cx.show(resume, !self.model.ended);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(strings::CONTINUE) if !self.model.ended => {
                cx.emit(Action::ContinueMission);
                cx.emit(Action::ResumeGame);
                Nav::Pop
            }
            Some(strings::RETURN_TO_BASE) if self.dock.is_some() => {
                cx.emit(Action::EndPatrolAtPort);
                Nav::Pop
            }
            Some(strings::RETURN_TO_BASE) => self.exit(cx),
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if !self.model.ended {
            cx.emit(Action::ResumeGame);
            Nav::Pop
        } else {
            self.exit(cx)
        }
    }
}

impl Debrief {
    fn exit(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        cx.data.game_running = false;
        cx.data.mission_summary = None;
        cx.emit(Action::EndMission);
        Nav::Root(Box::new(MainMenu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::assets::{FontStore, TextureStore};
    use crate::placement::Viewport;
    use crate::screens::{FrontEndData, ScreenStack};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{ItemId, MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    /// The page's items as the stock layout places them (ids, kinds, strings; authored).
    const L: &str = "[Main groups and pages]\r\nGroupsNo=2\r\n1=20;Page final\r\n2=63;Page main\r\n\r\n\
        [G20 I1]\r\nType=1027\r\nItemID=0x20000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page final\r\n\
        [G20 I2]\r\nType=1029\r\nItemID=0x20000008\r\nParentID=0x20000000\r\nPos=50,635,800,20\r\nText=0\r\n\
        [G20 I3]\r\nType=1032\r\nItemID=0x20000003\r\nParentID=0x20000000\r\nPos=440,125,550,40\r\nText=575\r\n\
        [G20 I4]\r\nType=1032\r\nItemID=0x20000004\r\nParentID=0x20000000\r\nPos=440,77,550,40\r\nText=576\r\n\
        [G20 I5]\r\nType=1029\r\nItemID=0x20000001\r\nParentID=0x20000000\r\nPos=50,340,520,300\r\n\
        [G20 I6]\r\nType=1029\r\nItemID=0x20000002\r\nParentID=0x20000000\r\nPos=480,325,90,300\r\n\
        [G20 I7]\r\nType=1040\r\nItemID=0x27D50001\r\nParentID=0x20000000\r\nPos=50,580,520,85\r\n\
        [G20 I8]\r\nType=1040\r\nItemID=0x27D50002\r\nParentID=0x20000000\r\nPos=50,465,520,85\r\n\
        [G20 I9]\r\nType=1029\r\nItemID=0x20000020\r\nParentID=0x20000000\r\nPos=275,235,295,32\r\n\
        [G20 I10]\r\nType=1029\r\nItemID=0x20000005\r\nParentID=0x20000000\r\nPos=50,673,800,38\r\nText=544\r\n\
        [G20 I11]\r\nType=1029\r\nItemID=0x20000006\r\nParentID=0x20000000\r\nPos=50,603,520,24\r\nText=577\r\n\
        [G20 I12]\r\nType=1029\r\nItemID=0x20000010\r\nParentID=0x20000000\r\nPos=50,370,520,24\r\nText=584\r\n\
        [G63 I1]\r\nType=1027\r\nItemID=0x63000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G63 I2]\r\nType=1032\r\nItemID=0x63000009\r\nParentID=0x63000000\r\nPos=0,500,200,40\r\nText=71\r\n";

    const S: &[u8] =
        b"33= Mission completed\r\n71=EXIT GAME\r\n175=Exit To Menu \r\n575=Continue mission\r\n\
        576=Return to base\r\n560=U-Boat destroyed.\r\n561=U-Boat destroyed by collision.\r\n579=Incomplete\r\n580=Complete\r\n581=Failed\r\n\
        582=Mission ended|Allied tonnage sunk: |Axis tonnage sunk: \r\n583=%d|%d|%d|%d|%d|%d\r\n\
        513=%2d healthy, %2d wounded, %2d dead|%2d healthy, %2d wounded, %2d dead\r\n\
        544=MISSION RESULTS\r\n547=U-Boat returning to base.\r\n569=U-Boat lost.\r\n";

    fn ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(S),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn model(ended: bool) -> DebriefModel {
        DebriefModel {
            title: "Test".into(),
            accomplished: true,
            ended,
            objectives: vec![
                ("Sink it".into(), true, ObjectiveState::Complete),
                ("Spare time".into(), false, ObjectiveState::Incomplete),
            ],
            numbers: [5000, 0, 0, 1, 0, 0],
            crew: [(23, 0, 0), (22, 1, 0)],
            left: None,
            lost: None,
        }
    }

    #[test]
    fn fills_the_page_and_continues_or_exits() {
        let mut ui = ui();
        let data = FrontEndData {
            game_running: true,
            ..Default::default()
        };
        let mut s = ScreenStack::new(&mut ui, data, Box::new(Debrief::new(model(false))));
        assert_eq!(s.current(), "debriefing");
        let st = s.state().unwrap();
        // Accomplished: no headline of its own ("Mission completed" is not on this page),
        // the mission's title under it.
        assert_eq!(st.text(ItemId(ids::HEADLINE)), None);
        assert_eq!(st.text(ItemId(ids::TITLE)), Some("Test"));
        assert_eq!(st.text(ItemId(ids::VALUES)), Some("5000|0|0|1|0|0"));
        // The crew lines through string 513.
        assert_eq!(
            st.text(ItemId(ids::CREW)),
            Some("23 healthy,  0 wounded,  0 dead|22 healthy,  1 wounded,  0 dead")
        );
        assert!(st.is_visible(ItemId(ids::PRIMARY_HEADING)));
        assert_eq!(st.offset(ItemId(ids::CREW)), None);
        assert_eq!(st.text(ItemId(ids::PRIMARY)), Some("Sink it - Complete"));
        assert_eq!(
            st.text(ItemId(ids::SECONDARY)),
            Some("Spare time - Incomplete")
        );
        assert_eq!(st.text(ItemId(0x2000_0004)), Some("Exit To Menu"));
        assert!(st.is_visible(ItemId(0x2000_0003)));
        let vp = Viewport::new(1024, 768);
        s.draw(&mut ui, vp);
        let out = s
            .click_item(&mut ui, ItemId(0x2000_0004))
            .expect("on screen");
        assert!(!out.contains(&Action::ResumeGame));
        assert!(out.contains(&Action::EndMission));
        assert_eq!(s.current(), "main menu");
        assert!(!s.data.game_running);

        // EXIT GAME over a running mission opens its summary; Continue goes back.
        let data = FrontEndData {
            game_running: true,
            mission_summary: Some(model(false)),
            ..Default::default()
        };
        let mut s = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
        s.draw(&mut ui, vp);
        let exit = s
            .item_by_text(&ui, crate::screens::frontend::strings::EXIT)
            .expect("EXIT GAME");
        let out = s.click_item(&mut ui, exit).expect("on screen");
        assert!(!out.contains(&Action::Quit));
        assert_eq!(s.current(), "debriefing");
        s.draw(&mut ui, vp);
        let out = s
            .click_item(&mut ui, ItemId(0x2000_0003))
            .expect("Continue on screen");
        assert!(out.contains(&Action::ContinueMission) && out.contains(&Action::ResumeGame));
        assert_eq!(s.current(), "main menu");
        assert!(s.data.game_running);

        // A lost boat: no Continue; the line under the title names the loss.
        for (cause, line) in [
            (LostCause::Destroyed, "U-Boat destroyed."),
            (LostCause::Collision, "U-Boat destroyed by collision."),
        ] {
            let m = DebriefModel {
                lost: Some(cause),
                ..model(true)
            };
            let s = ScreenStack::new(&mut ui, FrontEndData::default(), Box::new(Debrief::new(m)));
            assert_eq!(s.state().unwrap().text(ItemId(ids::HEADLINE)), Some(line));
        }
        // The career's question form (the dock prompt): the dock line on the second button,
        // no objectives, the crew lines and "Mission Summary" 200 units higher.
        let s = ScreenStack::new(
            &mut ui,
            FrontEndData::default(),
            Box::new(Debrief::dock_prompt(model(false), "Dock at: Kiel".into())),
        );
        let st = s.state().unwrap();
        assert_eq!(st.text(ItemId(ids::DOCK_AT)), Some("Dock at: Kiel"));
        assert_eq!(
            st.text(ItemId(ids::HEADLINE)),
            Some("U-Boat returning to base.")
        );
        assert!(!st.is_visible(ItemId(ids::PRIMARY_HEADING)));
        assert!(!st.is_visible(ItemId(ids::PRIMARY)));
        assert_eq!(st.offset(ItemId(ids::CREW)), Some((0.0, -CAREER_FORM_LIFT)));
        assert_eq!(
            st.offset(ItemId(ids::SUMMARY_HEADING)),
            Some((0.0, -CAREER_FORM_LIFT))
        );
        // A mission left at sea outside a career: "U-Boat lost." whatever the way out.
        let s = ScreenStack::new(
            &mut ui,
            FrontEndData::default(),
            Box::new(Debrief::left(Some(model(false)), Leaving::Surrender, false)),
        );
        assert_eq!(
            s.state().unwrap().text(ItemId(ids::HEADLINE)),
            Some("U-Boat lost.")
        );
        let mut s = ScreenStack::new(
            &mut ui,
            FrontEndData::default(),
            Box::new(Debrief::new(model(true))),
        );
        assert!(!s.state().unwrap().is_visible(ItemId(0x2000_0003)));
        s.draw(&mut ui, vp);
        assert!(
            s.click_item(&mut ui, ItemId(0x2000_0003))
                .is_none_or(|a| !a.contains(&Action::ResumeGame))
        );
    }
}
