//! The Naval Academy: the course
//! menu (`Page NavalAcademy`: five courses and the certificate) and the course page
//! (`Page Academy`: Training / Exam, View Tutorial, the paged technical manual, Start).
//!
//! The courses are the data's `data/NavalAcademy/<Course>/<Language>/<Title>/<Title>.mis`
//! (`notes/content/world/missions-and-misc.md`, "Naval Academy"), in the order of `Basic.cfg`
//! `[NAVAL_ACADEMY]` and the menu (strings 1350..1354). Start launches the course mission
//! like a single mission. Training and exam start the same mission; an exam is scored when
//! it ends ([`AcademyRules::result`], `documentation/game/front-end.md`, "Naval academy"): the
//! renown of the objectives completed plus the `RenownAwarded` of the units the player
//! destroyed, graded against the course's four `Basic.cfg` `[NAVAL_ACADEMY]` levels
//! (strings 1411..1414). The best result per course and profile is kept
//! ([`AcademyRecords`], in the settings file) and shown on the certificate and the course
//! page; one exam with a stored result (any grade) adds `[PLAYER_RENOWN] AcademyBonus` once to
//! a new career's balance ([`career_bonus`]). The tutorial video opens in the system's own player ([`Action::OpenVideo`]; no in-engine movie playback).
//! OpenSH adds one check box to the course page, the teaching overlays
//! (`documentation/game/teaching.md`; [`add_teaching_box`]), saved as `[Academy] Teaching`.

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::menu::{ItemId, ItemKind};
use opensh_vfs::Vfs;

use super::frontend::text_of;
use super::{Action, MissionLaunch, Nav, Screen, ScreenCtx};
use crate::Ui;
use crate::assets::BitmapFont;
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

/// The flak course's index (it counts aircraft, the others ships).
pub const FLAK_COURSE: usize = 2;

/// What the boat of a course carries, in training and in the exam alike (twoteam/
/// behaviour_spec_two_team.md 10.3 (A)): only the six gun slots change (the deck gun `M01`,
/// the flak `A01`, `A02`, `S01` to `S03`); radar, hydrophone, sonar, periscopes, sights and
/// the torpedoes stay as they are, and no ammunition is set. Navigation and Torpedoes empty
/// all six, Naval Artillery keeps the deck gun only, Flak Artillery the first flak slot
/// only, Convoy Attack leaves them. The game applies it after the mission has loaded
/// (`menu::load_launch`, `opensh_sim::mission::retain_player_guns`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcademyFit {
    /// No deck gun and no flak.
    Bare,
    /// The deck gun only.
    DeckGun,
    /// The first flak slot only.
    Flak,
    /// The guns as the boat has them.
    Everything,
}

impl AcademyFit {
    /// The fit of course `index` (menu order, [`COURSES`]); an unknown course gets
    /// everything.
    pub fn of_course(index: usize) -> AcademyFit {
        match COURSES.get(index).copied() {
            Some("Navigation" | "Torpedoes") => AcademyFit::Bare,
            Some("Naval Artillery") => AcademyFit::DeckGun,
            Some("Flak Artillery") => AcademyFit::Flak,
            _ => AcademyFit::Everything,
        }
    }

    /// Whether the boat keeps its deck gun, and how many of its flak slots (the first ones).
    pub fn guns(self) -> (bool, usize) {
        match self {
            AcademyFit::Bare => (false, 0),
            AcademyFit::DeckGun => (true, 0),
            AcademyFit::Flak => (false, 1),
            AcademyFit::Everything => (true, usize::MAX),
        }
    }
}

/// Menu string of the first course button (Navigation; the others follow).
pub const COURSE_STRING: u32 = 1350;

/// Strings of the course page.
mod strings {
    /// No exam yet.
    pub const NO_EXAM: u32 = 1410;
    /// Not satisfactory (Satisfactory, Average, Excellent follow).
    pub const GRADES: u32 = 1411;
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

/// The course page's added check box: OpenSH's teaching overlays (an id no set's layout
/// uses).
pub const TEACHING_BOX: u32 = 0x1900_00F0;

/// The teaching box's place: this far right of the Exam check box's right edge, and its
/// width (layout pixels; *ours*: on Exam's row, clear of the manual and the results line).
const TEACHING_GAP: f32 = 60.0;
const TEACHING_WIDTH: f32 = 280.0;

/// The teaching box as a copy of the course page's `exam` check box: OpenSH's own id and
/// name, no text, tooltip or group of its own (the label is set by the screen), on Exam's
/// row [`TEACHING_GAP`] to the right of it, [`TEACHING_WIDTH`] wide.
fn teaching_item(exam: &opensh_formats::menu::Item) -> opensh_formats::menu::Item {
    let mut item = exam.clone();
    item.id = ItemId(TEACHING_BOX);
    item.name = Some("Teaching".into());
    item.text = None;
    item.tooltip_text = None;
    item.id_group = None;
    if let Some(p) = item.pos.as_mut() {
        p.x += p.w + TEACHING_GAP;
        p.w = TEACHING_WIDTH;
    }
    item
}

/// Adds the teaching check box to the course page (once per interface) and shows the
/// setting: checked when the overlays are on.
pub fn add_teaching_box(cx: &mut ScreenCtx<'_>) {
    let id = ItemId(TEACHING_BOX);
    if cx.ui.tree.node(id).is_none()
        && let Some(exam) = cx.item_by_text(strings::EXAM, Some(ItemKind::CheckBox))
        && let Some(node) = cx.ui.tree.node(exam)
    {
        let item = teaching_item(&cx.ui.tree.layout.items[node]);
        cx.ui.tree.push_item(item);
    }
    if cx.ui.tree.node(id).is_none() {
        return;
    }
    let label = cx.string(super::own::TEACHING);
    cx.state.set_text(id, label);
    cx.state
        .set_selected(id, cx.data.settings.teaching.overlays);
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
    /// The certificate's result line of the first course (Navigation; the others follow,
    /// up to Convoy Attack at `0x0B00_001A`).
    pub const RESULT_LINES: u32 = 0x0B00_0016;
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

/// An exam's grade (menu strings 1411..1414, in rising order: the French table's third is
/// "Bien", good).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Grade {
    /// Not satisfactory: failed.
    NotSatisfactory,
    /// Satisfactory: passed.
    Satisfactory,
    /// Average (good).
    Average,
    /// Excellent.
    Excellent,
}

impl Grade {
    /// Every grade, lowest first.
    pub const ALL: [Grade; 4] = [
        Grade::NotSatisfactory,
        Grade::Satisfactory,
        Grade::Average,
        Grade::Excellent,
    ];

    /// 0..3, lowest first.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The grade of index `i` (0..3).
    pub fn from_index(i: usize) -> Option<Grade> {
        Grade::ALL.get(i).copied()
    }

    /// Its menu string.
    pub fn string(self) -> u32 {
        strings::GRADES + self.index() as u32
    }

    /// A pass: Satisfactory or better (*ours*: the manual's pass or fail, the lowest
    /// grade's name).
    pub fn passed(self) -> bool {
        self >= Grade::Satisfactory
    }
}

/// One exam's result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExamResult {
    /// The grade.
    pub grade: Grade,
    /// The score (renown points).
    pub score: f64,
}

/// What a destroyed unit was, for the exam's score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillKind {
    /// A surface ship or a submarine.
    Ship,
    /// An aircraft.
    Aircraft,
    /// Anything else (a torpedo, a land target): never counted.
    Other,
}

/// What an exam's mission ended with (the game fills it from the debriefing).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExamOutcome {
    /// `RenownAwarded` summed over the objectives completed.
    pub objective_renown: f64,
    /// Each unit the player destroyed: its class's `RenownAwarded` and what it was.
    pub kills: Vec<(f64, KillKind)>,
    /// The boat was lost.
    pub boat_lost: bool,
}

/// The academy's rules from `data/Cfg/Basic.cfg` (`notes/content/rules/career.md`,
/// "`[NAVAL_ACADEMY]`").
#[derive(Debug, Clone, PartialEq)]
pub struct AcademyRules {
    /// Per course (menu order), the scores of the four grades (`Nivel<c>_<0..3>`).
    pub levels: Vec<[f64; 4]>,
    /// `[PLAYER_RENOWN] AcademyBonus`: renown added to a new career once when at least one
    /// course was run as an exam and has a result.
    pub bonus: f64,
}

impl Default for AcademyRules {
    /// The stock values (for data without `Basic.cfg`).
    fn default() -> Self {
        AcademyRules {
            levels: vec![
                [100.0, 200.0, 350.0, 500.0],
                [300.0, 500.0, 600.0, 1000.0],
                [160.0, 200.0, 300.0, 600.0],
                [300.0, 500.0, 600.0, 1000.0],
                [200.0, 550.0, 700.0, 1645.0],
            ],
            bonus: 1000.0,
        }
    }
}

impl AcademyRules {
    /// From `Basic.cfg` text; missing keys keep the stock constants.
    pub fn parse(bytes: &[u8]) -> AcademyRules {
        AcademyRules::parse_layered(bytes, None)
    }

    /// From a mod's `Basic.cfg` text and the base layer's copy: a key the mod's file lacks
    /// comes from the base's, else the stock constants. A value of 0 is a value.
    pub fn parse_layered(bytes: &[u8], base: Option<&[u8]>) -> AcademyRules {
        let ini = Ini::parse(bytes, Comments::Inline);
        let base = base.map(|b| Ini::parse(b, Comments::Inline));
        let mut r = AcademyRules::default();
        let num = |sec: &str, key: &str| {
            let get = |i: &Ini| {
                i.section(sec)
                    .and_then(|s| s.get_f64(key))
                    .filter(|v| v.is_finite())
            };
            get(&ini).or_else(|| base.as_ref().and_then(get))
        };
        let n = num("NAVAL_ACADEMY", "Nb").map_or(COURSES.len(), |n| n.max(0.0) as usize);
        r.levels.resize(n.max(r.levels.len()), [0.0; 4]);
        r.levels.truncate(n);
        for (c, levels) in r.levels.iter_mut().enumerate() {
            for (l, v) in levels.iter_mut().enumerate() {
                if let Some(x) = num("NAVAL_ACADEMY", &format!("Nivel{c}_{l}")) {
                    *v = x;
                }
            }
        }
        if let Some(b) = num("PLAYER_RENOWN", "AcademyBonus") {
            r.bonus = b;
        }
        r
    }

    /// The data set's rules (stock values when `Basic.cfg` is missing).
    pub fn load(vfs: &Vfs) -> AcademyRules {
        match vfs.read("data/Cfg/Basic.cfg") {
            Ok(b) => AcademyRules::parse_layered(
                &b,
                vfs.read_hidden_base("data/Cfg/Basic.cfg").as_deref(),
            ),
            Err(e) => {
                tracing::warn!(%e, "academy: Basic.cfg not read; stock rules");
                AcademyRules::default()
            }
        }
    }

    /// An exam's score: the completed objectives' renown plus the `RenownAwarded` of each
    /// destroyed unit the course counts: the flak course counts aircraft, the other courses
    /// ships and submarines (twoteam/behaviour_spec_two_team.md 10.2 (A)); no side factor.
    pub fn score(&self, course: usize, outcome: &ExamOutcome) -> f64 {
        let counted = if course == FLAK_COURSE {
            KillKind::Aircraft
        } else {
            KillKind::Ship
        };
        outcome
            .kills
            .iter()
            .filter(|k| k.1 == counted)
            .fold(outcome.objective_renown, |sum, k| sum + k.0)
    }

    /// The grade of `score` in course `course`: only the first three `Nivel` values are
    /// boundaries; below the first is Not satisfactory, then Satisfactory, Average, and from
    /// the third Excellent (twoteam/behaviour_spec_two_team.md 10.1 (D, A); the fourth value
    /// is unused: stock Navigation 100/200/350/500, so 350 is Excellent).
    pub fn grade(&self, course: usize, score: f64) -> Grade {
        let Some(levels) = self.levels.get(course) else {
            return Grade::NotSatisfactory;
        };
        match levels[..3].iter().rposition(|&l| score >= l) {
            None => Grade::NotSatisfactory,
            Some(0) => Grade::Satisfactory,
            Some(1) => Grade::Average,
            Some(_) => Grade::Excellent,
        }
    }

    /// An exam's result; a lost boat fails it (*ours*).
    pub fn result(&self, course: usize, outcome: &ExamOutcome) -> ExamResult {
        let score = self.score(course, outcome);
        let grade = if outcome.boat_lost {
            Grade::NotSatisfactory
        } else {
            self.grade(course, score)
        };
        ExamResult { grade, score }
    }
}

/// The best exam result per course of one profile (the certificate).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Certificate(pub [Option<ExamResult>; 5]);

impl Certificate {
    /// Keeps `result` for `course` if it is better than the one kept (manual: only the
    /// best result per course is stored); true if it was kept.
    pub fn record(&mut self, course: usize, result: ExamResult) -> bool {
        let Some(slot) = self.0.get_mut(course) else {
            return false;
        };
        let better = slot.is_none_or(|old| (result.grade, result.score) > (old.grade, old.score));
        if better {
            *slot = Some(result);
        }
        better
    }

    /// At least one course was run as an exam and has a stored result, whatever its grade
    /// (Not satisfactory included; training runs store nothing): what pays the career bonus
    /// (twoteam/behaviour_spec_two_team.md 4.17 (A?)).
    pub fn sat_an_exam(&self) -> bool {
        self.0.iter().any(Option::is_some)
    }

    /// Every course passed (graduated).
    pub fn graduated(&self) -> bool {
        self.0.iter().all(|r| r.is_some_and(|r| r.grade.passed()))
    }

    /// The settings-file value: per course `<grade 0..3>:<score>` or `-`, comma-separated.
    pub fn to_value(&self) -> String {
        self.0
            .iter()
            .map(|r| match r {
                Some(r) => format!("{}:{:.0}", r.grade.index(), r.score),
                None => "-".to_string(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// From [`Self::to_value`] text; malformed entries are empty.
    pub fn from_value(v: &str) -> Certificate {
        let mut c = Certificate::default();
        for (slot, part) in c.0.iter_mut().zip(v.split(',')) {
            *slot = part.trim().split_once(':').and_then(|(g, s)| {
                Some(ExamResult {
                    grade: Grade::from_index(g.trim().parse().ok()?)?,
                    score: s.trim().parse().ok().filter(|x: &f64| x.is_finite())?,
                })
            });
        }
        c
    }
}

/// Certificates by profile name (kept in the settings file, `[Academy]`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AcademyRecords(pub std::collections::BTreeMap<String, Certificate>);

impl AcademyRecords {
    /// The certificate of `profile` (empty if none).
    pub fn of(&self, profile: &str) -> Certificate {
        self.0.get(profile).copied().unwrap_or_default()
    }

    /// Records an exam of `profile`; true if it is the course's new best.
    pub fn record(&mut self, profile: &str, course: usize, result: ExamResult) -> bool {
        self.0
            .entry(profile.to_string())
            .or_default()
            .record(course, result)
    }
}

/// The renown a new career of the current profile starts with on top of the flotilla's:
/// `AcademyBonus` when the profile has a stored result of at least one exam (any grade; one
/// course gives the full amount, five give no more), else 0 (twoteam/
/// behaviour_spec_two_team.md 4.17 (A?)). It goes to the spendable balance only, not to the
/// earned renown.
pub fn career_bonus(cx: &ScreenCtx<'_>) -> f64 {
    let s = &cx.data.settings;
    if s.academy.of(&s.profile.name).sat_an_exam() {
        AcademyRules::load(&cx.ui.vfs).bonus
    } else {
        0.0
    }
}

/// The text of a course's result: the grade, or "No exam yet".
fn result_text(cx: &ScreenCtx<'_>, result: Option<ExamResult>) -> String {
    cx.string(result.map_or(strings::NO_EXAM, |r| r.grade.string()))
}

/// The profile's result of `course`.
fn profile_result(cx: &ScreenCtx<'_>, course: usize) -> Option<ExamResult> {
    let s = &cx.data.settings;
    s.academy
        .of(&s.profile.name)
        .0
        .get(course)
        .copied()
        .flatten()
}

/// The manual log's language suffix of a menu language code.
fn manual_suffix(lang: &str) -> &'static str {
    match lang.to_ascii_lowercase().as_str() {
        "de" | "ge" => "ge",
        "fr" => "fr",
        _ => "en",
    }
}

/// Most paragraphs on a manual page (the observed panel: a heading and two paragraphs).
const PARAS_PER_PAGE: usize = 2;

/// Splits a course manual (`[Log Entry n]` sections, `EntryText`) into pages: a short
/// entry without a full stop is a heading and starts a page; a page holds the heading and
/// up to two paragraphs (the observed panel: "Speed Control" and two paragraphs) as long
/// as `fits` says the page's text (`|` line breaks, `||` a blank line) fits the page's
/// box; a paragraph that does not fit alone on a page is cut at its own `|` breaks, then
/// at word gaps, and carried over to the next page under the same heading.
pub fn manual_pages(bytes: &[u8], fits: &dyn Fn(&str) -> bool) -> Vec<String> {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let mut blocks: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for s in ini
        .sections
        .iter()
        .filter(|s| s.name.starts_with("Log Entry"))
    {
        let Some(text) = s.get("EntryText").map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let heading = text.len() <= 48 && !text.contains('.');
        match blocks.last_mut() {
            _ if heading => blocks.push((Some(text.to_string()), Vec::new())),
            Some((_, paras)) => paras.push(text.to_string()),
            None => blocks.push((None, vec![text.to_string()])),
        }
    }
    let compose = |h: &Option<String>, paras: &[String]| match h {
        Some(h) => format!("{h}||{}", paras.join("||")),
        None => paras.join("||"),
    };
    let mut pages = Vec::new();
    for (heading, paras) in &blocks {
        let mut cur: Vec<String> = Vec::new();
        let flush = |cur: &mut Vec<String>, pages: &mut Vec<String>| {
            if !cur.is_empty() {
                pages.push(compose(heading, cur));
                cur.clear();
            }
        };
        for para in paras {
            let mut queue = vec![para.clone()];
            while let Some(p) = queue.pop() {
                cur.push(p.clone());
                if cur.len() <= PARAS_PER_PAGE && fits(&compose(heading, &cur)) {
                    continue;
                }
                cur.pop();
                if !cur.is_empty() {
                    flush(&mut cur, &mut pages);
                    queue.push(p);
                    continue;
                }
                // Alone on a page and still too long: cut it.
                match cut_to_fit(&p, &|t: &str| fits(&compose(heading, &[t.to_string()]))) {
                    Some((head, rest)) => {
                        pages.push(compose(heading, &[head]));
                        queue.push(rest);
                    }
                    None => pages.push(compose(heading, &[p])),
                }
            }
        }
        flush(&mut cur, &mut pages);
    }
    pages
}

/// The longest start of `text` that fits (cut at a `|` break, else at a space) and the
/// rest; `None` when nothing is left to cut or not even the first piece fits.
fn cut_to_fit(text: &str, fits: &dyn Fn(&str) -> bool) -> Option<(String, String)> {
    for sep in ['|', ' '] {
        let cuts: Vec<usize> = text.match_indices(sep).map(|(i, _)| i).collect();
        let best = cuts.iter().rev().find(|&&i| i > 0 && fits(&text[..i]));
        if let Some(&i) = best {
            let rest = text[i + 1..].trim_start().to_string();
            if rest.is_empty() {
                return None;
            }
            return Some((text[..i].trim_end().to_string(), rest));
        }
    }
    None
}

/// Reads the course `index` (0..5) for a menu language: the mission of the language
/// folder (else English) and the manual pages (`manual_pages`, cut by `fits`).
pub fn load_course(vfs: &Vfs, index: usize, lang: &str, fits: &dyn Fn(&str) -> bool) -> Course {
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
        .map(|b| manual_pages(&b, fits))
        .unwrap_or_default();
    Course {
        folder: folder.to_string(),
        mission,
        manual,
    }
}

/// The real file of course `index`'s tutorial video (`.wmv` beside the course mission, the
/// menu language's folder, else English); `None` when the data has none.
pub fn tutorial_video(vfs: &Vfs, index: usize, lang: &str) -> Option<std::path::PathBuf> {
    let folder = COURSES.get(index).copied().unwrap_or(COURSES[0]);
    let base = format!("data/NavalAcademy/{folder}");
    [language_folder(lang), "English"]
        .into_iter()
        .find_map(|l| {
            let entry = vfs
                .files_in(&format!("{base}/{l}"))
                .into_iter()
                .find(|e| e.extension() == "wmv")?;
            vfs.provenance(&entry.path).map(|p| p.real.to_path_buf())
        })
}

/// The manual panel's measure: the font of the layout's `ManualText` item, its width (canvas
/// units) and the lines that fit its height; `None` without the item or its font.
fn manual_box(ui: &mut Ui) -> Option<(BitmapFont, f32, usize)> {
    let item = ui
        .tree
        .layout
        .items
        .iter()
        .find(|i| i.id == ItemId(ids::MANUAL_TEXT))?;
    let (pos, font_id) = (item.pos?, item.font?);
    let font = ui
        .fonts
        .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font_id)
        .cloned()?;
    let rows = (pos.h / font.line_height.max(1.0)).floor() as usize;
    Some((font, pos.w, rows.max(1)))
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
        for course in 0..COURSES.len() {
            let text = result_text(cx, profile_result(cx, course));
            let id = cx.item(ids::RESULT_LINES + course as u32);
            cx.set_text(id, text);
        }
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
        let fit = manual_box(cx.ui);
        let fits = |t: &str| {
            fit.as_ref().is_none_or(|(font, w, rows)| {
                crate::draw::wrap_lines(font, t, *w, true).len() <= *rows
            })
        };
        self.course = load_course(&cx.ui.vfs, self.index, &lang, &fits);
        let name = cx.string(COURSE_STRING + self.index as u32);
        let title = cx.item(ids::NAME);
        cx.set_text(title, name);
        let results = cx.item_named("Results");
        let template = cx.string(strings::RESULTS);
        let result = result_text(cx, profile_result(cx, self.index));
        cx.set_text(results, format(&template, &[Arg::from(&result)]));
        // The mission list and its label are not used by the observed course page.
        let list = cx.item(ids::MISSIONS);
        cx.show(list, false);
        let label = cx.item_by_text(strings::SELECT_MISSION, None);
        cx.show(label, false);
        self.show_mode(cx);
        add_teaching_box(cx);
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
        // The teaching box: the setting, saved at once.
        if let UiEvent::Toggled(id, on) = *event
            && id == ItemId(TEACHING_BOX)
        {
            cx.data.settings.teaching.overlays = on;
            cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            return Nav::Stay;
        }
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
            Some(strings::TUTORIAL) => {
                let lang = cx.data.settings.languages.text.clone();
                match tutorial_video(&cx.ui.vfs, self.index, &lang) {
                    Some(path) => cx.emit(Action::OpenVideo(path)),
                    None => cx.emit(Action::NotAvailable("academy tutorial video")),
                }
            }
            Some(strings::START) => match self.course.mission.clone() {
                Some(mission) => {
                    tracing::info!(
                        course = self.course.folder,
                        exam = self.exam,
                        "academy: start"
                    );
                    cx.emit(Action::StartMission(MissionLaunch {
                        mission,
                        boat: None,
                        realism: cx.data.settings.realism,
                        exam: self.exam.then_some(self.index),
                        course: Some(self.index),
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
    fn each_course_has_its_equipment() {
        let fits: Vec<AcademyFit> = (0..COURSES.len()).map(AcademyFit::of_course).collect();
        assert_eq!(
            fits,
            vec![
                AcademyFit::Bare,
                AcademyFit::DeckGun,
                AcademyFit::Flak,
                AcademyFit::Bare,
                AcademyFit::Everything
            ]
        );
        assert_eq!(AcademyFit::of_course(99), AcademyFit::Everything);
        assert_eq!(AcademyFit::DeckGun.guns(), (true, 0));
        assert_eq!(AcademyFit::Flak.guns(), (false, 1));
    }

    #[test]
    fn the_teaching_box_sits_on_the_exam_row_without_the_exam_s_group() {
        let layout = opensh_formats::menu::MenuLayout::parse(
            b"[G19 I10]\r\nType=1033\r\nItemID=0x19000004\r\nParentID=0x19000000\r\n\
              Pos=114,554,124,38\r\nName=Exam\r\nText=1421\r\nIdGroup=3\r\n\
              ToolTipText=7\r\n",
        );
        let exam = &layout.items[0];
        let t = teaching_item(exam);
        assert_eq!(t.id, ItemId(TEACHING_BOX));
        assert_eq!((t.text, t.tooltip_text, t.id_group), (None, None, None));
        assert_eq!(t.kind, ItemKind::CheckBox);
        let p = t.pos.unwrap();
        assert_eq!(
            (p.x, p.y, p.w, p.h),
            (114.0 + 124.0 + 60.0, 554.0, 280.0, 38.0)
        );
    }

    #[test]
    fn manual_pages_group_headings_and_paragraphs() {
        let log = b"[Log Entry 0]\r\nType=0\r\nEntryText=Speed Control\r\n\r\n\
            [Log Entry 1]\r\nType=0\r\nEntryText=First paragraph.\r\n\
            [Log Entry 2]\r\nType=0\r\nEntryText=Second paragraph.\r\n\
            [Log Entry 3]\r\nType=0\r\nEntryText=Third paragraph.\r\n\
            [Log Entry 4]\r\nType=0\r\nEntryText=Direction Control\r\n\
            [Log Entry 5]\r\nType=0\r\nEntryText=Turn it.\r\n";
        let p = manual_pages(log, &|_| true);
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

    #[test]
    fn manual_pages_cut_what_does_not_fit() {
        let log = b"[Log Entry 0]\r\nEntryText=Head\r\n\
            [Log Entry 1]\r\nEntryText=aa bb cc|dd ee ff.\r\n\
            [Log Entry 2]\r\nEntryText=gg.\r\n";
        // At most 9 characters a page after the heading.
        let p = manual_pages(log, &|t| t.len() <= "Head||".len() + 9);
        assert_eq!(
            p,
            vec![
                "Head||aa bb cc".to_string(),
                "Head||dd ee ff.".to_string(),
                "Head||gg.".to_string(),
            ]
        );
    }

    #[test]
    fn rules_from_basic_cfg() {
        let cfg = b"[PLAYER_RENOWN]\r\nAcademyBonus=750\r\n\
            [NAVAL_ACADEMY]\r\nNb=2\r\nNivel0_0=10;First\r\nNivel0_1=20\r\n\
            Nivel0_2=30\r\nNivel0_3=40\r\nNivel1_0=1\r\n";
        let r = AcademyRules::parse(cfg);
        assert_eq!(r.levels.len(), 2);
        assert_eq!(r.levels[0], [10.0, 20.0, 30.0, 40.0]);
        // Missing keys keep the stock values.
        assert_eq!(r.levels[1], [1.0, 500.0, 600.0, 1000.0]);
        assert_eq!(r.bonus, 750.0);
        assert_eq!(AcademyRules::parse(b""), AcademyRules::default());
    }

    #[test]
    fn keys_a_mod_lacks_come_from_the_base_and_zero_is_a_value() {
        let base = b"[PLAYER_RENOWN]\nAcademyBonus=1234\n[NAVAL_ACADEMY]\n\
            Nivel0_0=11\nNivel0_1=22\nNivel0_2=33\nNivel0_3=44\n";
        let top = b"[PLAYER_RENOWN]\nAcademyBonus=0\n[NAVAL_ACADEMY]\nNivel0_1=0\n";
        let r = AcademyRules::parse_layered(top, Some(base));
        assert_eq!(r.bonus, 0.0, "the mod's zero stays");
        assert_eq!(r.levels[0], [11.0, 0.0, 33.0, 44.0]);
        let only_base = AcademyRules::parse_layered(b"", Some(base));
        assert_eq!(only_base.bonus, 1234.0);
    }

    #[test]
    fn scores_and_grades() {
        let r = AcademyRules::default();
        let o = ExamOutcome {
            objective_renown: 1000.0,
            kills: vec![(645.0, KillKind::Ship)],
            boat_lost: false,
        };
        assert_eq!(r.score(4, &o), 1645.0);
        assert_eq!(r.result(4, &o).grade, Grade::Excellent);
        // The flak course counts aircraft only, the others ships only; no side factor.
        let mixed = ExamOutcome {
            kills: vec![(20.0, KillKind::Ship), (10.0, KillKind::Aircraft)],
            ..o
        };
        assert_eq!(r.score(FLAK_COURSE, &mixed), 1010.0);
        assert_eq!(r.score(0, &mixed), 1020.0);
        // Only the first three levels are boundaries: stock Navigation 350 is Excellent.
        assert_eq!(r.grade(0, 350.0), Grade::Excellent);
        assert_eq!(r.grade(0, 200.0), Grade::Average);
        assert_eq!(r.grade(0, 100.0), Grade::Satisfactory);
        assert_eq!(r.grade(0, 99.0), Grade::NotSatisfactory);
        assert_eq!(r.grade(4, 700.0), Grade::Excellent);
        assert_eq!(r.grade(4, 550.0), Grade::Average);
        assert_eq!(r.grade(4, 549.0), Grade::Satisfactory);
        assert_eq!(r.grade(4, 199.0), Grade::NotSatisfactory);
        assert_eq!(r.grade(9, 1e9), Grade::NotSatisfactory, "no such course");
        let lost = ExamOutcome {
            boat_lost: true,
            ..o
        };
        assert_eq!(r.result(4, &lost).grade, Grade::NotSatisfactory);
        assert!(Grade::Satisfactory.passed() && !Grade::NotSatisfactory.passed());
        assert_eq!(Grade::Excellent.string(), 1414);
    }

    #[test]
    fn certificate_keeps_the_best_and_round_trips() {
        let r = |grade, score| ExamResult { grade, score };
        let mut c = Certificate::default();
        assert!(c.record(1, r(Grade::Satisfactory, 520.0)));
        assert!(!c.record(1, r(Grade::Satisfactory, 510.0)));
        assert!(c.record(1, r(Grade::Satisfactory, 530.0)));
        assert!(!c.record(7, r(Grade::Excellent, 1.0)));
        assert!(!c.graduated());
        // One exam of any grade qualifies for the career bonus.
        assert!(c.sat_an_exam());
        assert!(!Certificate::default().sat_an_exam());
        let mut failed = Certificate::default();
        failed.record(3, r(Grade::NotSatisfactory, 1.0));
        assert!(failed.sat_an_exam() && !failed.graduated());
        for i in [0, 2, 3, 4] {
            c.record(i, r(Grade::Average, 600.0));
        }
        assert!(c.graduated());
        let v = c.to_value();
        assert_eq!(v, "2:600,1:530,2:600,2:600,2:600");
        assert_eq!(Certificate::from_value(&v), c);
        let partial = Certificate::from_value("3:500,-,x:1,9:2");
        assert_eq!(partial.0[0], Some(r(Grade::Excellent, 500.0)));
        assert_eq!(partial.0[1..], [None; 4]);
        let mut records = AcademyRecords::default();
        assert!(records.record("A", 0, r(Grade::Excellent, 500.0)));
        assert_eq!(
            records.of("A").0[0].map(|x| x.grade),
            Some(Grade::Excellent)
        );
        assert_eq!(records.of("B"), Certificate::default());
    }
}
