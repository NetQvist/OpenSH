//! The Naval Academy (`notes/observed/front-end-menus.md`, "Naval Academy"): the course
//! menu (`Page NavalAcademy`: five courses and the certificate) and the course page
//! (`Page Academy`: Training / Exam, View Tutorial, the paged technical manual, Start).
//!
//! The courses are the data's `data/NavalAcademy/<Course>/<Language>/<Title>/<Title>.mis`
//! (`notes/content/missions-and-misc.md`, "Naval Academy"), in the order of `Basic.cfg`
//! `[NAVAL_ACADEMY]` and the menu (strings 1350..1354). Start launches the course mission
//! like a single mission. Training and exam start the same mission; exam scoring and the
//! certificate results are not implemented (the certificate keeps "No exam yet"). The
//! tutorial videos are not played (no movie playback).

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::menu::{ItemId, ItemKind};
use opensh_vfs::Vfs;

use super::frontend::text_of;
use super::{Action, MissionLaunch, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::missions::{MissionEntry, language_folder, read_entry};
use crate::state::UiEvent;

/// The course folders under `data/NavalAcademy`, in menu order.
pub const COURSES: [&str; 5] = [
    "Navigation",
    "Naval Artillery",
    "Flak Artillery",
    "Torpedoes",
    "Convoy Attack",
];

/// Menu string of the first course button (Navigation; the others follow).
pub const COURSE_STRING: u32 = 1350;

/// Strings of the course page.
mod strings {
    /// No exam yet.
    pub const NO_EXAM: u32 = 1410;
    /// Results: %s.
    pub const RESULTS: u32 = 1425;
    /// Training.
    pub const TRAINING: u32 = 1420;
    /// Exam.
    pub const EXAM: u32 = 1421;
    /// View Tutorial.
    pub const TUTORIAL: u32 = 79;
    /// Previous.
    pub const PREVIOUS: u32 = 4021;
    /// Next.
    pub const NEXT: u32 = 4022;
    /// Start.
    pub const START: u32 = 4010;
    /// Select Mission (label of the unused mission list).
    pub const SELECT_MISSION: u32 = 1422;
}

/// Stock ids of the course page.
mod ids {
    /// The course name line.
    pub const NAME: u32 = 0x1900_0008;
    /// The manual text.
    pub const MANUAL_TEXT: u32 = 0x1900_0007;
    /// The mission list (unused by the stock flow).
    pub const MISSIONS: u32 = 0x1900_0005;
    /// The player's name on the certificate.
    pub const PLAYER: u32 = 0x0B00_000C;
}

/// One course of the academy.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Course {
    /// The folder name (`Navigation`, ...).
    pub folder: String,
    /// The course mission, if the data has one for the language (or English).
    pub mission: Option<MissionEntry>,
    /// Manual pages: a heading and its text (`|` line breaks).
    pub manual: Vec<String>,
}

/// The manual log's language suffix of a menu language code.
fn manual_suffix(lang: &str) -> &'static str {
    match lang.to_ascii_lowercase().as_str() {
        "de" | "ge" => "ge",
        "fr" => "fr",
        _ => "en",
    }
}

/// Splits a course manual (`[Log Entry n]` sections, `EntryText`) into pages: a short
/// entry without a full stop is a heading and starts a page; a page holds the heading and
/// at most two paragraphs (the observed panel: "Speed Control" and two paragraphs).
pub fn manual_pages(bytes: &[u8]) -> Vec<String> {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let mut pages: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for s in ini
        .sections
        .iter()
        .filter(|s| s.name.starts_with("Log Entry"))
    {
        let Some(text) = s.get("EntryText").map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let heading = text.len() <= 48 && !text.contains('.');
        match pages.last_mut() {
            _ if heading => pages.push((Some(text.to_string()), Vec::new())),
            Some((_, paras)) if paras.len() < 2 => paras.push(text.to_string()),
            _ => {
                let title = pages.last().and_then(|(h, _)| h.clone());
                pages.push((title, vec![text.to_string()]));
            }
        }
    }
    pages
        .into_iter()
        .filter(|(_, p)| !p.is_empty())
        .map(|(h, p)| {
            let body = p.join("||");
            match h {
                Some(h) => format!("{h}||{body}"),
                None => body,
            }
        })
        .collect()
}

/// Reads the course `index` (0..5) for a menu language: the mission of the language
/// folder (else English) and the manual pages.
pub fn load_course(vfs: &Vfs, index: usize, lang: &str) -> Course {
    let folder = COURSES.get(index).copied().unwrap_or(COURSES[0]);
    let base = format!("data/NavalAcademy/{folder}");
    let mission = [language_folder(lang), "English"]
        .into_iter()
        .find_map(|l| {
            vfs.files_in(&format!("{base}/{l}"))
                .into_iter()
                .find(|e| e.extension() == "mis")
                .map(|e| e.path.clone())
        })
        .and_then(|path| {
            let bytes = vfs
                .read(&path)
                .map_err(|e| tracing::warn!(%path, %e, "academy: course mission not read"))
                .ok()?;
            read_entry(folder, &path, &bytes)
        });
    let manual = [manual_suffix(lang), "en"]
        .into_iter()
        .find_map(|s| vfs.read(&format!("{base}/NavalAcademyManual_{s}.log")).ok())
        .map(|b| manual_pages(&b))
        .unwrap_or_default();
    Course {
        folder: folder.to_string(),
        mission,
        manual,
    }
}

/// The NAVAL ACADEMY menu: five courses and the certificate.
#[derive(Debug, Default)]
pub struct AcademyMenu;

impl Screen for AcademyMenu {
    fn name(&self) -> &'static str {
        "naval academy"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["NavalAcademy"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let p = &cx.data.settings.profile;
        let line = if p.rank.is_empty() {
            p.name.clone()
        } else {
            format!("{} {}", p.rank, p.name)
        };
        let player = cx.item(ids::PLAYER);
        cx.set_text(player, line);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(t) if (COURSE_STRING..COURSE_STRING + COURSES.len() as u32).contains(&t) => {
                Nav::Push(Box::new(AcademyCourse::new((t - COURSE_STRING) as usize)))
            }
            _ => Nav::Stay,
        }
    }
}

/// A course page: Training / Exam, View Tutorial, the technical manual, Start.
#[derive(Debug, Default)]
pub struct AcademyCourse {
    index: usize,
    course: Course,
    page: usize,
    exam: bool,
}

impl AcademyCourse {
    /// The page of course `index` (0 = Navigation).
    pub fn new(index: usize) -> Self {
        AcademyCourse {
            index,
            ..AcademyCourse::default()
        }
    }

    fn check(cx: &ScreenCtx<'_>, text: u32) -> Option<ItemId> {
        cx.item_by_text(text, Some(ItemKind::CheckBox))
    }

    fn show_mode(&self, cx: &mut ScreenCtx<'_>) {
        if let Some(t) = Self::check(cx, strings::TRAINING) {
            cx.state.set_selected(t, !self.exam);
        }
        if let Some(e) = Self::check(cx, strings::EXAM) {
            cx.state.set_selected(e, self.exam);
        }
    }

    fn show_page(&self, cx: &mut ScreenCtx<'_>) {
        let text = self
            .course
            .manual
            .get(self.page)
            .cloned()
            .unwrap_or_default();
        let id = cx.item(ids::MANUAL_TEXT);
        cx.set_text(id, text);
        let n = self.course.manual.len();
        let prev = cx.item_by_text(strings::PREVIOUS, Some(ItemKind::Button));
        cx.show(prev, self.page > 0);
        let next = cx.item_by_text(strings::NEXT, Some(ItemKind::Button));
        cx.show(next, self.page + 1 < n);
    }
}

impl Screen for AcademyCourse {
    fn name(&self) -> &'static str {
        "academy course"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Academy"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again {
            return;
        }
        let lang = cx.data.settings.languages.text.clone();
        self.course = load_course(&cx.ui.vfs, self.index, &lang);
        let name = cx.string(COURSE_STRING + self.index as u32);
        let title = cx.item(ids::NAME);
        cx.set_text(title, name);
        let results = cx.items_named("Results").first().copied();
        let template = cx.string(strings::RESULTS);
        let none = cx.string(strings::NO_EXAM);
        cx.set_text(results, format(&template, &[Arg::from(&none)]));
        // The mission list and its label are not used by the observed course page.
        let list = cx.item(ids::MISSIONS);
        cx.show(list, false);
        let label = cx.item_by_text(strings::SELECT_MISSION, None);
        cx.show(label, false);
        self.show_mode(cx);
        self.page = 0;
        self.show_page(cx);
        if self.course.mission.is_none() {
            tracing::warn!(
                course = self.course.folder,
                "academy: no course mission in the data"
            );
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let id = match *event {
            UiEvent::Clicked(id) | UiEvent::Toggled(id, _) => id,
            _ => return Nav::Stay,
        };
        match text_of(cx, id) {
            Some(strings::TRAINING) => {
                self.exam = false;
                self.show_mode(cx);
            }
            Some(strings::EXAM) => {
                self.exam = true;
                self.show_mode(cx);
            }
            Some(strings::PREVIOUS) => {
                self.page = self.page.saturating_sub(1);
                self.show_page(cx);
            }
            Some(strings::NEXT) => {
                if self.page + 1 < self.course.manual.len() {
                    self.page += 1;
                }
                self.show_page(cx);
            }
            Some(strings::TUTORIAL) => cx.emit(Action::NotAvailable("academy tutorial video")),
            Some(strings::START) => match self.course.mission.clone() {
                Some(mission) => {
                    tracing::info!(
                        course = self.course.folder,
                        exam = self.exam,
                        "academy: start (exam scoring not implemented)"
                    );
                    cx.emit(Action::StartMission(MissionLaunch {
                        mission,
                        boat: None,
                        realism: cx.data.settings.realism,
                    }));
                }
                None => cx.emit(Action::NotAvailable("academy course without a mission")),
            },
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_pages_group_headings_and_paragraphs() {
        let log = b"[Log Entry 0]\r\nType=0\r\nEntryText=Speed Control\r\n\r\n\
            [Log Entry 1]\r\nType=0\r\nEntryText=First paragraph.\r\n\
            [Log Entry 2]\r\nType=0\r\nEntryText=Second paragraph.\r\n\
            [Log Entry 3]\r\nType=0\r\nEntryText=Third paragraph.\r\n\
            [Log Entry 4]\r\nType=0\r\nEntryText=Direction Control\r\n\
            [Log Entry 5]\r\nType=0\r\nEntryText=Turn it.\r\n";
        let p = manual_pages(log);
        assert_eq!(
            p,
            vec![
                "Speed Control||First paragraph.||Second paragraph.".to_string(),
                "Speed Control||Third paragraph.".to_string(),
                "Direction Control||Turn it.".to_string(),
            ]
        );
        assert_eq!(manual_suffix("de"), "ge");
        assert_eq!(manual_suffix("xx"), "en");
    }
}
