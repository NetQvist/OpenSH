//! The career flow: CAREER
//! opens the profiles page (`Page SetPlayerName`: the profiles list, Delete profile, a new
//! name and Accept), then the career page (`Page career new`: NEW CAREER / SAVED CAREER,
//! CONTINUE CAREER only when a career can go on), the new-career page (`Page career main`:
//! starting year, flotilla, their texts, Start), the office (`Page career menu`) of the new
//! career, whose wall map opens the patrol start page (`Page Campaign`: the patrol orders
//! sheet, realism, Start), which launches a campaign patrol from the flotilla's base
//! ([`Action::StartCareer`]).
//!
//! The choices ([`CareerStart`]) come from the game's career desk
//! ([`CareerDesk::starts`](super::career_desk::CareerDesk::starts), made from
//! `data/Cfg/Flotilla.cfg`, `notes/content/rules/flotillas.md`): the first
//! `NbStartingFlotilla` flotillas, their start entries with `Starting=Yes`, the boat of the
//! entry, the base in use in the start month with its departure point and heading, and the
//! first patrol's grid drawn from the first row of the month's patrol pool.
//!
//! Saved careers (written by the game, `opensh_campaign::save`, in `careers_dir`, read
//! and listed by the desk; the interface parses no save):
//! CONTINUE opens the newest career with orders in the office (`Page career menu`:
//! calendar, captain, rank, renown, boat, flotilla; the wall map opens the next patrol's
//! orders, the desk the logs `Page logs` with the patrol history `Page_patrolHist`, the
//! radio the settings menu, the door the main menu); SAVED CAREER lists them (`Page
//! LoadCareer`: load, delete). The barracks, U-boat, transfer, awards, personal files,
//! aces and career history pages are shown as laid out (stubs).

use std::path::{Path, PathBuf};

use opensh_formats::menu::{ItemId, ItemKind};

use super::career_desk::{career_desk, refuse};
use super::frontend::{MainMenu, Realism, Sound, Stub, Video, profile_line, profile_text, text_of};
use super::own;
use super::{Action, Dialog, FrontEndData, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::state::UiEvent;
use crate::tree::Rect;

mod history;
mod load;
mod new_career;
mod office;
mod profiles;
mod saved;
mod start;

pub use history::*;
pub use load::*;
pub use new_career::*;
pub use office::*;
pub use profiles::*;
pub use saved::*;
pub use start::*;

/// The CAREER page: NEW CAREER, SAVED CAREER, and CONTINUE CAREER when a saved career has
/// a next patrol (the observed first visit shows only the first two).
#[derive(Debug, Default)]
pub struct CareerMenu;

impl CareerMenu {
    fn to_continue(data: &FrontEndData) -> Option<SavedCareer> {
        saved_careers(data).into_iter().find(|c| c.next.is_some())
    }
}

impl Screen for CareerMenu {
    fn name(&self) -> &'static str {
        "career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "career new"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        let continue_ = cx.item_by_text(strings::CONTINUE, Some(ItemKind::Button));
        cx.show(continue_, Self::to_continue(cx.data).is_some());
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(strings::NEW) => Nav::Push(Box::new(NewCareer::default())),
            Some(strings::CONTINUE) => match Self::to_continue(cx.data) {
                Some(c) => Nav::Push(Box::new(CareerOffice::new(c, false))),
                None => {
                    cx.emit(Action::NotAvailable("continue: no saved career"));
                    Nav::Stay
                }
            },
            Some(strings::SAVED) => Nav::Push(Box::new(LoadCareerPage::default())),
            _ => Nav::Stay,
        }
    }
}

/// CAMPAIGN: the patrol orders of the chosen start, realism, Start.
#[derive(Debug)]
pub struct PatrolStartPage {
    /// The start.
    pub start: CareerStart,
    /// The saved career the patrol continues (`None`: a new career).
    pub career: Option<PathBuf>,
}

impl PatrolStartPage {
    fn show_realism(cx: &mut ScreenCtx<'_>) {
        let pct = cx.data.realism.percentage(&cx.data.settings.realism);
        let template = cx.string(strings::REALISM_FMT);
        let id = cx.item_named("Realism");
        cx.set_text(id, format(&template, &[Arg::from(pct)]));
    }
}

impl Screen for PatrolStartPage {
    fn name(&self) -> &'static str {
        "campaign"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Campaign"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::show_realism(cx);
        let s = &self.start;
        let (lon, lat) = s.departure_degrees();
        let departure = format(
            &cx.string(own::DEPARTURE),
            &[Arg::from(&dm(lon, 'E', 'W')), Arg::from(&dm(lat, 'N', 'S'))],
        );
        let base = cx
            .ui
            .strings
            .get(s.base_string)
            .filter(|b| !b.is_empty())
            .unwrap_or(&s.base_name)
            .to_string();
        let grid = s.grid.clone().unwrap_or_else(|| "-".into());
        let template = cx.string(strings::ORDERS);
        let text = format(
            &template,
            &[
                Arg::from(&s.boat),
                Arg::from(&departure),
                Arg::from(s.heading),
                Arg::from(&grid),
                Arg::from(&base),
                Arg::from(&base),
            ],
        );
        let orders = cx.item(ids::ORDERS);
        cx.set_text(orders, text);
        let done = cx.item(ids::DONE);
        cx.show(done, false);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        match text_of(cx, id) {
            Some(strings::CHANGE_REALISM) => Nav::Push(Box::new(Realism::default())),
            Some(strings::START) => {
                // A boat whose crew is too small or too large stays in base.
                let desk = career_desk(cx.data);
                if let Some((desk, path)) = desk.zip(self.career.as_deref())
                    && let Err(said) = desk.may_sail(path)
                {
                    return refuse(cx, &said);
                }
                cx.emit(Action::StartCareer(CareerLaunch {
                    start: self.start.clone(),
                    realism: cx.data.settings.realism,
                    career: self.career.clone(),
                    captain: cx.data.settings.profile.name.clone(),
                    language: cx.data.settings.languages.text.clone(),
                }));
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_projection_places_a_base_by_its_degrees() {
        let p = ChartProjection {
            lon: (700.0, 20.0),
            lat: (2500.0, -40.0),
        };
        assert_eq!(p.place(10.0, 54.0), (900.0, 340.0));
        assert_eq!(p.place(-5.0, 48.0), (600.0, 580.0));
    }

    #[test]
    fn chart_rows_sharing_width_move_up_off_the_row_below() {
        let row = |y: f32, x: (f32, f32)| ChartRow { at: (x.1, y), y, x };
        // Brest, Lorient, St. Nazaire close together; a far row keeps its place.
        let mut rows = [
            row(565.0, (430.0, 590.0)),
            row(605.0, (470.0, 630.0)),
            row(634.0, (495.0, 655.0)),
            row(600.0, (100.0, 200.0)),
        ];
        spread_rows(&mut rows, 36.0);
        assert_eq!(rows[2].y, 634.0, "the lowest stays");
        assert_eq!(rows[1].y, 598.0);
        assert_eq!(rows[0].y, 562.0);
        assert_eq!(rows[3].y, 600.0, "no shared width: unmoved");
    }

    fn start() -> CareerStart {
        CareerStart {
            year: 1939,
            month: 9,
            boat: "IIA".into(),
            class: "SSTypeIIA".into(),
            departure: (979_726.0, 6_426_436.0),
            grid: Some("AN47".into()),
            pool: vec!["AN47".into(), "AN16".into()],
            renown: 500.0,
            ..CareerStart::default()
        }
    }

    #[test]
    fn a_new_career_from_a_start() {
        let s = start();
        let drawn: std::collections::BTreeSet<String> = (0..32)
            .filter_map(|seed| {
                let mut st = s.clone();
                st.draw_grid(seed);
                st.grid
            })
            .collect();
        assert_eq!(drawn.into_iter().collect::<Vec<_>>(), vec!["AN16", "AN47"]);
        let office = SavedCareer::new_career(s.clone(), "Otto".into());
        assert_eq!((office.date, office.renown), ((1939, 9, 1), 500.0));
        assert!(office.saved_path().is_none() && office.next.is_some());
        let (lon, lat) = s.departure_degrees();
        assert!((lon - 8.164).abs() < 1e-3 && (lat - 53.554).abs() < 1e-3);
        assert_eq!(dm(8.164, 'E', 'W'), "8\u{b0} 09' E");
        assert_eq!(dm(-4.45, 'E', 'W'), "4\u{b0} 27' W");
    }

    #[test]
    fn weekdays() {
        // 1 September 1939 was a Friday, 29 September too.
        assert_eq!(weekday(1939, 9, 1), 5);
        assert_eq!(weekday(1939, 9, 29), 5);
        assert_eq!(weekday(1945, 5, 8), 2);
    }
}
