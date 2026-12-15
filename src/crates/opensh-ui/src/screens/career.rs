//! The career flow as observed (`notes/observed/career/career.md`, `notes/observed/career/career-menus.md`): CAREER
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
//! Saved careers (written by the game, `opensh_campaign::save`, in [`careers_dir`], read
//! and listed by the desk; the interface parses no save):
//! CONTINUE opens the newest career with orders in the office (`Page career menu`:
//! calendar, captain, rank, renown, boat, flotilla; the wall map opens the next patrol's
//! orders, the desk the logs `Page logs` with the patrol history `Page_patrolHist`, the
//! radio the settings menu, the door the main menu); SAVED CAREER lists them (`Page
//! LoadCareer`: load, delete). The barracks, U-boat, transfer, awards, personal files,
//! aces and career history pages are shown as laid out (stubs).

use std::path::{Path, PathBuf};

use opensh_formats::menu::{ItemId, ItemKind};

use super::career_desk::career_desk;
use super::frontend::{MainMenu, Realism, Sound, Stub, Video, profile_line, profile_text, text_of};
use super::own;
use super::{Action, Dialog, FrontEndData, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::state::UiEvent;
use crate::tree::Rect;

/// Menu strings of the career pages.
pub mod strings {
    /// "Reach grid %s" (a patrol's first objective).
    pub const REACH_GRID: u32 = 4212;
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
    /// The short name of flotilla 0 on the new-career chart (`1st`; the others follow,
    /// OAE and GWX `7th/13th` and the like).
    pub const FLOTILLA_SHORT: u32 = 1100;
}

/// The new-career chart's projection (`Page career main`'s chart picture): a base at
/// `lon`, `lat` degrees lies at canvas `x = lon.0 + lon.1 * lon`, `y = lat.0 + lat.1 *
/// lat` of the page (the profile's `[CAREER CHART]`, fitted per set: stock to the observed
/// markers, the packs to their charts' grid or coasts; `documentation/ui/screens.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartProjection {
    /// Canvas x at longitude 0 and per degree east.
    pub lon: (f32, f32),
    /// Canvas y at latitude 0 and per degree north (negative: north is up).
    pub lat: (f32, f32),
}

impl ChartProjection {
    /// Canvas position of `lon`, `lat` (degrees).
    pub fn place(&self, lon: f64, lat: f64) -> (f32, f32) {
        (
            self.lon.0 + self.lon.1 * lon as f32,
            self.lat.0 + self.lat.1 * lat as f32,
        )
    }
}

/// The chart's marker items (`Page career main`): the base circles (bitmaps named `Fl1`),
/// the base labels `Base1..8`, the flotilla labels `Fl1..8` (buttons) and the boat
/// silhouettes `Sub1..8`.
#[derive(Debug, Default, Clone)]
struct ChartMarkers {
    circles: Vec<ItemId>,
    bases: Vec<ItemId>,
    flotillas: Vec<ItemId>,
    subs: Vec<ItemId>,
}

impl ChartMarkers {
    fn bind(cx: &ScreenCtx<'_>) -> ChartMarkers {
        let kind = |id: ItemId| cx.ui.tree.node(id).map(|n| cx.ui.tree.layout.items[n].kind);
        let named = |prefix: &str, want: ItemKind| -> Vec<ItemId> {
            (1..=8)
                .filter_map(|k| {
                    cx.items_named(&format!("{prefix}{k}"))
                        .find(|&id| kind(id) == Some(want))
                })
                .collect()
        };
        ChartMarkers {
            circles: cx
                .items_named("Fl1")
                .filter(|&id| kind(id) == Some(ItemKind::BitmapArray))
                .collect(),
            bases: named("Base", ItemKind::Button),
            flotillas: named("Fl", ItemKind::Button),
            subs: named("Sub", ItemKind::BitmapArray),
        }
    }

    fn all(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.circles
            .iter()
            .chain(&self.bases)
            .chain(&self.flotillas)
            .chain(&self.subs)
            .copied()
    }
}

/// A flotilla's row beside its base on the chart: the boat silhouette, then the short
/// name, ending left of the base circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartRow {
    /// The base's circle centre (canvas).
    pub at: (f32, f32),
    /// The row's vertical centre (canvas), moved off other rows.
    pub y: f32,
    /// The row's left and right edges (canvas).
    pub x: (f32, f32),
}

/// Spreads the flotilla rows vertically so that none overlaps another (rows of `height`
/// canvas units, sharing some of their width): from the lowest row up, each row above is
/// moved up until it clears the one below (*ours*, fitted to the observed 1939 and 1940
/// charts: Kiel's 7th above Wilhelmshaven's 1st, Brest's and Lorient's rows above St.
/// Nazaire's).
pub fn spread_rows(rows: &mut [ChartRow], height: f32) {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[b].y.total_cmp(&rows[a].y));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[..k] {
            let (a, b) = (rows[i], rows[j]);
            let shared = a.x.0 < b.x.1 && b.x.0 < a.x.1;
            if shared && b.y - a.y < height {
                rows[i].y = b.y - height;
            }
        }
    }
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
            let z = opensh_core::rng::splitmix64(seed);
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
        .wrapping_mul(opensh_core::rng::GOLDEN)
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

/// NEW CAREER: starting year and flotilla with their texts, Start; the chart marks the
/// year's flotillas at their bases (observed: base circles with names, each flotilla's
/// short name and a boat; the chosen flotilla's base in orange).
#[derive(Debug, Default)]
pub struct NewCareer {
    starts: Vec<CareerStart>,
    years: Vec<i32>,
    year: usize,
    /// Starts of the chosen year (indexes into `starts`).
    shown: Vec<usize>,
    flotilla: usize,
    /// The chart's projection (the desk's; `None`: no markers).
    chart: Option<ChartProjection>,
    markers: ChartMarkers,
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
        let info = cx.item_named("InfoYear");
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
        let info = cx.item_named("InfoFlotilla");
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
        self.show_markers(cx);
    }

    /// Marks the year's bases and flotillas on the chart ([`ChartProjection`]): a circle
    /// centred on the base's departure point with the base's name to its right, and per
    /// flotilla based there a row ending left of the circle: the boat silhouette and the
    /// flotilla's short name (string 1100 + flotilla). The chosen flotilla's base circle,
    /// base name and short name take the circle's third state colour (orange), the other
    /// labels their own third state colour (white).
    fn show_markers(&self, cx: &mut ScreenCtx<'_>) {
        let m = self.markers.clone();
        for id in m.all() {
            cx.state.set_visible(id, false);
        }
        let Some(chart) = self.chart else {
            return;
        };
        let rect_of = |cx: &ScreenCtx<'_>, id: ItemId| {
            cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect)
        };
        let canvas = cx
            .pages
            .first()
            .and_then(|&p| {
                cx.ui
                    .tree
                    .subtree(p)
                    .into_iter()
                    .filter_map(|n| cx.ui.tree.nodes[n].rect)
                    .map(|r| (r.x + r.w, r.y + r.h))
                    .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
            })
            .unwrap_or((1024.0, 768.0));
        // The year's bases in the flotillas' order, each with its flotillas.
        // (base string, base name, chart position, the flotillas' places in `shown`).
        type Base = (u32, String, (f32, f32), Vec<usize>);
        let mut bases: Vec<Base> = Vec::new();
        for (k, &i) in self.shown.iter().enumerate() {
            let s = &self.starts[i];
            match bases
                .iter_mut()
                .find(|b| b.0 == s.base_string && b.1 == s.base_name)
            {
                Some(b) => b.3.push(k),
                None => {
                    let (lon, lat) = s.departure_degrees();
                    bases.push((
                        s.base_string,
                        s.base_name.clone(),
                        chart.place(lon, lat),
                        vec![k],
                    ));
                }
            }
        }
        let chosen = self.flotilla;
        // An item's third state colour: the circles' orange (the chosen base), the
        // labels' white (observed: the other bases and flotillas in white).
        let orange = |cx: &ScreenCtx<'_>, id: ItemId| {
            cx.ui
                .tree
                .node(id)
                .and_then(|n| cx.ui.tree.layout.items[n].states_colors)
                .map(|c| c[2].to_bytes())
        };
        let selected = m.circles.first().and_then(|&c| orange(cx, c));
        let mut rows: Vec<ChartRow> = Vec::new();
        let mut slot = 0usize;
        for (b, (string, name, at, flotillas)) in bases.iter().enumerate() {
            let on_chart = at.0 >= 0.0 && at.1 >= 0.0 && at.0 <= canvas.0 && at.1 <= canvas.1;
            let (Some(&circle), Some(&label)) = (m.circles.get(b), m.bases.get(b)) else {
                break;
            };
            if !on_chart {
                continue;
            }
            let here = flotillas.contains(&chosen);
            let c = rect_of(cx, circle).unwrap_or(Rect::new(0.0, 0.0, 18.0, 18.0));
            cx.state.set_canvas_rect(
                circle,
                Some(Rect::new(at.0 - c.w / 2.0, at.1 - c.h / 2.0, c.w, c.h)),
            );
            cx.state.set_visible(circle, true);
            cx.state.set_tint(circle, selected.filter(|_| here));
            // A space before the name keeps it off the box's edge (observed inset).
            let text = format!(" {}", name_of(cx, *string, name));
            let font = font_of(cx, label);
            let w = cx.ui.text_width(font, &text) + LABEL_PAD;
            let l = rect_of(cx, label).unwrap_or(Rect::new(0.0, 0.0, 200.0, 20.0));
            cx.state.set_canvas_rect(
                label,
                Some(Rect::new(at.0 + c.w / 2.0 + 2.0, at.1 - l.h / 2.0, w, l.h)),
            );
            cx.state.set_text(label, text);
            let colour = if here { selected } else { orange(cx, label) };
            cx.state.set_text_highlight(label, colour.map(|s| (0, s)));
            cx.state.set_visible(label, true);
            for &k in flotillas {
                let (Some(&fl), Some(&sub)) = (m.flotillas.get(slot), m.subs.get(slot)) else {
                    break;
                };
                slot += 1;
                let flotilla = self.starts[self.shown[k]].flotilla as u32;
                let short = format!(" {}", cx.string(strings::FLOTILLA_SHORT + flotilla));
                let fw = cx.ui.text_width(font_of(cx, fl), &short) + LABEL_PAD;
                let boat = rect_of(cx, sub).unwrap_or(Rect::new(0.0, 0.0, 127.0, 36.0));
                let right = at.0 - c.w / 2.0 - ROW_GAP;
                let row = ChartRow {
                    at: *at,
                    y: at.1,
                    x: (right - fw - boat.w, right),
                };
                cx.state.set_text(fl, short);
                let colour = if k == chosen {
                    selected
                } else {
                    orange(cx, fl)
                };
                cx.state.set_text_highlight(fl, colour.map(|s| (0, s)));
                rows.push(row);
            }
        }
        let mut placed = rows;
        let height = m
            .subs
            .first()
            .and_then(|&s| rect_of(cx, s))
            .map_or(36.0, |r| r.h);
        spread_rows(&mut placed, height);
        for (i, row) in placed.iter().enumerate() {
            let (Some(&fl), Some(&sub)) = (m.flotillas.get(i), m.subs.get(i)) else {
                break;
            };
            let f = rect_of(cx, fl).unwrap_or(Rect::new(0.0, 0.0, 200.0, 30.0));
            let boat = rect_of(cx, sub).unwrap_or(Rect::new(0.0, 0.0, 127.0, 36.0));
            let fh = f.h.min(LABEL_HEIGHT);
            let fx = row.x.0 + boat.w;
            cx.state
                .set_canvas_rect(fl, Some(Rect::new(fx, row.y - fh / 2.0, row.x.1 - fx, fh)));
            cx.state.set_canvas_rect(
                sub,
                Some(Rect::new(row.x.0, row.y - boat.h / 2.0, boat.w, boat.h)),
            );
            cx.state.set_visible(fl, true);
            cx.state.set_visible(sub, true);
        }
    }
}

/// Space inside a chart label's box after its text (the text starts with a space; canvas
/// units; observed boxes a few pixels wider than their names).
const LABEL_PAD: f32 = 3.0;
/// Gap between a flotilla's short name and its base circle (canvas units; observed 0–17,
/// ours).
const ROW_GAP: f32 = 6.0;
/// Height of a flotilla's name box (canvas units; observed about 18, the layout's 30 is
/// the button's).
const LABEL_HEIGHT: f32 = 18.0;

fn font_of(cx: &ScreenCtx<'_>, id: ItemId) -> u32 {
    cx.ui
        .tree
        .node(id)
        .and_then(|n| cx.ui.tree.layout.items[n].font)
        .unwrap_or(1)
}

fn name_of(cx: &ScreenCtx<'_>, string: u32, name: &str) -> String {
    let s = cx.string(string);
    if s.trim().is_empty() {
        name.to_string()
    } else {
        s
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
        // The chart's markers are placed at run time from the bases' positions
        // ([`Self::show_markers`]).
        self.markers = ChartMarkers::bind(cx);
        self.chart = career_desk(cx.data).and_then(|d| d.chart());
        self.starts = career_desk(cx.data).map(|d| d.starts()).unwrap_or_default();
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
                    // opens the orders. The career is saved at once (with a careers folder
                    // and the game's desk), so the office's U-boat and crew pages work on
                    // it before the first patrol (observed).
                    Some(s) => {
                        let mut start = s.clone();
                        let seed = fresh_seed();
                        start.draw_grid(seed);
                        start.renown += super::academy::career_bonus(cx);
                        let captain = cx.data.settings.profile.name.clone();
                        let saved = cx
                            .data
                            .careers_dir
                            .clone()
                            .zip(career_desk(cx.data))
                            .and_then(|(dir, desk)| {
                                let realism = cx.data.settings.realism;
                                let path =
                                    desk.new_career(&dir, &start, &captain, &realism, seed)?;
                                desk.saved_career(&path)
                            });
                        let career =
                            saved.unwrap_or_else(|| SavedCareer::new_career(start, captain));
                        Nav::Replace(Box::new(CareerOffice::new(career, false)))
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

/// The saved careers in the careers folder, newest first (read by the game's
/// [`CareerDesk`](super::career_desk::CareerDesk); none without a folder or a desk).
pub fn saved_careers(data: &FrontEndData) -> Vec<SavedCareer> {
    data.careers_dir
        .clone()
        .zip(career_desk(data))
        .map(|(dir, desk)| desk.saved_careers(&dir))
        .unwrap_or_default()
}

/// The career saved at `path`, read by the game's desk.
pub fn read_saved(data: &FrontEndData, path: &Path) -> Option<SavedCareer> {
    career_desk(data)?.saved_career(path)
}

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

/// Day of the week, 0 = Sunday.
fn weekday(y: i32, m: u32, d: u32) -> u32 {
    // Sakamoto's method.
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m as usize).clamp(1, 12) - 1] + d as i32).rem_euclid(7))
        as u32
}

/// The rank name of a level (menu strings 170.. first alternative).
pub(super) fn rank_name(cx: &ScreenCtx<'_>, level: usize) -> String {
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
        if cx.is_named(id, "Videoconfig") {
            Nav::Push(Box::new(Video::default()))
        } else if cx.is_named(id, "Sound config") {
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
        let grid = [Arg::from(&p.grid)];
        text.push_str(&format!(
            "|{}: {}|{}: {}",
            format(&cx.string(strings::REACH_GRID), &grid),
            mark(p.objectives.0),
            format(&cx.string(own::PATROL_GRID), &grid),
            mark(p.objectives.1)
        ));
        text
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        let text = Self::report(cx, &self.career, self.selected);
        let id = cx.item_named("Hist");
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
        if let Some(list) = cx.item_named("Patrols") {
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
            && cx.is_named(item, "Patrols")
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

/// SAVED CAREER's added Import button (an item id free in the three data sets).
const IMPORT_BUTTON: u32 = 0x1700_00F0;
/// The button whose place Import takes: View Captain's Log (hidden, not implemented).
const IMPORT_PLACE: u32 = 34;
/// The most report lines the import message shows.
const IMPORT_LINES: usize = 8;

/// SAVED CAREER (`Page LoadCareer`): the saves, their summary, load and delete, and the
/// import of a career of the original game (`documentation/campaign/career-import.md`):
/// Import asks for each career folder found in turn (Import, Next, Cancel), imports the
/// one chosen into the careers folder, selects it and shows what was not carried over.
#[derive(Debug, Default)]
pub struct LoadCareerPage {
    saves: Vec<SavedCareer>,
    selected: usize,
    /// The original's career folders found by Import, and the one asked about.
    found: Vec<PathBuf>,
    found_at: usize,
}

impl LoadCareerPage {
    /// Adds the Import button in View Captain's Log's place (once per interface); shown
    /// when the game has a career desk and a careers folder.
    fn add_import(cx: &mut ScreenCtx<'_>) {
        let id = ItemId(IMPORT_BUTTON);
        if cx.ui.tree.node(id).is_none()
            && let Some(place) = cx.item_by_text(IMPORT_PLACE, Some(ItemKind::Button))
            && let Some(node) = cx.ui.tree.node(place)
        {
            let mut item = cx.ui.tree.layout.items[node].clone();
            item.id = id;
            item.name = Some("Import".into());
            item.text = None;
            item.tooltip_text = None;
            cx.ui.tree.push_item(item);
        }
        let text = cx.string(own::IMPORT);
        cx.state.set_text(id, text);
        let on = career_desk(cx.data).is_some() && cx.data.careers_dir.is_some();
        cx.state.set_visible(id, on);
    }

    /// The question about the career folder found at `found_at`.
    fn ask_import(&self, cx: &ScreenCtx<'_>) -> Nav {
        let Some(folder) = self.found.get(self.found_at) else {
            return Nav::Stay;
        };
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut buttons = vec![cx.string(own::IMPORT)];
        if self.found.len() > 1 {
            buttons.push(cx.string(own::IMPORT_NEXT));
        }
        buttons.push(cx.string(own::IMPORT_CANCEL));
        Nav::Ask(Dialog {
            tag: "import career",
            title: cx.string(own::IMPORT_TITLE),
            text: format(
                &cx.string(own::IMPORT_ASK),
                &[
                    Arg::from(name.as_str()),
                    Arg::from((self.found_at + 1) as i64),
                    Arg::from(self.found.len() as i64),
                ],
            ),
            buttons,
        })
    }

    /// A message after Import (one button).
    fn import_message(cx: &ScreenCtx<'_>, text: String) -> Nav {
        Nav::Ask(Dialog {
            tag: "import done",
            title: cx.string(own::IMPORT_TITLE),
            text,
            buttons: vec![cx.string(own::IMPORT_OK)],
        })
    }

    /// Imports the career folder asked about; selects the new save and reports.
    fn import(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let (Some(desk), Some(dir), Some(folder)) = (
            career_desk(cx.data),
            cx.data.careers_dir.clone(),
            self.found.get(self.found_at).cloned(),
        ) else {
            return Nav::Stay;
        };
        let realism = cx.data.settings.realism;
        match desk.import_career(&dir, &folder, &realism) {
            Ok((path, lines)) => {
                self.list(cx);
                if let Some(i) = self.saves.iter().position(|c| c.path == path) {
                    self.selected = i;
                    self.list(cx);
                }
                let captain = self
                    .saves
                    .get(self.selected)
                    .map(|c| c.captain.clone())
                    .unwrap_or_default();
                let mut text = format(&cx.string(own::IMPORTED), &[Arg::from(captain.as_str())]);
                if !lines.is_empty() {
                    text.push('|');
                    text.push_str(&cx.string(own::NOT_CARRIED_OVER));
                    for l in lines.iter().take(IMPORT_LINES) {
                        text.push('|');
                        text.push_str(l);
                    }
                    if lines.len() > IMPORT_LINES {
                        text.push_str("|...");
                    }
                }
                Self::import_message(cx, text)
            }
            Err(e) => {
                let text = format(&cx.string(own::IMPORT_FAILED), &[Arg::from(e.as_str())]);
                Self::import_message(cx, text)
            }
        }
    }

    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.saves = saved_careers(cx.data);
        self.selected = self.selected.min(self.saves.len().saturating_sub(1));
        let rows = self.saves.iter().map(|c| c.line(cx)).collect();
        if let Some(list) = cx.item_named("ListCareer") {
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
                let patrol = cx.string(own::CAREER_PATROL);
                for p in &c.patrols {
                    t.push('|');
                    t.push_str(&format(
                        &patrol,
                        &[
                            Arg::from(i64::from(p.number)),
                            Arg::from(&p.grid),
                            Arg::from(i64::from(p.end.1)),
                            Arg::from(i64::from(p.end.0)),
                            Arg::from(i64::from(p.merchants.0 + p.warships.0)),
                            Arg::from(p.merchants.1 + p.warships.1),
                            Arg::from(p.renown),
                        ],
                    ));
                }
                if let Some(n) = &c.next {
                    t.push('|');
                    t.push_str(&format(
                        &cx.string(own::NEXT_PATROL),
                        &[
                            Arg::from(n.grid.as_deref().unwrap_or("-")),
                            Arg::from(&n.base_name),
                        ],
                    ));
                }
                t
            }
            None => String::new(),
        };
        let id = cx.item_named("InfoCareers");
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
        Self::add_import(cx);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if cx.is_named(item, "ListCareer") => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                self.show(cx);
                Nav::Stay
            }
            UiEvent::Clicked(id) if id.0 == IMPORT_BUTTON => {
                self.found = career_desk(cx.data)
                    .map(|d| d.original_careers())
                    .unwrap_or_default();
                self.found_at = 0;
                if self.found.is_empty() {
                    Self::import_message(cx, cx.string(own::IMPORT_NONE))
                } else {
                    self.ask_import(cx)
                }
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
        if tag == "import career" {
            let next = self.found.len() > 1 && button == 1;
            return match button {
                0 => self.import(cx),
                _ if next => {
                    self.found_at = (self.found_at + 1) % self.found.len();
                    self.ask_import(cx)
                }
                _ => Nav::Stay,
            };
        }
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
