//! Patrol saves of the running game: save and load at any moment of a mission or a
//! campaign patrol (`documentation/saves.md`, "Patrol saves";
//! `documentation/game/saving.md`, "Saving and loading").
//!
//! A save is one JSON document: the header members (kind `patrol`), `patrol` (what the
//! game rebuilds the scenario from: the [`Source`], the seed and the title), `sim` (the
//! simulation, `opensh_sim::save`) and the game's own parts (`campaign`: the campaign
//! traffic in play; `career`: a career patrol's run with its career; `map`, `log`,
//! `notepad`, `view`, `crew`, `marks`: the window's). Loading rebuilds the scenario from
//! its source with the save's seed, then restores the simulation and the game parts into
//! it, so the patrol runs on exactly from the saved moment.
//!
//! Files live in the `saves` folder next to the settings file (`<name>.patrol`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use opensh_campaign::CampaignTime;
use opensh_save::{Kind, SaveDoc, SaveError, SaveProfile, Schema, Value};
use opensh_sim::SimState;
use opensh_sim::data::UnitCatalog;
use opensh_sim::save::RestoreData;
use opensh_ui::missions::BoatChoice;
use opensh_vfs::Vfs;

use crate::campaign::{PatrolStart, PatrolStreamer};
use crate::session::Loaded;

/// The patrol save format this build writes and reads (the base version, ADR 0021
/// "Development phase").
pub const PATROL_FORMAT: u32 = 1;

/// The patrol save's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Patrol,
    oldest: 1,
    current: PATROL_FORMAT,
    steps: &[],
};

/// File extension of patrol saves.
pub const EXTENSION: &str = "patrol";
/// File stem of a save given an empty name.
pub const QUICK_SAVE: &str = "quicksave";
/// Folder of patrol saves, next to the settings file.
pub const SAVES_FOLDER: &str = "saves";
/// The member of what to rebuild.
pub const PATROL_SECTION: &str = "patrol";
/// The member of the campaign traffic in play.
pub const CAMPAIGN_SECTION: &str = "campaign";
/// The member of the maps' drawings and the plotted course.
pub const MAP_SECTION: &str = "map";
/// The member of a career patrol's run (tracker, kills, radio, the career file's name)
/// and its career.
pub const CAREER_SECTION: &str = "career";
/// The member of the message log, the radio messages page and the captain's log.
pub const LOG_SECTION: &str = "log";
/// The member of the attack notepad.
pub const NOTEPAD_SECTION: &str = "notepad";
/// The member of the station and the camera.
pub const VIEW_SECTION: &str = "view";
/// The member of the crew's reaction clocks.
pub const CREW_SECTION: &str = "crew";
/// The hits on the hulls, from which their damage marks follow (`crate::hull_marks`).
pub const MARKS_SECTION: &str = "marks";
/// The window's members (`Game::save_parts`), restored after the scenario is rebuilt.
pub const WINDOW_SECTIONS: [&str; 6] = [
    MAP_SECTION,
    LOG_SECTION,
    NOTEPAD_SECTION,
    VIEW_SECTION,
    CREW_SECTION,
    MARKS_SECTION,
];

/// What the scenario of a save is rebuilt from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A mission file (single mission, academy course) by virtual path, with the boat
    /// chosen on the single-missions page (`None`: the mission's own).
    Mission(String, Option<BoatChoice>),
    /// A built-in scenario (`slice`, `escort`, `air`).
    Builtin(String),
    /// A free campaign patrol (`--campaign`) from its start.
    Campaign(PatrolStart),
    /// A career patrol: the career is in the save (`career`), the patrol starts
    /// from its orders.
    Career,
    /// A multiplayer battle (`crate::net_game`): the mission text with its seats, as the
    /// host sent it. The text is not written into the file (it travels with the battle's
    /// start); a file read back has an empty one and cannot be rebuilt.
    Multiplayer(String),
}

impl Source {
    /// One line for logs and the save list.
    pub fn describe(&self) -> String {
        match self {
            Source::Mission(p, None) => p.clone(),
            Source::Mission(p, Some(b)) => format!("{p}, {}", b.label()),
            Source::Builtin(n) => format!("{n} scenario"),
            Source::Campaign(s) => format!("campaign patrol from {}", s.time),
            Source::Career => "career patrol".to_string(),
            Source::Multiplayer(_) => "multiplayer battle".to_string(),
        }
    }

    /// The source of a game started from the flags (`--campaign`, `--mission`, else the
    /// built-in scenario).
    pub fn of_args(a: &crate::cli::Args) -> Option<Source> {
        if a.campaign {
            PatrolStart::parse(&a.date, &a.at, &a.boat, a.radius_km)
                .ok()
                .map(Source::Campaign)
        } else if let Some(m) = &a.mission {
            Some(Source::Mission(m.clone(), None))
        } else {
            Some(Source::Builtin(a.builtin().to_string()))
        }
    }

    /// The source as saved.
    pub(crate) fn saved(&self) -> SavedSource {
        match self {
            Source::Mission(path, boat) => SavedSource::Mission {
                mission: path.clone(),
                boat: boat.as_ref().map(|b| SavedBoat {
                    name: b.name.clone(),
                    boat: b.boat,
                    year: b.year,
                }),
            },
            Source::Builtin(name) => SavedSource::Builtin {
                scenario: name.clone(),
            },
            Source::Campaign(start) => SavedSource::Campaign {
                start: start.time,
                lat: start.at.lat,
                lon: start.at.lon,
                boat: start.boat.clone(),
                radius_m: start.radius_m,
                heading: start.heading_deg,
            },
            Source::Career => SavedSource::Career,
            Source::Multiplayer(_) => SavedSource::Multiplayer,
        }
    }

    /// The source of a saved one.
    pub(crate) fn of_saved(s: SavedSource) -> Source {
        match s {
            SavedSource::Mission { mission, boat } => Source::Mission(
                mission,
                boat.map(|b| BoatChoice {
                    name: b.name,
                    boat: b.boat,
                    year: b.year,
                }),
            ),
            SavedSource::Builtin { scenario } => Source::Builtin(scenario),
            SavedSource::Campaign {
                start,
                lat,
                lon,
                boat,
                radius_m,
                heading,
            } => Source::Campaign(PatrolStart {
                time: start,
                at: opensh_core::coords::GeoPos::new(lon, lat, 0.0),
                boat,
                radius_m,
                heading_deg: heading,
            }),
            SavedSource::Career => Source::Career,
            SavedSource::Multiplayer => Source::Multiplayer(String::new()),
        }
    }
}

/// A [`Source`] as saved.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedSource {
    /// A mission file by virtual path, with the boat chosen (`None`: the mission's own).
    Mission {
        /// The mission file.
        mission: String,
        /// The boat chosen.
        #[serde(default)]
        boat: Option<SavedBoat>,
    },
    /// A built-in scenario.
    Builtin {
        /// Its name.
        scenario: String,
    },
    /// A free campaign patrol from its start.
    Campaign {
        /// The start time.
        start: CampaignTime,
        /// The start's latitude (degrees).
        lat: f64,
        /// The start's longitude (degrees).
        lon: f64,
        /// The boat.
        boat: String,
        /// The streaming radius (m).
        radius_m: f64,
        /// The start heading (degrees).
        heading: f64,
    },
    /// A career patrol (the career is in the save's `career` member).
    Career,
    /// A multiplayer battle (the mission text is not saved).
    Multiplayer,
}

/// A boat chosen on the single-missions page, as saved.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedBoat {
    /// The version's name.
    pub name: String,
    /// `[SUBMARINE<t>]` type and version.
    pub boat: (usize, usize),
    /// The year of the fit.
    pub year: i32,
}

/// The save's `patrol` member: what to rebuild.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SavedHead {
    /// What the scenario is rebuilt from.
    pub source: SavedSource,
    /// The seed the scenario is rebuilt with.
    pub seed: u64,
    /// The mission's title as saved (may be empty).
    #[serde(default)]
    pub title: String,
}

/// The folder of patrol saves for the settings file `config` (`None`: no settings folder).
pub fn saves_dir(config: Option<&Path>) -> Option<PathBuf> {
    let settings = crate::config::path(config)?;
    let dir = settings.parent().filter(|d| !d.as_os_str().is_empty())?;
    Some(dir.join(SAVES_FOLDER))
}

/// The run a save belongs to, for the load and delete questions that take the later saves
/// of the same run along (menu strings 94 and 1778): the scenario it is rebuilt from (the
/// `[patrol]` source and seed, not its title) and a career patrol's career file. Saves
/// of one game, made one after another, share it; `None` for a file that is not a save.
pub fn run_of(path: &Path) -> Option<String> {
    let text = opensh_save::read_text(path).ok()?;
    run_of_text(&text)
}

/// [`run_of`] on the text of a save.
pub fn run_of_text(text: &str) -> Option<String> {
    let doc = SaveDoc::parse(text).ok()?;
    let mut patrol = doc.get(PATROL_SECTION)?.as_object()?.clone();
    patrol.remove("title");
    let mut key = Value::Object(patrol).to_string();
    if let Some(file) = doc
        .get(CAREER_SECTION)
        .and_then(|c| c.get("file"))
        .and_then(Value::as_str)
    {
        key.push_str(&format!(";career={file}"));
    }
    Some(key)
}

/// The file of save `name` in `dir` (the name made safe for a file name).
pub fn save_path(dir: &Path, name: &str) -> PathBuf {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if stem.trim().is_empty() {
        QUICK_SAVE.to_string()
    } else {
        stem
    };
    dir.join(format!("{stem}.{EXTENSION}"))
}

/// Why the game cannot be saved now.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// Something this build cannot save yet.
    NotYet(&'static str),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotYet(what) => write!(f, "cannot save: {what}"),
        }
    }
}

/// The body of a save of the running game (simulation and campaign streaming; no header,
/// no `[patrol]`). Saving is never refused for danger.
/// Runs on the simulation thread, which owns both.
pub fn capture(state: &SimState, patrol: Option<&PatrolStreamer>) -> Result<SaveDoc, Refused> {
    if patrol
        .and_then(PatrolStreamer::career)
        .is_some_and(|r| r.tracker.phase == opensh_campaign::career::PatrolPhase::InBase)
    {
        return Err(Refused::NotYet("the patrol is over"));
    }
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    if let Some(p) = patrol {
        doc.put(CAMPAIGN_SECTION, &p.save_state());
        if let Some(run) = p.career() {
            doc.put(CAREER_SECTION, &run.save_state());
        }
    }
    Ok(doc)
}

/// The run of a career patrol's save (its `career` member).
fn saved_run(doc: &SaveDoc) -> Result<crate::campaign::career::SavedRun, SaveError> {
    doc.read(CAREER_SECTION)
}

/// The career of a career patrol's save run.
fn saved_career(
    run: &crate::campaign::career::SavedRun,
) -> Result<opensh_campaign::career::Career, SaveError> {
    let mut career = SaveDoc::new();
    career.put_value(opensh_campaign::save::CAREER_SECTION, run.career.clone());
    opensh_campaign::save::from_doc(&career)
}

/// Rebuilds a career patrol from its save: the saved career's patrol from its orders,
/// with its outfit, and the career run on it (its career file found by name in the
/// careers folder `careers_dir`).
fn career_scenario(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    careers_dir: Option<&Path>,
    doc: &SaveDoc,
    seed: u64,
) -> Result<(opensh_sim::mission::Scenario, PatrolStreamer)> {
    use opensh_campaign::career::CareerData;
    let saved = saved_run(doc)?;
    let career = saved_career(&saved)?;
    let data = std::sync::Arc::new(CareerData::load(vfs));
    let start = crate::menu::patrol_of(&career, &data)?;
    let outfit = crate::campaign::outfit::Outfit::of(&career);
    let (scenario, mut patrol) = crate::campaign::patrol_scenario_with(
        vfs,
        &start,
        seed,
        rules.world,
        Some((&data, &outfit)),
    )?;
    let file = saved.file.as_str();
    let path = careers_dir
        .filter(|_| !file.is_empty())
        .map(|d| d.join(file));
    let lang = match saved.lang.as_str() {
        "" => "en",
        l => l,
    };
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let run = crate::campaign::career::CareerRun::new(vfs, data, career, path, profile, lang)
        .ok_or_else(|| anyhow!("the saved career has no orders"))?;
    patrol.attach_career(run);
    Ok((scenario, patrol))
}

/// The text of a save: header, `patrol` (source, seed, title), `body`.
pub fn compose(source: &Source, title: &str, body: &SaveDoc, profile: &SaveProfile) -> String {
    let mut doc = body.clone();
    let seed = body
        .get(opensh_sim::save::SIM_SECTION)
        .and_then(|s| s.get("seed"))
        .and_then(Value::as_u64)
        .unwrap_or_default();
    doc.put(
        PATROL_SECTION,
        &SavedHead {
            source: source.saved(),
            seed,
            title: title.to_string(),
        },
    );
    opensh_save::compose(&SCHEMA, profile, &doc)
}

/// A save read from a file.
#[derive(Debug, Clone)]
pub struct PatrolFile {
    /// What to rebuild.
    pub source: Source,
    /// The seed the scenario is rebuilt with.
    pub seed: u64,
    /// The mission's title as saved (may be empty).
    pub title: String,
    /// The document (without the header).
    pub doc: SaveDoc,
}

/// Reads save text made with the running `profile`.
pub fn parse(text: &str, running: &SaveProfile) -> Result<PatrolFile, SaveError> {
    let loaded = opensh_save::load(text, &SCHEMA, running)?;
    let head: SavedHead = loaded.doc.read(PATROL_SECTION)?;
    Ok(PatrolFile {
        source: Source::of_saved(head.source),
        seed: head.seed,
        title: head.title,
        doc: loaded.doc,
    })
}

/// Reads a save file.
pub fn read(path: &Path, running: &SaveProfile) -> Result<PatrolFile> {
    let text = opensh_save::read_text(path)?;
    parse(&text, running).with_context(|| format!("loading {}", path.display()))
}

/// Writes a save atomically.
pub fn write(path: &Path, text: &str) -> Result<()> {
    opensh_save::write_atomic(path, text)?;
    Ok(())
}

/// Rebuilds the save's scenario and restores it: the game starts from this as from a
/// freshly loaded scenario (with the data set's values; a career's file is found in
/// `careers_dir`).
pub fn rebuild(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    careers_dir: Option<&Path>,
    file: &PatrolFile,
) -> Result<Loaded> {
    rebuild_as(vfs, rules, careers_dir, file, false)
}

/// [`rebuild`] for a save that goes on in step with the running game it came from (a
/// multiplayer resync): nothing a loaded game re-makes is re-made
/// (`opensh_sim::save::restore_in_step`).
pub fn rebuild_in_step(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    file: &PatrolFile,
) -> Result<Loaded> {
    rebuild_as(vfs, rules, None, file, true)
}

fn rebuild_as(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    careers_dir: Option<&Path>,
    file: &PatrolFile,
    in_step: bool,
) -> Result<Loaded> {
    let (mut scenario, mut patrol, own_weather) = match &file.source {
        Source::Mission(path, boat) => (
            crate::session::load_scenario_as(vfs, Some(path), "slice", file.seed, boat.as_ref())?,
            None,
            true,
        ),
        Source::Builtin(name) => (
            crate::session::load_scenario(vfs, None, name, file.seed)?,
            None,
            false,
        ),
        Source::Campaign(start) => {
            let (s, p) = crate::campaign::patrol_scenario(vfs, start, file.seed, rules.world)?;
            (s, Some(p), true)
        }
        Source::Career => {
            let (s, p) = career_scenario(vfs, rules, careers_dir, &file.doc, file.seed)?;
            (s, Some(p), true)
        }
        Source::Multiplayer(text) => (
            crate::net_game::battle::scenario_of(vfs, text, file.seed)?,
            None,
            true,
        ),
    };
    let catalog = UnitCatalog::build(vfs);
    let data = RestoreData {
        vfs,
        catalog: &catalog,
        date: scenario.state.asw.date,
    };
    if in_step {
        opensh_sim::save::restore_in_step(&mut scenario.state, &file.doc, Some(&data))?;
    } else {
        opensh_sim::save::restore(&mut scenario.state, &file.doc, Some(&data))?;
    }
    // Loading a mission sets the patrol's copy of manual targeting (the notepad's expert /
    // casual button) back from the realism setting (twoteam/behaviour_spec_two_team.md 3.6 (A)).
    let realism = scenario.state.realism;
    scenario.state.set_realism(realism);
    match (patrol.as_mut(), file.doc.get(CAMPAIGN_SECTION)) {
        (Some(p), Some(_)) => p.load_state(file.doc.read(CAMPAIGN_SECTION)?)?,
        (Some(_), None) => bail!(SaveError::Missing {
            section: "save".into(),
            key: CAMPAIGN_SECTION.into(),
        }),
        _ => {}
    }
    if let Some(run) = patrol.as_mut().and_then(PatrolStreamer::career_mut) {
        run.load_state(saved_run(&file.doc)?);
    }
    // The classes around the restored boat, read ahead for the first update.
    if let Some(p) = &patrol {
        p.read_ahead(&scenario.state);
    }
    if !file.title.is_empty() {
        scenario.title = file.title.clone();
    }
    tracing::info!(
        "patrol save restored: {} at {:.0} s, {} units",
        file.source.describe(),
        scenario.state.tick.seconds(),
        scenario.state.units.len()
    );
    Ok(Loaded {
        scenario,
        own_weather,
        patrol,
    })
}

/// Reads and rebuilds a save file (the loader thread).
pub fn load(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    careers_dir: Option<&Path>,
    path: &Path,
) -> Result<Loaded> {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let file = read(path, &profile)?;
    rebuild(vfs, rules, careers_dir, &file).map_err(|e| anyhow!("{e:#}"))
}

/// The maps' drawings and the plotted course as saved (`map`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedMap {
    drawings: Vec<crate::map::tools::Drawing>,
    /// The plotted course, loaded into the game's (its selection stays).
    course: Value,
}

/// The maps' drawings and the plotted course (`map`).
pub fn save_map(map: &crate::map::MapState) -> Value {
    opensh_save::to_value(&SavedMap {
        drawings: map.drawings.clone(),
        course: opensh_save::to_value(&map.course),
    })
}

/// Reads what [`save_map`] gave into the maps of a game just loaded.
pub fn load_map(map: &mut crate::map::MapState, saved: &Value) -> Result<(), SaveError> {
    let at = |e| SaveError::field(MAP_SECTION, e);
    let s: SavedMap = opensh_save::from_value(saved).map_err(at)?;
    map.drawings = s.drawings;
    opensh_save::load_into(&mut map.course, &s.course).map_err(|e| at(e.at_key("course")))?;
    Ok(())
}

/// The message log, the radio messages page and the captain's log as saved (`log`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedLog {
    lines: Vec<(opensh_sim::Tick, String)>,
    radio: Vec<((u8, u8), String, String)>,
    captains_log: Vec<String>,
}

/// The message log, the radio messages page and the captain's log (`log`).
pub fn save_log(
    log: &opensh_gamesound::events::EventLog,
    radio: &[opensh_ui::hud::LogLine],
    captains_log: &[String],
) -> Value {
    opensh_save::to_value(&SavedLog {
        lines: log.recent(usize::MAX).cloned().collect(),
        radio: radio
            .iter()
            .map(|l| (l.time, l.role.clone(), l.text.clone()))
            .collect(),
        captains_log: captains_log.to_vec(),
    })
}

/// Reads what [`save_log`] gave: the log's lines replace those of the game just loaded
/// (its other state, the reports last seen, starts as at a mission start).
pub fn load_log(
    log: &mut opensh_gamesound::events::EventLog,
    radio: &mut opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    captains_log: &mut opensh_ui::hud::SharedList<String>,
    saved: &Value,
) -> Result<(), SaveError> {
    let s: SavedLog =
        opensh_save::from_value(saved).map_err(|e| SaveError::field(LOG_SECTION, e))?;
    let mut fresh =
        opensh_gamesound::events::EventLog::new(log.messages().clone(), log.rules().clone());
    if let Some(v) = log.visibility() {
        fresh.set_visibility(v);
    }
    for (tick, text) in s.lines {
        fresh.push(tick, text);
    }
    *log = fresh;
    *radio = s
        .radio
        .into_iter()
        .map(|(time, role, text)| opensh_ui::hud::LogLine { time, role, text })
        .collect();
    *captains_log = s.captains_log.into();
    Ok(())
}

/// The attack notepad's figures with its running speed clock and the TDC panel's
/// selection (tube, running depth, speed setting) (`notepad`).
pub fn save_notepad(
    notepad: &opensh_hud::tdc_panel::Notepad,
    fire: &crate::controls::FireControl,
) -> Value {
    opensh_save::json!({
        "notepad": opensh_save::to_value(notepad),
        "fire": opensh_save::to_value(fire),
    })
}

/// Reads what [`save_notepad`] gave (a save without the selection keeps the panel's).
pub fn load_notepad(
    notepad: &mut opensh_hud::tdc_panel::Notepad,
    fire: &mut crate::controls::FireControl,
    saved: &Value,
) -> Result<(), SaveError> {
    let at = |e| SaveError::field(NOTEPAD_SECTION, e);
    let pad = opensh_save::member(saved, NOTEPAD_SECTION, "notepad")?;
    opensh_save::load_into(notepad, pad).map_err(|e| at(e.at_key("notepad")))?;
    if let Some(f) = saved.get("fire") {
        opensh_save::load_into(fire, f).map_err(|e| at(e.at_key("fire")))?;
    }
    Ok(())
}

/// The crew's reaction clocks (`crew`: alarm, shake, damage, the boat's torpedoes still
/// running, the mounts' last shots, the watched contact).
pub fn save_crew(crews: &crate::world::crew::Crews) -> Value {
    opensh_save::to_value(crews.tracker())
}

/// Reads what [`save_crew`] gave.
pub fn load_crew(crews: &mut crate::world::crew::Crews, saved: &Value) -> Result<(), SaveError> {
    opensh_save::load_into(crews.tracker_mut(), saved)
        .map_err(|e| SaveError::field(CREW_SECTION, e))
}

/// The camera as saved: what changes in play (the eyes of the boat's model, the screen's
/// optic size, the held keys and the data's optics are set again on load).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedCamera {
    mode: crate::view::ViewMode,
    yaw: f32,
    pitch: f32,
    distance: f32,
    look: f64,
    look_pitch: f64,
    zoomed: bool,
    scope_aims: [crate::view::Aim; 2],
    focus: Option<opensh_sim::UnitId>,
    gun_zoom: usize,
    flak_index: usize,
    free_eye: glam::DVec3,
    free_yaw: f64,
    free_pitch: f64,
    ship_yaw: f32,
    ship_pitch: f32,
    ship_distance: f32,
    ship_loose: bool,
    ship_focus: Option<opensh_sim::UnitId>,
    ship_zoom: usize,
}

/// The station shown and the camera as saved (`view`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedView {
    /// The station's name (`Station`'s debug name).
    station: String,
    view: SavedCamera,
}

/// The station shown and the camera (`view`; the eyes of the boat's model and the
/// screen's optic size are set again on load).
pub fn save_view(station: opensh_ui::hud::Station, view: &crate::view::View) -> Value {
    let v = view;
    opensh_save::to_value(&SavedView {
        station: format!("{station:?}"),
        view: SavedCamera {
            mode: v.mode,
            yaw: v.yaw,
            pitch: v.pitch,
            distance: v.distance,
            look: v.look,
            look_pitch: v.look_pitch,
            zoomed: v.zoomed,
            scope_aims: v.scope_aims,
            focus: v.focus,
            gun_zoom: v.gun_zoom,
            flak_index: v.flak_index,
            free_eye: v.free_eye,
            free_yaw: v.free_yaw,
            free_pitch: v.free_pitch,
            ship_yaw: v.ship_yaw,
            ship_pitch: v.ship_pitch,
            ship_distance: v.ship_distance,
            ship_loose: v.ship_loose,
            ship_focus: v.ship_focus,
            ship_zoom: v.ship_zoom,
        },
    })
}

/// The station of a [`save_view`] member (`None`: not saved or not known).
pub fn saved_station(saved: &Value) -> Option<opensh_ui::hud::Station> {
    let name = saved.get("station")?.as_str()?;
    opensh_ui::hud::Station::ALL
        .into_iter()
        .find(|st| format!("{st:?}") == name)
}

/// Reads the camera of a [`save_view`] member into `view` (after the station is set).
pub fn load_view(view: &mut crate::view::View, saved: &Value) -> Result<(), SaveError> {
    let s: SavedView =
        opensh_save::from_value(saved).map_err(|e| SaveError::field(VIEW_SECTION, e))?;
    let c = s.view;
    view.mode = c.mode;
    view.yaw = c.yaw;
    view.pitch = c.pitch;
    view.distance = c.distance;
    view.look = c.look;
    view.look_pitch = c.look_pitch;
    view.zoomed = c.zoomed;
    view.scope_aims = c.scope_aims;
    view.focus = c.focus;
    view.gun_zoom = c.gun_zoom;
    view.flak_index = c.flak_index;
    view.free_eye = c.free_eye;
    view.free_yaw = c.free_yaw;
    view.free_pitch = c.free_pitch;
    view.ship_yaw = c.ship_yaw;
    view.ship_pitch = c.ship_pitch;
    view.ship_distance = c.ship_distance;
    view.ship_loose = c.ship_loose;
    view.ship_focus = c.ship_focus;
    view.ship_zoom = c.ship_zoom;
    // The saved ship camera distance stays (not fitted anew to the ship's length).
    view.ship_fit_pending = false;
    Ok(())
}

#[cfg(test)]
mod tests;
