//! The front end in the game (`documentation/game/front-end.md`, "Front end"): the original's menus
//! from `opensh_ui::screens` (main menu, single missions, Naval Academy, career set-up,
//! difficulty, options) plus the
//! loading screen ([`crate::loading`]), the data they work on, the scenario a menu launch
//! starts, and the `--menu-script` syntax for scripted runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use opensh_campaign::career::{Career, CareerData};
use opensh_formats::menu::ItemId;
use opensh_sim::fidelity::Fidelity;
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::mission::script::{CrewCount, MissionStatus, ObjectiveStatus};
use opensh_sim::realism::{Preset, Realism, RealismSettings};
use opensh_ui::Ui;
use opensh_ui::draw::DrawList;
use opensh_ui::missions::list_single_missions;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::career::{CareerLaunch, CareerOffice, PatrolHistory, read_saved};
use opensh_ui::screens::debrief::{Debrief, DebriefModel, ObjectiveState};
use opensh_ui::screens::frontend::MainMenu;
use opensh_ui::screens::{Action, FrontEndData, Input, MissionLaunch, ScreenStack};
use opensh_ui::settings::{RealismModel, Settings};
use opensh_ui::state::Key;
use opensh_ui::tree::CanvasPolicy;
use opensh_vfs::Vfs;

use crate::profile::SetRules;
use crate::session::{Loaded, load_scenario_as};

/// The realism presets and weights of the data (`GameplaySettings.cfg`; stock values when
/// the file is missing) for the menus.
pub fn realism_model(vfs: &Vfs) -> RealismModel {
    let s = RealismSettings::load(vfs).unwrap_or_default();
    let presets = [
        Preset::Easy,
        Preset::Normal,
        Preset::Hard,
        Preset::Realistic,
    ]
    .map(|p| s.preset(p).flags());
    RealismModel {
        presets,
        weights: s.weights,
    }
}

/// An academy course's date (year, month, day), every course, training or exam
/// (`documentation/open-values/audio-ui-campaign/ui-screens.md`): it sets the clock and the boat's
/// dated fit (the Type VII family's 1939 fit; which variant of the family is A?).
pub const ACADEMY_DATE: (i32, u32, u32) = (1939, 9, 1);
/// The boat family every academy course sets (a Type VII class name for the layout) and the
/// roster tier it loads, `crew_config_VII_1.cfg` (`documentation/game/front-end.md`).
const ACADEMY_CREW_FAMILY: &str = "Type VII";
/// The academy crew's roster tier.
const ACADEMY_CREW_TIER: u8 = 1;

/// The scenario a menu launch starts: the mission file with the chosen boat in place of
/// the mission's (`session::load_scenario_as`) and the chosen realism switches.
pub fn load_launch(vfs: &Vfs, launch: &MissionLaunch, seed: u64) -> Result<Loaded> {
    if let Some(b) = &launch.boat {
        tracing::info!("mission {}: boat {} chosen", launch.mission.name, b.label());
    }
    let mut scenario = load_scenario_as(
        vfs,
        Some(&launch.mission.path),
        "slice",
        seed,
        launch.boat.as_ref(),
    )?;
    scenario
        .state
        .set_realism(Realism::from_flags(launch.realism));
    // An academy course, training or exam: the course's guns and the date, 1 September
    // 1939 at a random hour and minute.
    if let Some(course) = launch.course {
        // Every course sets the boat family to the Type VII and loads the crew from the first
        // tier's Type VII roster, `data/Cfg/crew_config_VII_1.cfg`, named directly: not the
        // course year's roster, not the mission's boat (`documentation/game/front-end.md`); the
        // crew is exactly that file's entries. Loaded before the fit, which places the men at its
        // guns.
        if let Err(e) = opensh_sim::crew::load_player_crew_roster(
            vfs,
            &mut scenario.state,
            ACADEMY_CREW_FAMILY,
            ACADEMY_CREW_TIER,
        ) {
            tracing::warn!(error = %e, "academy crew not loaded; the mission's stays");
        }
        // The boat first gets its type's standard fit for 1939 (tower, the six gun slots and
        // the dated equipment), replacing the mission's; only then the course empties
        // slots, so "the first flak slot" is the A01 of that fit.
        if let Ok(bytes) = vfs.read(opensh_sim::weapons::load::BASIC_CFG) {
            let basic =
                opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
            opensh_sim::mission::fit_class_boat(&mut scenario.state, &basic, ACADEMY_DATE.0);
        }
        let (deck, flak) = opensh_ui::screens::academy::AcademyFit::of_course(course).guns();
        opensh_sim::mission::retain_player_guns(&mut scenario.state, deck, flak);
        if !opensh_ui::screens::academy::course_has_torpedoes(course) {
            opensh_sim::mission::remove_player_torpedoes(&mut scenario.state);
        }
        let mix = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed >> 31);
        let minute_of_day = (mix >> 20) % (24 * 60);
        opensh_sim::mission::set_start_clock(
            &mut scenario,
            (
                ACADEMY_DATE.0,
                ACADEMY_DATE.1,
                ACADEMY_DATE.2,
                (minute_of_day / 60) as u32,
                (minute_of_day % 60) as u32,
            ),
        );
    }
    Ok(Loaded {
        scenario,
        own_weather: true,
        patrol: None,
    })
}

/// The debriefing page's model from the simulation's [`Debriefing`]
/// (`documentation/game/patrols.md`, "Debriefing"): accomplished when the status is; ended (no
/// "Continue mission") once the mission has an end reason (the boat lost, or left); the
/// tons and units rounded to whole numbers; the crew as (healthy, wounded, dead).
pub fn debrief_model(d: &Debriefing) -> DebriefModel {
    let state = |s: ObjectiveStatus| match s {
        ObjectiveStatus::Incomplete => ObjectiveState::Incomplete,
        ObjectiveStatus::Complete => ObjectiveState::Complete,
        ObjectiveStatus::Failed => ObjectiveState::Failed,
    };
    let whole = |v: f64| v.max(0.0).round() as i64;
    let [a, b, c] = d.tonnage_sunk.values().map(whole);
    let [e, f, g] = d.units_lost.values().map(whole);
    let crew = |c: CrewCount| (c.healthy, c.wounded, c.dead);
    DebriefModel {
        title: d.title.clone(),
        accomplished: d.status == MissionStatus::Accomplished,
        ended: d.end.is_some(),
        objectives: d
            .objectives
            .iter()
            .map(|o| (o.name.clone(), o.primary, state(o.status)))
            .collect(),
        numbers: [a, b, c, e, f, g],
        crew: [crew(d.crew_start), crew(d.crew_end)],
        left: None,
        // The cause comes from the game's events (`crate::loss`); without them destroyed.
        lost: (d.end == Some(opensh_sim::mission::script::EndReason::BoatLost))
            .then_some(opensh_ui::screens::debrief::LostCause::Destroyed),
    }
}

/// Traffic radius of a career patrol (map metres; the `--radius-km` default).
pub const CAREER_RADIUS_M: f64 = 200_000.0;
/// Where a patrol starts: the boat at its base's berth (the land layer's naval base of the
/// base's name; observed: a career patrol starts at a quay in the base), heading as the
/// berth lies; without a berth at the base's departure point and heading (at sea).
pub fn start_point(
    data: &CareerData,
    base_name: &str,
    departure: (f64, f64),
    heading: f64,
) -> (opensh_core::coords::GeoPos, f64) {
    match data.berth(base_name) {
        Some(b) => (b.geo(), b.heading),
        None => {
            tracing::warn!(
                "career: no naval base `{base_name}` in the land layer; starting at the departure point"
            );
            (
                opensh_core::coords::WorldPos::from_mission(departure.0, departure.1, 0.0).to_geo(),
                heading,
            )
        }
    }
}

/// The career of a launch: the saved one it continues (made with the `profile` data, else
/// refused), else a new one at the launch's flotilla entry (saved at once in the careers
/// folder, so CONTINUE resumes at the start of this patrol). The realism switches of the
/// launch apply.
pub fn career_of(
    data: &CareerData,
    launch: &CareerLaunch,
    seed: u64,
    profile: &opensh_campaign::save::SaveProfile,
    careers_dir: Option<&Path>,
) -> Result<(Career, Option<PathBuf>)> {
    let realism = launch.realism.to_vec();
    if let Some(path) = &launch.career {
        let mut c = crate::campaign::career::read_save(path, profile)?;
        c.realism = realism;
        data.complete(&mut c);
        return Ok((c, Some(path.clone())));
    }
    let c = new_career(data, &launch.start, &launch.captain, realism, seed)?;
    let path = careers_dir.map(|d| crate::campaign::career::new_save_path(d, &c));
    if let Some(p) = &path {
        crate::campaign::career::write_save(p, &c, profile)?;
    }
    Ok((c, path))
}

/// A new career at `start` (its flotilla entry): the captain's name (else "Captain"), the
/// grid the menus drew, the starting renown the menus show (with the academy bonus).
pub fn new_career(
    data: &CareerData,
    start: &opensh_ui::screens::career::CareerStart,
    captain: &str,
    realism: Vec<bool>,
    seed: u64,
) -> Result<Career> {
    let captain = if captain.trim().is_empty() {
        "Captain"
    } else {
        captain.trim()
    };
    let mut c = data
        .new_career(captain, start.flotilla, start.entry, realism, seed)
        .ok_or_else(|| {
            anyhow!(
                "no career for flotilla {} entry {} (no base or patrol grid)",
                start.flotilla,
                start.entry
            )
        })?;
    // The orders the player read: the grid drawn on the menus.
    if let (Some(o), Some(g)) = (c.orders.as_mut(), start.grid.as_deref())
        && opensh_campaign::grid::GridSquare::parse(g).is_some()
    {
        o.grid = g.to_string();
    }
    // The renown the set-up page offered (the entry's, plus the academy bonus).
    c.renown = c.renown.max(start.renown);
    // Ironman is chosen at the start only (`documentation/game/saving.md`).
    c.ironman = start.ironman;
    // The career-start rank test comes after the academy bonus.
    c.test_rank(&data.rules);
    Ok(c)
}

/// The patrol start of a career's next orders: at the base's berth ([`start_point`]).
pub fn patrol_of(career: &Career, data: &CareerData) -> Result<crate::campaign::PatrolStart> {
    let o = career
        .orders
        .as_ref()
        .ok_or_else(|| anyhow!("the career is over ({:?})", career.ended))?;
    let (at, heading_deg) = start_point(data, &o.base_name, o.departure, o.heading);
    Ok(crate::campaign::PatrolStart {
        time: o.start,
        at,
        boat: o.class(),
        radius_m: CAREER_RADIUS_M,
        heading_deg,
    })
}

/// Loads a career launch: the career (new or saved), the campaign patrol of its next
/// orders from the base with the realism switches, and the career run on the patrol; a new
/// career is saved in `careers_dir`.
pub fn load_career(
    vfs: &Vfs,
    rules: &SetRules,
    careers_dir: Option<&Path>,
    launch: &CareerLaunch,
    seed: u64,
) -> Result<Loaded> {
    let data = Arc::new(CareerData::load(vfs));
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let (career, path) = career_of(&data, launch, seed, &profile, careers_dir)?;
    let start = patrol_of(&career, &data)?;
    tracing::info!(
        "career: flotilla {} entry {}, {} ({}) from {} at {:.3}N {:.3}E heading {:.0}, {}",
        launch.start.flotilla,
        launch.start.entry,
        launch.start.boat,
        start.boat,
        launch.start.base_name,
        start.at.lat,
        start.at.lon,
        start.heading_deg,
        start.time
    );
    let outfit = crate::campaign::outfit::Outfit::of(&career);
    let (mut scenario, mut patrol) = crate::campaign::patrol_scenario_with(
        vfs,
        &start,
        seed,
        rules.world.clone(),
        Some((&data, &outfit)),
    )?;
    scenario
        .state
        .set_realism(Realism::from_flags(launch.realism));
    let lang = if launch.language.is_empty() {
        "en"
    } else {
        &launch.language
    };
    match crate::campaign::career::CareerRun::new(vfs, data, career, path, profile, lang) {
        Some(run) => patrol.attach_career(run),
        None => bail!("the career has no orders"),
    }
    Ok(Loaded {
        scenario,
        own_weather: true,
        patrol: Some(patrol),
    })
}

/// What a menu starts: a mission (single mission or academy course) or a career patrol.
#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    /// A mission file.
    Mission(MissionLaunch),
    /// A career patrol.
    Career(CareerLaunch),
    /// A patrol save (`crate::saves`): the file and the scenario it rebuilds.
    Saved(std::path::PathBuf, crate::saves::Source),
    /// A replay played back (`crate::replay`; the replay list's Start): the file and the
    /// scenario its start rebuilds. The playback itself goes with the game
    /// (`crate::sim_thread::ReplayMode::Play`).
    Replay(std::path::PathBuf, crate::saves::Source),
}

/// The realism of a saved patrol comes from the save, not from the launch.
const SAVED_REALISM: [bool; opensh_ui::settings::REALISM_OPTIONS] =
    [false; opensh_ui::settings::REALISM_OPTIONS];

impl Launch {
    /// The launch of a menu action, if it starts something.
    pub fn of(action: &Action) -> Option<Launch> {
        match action {
            Action::StartMission(l) => Some(Launch::Mission(l.clone())),
            Action::StartCareer(l) => Some(Launch::Career(l.clone())),
            _ => None,
        }
    }

    /// The mission file, if any.
    pub fn mission_path(&self) -> Option<&str> {
        match self {
            Launch::Mission(l) => Some(&l.mission.path),
            Launch::Saved(_, crate::saves::Source::Mission(p, _))
            | Launch::Replay(_, crate::saves::Source::Mission(p, _)) => Some(p),
            Launch::Career(_) | Launch::Saved(..) | Launch::Replay(..) => None,
        }
    }

    /// The realism switches.
    pub fn realism(&self) -> &[bool; opensh_ui::settings::REALISM_OPTIONS] {
        match self {
            Launch::Mission(l) => &l.realism,
            Launch::Career(l) => &l.realism,
            Launch::Saved(..) | Launch::Replay(..) => &SAVED_REALISM,
        }
    }

    /// One line for logs.
    pub fn describe(&self) -> String {
        match self {
            Launch::Mission(l) => format!("{} ({})", l.mission.name, l.mission.path),
            Launch::Career(l) => format!(
                "career patrol: {} {}-{:02}, {} from {}",
                l.start.flotilla_string,
                l.start.year,
                l.start.month,
                l.start.boat,
                l.start.base_name
            ),
            Launch::Saved(path, source) => {
                format!("saved patrol {} ({})", path.display(), source.describe())
            }
            Launch::Replay(path, source) => {
                format!("replay {} ({})", path.display(), source.describe())
            }
        }
    }

    /// The orders page of a mission: its briefing (a saved or replayed single mission's read
    /// again in the text language `lang`). A career patrol's come with its board.
    pub fn orders(&self, vfs: &Vfs, lang: &str) -> Option<opensh_ui::hud::OrdersModel> {
        match self {
            Launch::Mission(l) => opensh_hud::game_hud::orders_of_briefing(&l.mission.briefing),
            _ => opensh_hud::game_hud::orders_for(vfs, lang, self.mission_path()?),
        }
    }

    /// The loading picture: the mission's (`Media.cfg`), for a patrol the campaign map
    /// picture `Map.tga` of `data/Menu/Loading` when the data has it.
    pub fn picture(&self, vfs: &Vfs) -> Option<String> {
        match self {
            Launch::Mission(l) => crate::loading::picture_for(vfs, Some(&l.mission.path)),
            Launch::Saved(_, crate::saves::Source::Mission(p, _))
            | Launch::Replay(_, crate::saves::Source::Mission(p, _)) => {
                crate::loading::picture_for(vfs, Some(p))
            }
            Launch::Career(_) | Launch::Saved(..) | Launch::Replay(..) => {
                let p = "data/Menu/Loading/Map.tga";
                vfs.exists(p).then(|| p.to_string())
            }
        }
    }

    /// A new game (a mission or a career patrol), not a loaded save or replay: it takes the
    /// fidelity setting of the settings ([`Launch::load_with`]).
    pub fn is_new(&self) -> bool {
        matches!(self, Launch::Mission(_) | Launch::Career(_))
    }

    /// [`Launch::load`] with the fidelity setting a new game starts with (the settings'
    /// game rules, `crate::config::fidelity`); a loaded save or replay keeps its own.
    pub fn load_with(
        &self,
        vfs: &Vfs,
        rules: &SetRules,
        careers_dir: Option<&Path>,
        seed: u64,
        fidelity: &Fidelity,
    ) -> Result<Loaded> {
        let mut loaded = self.load(vfs, rules, careers_dir, seed)?;
        if self.is_new() {
            start_fidelity(&mut loaded.scenario.state, fidelity);
        }
        Ok(loaded)
    }

    /// Loads the scenario with the data set's values; careers are kept in `careers_dir`.
    /// A new game runs the default fidelity setting ([`Launch::load_with`] sets the
    /// settings').
    pub fn load(
        &self,
        vfs: &Vfs,
        rules: &SetRules,
        careers_dir: Option<&Path>,
        seed: u64,
    ) -> Result<Loaded> {
        match self {
            Launch::Mission(l) => load_launch(vfs, l, seed),
            Launch::Career(l) => load_career(vfs, rules, careers_dir, l, seed),
            Launch::Saved(path, _) => crate::saves::load(vfs, rules, careers_dir, path),
            Launch::Replay(path, _) => {
                let profile = crate::campaign::career::save_profile(vfs, rules.profile);
                let replay = crate::replay::Replay::read(path, &profile)?;
                crate::replay::rebuild_start(vfs, rules, &replay)
            }
        }
    }
}

/// Sets the fidelity setting a new game starts with, before its first tick; saves and
/// replays of the game carry it from then on (`opensh_sim::save`).
pub fn start_fidelity(state: &mut opensh_sim::SimState, fidelity: &Fidelity) {
    tracing::info!("fidelity: {}", fidelity.describe());
    state.set_fidelity(fidelity.clone());
}

/// What the front end shows besides the menus.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadingView {
    /// The loading picture (virtual path), if the data has one.
    pub picture: Option<String>,
    /// 0..1.
    pub progress: f32,
    /// A line under the bar (a multiplayer battle's Synchronizing, Changing Files or
    /// Generating, the data's strings), if any.
    pub caption: Option<String>,
    /// The orders typed on the picture's paper (`|` breaks lines), if any.
    pub orders: Option<String>,
    /// The picture's texture once loaded (`Some(None)`: it did not load).
    texture: Option<Option<crate::loading::Picture>>,
}

impl LoadingView {
    /// The loading screen for a picture, at 0 %.
    pub fn new(picture: Option<String>) -> LoadingView {
        LoadingView {
            picture,
            progress: 0.0,
            caption: None,
            orders: None,
            texture: None,
        }
    }
}

/// The menus (a [`ScreenStack`] over the original pages) and the loading screen.
#[derive(Debug)]
pub struct FrontEnd {
    /// The interface of the data set.
    pub ui: Ui,
    /// The menu screens; `stack.data.settings` are the settings in effect.
    pub stack: ScreenStack,
    /// Shown instead of the menus while a mission loads.
    pub loading: Option<LoadingView>,
    /// The running data set (the loading route's built-in default depends on it).
    profile: opensh_app::profile::ProfileId,
}

impl FrontEnd {
    /// Loads the interface for `roots` in the settings' text language and opens the main
    /// menu (with GO TO GAME when `game_running`); the career desk saves with the running
    /// `profile` (`crate::profile::SetRules::profile`).
    pub fn open(
        roots: &[PathBuf],
        settings: Settings,
        realism: RealismModel,
        game_running: bool,
        profile: opensh_app::profile::ProfileId,
    ) -> Result<FrontEnd> {
        let vfs = Vfs::shared(roots.iter().cloned()).context("opening data roots")?;
        // The window sets the careers and saves folders from its settings path
        // ([`FrontEndData::careers_dir`]); scripted runs and tests get a careers folder only
        // from `OPENSH_CONFIG` (never the user's own folder by default).
        let careers_dir = opensh_core::env::path("OPENSH_CONFIG")
            .and_then(|_| crate::campaign::career::careers_dir(None));
        let replays_dir =
            opensh_core::env::path("OPENSH_CONFIG").and_then(|_| crate::replay::replays_dir(None));
        let career_desk = match crate::campaign::desk::GameDesk::new(&vfs, profile) {
            Ok(d) => Some(opensh_ui::screens::career_desk::DeskRef::new(d)),
            Err(e) => {
                tracing::warn!("career desk: {e:#}");
                None
            }
        };
        let lang = settings.languages.text.clone();
        let missions = list_single_missions(&vfs, &lang);
        let boats = opensh_ui::missions::list_boats(&vfs);
        tracing::info!(
            "front end: {} single missions, realism {} %",
            missions.len(),
            realism.percentage(&settings.realism)
        );
        let mut ui = Ui::load(vfs, &lang, CanvasPolicy::Auto)?;
        ui.tree
            .recentre_stock_pages(&crate::profile::ui_stock_pages_of(profile));
        let data = FrontEndData {
            settings,
            realism,
            boats,
            missions,
            game_running,
            mission_summary: None,
            detected: false,
            career_patrol: false,
            net: Default::default(),
            keys: Vec::new(),
            help_keys: Vec::new(),
            display: Default::default(),
            mod_options: Default::default(),
            fidelity: Default::default(),
            careers_dir,
            saves_dir: None,
            save_run: None,
            replays_dir,
            replay_recorded: false,
            career_desk,
            museum_view: None,
        };
        let stack = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
        Ok(FrontEnd {
            ui,
            stack,
            loading: None,
            profile,
        })
    }

    /// The settings in effect.
    pub fn settings(&self) -> &Settings {
        &self.stack.data.settings
    }

    /// Back to a fresh main menu (GO TO GAME when `game_running`); the settings stay.
    /// `summary`: the running mission's debriefing as it stands, opened by EXIT GAME.
    pub fn main_menu(&mut self, game_running: bool, summary: Option<DebriefModel>) {
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = game_running;
        data.mission_summary = summary.filter(|_| game_running);
        self.stack = ScreenStack::new(&mut self.ui, data, Box::new(MainMenu));
        self.loading = None;
    }

    /// The pause menu over the running game (`Page SaveInGame`: Options, Save, Continue,
    /// Exit Patrol, Save and exit; `opensh_ui::screens::saves::PauseMenu`). `summary`: the
    /// running mission's debriefing as it stands, shown when the player leaves;
    /// `detected`: an enemy has the boat detected (leaving surrenders it).
    pub fn pause_menu(&mut self, summary: Option<DebriefModel>, detected: bool) {
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = true;
        data.mission_summary = summary;
        data.detected = detected;
        self.stack = ScreenStack::new(
            &mut self.ui,
            data,
            Box::new(opensh_ui::screens::saves::PauseMenu::default()),
        );
        self.loading = None;
    }

    /// The debriefing page (`Page final`) for `model` alone: its Exit goes to the main menu
    /// ([`Action::EndMission`]), its Continue (a mission not ended) back to the game.
    pub fn debrief(&mut self, model: DebriefModel) {
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = !model.ended;
        data.mission_summary = None;
        self.stack = ScreenStack::new(&mut self.ui, data, Box::new(Debrief::new(model)));
        self.loading = None;
    }

    /// The dock prompt of a career patrol (`Page final` with the "Dock at: `<port>`" line):
    /// Continue back to the game, Return to base ends the patrol at the port
    /// ([`Action::EndPatrolAtPort`]).
    pub fn dock_prompt(&mut self, model: DebriefModel, port: &str) {
        let line = self
            .ui
            .menu_string(opensh_campaign::world::text_ids::DOCK_AT)
            .replacen("%s", port, 1);
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = true;
        data.mission_summary = None;
        self.stack = ScreenStack::new(
            &mut self.ui,
            data,
            Box::new(Debrief::dock_prompt(model, line)),
        );
        self.loading = None;
    }

    /// After a career patrol: the patrol report (`Page_patrolHist`, the last patrol
    /// selected), whose Back opens the office (`Page career menu`, Back to the main menu).
    /// Without a save (no careers folder) the main menu.
    pub fn after_patrol(&mut self, save: Option<&Path>) {
        let career = save.and_then(|p| read_saved(&self.stack.data, p));
        let mut data = std::mem::take(&mut self.stack.data);
        data.game_running = false;
        let root: Box<dyn opensh_ui::screens::Screen> = match career {
            Some(c) if !c.patrols.is_empty() => Box::new(PatrolHistory::new(c, true)),
            Some(c) => Box::new(CareerOffice::new(c, true)),
            None => Box::new(MainMenu),
        };
        self.stack = ScreenStack::new(&mut self.ui, data, root);
        self.loading = None;
    }

    /// Takes new settings; a new text language reloads the menu strings and the mission
    /// list (texts already on screen change when their page is entered again).
    pub fn apply_settings(&mut self, settings: &Settings) {
        let lang = &settings.languages.text;
        if *lang != self.stack.data.settings.languages.text || self.stack.data.missions.is_empty() {
            self.ui.strings = opensh_ui::assets::load_strings(&self.ui.vfs, lang);
            self.ui.own = opensh_assets::language::load_own(&self.ui.vfs, lang);
            self.ui.help = opensh_assets::language::load_help(&self.ui.vfs, lang);
            opensh_ui::hud::help::ensure_buttons(&mut self.ui);
            self.stack.data.missions = list_single_missions(&self.ui.vfs, lang);
        }
        self.stack.data.settings = settings.clone();
    }

    /// Feeds input to the menus (ignored while loading).
    pub fn handle(&mut self, input: Input) -> Vec<Action> {
        if self.loading.is_some() && !matches!(input, Input::Tick(_)) {
            return Vec::new();
        }
        self.stack.handle(&mut self.ui, input)
    }

    /// The draw list for a `w`×`h` screen: the loading screen or the menus.
    pub fn draw(&mut self, w: u32, h: u32) -> DrawList {
        match &mut self.loading {
            Some(l) => {
                let ui = &mut self.ui;
                let route = crate::loading::default_path(self.profile);
                let texture = l
                    .texture
                    .get_or_insert_with(|| {
                        l.picture
                            .as_deref()
                            .and_then(|p| crate::loading::load_picture(ui, p, route))
                    })
                    .as_ref();
                let mut list = crate::loading::draw(ui, texture, l.progress, (w, h));
                if let Some(o) = l.orders.as_deref() {
                    crate::loading::draw_orders(ui, &mut list, texture, o, (w, h));
                }
                if let Some(c) = l.caption.as_deref() {
                    crate::loading::draw_caption(ui, &mut list, texture, c, (w, h));
                }
                list
            }
            None => {
                // The menu scale (`[Interface] MenuScale`); hit tests use this draw.
                let viewport = Viewport {
                    menu_scale: self.stack.data.settings.interface.menu_factor(),
                    ..Viewport::new(w, h)
                };
                self.stack.draw(&mut self.ui, viewport)
            }
        }
    }

    /// Runs one scripted step at a `w`×`h` screen (the menus are drawn first, so items
    /// are where a player would see them). [`MenuStep::Shot`] is the caller's.
    pub fn step(&mut self, step: &MenuStep, w: u32, h: u32) -> Result<Vec<Action>> {
        let _ = self.draw(w, h);
        let ui = &mut self.ui;
        let stack = &mut self.stack;
        let screen = stack.current();
        let find = |stack: &ScreenStack, ui: &Ui, t: &MenuTarget| -> Result<ItemId> {
            let id = match t {
                MenuTarget::Text(s) => stack.item_by_text(ui, *s),
                MenuTarget::Name(n) => stack.item_named(ui, n),
                MenuTarget::Id(i) => Some(ItemId(*i)),
            };
            id.filter(|id| stack.item_rect(*id, ui).is_some())
                .ok_or_else(|| anyhow!("menu script: {t:?} is not on the screen `{screen}`"))
        };
        Ok(match step {
            MenuStep::Click(t) => {
                let id = find(stack, ui, t)?;
                stack.click_item(ui, id).unwrap_or_default()
            }
            MenuStep::Row(t, row) => {
                let id = find(stack, ui, t)?;
                let rect = stack
                    .item_rect(id, ui)
                    .ok_or_else(|| anyhow!("menu script: {t:?} not drawn"))?;
                let node = ui.tree.node(id).ok_or_else(|| anyhow!("no item {t:?}"))?;
                let visible =
                    opensh_ui::widgets::key_f32(&ui.tree.layout.items[node], "VisibleItems")
                        .unwrap_or(1.0)
                        .max(1.0);
                if *row as f32 >= visible {
                    bail!("menu script: row {row} is not visible in {t:?} ({visible} rows)");
                }
                let rh = rect.h / visible;
                stack
                    .click_at(ui, rect.x + rect.w * 0.3, rect.y + rh * (*row as f32 + 0.5))
                    .unwrap_or_default()
            }
            MenuStep::Answer(i) => {
                let id = stack
                    .dialog_button(ui, *i)
                    .ok_or_else(|| anyhow!("menu script: no message box answer {i}"))?;
                // The box is placed by the draw above.
                stack.click_item(ui, id).unwrap_or_default()
            }
            MenuStep::Key(k) => stack.handle(ui, Input::Key(*k)),
            MenuStep::Text(t) => stack.handle(ui, Input::Text(t.clone())),
            MenuStep::Tick(s) => stack.handle(ui, Input::Tick(*s)),
            MenuStep::Shot(_) | MenuStep::Progress(_) | MenuStep::Pause(_) => Vec::new(),
        })
    }
}

/// An item for a scripted click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTarget {
    /// The item showing menu string `n` (decimal).
    Text(u32),
    /// The item id (`0x...`).
    Id(u32),
    /// The item called this (case-insensitive).
    Name(String),
}

/// One step of a `--menu-script`.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuStep {
    /// `click:<target>`.
    Click(MenuTarget),
    /// `row:<target>:<n>`: click visible row `n` (0-based) of a list.
    Row(MenuTarget, usize),
    /// `answer:<n>`: the message box's answer `n` (0-based; `yes` = 0, `no` = 1).
    Answer(usize),
    /// `key:escape|enter|backspace|up|down|left|right|pageup|pagedown|home|end|tab`.
    Key(Key),
    /// `text:<characters>`: typed into the focused edit box (click it first).
    Text(String),
    /// `tick:<seconds>`: let menu time pass (the ticker).
    Tick(f32),
    /// `shot:<file>`: render what the front end shows (headless).
    Shot(PathBuf),
    /// `progress:<0..1>`: set the loading bar (after a launch; for screenshots).
    Progress(f32),
    /// `pause` / `pause:detected`: the in-game pause menu as over a running mission (no
    /// debriefing figures; `detected`: an enemy has the boat detected), for stills of the
    /// pause page, its leave question and the debriefing after it.
    Pause(bool),
}

fn target(s: &str) -> Result<MenuTarget> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16)
            .map(MenuTarget::Id)
            .map_err(|_| anyhow!("bad item id `{s}`"));
    }
    if let Ok(n) = s.parse::<u32>() {
        return Ok(MenuTarget::Text(n));
    }
    if s.is_empty() {
        bail!("empty menu target");
    }
    Ok(MenuTarget::Name(s.to_string()))
}

/// Parses a `--menu-script`: steps separated by `;` (see [`MenuStep`]), e.g.
/// `click:4; click:1941; click:0x66000002`.
pub fn parse_script(s: &str) -> Result<Vec<MenuStep>> {
    s.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (verb, rest) = p.split_once(':').unwrap_or((p, ""));
            let step = match verb.trim().to_ascii_lowercase().as_str() {
                "click" => MenuStep::Click(target(rest)?),
                "row" => {
                    let (t, n) = rest
                        .rsplit_once(':')
                        .ok_or_else(|| anyhow!("`row` needs <target>:<n>"))?;
                    MenuStep::Row(target(t)?, n.trim().parse().context("row number")?)
                }
                "answer" => MenuStep::Answer(match rest.trim().to_ascii_lowercase().as_str() {
                    "yes" => 0,
                    "no" => 1,
                    n => n.parse().context("answer number")?,
                }),
                "yes" => MenuStep::Answer(0),
                "no" => MenuStep::Answer(1),
                "key" => MenuStep::Key(match rest.trim().to_ascii_lowercase().as_str() {
                    "escape" | "esc" => Key::Escape,
                    "enter" => Key::Enter,
                    "backspace" => Key::Backspace,
                    "up" => Key::Up,
                    "down" => Key::Down,
                    "left" => Key::Left,
                    "right" => Key::Right,
                    "pageup" => Key::PageUp,
                    "pagedown" => Key::PageDown,
                    "home" => Key::Home,
                    "end" => Key::End,
                    "tab" => Key::Tab,
                    k => bail!(
                        "unknown key `{k}` (escape, enter, backspace, up, down, left, right, \
                         pageup, pagedown, home, end, tab)"
                    ),
                }),
                "text" => MenuStep::Text(rest.to_string()),
                "tick" => MenuStep::Tick(rest.trim().parse().context("tick seconds")?),
                "shot" if !rest.trim().is_empty() => MenuStep::Shot(PathBuf::from(rest.trim())),
                "progress" => MenuStep::Progress(rest.trim().parse().context("progress")?),
                "pause" => MenuStep::Pause(match rest.trim().to_ascii_lowercase().as_str() {
                    "" => false,
                    "detected" => true,
                    r => bail!("unknown pause option `{r}` (detected)"),
                }),
                _ => bail!("unknown menu script step `{p}`"),
            };
            Ok(step)
        })
        .collect::<Result<Vec<_>>>()
        .with_context(|| format!("parsing --menu-script {s:?}"))
}

/// The script that starts the first single mission from the main menu (SINGLE MISSION,
/// SINGLE MISSIONS, the start button of the stock layout).
pub const START_FIRST_MISSION: &str = "click:4; click:1941; click:0x66000002";

/// The script that starts the Navigation course of the Naval Academy (NAVAL ACADEMY,
/// Navigation, Start).
pub const START_ACADEMY: &str = "click:2; click:1350; click:4010";

/// The script that starts a new career with the first year and flotilla (CAREER, Accept on
/// the profiles page, NEW CAREER, Start on the set-up page, the wall map in the office,
/// Start on the patrol orders; observed order).
pub const START_CAREER: &str =
    "click:3; click:212; click:0x3000001; click:4010; click:Mission; click:4010";

/// Where a scripted run ended up.
#[derive(Debug, Default)]
pub struct ScriptOutcome {
    /// The launch, if the script started a mission or a patrol.
    pub launch: Option<Launch>,
    /// Quit was confirmed.
    pub quit: bool,
    /// Every action, in order.
    pub actions: Vec<Action>,
}

/// Runs `steps` on the front end at a `w`×`h` screen; `shot` renders [`MenuStep::Shot`]
/// steps. After a launch the front end shows the loading screen (picture of the mission)
/// and only `shot` and `progress` steps run on.
pub fn run_script(
    front: &mut FrontEnd,
    steps: &[MenuStep],
    (w, h): (u32, u32),
    mut shot: impl FnMut(&mut FrontEnd, &Path) -> Result<()>,
) -> Result<ScriptOutcome> {
    let mut out = ScriptOutcome::default();
    for step in steps {
        match step {
            MenuStep::Shot(path) => {
                shot(front, path)?;
                continue;
            }
            MenuStep::Progress(p) => {
                match front.loading.as_mut() {
                    Some(l) => l.progress = p.clamp(0.0, 1.0),
                    None => bail!("menu script: `progress` before a launch"),
                }
                continue;
            }
            MenuStep::Pause(detected) => {
                front.pause_menu(None, *detected);
                continue;
            }
            _ => {}
        }
        if out.launch.is_some() || out.quit {
            bail!("menu script: step {step:?} after the menus closed");
        }
        for action in front.step(step, w, h)? {
            if let Some(l) = Launch::of(&action) {
                tracing::info!("menu: start {}", l.describe());
                let lang = front.settings().languages.text.clone();
                let mut view = LoadingView::new(l.picture(&front.ui.vfs));
                view.orders = l.orders(&front.ui.vfs, &lang).map(|o| o.briefing);
                front.loading = Some(view);
                out.launch = Some(l);
            } else {
                tracing::info!("menu: {action:?}");
            }
            match &action {
                Action::SettingsChanged(s) => front.apply_settings(s),
                Action::Quit => out.quit = true,
                _ => {}
            }
            out.actions.push(action);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new game's start as the window makes it (the settings' fidelity, `start_fidelity`)
    /// saved and loaded, and the replay start alike (a replay's start is a patrol save
    /// body): the loaded game runs the setting and realism it was started with, whatever
    /// the settings say now.
    #[test]
    fn a_save_of_a_new_game_restores_its_fidelity_and_realism() {
        use opensh_sim::fidelity::{EscortDoctrine, Profile, Switch};
        use opensh_ui::settings::{EscortChoice, FidelityOptions, FidelityProfile};
        let vfs = Vfs::default();
        let rules = SetRules::detect(&vfs);
        let mut chosen = FidelityOptions {
            profile: FidelityProfile::OpenShPlus,
            escorts: EscortChoice::Hard,
            ..Default::default()
        };
        chosen.overrides.insert("convoy_scatter".into(), false);
        let fidelity = crate::config::fidelity(&chosen);
        let mut scenario = crate::session::load_scenario(&vfs, None, "slice", 5).unwrap();
        let mut flags = [false; opensh_ui::settings::REALISM_OPTIONS];
        flags[2] = true;
        scenario.state.set_realism(Realism::from_flags(flags));
        start_fidelity(&mut scenario.state, &fidelity);
        assert_eq!(scenario.state.fidelity.profile, Profile::OpenShPlus);
        assert_eq!(scenario.state.fidelity.escorts, EscortDoctrine::Hard);
        assert!(!scenario.state.fidelity.on(Switch::ConvoyScatter));
        let body = crate::saves::capture(&scenario.state, None).unwrap();
        let profile = crate::campaign::career::save_profile(&vfs, rules.profile);
        let source = crate::saves::Source::Builtin("slice".into());
        let text = crate::saves::compose(&source, "", &body, &profile);
        let file = crate::saves::parse(&text, &profile).unwrap();
        let loaded = crate::saves::rebuild(&vfs, &rules, None, &file).unwrap();
        let state = &loaded.scenario.state;
        assert_eq!(state.fidelity, fidelity);
        assert_eq!(state.realism, scenario.state.realism);
        assert!(
            state.tunables.is_empty(),
            "a windowed game has no tunable overrides"
        );
        // A loaded save is not a new game: it keeps its own setting.
        let saved = Launch::Saved(std::path::PathBuf::from("x.patrol"), source);
        assert!(!saved.is_new());
    }

    /// A new game's pack options (the settings' overrides for the data profile) reach the
    /// tuning at the start (`crate::profile::install_tuning`); a save keeps only the
    /// overrides, and the load derives the same defaults from the same data.
    #[test]
    fn a_new_games_pack_options_apply_at_the_start_and_after_a_load() {
        use opensh_app::profile::{ProfileId, ProfileSettings};
        use opensh_sim::fidelity::Switch;
        use opensh_ui::settings::FidelityOptions;
        let vfs = Vfs::default();
        let rules = SetRules::detect(&vfs);
        let tuning = crate::profile::load_tuning(
            &vfs,
            &ProfileSettings::built_in(ProfileId::Oae),
            &crate::profile::CompressionLimits::default(),
        );
        assert_eq!(tuning.boat_collision_factor, 16.0, "the profile's stand-in");
        let mut chosen = FidelityOptions {
            data_profile: "oae".into(),
            ..Default::default()
        };
        chosen
            .overrides
            .insert("pack_collision_damage".into(), false);
        chosen
            .overrides
            .insert("pack_night_vision_cut".into(), true);
        let fidelity = crate::config::fidelity(&chosen);
        let mut scenario = crate::session::load_scenario(&vfs, None, "slice", 5).unwrap();
        start_fidelity(&mut scenario.state, &fidelity);
        crate::profile::install_tuning(&mut scenario.state, &tuning);
        let check = |state: &opensh_sim::SimState| {
            assert_eq!(state.tuning.boat_collision_factor, 1.0, "set off: stock's");
            assert_eq!(
                state.tuning.hydrophone_block_depth, tuning.hydrophone_block_depth,
                "the others as shipped"
            );
            assert_eq!(state.fidelity.pack_defaults, tuning.pack_defaults());
            assert!(state.fidelity.on(Switch::PackNightVisionCut), "set on");
            assert!(state.fidelity.on(Switch::PackHydrophoneBlock), "shipped on");
            assert!(
                !state.fidelity.on(Switch::PackAirHomingTorpedoes),
                "shipped off"
            );
        };
        check(&scenario.state);
        let body = crate::saves::capture(&scenario.state, None).unwrap();
        let profile = crate::campaign::career::save_profile(&vfs, rules.profile);
        let source = crate::saves::Source::Builtin("slice".into());
        let text = crate::saves::compose(&source, "", &body, &profile);
        let file = crate::saves::parse(&text, &profile).unwrap();
        let mut loaded = crate::saves::rebuild(&vfs, &rules, None, &file).unwrap();
        assert!(
            loaded.scenario.state.fidelity.pack_defaults.is_empty(),
            "never saved"
        );
        assert_eq!(
            loaded.scenario.state.fidelity, fidelity,
            "the overrides saved"
        );
        crate::profile::install_tuning(&mut loaded.scenario.state, &tuning);
        check(&loaded.scenario.state);
    }

    #[test]
    fn debriefing_to_page_model() {
        use opensh_sim::mission::debrief::{DebriefObjective, SideTotals};
        use opensh_sim::mission::script::EndReason;
        let objective = |name: &str, primary, status| DebriefObjective {
            name: name.into(),
            primary,
            status,
            renown: 100.0,
        };
        let mut d = Debriefing {
            title: "Battleship".into(),
            status: MissionStatus::Accomplished,
            end: None,
            elapsed: 600.0,
            objectives: vec![
                objective("Sink it", true, ObjectiveStatus::Complete),
                objective("Come home", false, ObjectiveStatus::Incomplete),
                objective("Spare", false, ObjectiveStatus::Failed),
            ],
            kills: Vec::new(),
            kill_awards: Vec::new(),
            tonnage_sunk: SideTotals {
                allied: 29_149.6,
                axis: 0.0,
                neutral: 0.4,
            },
            units_lost: SideTotals {
                allied: 2.0,
                axis: 1.0,
                neutral: 0.0,
            },
            crew_start: CrewCount {
                healthy: 23,
                wounded: 0,
                dead: 0,
            },
            crew_end: CrewCount {
                healthy: 20,
                wounded: 2,
                dead: 1,
            },
            renown: 100.0,
        };
        let m = debrief_model(&d);
        assert_eq!(m.title, "Battleship");
        assert!(m.accomplished);
        assert!(!m.ended, "still running: Continue offered");
        assert_eq!(m.numbers, [29_150, 0, 0, 2, 1, 0]);
        assert_eq!(m.crew, [(23, 0, 0), (20, 2, 1)]);
        assert_eq!(
            m.objectives,
            vec![
                ("Sink it".into(), true, ObjectiveState::Complete),
                ("Come home".into(), false, ObjectiveState::Incomplete),
                ("Spare".into(), false, ObjectiveState::Failed),
            ]
        );
        d.status = MissionStatus::BoatLost;
        d.end = Some(EndReason::BoatLost);
        let m = debrief_model(&d);
        assert!(!m.accomplished);
        assert!(m.ended);
    }

    #[test]
    fn script_syntax() {
        let s = parse_script(
            "click:4; click:0x66000002; click:BackB; row:0x66000004:2; yes; answer:1; key:esc; text:Otto K; tick:0.5; shot:a/b.png",
        )
        .unwrap();
        assert_eq!(
            s,
            vec![
                MenuStep::Click(MenuTarget::Text(4)),
                MenuStep::Click(MenuTarget::Id(0x6600_0002)),
                MenuStep::Click(MenuTarget::Name("BackB".into())),
                MenuStep::Row(MenuTarget::Id(0x6600_0004), 2),
                MenuStep::Answer(0),
                MenuStep::Answer(1),
                MenuStep::Key(Key::Escape),
                MenuStep::Text("Otto K".into()),
                MenuStep::Tick(0.5),
                MenuStep::Shot(PathBuf::from("a/b.png")),
            ]
        );
        assert_eq!(
            parse_script("key:Down; key:pageup; key:tab").unwrap(),
            vec![
                MenuStep::Key(Key::Down),
                MenuStep::Key(Key::PageUp),
                MenuStep::Key(Key::Tab),
            ]
        );
        assert!(parse_script("key:f1").is_err());
        assert!(parse_script("jump:1").is_err());
        assert!(parse_script("row:3").is_err());
        assert_eq!(parse_script(START_FIRST_MISSION).unwrap().len(), 3);
        assert_eq!(parse_script(START_ACADEMY).unwrap().len(), 3);
        assert_eq!(parse_script(START_CAREER).unwrap().len(), 6);
    }
}
