//! The career set-up (`notes/observed/career-menus.md`): the career page (`Page career
//! new`: CONTINUE / SAVED / NEW CAREER), the new-career page (`Page career main`: starting
//! year, flotilla, their texts, Start) and the patrol start page (`Page Campaign`: the
//! patrol orders sheet, realism, Start), which launches a campaign patrol from the
//! flotilla's base ([`Action::StartCareer`]).
//!
//! The choices come from `data/Cfg/Flotilla.cfg` (`notes/content/rules-flotillas.md`): the
//! first `NbStartingFlotilla` flotillas, their start entries with `Starting=Yes`, the boat
//! of the entry (type and version names from `Basic.cfg` `[SUBMARINE<n>]`), the base in use
//! in the start month with its departure point and heading, and the first grid of the
//! month's patrol pool. Saved careers, the office and its screens (barracks, U-boat,
//! logs), renown and the patrol objectives are not implemented.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::menu::ItemKind;
use opensh_vfs::Vfs;

use super::frontend::{Realism, profile_line, text_of};
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::state::UiEvent;

/// Month key prefixes of the patrol grid pools.
const MONTH_KEYS: [&str; 12] = [
    "Jan", "Febr", "March", "April", "May", "June", "July", "Aug", "Sept", "Oct", "Nov", "Dec",
];

/// Menu strings of the career pages.
pub mod strings {
    /// CONTINUE CAREER.
    pub const CONTINUE: u32 = 899;
    /// NEW CAREER.
    pub const NEW: u32 = 900;
    /// SAVED CAREER.
    pub const SAVED: u32 = 901;
    /// Captain (label of the name box).
    pub const CAPTAIN: u32 = 200;
    /// Difficulty (label of the unused selector).
    pub const DIFFICULTY: u32 = 203;
    /// First year text (1939; the next years follow).
    pub const YEAR_TEXT: u32 = 260;
    /// First flotilla history (flotilla 0; the others follow).
    pub const FLOTILLA_TEXT: u32 = 270;
    /// The patrol orders template (type, departure, heading, grid, base, return base).
    pub const ORDERS: u32 = 46;
    /// Start.
    pub const START: u32 = 4010;
    /// Change Realism.
    pub const CHANGE_REALISM: u32 = 1968;
    /// Realism %d%%.
    pub const REALISM_FMT: u32 = 1969;
}

/// Stock ids of the new-career page.
mod ids {
    pub const YEAR: u32 = 0x6400_0009;
    pub const FLOTILLA: u32 = 0x6400_0012;
    pub const DIFFICULTY: u32 = 0x6400_0013;
    pub const NAME_BOX: u32 = 0x6400_0006;
    pub const PROFILE: u32 = 0x6400_0010;
    /// The patrol page's orders sheet.
    pub const ORDERS: u32 = 0x1800_0003;
    /// The patrol page's "Mission completed" button.
    pub const DONE: u32 = 0x1800_0007;
}

/// A selectable career start: a flotilla's dated entry with its boat and base.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CareerStart {
    /// Flotilla index in `Flotilla.cfg`.
    pub flotilla: usize,
    /// Menu string of the flotilla name (`Flotilla<F>`).
    pub flotilla_string: u32,
    /// Start entry index of the flotilla.
    pub entry: usize,
    /// Start year and month.
    pub year: i32,
    /// 1..12.
    pub month: u32,
    /// The boat's version name (`IIA`, `VIIC/41`).
    pub boat: String,
    /// The boat's unit class (`SSTypeIIA`; versions share their type's class).
    pub class: String,
    /// Menu string of the base (`Base<F>_<B>`), and its name in the file.
    pub base_string: u32,
    /// The base name of the file (fallback).
    pub base_name: String,
    /// Departure point in mission metres (longitude, latitude axes).
    pub departure: (f64, f64),
    /// Departure heading (degrees).
    pub heading: f64,
    /// The first grid of the month's patrol pool, if any.
    pub grid: Option<String>,
    /// Starting renown.
    pub renown: f64,
}

impl CareerStart {
    /// Departure longitude and latitude in degrees (the mission grid has 120 km per
    /// degree on both axes, `notes/content/rules-flotillas.md`).
    pub fn departure_degrees(&self) -> (f64, f64) {
        (self.departure.0 / 120_000.0, self.departure.1 / 120_000.0)
    }
}

/// A career launch: the start and the realism switches.
#[derive(Debug, Clone, PartialEq)]
pub struct CareerLaunch {
    /// The chosen start.
    pub start: CareerStart,
    /// Realism switches in effect.
    pub realism: [bool; crate::settings::REALISM_OPTIONS],
}

/// The value before a `;` comment.
fn value<'a>(s: &'a Section, key: &str) -> Option<&'a str> {
    s.get(key)
        .map(|v| v.split(';').next().unwrap_or(v).trim())
        .filter(|v| !v.is_empty())
}

fn num(s: &Section, key: &str) -> Option<f64> {
    value(s, key)?.parse().ok()
}

/// Boat version names by type and version (`Basic.cfg` `[SUBMARINE<t>] Name<v>`).
pub fn boat_names(basic: &Ini) -> Vec<Vec<String>> {
    (0..8)
        .map_while(|t| basic.section(&format!("SUBMARINE{t}")))
        .map(|s| {
            (0..16)
                .map_while(|v| value(s, &format!("Name{v}")).map(str::to_string))
                .collect()
        })
        .collect()
}

/// The unit class of a version name: `VIIC/41` → `SSTypeVIIC`.
pub fn class_of(version: &str) -> String {
    format!(
        "SSType{}",
        version.split('/').next().unwrap_or(version).trim()
    )
}

/// The selectable starts of `Flotilla.cfg`, in file order.
pub fn career_starts(flotilla: &Ini, names: &[Vec<String>]) -> Vec<CareerStart> {
    let Some(s) = flotilla.section("Flotilla") else {
        return Vec::new();
    };
    let n = num(s, "NbStartingFlotilla")
        .or_else(|| num(s, "NbFlotilla"))
        .unwrap_or(0.0) as usize;
    let mut out = Vec::new();
    for f in 0..n.min(64) {
        let dates = num(s, &format!("NbDate{f}")).unwrap_or(0.0) as usize;
        for d in 0..dates.min(64) {
            let starting =
                value(s, &format!("Starting{f}{d}")).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
            let (Some(year), Some(month)) = (
                num(s, &format!("Date{f}{d}")),
                num(s, &format!("Month{f}{d}")),
            ) else {
                continue;
            };
            if !starting {
                continue;
            }
            let (year, month) = (year as i32, (month as u32).clamp(1, 12));
            let t = num(s, &format!("TypeSub{f}{d}")).unwrap_or(0.0) as usize;
            let v = num(s, &format!("VersionSub{f}{d}")).unwrap_or(0.0) as usize;
            let boat = names
                .get(t)
                .and_then(|vs| vs.get(v))
                .cloned()
                .unwrap_or_else(|| "VIIC".to_string());
            // The base in use in the start month (else the first).
            let bases = num(s, &format!("NbBases{f}")).unwrap_or(1.0).max(1.0) as usize;
            let in_use = |b: usize| {
                let ym = |k: usize| {
                    Some(
                        num(s, &format!("Date{f}_{b}_{k}"))? as i32 * 12
                            + num(s, &format!("Month{f}_{b}_{k}"))? as i32,
                    )
                };
                let now = year * 12 + month as i32;
                matches!((ym(0), ym(1)), (Some(a), Some(z)) if a <= now && now <= z)
            };
            let b = (0..bases.min(16)).find(|&b| in_use(b)).unwrap_or(0);
            let base = s.get(&format!("Base{f}_{b}")).unwrap_or("");
            let (base_id, base_name) = base.split_once(';').unwrap_or(("0", base));
            let grid = value(s, &format!("{}{f}{d}00", MONTH_KEYS[month as usize - 1]))
                .filter(|g| *g != "0")
                .map(str::to_string);
            out.push(CareerStart {
                flotilla: f,
                flotilla_string: num(s, &format!("Flotilla{f}")).unwrap_or(0.0) as u32,
                entry: d,
                year,
                month,
                class: class_of(&boat),
                boat,
                base_string: base_id.trim().parse().unwrap_or(0),
                base_name: base_name.trim().to_string(),
                departure: (
                    num(s, &format!("DeparturePointLong{f}_{b}")).unwrap_or(0.0),
                    num(s, &format!("DeparturePointLat{f}_{b}")).unwrap_or(0.0),
                ),
                heading: num(s, &format!("Heading{f}_{b}")).unwrap_or(0.0),
                grid,
                renown: num(s, &format!("PlayerStartRenown{f}{d}")).unwrap_or(0.0),
            });
        }
    }
    out
}

/// Loads the starts of a data set (empty without `Flotilla.cfg`).
pub fn load_starts(vfs: &Vfs) -> Vec<CareerStart> {
    let read = |p: &str| {
        vfs.read(p)
            .map(|b| Ini::parse(&b, Comments::LineOnly))
            .map_err(|e| tracing::warn!(path = p, %e, "career: not read"))
            .ok()
    };
    let (Some(flotilla), Some(basic)) = (read("data/Cfg/Flotilla.cfg"), read("data/Cfg/Basic.cfg"))
    else {
        return Vec::new();
    };
    career_starts(&flotilla, &boat_names(&basic))
}

/// A position in degrees and minutes: `8° 09' E`.
fn dm(v: f64, pos: char, neg: char) -> String {
    let a = v.abs();
    let d = a.trunc();
    // Minutes cut, not rounded: 8.164° shows as 8° 09' (observed departure point).
    let m = ((a - d) * 60.0).floor().min(59.0);
    format!("{d:.0}\u{b0} {m:02.0}' {}", if v < 0.0 { neg } else { pos })
}

/// The CAREER page: continue, saved, new career.
#[derive(Debug, Default)]
pub struct CareerMenu;

impl Screen for CareerMenu {
    fn name(&self) -> &'static str {
        "career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "career new"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(strings::NEW) => Nav::Push(Box::new(NewCareer::default())),
            Some(strings::CONTINUE) | Some(strings::SAVED) => {
                cx.emit(Action::NotAvailable("saved careers"));
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }
}

/// NEW CAREER: starting year and flotilla with their texts, Start.
#[derive(Debug, Default)]
pub struct NewCareer {
    starts: Vec<CareerStart>,
    years: Vec<i32>,
    year: usize,
    /// Starts of the chosen year (indexes into `starts`).
    shown: Vec<usize>,
    flotilla: usize,
}

impl NewCareer {
    /// The start chosen now.
    pub fn chosen(&self) -> Option<&CareerStart> {
        self.shown
            .get(self.flotilla)
            .and_then(|&i| self.starts.get(i))
    }

    fn show_year(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(&year) = self.years.get(self.year) else {
            return;
        };
        let first = self.years.first().copied().unwrap_or(year);
        let info = cx.items_named("InfoYear").first().copied();
        let text = cx
            .ui
            .strings
            .get(strings::YEAR_TEXT + (year - first).max(0) as u32);
        cx.set_text(info, text.unwrap_or("").to_string());
        if let Some(i) = info {
            cx.state.set_scroll(i, 0);
        }
        // One start per flotilla in this year (its first entry of the year).
        self.shown.clear();
        for (i, s) in self.starts.iter().enumerate() {
            if s.year == year
                && !self
                    .shown
                    .iter()
                    .any(|&j| self.starts[j].flotilla == s.flotilla)
            {
                self.shown.push(i);
            }
        }
        if let Some(list) = cx.item(ids::FLOTILLA) {
            let rows = self
                .shown
                .iter()
                .map(|&i| cx.string(self.starts[i].flotilla_string))
                .collect();
            cx.state.set_rows(list, rows);
            self.flotilla = self.flotilla.min(self.shown.len().saturating_sub(1));
            cx.state.select_row(list, Some(self.flotilla), 1);
        }
        self.show_flotilla(cx);
    }

    fn show_flotilla(&self, cx: &mut ScreenCtx<'_>) {
        let info = cx.items_named("InfoFlotilla").first().copied();
        let text = self
            .chosen()
            .map(|s| {
                cx.ui
                    .strings
                    .get(strings::FLOTILLA_TEXT + s.flotilla as u32)
                    .unwrap_or("")
                    .to_string()
            })
            .unwrap_or_default();
        cx.set_text(info, text);
        if let Some(i) = info {
            cx.state.set_scroll(i, 0);
        }
    }
}

impl Screen for NewCareer {
    fn name(&self) -> &'static str {
        "new career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["career main"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again {
            return;
        }
        let p = &cx.data.settings.profile;
        let line = if p.rank.is_empty() {
            p.name.clone()
        } else {
            format!("{}: {}", p.rank, p.name)
        };
        let profile = cx.item(ids::PROFILE);
        cx.set_text(profile, line);
        // The captain's name box and the difficulty selector belong to other variants of
        // the page (the observed set-up shows year and flotilla only).
        for id in [ids::NAME_BOX, ids::DIFFICULTY] {
            let i = cx.item(id);
            cx.show(i, false);
        }
        for t in [strings::CAPTAIN, strings::DIFFICULTY] {
            let i = cx.item_by_text(t, Some(ItemKind::Button));
            cx.show(i, false);
        }
        // Base labels, flotilla labels and markers on the chart are placed by the original
        // at run time; not drawn (ours).
        for n in [
            "Base1", "Base2", "Base3", "Base4", "Base5", "Base6", "Base7", "Base8",
        ]
        .into_iter()
        .chain(["Fl1", "Fl2", "Fl3", "Fl4", "Fl5", "Fl6", "Fl7", "Fl8"])
        .chain([
            "Sub1", "Sub2", "Sub3", "Sub4", "Sub5", "Sub6", "Sub7", "Sub8",
        ]) {
            for id in cx.items_named(n) {
                cx.state.set_visible(id, false);
            }
        }
        self.starts = load_starts(&cx.ui.vfs);
        self.years = self.starts.iter().map(|s| s.year).collect();
        self.years.sort_unstable();
        self.years.dedup();
        tracing::info!(
            "career: {} starts in {} years",
            self.starts.len(),
            self.years.len()
        );
        if let Some(list) = cx.item(ids::YEAR) {
            let rows = self.years.iter().map(|y| y.to_string()).collect();
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (!self.years.is_empty()).then_some(0), 1);
        }
        self.year = 0;
        self.flotilla = 0;
        self.show_year(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == cx.item(ids::YEAR) => {
                self.year = row.min(self.years.len().saturating_sub(1));
                self.flotilla = 0;
                self.show_year(cx);
                Nav::Stay
            }
            UiEvent::Selected { item, row } if Some(item) == cx.item(ids::FLOTILLA) => {
                self.flotilla = row.min(self.shown.len().saturating_sub(1));
                self.show_flotilla(cx);
                Nav::Stay
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::START) => {
                match self.chosen() {
                    Some(s) => Nav::Push(Box::new(PatrolStartPage { start: s.clone() })),
                    None => {
                        cx.emit(Action::NotAvailable("career without flotilla data"));
                        Nav::Stay
                    }
                }
            }
            _ => Nav::Stay,
        }
    }
}

/// CAMPAIGN: the patrol orders of the chosen start, realism, Start.
#[derive(Debug)]
pub struct PatrolStartPage {
    /// The start.
    pub start: CareerStart,
}

impl PatrolStartPage {
    fn show_realism(cx: &mut ScreenCtx<'_>) {
        let pct = cx.data.realism.percentage(&cx.data.settings.realism);
        let template = cx.string(strings::REALISM_FMT);
        let id = cx.items_named("Realism").first().copied();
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
        let departure = format!("Long {}, Lat {}", dm(lon, 'E', 'W'), dm(lat, 'N', 'S'));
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
                cx.emit(Action::StartCareer(CareerLaunch {
                    start: self.start.clone(),
                    realism: cx.data.settings.realism,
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

    const BASIC: &str = "[SUBMARINE0]\r\nName0=IIA\r\nName1=IID\r\n[SUBMARINE1]\r\nName0=VIIB\r\n\
        Name1=VIIC\r\nName2=VIIC/41\r\n";
    const FLOTILLA: &str = "[Flotilla]\r\nNbFlotilla=2\r\nNbStartingFlotilla=1\r\n\
        Flotilla0=902\r\nNbDate0=2\r\nNbBases0=2\r\nBase0_0=752;Home\r\nDate0_0_0=1939\r\n\
        Month0_0_0=6\r\nDate0_0_1=1940\r\nMonth0_0_1=7\r\nDeparturePointLong0_0=979726.0\r\n\
        DeparturePointLat0_0=6426436.0\r\nHeading0_0=65.99\r\nBase0_1=751;Away\r\n\
        Date0_1_0=1940\r\nMonth0_1_0=8\r\nDate0_1_1=1944\r\nMonth0_1_1=9\r\n\
        DeparturePointLong0_1=-534234.0\r\nDeparturePointLat0_1=5805791.0\r\nHeading0_1=180\r\n\
        Date00=1939\r\nMonth00=9\r\nStarting00=Yes\r\nTypeSub00=0; IIA\r\nVersionSub00=0\r\n\
        PlayerStartRenown00=500\r\nSept0000=AN47\r\n\
        Date01=1941\r\nMonth01=3\r\nStarting01=Yes\r\nTypeSub01=1; VIIC\r\nVersionSub01=2\r\n\
        March0100=0\r\n\
        Flotilla1=903\r\nNbDate1=1\r\nDate10=1939\r\nMonth10=9\r\nStarting10=Yes\r\n";

    #[test]
    fn starts_from_the_flotilla_table() {
        let basic = Ini::parse(BASIC.as_bytes(), Comments::LineOnly);
        let fl = Ini::parse(FLOTILLA.as_bytes(), Comments::LineOnly);
        let s = career_starts(&fl, &boat_names(&basic));
        assert_eq!(s.len(), 2, "only the starting flotilla");
        assert_eq!((s[0].year, s[0].month), (1939, 9));
        assert_eq!(
            (s[0].boat.as_str(), s[0].class.as_str()),
            ("IIA", "SSTypeIIA")
        );
        assert_eq!((s[0].base_string, s[0].base_name.as_str()), (752, "Home"));
        assert_eq!(s[0].grid.as_deref(), Some("AN47"));
        assert_eq!(s[0].renown, 500.0);
        let (lon, lat) = s[0].departure_degrees();
        assert!((lon - 8.164).abs() < 1e-3 && (lat - 53.554).abs() < 1e-3);
        assert_eq!(s[1].base_name, "Away", "1941 uses the second base");
        assert_eq!(
            (s[1].boat.as_str(), s[1].class.as_str()),
            ("VIIC/41", "SSTypeVIIC")
        );
        assert_eq!(s[1].grid, None);
        assert_eq!(dm(8.164, 'E', 'W'), "8\u{b0} 09' E");
        assert_eq!(dm(-4.45, 'E', 'W'), "4\u{b0} 27' W");
    }
}
