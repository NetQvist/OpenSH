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
use opensh_campaign::career::{
    Career, CareerData, CareerEnd, Kill, KillKind, KillSide, PatrolEvent, PatrolPhase,
    PatrolRecord, PatrolTracker,
};
use opensh_campaign::grid::GridSquare;
use opensh_campaign::radio::{RadioSchedule, load_messages};
use opensh_campaign::save::{self, SaveProfile};
use opensh_campaign::time::CampaignTime;
use opensh_campaign::world::{WorldTexts, fill, text_ids as world_ids};
use opensh_core::coords::WorldPos;
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::credit::PlayerCredit;
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::{ClassParams, ShipCategory, Side, UnitKind};
use opensh_sim::{SimEvent, SimState, UnitId};
use opensh_vfs::Vfs;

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
/// root (names only, never paths).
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

/// A request from the interface to a career patrol (radio room, dock prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatrolRequest {
    /// Ask headquarters for a new patrol grid (packs).
    NewGrid,
    /// Abandon (scuttle) the boat (packs; irreversible).
    AbandonShip,
    /// "Return to base" at the dock prompt: end the patrol at the port docked at.
    EndAtPort,
    /// Report the convoy in sight to headquarters (a pack may gather on it).
    ContactReport,
    /// A status (patrol) report to headquarters: sent surfaced, answered in the packs by
    /// the patrol's tonnage (`opensh_campaign::career::hq::status_reply`).
    StatusReport,
    /// A weather report to headquarters (the radio man's "Send weather report"): sent
    /// surfaced, acknowledged in the packs (`opensh_campaign::career::hq::weather_reply`).
    WeatherReport,
    /// Stock's "Report contacts": the radio man names the nearest radio contact heard
    /// (`opensh_campaign::world::nearest_radio_contact`; the world's).
    NearestContact,
}

/// What a career patrol shows: objectives, radio log, the goal, the end.
#[derive(Debug, Clone, Default)]
pub struct PatrolBoard {
    /// Objective lines and whether each is done.
    pub objectives: Vec<(String, bool)>,
    /// Radio messages received (time, text), oldest first. Shared: rebuilt only when a
    /// message arrives, so readers may clone it out of the lock.
    pub radio: Arc<[(CampaignTime, String)]>,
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

/// The career side of a running patrol.
#[derive(Debug)]
pub struct CareerRun {
    data: Arc<CareerData>,
    /// The career (as at the start of the patrol until it ends).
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
    /// The player's boat was seen (its loss ends the career).
    had_player: bool,
    /// The men's health at the last check (career id, health), for the end of the patrol.
    crew_health: Vec<(u32, opensh_sim::crew::Health)>,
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
    /// Abandoning the boat.
    pub abandon: Abandon,
    /// The port the boat is docked at (from the world).
    port: Option<String>,
    /// That port is a foreign one.
    port_foreign: bool,
    /// The other boats' tonnage table of the patrol (from the world,
    /// [`Self::set_other_boats`]), added to the career's at the end (the aces list).
    other_boats: Vec<opensh_campaign::world::BoatTally>,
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
        let board = Arc::new(Mutex::new(PatrolBoard {
            objectives: tracker.objectives(&texts).to_vec(),
            words: [
                patrol_ids::ORDERS,
                patrol_ids::COMPLETE,
                patrol_ids::INCOMPLETE,
            ]
            .map(|id| texts.text(id)),
            goal: tracker.square.clone(),
            switches,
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
            had_player: false,
            crew_health: Vec::new(),
            world_objectives: Vec::new(),
            lang: lang.to_string(),
            texts,
            switches,
            grid_change: GridChange::default(),
            abandon: Abandon::default(),
            port: None,
            other_boats: Vec::new(),
            port_foreign: false,
        })
    }

    /// What this data set offers.
    pub fn switches(&self) -> CareerSwitches {
        self.switches
    }

    /// Notes the player's hits among one tick's `events` (`state` after them): call after
    /// every tick, before [`Self::after_tick`].
    pub fn note_hits(&mut self, state: &SimState, events: &[SimEvent]) {
        if let Some(player) = state.player() {
            self.credit.note(state, player, events);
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

    /// Carries out a request at simulation state `state` (patrol start `start`).
    /// [`PatrolRequest::ContactReport`] and [`PatrolRequest::NearestContact`] belong to the
    /// world (`super::PatrolStreamer`).
    pub fn request(&mut self, req: PatrolRequest, state: &SimState, start: CampaignTime) {
        if self.tracker.phase == PatrolPhase::InBase {
            return;
        }
        let t = start.plus_minutes(state.tick.seconds() / 60.0);
        let player = state.player().filter(|p| state.units[p.index()].alive);
        // The radio sends surfaced or about periscope or snorkel depth (`Depths::radio_depth`).
        let surfaced = player.is_some_and(|p| {
            let body = &state.bodies[p.index()];
            match &state.class_of(p).params {
                ClassParams::Submarine(s) => s.depths.radio_depth(s.keel_depth(body)),
                _ => opensh_sim::physics::SubmarineParams::surfaced(body),
            }
        });
        let hull = player.map_or(0.0, |p| state.damage.integrity(p));
        let no = || self.texts.text(world_ids::OWN_NO_REQUEST);
        match req {
            PatrolRequest::NewGrid => {
                let line = if self.switches.grid_change {
                    let fuel = player.map_or(0.0, |p| state.supplies.fuel(p));
                    let done = self.tracker.station_done.is_some();
                    match self.grid_change.request(
                        &GridRules::default(),
                        t,
                        done,
                        fuel,
                        surfaced,
                        &self.texts,
                    ) {
                        Ok(l) | Err(l) => l,
                    }
                } else {
                    self.texts.get(91).unwrap_or_else(no)
                };
                self.radio(t, hq_line(&self.texts, &line));
            }
            PatrolRequest::AbandonShip => {
                if self.switches.abandon_ship
                    && let Some(line) = self.abandon.order(t, &self.texts)
                {
                    self.radio(t, line);
                }
            }
            PatrolRequest::EndAtPort => {
                if let Some(port) = self.port.clone() {
                    tracing::info!("career: the patrol ends at {port}");
                    self.tracker.orders.base_name = port;
                    self.tracker.ended = Some(t);
                    self.end_as(t, hull, false, None);
                }
            }
            PatrolRequest::StatusReport => {
                use opensh_campaign::world::text_ids::{REPORT_FAILED, REPORT_SENT};
                // Sent at radio depth only (*ours*, as the grid request).
                if !surfaced {
                    let line = self.texts.text(REPORT_FAILED);
                    self.radio(t, line);
                } else {
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, line);
                    if self.switches.hq_replies {
                        let tonnage: f64 = self
                            .tracker
                            .kills
                            .iter()
                            .filter(|k| k.side == KillSide::Allied)
                            .map(|k| k.tonnage)
                            .sum();
                        let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
                        if let Some(l) = opensh_campaign::career::hq::status_reply(
                            &self.texts,
                            seed,
                            t.0 as u64,
                            tonnage,
                        ) {
                            self.radio(t, l);
                        }
                    }
                }
            }
            PatrolRequest::WeatherReport => {
                use opensh_campaign::world::text_ids::{REPORT_FAILED, REPORT_SENT};
                // Sent at radio depth only (*ours*, as the status report).
                if !surfaced {
                    let line = self.texts.text(REPORT_FAILED);
                    self.radio(t, line);
                } else {
                    let line = self.texts.text(REPORT_SENT);
                    self.radio(t, line);
                    if let Some(l) = opensh_campaign::career::hq::weather_reply(&self.texts) {
                        self.radio(t, l);
                    }
                }
            }
            PatrolRequest::ContactReport | PatrolRequest::NearestContact => {}
        }
        self.post();
    }

    /// Headquarters' answer to a grid request, the new grid reached, abandoning the boat.
    fn requests_update(
        &mut self,
        t: CampaignTime,
        pos: opensh_core::coords::GeoPos,
        surfaced: bool,
        hull: f64,
    ) {
        let seed = self.career.seed ^ u64::from(self.tracker.orders.number);
        let fl = self.data.flotillas.get(self.career.flotilla);
        let number = self.tracker.orders.number;
        let current = self.tracker.orders.grid.clone();
        let answer = self.grid_change.update(
            &GridRules::default(),
            t,
            seed,
            |salt| {
                let fl = fl?;
                (0..4)
                    .filter_map(|k| fl.patrol_grid(t, number + 1 + k, seed ^ salt))
                    .find(|g| *g != current)
            },
            &self.texts,
        );
        if let Some(line) = answer {
            self.radio(t, hq_line(&self.texts, &line));
        }
        if let Some(sq) = self
            .grid_change
            .granted
            .as_deref()
            .and_then(GridSquare::parse)
            && self.grid_change.arrive(t, sq.contains(pos))
        {
            let line = self
                .texts
                .get(opensh_campaign::career::requests::text_ids::RETURN_HOME)
                .unwrap_or_else(|| self.texts.text(patrol_ids::PATROL_DONE));
            self.radio(t, hq_line(&self.texts, &line));
        }
        let (lines, fate) = self.abandon.update(
            &AbandonRules::default(),
            t,
            surfaced,
            hull,
            seed,
            &self.texts,
        );
        for l in lines {
            self.radio(t, l);
        }
        if let Some(fate) = fate {
            let lost = match fate {
                AbandonFate::RescuedByUboat { lost } | AbandonFate::Captured { lost } => lost,
            };
            let ids: Vec<u32> = self.crew_health.iter().map(|(id, _)| *id).collect();
            for id in opensh_campaign::career::requests::men_lost(&ids, lost, seed) {
                if let Some(h) = self.crew_health.iter_mut().find(|(i, _)| *i == id) {
                    h.1 = opensh_sim::crew::Health::Dead;
                }
            }
            match fate {
                AbandonFate::RescuedByUboat { .. } => {
                    let line = self.texts.text(world_ids::OWN_CREW_RESCUED);
                    self.radio(t, line);
                    self.rescued(t);
                }
                AbandonFate::Captured { .. } => {
                    let line = self.texts.text(world_ids::OWN_CREW_CAPTURED);
                    self.radio(t, line);
                    self.end_as(t, 0.0, true, Some(CareerEnd::Captured));
                }
            }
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

    /// Writes the run's state into a patrol save's section (`crate::saves`, `[game
    /// career]`): the career file's name (never a path), the language, the next check, the
    /// ships counted, the men's health at the last check, the world's objectives and the
    /// patrol tracker. The career itself is written by `crate::saves` from [`Self::career`].
    pub fn save_state(&self, s: &mut opensh_save::DocSection) {
        use opensh_save::Persist;
        let file = self
            .save
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        s.set("File", file).set("Lang", &self.lang);
        self.next_check.save(s, "next_check");
        let counted: Vec<u32> = self.counted.iter().map(|id| id.0).collect();
        counted.save(s, "counted");
        self.credit.hit.save(s, "credit_hit");
        self.credit.weapon.save(s, "credit_weapon");
        self.had_player.save(s, "had_player");
        opensh_save::persist::save_slice(s, "crew_health", &self.crew_health);
        self.world_objectives.save(s, "world_objectives");
        self.grid_change.save(s, "grid_change");
        self.abandon.save(s, "abandon");
        self.tracker.save(s, "tracker");
    }

    /// Reads what [`Self::save_state`] wrote into the run rebuilt from the saved career
    /// (same orders, radio table and seed), then posts the board.
    pub fn load_state(
        &mut self,
        s: &opensh_save::DocSection,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::Persist;
        use opensh_save::persist::parse_key;
        self.next_check.load(s, "next_check")?;
        let mut counted: Vec<u32> = Vec::new();
        counted.load(s, "counted")?;
        self.counted = counted.into_iter().map(UnitId).collect();
        // Saves from before the credit was kept have none (nothing hit counts then).
        self.credit = PlayerCredit::default();
        if s.get("credit_hit.n").is_some() {
            self.credit.hit.load(s, "credit_hit")?;
            self.credit.weapon.load(s, "credit_weapon")?;
        }
        self.had_player.load(s, "had_player")?;
        let n: usize = parse_key(s, "crew_health.n")?;
        self.crew_health = vec![(0, opensh_sim::crew::Health::Healthy); n];
        opensh_save::persist::load_slice(s, "crew_health", &mut self.crew_health)?;
        self.world_objectives.load(s, "world_objectives")?;
        self.grid_change.load(s, "grid_change")?;
        self.abandon.load(s, "abandon")?;
        self.tracker.load(s, "tracker")?;
        self.post();
        Ok(())
    }

    /// The board.
    pub fn board(&self) -> SharedBoard {
        Arc::clone(&self.board)
    }

    /// The save file.
    pub fn save_path(&self) -> Option<&Path> {
        self.save.as_deref()
    }

    fn figures(&mut self, vfs: &Vfs, catalog: &UnitCatalog, class: &str) -> ClassFigures {
        if let Some(f) = self.figures.get(class) {
            return *f;
        }
        let f = class_figures(vfs, catalog, class);
        self.figures.insert(class.to_string(), f);
        f
    }

    /// Ships and boats the player sank since the last call: a death is the player's when
    /// the player's torpedo, shell or hull hit it (`opensh_sim::credit`); groundings,
    /// mines, collisions among others and other boats' torpedoes are not.
    fn count_kills(&mut self, state: &SimState, vfs: &Vfs, catalog: &UnitCatalog, t: CampaignTime) {
        for (i, u) in state.units.iter().enumerate() {
            let id = UnitId(i as u32);
            if u.alive
                || u.removed
                || u.player
                || !matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
                || self.counted.contains(&id)
            {
                continue;
            }
            self.counted.insert(id);
            if !self.credit.hit(id) {
                tracing::debug!("career: {} lost, not the player's", u.name);
                continue;
            }
            let class = state.class_of(id);
            let kind = match class.category() {
                ShipCategory::Merchant => KillKind::Merchant,
                ShipCategory::Warship => KillKind::Warship,
                ShipCategory::Submarine => KillKind::Submarine,
                ShipCategory::Other => KillKind::Other,
            };
            let mut fig = self.figures(vfs, catalog, &class.name);
            if fig.tonnage <= 0.0
                && let ClassParams::Ship(p) = &class.params
            {
                fig.tonnage = p.mass / 1000.0;
            }
            let kill = Kill {
                class: class.name.clone(),
                name: u.name.clone(),
                kind,
                side: match u.side {
                    Side::Neutral => KillSide::Neutral,
                    Side::Allies => KillSide::Allied,
                    Side::Axis => KillSide::Axis,
                },
                tonnage: fig.tonnage,
                renown_awarded: fig.renown,
                time: t,
            };
            tracing::info!(
                "career: sunk {} ({}), {:.0} t, renown {:.0}",
                kill.name,
                kill.class,
                kill.tonnage,
                kill.renown(&self.data.rules)
            );
            if self.switches.hq_replies {
                let before: f64 = self.tracker.kills.iter().map(|k| k.tonnage).sum();
                let lines = opensh_campaign::career::hq::replies(
                    &self.texts,
                    self.career.seed,
                    self.tracker.kills.len() as u64,
                    kill.tonnage,
                    before,
                    before + kill.tonnage,
                    kill.side != KillSide::Allied,
                );
                for l in lines {
                    self.radio(t, l);
                }
            }
            self.tracker.add_kill(kill);
        }
    }

    /// One check at simulation time `now` (patrol start = 0 s); returns what happened.
    pub fn after_tick(
        &mut self,
        state: &SimState,
        start: CampaignTime,
        vfs: &Vfs,
        catalog: &UnitCatalog,
    ) -> Vec<PatrolEvent> {
        let now = state.tick.seconds();
        if now < self.next_check || self.tracker.phase == PatrolPhase::InBase {
            return Vec::new();
        }
        if let Some(p) = state.player() {
            self.crew_health = super::outfit::crew_health(state, Some(p));
        }
        self.next_check = now + CHECK_INTERVAL;
        let t = start.plus_minutes(now / 60.0);
        self.count_kills(state, vfs, catalog, t);
        let player = state.player().filter(|p| state.units[p.index()].alive);
        let Some(player) = player else {
            if self.had_player {
                self.end(t, 0.0, true);
                return vec![PatrolEvent::EnteredBase];
            }
            return Vec::new();
        };
        self.had_player = true;
        let body = &state.bodies[player.index()];
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let pos = origin.offset(body.position).wrapped().to_geo();
        let periscope = match &state.class_of(player).params {
            ClassParams::Submarine(p) => p.depths.reference_depth(p.depths.periscope),
            _ => 0.0,
        };
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(body);
        // The radio receives near the surface.
        let can_listen = surfaced || body.depth() <= periscope.max(0.0) + 1.0;
        let events = self.tracker.update(t, pos, surfaced, can_listen);
        let radio_before = self.tracker.radio_log.len();
        let hull = state.damage.integrity(player);
        self.requests_update(t, pos, surfaced, hull);
        if events.is_empty() {
            if self.tracker.radio_log.len() != radio_before {
                self.post();
            }
            return events;
        }
        for e in &events {
            match e {
                PatrolEvent::ReachedGrid(g) => tracing::info!("career: reached grid {g}"),
                PatrolEvent::StationComplete(grid) => {
                    tracing::info!("career: patrol of {grid} done");
                    let line = self.texts.text(patrol_ids::PATROL_DONE);
                    if !line.is_empty() {
                        self.radio(t, hq_line(&self.texts, &line));
                    }
                }
                PatrolEvent::Radio(m) => tracing::info!("career: radio: {}", m.text),
                PatrolEvent::EnteredBase => tracing::info!("career: entered the base"),
                PatrolEvent::SentHome(m) => tracing::info!("career: {m}"),
            }
        }
        if self.tracker.phase == PatrolPhase::InBase {
            let hull = state.damage.integrity(player);
            self.end(t, hull, false);
        } else {
            self.post();
        }
        events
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

    fn post(&self) {
        if let Ok(mut b) = self.board.lock() {
            b.objectives = self.tracker.objectives(&self.texts).to_vec();
            b.objectives.extend(self.grid_change.objective(&self.texts));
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
                    .and_then(|f| PennantKind::of_unit_type(f.unit_type?));
                let kind = by_type.or(match k.kind {
                    KillKind::Merchant => Some(PennantKind::Cargo),
                    KillKind::Warship | KillKind::Submarine => Some(PennantKind::War),
                    KillKind::Other => None,
                })?;
                Some((kind, k.tonnage))
            })
            .collect()
    }

    /// The other boats' tonnage table of the patrol so far (`world::BoatAttacks::tally`).
    pub fn set_other_boats(&mut self, tally: Vec<opensh_campaign::world::BoatTally>) {
        self.other_boats = tally;
    }

    /// Ends the patrol now (back in base, or `lost`): report, refit, next orders, save.
    pub fn end(&mut self, t: CampaignTime, hull: f64, lost: bool) {
        self.end_as(t, hull, lost, None);
    }

    /// [`Self::end`], the career ending as `ends` when given (capture).
    pub fn end_as(&mut self, t: CampaignTime, hull: f64, lost: bool, ends: Option<CareerEnd>) {
        if self.board.lock().is_ok_and(|b| b.ended.is_some()) {
            return;
        }
        if self.tracker.ended.is_none() {
            self.tracker.ended = Some(t);
        }
        self.tracker.phase = PatrolPhase::InBase;
        if !lost && !self.crew_health.is_empty() {
            self.career.crew_returned(&self.crew_health);
        }
        // The other boats' sinkings join the career's aces list.
        self.career.add_other_boats(
            self.other_boats
                .iter()
                .map(|b| (b.boat.as_str(), b.ships, b.tonnage)),
        );
        let record = self
            .data
            .finish_patrol(&mut self.career, &self.tracker, t, hull, lost);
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

/// What [`BoardReader::sync`] found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardSync {
    /// Something changed (redraw the HUD).
    pub changed: bool,
    /// Radio messages new since the last sync (for the message log).
    pub new_radio: Vec<String>,
    /// The patrol ended (reported once).
    pub ended: Option<PatrolEnd>,
}

/// Reads a [`PatrolBoard`] for the HUD: the orders page and the radio messages page.
#[derive(Debug)]
pub struct BoardReader {
    board: SharedBoard,
    revision: u64,
    radio_seen: usize,
    end_seen: bool,
    /// The port the dock prompt was last shown for.
    port_seen: Option<String>,
    /// Where requests go ([`Self::send_requests_to`]).
    requests: Option<std::sync::mpsc::Sender<crate::sim_thread::SimControl>>,
}

impl BoardReader {
    /// A reader of `board`.
    pub fn new(board: SharedBoard) -> Self {
        BoardReader {
            board,
            revision: u64::MAX,
            radio_seen: 0,
            end_seen: false,
            port_seen: None,
            requests: None,
        }
    }

    /// The orders page of the patrol now: the orders line and the objectives with their
    /// states (`Complete`, `Incomplete`).
    pub fn orders(&self) -> opensh_ui::hud::OrdersModel {
        let Ok(b) = self.board.lock() else {
            return opensh_ui::hud::OrdersModel::default();
        };
        orders_of(&b)
    }

    /// Counts the board's radio messages as shown already (a loaded save restored the
    /// radio page and the message log with them).
    pub fn mark_radio_seen(&mut self) {
        if let Ok(b) = self.board.lock() {
            self.radio_seen = b.radio.len();
        }
    }

    /// Sends the requests to the simulation thread (`crate::sim_thread::SimThread::sender`).
    pub fn send_requests_to(&mut self, to: std::sync::mpsc::Sender<crate::sim_thread::SimControl>) {
        self.requests = Some(to);
    }

    /// Posts a request to the patrol (radio room, dock prompt): it goes to the simulation
    /// thread with the orders and is carried out after the next tick (ignored before
    /// [`Self::send_requests_to`]).
    pub fn request(&self, req: PatrolRequest) {
        match &self.requests {
            Some(tx) => {
                let _ = tx.send(crate::sim_thread::SimControl::Patrol(req));
            }
            None => tracing::warn!(?req, "career request without a simulation"),
        }
    }

    /// The port the boat is docked at, where the patrol may end.
    pub fn port(&self) -> Option<String> {
        self.board.lock().ok().and_then(|b| b.port.clone())
    }

    /// Docked at a port: `Some(true)` a foreign one, `Some(false)` a home base; `None` at
    /// sea (or beside a tanker or supply ship).
    pub fn docked(&self) -> Option<bool> {
        let b = self.board.lock().ok()?;
        b.port.is_some().then_some(b.port_foreign)
    }

    /// The patrol's kills as victory pennants (kind, tonnage).
    pub fn pennants(&self) -> Vec<(PennantKind, f64)> {
        self.board
            .lock()
            .map(|b| b.pennants.clone())
            .unwrap_or_default()
    }

    /// The port to show the dock prompt for: once each time the boat docks at a port where
    /// the patrol may end.
    pub fn take_dock_prompt(&mut self) -> Option<String> {
        let port = self.port();
        if port == self.port_seen {
            return None;
        }
        self.port_seen = port.clone();
        port
    }

    /// The requests and outcomes this data set offers.
    pub fn switches(&self) -> CareerSwitches {
        self.board.lock().map(|b| b.switches).unwrap_or_default()
    }

    /// The patrol grid square (marked on the navigation map).
    pub fn goal(&self) -> Option<GridSquare> {
        self.board.lock().ok().and_then(|b| b.goal.clone())
    }

    /// Updates `orders` and appends new radio messages to `radio` when the board changed.
    pub fn sync(
        &mut self,
        orders: &mut Option<opensh_ui::hud::OrdersModel>,
        radio: &mut opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    ) -> BoardSync {
        let mut out = BoardSync::default();
        let Ok(b) = self.board.lock() else {
            return out;
        };
        if b.revision == self.revision {
            return out;
        }
        self.revision = b.revision;
        out.changed = true;
        *orders = Some(orders_of(&b));
        for (t, text) in b.radio.iter().skip(self.radio_seen) {
            let (_, _, _, h, m) = t.ymd_hm();
            radio.push(opensh_ui::hud::LogLine {
                time: (h as u8, m as u8),
                role: String::new(),
                text: text.clone(),
            });
            out.new_radio.push(text.clone());
        }
        self.radio_seen = b.radio.len();
        if !self.end_seen && b.ended.is_some() {
            self.end_seen = true;
            out.ended = b.ended.clone();
        }
        out
    }
}

/// A headquarters radio line: the sender's name (the set's line) before `line`.
pub(crate) fn hq_line(texts: &WorldTexts, line: &str) -> String {
    match texts.get(world_ids::BDU) {
        Some(sender) => format!("{sender}: {line}"),
        None => line.to_string(),
    }
}

/// The orders page of a board.
pub fn orders_of(b: &PatrolBoard) -> opensh_ui::hud::OrdersModel {
    let grid = b.goal.as_ref().map_or("-", |g| g.name.as_str());
    let [heading, done, open] = &b.words;
    opensh_ui::hud::OrdersModel {
        briefing: fill(heading.trim_start_matches('|'), &[grid.to_string()]),
        objectives: b.objectives.iter().map(|(t, _)| t.clone()).collect(),
        states: b
            .objectives
            .iter()
            .map(|(_, d)| if *d { done } else { open }.clone())
            .collect(),
    }
}
