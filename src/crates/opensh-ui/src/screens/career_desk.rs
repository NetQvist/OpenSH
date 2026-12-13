//! The career between patrols (`documentation/ui/README.md`, "Career office"): the dockyard
//! (`Page Uboat`), the barracks (`Page barracks`) and the log pages (`Page_CareerHist`,
//! `Page_Awards`, `Page_UboatAces`, `Page_PersFiles`, `Page_Transfer`).
//!
//! The interface does not know the career's rules or files (`opensh-campaign` is beside
//! it, not below): the game registers a [`CareerDesk`] ([`set_career_desk`]) that lists
//! the career starts and the saved careers, reads a career save, answers with plain view
//! models and carries out the player's choices (buy, enlist, transfer), writing the save.
//! Without a desk the pages are shown as laid out, with no starts and no saved careers.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use opensh_formats::menu::{ItemId, ItemKind};

use super::career::{CareerStart, SavedCareer};
use super::{Action, Nav, PointerEvent, PointerPhase, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::model::{CompartmentModel, CrewModel, crew_look};
use crate::hud::pages::Crew;
use crate::state::UiEvent;

/// One thing on sale in the dockyard.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DockRow {
    /// What the desk buys with it (opaque to the interface).
    pub key: String,
    /// Menu string of the name (`None`: [`DockRow::name`]).
    pub name_string: Option<u32>,
    /// Name when there is no string.
    pub name: String,
    /// Price, renown.
    pub price: f64,
    /// Already on the boat.
    pub fitted: bool,
    /// Why it cannot be bought now, `None`: it can.
    pub refusal: Option<Said>,
    /// Lines of the data sheet (dates, days in the yard, ...).
    pub sheet: Vec<String>,
}

/// A category of a dockyard tab (a gun position, an equipment kind).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DockCategory {
    /// Menu string of the name (`None`: [`DockCategory::name`]).
    pub name_string: Option<u32>,
    /// Name when there is no string.
    pub name: String,
    /// The things on sale.
    pub rows: Vec<DockRow>,
}

/// The dockyard of a career: renown and the six tabs (U-boats, conning towers, weapons,
/// torpedoes, equipment, specials).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DockyardView {
    /// Renown to spend.
    pub renown: f64,
    /// Boat picture (0 Type II, 1 VII, 2 IX, 3 XXI).
    pub picture: usize,
    /// The tabs' categories.
    pub tabs: [Vec<DockCategory>; 6],
}

/// One man in the barracks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ManView {
    /// Career id.
    pub id: u32,
    /// Name.
    pub name: String,
    /// Menu string of the rank.
    pub rank_string: u32,
    /// 0 sailors, 1 petty officers, 2 officers.
    pub group: usize,
    /// Experience.
    pub experience: f64,
    /// Patrols sailed.
    pub patrols: u32,
    /// Menu strings of the qualifications.
    pub qualifications: Vec<u32>,
    /// Menu strings of the medals.
    pub medals: Vec<u32>,
    /// Aboard (else ashore or a recruit).
    pub aboard: bool,
    /// Wounded (in hospital).
    pub wounded: bool,
    /// Price to enlist (recruits).
    pub price: Option<f64>,
    /// His portrait (officers: one of the data's six officer faces with the cap,
    /// [`portrait_strip`]).
    pub portrait: Option<usize>,
    /// Extra hit points, morale and fatigue his medals give (the file's resilience,
    /// morale and endurance).
    pub bonuses: [f64; 3],
}

/// A compartment of the boat in the barracks' pictures.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BerthView {
    /// The crew compartment id (0 bridge .. 11 damage control team; its title is menu
    /// string 245 + id, as on the crew page).
    pub compartment: usize,
    /// Places in it.
    pub capacity: usize,
    /// The men in it ([`ManView::id`]).
    pub men: Vec<u32>,
}

/// A crew medal the career can give.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MedalView {
    /// The desk's code ([`CrewOrder::Award`]).
    pub code: u8,
    /// Menu string of its name.
    pub string: u32,
    /// Menu string of its choice in the awards mode (`Page barracks`, strings 330..338).
    pub choice: u32,
    /// Earned and not yet given.
    pub pending: u32,
}

/// The barracks of a career.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarracksView {
    /// Renown to spend.
    pub renown: f64,
    /// The boat's men.
    pub men: Vec<ManView>,
    /// Men to enlist.
    pub recruits: Vec<ManView>,
    /// Per group: (aboard, minimum, maximum).
    pub counts: [(usize, usize, usize); 3],
    /// Promotions to give.
    pub promotions: u32,
    /// The crew medals with the number to give.
    pub medals: Vec<MedalView>,
    /// The boat's compartments with their men (the pictures).
    pub berths: Vec<BerthView>,
    /// Cutaway picture (0 Type II, 1 VII, 2 IX, 3 XXI).
    pub boat_type: usize,
    /// The boat line (`U-2 TypeIIA`).
    pub boat: String,
    /// The date (year, month, day).
    pub date: (i32, u32, u32),
}

/// A barracks order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewOrder {
    /// Enlist a recruit.
    Enlist(u32),
    /// Send a man ashore.
    Dismiss(u32),
    /// Give a man a pending promotion.
    Promote(u32),
    /// Give a man a pending medal ([`MedalView::code`]).
    Award(u32, u8),
    /// Give a man a qualification (its menu string, 365 Watchman .. 373 Repair).
    Qualify(u32, u32),
    /// Move a man to a compartment ([`BerthView::compartment`]) for the next patrol.
    Assign(u32, usize),
}

/// One piece of a captain's log line: a menu string filled with its arguments, or text.
#[derive(Debug, Clone, PartialEq)]
pub enum Word {
    /// A menu string (first alternative) and its `%` arguments.
    Str(u32, Vec<WordArg>),
    /// Plain text (a name, a number).
    Text(String),
}

/// An argument of a [`Word::Str`].
#[derive(Debug, Clone, PartialEq)]
pub enum WordArg {
    /// Text (`%s`).
    Text(String),
    /// A menu string as text (`%s`).
    Str(u32),
    /// A month's name (1..12, menu strings 691..702) as text (`%s`).
    Month(u32),
    /// An integer (`%d`).
    Int(i64),
    /// A real number (`%f`).
    Float(f64),
}

/// One line of the captain's log: its date and its words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogLine {
    /// (year, month, day).
    pub date: (i32, u32, u32),
    /// The words, shown one after another.
    pub words: Vec<Word>,
}

/// The file name stem of officer face `k` (0..5): `Off0<a><b>`, `a` 1..3 the face, `b` 2
/// or 4 the brown or blue jacket with the peaked cap (`b` 1 and 3 are without; read from
/// the pictures, as the crew page at sea reads them).
fn portrait_stem(k: usize) -> String {
    let k = k % 6;
    crate::assets::officer_face_stem(k % 3 + 1, 2 + 2 * (k / 3))
}

/// The portrait strip of officer face `k` (`Off0<a><b>_0`, 32 × 40 cells: 0 the man, +1
/// lit, 2 framed red, 4 all red), for the barracks' seats.
pub fn portrait_strip(k: usize) -> String {
    format!("{}_0.tga", portrait_stem(k))
}

/// The photograph of officer face `k` (`Off0<a><b>`, the face in its top 64 × 80 texels),
/// for the personnel files.
pub fn portrait_photo(k: usize) -> String {
    format!("{}.tga", portrait_stem(k))
}

/// First menu string of the month names (691 January .. 702 December).
const MONTH_STRINGS: u32 = 691;

fn month(cx: &ScreenCtx<'_>, m: u32) -> String {
    cx.string(MONTH_STRINGS + m.clamp(1, 12) - 1)
}

/// A date in the data's style (`September 1, 1939`, as string 98 writes dates).
fn date_text(cx: &ScreenCtx<'_>, (y, m, d): (i32, u32, u32)) -> String {
    format!("{} {d}, {y}", month(cx, m))
}

/// A log line's words in the data's text.
fn words_text(cx: &ScreenCtx<'_>, words: &[Word]) -> String {
    let parts: Vec<String> = words
        .iter()
        .map(|w| match w {
            Word::Text(t) => t.clone(),
            Word::Str(s, args) => {
                let texts: Vec<Option<String>> = args
                    .iter()
                    .map(|a| match a {
                        WordArg::Text(t) => Some(t.clone()),
                        WordArg::Str(s) => Some(cx.string(*s)),
                        WordArg::Month(m) => Some(month(cx, *m)),
                        WordArg::Int(_) | WordArg::Float(_) => None,
                    })
                    .collect();
                let fargs: Vec<Arg<'_>> = args
                    .iter()
                    .zip(&texts)
                    .map(|(a, t)| match (a, t) {
                        (WordArg::Int(i), _) => Arg::from(*i),
                        (WordArg::Float(f), _) => Arg::from(*f),
                        (_, Some(t)) => Arg::Str(t.as_str()),
                        (_, None) => Arg::Str(""),
                    })
                    .collect();
                format(&cx.string(*s), &fargs)
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    parts.join(" ")
}

/// A flotilla the player may ask for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlotillaView {
    /// Flotilla index (the desk's).
    pub index: usize,
    /// Menu string of the name.
    pub name_string: u32,
    /// The current flotilla.
    pub current: bool,
    /// Why a transfer is refused, `None`: it may be asked for.
    pub refusal: Option<Said>,
}

/// The log pages of a career.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogsView {
    /// The captain's log, oldest first, in the data's words.
    pub history: Vec<LogLine>,
    /// Decorations held (the data's player decorations, in order).
    pub decorations: Vec<bool>,
    /// The aces list: (name, tonnage), the player among them.
    pub aces: Vec<(String, f64)>,
    /// Personnel files: one page per man of the boat.
    pub files: Vec<ManView>,
    /// Flotillas for TRANSFER.
    pub flotillas: Vec<FlotillaView>,
}

/// An answer of the desk: the data's menu string when it has one, else plain text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Said {
    /// Menu string.
    pub string: Option<u32>,
    /// Text when there is no string.
    pub text: String,
}

impl Said {
    fn show(&self, cx: &ScreenCtx<'_>) -> String {
        name_of(cx, self.string, &self.text)
    }
}

/// The game's side of the career pages. Every call on a career names its save; changes
/// are written to it.
pub trait CareerDesk: Send + Sync {
    /// The selectable career starts of the data set (`Flotilla.cfg`), in file order.
    fn starts(&self) -> Vec<CareerStart>;
    /// The career saves in `dir` the running data can read, newest first.
    fn saved_careers(&self, dir: &Path) -> Vec<SavedCareer>;
    /// The career saved at `path` (`None`: missing, damaged, newer or of other data).
    fn saved_career(&self, path: &Path) -> Option<SavedCareer>;
    /// The dockyard.
    fn dockyard(&self, career: &Path) -> Option<DockyardView>;
    /// Buys a dockyard row ([`DockRow::key`]); `Err`: why not.
    fn buy(&self, career: &Path, key: &str) -> Result<(), Said>;
    /// The barracks.
    fn barracks(&self, career: &Path) -> Option<BarracksView>;
    /// A barracks order; `Err`: why not.
    fn crew(&self, career: &Path, order: CrewOrder) -> Result<(), Said>;
    /// The log pages.
    fn logs(&self, career: &Path) -> Option<LogsView>;
    /// Asks for a transfer; `Ok`/`Err`: the answer.
    fn transfer(&self, career: &Path, flotilla: usize) -> Result<Said, Said>;
}

static DESK: RwLock<Option<Arc<dyn CareerDesk>>> = RwLock::new(None);

/// Registers the game's career desk.
pub fn set_career_desk(desk: Option<Arc<dyn CareerDesk>>) {
    if let Ok(mut d) = DESK.write() {
        *d = desk;
    }
}

/// The registered career desk.
pub fn career_desk() -> Option<Arc<dyn CareerDesk>> {
    DESK.read().ok().and_then(|d| d.clone())
}

/// Menu strings of the career pages (the data's `menu` text).
pub mod desk_strings {
    /// "Renown|%.0f" (the dockyard's renown line).
    pub const RENOWN_VALUE: u32 = 1911;
    /// Not enough renown.
    pub const NOT_ENOUGH_RENOWN: u32 = 48;
    /// "Confirm" (the dockyard's validate button).
    pub const CONFIRM: u32 = 87;
    /// U-boat tab names (U-Boats, Conning Towers, Weapons, Torpedoes, Equipment, Specials).
    pub const TABS: [u32; 6] = [72, 73, 74, 75, 76, 77];
    /// Group names (officers, petty officers, sailors).
    pub const GROUPS: [u32; 3] = [82, 83, 84];
}

fn set_named(cx: &mut ScreenCtx<'_>, name: &str, text: impl Into<String>) {
    let id = cx.item_named(name);
    cx.set_text(id, text);
}

fn name_of(cx: &ScreenCtx<'_>, string: Option<u32>, name: &str) -> String {
    match string {
        Some(s) if !cx.string(s).is_empty() => cx.string(s),
        _ => name.to_string(),
    }
}

/// Tells the player why.
fn refuse(cx: &mut ScreenCtx<'_>, said: &Said) -> Nav {
    let text = said.show(cx);
    cx.emit(Action::NotAvailable("career: refused"));
    tracing::info!("career: refused: {text}");
    Nav::Ask(super::Dialog {
        tag: "career refusal",
        title: String::new(),
        text,
        buttons: vec!["OK".to_string()],
    })
}

// ---------------------------------------------------------------------------------------
// Dockyard.

/// UBOAT (`Page Uboat`): the tabs (radios), the categories (`List`), what is on sale in
/// the selected one (`ListWeapons`), its data sheet (`RdScroll`), renown and CONFIRM.
#[derive(Debug)]
pub struct Dockyard {
    career: PathBuf,
    view: DockyardView,
    tab: usize,
    category: usize,
    row: Option<usize>,
}

impl Dockyard {
    /// The dockyard of a career save.
    pub fn new(career: PathBuf) -> Self {
        Dockyard {
            career,
            view: DockyardView::default(),
            tab: 0,
            category: 0,
            row: None,
        }
    }

    fn reload(&mut self) {
        if let Some(v) = career_desk().and_then(|d| d.dockyard(&self.career)) {
            self.view = v;
        }
    }

    fn categories(&self) -> &[DockCategory] {
        &self.view.tabs[self.tab]
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        for (i, text) in desk_strings::TABS.iter().enumerate() {
            // The tab radio, by its text (its panel's group has the same name).
            if let Some(id) = cx.item_by_text(*text, Some(ItemKind::Radio)) {
                cx.state.set_selected(id, i == self.tab);
            }
        }
        let renown = format(
            &cx.string(desk_strings::RENOWN_VALUE),
            &[Arg::from(self.view.renown)],
        );
        set_named(cx, "Renown", renown);
        if let Some(id) = cx.item_named("Uboat") {
            cx.state.set_value(id, self.view.picture);
        }
        let cats: Vec<String> = self
            .categories()
            .iter()
            .map(|c| name_of(cx, c.name_string, &c.name))
            .collect();
        if let Some(list) = cx.item_named("List") {
            let n = cats.len();
            cx.state.set_rows(list, cats);
            cx.state
                .select_row(list, (n > 0).then_some(self.category), 1);
        }
        let rows: Vec<String> = self
            .categories()
            .get(self.category)
            .map(|c| {
                c.rows
                    .iter()
                    .map(|r| {
                        let mark = if r.fitted { "* " } else { "" };
                        format!("{mark}{}", name_of(cx, r.name_string, &r.name))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(list) = cx.item_named("ListWeapons") {
            cx.state.set_rows(list, rows);
            cx.state.select_row(list, self.row, 1);
        }
        let header = cx.string(desk_strings::TABS[self.tab]);
        set_named(cx, "RdType", header);
        let sheet = self.selected().map_or(String::new(), |r| {
            let mut lines = vec![name_of(cx, r.name_string, &r.name)];
            lines.push(format!("{:.0}", r.price));
            lines.extend(r.sheet.iter().cloned());
            if let Some(s) = &r.refusal {
                lines.push(s.show(cx));
            }
            lines.join("|")
        });
        set_named(cx, "RdScroll", sheet);
    }

    fn selected(&self) -> Option<&DockRow> {
        self.categories()
            .get(self.category)
            .and_then(|c| c.rows.get(self.row?))
    }
}

impl Screen for Dockyard {
    fn name(&self) -> &'static str {
        "uboat"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Uboat"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if career_desk().is_none() {
            cx.emit(Action::NotAvailable("uboat"));
        }
        self.reload();
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Clicked(id) => {
                let tab = (0..6).find(|&i| {
                    cx.item_by_text(desk_strings::TABS[i], Some(ItemKind::Radio)) == Some(id)
                });
                if let Some(t) = tab {
                    self.tab = t;
                    self.category = 0;
                    self.row = None;
                    self.show(cx);
                } else if cx.is_named(id, "Validate") {
                    let Some(r) = self.selected().cloned() else {
                        return Nav::Stay;
                    };
                    let Some(desk) = career_desk() else {
                        return Nav::Stay;
                    };
                    if let Err(s) = desk.buy(&self.career, &r.key) {
                        return refuse(cx, &s);
                    }
                    self.reload();
                    self.show(cx);
                }
            }
            UiEvent::Selected { item, row } => {
                if cx.is_named(item, "List") {
                    self.category = row;
                    self.row = None;
                    self.show(cx);
                } else if cx.is_named(item, "ListWeapons") {
                    self.row = Some(row);
                    self.show(cx);
                }
            }
            _ => {}
        }
        Nav::Stay
    }
}

// ---------------------------------------------------------------------------------------
// Barracks.

/// The awards mode's tabs (`Page barracks` radios, strings 1750..1752).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AwardTab {
    Promotions,
    Medals,
    Qualifications,
}

impl AwardTab {
    const ALL: [AwardTab; 3] = [
        AwardTab::Promotions,
        AwardTab::Medals,
        AwardTab::Qualifications,
    ];
}

/// A man being dragged in the compartment pictures.
#[derive(Debug, Clone, Copy)]
struct ManDrag {
    /// (model compartment, man) as [`Crew::man_at`] gives.
    man: (usize, usize),
    /// His figure or seat.
    item: ItemId,
    /// Where the press was (screen pixels).
    start: (f32, f32),
    /// Canvas → screen scale of the page.
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// Pointer travel (screen pixels) that turns a press on a man into a drag.
const DRAG_START: f32 = 4.0;

/// CREW (`Page barracks`): the boat's compartment pictures filled with the career's men
/// (the crew page's binding, `hud::pages::Crew`; officers' portraits from the data) where a
/// man is dragged to another compartment for the next patrol; the groups (radios), the men
/// of the group (the boat's, then the recruits, in the bottom list; a click moves to the
/// next man), his file, ENLIST, DISMISS and AWARDS. AWARDS opens the awards mode: the
/// promotions, medals and qualifications tabs with the medal and qualification choices;
/// a click on a man (his figure, or his file for the selected one) gives him the chosen one.
#[derive(Debug)]
pub struct BarracksPage {
    career: PathBuf,
    view: BarracksView,
    group: usize,
    cursor: usize,
    crew: Option<Crew>,
    model: CrewModel,
    /// Per model compartment, the men's ids in figure order.
    berth_men: Vec<Vec<u32>>,
    /// Seats showing a portrait (reset before each show).
    portrayed: Vec<ItemId>,
    drag: Option<ManDrag>,
    awards: Option<AwardTab>,
    medal: Option<u8>,
    qualification: Option<u32>,
}

/// The bottom list's columns (names, ranks, values; `Page barracks`).
const LIST_COLUMNS: [u32; 3] = [0x6700_0389, 0x6700_038A, 0x6700_038B];
/// The selected man's file lines (`Page barracks`).
const FILE_LINES: [u32; 6] = [
    0x6700_B001,
    0x6700_B002,
    0x6700_B003,
    0x6700_B004,
    0x6700_B005,
    0x6700_B006,
];
/// The renown value under CURRENT RENOWN (`Page barracks`).
const RENOWN_ITEM: u32 = 0x6700_001E;
/// The awards mode's tab radios (Promotions 1750, Medals 1751, Qualifications 1752).
const AWARD_TABS: [u32; 3] = [0x6700_0541, 0x6700_0542, 0x6700_0543];
/// The medal choices (strings 330..333, 336..338), top to bottom.
const MEDAL_CHOICES: std::ops::RangeInclusive<u32> = 0x6700_1613..=0x6700_1619;
/// The 32 × 32 texts beside the medal choices (*ours*: the number of each to give).
const MEDAL_COUNTS: std::ops::RangeInclusive<u32> = 0x6700_061B..=0x6700_0621;
/// The qualification choices (strings 365..373), top to bottom.
const QUALIFICATION_CHOICES: std::ops::RangeInclusive<u32> = 0x6700_1642..=0x6700_164A;
/// First qualification string (365 Watchman).
const QUALIFICATION_STRING: u32 = 365;
/// The text beside the tabs (*ours*: the promotions to give).
const PROMOTIONS_COUNT: u32 = 0x6700_0641;
/// First compartment title string (245 `bridge`; the crew page's check boxes).
const COMPARTMENT_STRING: u32 = 245;
/// Menu strings of the file's labels: `Experience:`, `Patrols:`.
const EXPERIENCE_LABEL: u32 = 1951;
const PATROLS_LABEL: u32 = 233;
/// `Was wounded on last patrol`.
const WOUNDED_LINE: u32 = 1766;
/// `Select a crewman to assign a medal`.
const SELECT_FOR_MEDAL: u32 = 1761;
/// A seat portrait's cell in the strip (32 × 40 of 256 × 64).
const SEAT_CELL: (f32, f32) = (32.0 / 256.0, 40.0 / 64.0);

impl BarracksPage {
    /// The barracks of a career save.
    pub fn new(career: PathBuf) -> Self {
        BarracksPage {
            career,
            view: BarracksView::default(),
            group: 2,
            cursor: 0,
            crew: None,
            model: CrewModel::default(),
            berth_men: Vec::new(),
            portrayed: Vec::new(),
            drag: None,
            awards: None,
            medal: None,
            qualification: None,
        }
    }

    fn reload(&mut self, cx: &ScreenCtx<'_>) {
        if let Some(v) = career_desk().and_then(|d| d.barracks(&self.career)) {
            self.view = v;
        }
        self.build_model(cx);
    }

    /// The crew page's model of the barracks: a box per compartment of the boat, a figure
    /// per man (officer or sailor, the wounded marked), the bar the share of places filled
    /// (*ours*: in base no crew works).
    fn build_model(&mut self, cx: &ScreenCtx<'_>) {
        let v = &self.view;
        let man = |id: u32| v.men.iter().find(|m| m.id == id);
        self.berth_men = v.berths.iter().map(|b| b.men.clone()).collect();
        self.model = CrewModel {
            date: date_text(cx, v.date),
            boat: v.boat.clone(),
            hull_integrity: 1.0,
            boat_type: v.boat_type,
            compartments: v
                .berths
                .iter()
                .map(|b| {
                    let n = b.men.len();
                    CompartmentModel {
                        name: cx
                            .string(COMPARTMENT_STRING + b.compartment as u32)
                            .to_ascii_lowercase(),
                        efficiency: (n as f32 / b.capacity.max(1) as f32).min(1.0),
                        crew: b
                            .men
                            .iter()
                            .map(|&id| {
                                let m = man(id);
                                crew_look(
                                    m.is_some_and(|m| m.group == 2),
                                    m.is_some_and(|m| m.wounded),
                                    false,
                                )
                            })
                            .collect(),
                        members: (0..n.min(usize::from(u16::MAX)) as u16).collect(),
                        dead: vec![false; n],
                        capacity: b.capacity,
                    }
                })
                .collect(),
        };
    }

    fn listed(&self) -> Vec<&ManView> {
        self.view
            .men
            .iter()
            .chain(self.view.recruits.iter())
            .filter(|m| m.group == self.group)
            .collect()
    }

    fn selected(&self) -> Option<&ManView> {
        self.listed().get(self.cursor).copied()
    }

    /// Where man `id` is in the pictures ((model compartment, man)).
    fn place_of(&self, id: u32) -> Option<(usize, usize)> {
        self.berth_men
            .iter()
            .enumerate()
            .find_map(|(c, v)| v.iter().position(|&m| m == id).map(|k| (c, k)))
    }

    fn man_at(&self, place: (usize, usize)) -> Option<&ManView> {
        let id = *self.berth_men.get(place.0)?.get(place.1)?;
        self.view.men.iter().find(|m| m.id == id)
    }

    /// Selects man `id` in the list (his group, his row).
    fn select(&mut self, id: u32) {
        let Some(g) = self.view.men.iter().find(|m| m.id == id).map(|m| m.group) else {
            return;
        };
        self.group = g;
        if let Some(i) = self.listed().iter().position(|m| m.id == id) {
            self.cursor = i;
        }
    }

    fn show(&mut self, cx: &mut ScreenCtx<'_>) {
        let listed: Vec<ManView> = self.listed().into_iter().cloned().collect();
        self.cursor = self.cursor.min(listed.len().saturating_sub(1));
        self.show_pictures(cx);
        let mut cols = [Vec::new(), Vec::new(), Vec::new()];
        for (i, m) in listed.iter().enumerate() {
            let mark = if i == self.cursor { "> " } else { "" };
            let state = if m.aboard {
                ""
            } else if m.price.is_some() {
                " +"
            } else {
                " -"
            };
            cols[0].push(format!("{mark}{}{state}", m.name));
            cols[1].push(cx.string(m.rank_string));
            cols[2].push(format!("{:.0}", m.price.unwrap_or(m.experience)));
        }
        for (k, col) in cols.into_iter().enumerate() {
            let id = cx.item(LIST_COLUMNS[k]);
            cx.set_text(id, col.join("|"));
            cx.show(id, self.awards.is_none());
        }
        for (k, g) in desk_strings::GROUPS.iter().enumerate() {
            let id = cx.item_by_text(*g, Some(ItemKind::Radio));
            if let Some(id) = id {
                cx.state.set_selected(id, 2 - k == self.group);
            }
        }
        let file = self.selected().cloned().map(|m| {
            let quals: Vec<String> = m.qualifications.iter().map(|q| cx.string(*q)).collect();
            let medals: Vec<String> = m.medals.iter().map(|q| cx.string(*q)).collect();
            [
                m.name.clone(),
                cx.string(m.rank_string),
                format!(
                    "{} {:.0}   {} {}",
                    cx.string(EXPERIENCE_LABEL),
                    m.experience,
                    cx.string(PATROLS_LABEL),
                    m.patrols
                ),
                quals.join(", "),
                medals.join(", "),
                if m.wounded {
                    cx.string(WOUNDED_LINE)
                } else {
                    String::new()
                },
            ]
        });
        for (k, line) in FILE_LINES.iter().enumerate() {
            let id = cx.item(*line);
            let text = file.as_ref().map_or(String::new(), |f| f[k].clone());
            cx.set_text(id, text);
        }
        let id = cx.item(RENOWN_ITEM);
        cx.set_text(id, format!("{:.0}", self.view.renown));
        self.show_awards(cx);
    }

    /// The compartment pictures: the men's figures, the officers' portraits in the seats.
    fn show_pictures(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(crew) = self.crew.as_ref() else {
            return;
        };
        let lit = self
            .drag
            .map(|d| d.man)
            .or_else(|| self.selected().and_then(|m| self.place_of(m.id)));
        crew.show(cx.ui, cx.state, &self.model, lit, None, false);
        for id in self.portrayed.drain(..) {
            cx.state.set_image(id, None);
            cx.state.set_image_crop(id, None);
        }
        for (item, c, k) in crew.seats(&self.model) {
            let Some(m) = self.man_at((c, k)) else {
                continue;
            };
            let Some(p) = m.portrait else { continue };
            let cell = if m.wounded { 2.0 } else { 0.0 } + f32::from(u8::from(lit == Some((c, k))));
            cx.state.set_image(item, Some(portrait_strip(p)));
            cx.state.set_image_crop(
                item,
                Some([cell * SEAT_CELL.0, 0.0, SEAT_CELL.0, SEAT_CELL.1]),
            );
            self.portrayed.push(item);
        }
    }

    /// The awards mode's items: shown only in it, the chosen tab's choices.
    fn show_awards(&self, cx: &mut ScreenCtx<'_>) {
        let tab = self.awards;
        for (k, t) in AWARD_TABS.iter().enumerate() {
            let id = cx.item(*t);
            cx.show(id, tab.is_some());
            if let Some(id) = id {
                cx.state.set_selected(id, tab == Some(AwardTab::ALL[k]));
            }
        }
        let medals = tab == Some(AwardTab::Medals);
        for (choice, count) in MEDAL_CHOICES.zip(MEDAL_COUNTS) {
            let (choice, count) = (cx.item(choice), cx.item(count));
            let medal = choice.and_then(|c| {
                let text = cx
                    .ui
                    .tree
                    .node(c)
                    .and_then(|n| cx.ui.tree.layout.items[n].text)?;
                self.view.medals.iter().find(|m| m.choice == text)
            });
            cx.show(choice, medals && medal.is_some());
            cx.show(count, medals && medal.is_some());
            if let Some(m) = medal {
                if let Some(c) = choice {
                    cx.state.set_selected(c, self.medal == Some(m.code));
                }
                cx.set_text(count, m.pending.to_string());
            }
        }
        let quals = tab == Some(AwardTab::Qualifications);
        for c in QUALIFICATION_CHOICES {
            let id = cx.item(c);
            cx.show(id, quals);
            let s = QUALIFICATION_STRING + (c - QUALIFICATION_CHOICES.start());
            if let Some(id) = id {
                cx.state.set_selected(id, self.qualification == Some(s));
            }
        }
        let count = cx.item(PROMOTIONS_COUNT);
        cx.show(count, tab == Some(AwardTab::Promotions));
        cx.set_text(count, self.view.promotions.to_string());
    }

    fn order(&mut self, cx: &mut ScreenCtx<'_>, order: CrewOrder) -> Nav {
        let Some(desk) = career_desk() else {
            return Nav::Stay;
        };
        if let Err(s) = desk.crew(&self.career, order) {
            self.show(cx);
            return refuse(cx, &s);
        }
        self.reload(cx);
        self.show(cx);
        Nav::Stay
    }

    /// Gives man `id` what the awards mode has chosen.
    fn give(&mut self, cx: &mut ScreenCtx<'_>, id: u32) -> Nav {
        let order = match self.awards {
            Some(AwardTab::Promotions) => CrewOrder::Promote(id),
            Some(AwardTab::Medals) => match self.medal {
                Some(m) => CrewOrder::Award(id, m),
                None => return refuse(cx, &said_string(SELECT_FOR_MEDAL)),
            },
            Some(AwardTab::Qualifications) => match self.qualification {
                Some(q) => CrewOrder::Qualify(id, q),
                None => return Nav::Stay,
            },
            None => return Nav::Stay,
        };
        self.order(cx, order)
    }

    /// A click on a man in the pictures: selects him; in the awards mode gives him the
    /// chosen award.
    fn man_clicked(&mut self, cx: &mut ScreenCtx<'_>, id: u32) -> Nav {
        self.select(id);
        if self.awards.is_some() {
            return self.give(cx, id);
        }
        self.show(cx);
        Nav::Stay
    }
}

fn said_string(s: u32) -> Said {
    Said {
        string: Some(s),
        text: String::new(),
    }
}

impl Screen for BarracksPage {
    fn name(&self) -> &'static str {
        "barracks"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["barracks"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if career_desk().is_none() {
            cx.emit(Action::NotAvailable("barracks"));
        }
        self.crew = cx.pages.first().map(|&p| Crew::bind(cx.ui, p));
        self.drag = None;
        self.reload(cx);
        self.show(cx);
    }

    fn pointer(&mut self, cx: &mut ScreenCtx<'_>, ev: &PointerEvent) -> Option<Nav> {
        match ev.phase {
            PointerPhase::Down => {
                let crew = self.crew.as_ref()?;
                let (man, item, scale) = ev
                    .under
                    .iter()
                    .find_map(|&(id, s)| crew.man_at(&self.model, id).map(|m| (m, id, s)))?;
                self.drag = Some(ManDrag {
                    man,
                    item,
                    start: (ev.x, ev.y),
                    scale: scale.max(1e-3),
                    moved: false,
                });
                Some(Nav::Stay)
            }
            PointerPhase::Moved => {
                let d = self.drag.as_mut()?;
                let (dx, dy) = (ev.x - d.start.0, ev.y - d.start.1);
                d.moved |= dx.hypot(dy) >= DRAG_START;
                if d.moved {
                    cx.state
                        .set_offset(d.item, Some((dx / d.scale, dy / d.scale)));
                }
                Some(Nav::Stay)
            }
            PointerPhase::Up => {
                let Some(d) = self.drag.take() else {
                    // The awards mode: a click on the selected man's file gives it to him.
                    let on_file = ev.under.iter().any(|u| FILE_LINES.contains(&u.0.0));
                    if self.awards.is_some() && on_file {
                        let id = self.selected().filter(|m| m.aboard)?.id;
                        return Some(self.give(cx, id));
                    }
                    return None;
                };
                cx.state.set_offset(d.item, None);
                let id = *self.berth_men.get(d.man.0)?.get(d.man.1)?;
                if !d.moved {
                    return Some(self.man_clicked(cx, id));
                }
                let crew = self.crew.as_ref()?;
                let target = ev
                    .under
                    .iter()
                    .map(|u| u.0)
                    .filter(|&i| i != d.item)
                    .find_map(|i| crew.compartment_at(&self.model, i));
                let nav = match target.and_then(|t| self.view.berths.get(t)) {
                    Some(b)
                        if Some(b.compartment)
                            != self.view.berths.get(d.man.0).map(|o| o.compartment) =>
                    {
                        let to = b.compartment;
                        self.select(id);
                        self.order(cx, CrewOrder::Assign(id, to))
                    }
                    _ => {
                        self.show(cx);
                        Nav::Stay
                    }
                };
                Some(nav)
            }
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        for (k, g) in desk_strings::GROUPS.iter().enumerate() {
            if cx.item_by_text(*g, Some(ItemKind::Radio)) == Some(id) {
                self.group = 2 - k;
                self.cursor = 0;
                self.show(cx);
                return Nav::Stay;
            }
        }
        if LIST_COLUMNS.iter().any(|c| Some(id) == cx.item(*c)) {
            let n = self.listed().len().max(1);
            self.cursor = (self.cursor + 1) % n;
            self.show(cx);
            return Nav::Stay;
        }
        if let Some(k) = AWARD_TABS.iter().position(|t| Some(id) == cx.item(*t)) {
            self.awards = Some(AwardTab::ALL[k]);
            self.show(cx);
            return Nav::Stay;
        }
        if MEDAL_CHOICES.contains(&id.0) {
            let text = cx
                .ui
                .tree
                .node(id)
                .and_then(|n| cx.ui.tree.layout.items[n].text);
            self.medal = self
                .view
                .medals
                .iter()
                .find(|m| Some(m.choice) == text)
                .map(|m| m.code);
            self.show(cx);
            return Nav::Stay;
        }
        if QUALIFICATION_CHOICES.contains(&id.0) {
            self.qualification =
                Some(QUALIFICATION_STRING + (id.0 - QUALIFICATION_CHOICES.start()));
            self.show(cx);
            return Nav::Stay;
        }
        if cx.is_named(id, "Awards") {
            self.awards = match self.awards {
                Some(_) => None,
                None if self.view.promotions > 0 => Some(AwardTab::Promotions),
                None => Some(AwardTab::Medals),
            };
            self.show(cx);
            return Nav::Stay;
        }
        let Some(man) = self.selected().cloned() else {
            return Nav::Stay;
        };
        let order = if cx.is_named(id, "Enlist") {
            CrewOrder::Enlist(man.id)
        } else if cx.is_named(id, "Dissmis") {
            CrewOrder::Dismiss(man.id)
        } else {
            return Nav::Stay;
        };
        self.order(cx, order)
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if self.awards.take().is_some() {
            self.show(cx);
            return Nav::Stay;
        }
        Nav::Pop
    }
}

// ---------------------------------------------------------------------------------------
// Log pages.

/// Which log page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogPage {
    /// Career history (the captain's log).
    History,
    /// Decorations.
    Awards,
    /// The aces list.
    Aces,
    /// Personnel files.
    Files,
    /// Transfer request.
    Transfer,
}

impl LogPage {
    fn page(self) -> &'static str {
        match self {
            LogPage::History => "Page_CareerHist",
            LogPage::Awards => "Page_Awards",
            LogPage::Aces => "Page_UboatAces",
            LogPage::Files => "Page_PersFiles",
            LogPage::Transfer => "Page_Transfer",
        }
    }
}

/// A log page of the desk (LOGS).
#[derive(Debug)]
pub struct LogPageScreen {
    career: PathBuf,
    which: LogPage,
    view: LogsView,
    page: usize,
    answer: Option<String>,
}

/// The personnel file's labels (menu strings): CREWMAN DESCRIPTION, NAME & RANK,
/// `Experience:`, `Patrols:`, Qualifications, Medals, Resilience, Morale, Endurance.
mod file_strings {
    pub const TITLE: u32 = 1977;
    pub const NAME_RANK: u32 = 1978;
    pub const EXPERIENCE: u32 = 1951;
    pub const PATROLS: u32 = 233;
    pub const QUALIFICATIONS: u32 = 230;
    pub const MEDALS: u32 = 1751;
    pub const RESILIENCE: u32 = 1982;
    pub const MORALE: u32 = 1980;
    pub const ENDURANCE: u32 = 1981;
    pub const WOUNDED: u32 = 1766;
}

/// The photograph on a personnel file (canvas px): the face (64 × 80 texels of the
/// portrait) at the file's top right, inside the `Files` text's rectangle (*ours*: the page
/// has no picture item; the selection marker `Sel`, unused on this page, carries it).
const PHOTO: (f32, f32) = (64.0, 80.0);
/// The photo's inset from the file's top right corner (canvas px, *ours*).
const PHOTO_INSET: f32 = 12.0;

/// The award pictures, one per decoration (`Page_Awards`).
const AWARD_ITEMS: [&str; 6] = ["M1", "M2", "M3", "M4", "M5", "M6"];

impl LogPageScreen {
    /// Log page `which` of a career save.
    pub fn new(career: PathBuf, which: LogPage) -> Self {
        LogPageScreen {
            career,
            which,
            view: LogsView::default(),
            page: 0,
            answer: None,
        }
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        match self.which {
            LogPage::History => {
                let lines: Vec<String> = self
                    .view
                    .history
                    .iter()
                    .map(|l| format!("{}  {}", date_text(cx, l.date), words_text(cx, &l.words)))
                    .collect();
                set_named(cx, "History", lines.join("|"));
            }
            LogPage::Awards => {
                for (k, n) in AWARD_ITEMS.iter().enumerate() {
                    let on = self.view.decorations.get(k).copied().unwrap_or(false);
                    let id = cx.item_named(n);
                    cx.show(id, on);
                }
            }
            LogPage::Aces => {
                let names: Vec<&str> = self.view.aces.iter().map(|a| a.0.as_str()).collect();
                let tons: Vec<String> = self
                    .view
                    .aces
                    .iter()
                    .map(|a| format!("{:.0}", a.1))
                    .collect();
                set_named(cx, "FirstScroll", names.join("|"));
                set_named(cx, "Values(Tones)", tons.join("|"));
            }
            LogPage::Files => self.show_file(cx),
            LogPage::Transfer => {
                for k in 0..8 {
                    let f = self.view.flotillas.get(k);
                    let check = cx.item_named(&format!("FT{}", k + 1));
                    let status = cx
                        .item_named(&format!("Status{}", k + 1))
                        .or_else(|| cx.item_named(&format!("Status {}", k + 1)));
                    for n in [format!("F{}", k + 1), format!("BF{}", k + 1)] {
                        let id = cx.item_named(&n);
                        cx.show(id, f.is_some());
                    }
                    cx.show(check, f.is_some());
                    cx.show(status, f.is_some());
                    if let Some(f) = f {
                        let name = cx.string(f.name_string);
                        cx.set_text(check, name);
                        if let Some(c) = check {
                            cx.state.set_selected(c, f.current);
                        }
                        let s = f.refusal.as_ref().map(|s| s.show(cx)).unwrap_or_default();
                        cx.set_text(status, s);
                    }
                }
                set_named(cx, "Scroll", self.answer.clone().unwrap_or_default());
            }
        }
    }
}

impl LogPageScreen {
    /// A personnel file: the man's name and rank, experience and patrols, his
    /// qualifications and medals and what they give him, under the data's labels; his
    /// photograph (officers) at the top right.
    fn show_file(&self, cx: &mut ScreenCtx<'_>) {
        use file_strings as f;
        let man = self.view.files.get(self.page);
        let text = man.map_or(String::new(), |m| {
            let list = |v: &[u32]| {
                v.iter()
                    .map(|q| cx.string(*q))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut lines = vec![
                cx.string(f::TITLE),
                String::new(),
                cx.string(f::NAME_RANK),
                format!("{} {}", cx.string(m.rank_string), m.name),
                String::new(),
                format!("{} {:.0}", cx.string(f::EXPERIENCE), m.experience),
                format!("{} {}", cx.string(f::PATROLS), m.patrols),
                String::new(),
                cx.string(f::QUALIFICATIONS),
                list(&m.qualifications),
                String::new(),
                cx.string(f::MEDALS),
                list(&m.medals),
                String::new(),
                format!("{}: +{:.0}", cx.string(f::RESILIENCE), m.bonuses[0]),
                format!("{}: +{:.0}", cx.string(f::MORALE), m.bonuses[1]),
                format!("{}: +{:.0}", cx.string(f::ENDURANCE), m.bonuses[2]),
            ];
            if m.wounded {
                lines.push(String::new());
                lines.push(cx.string(f::WOUNDED));
            }
            lines.join("|")
        });
        set_named(cx, "Files", text);
        let photo = cx.item_named("Sel");
        let file = cx.item_named("Files");
        let rect = file.and_then(|id| {
            let n = cx.ui.tree.node(id)?;
            cx.ui.tree.nodes[n].rect
        });
        let Some(p) = photo else { return };
        match (man.and_then(|m| m.portrait), rect) {
            (Some(k), Some(r)) => {
                cx.state.set_image(p, Some(portrait_photo(k)));
                cx.state
                    .set_image_crop(p, Some([0.0, 0.0, 1.0, PHOTO.1 / 128.0]));
                cx.state.set_canvas_rect(
                    p,
                    Some(crate::tree::Rect::new(
                        r.right() - PHOTO.0 - PHOTO_INSET,
                        r.y + PHOTO_INSET,
                        PHOTO.0,
                        PHOTO.1,
                    )),
                );
                cx.state.set_visible(p, true);
            }
            _ => cx.state.set_visible(p, false),
        }
    }
}

impl Screen for LogPageScreen {
    fn name(&self) -> &'static str {
        match self.which {
            LogPage::History => "career history",
            LogPage::Awards => "awards",
            LogPage::Aces => "u-boat aces",
            LogPage::Files => "personal files",
            LogPage::Transfer => "transfer",
        }
    }

    fn pages(&self) -> Vec<&'static str> {
        vec![self.which.page()]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        match career_desk().and_then(|d| d.logs(&self.career)) {
            Some(v) => self.view = v,
            None => cx.emit(Action::NotAvailable(self.name())),
        }
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let id = match *event {
            UiEvent::Clicked(id) | UiEvent::Toggled(id, _) => id,
            _ => return Nav::Stay,
        };
        match self.which {
            LogPage::Files => {
                let n = self.view.files.len().max(1);
                if cx.is_named(id, "Next") {
                    self.page = (self.page + 1) % n;
                } else if cx.is_named(id, "Prev") {
                    self.page = (self.page + n - 1) % n;
                }
                self.show(cx);
            }
            LogPage::Transfer => {
                if let Some(k) = (0..8).find(|k| cx.is_named(id, &format!("FT{}", k + 1))) {
                    self.page = k;
                    for j in 0..8 {
                        if let Some(c) = cx.item_named(&format!("FT{}", j + 1)) {
                            cx.state.set_selected(c, j == k);
                        }
                    }
                } else if cx.is_named(id, "Transfer")
                    && let Some(f) = self.view.flotillas.get(self.page).cloned()
                    && let Some(desk) = career_desk()
                {
                    let s = match desk.transfer(&self.career, f.index) {
                        Ok(s) | Err(s) => s,
                    };
                    self.answer = Some(s.show(cx));
                    if let Some(v) = desk.logs(&self.career) {
                        self.view = v;
                    }
                    self.show(cx);
                }
            }
            _ => {}
        }
        Nav::Stay
    }
}
