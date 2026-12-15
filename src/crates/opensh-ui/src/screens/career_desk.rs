//! The career between patrols (`documentation/ui/README.md`, "Career office"): the dockyard
//! (`Page Uboat`), the barracks (`Page barracks`) and the log pages (`Page_CareerHist`,
//! `Page_Awards`, `Page_UboatAces`, `Page_PersFiles`, `Page_Transfer`).
//!
//! The interface does not know the career's rules or files (`opensh-campaign` is beside
//! it, not below): the game registers a [`CareerDesk`] ([`super::FrontEndData::career_desk`]) that lists
//! the career starts and the saved careers, reads a career save, answers with plain view
//! models and carries out the player's choices (buy, enlist, transfer), writing the save.
//! Without a desk the pages are shown as laid out, with no starts and no saved careers.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use opensh_formats::menu::{ItemId, ItemKind};

use super::career::{CareerStart, SavedCareer};
use super::{Action, FrontEndData, Nav, PointerEvent, PointerPhase, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::model::{CompartmentModel, CrewModel, crew_look};
use crate::hud::pages::Crew;
use crate::state::UiEvent;
use crate::tree::Rect;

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
    /// A picture of the item shown over the boat while it is chosen (an emblem's virtual
    /// path).
    pub picture: Option<String>,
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
    /// The fitted conning tower (`[CONING_TYPE<i>]`, its picture `conning_barracks_<i>`).
    pub tower: Option<u32>,
    /// The boat's emblem (picture path), drawn on the tower picture at its `PozEmblem`.
    pub emblem: Option<String>,
    /// The fitted guns: (position key `M01`.., `[AMMO_TYPE<i>]` index); their pictures
    /// over the boat come from the tower's file.
    pub guns: Vec<(String, u32)>,
    /// The boat's name (`U-2`) and version (`IIA`).
    pub hull: String,
    pub boat: String,
    /// Captain, rank level, date (the info box).
    pub captain: String,
    pub rank: usize,
    pub date: (i32, u32, u32),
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
    /// The qualification (menu string) his figure's badge shows in the compartment
    /// pictures.
    pub badge: Option<u32>,
    /// Wounded on the last patrol (the file's "Was wounded on last patrol", string 1766;
    /// the wound badge may be given).
    pub wounded_last_patrol: bool,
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
    /// The boat's version name (`IIA`).
    pub boat: String,
    /// The boat's name (`U-2`).
    pub hull: String,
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
    /// The first line (before `||`) of a menu string: a card's title.
    Title(u32),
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
            Word::Title(s) => title(cx, *s),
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
    /// The new-career chart's projection (the profile's `[CAREER CHART]`; `None`: no
    /// markers on the chart).
    fn chart(&self) -> Option<super::career::ChartProjection> {
        None
    }
    /// The career saves in `dir` the running data can read, newest first.
    fn saved_careers(&self, dir: &Path) -> Vec<SavedCareer>;
    /// The career saved at `path` (`None`: missing, damaged, newer or of other data).
    fn saved_career(&self, path: &Path) -> Option<SavedCareer>;
    /// Makes a new career at `start` (its grid drawn, its renown with any academy bonus)
    /// and saves it in `dir` (the set-up page's Start: the office's pages work on it before
    /// the first patrol); `None`: no career for that start or no save written.
    fn new_career(
        &self,
        dir: &Path,
        start: &CareerStart,
        captain: &str,
        realism: &[bool],
        seed: u64,
    ) -> Option<PathBuf>;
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
    /// The career folders of the original game found to import
    /// (`documentation/campaign/career-import.md`).
    fn original_careers(&self) -> Vec<PathBuf>;
    /// Imports the original's career folder `folder` into a new save in `dir` with
    /// `realism`; `Ok`: the save and what was not carried over (the report's lines),
    /// `Err`: why not.
    fn import_career(
        &self,
        dir: &Path,
        folder: &Path,
        realism: &[bool],
    ) -> Result<(PathBuf, Vec<String>), String>;
}

/// The game's career desk as the front end holds it ([`super::FrontEndData::career_desk`]).
#[derive(Clone)]
pub struct DeskRef(pub Arc<dyn CareerDesk>);

impl std::fmt::Debug for DeskRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeskRef")
    }
}

impl DeskRef {
    /// Wraps the game's desk.
    pub fn new(desk: impl CareerDesk + 'static) -> DeskRef {
        DeskRef(Arc::new(desk))
    }
}

/// The game's career desk the front end holds, if any.
pub fn career_desk(data: &FrontEndData) -> Option<Arc<dyn CareerDesk>> {
    data.career_desk.as_ref().map(|d| Arc::clone(&d.0))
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
    match string.map(|s| title(cx, s)) {
        Some(s) if !s.is_empty() => s,
        _ => name.to_string(),
    }
}

/// A menu string's first line (a card's title; the whole of a one-line string).
fn title(cx: &ScreenCtx<'_>, string: u32) -> String {
    let s = cx.string(string);
    s.split("||").next().unwrap_or("").trim().to_string()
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

/// The U-boat tab (its list shows the boats on offer themselves, observed).
const BOAT_TAB: usize = 0;
/// The boats' data sheets: menu strings from 850 whose second alternative names the
/// type (`...;Type IIA`), searched over this range.
const BOAT_SHEETS: std::ops::Range<u32> = 850..865;
/// The small boat pictures of the item header (`Typ<n>_2`, by picture index; read from
/// the files, Likely).
const BOAT_ICONS: [&str; 4] = [
    "data/menu/data/Typ2_2.tga",
    "data/menu/data/Typ7_2.tga",
    "data/menu/data/Typ9_2.tga",
    "data/menu/data/Typ21_2.tga",
];
/// The gun pictures' items over the boat by gun position (`[M01]`.. of the tower's file):
/// the gun and its silhouette item (`<name>s`, not drawn: the file's fourth material "for
/// shadow"; where the original shows it is not observed). Read from the item names
/// (`M1`, `A01`, `A01_1`, `37`, `37_1`, `37_2`; Likely).
const GUN_ITEMS: [(&str, &str); 6] = [
    ("M01", "M1"),
    ("A01", "A01"),
    ("A02", "A01_1"),
    ("S01", "37"),
    ("S02", "37_1"),
    ("S03", "37_2"),
];

/// A picture of the tower's file `data/Menu/cfg/game/conning_barracks_<tower>.cfg`: the
/// material, its crop and the place (positions y-up on the 768 canvas).
pub type TowerPicture = (String, [f32; 4], Rect);

fn tower_file(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<opensh_formats::ini::Ini> {
    use opensh_formats::ini::{Comments, Ini};
    let bytes = vfs
        .read(&format!("data/Menu/cfg/game/conning_barracks_{tower}.cfg"))
        .ok()?;
    Some(Ini::parse(&bytes, Comments::Inline))
}

/// The picture of section `s` keyed `Pos<k>`, `Mat<k> 0`, `Crop<k> 0` (`k` empty for the
/// tower's `[CT]`, the entry's number in a gun position's section).
fn section_picture(s: &opensh_formats::ini::Section, k: &str) -> Option<TowerPicture> {
    let nums = |key: &str| -> Option<Vec<f32>> {
        s.get(key)?
            .split(',')
            .map(|p| p.trim().parse::<f32>().ok())
            .collect()
    };
    let pos = nums(&format!("Pos{k}"))?;
    let crop = nums(&format!("Crop{k} 0"))?;
    let path = s.get(&format!("Mat{k} 0"))?.trim().to_string();
    if path.is_empty() || pos.len() < 4 || crop.len() < 4 {
        return None;
    }
    Some((
        path,
        [crop[0], crop[1], crop[2], crop[3]],
        Rect::new(pos[0], 768.0 - pos[1], pos[2], pos[3]),
    ))
}

/// The conning tower picture over the boat (`[CT]` of the tower's file).
fn tower_picture(cx: &ScreenCtx<'_>, tower: u32) -> Option<TowerPicture> {
    tower_picture_in(&cx.ui.vfs, tower)
}

/// The conning tower picture of tower `tower` (`[CT]` of its file; the dockyard and the
/// crew screen draw it over the boat).
pub fn tower_picture_in(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<TowerPicture> {
    section_picture(tower_file(vfs, tower)?.section("CT")?, "")
}

/// Where tower `tower`'s picture carries the emblem: `PozEmblem` of its file's `[CT]`
/// (x, y-up on the 768 canvas; read as the emblem's top-left corner like the files'
/// `Pos`, Likely: it centres the emblem on the towers' pictures).
pub fn emblem_place(vfs: &opensh_vfs::Vfs, tower: u32) -> Option<(f32, f32)> {
    let file = tower_file(vfs, tower)?;
    let v = file.section("CT")?.get("PozEmblem")?;
    let (x, y) = v.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Every picture the towers' files name (`conning_barracks_<i>.cfg` from 0 up to the
/// first missing), for preloading the pages that draw them.
pub fn tower_picture_paths(vfs: &opensh_vfs::Vfs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tower in 0.. {
        let Some(ini) = tower_file(vfs, tower) else {
            break;
        };
        for e in ini.sections.iter().flat_map(|s| &s.entries) {
            let v = e.value.trim();
            if e.key.to_ascii_lowercase().starts_with("mat")
                && v.contains('.')
                && !out.iter().any(|p| p.eq_ignore_ascii_case(v))
            {
                out.push(v.to_string());
            }
        }
    }
    out
}

/// The pictures of the fitted guns over the boat in the dockyard: per gun item of
/// [`GUN_ITEMS`] (by name) the picture of the gun fitted on its position (`guns`: position
/// key, `[AMMO_TYPE]` index) in tower `tower`'s file, `None` for an empty position or a
/// gun the file does not draw.
pub fn gun_pictures(
    vfs: &opensh_vfs::Vfs,
    tower: Option<u32>,
    guns: &[(String, u32)],
) -> Vec<(&'static str, Option<TowerPicture>)> {
    let file = tower.and_then(|t| tower_file(vfs, t));
    GUN_ITEMS
        .iter()
        .map(|&(pos, name)| {
            let pic = file.as_ref().and_then(|f| {
                let gun = guns.iter().find(|(p, _)| p == pos)?.1;
                gun_picture(f, pos, gun)
            });
            (name, pic)
        })
        .collect()
}

/// The picture of gun `gun` (an `[AMMO_TYPE]` index) on position `pos` (`M01`..) of the
/// tower's file: the entry `k` of the position's section whose `GunIdx<k>` is the gun.
fn gun_picture(ini: &opensh_formats::ini::Ini, pos: &str, gun: u32) -> Option<TowerPicture> {
    let s = ini.section(pos)?;
    let n = s
        .get("Nb")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(8);
    (0..n).find_map(|k| {
        let idx = s.get(&format!("GunIdx{k}"))?.trim().parse::<u32>().ok()?;
        (idx == gun)
            .then(|| section_picture(s, &k.to_string()))
            .flatten()
    })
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

    fn reload(&mut self, data: &FrontEndData) {
        if let Some(v) = career_desk(data).and_then(|d| d.dockyard(&self.career)) {
            self.view = v;
        }
    }

    fn categories(&self) -> &[DockCategory] {
        &self.view.tabs[self.tab]
    }

    /// The rows the page lists: on the U-boat tab the boats the player has or can buy
    /// (observed: only the flotilla's `IIA` in 1939), else the chosen category's.
    fn rows(&self) -> Vec<&DockRow> {
        if self.tab == BOAT_TAB {
            self.categories()
                .iter()
                .flat_map(|c| &c.rows)
                .filter(|r| r.fitted || r.refusal.is_none())
                .collect()
        } else {
            self.categories()
                .get(self.category)
                .map(|c| c.rows.iter().collect())
                .unwrap_or_default()
        }
    }

    fn selected(&self) -> Option<&DockRow> {
        self.rows().get(self.row?).copied()
    }

    /// Chooses the fitted row when none is chosen (observed: the own boat shown).
    fn default_row(&mut self) {
        if self.row.is_none() {
            self.row = self.rows().iter().position(|r| r.fitted);
        }
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        for (i, text) in desk_strings::TABS.iter().enumerate() {
            // The tab radio, by its text (its panel's group has the same name).
            if let Some(id) = cx.item_by_text(*text, Some(ItemKind::Radio)) {
                cx.state.set_selected(id, i == self.tab);
            }
        }
        let v = &self.view;
        // The info box (observed: captain, rank, renown) and the date under it.
        let desc = format!(
            "{}|{}||{}|{}||{}|{:.2}",
            cx.string(super::career::strings::CAPTAIN),
            v.captain,
            cx.string(super::career::office_labels::RANK),
            super::career::rank_name(cx, v.rank),
            cx.string(super::career::office_labels::RENOWN),
            v.renown,
        );
        set_named(cx, "Desc", desc);
        set_named(cx, "Info", date_text(cx, v.date));
        let line = format!("{} Type{}", v.hull, v.boat);
        set_named(cx, "Nume", line.trim().to_string());
        // Not on the page in the observed dockyard: the close box, the marker dots.
        let close = cx.item_named("Close");
        cx.show(close, false);
        for k in 2..=9 {
            let dot = cx.item_named(&format!("Pct{k}"));
            cx.show(dot, false);
        }
        if let Some(id) = cx.item_named("Uboat") {
            cx.state.set_value(id, v.picture);
        }
        // The fitted conning tower over the boat.
        let tower = cx.item_named("ConningT");
        let pic = v.tower.and_then(|t| tower_picture(cx, t));
        cx.show(tower, pic.is_some());
        if let (Some(id), Some((path, crop, rect))) = (tower, pic) {
            cx.state.set_image(id, Some(path));
            cx.state.set_image_crop(id, Some(crop));
            cx.state.set_canvas_rect(id, Some(rect));
        }
        // The fitted guns over the boat (observed: the 1939 IIA's flak on its tower).
        for (name, pic) in gun_pictures(&cx.ui.vfs, v.tower, &v.guns) {
            let item = cx.item_named(name);
            let shadow = cx.item_named(&format!("{name}s"));
            cx.show(shadow, false);
            cx.show(item, pic.is_some());
            if let (Some(id), Some((path, crop, rect))) = (item, pic) {
                cx.state.set_image(id, Some(path));
                cx.state.set_image_crop(id, Some(crop));
                cx.state.set_canvas_rect(id, Some(rect));
            }
        }
        // The emblem on the tower picture (`EMblema`, at the tower's `PozEmblem`): the chosen
        // emblem row's picture while it is chosen, else the boat's.
        let emblem = cx.item_named("EMblema");
        let picture = self
            .selected()
            .and_then(|r| r.picture.clone())
            .or_else(|| v.emblem.clone());
        let place = v.tower.and_then(|t| emblem_place(&cx.ui.vfs, t));
        let size = emblem
            .and_then(|id| cx.ui.tree.node(id))
            .and_then(|n| cx.ui.tree.nodes[n].rect.map(|r| (n, r)));
        let drawn = match (emblem, picture, place, size) {
            (Some(id), Some(path), Some((x, y)), Some((node, r))) => {
                cx.state.set_image(id, Some(path));
                cx.state.set_image_crop(id, None);
                cx.state
                    .set_canvas_rect(id, Some(Rect::new(x, 768.0 - y, r.w, r.h)));
                // The layout lists it before the tower picture: on top of it.
                cx.state.raise(node);
                true
            }
            _ => false,
        };
        cx.show(emblem, drawn);
        let boats = self.tab == BOAT_TAB;
        let names: Vec<String> = self
            .rows()
            .iter()
            .map(|r| {
                let mark = if r.fitted && !boats { "* " } else { "" };
                format!("{mark}{}", name_of(cx, r.name_string, &r.name))
            })
            .collect();
        let cats: Vec<String> = self
            .categories()
            .iter()
            .map(|c| name_of(cx, c.name_string, &c.name))
            .collect();
        let (left, right) = if boats {
            (names, Vec::new())
        } else {
            (cats, names)
        };
        if let Some(list) = cx.item_named("List") {
            let n = left.len();
            cx.state.set_rows(list, left);
            let sel = if boats {
                self.row
            } else {
                (n > 0).then_some(self.category)
            };
            cx.state.select_row(list, sel, 1);
        }
        if let Some(list) = cx.item_named("ListWeapons") {
            cx.state.set_visible(list, !boats);
            cx.state.set_rows(list, right);
            cx.state
                .select_row(list, if boats { None } else { self.row }, 1);
        }
        let selected = self.selected();
        let header = match selected {
            Some(r) if boats => format!("Type{}", r.name),
            Some(r) => name_of(cx, r.name_string, &r.name),
            None => cx.string(desk_strings::TABS[self.tab]),
        };
        set_named(cx, "RdType", header);
        let icon = cx.item_named("RdPict");
        let shown = boats && selected.is_some();
        cx.show(icon, shown);
        if let (Some(id), true) = (icon, shown) {
            let path = BOAT_ICONS.get(v.picture).unwrap_or(&BOAT_ICONS[0]);
            cx.state.set_image(id, Some(path.to_string()));
            // The picture is 256 × 32: drawn at that shape at the item's left.
            let rect = cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect);
            cx.state.set_canvas_rect(
                id,
                rect.map(|r| Rect::new(r.x + 59.0, r.y + 14.0, 88.0, 16.0)),
            );
        }
        let sheet = selected.map_or(String::new(), |r| {
            let mut lines = Vec::new();
            match boats.then(|| boat_sheet(cx, &r.name)).flatten() {
                Some(s) => lines.push(s),
                None => {
                    lines.push(name_of(cx, r.name_string, &r.name));
                    lines.extend(r.sheet.iter().cloned());
                }
            }
            if let Some(s) = &r.refusal {
                lines.push(s.show(cx));
            }
            lines.join("|")
        });
        set_named(cx, "RdScroll", sheet);
        // Renown: the chosen item's price (observed `Renown 0` for the own boat; *ours*:
        // what is already fitted costs nothing).
        let price = selected.map_or(0.0, |r| if r.fitted { 0.0 } else { r.price });
        let renown = format(&cx.string(desk_strings::RENOWN_VALUE), &[Arg::from(price)]);
        set_named(cx, "Renown", renown);
        // CONFIRM only with something to buy (observed absent with the own boat chosen).
        let buy = selected.is_some_and(|r| !r.fitted && r.refusal.is_none());
        let validate = cx.item_named("Validate");
        cx.show(validate, buy);
    }
}

/// A boat's data sheet (the menu string whose second alternative is `Type <name>`), its
/// first alternative with the `|` line breaks.
fn boat_sheet(cx: &ScreenCtx<'_>, name: &str) -> Option<String> {
    let want = format!("Type {name}");
    BOAT_SHEETS.into_iter().find_map(|k| {
        let s = cx.ui.strings.get(k)?;
        let (sheet, title) = s.split_once(';')?;
        title
            .trim()
            .eq_ignore_ascii_case(&want)
            .then(|| sheet.to_string())
    })
}

impl Screen for Dockyard {
    fn name(&self) -> &'static str {
        "uboat"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Uboat"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if career_desk(cx.data).is_none() {
            cx.emit(Action::NotAvailable("uboat"));
        }
        self.reload(cx.data);
        self.default_row();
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
                    self.default_row();
                    self.show(cx);
                } else if cx.is_named(id, "Validate") {
                    let Some(r) = self.selected().cloned() else {
                        return Nav::Stay;
                    };
                    let Some(desk) = career_desk(cx.data) else {
                        return Nav::Stay;
                    };
                    if let Err(s) = desk.buy(&self.career, &r.key) {
                        return refuse(cx, &s);
                    }
                    self.reload(cx.data);
                    self.show(cx);
                }
            }
            UiEvent::Selected { item, row } => {
                if cx.is_named(item, "List") {
                    if self.tab == BOAT_TAB {
                        self.row = Some(row);
                    } else {
                        self.category = row;
                        self.row = None;
                    }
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
    /// The man whose file shows (none at first: observed an empty panel).
    chosen: Option<u32>,
    /// First row shown of the list.
    top: usize,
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

/// The CREWMAN IN BASE list (`Page barracks`; observed three rows with a scroll bar): per
/// row the name and rank texts, the rank board (the sailors' grades and the higher
/// grades' arrays), the figure (a portrait for officers), three qualification badges.
const ROWS: usize = 3;
const ROW_NAME: [u32; ROWS] = [0x6700_B001, 0x6700_B002, 0x6700_B003];
const ROW_RANK: [u32; ROWS] = [0x6700_B004, 0x6700_B005, 0x6700_B006];
const ROW_GRADE_LOW: [u32; ROWS] = [0x2710_0001, 0x2710_0002, 0x2710_0003];
const ROW_GRADE_HIGH: [u32; ROWS] = [0x6700_1001, 0x6700_1002, 0x6700_1003];
const ROW_FIGURE: [u32; ROWS] = [0x2730_0001, 0x2730_0002, 0x2730_0003];
const ROW_BADGES: [[u32; 3]; ROWS] = [
    [0x2706_6001, 0x2706_6002, 0x2706_6003],
    [0x2706_6004, 0x2706_6005, 0x2706_6006],
    [0x2706_6007, 0x2706_6008, 0x2706_6009],
];
/// The rows' renown values: the layout has no item under RENOWN VALUE, so the awards
/// mode's first three count texts (the renown's font) are moved there (*ours*).
const ROW_VALUE: [u32; ROWS] = [0x6700_061B, 0x6700_061C, 0x6700_061D];
/// A row's value: right edge (canvas x; observed `400` ending at about x 478), width.
const ROW_VALUE_RIGHT: f32 = 480.0;
const ROW_VALUE_W: f32 = 60.0;
/// First grade of the higher-grade boards (`0x6700_100k`: grades 3..7; the sailors'
/// arrays grades 0..2).
const GRADE_HIGH_FIRST: usize = 3;
/// First rank string (160 Seaman .. 168 Lieutenant Sr.).
const RANK_STRING: u32 = 160;
/// The list's scroll buttons (up, down) and bar.
const LIST_UP: u32 = 0x6700_0004;
const LIST_DOWN: u32 = 0x6700_0005;
const LIST_BAR: u32 = 0x6700_0006;
/// The layout's list columns (scroll texts over the compartments; not shown: observed
/// nothing there).
const LIST_COLUMNS: [u32; 3] = [0x6700_0389, 0x6700_038A, 0x6700_038B];
/// The chosen man's file (the panel at the right; empty until a man is chosen, observed):
/// name, rank, experience and patrols values, renown value, the wounded line, the
/// qualification icons and names.
const FILE_NAME: u32 = 0x6700_0031;
const FILE_RANK: u32 = 0x6700_0032;
const FILE_EXPERIENCE: u32 = 0x6700_0030;
const FILE_PATROLS: u32 = 0x6700_0034;
const FILE_RENOWN: u32 = 0x6700_001F;
/// "Was wounded on last patrol" (string 1766).
const FILE_WOUNDED: u32 = 0x6700_0630;
const FILE_QUALS: [(u32, u32); 3] = [
    (0x2706_0001, 0x6700_000C),
    (0x2706_0002, 0x6700_000D),
    (0x2706_0003, 0x6700_000E),
];
/// The file's pictures ([`BarracksPage::show_file_pictures`]): the officer's photograph,
/// the large figure, the rank boards of the first and of the higher grades.
const FILE_PHOTO: u32 = 0x2707_0001;
const FILE_FIGURE: u32 = 0x2750_0001;
const FILE_BOARD_LOW: u32 = 0x2708_0001;
const FILE_BOARD_HIGH: u32 = 0x2755_0001;
/// The file's labels (Qualifications, Skills, Patrols, Renown, Experience, CREWMAN
/// DESCRIPTION): shown with a chosen man.
const FILE_LABELS: [u32; 6] = [
    0x6700_0007,
    0x6700_0009,
    0x6700_000A,
    0x6700_000B,
    0x6700_AAAF,
    0x6700_0023,
];
/// The file's items OpenSH does not fill (decorations, skill bars and stars), hidden; the
/// pictures among them ([`FILE_PHOTO`], [`FILE_FIGURE`], the boards) are shown again for a
/// chosen man.
const FILE_UNFILLED: [u32; 23] = [
    0x6700_0008,
    0x6700_0012,
    0x6700_0013,
    0x6700_0014,
    0x6700_0015,
    0x6700_0016,
    0x6700_0017,
    0x6700_0018,
    0x6700_0019,
    0x6700_001A,
    0x6700_0024,
    0x6700_0027,
    0x6700_0028,
    0x6700_0029,
    0x6700_0033,
    0x6700_0073,
    0x6700_00A3,
    0x6700_0130,
    0x6700_0131,
    0x2707_0001,
    0x2708_0001,
    0x2750_0001,
    0x2755_0001,
];
/// Items of the page's use at sea (the crew and damage screen), not in the barracks
/// (observed): the damage-control team's box (title, bar, panel, seat, icon), the top
/// left panel's dark swatch, "assigned to" and its target, the hammer, Validate, the
/// repair silhouette, the hull integrity text, the dockyard's Confirm, the selection mark,
/// the status picture (`CBS03`), the dark panels below the row and the dive-state icons
/// (`crewicon`).
const SEA_ONLY: [u32; 23] = [
    0x2780_0001,
    0x6700_0043,
    0x6700_0044,
    0x6700_0300,
    0x6700_0301,
    0x6700_0302,
    0x6700_0303,
    0x6700_0304,
    0x6700_0305,
    0x6700_0061,
    0x6700_00D1,
    0x6700_0041,
    0x6700_0051,
    0x6700_031B,
    0x6700_0042,
    0x6700_0326,
    0x6700_0328,
    0x6700_0325,
    0x6700_0416,
    0x6700_0329,
    0x6700_0404,
    0x6700_001B,
    0x6700_0020,
];
/// The damage overlays' id groups over the cutaway (`hud::damage`; low byte the
/// compartment or slot + 1), hidden in base.
const SEA_OVERLAYS: [u32; 4] = [0x27A5_0000, 0x27A6_0000, 0x27A7_0000, 0x27A8_0000];
/// The header (top left; observed `U-2 TypeIIA`, then OFFICERS, PETTYOFFICERS, SAILORS,
/// each over a bar with `aboard/maximum`): the boat line (`%s %s%s`, string 80), the
/// labels (the `TOTAL CREW` text), the counts (the `Min Max Crt` text) and the three
/// bars, officers first.
const HEADER_BOAT: u32 = 0x6700_000F;
const HEADER_LABELS: u32 = 0x6700_0010;
const HEADER_COUNTS: u32 = 0x6700_001C;
const HEADER_BARS: [u32; 3] = [0x6700_0900, 0x6700_0901, 0x6700_0902];
/// Where the counts go (canvas, top-down; right of the bars as observed, *ours* to the
/// pixel).
const HEADER_COUNTS_RECT: Rect = Rect {
    x: 302.0,
    y: 98.0,
    w: 60.0,
    h: 100.0,
};
/// The backdrop (`BackPap2` at sea, `Baracs` in base, `Baracs01` in the awards mode:
/// read from the pictures, Likely).
const BACKDROP: u32 = 0x6700_0415;
const BACKDROP_BASE: usize = 1;
const BACKDROP_AWARDS: usize = 2;
/// The date (the page's `Info`).
const INFO: u32 = 0x6700_0021;
/// The renown value under CURRENT RENOWN (`Page barracks`) and its format (string 86
/// `%.02f`; observed `500.00`).
const RENOWN_ITEM: u32 = 0x6700_001E;
const RENOWN_FORMAT: u32 = 86;
/// The boat line's format (string 80 `%s %s%s`: name, `Type`, version; observed
/// `U-2 TypeIIA`).
const BOAT_FORMAT: u32 = 80;
/// The awards mode's medal pictures, the qualification choices' icons and the insignia:
/// shown only in it.
const AWARD_PICTURES: [u32; 17] = [
    0x6700_0612,
    0x6700_0613,
    0x6700_0614,
    0x6700_0615,
    0x6700_0616,
    0x6700_0617,
    0x6700_0618,
    0x6700_0640,
    0x6700_0642,
    0x6700_0643,
    0x6700_0644,
    0x6700_0645,
    0x6700_0646,
    0x6700_0647,
    0x6700_0648,
    0x6700_0649,
    0x6700_064A,
];
/// The damage-control team's compartment id (its box is not in the barracks, observed).
const DAMAGE_CONTROL: usize = 11;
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
            chosen: None,
            top: 0,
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
        if let Some(v) = career_desk(cx.data).and_then(|d| d.barracks(&self.career)) {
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
        // The damage-control team's box belongs to the page at sea (observed).
        let berths: Vec<&BerthView> = v
            .berths
            .iter()
            .filter(|b| b.compartment != DAMAGE_CONTROL)
            .collect();
        self.berth_men = berths.iter().map(|b| b.men.clone()).collect();
        self.model = CrewModel {
            date: date_text(cx, v.date),
            boat: v.boat.clone(),
            hull_integrity: 1.0,
            boat_type: v.boat_type,
            tower: None,
            guns: Vec::new(),
            labels: Vec::new(),
            compartments: berths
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
                                // Petty officers and officers in the brown figure
                                // (observed); officers take the portrait seats.
                                crew_look(
                                    m.is_some_and(|m| m.group >= 1),
                                    m.is_some_and(|m| m.wounded),
                                    false,
                                )
                            })
                            .collect(),
                        officers: b
                            .men
                            .iter()
                            .map(|&id| man(id).is_some_and(|m| m.group == 2))
                            .collect(),
                        members: (0..n.min(usize::from(u16::MAX)) as u16).collect(),
                        dead: vec![false; n],
                        badges: b
                            .men
                            .iter()
                            .map(|&id| {
                                man(id)?
                                    .badge
                                    .map(|q| q.saturating_sub(QUALIFICATION_STRING) as usize)
                            })
                            .collect(),
                        capacity: b.capacity,
                    }
                })
                .collect(),
        };
    }

    /// The men of the CREWMAN IN BASE list in the chosen group: the men ashore and the
    /// recruits (observed: the boat's men are in the pictures, not in the list).
    fn listed(&self) -> Vec<&ManView> {
        self.view
            .men
            .iter()
            .filter(|m| !m.aboard)
            .chain(self.view.recruits.iter())
            .filter(|m| m.group == self.group)
            .collect()
    }

    fn selected(&self) -> Option<&ManView> {
        let id = self.chosen?;
        self.view
            .men
            .iter()
            .chain(self.view.recruits.iter())
            .find(|m| m.id == id)
    }

    /// Where man `id` is in the pictures ((model compartment, man)).
    fn place_of(&self, id: u32) -> Option<(usize, usize)> {
        self.berth_men
            .iter()
            .enumerate()
            .find_map(|(c, v)| v.iter().position(|&m| m == id).map(|k| (c, k)))
    }

    /// The berth of model compartment `k` (the damage-control team's left out).
    fn berth(&self, k: usize) -> Option<&BerthView> {
        self.view
            .berths
            .iter()
            .filter(|b| b.compartment != DAMAGE_CONTROL)
            .nth(k)
    }

    fn man_at(&self, place: (usize, usize)) -> Option<&ManView> {
        let id = *self.berth_men.get(place.0)?.get(place.1)?;
        self.view.men.iter().find(|m| m.id == id)
    }

    /// Chooses man `id`: his file shows (his group's list too when he is in it).
    fn select(&mut self, id: u32) {
        let Some(g) = self
            .view
            .men
            .iter()
            .chain(self.view.recruits.iter())
            .find(|m| m.id == id)
            .map(|m| m.group)
        else {
            return;
        };
        self.chosen = Some(id);
        // His group's list when he is in it (a man of the boat is not).
        let old = self.group;
        self.group = g;
        match self.listed().iter().position(|m| m.id == id) {
            Some(i) if i < self.top || i >= self.top + ROWS => {
                self.top = i.saturating_sub(ROWS - 1);
            }
            Some(_) => {}
            None => self.group = old,
        }
    }

    fn show(&mut self, cx: &mut ScreenCtx<'_>) {
        let listed: Vec<ManView> = self.listed().into_iter().cloned().collect();
        self.top = self.top.min(listed.len().saturating_sub(ROWS));
        self.show_pictures(cx);
        self.show_base(cx);
        let list = self.awards.is_none();
        for r in 0..ROWS {
            self.show_row(cx, r, listed.get(self.top + r).filter(|_| list));
        }
        if let Some(bar) = cx.item(LIST_BAR) {
            let f = if listed.len() > ROWS {
                self.top as f32 / (listed.len() - ROWS) as f32
            } else {
                0.0
            };
            cx.state.set_slider(bar, f);
        }
        for k in LIST_COLUMNS {
            let id = cx.item(k);
            cx.show(id, false);
        }
        for (k, g) in desk_strings::GROUPS.iter().enumerate() {
            let id = cx.item_by_text(*g, Some(ItemKind::Radio));
            if let Some(id) = id {
                cx.state.set_selected(id, 2 - k == self.group);
            }
        }
        self.show_file(cx);
        let renown = format(&cx.string(RENOWN_FORMAT), &[Arg::from(self.view.renown)]);
        let id = cx.item(RENOWN_ITEM);
        cx.set_text(id, renown);
        // Enlist a chosen recruit, dismiss a chosen man of the boat (greyed otherwise,
        // observed with nobody chosen).
        let chosen = self.selected().cloned();
        for (name, on) in [
            ("Enlist", chosen.as_ref().is_some_and(|m| m.price.is_some())),
            (
                "Dissmis",
                chosen.as_ref().is_some_and(|m| m.price.is_none()),
            ),
        ] {
            if let Some(id) = cx.item_named(name) {
                cx.state.set_enabled(id, on);
            }
        }
        self.show_awards(cx);
    }

    /// The page in base: its backdrop, the header, without the items of its use at sea.
    fn show_base(&self, cx: &mut ScreenCtx<'_>) {
        if let Some(id) = cx.item(BACKDROP) {
            let v = if self.awards.is_some() {
                BACKDROP_AWARDS
            } else {
                BACKDROP_BASE
            };
            cx.state.set_value(id, v);
        }
        for k in SEA_ONLY {
            let id = cx.item(k);
            cx.show(id, false);
        }
        for base in SEA_OVERLAYS {
            for low in 1..=0x40 {
                let id = cx.item(base | low);
                cx.show(id, false);
            }
        }
        let date = date_text(cx, self.view.date);
        let id = cx.item(INFO);
        cx.set_text(id, date);
        // `%s %s%s`: the name, "Type" (OpenSH's own line), the version (observed
        // `U-2 TypeIIA`).
        let word = cx.string(super::own::BOAT_TYPE);
        let line = format(
            &cx.string(BOAT_FORMAT),
            &[
                Arg::from(&self.view.hull),
                Arg::from(&word),
                Arg::from(&self.view.boat),
            ],
        );
        let id = cx.item(HEADER_BOAT);
        cx.set_text(id, line.trim().to_string());
        // Officers, petty officers, sailors: label lines over the bars, counts beside.
        let order = [2usize, 1, 0];
        let labels: Vec<String> = order
            .iter()
            .map(|&g| cx.string(desk_strings::GROUPS[2 - g]))
            .collect();
        let id = cx.item(HEADER_LABELS);
        cx.set_text(id, labels.join("||"));
        let counts: Vec<String> = order
            .iter()
            .map(|&g| {
                let (n, _, max) = self.view.counts[g];
                format!("{n}/{max}")
            })
            .collect();
        let id = cx.item(HEADER_COUNTS);
        cx.set_text(id, format!("|{}", counts.join("||")));
        if let Some(id) = id {
            cx.state.set_canvas_rect(id, Some(HEADER_COUNTS_RECT));
        }
        for (k, &g) in order.iter().enumerate() {
            let (n, _, max) = self.view.counts[g];
            if let Some(id) = cx.item(HEADER_BARS[k]) {
                cx.state.set_slider(id, n as f32 / max.max(1) as f32);
            }
        }
    }

    /// Row `r` of the list: `man`'s name, rank, board, figure or portrait, badges, value.
    fn show_row(&self, cx: &mut ScreenCtx<'_>, r: usize, man: Option<&ManView>) {
        let ids = |k: u32| cx.item(k);
        let (name, rank, low, high, figure, value) = (
            ids(ROW_NAME[r]),
            ids(ROW_RANK[r]),
            ids(ROW_GRADE_LOW[r]),
            ids(ROW_GRADE_HIGH[r]),
            ids(ROW_FIGURE[r]),
            ids(ROW_VALUE[r]),
        );
        let badges: Vec<Option<ItemId>> = ROW_BADGES[r].iter().map(|&b| cx.item(b)).collect();
        let Some(m) = man else {
            for id in [name, rank, low, high, figure, value]
                .into_iter()
                .chain(badges)
            {
                cx.show(id, false);
            }
            return;
        };
        let lit = self.chosen == Some(m.id);
        cx.set_text(name, m.name.clone());
        cx.set_text(rank, cx.string(m.rank_string));
        cx.show(name, true);
        cx.show(rank, true);
        let grade = m.rank_string.saturating_sub(RANK_STRING) as usize;
        cx.show(low, grade < GRADE_HIGH_FIRST);
        cx.show(high, grade >= GRADE_HIGH_FIRST);
        if let Some(id) = low {
            cx.state.set_value(id, grade.min(GRADE_HIGH_FIRST - 1));
        }
        if let Some(id) = high {
            cx.state
                .set_value(id, grade.saturating_sub(GRADE_HIGH_FIRST).min(4));
        }
        if let Some(id) = figure {
            cx.state.set_visible(id, true);
            let rect = cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect);
            match m.portrait {
                // Officers: the face (observed), 32 × 40 left of the board.
                Some(p) => {
                    cx.state.set_image(id, Some(portrait_strip(p)));
                    let cell = f32::from(u8::from(lit));
                    cx.state.set_image_crop(
                        id,
                        Some([cell * SEAT_CELL.0, 0.0, SEAT_CELL.0, SEAT_CELL.1]),
                    );
                    cx.state
                        .set_canvas_rect(id, rect.map(|r| Rect::new(r.x - 10.0, r.y, 32.0, 40.0)));
                }
                None => {
                    cx.state.set_image(id, None);
                    cx.state.set_image_crop(id, None);
                    cx.state.set_canvas_rect(id, None);
                    cx.state.set_value(
                        id,
                        crew_look(m.group >= 1, m.wounded, false) + usize::from(lit),
                    );
                }
            }
        }
        for (k, b) in badges.into_iter().enumerate() {
            let q = m.qualifications.get(k).copied();
            cx.show(b, q.is_some());
            if let (Some(b), Some(q)) = (b, q) {
                cx.state
                    .set_value(b, q.saturating_sub(QUALIFICATION_STRING) as usize);
            }
        }
        cx.show(value, true);
        cx.set_text(value, format!("{:.0}", m.price.unwrap_or(m.experience)));
        if let Some(id) = value {
            let y = cx
                .item(ROW_NAME[r])
                .and_then(|n| cx.ui.tree.node(n))
                .and_then(|n| cx.ui.tree.nodes[n].rect)
                .map_or(0.0, |r| r.y);
            cx.state.set_canvas_rect(
                id,
                Some(Rect::new(
                    ROW_VALUE_RIGHT - ROW_VALUE_W,
                    y,
                    ROW_VALUE_W,
                    32.0,
                )),
            );
        }
    }

    /// The chosen man's file (empty with nobody chosen, observed).
    fn show_file(&self, cx: &mut ScreenCtx<'_>) {
        let m = self.selected().cloned().filter(|_| self.awards.is_none());
        let on = m.is_some();
        for k in FILE_LABELS {
            let id = cx.item(k);
            cx.show(id, on);
        }
        for k in FILE_UNFILLED {
            let id = cx.item(k);
            cx.show(id, false);
        }
        let text = |m: &ManView, k: u32| -> String {
            match k {
                FILE_NAME => m.name.clone(),
                FILE_RANK => String::new(),
                FILE_EXPERIENCE => format!("{:.0}", m.experience),
                FILE_PATROLS => m.patrols.to_string(),
                FILE_RENOWN => format!("{:.0}", m.price.unwrap_or(m.experience)),
                _ => String::new(),
            }
        };
        for k in [
            FILE_NAME,
            FILE_RANK,
            FILE_EXPERIENCE,
            FILE_PATROLS,
            FILE_RENOWN,
        ] {
            let id = cx.item(k);
            cx.show(id, on);
            let t = match &m {
                Some(m) if k == FILE_RANK => cx.string(m.rank_string),
                Some(m) => text(m, k),
                None => String::new(),
            };
            cx.set_text(id, t);
        }
        let id = cx.item(FILE_WOUNDED);
        cx.show(
            id,
            m.as_ref()
                .is_some_and(|m| m.wounded || m.wounded_last_patrol),
        );
        self.show_file_pictures(cx, m.as_ref());
        for (k, (icon, label)) in FILE_QUALS.into_iter().enumerate() {
            let q = m.as_ref().and_then(|m| m.qualifications.get(k).copied());
            let (icon, label) = (cx.item(icon), cx.item(label));
            cx.show(icon, q.is_some());
            cx.show(label, q.is_some());
            if let Some(q) = q {
                if let Some(i) = icon {
                    cx.state
                        .set_value(i, q.saturating_sub(QUALIFICATION_STRING) as usize);
                }
                cx.set_text(label, cx.string(q));
            }
        }
    }

    /// The file's pictures of the chosen man (all hidden with nobody chosen): an
    /// officer's photograph (`0x2707_0001`, 64 × 80, its materials left to the engine: the
    /// top of his `Off0<a><b>` face), a petty officer's or a sailor's large figure
    /// (`0x2750_0001`, `petsea00`: cell 0 the brown jacket, 1 the grey leathers, as the
    /// small figures), and the latter's rank board: grades below [`GRADE_HIGH_FIRST`] on the board
    /// array of the first cells (`0x2708_0001`), the others on the one from the fourth
    /// (`0x2755_0001`), the list rows' split (*ours*: the pictures are not observed on a
    /// chosen man).
    fn show_file_pictures(&self, cx: &mut ScreenCtx<'_>, m: Option<&ManView>) {
        let (photo, figure, low, high) = (
            cx.item(FILE_PHOTO),
            cx.item(FILE_FIGURE),
            cx.item(FILE_BOARD_LOW),
            cx.item(FILE_BOARD_HIGH),
        );
        let portrait = m.and_then(|m| m.portrait);
        cx.show(photo, portrait.is_some());
        if let (Some(id), Some(k)) = (photo, portrait) {
            cx.state.set_image(id, Some(portrait_photo(k)));
            cx.state
                .set_image_crop(id, Some([0.0, 0.0, 1.0, PHOTO.1 / 128.0]));
        }
        cx.show(figure, m.is_some() && portrait.is_none());
        if let (Some(id), Some(m)) = (figure, m) {
            cx.state.set_value(id, usize::from(m.group == 0));
        }
        // The boards lie where the photograph goes: an officer's file shows his photograph.
        let grade = m
            .filter(|_| portrait.is_none())
            .map(|m| m.rank_string.saturating_sub(RANK_STRING) as usize);
        cx.show(low, grade.is_some_and(|g| g < GRADE_HIGH_FIRST));
        cx.show(high, grade.is_some_and(|g| g >= GRADE_HIGH_FIRST));
        if let Some(g) = grade {
            if let Some(id) = low {
                cx.state.set_value(id, g.min(GRADE_HIGH_FIRST - 1));
            }
            if let Some(id) = high {
                cx.state
                    .set_value(id, g.saturating_sub(GRADE_HIGH_FIRST).min(5));
            }
        }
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
            // The first counts are the list's values outside the awards mode.
            if tab.is_some() {
                cx.show(count, medals && medal.is_some());
                if let Some(c) = count {
                    cx.state.set_canvas_rect(c, None);
                }
            } else if !ROW_VALUE.contains(&count.map_or(0, |c| c.0)) {
                cx.show(count, false);
            }
            if let Some(m) = medal {
                if let Some(c) = choice {
                    cx.state.set_selected(c, self.medal == Some(m.code));
                }
                if tab.is_some() {
                    cx.set_text(count, m.pending.to_string());
                }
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
        // The tabs' pictures: the medals (7), the insignia, the qualifications (9).
        for (k, &p) in AWARD_PICTURES.iter().enumerate() {
            let on = match k {
                0..=6 => medals,
                7 => tab == Some(AwardTab::Promotions),
                _ => quals,
            };
            let id = cx.item(p);
            cx.show(id, on);
        }
    }

    fn order(&mut self, cx: &mut ScreenCtx<'_>, order: CrewOrder) -> Nav {
        let Some(desk) = career_desk(cx.data) else {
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
        if career_desk(cx.data).is_none() {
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
                    // A click on a row of the list chooses its man; in the awards mode a
                    // click on the chosen man's file gives him the award.
                    let row = ev.under.iter().find_map(|u| {
                        (0..ROWS).find(|&r| {
                            [ROW_NAME[r], ROW_RANK[r], ROW_FIGURE[r], ROW_VALUE[r]].contains(&u.0.0)
                        })
                    });
                    if let Some(r) = row.filter(|_| self.awards.is_none()) {
                        let id = self.listed().get(self.top + r)?.id;
                        self.chosen = Some(id);
                        self.show(cx);
                        return Some(Nav::Stay);
                    }
                    let on_file = ev.under.iter().any(|u| u.0.0 == FILE_NAME);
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
                let nav = match target.and_then(|t| self.berth(t)) {
                    Some(b)
                        if Some(b.compartment) != self.berth(d.man.0).map(|o| o.compartment) =>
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
                self.top = 0;
                self.show(cx);
                return Nav::Stay;
            }
        }
        if Some(id) == cx.item(LIST_UP) || Some(id) == cx.item(LIST_DOWN) {
            let n = self.listed().len();
            self.top = if Some(id) == cx.item(LIST_UP) {
                self.top.saturating_sub(1)
            } else {
                (self.top + 1).min(n.saturating_sub(ROWS))
            };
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
/// A petty officer's or a sailor's figure on his personnel file (canvas px: the barracks
/// file's large figure, 32 × 128), where an officer's photograph goes (*ours*).
const FIGURE: (f32, f32) = (32.0, 128.0);
/// The photo's inset from the file's top right corner (canvas px, *ours*).
const PHOTO_INSET: f32 = 12.0;

/// The award pictures (`Page_Awards`).
const AWARD_ITEMS: [&str; 6] = ["M1", "M2", "M3", "M4", "M5", "M6"];

/// What an award picture shows of the captain's decorations ([`LogsView::decorations`],
/// `Basic.cfg [PLAYER_RENOWN] MedalScore0..6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AwardPicture {
    /// One decoration (its index).
    Decoration(usize),
    /// The Knight's Cross: its pictures are the grades from [`KNIGHT_FIRST`] on.
    Knight,
}

/// The first of the Knight's Cross grades among the decorations (`MedalScore2`, "knight";
/// then oak leaves, swords, diamonds, the top grade: `M6`'s five pictures).
const KNIGHT_FIRST: usize = 2;

/// The decoration of each award picture, read from the pictures the layout crops from
/// `insigne.tga` (Likely): `M1` the U-boat war badge, `M2` the front clasp, `M3` the
/// German Cross (none of the captain's decorations: never shown), `M4` the Iron Cross
/// second class, `M5` first class, `M6` the Knight's Cross and its grades.
const AWARD_OF_ITEM: [Option<AwardPicture>; 6] = [
    None,
    None,
    None,
    Some(AwardPicture::Decoration(0)),
    Some(AwardPicture::Decoration(1)),
    Some(AwardPicture::Knight),
];

/// Per award picture ([`AWARD_ITEMS`]): shown with which of its pictures (`None`: hidden),
/// for the captain's decorations held (`decorations[k]`: `MedalScore<k>` reached).
fn award_pictures(decorations: &[bool]) -> [Option<usize>; 6] {
    let held = |k: usize| decorations.get(k).copied().unwrap_or(false);
    // The Knight's Cross grades: the highest held picks `M6`'s picture.
    let knight = (KNIGHT_FIRST..decorations.len().max(KNIGHT_FIRST))
        .rev()
        .find(|&k| held(k));
    AWARD_OF_ITEM.map(|p| match p {
        Some(AwardPicture::Decoration(k)) => held(k).then_some(0),
        Some(AwardPicture::Knight) => knight.map(|k| k - KNIGHT_FIRST),
        None => None,
    })
}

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
                let shown = award_pictures(&self.view.decorations);
                for (item, picture) in AWARD_ITEMS.iter().zip(shown) {
                    let id = cx.item_named(item);
                    cx.show(id, picture.is_some());
                    if let (Some(id), Some(v)) = (id, picture) {
                        cx.state.set_value(id, v);
                    }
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
            // A petty officer or a sailor: his large figure as the barracks' file shows
            // it (the layout's `petsea00` cells, `FILE_FIGURE`).
            (None, Some(r)) if man.is_some() => {
                let cell = man.map_or(0, |m| usize::from(m.group == 0));
                let mat = cx
                    .ui
                    .tree
                    .node(ItemId(FILE_FIGURE))
                    .and_then(|n| cx.ui.tree.layout.items[n].materials.get(cell).cloned())
                    .flatten();
                let Some(mat) = mat else {
                    cx.state.set_visible(p, false);
                    return;
                };
                cx.state.set_image(p, Some(mat.path.clone()));
                cx.state.set_image_crop(p, mat.crop);
                cx.state.set_canvas_rect(
                    p,
                    Some(crate::tree::Rect::new(
                        r.right() - FIGURE.0 - PHOTO_INSET,
                        r.y + PHOTO_INSET,
                        FIGURE.0,
                        FIGURE.1,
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
        match career_desk(cx.data).and_then(|d| d.logs(&self.career)) {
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
                    && let Some(desk) = career_desk(cx.data)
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

#[cfg(test)]
mod award_tests {
    use super::award_pictures;

    /// The Iron Cross second class is `M4` (not `M1`, the war badge); the Knight's Cross
    /// shows its highest grade held on `M6`.
    #[test]
    fn decorations_pick_their_pictures() {
        assert_eq!(award_pictures(&[]), [None; 6]);
        assert_eq!(
            award_pictures(&[true, false, false]),
            [None, None, None, Some(0), None, None]
        );
        assert_eq!(
            award_pictures(&[true, true, true, true, false, false, false]),
            [None, None, None, Some(0), Some(0), Some(1)]
        );
        assert_eq!(
            award_pictures(&[true; 7]),
            [None, None, None, Some(0), Some(0), Some(4)]
        );
    }
}
