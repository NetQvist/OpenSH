//! A career patrol in the game (`documentation/game/patrols.md`, "Career patrols"): the career of
//! `opensh_campaign::career` around a running campaign patrol. [`CareerRun`] rides on the
//! [`super::PatrolStreamer`]: once per game second it feeds the boat's place, depth and the
//! time to the patrol tracker (objectives, headquarters radio, entering the base), counts
//! the ships sunk (tonnage and `RenownAwarded` from the unit cfg) and, when the boat is back
//! in base, writes the report into the career, refits, saves and posts the end on the
//! [`PatrolBoard`] that the window and tests read.
//!
//! Requests from the interface go through the board ([`BoardReader::request`]): a new patrol
//! grid, abandoning (scuttling) the boat, ending the patrol at the port the boat is
//! docked at, a contact report (`opensh_campaign::career::requests`; each set offers what
//! its data carries, [`CareerSwitches`]). The packs' headquarters reply to sinkings by
//! tonnage (`opensh_campaign::career::hq`).
//!
//! Saves live in the user's settings folder ([`careers_dir`]), never in a data root. They
//! record the data profile and layers they were made with ([`save_profile`]); a save of
//! other data is refused (`documentation/saves.md`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use opensh_app::profile::ProfileId;
use opensh_assets::pennants::PennantKind;
use opensh_campaign::career::patrol_ids;
use opensh_campaign::career::requests::{
    Abandon, AbandonFate, AbandonRules, CareerSwitches, GridChange, GridRules,
};
use opensh_campaign::career::sea_log::{self, SeaEntry};
use opensh_campaign::career::{
    AircraftKill, Career, CareerData, CareerEnd, Kill, KillKind, KillSide, PatrolEvent,
    PatrolPhase, PatrolRecord, PatrolTracker,
};
use opensh_campaign::grid::GridSquare;
use opensh_campaign::radio::{RadioSchedule, load_messages};
use opensh_campaign::save::{self, SaveProfile};
use opensh_campaign::time::CampaignTime;
use opensh_campaign::world::{WorldTexts, fill, text_ids as world_ids};
use opensh_core::coords::WorldPos;
use opensh_formats::ini::{Comments, Ini};
use opensh_hud::game_hud::PatrolRequest;
use opensh_sim::credit::PlayerCredit;
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::{ClassParams, ShipCategory, Side, UnitKind};
use opensh_sim::{SimEvent, SimState, UnitId};
use opensh_ui::recognition::ClassNames;
use opensh_vfs::Vfs;

mod board;
mod kills;
mod requests;
pub use board::*;

/// Folder name of the career saves inside the settings folder.
pub const CAREERS_FOLDER: &str = "careers";
/// Game seconds between two career checks.
pub const CHECK_INTERVAL: f64 = 1.0;

/// The careers folder: `careers` next to the settings file (`crate::config::path`).
pub fn careers_dir(config: Option<&Path>) -> Option<PathBuf> {
    let settings = crate::config::path(config)?;
    let dir = settings.parent().filter(|d| !d.as_os_str().is_empty())?;
    Some(dir.join(CAREERS_FOLDER))
}

/// A new save file in `dir` for `career` (the captain and start date; a number is added
/// when taken).
pub fn new_save_path(dir: &Path, career: &Career) -> PathBuf {
    let stem = save::file_stem(&career.captain, career.started);
    let ext = save::SAVE_EXTENSION;
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    p
}

/// The data a save is made with and must match on load: the running profile
/// (`crate::profile::SetRules::profile`) and the folder names of the layers above the base
/// root (names only, never paths), with each root's fingerprint
/// (`crate::replay::layer_prints`).
pub fn save_profile(vfs: &Vfs, id: ProfileId) -> SaveProfile {
    SaveProfile {
        id: id.as_str().to_string(),
        layers: vfs
            .roots()
            .iter()
            .skip(1)
            .map(|r| {
                r.file_name()
                    .map_or_else(|| "layer".into(), |n| n.to_string_lossy().into_owned())
            })
            .collect(),
        prints: crate::replay::layer_prints(vfs),
    }
}

/// Writes a career save atomically (creating the folder).
pub fn write_save(path: &Path, career: &Career, profile: &SaveProfile) -> Result<()> {
    save::write(path, career, profile).with_context(|| format!("saving {}", path.display()))?;
    tracing::info!("career saved to {}", path.display());
    Ok(())
}

/// Reads a career save made with the `running` data (an older format is upgraded; a save
/// of other data, a newer, damaged or cut-off one is refused).
pub fn read_save(path: &Path, running: &SaveProfile) -> Result<Career> {
    save::read(path, running).with_context(|| format!("loading {}", path.display()))
}

/// How a patrol ended.
#[derive(Debug, Clone, PartialEq)]
pub struct PatrolEnd {
    /// The patrol's report.
    pub record: PatrolRecord,
    /// The career's save file (`None`: no careers folder).
    pub save: Option<PathBuf>,
    /// Set when the career is over.
    pub career_over: Option<CareerEnd>,
}

/// What a career patrol shows: objectives, radio log, the goal, the end.
#[derive(Debug, Clone, Default)]
pub struct PatrolBoard {
    /// Objective lines and whether each is done.
    pub objectives: Vec<(String, bool)>,
    /// Radio messages received (time, text), oldest first. Shared: rebuilt only when a
    /// message arrives, so readers may clone it out of the lock.
    pub radio: Arc<[(CampaignTime, String)]>,
    /// The captain's log of this patrol: its own entries and, from the window
    /// ([`BoardReader::note`]), the captain's. It goes into the career when the patrol ends.
    pub sea_log: Vec<SeaEntry>,
    /// The patrol grid (the goal on the map).
    pub goal: Option<GridSquare>,
    /// Phase of the patrol.
    pub phase: PatrolPhase,
    /// Set when the boat is back in base.
    pub ended: Option<PatrolEnd>,
    /// The home base or foreign port the boat is docked at: the dock prompt may end the
    /// patrol there ([`PatrolRequest::EndAtPort`]).
    pub port: Option<String>,
    /// That port is a foreign one (not a home base).
    pub port_foreign: bool,
    /// The requests and outcomes this data set offers.
    pub switches: CareerSwitches,
    /// The patrol's kills as victory pennants (kind, tonnage), in order.
    pub pennants: Vec<(PennantKind, f64)>,
    /// Counts changes (pollers compare it).
    pub revision: u64,
    /// The orders page's words: the heading (the grid) and an objective done / not done
    /// (the set's lines, [`opensh_campaign::career::patrol_ids`]).
    pub words: [String; 3],
    /// How headquarters' radio lines are laid out on the radio messages page and in the
    /// message log ([`opensh_campaign::world::RadioFormat`]).
    pub radio_format: opensh_campaign::world::RadioFormat,
    /// The radio contact plot for the navigation map: one entry per reported group still
    /// standing (`opensh_campaign::world::radio_plot`), with the game time it was heard.
    pub radio_plot: Arc<[opensh_map::contacts::RadioReport]>,
    /// Counts changes of [`Self::radio_plot`] (the window compares it).
    pub radio_plot_revision: u64,
}

/// The board shared between the simulation thread and the window.
pub type SharedBoard = Arc<Mutex<PatrolBoard>>;

/// Unit cfg values for the report.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ClassFigures {
    /// `Displacement` (tons).
    pub tonnage: f64,
    /// `RenownAwarded`.
    pub renown: f64,
    /// `UnitType` (the victory pennant's kind).
    pub unit_type: Option<i32>,
}

/// A class's `[Unit] Displacement`, `RenownAwarded` and `UnitType` from its cfg (0, none
/// when missing).
pub(crate) fn class_figures(vfs: &Vfs, catalog: &UnitCatalog, class: &str) -> ClassFigures {
    catalog
        .find(class)
        .and_then(|e| vfs.read(&e.cfg).ok())
        .map(|b| {
            let ini = Ini::parse(&b, Comments::Inline);
            let v = |k: &str| {
                ini.get("Unit", k)
                    .and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            ClassFigures {
                tonnage: v("Displacement"),
                renown: v("RenownAwarded"),
                unit_type: ini
                    .get("Unit", "UnitType")
                    .and_then(|v| v.trim().parse().ok()),
            }
        })
        .unwrap_or_default()
}

/// The data slot names of the boat's equipment items that are damaged (any hit points lost,
/// destroyed included), in the order of its equipment table: what the patrol's end hands the
/// career for the yard days ([`PatrolTracker::damaged`]).
pub(crate) fn damaged_equipment(state: &SimState, boat: UnitId) -> Vec<String> {
    state
        .damage
        .equipment(boat)
        .iter()
        .filter(|e| state.damage.equipment_condition(boat, e.slot) < 1.0)
        .map(|e| e.name.clone())
        .collect()
}

/// The career side of a running patrol.
#[derive(Debug)]
pub struct CareerRun {
    data: Arc<CareerData>,
    /// The career (as at the start of the patrol until it ends; only its last U-tanker
    /// supply follows the patrol's, `Career::last_tanker`).
    pub career: Career,
    /// The patrol tracker.
    pub tracker: PatrolTracker,
    save: Option<PathBuf>,
    /// The data the save is made with.
    profile: SaveProfile,
    board: SharedBoard,
    next_check: f64,
    counted: BTreeSet<UnitId>,
    /// The units the player's weapons or hull hit (`opensh_sim::credit`): only their
    /// deaths are the player's kills.
    credit: PlayerCredit,
    figures: HashMap<String, ClassFigures>,
    /// The classes' display names, read at the first kill.
    class_names: Option<ClassNames>,
    /// The player's boat was seen (its loss ends the career).
    had_player: bool,
    /// The men's health at the last check (career id, health), for the end of the patrol.
    crew_health: Vec<(u32, opensh_sim::crew::Health)>,
    /// The boat's equipment damaged at the last check (data slot names), for the stay in
    /// base ([`PatrolTracker::damaged`]).
    damaged: Vec<String>,
    /// The living world's generated objectives (line, done).
    world_objectives: Vec<(String, bool)>,
    /// The language of the headquarters messages (a mid-patrol save rebuilds the radio
    /// schedule in it).
    lang: String,
    /// The data's lines for requests and replies.
    texts: WorldTexts,
    /// What this set offers.
    switches: CareerSwitches,
    /// A request for a new grid.
    pub grid_change: GridChange,
    /// The grid-change rules with the data profile's new-grid table
    /// ([`CareerRun::set_grid_areas`]).
    grid_rules: GridRules,
    /// The scuttling charges went off at the last check ([`CareerRun::take_scuttled`]).
    scuttled: bool,
    /// Abandoning the boat.
    pub abandon: Abandon,
    /// The delayed answers to status reports.
    status_replies: opensh_campaign::career::hq::StatusReplies,
    /// The port the boat is docked at (from the world).
    port: Option<String>,
    /// That port is a foreign one.
    port_foreign: bool,
    /// The base in reach of the end page ([`CareerRun::set_reach`]).
    reach: Option<String>,
}

/// A career patrol's run in a patrol save (`crate::saves`, `career`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedRun {
    /// The career file's name in the careers folder (empty: none).
    pub file: String,
    /// The language of the headquarters messages.
    pub lang: String,
    next_check: f64,
    counted: Vec<UnitId>,
    credit_hit: Vec<bool>,
    credit_weapon: Vec<bool>,
    had_player: bool,
    crew_health: Vec<(u32, opensh_sim::crew::Health)>,
    damaged: Vec<String>,
    world_objectives: Vec<(String, bool)>,
    grid_change: GridChange,
    abandon: Abandon,
    status_replies: opensh_campaign::career::hq::StatusReplies,
    sea_log: Vec<SeaEntry>,
    tracker: opensh_campaign::career::SavedPatrol,
    /// The career (`opensh_campaign::save`).
    pub career: opensh_save::Value,
}

impl CareerRun {
    /// The run of `career`'s next patrol (`None` when the career has no orders), with the
    /// headquarters messages in `lang`; it saves to `save` with `profile`.
    pub fn new(
        vfs: &Vfs,
        data: Arc<CareerData>,
        career: Career,
        save: Option<PathBuf>,
        profile: SaveProfile,
        lang: &str,
    ) -> Option<CareerRun> {
        let orders = career.orders.clone()?;
        let table = load_messages(vfs, lang);
        let radio =
            RadioSchedule::new(&table, orders.start, career.seed ^ u64::from(orders.number));
        let bases = data
            .flotillas
            .get(career.flotilla)
            .map(|f| f.bases.clone())
            .unwrap_or_default();
        let tracker = PatrolTracker::new(orders, radio).with_bases(bases);
        let texts = WorldTexts::load(vfs, lang);
        let switches = CareerSwitches::from_texts(&texts);
        let start = {
            let o = &tracker.orders;
            let words = |id: u32| texts.text(id);
            let names = [
                career.boat(),
                &words(career.flotilla_string),
                &words(o.base_string),
            ];
            SeaEntry::plain(
                o.start,
                sea_log::patrol_started(&words, o.number, names, o.start, &o.grid),
            )
        };
        let board = Arc::new(Mutex::new(PatrolBoard {
            objectives: tracker.objectives(&texts).to_vec(),
            words: [
                patrol_ids::ORDERS,
                patrol_ids::COMPLETE,
                patrol_ids::INCOMPLETE,
            ]
            .map(|id| texts.text(id)),
            radio_format: opensh_campaign::world::RadioFormat::new(&texts, career.boat()),
            goal: tracker.square.clone(),
            switches,
            sea_log: vec![start],
            ..PatrolBoard::default()
        }));
        Some(CareerRun {
            data,
            career,
            tracker,
            save,
            profile,
            board,
            next_check: 0.0,
            counted: BTreeSet::new(),
            credit: PlayerCredit::default(),
            figures: HashMap::new(),
            class_names: None,
            had_player: false,
            crew_health: Vec::new(),
            damaged: Vec::new(),
            world_objectives: Vec::new(),
            lang: lang.to_string(),
            texts,
            switches,
            grid_change: GridChange::default(),
            grid_rules: GridRules::default(),
            scuttled: false,
            abandon: Abandon::default(),
            status_replies: Default::default(),
            port: None,
            port_foreign: false,
            reach: None,
        })
    }

    /// What this data set offers.
    pub fn switches(&self) -> CareerSwitches {
        self.switches
    }

    /// Notes the player's hits among one tick's `events` (`state` after them): call after
    /// every tick, before [`Self::after_tick`]. On a check's tick it also notes the boat's
    /// damaged equipment ([`damaged_equipment`]).
    pub fn note_hits(&mut self, state: &SimState, events: &[SimEvent]) {
        if let Some(player) = state.player() {
            self.credit.note(state, player, events);
            if state.tick.seconds() >= self.next_check && state.units[player.index()].alive {
                self.damaged = damaged_equipment(state, player);
            }
        }
    }

    /// The base the end page offers "Dock at" now (`super::world::WorldRun::reach`).
    pub fn set_reach(&mut self, base: Option<&str>) {
        if self.reach.as_deref() != base {
            self.reach = base.map(str::to_string);
        }
    }

    /// The port the boat is docked at now (`super::world::WorldRun::port`).
    pub fn set_port(&mut self, port: Option<&str>, foreign: bool) {
        if self.port.as_deref() != port || self.port_foreign != foreign {
            self.port = port.map(str::to_string);
            self.port_foreign = foreign;
            if let Ok(mut b) = self.board.lock() {
                b.port = self.port.clone();
                b.port_foreign = foreign;
                b.revision += 1;
            }
        }
    }

    fn radio(&mut self, t: CampaignTime, line: String) {
        tracing::info!("career: radio: {line}");
        self.tracker.radio_log.push((t, line));
    }

    /// Writes an entry of the captain's log (an empty one, where the set lacks the line, is
    /// left out); [`Self::post`] shows it.
    fn log_entry(&self, entry: SeaEntry) {
        if !entry.text.trim().is_empty()
            && let Ok(mut b) = self.board.lock()
        {
            b.sea_log.push(entry);
            b.revision += 1;
        }
    }

    /// The captain's log of the patrol closed at `t` goes into the career, the patrol's
    /// results its last entry (none for a lost boat).
    fn close_log(&mut self, t: CampaignTime, lost: bool) {
        use opensh_sim::crew::Health;
        if !lost {
            let men = |h: Health| self.crew_health.iter().filter(|m| m.1 == h).count();
            let words = |id: u32| self.texts.text(id);
            let text = sea_log::results(
                &words,
                (men(Health::Wounded), men(Health::Dead)),
                &self.tracker.kills,
                self.tracker.aircraft_kills,
            );
            self.log_entry(SeaEntry::plain(t, text));
        }
        let entries = self
            .board
            .lock()
            .map(|b| b.sea_log.clone())
            .unwrap_or_default();
        for e in entries {
            let text = e.text;
            self.career
                .log_at(e.at, opensh_campaign::career::LogEvent::AtSea { text });
        }
    }

    /// The crew of the abandoned boat is home: this career ends (`CareerEnd::Rescued`) and
    /// a new one starts from the loss date (the packs' rule; `CareerData::new_career_from`),
    /// written as a new save next to this one.
    fn rescued(&mut self, t: CampaignTime) {
        let next = self.data.new_career_from(&self.career, t);
        self.end_as(t, 0.0, false, Some(CareerEnd::Rescued));
        let Some(next) = next else {
            tracing::warn!("career: no new career from {t:?} (no orders for the flotilla)");
            return;
        };
        let Some(dir) = self.save.as_deref().and_then(Path::parent) else {
            return;
        };
        let path = new_save_path(dir, &next);
        match write_save(&path, &next, &self.profile) {
            Ok(()) => tracing::info!("career: a new career from {t:?}: {}", path.display()),
            Err(e) => tracing::error!("{e:#}"),
        }
    }

    /// The language of the headquarters messages.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// The run's state for a patrol save (`crate::saves`, `career`): the career file's
    /// name (never a path), the language, the next check, the ships counted, the player's
    /// hits, the men's health at the last check, the world's objectives, the requests, the
    /// patrol tracker and the career itself.
    pub fn save_state(&self) -> SavedRun {
        let file = self
            .save
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        SavedRun {
            file,
            lang: self.lang.clone(),
            next_check: self.next_check,
            counted: self.counted.iter().copied().collect(),
            credit_hit: self.credit.hit.clone(),
            credit_weapon: self.credit.weapon.clone(),
            had_player: self.had_player,
            crew_health: self.crew_health.clone(),
            damaged: self.damaged.clone(),
            world_objectives: self.world_objectives.clone(),
            grid_change: self.grid_change.clone(),
            abandon: self.abandon.clone(),
            status_replies: self.status_replies,
            sea_log: self
                .board
                .lock()
                .map(|b| b.sea_log.clone())
                .unwrap_or_default(),
            tracker: self.tracker.saved(),
            career: opensh_save::to_value(&self.career),
        }
    }

    /// Reads what [`Self::save_state`] wrote into the run rebuilt from the saved career
    /// (same orders, radio table and seed), then posts the board.
    pub fn load_state(&mut self, s: SavedRun) {
        self.next_check = s.next_check;
        self.counted = s.counted.into_iter().collect();
        self.credit = PlayerCredit {
            hit: s.credit_hit,
            weapon: s.credit_weapon,
            ..PlayerCredit::default()
        };
        self.had_player = s.had_player;
        self.crew_health = s.crew_health;
        self.damaged = s.damaged;
        self.world_objectives = s.world_objectives;
        self.grid_change = s.grid_change;
        self.abandon = s.abandon;
        self.status_replies = s.status_replies;
        if let Ok(mut b) = self.board.lock() {
            b.sea_log = s.sea_log;
        }
        self.tracker.load_saved(s.tracker);
        // The tracker is made anew with the first grid: a granted one goes back on it before
        // any check, so the first check after the load tests the granted square.
        if let Some(g) = self.grid_change.granted.as_deref() {
            opensh_campaign::career::requests::restore_granted(&mut self.tracker, g);
        }
        self.post();
    }

    /// The board.
    pub fn board(&self) -> SharedBoard {
        Arc::clone(&self.board)
    }

    /// The save file.
    pub fn save_path(&self) -> Option<&Path> {
        self.save.as_deref()
    }

    /// News of the living world (`super::world`): its radio lines go to the patrol's radio
    /// log, its generated objectives follow the orders' two.
    pub fn world_news(
        &mut self,
        lines: &[(CampaignTime, String)],
        objectives: Vec<(String, bool)>,
    ) {
        self.tracker.radio_log.extend(lines.iter().cloned());
        self.world_objectives = objectives;
        self.post();
    }

    /// The radio contact plot changed: the navigation map shows `plot` from now on.
    pub fn set_radio_plot(&self, plot: Vec<opensh_map::contacts::RadioReport>) {
        if let Ok(mut b) = self.board.lock() {
            b.radio_plot = Arc::from(plot);
            b.radio_plot_revision += 1;
        }
    }

    fn post(&self) {
        if let Ok(mut b) = self.board.lock() {
            b.objectives = self.tracker.objectives(&self.texts).to_vec();
            b.objectives.extend(self.world_objectives.iter().cloned());
            if let Some(sq) = self
                .grid_change
                .granted
                .as_deref()
                .and_then(GridSquare::parse)
            {
                b.goal = Some(sq);
            }
            // The log only grows (a loaded save rebuilds the run): copy it when it did.
            let log = &self.tracker.radio_log;
            if b.radio.len() != log.len() || b.radio.last() != log.last() {
                b.radio = Arc::from(log.as_slice());
            }
            b.phase = self.tracker.phase;
            b.pennants = self.pennants();
            b.revision += 1;
        }
    }

    /// The patrol's kills as pennants: the kind by the class's `UnitType`, else by the kill's
    /// kind (a save loaded mid-patrol before the class was looked up again).
    fn pennants(&self) -> Vec<(PennantKind, f64)> {
        self.tracker
            .kills
            .iter()
            .filter_map(|k| {
                let by_type = self
                    .figures
                    .get(&k.class)
                    .and_then(|f| f.unit_type)
                    .or(k.unit_type)
                    .and_then(PennantKind::of_unit_type);
                let kind = by_type.or(match k.kind {
                    KillKind::Merchant => Some(PennantKind::Cargo),
                    KillKind::Warship | KillKind::Submarine => Some(PennantKind::War),
                    KillKind::Other => None,
                })?;
                Some((kind, k.tonnage))
            })
            .collect()
    }

    /// Ends the patrol now (back in base, or `lost`): report, refit, next orders, save.
    pub fn end(&mut self, t: CampaignTime, hull: f64, lost: bool) {
        self.end_as(t, hull, lost, None);
    }

    /// [`Self::end`], the career ending as `ends` when given (capture).
    pub fn end_as(&mut self, t: CampaignTime, hull: f64, lost: bool, ends: Option<CareerEnd>) {
        let completed = !lost && ends.is_none();
        self.end_with(t, hull, lost, ends, completed);
    }

    /// [`Self::end_as`] with the patrol's "completed" mark given: only a patrol that ended
    /// docked at a friendly base is.
    pub fn end_with(
        &mut self,
        t: CampaignTime,
        hull: f64,
        lost: bool,
        ends: Option<CareerEnd>,
        completed: bool,
    ) {
        if self.board.lock().is_ok_and(|b| b.ended.is_some()) {
            return;
        }
        if self.tracker.ended.is_none() {
            self.tracker.ended = Some(t);
        }
        self.tracker.phase = PatrolPhase::InBase;
        self.close_log(t, lost);
        if !lost && !self.crew_health.is_empty() {
            self.career.crew_returned(&self.crew_health);
        }
        // The equipment still damaged adds its yard days to the stay in base.
        self.tracker.damaged = if lost {
            Vec::new()
        } else {
            self.damaged.clone()
        };
        let record =
            self.data
                .finish_patrol_as(&mut self.career, &self.tracker, t, hull, lost, completed);
        if let Some(e) = ends {
            self.career.ended = Some(e);
            self.career.orders = None;
        }
        tracing::info!("career: patrol report\n{}", record.report());
        if let Some(p) = &self.save
            && let Err(e) = write_save(p, &self.career, &self.profile)
        {
            tracing::error!("{e:#}");
        }
        self.post();
        if let Ok(mut b) = self.board.lock() {
            b.ended = Some(PatrolEnd {
                record,
                save: self.save.clone(),
                career_over: self.career.ended.clone(),
            });
            b.revision += 1;
        }
    }
}
