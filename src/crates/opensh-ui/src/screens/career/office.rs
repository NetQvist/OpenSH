use super::*;

/// Menu strings of the office's captain panel.
pub mod office_labels {
    /// `PLAYER'S RANK;BASE LOCATION` (first alternative).
    pub const RANK: u32 = 14;
    /// `FLOTILLA;CAPTAIN'S LOG` (first alternative).
    pub const FLOTILLA: u32 = 15;
    /// RENOWN.
    pub const RENOWN: u32 = 49;
    /// UBOAT.
    pub const UBOAT: u32 = 51;
}

/// The office (`Page career menu`): calendar, the captain's file, and the objects that
/// open the career screens (observed hotspots: the wall map MISSION, the desk LOGS, the
/// small desk UBOAT, the filing cabinets CREW, the radio OPTIONS, the door RETURN TO
/// MENU).
#[derive(Debug)]
pub struct CareerOffice {
    /// The career.
    pub career: SavedCareer,
    /// The office is the bottom screen (opened by the game after a patrol): Back goes to
    /// the main menu.
    pub root: bool,
}

impl CareerOffice {
    /// The office of `career`.
    pub fn new(career: SavedCareer, root: bool) -> Self {
        CareerOffice { career, root }
    }
}

impl Screen for CareerOffice {
    fn name(&self) -> &'static str {
        "career office"
    }

    fn cursor_tooltips(&self) -> bool {
        true
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["career menu"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again
            && let Some(path) = self.career.saved_path()
            && let Some(c) = read_saved(cx.data, path)
        {
            self.career = c;
        }
        let c = &self.career;
        let (y, m, d) = c.date;
        let set = |cx: &mut ScreenCtx<'_>, name: &str, text: String| {
            let id = cx.item_named(name);
            cx.set_text(id, text);
        };
        set(cx, "Year", y.to_string());
        set(cx, "Data", d.to_string());
        // The calendar's day counts up to the date as the office opens.
        if let Some(id) = cx.item_named("Data").filter(|_| !again) {
            cx.state.count_up(id, 1);
        }
        let month = cx.string(office_strings::JANUARY + m.clamp(1, 12) - 1);
        set(cx, "Month", month);
        let day = cx.string(office_strings::SUNDAY + weekday(y, m, d));
        set(cx, "DataOfWeek", day);
        let desc = format!(
            // A blank line between the pairs (observed panel).
            "{}|{}||{}|{}||{}|{:.2}||{}|{}||{}|{}",
            cx.string(strings::CAPTAIN),
            c.captain,
            cx.string(office_labels::RANK),
            rank_name(cx, c.rank),
            cx.string(office_labels::RENOWN),
            c.renown,
            cx.string(office_labels::UBOAT),
            c.boat,
            cx.string(office_labels::FLOTILLA),
            cx.string(c.flotilla_string),
        );
        set(cx, "Desc", desc);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        let named = |cx: &ScreenCtx<'_>, n: &str| cx.is_named(id, n);
        if named(cx, "Mission") {
            return match &self.career.next {
                Some(start) => Nav::Push(Box::new(PatrolStartPage {
                    start: start.clone(),
                    career: self.career.saved_path().map(Path::to_path_buf),
                })),
                None => {
                    cx.emit(Action::NotAvailable("patrol: the career is over"));
                    Nav::Stay
                }
            };
        }
        if named(cx, "Logs") {
            return Nav::Push(Box::new(LogsDesk {
                career: self.career.clone(),
            }));
        }
        if named(cx, "Options") {
            return Nav::Push(Box::new(SettingsMenu));
        }
        if named(cx, "Return") {
            return Nav::Root(Box::new(MainMenu));
        }
        if let Some(path) = self.career.saved_path().map(Path::to_path_buf) {
            if named(cx, "UBoat") {
                return Nav::Push(Box::new(super::super::career_desk::Dockyard::new(path)));
            }
            if named(cx, "Crew") {
                return Nav::Push(Box::new(super::super::career_desk::BarracksPage::new(path)));
            }
        }
        if named(cx, "UBoat") {
            return stub(cx, "uboat", "Uboat");
        }
        if named(cx, "Crew") {
            return stub(cx, "barracks", "barracks");
        }
        Nav::Stay
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        if self.root {
            Nav::Replace(Box::new(MainMenu))
        } else {
            Nav::Pop
        }
    }
}

/// A page shown as laid out (back returns).
pub(super) fn stub(cx: &mut ScreenCtx<'_>, name: &'static str, page: &'static str) -> Nav {
    cx.emit(Action::NotAvailable(name));
    Nav::Push(Box::new(Stub {
        name,
        pages: vec![page],
    }))
}

/// LOGS (`Page logs`, the desk close up; observed): the patrol history (the papers in the
/// middle), the career history, awards, personal files, U-boat aces and TRANSFER (the
/// telephone), filled through the game's [`super::super::career_desk::CareerDesk`] (without a
/// save or a desk they are shown as laid out).
#[derive(Debug)]
pub struct LogsDesk {
    /// The career.
    pub career: SavedCareer,
}

impl Screen for LogsDesk {
    fn name(&self) -> &'static str {
        "logs"
    }

    fn cursor_tooltips(&self) -> bool {
        true
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["logs"]
    }

    fn enter(&mut self, _cx: &mut ScreenCtx<'_>, _again: bool) {}

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        let named = |cx: &ScreenCtx<'_>, n: &str| cx.is_named(id, n);
        if named(cx, "Patrol") {
            return Nav::Push(Box::new(PatrolHistory::new(self.career.clone(), false)));
        }
        if let Some(path) = self.career.saved_path().map(Path::to_path_buf) {
            use super::super::career_desk::{LogPage, LogPageScreen};
            for (item, which) in [
                ("Career", LogPage::History),
                ("Transfer", LogPage::Transfer),
                ("PersonalFiles", LogPage::Files),
                ("UboatAcces", LogPage::Aces),
                ("Awards", LogPage::Awards),
            ] {
                if named(cx, item) {
                    return Nav::Push(Box::new(LogPageScreen::new(path, which)));
                }
            }
        }
        for (item, name, page) in [
            ("Career", "career history", "Page_CareerHist"),
            ("Transfer", "transfer", "Page_Transfer"),
            ("PersonalFiles", "personal files", "Page_PersFiles"),
            ("UboatAcces", "u-boat aces", "Page_UboatAces"),
            ("Awards", "awards", "Page_Awards"),
        ] {
            if named(cx, item) {
                return stub(cx, name, page);
            }
        }
        Nav::Stay
    }
}

/// OPTIONS of the office (`Page settings menu`, the radio; observed): Sound settings and
/// Video settings.
#[derive(Debug, Default)]
pub struct SettingsMenu;

impl Screen for SettingsMenu {
    fn name(&self) -> &'static str {
        "career options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "settings menu"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        if cx.is_named(id, "Videoconfig") {
            Nav::Push(Box::new(Video::default()))
        } else if cx.is_named(id, "Sound config") {
            Nav::Push(Box::new(Sound::default()))
        } else {
            Nav::Stay
        }
    }
}
