//! The career flow as observed (`notes/observed/career/career.md`, `notes/observed/career/career-menus.md`): CAREER
//! opens the profiles page (`Page SetPlayerName`: the profiles list, Delete profile, a new
//! name and Accept), then the career page (`Page career new`: NEW CAREER / SAVED CAREER,
//! CONTINUE CAREER only when a career can go on), the new-career page (`Page career main`:
//! starting year, flotilla, their texts, Start), the office (`Page career menu`) of the new
//! career, whose wall map opens the patrol start page (`Page Campaign`: the patrol orders
//! sheet, realism, Start), which launches a campaign patrol from the flotilla's base
//! ([`Action::StartCareer`]).
//!
//! The choices come from `data/Cfg/Flotilla.cfg` (`notes/content/rules/flotillas.md`): the
//! first `NbStartingFlotilla` flotillas, their start entries with `Starting=Yes`, the boat
//! of the entry (type and version names from `Basic.cfg` `[SUBMARINE<n>]`), the base in use
//! in the start month with its departure point and heading, and the first patrol's grid
//! drawn from the first row of the month's patrol pool.
//!
//! Saved careers (written by the game, `opensh_campaign::save`, in [`careers_dir`]):
//! CONTINUE opens the newest career with orders in the office (`Page career menu`:
//! calendar, captain, rank, renown, boat, flotilla; the wall map opens the next patrol's
//! orders, the desk the logs `Page logs` with the patrol history `Page_patrolHist`, the
//! radio the settings menu, the door the main menu); SAVED CAREER lists them (`Page
//! LoadCareer`: load, delete). The barracks, U-boat, transfer, awards, personal files,
//! aces and career history pages are shown as laid out (stubs).

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::menu::ItemKind;
use opensh_vfs::Vfs;

use super::frontend::{MainMenu, Realism, Sound, Stub, Video, profile_line, profile_text, text_of};
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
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
    /// The first patrol's grid (drawn from [`CareerStart::pool`] for a new career).
    pub grid: Option<String>,
    /// The first row of the start month's patrol pool (the first patrol's choices).
    pub pool: Vec<String>,
    /// Starting renown.
    pub renown: f64,
}

impl CareerStart {
    /// Draws the first patrol's grid from the pool's first row (observed: two new careers
    /// with the same start got the row's first and last grid).
    pub fn draw_grid(&mut self, seed: u64) {
        if !self.pool.is_empty() {
            // SplitMix64 step: an even pick from any seed.
            let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            self.grid = Some(self.pool[(z % self.pool.len() as u64) as usize].clone());
        }
    }

    /// Departure longitude and latitude in degrees (the mission grid has 120 km per
    /// degree on both axes, `notes/content/rules/flotillas.md`).
    pub fn departure_degrees(&self) -> (f64, f64) {
        (self.departure.0 / 120_000.0, self.departure.1 / 120_000.0)
    }
}

/// A career launch: the start and the realism switches.
#[derive(Debug, Clone, PartialEq)]
pub struct CareerLaunch {
    /// The chosen start (a new career), or the next orders of a saved one.
    pub start: CareerStart,
    /// Realism switches in effect.
    pub realism: [bool; crate::settings::REALISM_OPTIONS],
    /// The save file of the career the patrol belongs to (`None`: a new career).
    pub career: Option<PathBuf>,
    /// The captain's name (the profile's) for a new career.
    pub captain: String,
    /// Text language (for the headquarters radio messages).
    pub language: String,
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
            let pool: Vec<String> = (0..8)
                .filter_map(|i| value(s, &format!("{}{f}{d}0{i}", MONTH_KEYS[month as usize - 1])))
                .filter(|g| *g != "0")
                .map(str::to_string)
                .collect();
            let grid = pool.first().cloned();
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
                pool,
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

/// A seed for a new career's draws (the clock and a counter: two careers made in the same
/// run differ).
fn fresh_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    t ^ COUNT
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// A position in degrees and minutes: `8° 09' E`.
fn dm(v: f64, pos: char, neg: char) -> String {
    let a = v.abs();
    let d = a.trunc();
    // Minutes cut, not rounded: 8.164° shows as 8° 09' (observed departure point).
    let m = ((a - d) * 60.0).floor().min(59.0);
    format!("{d:.0}\u{b0} {m:02.0}' {}", if v < 0.0 { neg } else { pos })
}

/// Menu strings of the profiles page.
pub mod profile_strings {
    /// Profiles list (label).
    pub const LIST: u32 = 154;
    /// Delete profile.
    pub const DELETE: u32 = 156;
    /// Enter new profile (label).
    pub const NEW: u32 = 206;
    /// Accept.
    pub const ACCEPT: u32 = 212;
}

/// Stock ids of the profiles page (`Page SetPlayerName`).
mod profile_ids {
    /// The profiles list.
    pub const LIST: u32 = 0x6500_000A;
    /// The name box.
    pub const NAME: u32 = 0x6500_0002;
    /// An unlabelled button (string 155 is empty).
    pub const EMPTY: u32 = 0x6500_0004;
}

/// Longest profile name kept.
const PROFILE_NAME_MAX: usize = 24;

/// PROFILES (`Page SetPlayerName`, opened by CAREER; observed): the profiles list, Delete
/// profile, Enter new profile with Accept. Accept makes the typed name the current profile
/// (adding it to the list) and opens the career page; a row of the list puts its name in
/// the box. The profiles live in the settings file (`[Profile] Names`).
#[derive(Debug, Default)]
pub struct Profiles {
    selected: usize,
}

impl Profiles {
    fn names(cx: &ScreenCtx<'_>) -> Vec<String> {
        let p = &cx.data.settings.profile;
        let mut names = p.names.clone();
        if !p.name.is_empty() && !names.contains(&p.name) {
            names.push(p.name.clone());
        }
        names
    }

    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        let names = Self::names(cx);
        let current = &cx.data.settings.profile.name;
        self.selected = names.iter().position(|n| n == current).unwrap_or(0);
        let n = names.len();
        if let Some(list) = cx.item(profile_ids::LIST) {
            cx.state.set_rows(list, names.clone());
            cx.state
                .select_row(list, (n > 0).then_some(self.selected), 1);
        }
        let name = names.get(self.selected).cloned().unwrap_or_default();
        let edit = cx.item(profile_ids::NAME);
        cx.set_text(edit, name);
        profile_line(cx);
    }

    /// Makes `name` the current profile (added to the list) and saves the settings.
    fn choose(cx: &mut ScreenCtx<'_>, name: &str) {
        let p = &mut cx.data.settings.profile;
        if p.name != name {
            // Another captain: the first rank until a career promotes him (ours).
            p.rank.clear();
        }
        p.name = name.to_string();
        if !p.names.iter().any(|n| n == name) {
            p.names.push(name.to_string());
        }
        cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
    }

    fn accept(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let typed = cx
            .item(profile_ids::NAME)
            .and_then(|id| cx.state.text(id))
            .unwrap_or("")
            .replace(['|', '\r', '\n'], " ");
        let name: String = typed.trim().chars().take(PROFILE_NAME_MAX).collect();
        if name.is_empty() {
            return Nav::Stay;
        }
        Self::choose(cx, &name);
        Nav::Push(Box::new(CareerMenu))
    }
}

impl Screen for Profiles {
    fn name(&self) -> &'static str {
        "profiles"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "SetPlayerName"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let empty = cx.item(profile_ids::EMPTY);
        cx.show(empty, false);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == cx.item(profile_ids::LIST) => {
                let names = Self::names(cx);
                if let Some(n) = names.get(row) {
                    self.selected = row;
                    let edit = cx.item(profile_ids::NAME);
                    cx.set_text(edit, n.clone());
                }
                Nav::Stay
            }
            UiEvent::TextSubmitted(id) if Some(id) == cx.item(profile_ids::NAME) => self.accept(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(profile_strings::ACCEPT) => self.accept(cx),
                Some(profile_strings::DELETE) if !Self::names(cx).is_empty() => Nav::Ask(Dialog {
                    tag: "delete profile",
                    title: cx.string(profile_strings::DELETE),
                    text: cx.string(office_strings::SURE),
                    buttons: vec![
                        cx.string(super::frontend::strings::YES),
                        cx.string(super::frontend::strings::NO),
                    ],
                }),
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete profile" && button == 0 {
            let names = Self::names(cx);
            if let Some(gone) = names.get(self.selected).cloned() {
                let p = &mut cx.data.settings.profile;
                p.names.retain(|n| *n != gone);
                if p.name == gone {
                    p.name = p.names.first().cloned().unwrap_or_default();
                    p.rank.clear();
                }
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                self.list(cx);
            }
        }
        Nav::Stay
    }
}

/// The CAREER page: NEW CAREER, SAVED CAREER, and CONTINUE CAREER when a saved career has
/// a next patrol (the observed first visit shows only the first two).
#[derive(Debug, Default)]
pub struct CareerMenu;

impl CareerMenu {
    fn to_continue() -> Option<SavedCareer> {
        careers_dir().and_then(|d| list_saved(&d).into_iter().find(|c| c.next.is_some()))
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
        cx.show(continue_, Self::to_continue().is_some());
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(strings::NEW) => Nav::Push(Box::new(NewCareer::default())),
            Some(strings::CONTINUE) => match Self::to_continue() {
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
        let line = profile_text(cx).unwrap_or_default();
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
                    // The office of the new career (observed after Start); its wall map
                    // opens the orders. The career is saved when its first patrol starts.
                    Some(s) => {
                        let mut start = s.clone();
                        start.draw_grid(fresh_seed());
                        start.renown += super::academy::career_bonus(cx);
                        let captain = cx.data.settings.profile.name.clone();
                        Nav::Replace(Box::new(CareerOffice::new(
                            SavedCareer::new_career(start, captain),
                            false,
                        )))
                    }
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
    /// The saved career the patrol continues (`None`: a new career).
    pub career: Option<PathBuf>,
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

// ---------------------------------------------------------------------------------------
// Saved careers and the office.

/// Where the game keeps career saves (set by the game at start-up; `None`: no folder, saved
/// careers are not offered).
static CAREERS_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Sets the careers folder.
pub fn set_careers_dir(dir: Option<PathBuf>) {
    if let Ok(mut d) = CAREERS_DIR.write() {
        *d = dir;
    }
}

/// The careers folder, if set.
pub fn careers_dir() -> Option<PathBuf> {
    CAREERS_DIR.read().ok().and_then(|d| d.clone())
}

/// Extension of career save files.
pub const SAVE_EXTENSION: &str = "career";

/// Menu strings of the office and the history pages.
pub mod office_strings {
    /// January (the other months follow).
    pub const JANUARY: u32 = 691;
    /// Sunday (the other days follow).
    pub const SUNDAY: u32 = 1400;
    /// Player ranks by level, `from;to` pairs (the first alternative is the rank).
    pub const RANKS: u32 = 170;
    /// Patrol %3d.
    pub const PATROL_ROW: u32 = 95;
    /// Patrol number, dates, locations, submarine, flotilla, emblem.
    pub const PATROL_HEAD: u32 = 140;
    /// Merchants and warships sunk.
    pub const PATROL_SUNK: u32 = 141;
    /// Crew experience, hull integrity, renown per patrol.
    pub const PATROL_TAIL: u32 = 143;
    /// Load Save.
    pub const LOAD: u32 = 1716;
    /// Delete Save.
    pub const DELETE: u32 = 1715;
    /// Are you sure?
    pub const SURE: u32 = 59;
}

/// A patrol of a saved career (display fields).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SavedPatrol {
    /// Number.
    pub number: u32,
    /// Departure (year, month, day).
    pub start: (i32, u32, u32),
    /// Return.
    pub end: (i32, u32, u32),
    /// Patrol grid.
    pub grid: String,
    /// Base.
    pub base: String,
    /// Boat.
    pub boat: String,
    /// Merchants sunk and tonnage.
    pub merchants: (u32, f64),
    /// Warships sunk and tonnage.
    pub warships: (u32, f64),
    /// Hull integrity 0..1.
    pub hull: f64,
    /// Renown of the patrol.
    pub renown: f64,
    /// Grid reached, grid patrolled.
    pub objectives: (bool, bool),
}

/// A saved career as the screens show it (read from the save's `[career]`, `[orders]` and
/// `[patrol <n>]` sections).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SavedCareer {
    /// The save file.
    pub path: PathBuf,
    /// Captain.
    pub captain: String,
    /// Player rank level (0 = the first).
    pub rank: usize,
    /// Renown.
    pub renown: f64,
    /// Boat version name.
    pub boat: String,
    /// Menu string of the flotilla.
    pub flotilla_string: u32,
    /// Current date (year, month, day).
    pub date: (i32, u32, u32),
    /// Patrols done.
    pub patrols: Vec<SavedPatrol>,
    /// The next patrol's orders (`None`: the career is over).
    pub next: Option<CareerStart>,
    /// Why the career ended, if it did.
    pub ended: String,
}

fn ymd(s: &str) -> Option<(i32, u32, u32)> {
    let d = s.split('T').next()?;
    let mut p = d.split('-');
    Some((
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    ))
}

impl SavedCareer {
    /// A new career at `start` that is not saved yet (no path): the office shows it, its
    /// wall map opens the first orders, and the game saves it when the patrol starts.
    pub fn new_career(start: CareerStart, captain: String) -> SavedCareer {
        SavedCareer {
            path: PathBuf::new(),
            captain,
            rank: 0,
            renown: start.renown,
            boat: start.boat.clone(),
            flotilla_string: start.flotilla_string,
            date: (start.year, start.month, 1),
            patrols: Vec::new(),
            next: Some(start),
            ended: String::new(),
        }
    }

    /// The save file, if the career has been saved.
    pub fn saved_path(&self) -> Option<&Path> {
        (!self.path.as_os_str().is_empty()).then_some(self.path.as_path())
    }

    /// Parses save text; `None` when it is not a career save.
    pub fn parse(path: &Path, text: &str) -> Option<SavedCareer> {
        let ini = Ini::parse_str(text, Comments::LineOnly);
        let c = ini.section("career")?;
        let n = |s: &Section, k: &str| s.get(k).and_then(|v| v.trim().parse::<f64>().ok());
        let flotilla = n(c, "Flotilla").unwrap_or(0.0) as usize;
        let renown = n(c, "Renown").unwrap_or(0.0);
        let next = ini.section("orders").and_then(|o| {
            let (year, month, _) = ymd(o.get("Start")?)?;
            Some(CareerStart {
                flotilla,
                flotilla_string: n(c, "FlotillaString").unwrap_or(0.0) as u32,
                entry: 0,
                year,
                month,
                boat: o.get("BoatName")?.to_string(),
                class: o.get("Class")?.to_string(),
                base_string: n(o, "BaseString").unwrap_or(0.0) as u32,
                base_name: o.get("BaseName").unwrap_or("").to_string(),
                departure: (n(o, "DepartureLong")?, n(o, "DepartureLat")?),
                heading: n(o, "Heading").unwrap_or(0.0),
                grid: o.get("Grid").map(str::to_string),
                pool: Vec::new(),
                renown,
            })
        });
        let count = n(c, "Patrols").unwrap_or(0.0) as u32;
        let patrols = (1..=count)
            .filter_map(|k| {
                let p = ini.section(&format!("patrol {k}"))?;
                let mut sp = SavedPatrol {
                    number: k,
                    start: ymd(p.get("Start")?)?,
                    end: ymd(p.get("End")?)?,
                    grid: p.get("Grid").unwrap_or("").to_string(),
                    base: p.get("Base").unwrap_or("").to_string(),
                    boat: p.get("Boat").unwrap_or("").to_string(),
                    hull: n(p, "Hull").unwrap_or(1.0),
                    renown: n(p, "Renown").unwrap_or(0.0),
                    objectives: p
                        .get("Objectives")
                        .and_then(|v| v.split_once(','))
                        .map_or((false, false), |(a, b)| (a.trim() == "1", b.trim() == "1")),
                    ..SavedPatrol::default()
                };
                for kill in (0..10_000).map_while(|i| p.get(&format!("Kill{i}"))) {
                    let f: Vec<&str> = kill.split('|').collect();
                    let tons = f.get(5).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
                    let slot = match f.get(3) {
                        Some(&"merchant") => &mut sp.merchants,
                        Some(&"warship") | Some(&"submarine") => &mut sp.warships,
                        _ => continue,
                    };
                    slot.0 += 1;
                    slot.1 += tons;
                }
                Some(sp)
            })
            .collect();
        Some(SavedCareer {
            path: path.to_path_buf(),
            captain: c.get("Captain").unwrap_or("").to_string(),
            rank: n(c, "RankLevel").unwrap_or(0.0) as usize,
            renown,
            boat: c.get("BoatName").unwrap_or("").to_string(),
            flotilla_string: n(c, "FlotillaString").unwrap_or(0.0) as u32,
            date: c.get("Date").and_then(ymd).unwrap_or((1939, 9, 1)),
            patrols,
            next,
            ended: c.get("Ended").unwrap_or("").to_string(),
        })
    }

    /// Reads a save file.
    pub fn read(path: &Path) -> Option<SavedCareer> {
        let bytes = std::fs::read(path).ok()?;
        SavedCareer::parse(path, &String::from_utf8_lossy(&bytes))
    }

    /// One line for the list.
    pub fn line(&self, cx: &ScreenCtx<'_>) -> String {
        let (y, m, d) = self.date;
        let mut s = format!(
            "{} - {} - {} - {d:02}/{m:02}/{y} - {:.0}",
            self.captain,
            cx.string(self.flotilla_string),
            self.boat,
            self.renown
        );
        if !self.ended.is_empty() {
            s.push_str(&format!(" ({})", self.ended));
        }
        s
    }
}

/// The saves in `dir`, newest first.
pub fn list_saved(dir: &Path) -> Vec<SavedCareer> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, SavedCareer)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(SAVE_EXTENSION))
        })
        .filter_map(|p| {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((t, SavedCareer::read(&p)?))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, c)| c).collect()
}

/// Day of the week, 0 = Sunday.
fn weekday(y: i32, m: u32, d: u32) -> u32 {
    // Sakamoto's method.
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m as usize).clamp(1, 12) - 1] + d as i32).rem_euclid(7))
        as u32
}

/// The rank name of a level (menu strings 170.. first alternative).
fn rank_name(cx: &ScreenCtx<'_>, level: usize) -> String {
    cx.string(office_strings::RANKS + level.min(4) as u32)
}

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

    fn pages(&self) -> Vec<&'static str> {
        vec!["career menu"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again
            && let Some(path) = self.career.saved_path()
            && let Some(c) = SavedCareer::read(path)
        {
            self.career = c;
        }
        let c = &self.career;
        let (y, m, d) = c.date;
        let set = |cx: &mut ScreenCtx<'_>, name: &str, text: String| {
            let id = cx.items_named(name).first().copied();
            cx.set_text(id, text);
        };
        set(cx, "Year", y.to_string());
        set(cx, "Data", d.to_string());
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
        let named = |cx: &ScreenCtx<'_>, n: &str| cx.items_named(n).contains(&id);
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
                return Nav::Push(Box::new(super::career_desk::Dockyard::new(path)));
            }
            if named(cx, "Crew") {
                return Nav::Push(Box::new(super::career_desk::BarracksPage::new(path)));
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
fn stub(cx: &mut ScreenCtx<'_>, name: &'static str, page: &'static str) -> Nav {
    cx.emit(Action::NotAvailable(name));
    Nav::Push(Box::new(Stub {
        name,
        pages: vec![page],
    }))
}

/// LOGS (`Page logs`, the desk close up; observed): the patrol history (the papers in the
/// middle), the career history, awards, personal files, U-boat aces and TRANSFER (the
/// telephone), filled through the game's [`super::career_desk::CareerDesk`] (without a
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

    fn pages(&self) -> Vec<&'static str> {
        vec!["logs"]
    }

    fn enter(&mut self, _cx: &mut ScreenCtx<'_>, _again: bool) {}

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        let named = |cx: &ScreenCtx<'_>, n: &str| cx.items_named(n).contains(&id);
        if named(cx, "Patrol") {
            return Nav::Push(Box::new(PatrolHistory::new(self.career.clone(), false)));
        }
        if let Some(path) = self.career.saved_path().map(Path::to_path_buf) {
            use super::career_desk::{LogPage, LogPageScreen};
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
        if cx.items_named("Videoconfig").contains(&id) {
            Nav::Push(Box::new(Video::default()))
        } else if cx.items_named("Sound config").contains(&id) {
            Nav::Push(Box::new(Sound::default()))
        } else {
            Nav::Stay
        }
    }
}

/// Patrol history (`Page_patrolHist`): the patrols and the selected one's report. Opened
/// by the game after a patrol (`office_after`: Back then opens the office).
#[derive(Debug)]
pub struct PatrolHistory {
    career: SavedCareer,
    office_after: bool,
    selected: usize,
}

impl PatrolHistory {
    /// The history of `career`, the last patrol selected.
    pub fn new(career: SavedCareer, office_after: bool) -> Self {
        let selected = career.patrols.len().saturating_sub(1);
        PatrolHistory {
            career,
            office_after,
            selected,
        }
    }

    /// The report text of patrol `i` from the data's templates.
    fn report(cx: &ScreenCtx<'_>, c: &SavedCareer, i: usize) -> String {
        let Some(p) = c.patrols.get(i) else {
            return String::new();
        };
        let head = cx.ui.strings.get(office_strings::PATROL_HEAD).unwrap_or("");
        let sunk = cx.ui.strings.get(office_strings::PATROL_SUNK).unwrap_or("");
        let tail = cx.ui.strings.get(office_strings::PATROL_TAIL).unwrap_or("");
        let flotilla = cx.string(c.flotilla_string);
        let mut args: Vec<Arg> = vec![
            Arg::from(p.number as i64),
            Arg::from(p.start.2 as i64),
            Arg::from(p.start.1 as i64),
            Arg::from(p.start.0 as i64),
            Arg::from(&p.base),
            Arg::from(p.end.2 as i64),
            Arg::from(p.end.1 as i64),
            Arg::from(p.end.0 as i64),
            Arg::from(&p.base),
            Arg::from(&p.boat),
            Arg::from(&flotilla),
            Arg::from("-"),
        ];
        let mut text = format(head, &args);
        args = vec![
            Arg::from(i64::from(p.merchants.0)),
            Arg::from(p.merchants.1),
            Arg::from(i64::from(p.warships.0)),
            Arg::from(p.warships.1),
        ];
        // The warship classes are not counted yet.
        args.extend(std::iter::repeat_n(Arg::from(0i64), 14));
        text.push_str(&format(sunk, &args));
        text.push_str(&format(
            tail,
            &[
                Arg::from(0i64),
                Arg::from(p.hull * 100.0),
                Arg::from(p.renown),
            ],
        ));
        let mark = |b: bool| {
            if b { cx.string(4221) } else { cx.string(4220) }
        };
        text.push_str(&format!(
            "|Reach grid {}: {}|Patrol grid {}: {}",
            p.grid,
            mark(p.objectives.0),
            p.grid,
            mark(p.objectives.1)
        ));
        text
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        let text = Self::report(cx, &self.career, self.selected);
        let id = cx.items_named("Hist").first().copied();
        cx.set_text(id, text);
        if let Some(i) = id {
            cx.state.set_scroll(i, 0);
        }
    }
}

impl Screen for PatrolHistory {
    fn name(&self) -> &'static str {
        "patrol history"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page_patrolHist"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let template = cx.string(office_strings::PATROL_ROW);
        let rows: Vec<String> = self
            .career
            .patrols
            .iter()
            .map(|p| {
                format(&template, &[Arg::from(i64::from(p.number))])
                    .trim()
                    .to_string()
            })
            .collect();
        if let Some(list) = cx.items_named("Patrols").first().copied() {
            let n = rows.len();
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (n > 0).then_some(self.selected), 1);
        }
        // "View Captain's Log" is not implemented.
        let log = cx.item_by_text(34, Some(ItemKind::Button));
        cx.show(log, false);
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        if let UiEvent::Selected { item, row } = *event
            && cx.items_named("Patrols").contains(&item)
        {
            self.selected = row.min(self.career.patrols.len().saturating_sub(1));
            self.show(cx);
        }
        Nav::Stay
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        if self.office_after {
            Nav::Replace(Box::new(CareerOffice::new(self.career.clone(), true)))
        } else {
            Nav::Pop
        }
    }
}

/// SAVED CAREER (`Page LoadCareer`): the saves, their summary, load and delete.
#[derive(Debug, Default)]
pub struct LoadCareerPage {
    saves: Vec<SavedCareer>,
    selected: usize,
}

impl LoadCareerPage {
    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.saves = careers_dir().map(|d| list_saved(&d)).unwrap_or_default();
        self.selected = self.selected.min(self.saves.len().saturating_sub(1));
        let rows = self.saves.iter().map(|c| c.line(cx)).collect();
        if let Some(list) = cx.items_named("ListCareer").first().copied() {
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (!self.saves.is_empty()).then_some(self.selected), 1);
        }
        self.show(cx);
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        let text = match self.saves.get(self.selected) {
            Some(c) => {
                let (y, m, d) = c.date;
                let mut t = format!(
                    "{}: {} {}|{} {:.2}|{}|{}|{d:02}/{m:02}/{y}",
                    cx.string(strings::CAPTAIN),
                    rank_name(cx, c.rank),
                    c.captain,
                    cx.string(49),
                    c.renown,
                    cx.string(c.flotilla_string),
                    c.boat,
                );
                for p in &c.patrols {
                    t.push_str(&format!(
                        "|Patrol {}: {} - {}/{}, {} ships, {:.0} t, renown {:.0}",
                        p.number,
                        p.grid,
                        p.end.1,
                        p.end.0,
                        p.merchants.0 + p.warships.0,
                        p.merchants.1 + p.warships.1,
                        p.renown
                    ));
                }
                if let Some(n) = &c.next {
                    t.push_str(&format!(
                        "|Next patrol: grid {} from {}",
                        n.grid.as_deref().unwrap_or("-"),
                        n.base_name
                    ));
                }
                t
            }
            None => String::new(),
        };
        let id = cx.items_named("InfoCareers").first().copied();
        cx.set_text(id, text);
    }
}

impl Screen for LoadCareerPage {
    fn name(&self) -> &'static str {
        "load career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page LoadCareer"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        // View Awards and View Captain's Log are not implemented.
        for t in [1713, 34] {
            let b = cx.item_by_text(t, Some(ItemKind::Button));
            cx.show(b, false);
        }
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if cx.items_named("ListCareer").contains(&item) => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                self.show(cx);
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(office_strings::LOAD) => match self.saves.get(self.selected) {
                    Some(c) => Nav::Push(Box::new(CareerOffice::new(c.clone(), false))),
                    None => Nav::Stay,
                },
                Some(office_strings::DELETE) if !self.saves.is_empty() => Nav::Ask(Dialog {
                    tag: "delete career",
                    title: cx.string(office_strings::DELETE),
                    text: cx.string(office_strings::SURE),
                    buttons: vec!["Yes".into(), "No".into()],
                }),
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete career"
            && button == 0
            && let Some(c) = self.saves.get(self.selected)
        {
            if let Err(e) = std::fs::remove_file(&c.path) {
                tracing::warn!("deleting {}: {e}", c.path.display());
            }
            self.list(cx);
        }
        Nav::Stay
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
        PlayerStartRenown00=500\r\nSept0000=AN47\r\nSept0001=0\r\nSept0004=AN16\r\nSept0010=BE96\r\n\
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
        assert_eq!(
            s[0].pool,
            vec!["AN47", "AN16"],
            "the first row, without the empty"
        );
        let drawn: std::collections::BTreeSet<String> = (0..32)
            .filter_map(|seed| {
                let mut st = s[0].clone();
                st.draw_grid(seed);
                st.grid
            })
            .collect();
        assert_eq!(drawn.into_iter().collect::<Vec<_>>(), vec!["AN16", "AN47"]);
        let office = SavedCareer::new_career(s[0].clone(), "Otto".into());
        assert_eq!((office.date, office.renown), ((1939, 9, 1), 500.0));
        assert!(office.saved_path().is_none() && office.next.is_some());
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

    #[test]
    fn saved_careers_read_for_display() {
        let text = "; OpenSH career save\n[career]\nFormat=1\nCaptain=Otto\nFlotilla=0\n\
            FlotillaString=902\nDate=1939-09-29T08:00\nBoatName=IIA\nRenown=1300\n\
            RankLevel=1\nPatrols=1\nEnded=\n\n[orders]\nNumber=2\nStart=1939-09-29T08:00\n\
            Grid=AM24\nBaseString=752\nBaseName=Home\nDepartureLong=979726\n\
            DepartureLat=6426436\nHeading=66\nBoatName=IIA\nClass=SSTypeIIA\n\n\
            [patrol 1]\nStart=1939-09-01T08:00\nEnd=1939-09-20T10:00\nGrid=AN47\nBase=Home\n\
            Boat=IIA\nObjectives=1,0\nRenown=800\nHull=0.5\n\
            Kill0=1939-09-05T10:00|NKLC|SS A|merchant|allied|5000|300\n\
            Kill1=1939-09-06T10:00|DDV|HMS B|warship|allied|1200|400\n";
        let c = SavedCareer::parse(Path::new("x.career"), text).unwrap();
        assert_eq!((c.captain.as_str(), c.rank, c.renown), ("Otto", 1, 1300.0));
        assert_eq!(c.date, (1939, 9, 29));
        let n = c.next.unwrap();
        assert_eq!(
            (n.year, n.month, n.grid.as_deref()),
            (1939, 9, Some("AM24"))
        );
        assert_eq!(
            (n.class.as_str(), n.base_name.as_str()),
            ("SSTypeIIA", "Home")
        );
        let p = &c.patrols[0];
        assert_eq!((p.merchants, p.warships), ((1, 5000.0), (1, 1200.0)));
        assert_eq!(
            (p.objectives, p.hull, p.end),
            ((true, false), 0.5, (1939, 9, 20))
        );
        assert!(SavedCareer::parse(Path::new("y"), "[other]\nx=1").is_none());
        // 1 September 1939 was a Friday, 29 September too.
        assert_eq!(weekday(1939, 9, 1), 5);
        assert_eq!(weekday(1939, 9, 29), 5);
        assert_eq!(weekday(1945, 5, 8), 2);
    }
}
