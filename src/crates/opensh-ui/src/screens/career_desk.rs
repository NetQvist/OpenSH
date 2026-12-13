//! The career between patrols (`documentation/ui/README.md`, "Career office"): the dockyard
//! (`Page Uboat`), the barracks (`Page barracks`) and the log pages (`Page_CareerHist`,
//! `Page_Awards`, `Page_UboatAces`, `Page_PersFiles`, `Page_Transfer`).
//!
//! The interface does not know the career's rules (`opensh-campaign` is beside it, not
//! below): the game registers a [`CareerDesk`] ([`set_career_desk`]) that reads a career
//! save, answers with plain view models and carries out the player's choices (buy, enlist,
//! transfer), writing the save. Without a desk the pages are shown as laid out.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use opensh_formats::menu::{ItemId, ItemKind};

use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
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
    /// Medals to give: (menu string, count).
    pub medals: Vec<(u32, u32)>,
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
    /// Give a man a pending medal (the first he may wear).
    Decorate(u32),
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
    /// The captain's log, oldest first.
    pub history: Vec<String>,
    /// Decorations held (the data's player decorations, in order).
    pub decorations: Vec<bool>,
    /// The aces list: (name, tonnage), the player among them.
    pub aces: Vec<(String, f64)>,
    /// Personnel files: one page per man.
    pub files: Vec<String>,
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

/// The game's side of the career pages. Every call names the career save; changes are
/// written to it.
pub trait CareerDesk: Send + Sync {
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
    let id = cx.items_named(name).first().copied();
    cx.set_text(id, text);
}

fn named(cx: &ScreenCtx<'_>, name: &str, id: ItemId) -> bool {
    cx.items_named(name).contains(&id)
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
        if let Some(id) = cx.items_named("Uboat").first().copied() {
            cx.state.set_value(id, self.view.picture);
        }
        let cats: Vec<String> = self
            .categories()
            .iter()
            .map(|c| name_of(cx, c.name_string, &c.name))
            .collect();
        if let Some(list) = cx.items_named("List").first().copied() {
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
        if let Some(list) = cx.items_named("ListWeapons").first().copied() {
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
                } else if named(cx, "Validate", id) {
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
                if named(cx, "List", item) {
                    self.category = row;
                    self.row = None;
                    self.show(cx);
                } else if named(cx, "ListWeapons", item) {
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

/// CREW (`Page barracks`): the groups (radios), the men of the group (the boat's, then the
/// recruits, in the bottom list; a click moves to the next man), his file, ENLIST, DISMISS
/// and AWARDS (a pending promotion, else a pending medal).
#[derive(Debug)]
pub struct BarracksPage {
    career: PathBuf,
    view: BarracksView,
    group: usize,
    cursor: usize,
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
/// Items of the page's awards mode (the promotions/medals/qualifications radios, the
/// medal and qualification choices and their icons), drawn over the crew lists: hidden
/// while the awards mode is not built.
const AWARD_MODE_ITEMS: [std::ops::RangeInclusive<u32>; 5] = [
    0x6700_0541..=0x6700_0543,
    0x6700_1613..=0x6700_1619,
    0x6700_1642..=0x6700_164A,
    0x6700_061B..=0x6700_0621,
    0x6700_0641..=0x6700_0641,
];

impl BarracksPage {
    /// The barracks of a career save.
    pub fn new(career: PathBuf) -> Self {
        BarracksPage {
            career,
            view: BarracksView::default(),
            group: 2,
            cursor: 0,
        }
    }

    fn reload(&mut self) {
        if let Some(v) = career_desk().and_then(|d| d.barracks(&self.career)) {
            self.view = v;
        }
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

    fn show(&mut self, cx: &mut ScreenCtx<'_>) {
        let listed: Vec<ManView> = self.listed().into_iter().cloned().collect();
        self.cursor = self.cursor.min(listed.len().saturating_sub(1));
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
                format!("{:.0} / {}", m.experience, m.patrols),
                quals.join(", "),
                medals.join(", "),
                if m.wounded { "+".into() } else { String::new() },
            ]
        });
        for (k, line) in FILE_LINES.iter().enumerate() {
            let id = cx.item(*line);
            let text = file.as_ref().map_or(String::new(), |f| f[k].clone());
            cx.set_text(id, text);
        }
        let id = cx.item(RENOWN_ITEM);
        cx.set_text(id, format!("{:.0}", self.view.renown));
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
        for r in AWARD_MODE_ITEMS {
            for i in r {
                let id = cx.item(i);
                cx.show(id, false);
            }
        }
        self.reload();
        self.show(cx);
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
        let Some(man) = self.selected().cloned() else {
            return Nav::Stay;
        };
        let order = if named(cx, "Enlist", id) {
            CrewOrder::Enlist(man.id)
        } else if named(cx, "Dissmis", id) {
            CrewOrder::Dismiss(man.id)
        } else if named(cx, "Awards", id) {
            if self.view.promotions > 0 {
                CrewOrder::Promote(man.id)
            } else {
                CrewOrder::Decorate(man.id)
            }
        } else {
            return Nav::Stay;
        };
        let Some(desk) = career_desk() else {
            return Nav::Stay;
        };
        if let Err(s) = desk.crew(&self.career, order) {
            return refuse(cx, &s);
        }
        self.reload();
        self.show(cx);
        Nav::Stay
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
            LogPage::History => set_named(cx, "History", self.view.history.join("|")),
            LogPage::Awards => {
                for (k, n) in AWARD_ITEMS.iter().enumerate() {
                    let on = self.view.decorations.get(k).copied().unwrap_or(false);
                    let id = cx.items_named(n).first().copied();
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
            LogPage::Files => {
                let text = self.view.files.get(self.page).cloned().unwrap_or_default();
                set_named(cx, "Files", text);
            }
            LogPage::Transfer => {
                for k in 0..8 {
                    let f = self.view.flotillas.get(k);
                    let check = cx.items_named(&format!("FT{}", k + 1)).first().copied();
                    let status = cx
                        .items_named(&format!("Status{}", k + 1))
                        .first()
                        .copied()
                        .or_else(|| {
                            cx.items_named(&format!("Status {}", k + 1))
                                .first()
                                .copied()
                        });
                    for n in [format!("F{}", k + 1), format!("BF{}", k + 1)] {
                        let id = cx.items_named(&n).first().copied();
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
                if named(cx, "Next", id) {
                    self.page = (self.page + 1) % n;
                } else if named(cx, "Prev", id) {
                    self.page = (self.page + n - 1) % n;
                }
                self.show(cx);
            }
            LogPage::Transfer => {
                if let Some(k) = (0..8).find(|k| named(cx, &format!("FT{}", k + 1), id)) {
                    self.page = k;
                    for j in 0..8 {
                        if let Some(c) = cx.items_named(&format!("FT{}", j + 1)).first().copied() {
                            cx.state.set_selected(c, j == k);
                        }
                    }
                } else if named(cx, "Transfer", id)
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
