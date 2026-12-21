use super::*;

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
    /// How many are on sale, shown after the name (torpedoes; `None`: not counted).
    pub count: Option<u32>,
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
    /// Which of the file's nine decoration pictures he holds (0 Iron Cross second class
    /// .. 3 Knight's Cross, 6 front clasp, 7 war badge, 8 wound badge).
    pub medal_icons: Vec<usize>,
    /// The file's bars, each 0..1: morale, endurance, resilience and the experience
    /// toward the next rank.
    pub bars: [f64; 4],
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
pub(super) fn portrait_stem(k: usize) -> String {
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
pub(super) const MONTH_STRINGS: u32 = 691;

pub(super) fn month(cx: &ScreenCtx<'_>, m: u32) -> String {
    cx.string(MONTH_STRINGS + m.clamp(1, 12) - 1)
}

/// A date in the data's style (`September 1, 1939`, as string 98 writes dates).
pub(super) fn date_text(cx: &ScreenCtx<'_>, (y, m, d): (i32, u32, u32)) -> String {
    format!("{} {d}, {y}", month(cx, m))
}

/// A log line's words in the data's text.
pub(super) fn words_text(cx: &ScreenCtx<'_>, words: &[Word]) -> String {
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
    pub(super) fn show(&self, cx: &ScreenCtx<'_>) -> String {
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
    fn chart(&self) -> Option<super::super::career::ChartProjection> {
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
    /// Whether the career's boat may leave on her next patrol; `Err`: why not (her crew is too
    /// small or too large).
    fn may_sail(&self, _career: &Path) -> Result<(), Said> {
        Ok(())
    }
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

/// The game's career desk as the front end holds it ([`super::super::FrontEndData::career_desk`]).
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
