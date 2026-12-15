//! Patrol saves of the running game: save and load at any moment of a mission or a
//! campaign patrol, the quick save (`documentation/saves.md`, "Patrol saves";
//! `documentation/game/saving.md`, "Saving and loading").
//!
//! A save is the `[save]` header (kind `patrol`), `[patrol]` (what the game rebuilds the
//! scenario from: the [`Source`] and the seed), the simulation's sections
//! (`opensh_sim::save`), the game's own parts (`[game campaign]`: the campaign traffic in
//! play; `[game career]` and the `[career ...]` sections: a career patrol's run and its
//! career; `[game map]`, `[game log]`, `[game notepad]`, `[game view]`: the window's) and
//! the end marker. Loading rebuilds the scenario from its source with the save's
//! seed, then restores the simulation and the game parts into it, so the patrol runs on
//! exactly from the saved moment.
//!
//! Files live in the `saves` folder next to the settings file (`<name>.patrol`); the quick
//! save is `quicksave.patrol` there.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use opensh_campaign::CampaignTime;
use opensh_save::{Kind, SaveDoc, SaveError, SaveProfile, Schema};
use opensh_sim::SimState;
use opensh_sim::data::UnitCatalog;
use opensh_sim::save::{RestoreData, SaveBlock};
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
    legacy_format: None,
};

/// File extension of patrol saves.
pub const EXTENSION: &str = "patrol";
/// File stem of the quick save.
pub const QUICK_SAVE: &str = "quicksave";
/// Folder of patrol saves, next to the settings file.
pub const SAVES_FOLDER: &str = "saves";
/// The section of what to rebuild.
pub const PATROL_SECTION: &str = "patrol";
/// The section of the campaign traffic in play.
pub const CAMPAIGN_SECTION: &str = "game campaign";
/// The section of the maps' drawings and the plotted course.
pub const MAP_SECTION: &str = "game map";
/// The section of a career patrol's run (tracker, kills, radio, the career file's name).
pub const CAREER_SECTION: &str = "game career";
/// Prefix of the career's own sections in a career patrol's save (`[career career]`,
/// `[career orders]`, `[career patrol 1]`, ...: the career save's sections, renamed).
pub const CAREER_PREFIX: &str = "career ";
/// The section of the message log, the radio messages page and the captain's log.
pub const LOG_SECTION: &str = "game log";
/// The section of the attack notepad.
pub const NOTEPAD_SECTION: &str = "game notepad";
/// The section of the station and the camera.
pub const VIEW_SECTION: &str = "game view";
/// Section of the crew's reaction clocks.
pub const CREW_SECTION: &str = "game crew";
/// The hits on the hulls, from which their damage marks follow (`crate::hull_marks`).
pub const MARKS_SECTION: &str = "game marks";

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
    /// A career patrol: the career is in the save (`[career ...]`), the patrol starts
    /// from its orders.
    Career,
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

    pub(crate) fn write(&self, s: &mut opensh_save::DocSection) {
        match self {
            Source::Mission(path, boat) => {
                s.set("Source", "mission").set("Mission", path);
                if let Some(b) = boat {
                    s.set("Boat", &b.name)
                        .set("BoatType", b.boat.0)
                        .set("BoatVersion", b.boat.1)
                        .set("BoatYear", b.year);
                }
            }
            Source::Builtin(name) => {
                s.set("Source", "builtin").set("Scenario", name);
            }
            Source::Campaign(start) => {
                s.set("Source", "campaign")
                    .set("Start", opensh_campaign::save::iso(start.time))
                    .set("Lat", start.at.lat)
                    .set("Lon", start.at.lon)
                    .set("Boat", &start.boat)
                    .set("RadiusM", start.radius_m)
                    .set("Heading", start.heading_deg);
            }
            Source::Career => {
                s.set("Source", "career");
            }
        }
    }

    pub(crate) fn read(s: &opensh_save::DocSection) -> Result<Source, SaveError> {
        let kind = s.require("Source")?;
        Ok(match kind {
            // Saves from before the boat choice: the mission's own boat.
            "mission" => Source::Mission(
                s.require("Mission")?.to_string(),
                match s.get("Boat") {
                    Some(name) => Some(BoatChoice {
                        name: name.to_string(),
                        boat: (s.parse("BoatType")?, s.parse("BoatVersion")?),
                        year: s.parse("BoatYear")?,
                    }),
                    None => None,
                },
            ),
            "builtin" => Source::Builtin(s.require("Scenario")?.to_string()),
            "campaign" => {
                let t = s.require("Start")?;
                Source::Campaign(PatrolStart {
                    time: CampaignTime::parse(t).ok_or_else(|| s.bad("Start", t))?,
                    at: opensh_core::coords::GeoPos::new(s.parse("Lon")?, s.parse("Lat")?, 0.0),
                    boat: s.require("Boat")?.to_string(),
                    radius_m: s.parse("RadiusM")?,
                    heading_deg: s.parse("Heading")?,
                })
            }
            "career" => Source::Career,
            other => return Err(s.bad("Source", other)),
        })
    }
}

/// The folder of patrol saves for the settings file `config` (`None`: no settings folder).
pub fn saves_dir(config: Option<&Path>) -> Option<PathBuf> {
    let settings = crate::config::path(config)?;
    let dir = settings.parent().filter(|d| !d.as_os_str().is_empty())?;
    Some(dir.join(SAVES_FOLDER))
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
    /// Danger (`opensh_sim::save::save_block`).
    Danger(SaveBlock),
    /// Something this build cannot save yet.
    NotYet(&'static str),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Danger(b) => write!(f, "cannot save now: {b}"),
            Refused::NotYet(what) => write!(f, "cannot save: {what}"),
        }
    }
}

/// The body of a save of the running game (simulation and campaign streaming; no header,
/// no `[patrol]`), refused in danger unless `anywhere` ([`opensh_sim::save::save_block`]).
/// Runs on the simulation thread, which owns both.
pub fn capture(
    state: &SimState,
    patrol: Option<&PatrolStreamer>,
    anywhere: bool,
) -> Result<SaveDoc, Refused> {
    if patrol
        .and_then(PatrolStreamer::career)
        .is_some_and(|r| r.tracker.phase == opensh_campaign::career::PatrolPhase::InBase)
    {
        return Err(Refused::NotYet("the patrol is over"));
    }
    if !anywhere && let Some(b) = opensh_sim::save::save_block(state) {
        return Err(Refused::Danger(b));
    }
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    if let Some(p) = patrol {
        p.save_state(doc.section_mut(CAMPAIGN_SECTION));
        if let Some(run) = p.career() {
            run.save_state(doc.section_mut(CAREER_SECTION));
            for s in opensh_campaign::save::to_doc(&run.career).sections() {
                let mut s = s.clone();
                s.name = format!("{CAREER_PREFIX}{}", s.name);
                doc.push_section(s);
            }
        }
    }
    Ok(doc)
}

/// The career of a career patrol's save (its `[career ...]` sections).
fn saved_career(doc: &SaveDoc) -> Result<opensh_campaign::career::Career, SaveError> {
    let mut career = SaveDoc::new();
    for s in doc.sections() {
        if let Some(name) = s.name.strip_prefix(CAREER_PREFIX) {
            let mut s = s.clone();
            s.name = name.to_string();
            career.push_section(s);
        }
    }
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
    let career = saved_career(doc)?;
    let run = doc.require(CAREER_SECTION)?;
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
    let file = run.get("File").unwrap_or_default();
    let path = careers_dir
        .filter(|_| !file.is_empty())
        .map(|d| d.join(file));
    let lang = match run.get("Lang").unwrap_or_default() {
        "" => "en",
        l => l,
    };
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let run = crate::campaign::career::CareerRun::new(vfs, data, career, path, profile, lang)
        .ok_or_else(|| anyhow!("the saved career has no orders"))?;
    patrol.attach_career(run);
    Ok((scenario, patrol))
}

/// The text of a save: header, `[patrol]` (source, seed, title, campaign time), `body`.
pub fn compose(source: &Source, title: &str, body: &SaveDoc, profile: &SaveProfile) -> String {
    let mut doc = SaveDoc::new();
    let p = doc.section_mut(PATROL_SECTION);
    source.write(p);
    if let Some(seed) = body
        .section(opensh_sim::save::SIM_SECTION)
        .and_then(|s| s.get("Seed"))
    {
        p.set("Seed", seed);
    }
    p.set("Title", title);
    for s in body.sections() {
        doc.push_section(s.clone());
    }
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
    /// The document (without header and end marker).
    pub doc: SaveDoc,
}

/// Reads save text made with the running `profile`.
pub fn parse(text: &str, running: &SaveProfile) -> Result<PatrolFile, SaveError> {
    let loaded = opensh_save::load(text, &SCHEMA, running)?;
    let p = loaded.doc.require(PATROL_SECTION)?;
    Ok(PatrolFile {
        source: Source::read(p)?,
        seed: p.parse("Seed")?,
        title: p.get("Title").unwrap_or_default().to_string(),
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
    };
    let catalog = UnitCatalog::build(vfs);
    let data = RestoreData {
        vfs,
        catalog: &catalog,
        date: scenario.state.asw.date,
    };
    opensh_sim::save::restore(&mut scenario.state, &file.doc, Some(&data))?;
    match (patrol.as_mut(), file.doc.section(CAMPAIGN_SECTION)) {
        (Some(p), Some(s)) => p.load_state(s)?,
        (Some(_), None) => bail!(SaveError::Missing {
            section: CAMPAIGN_SECTION.into(),
            key: String::new(),
        }),
        _ => {}
    }
    if let Some(run) = patrol.as_mut().and_then(PatrolStreamer::career_mut) {
        run.load_state(file.doc.require(CAREER_SECTION)?)?;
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

/// A map drawing: its kind under `key`, its points under `key.a`, `key.b`, `key.c`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SavedDrawing(crate::map::tools::Drawing);

impl Default for SavedDrawing {
    fn default() -> Self {
        SavedDrawing(crate::map::tools::Drawing::Ruler(
            glam::DVec2::ZERO,
            glam::DVec2::ZERO,
        ))
    }
}

impl opensh_save::Persist for SavedDrawing {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use crate::map::tools::Drawing;
        use opensh_save::persist::join;
        let k = |f: &str| join(key, f);
        match self.0 {
            Drawing::Mark(f) => {
                s.set(key, "mark");
                f.save(s, &k("a"));
            }
            Drawing::Ruler(a, b) => {
                s.set(key, "ruler");
                (a, b).save(s, &k("p"));
            }
            Drawing::Circle(a, b) => {
                s.set(key, "circle");
                (a, b).save(s, &k("p"));
            }
            Drawing::Protractor(a, b, c) => {
                s.set(key, "protractor");
                (a, b, c).save(s, &k("p"));
            }
            Drawing::Speed(a, b) => {
                s.set(key, "speed");
                a.save(s, &k("a"));
                b.save(s, &k("b"));
            }
            Drawing::Bearing { from, to, label } => {
                s.set(key, "bearing");
                (from, to).save(s, &k("p"));
                label.save(s, &k("label"));
            }
        }
    }

    fn load(&mut self, s: &opensh_save::DocSection, key: &str) -> Result<(), SaveError> {
        use crate::map::tools::{Drawing, Fix};
        use glam::DVec2;
        use opensh_save::persist::{join, raw};
        let k = |f: &str| join(key, f);
        let fix = |f: &str| -> Result<Fix, SaveError> {
            let mut x = Fix {
                pos: DVec2::ZERO,
                time: 0.0,
            };
            x.load(s, &k(f))?;
            Ok(x)
        };
        let mut two = (DVec2::ZERO, DVec2::ZERO);
        let mut three = (DVec2::ZERO, DVec2::ZERO, DVec2::ZERO);
        self.0 = match raw(s, key)? {
            "mark" => Drawing::Mark(fix("a")?),
            "ruler" => {
                two.load(s, &k("p"))?;
                Drawing::Ruler(two.0, two.1)
            }
            "circle" => {
                two.load(s, &k("p"))?;
                Drawing::Circle(two.0, two.1)
            }
            "protractor" => {
                three.load(s, &k("p"))?;
                Drawing::Protractor(three.0, three.1, three.2)
            }
            "speed" => Drawing::Speed(fix("a")?, fix("b")?),
            "bearing" => {
                two.load(s, &k("p"))?;
                let mut label = 0u32;
                label.load(s, &k("label"))?;
                Drawing::Bearing {
                    from: two.0,
                    to: two.1,
                    label,
                }
            }
            other => return Err(s.bad(key, other)),
        };
        Ok(())
    }
}

/// Writes the maps' drawings and the plotted course (`[game map]`).
pub fn save_map(map: &crate::map::MapState, s: &mut opensh_save::DocSection) {
    use opensh_save::Persist;
    let drawings: Vec<SavedDrawing> = map.drawings.iter().copied().map(SavedDrawing).collect();
    drawings.save(s, "drawings");
    map.course.save(s, "course");
}

/// Reads what [`save_map`] wrote into the maps of a game just loaded.
pub fn load_map(
    map: &mut crate::map::MapState,
    s: &opensh_save::DocSection,
) -> Result<(), SaveError> {
    use opensh_save::Persist;
    let mut drawings: Vec<SavedDrawing> = Vec::new();
    drawings.load(s, "drawings")?;
    map.drawings = drawings.into_iter().map(|d| d.0).collect();
    map.course.load(s, "course")?;
    Ok(())
}

// `FireControl` and `ViewMode` persist in `opensh_player` (their crate).
opensh_save::persist_struct!(crate::view::Aim {
    look,
    look_pitch,
    zoomed
});
opensh_save::persist_struct!(crate::view::View {
    mode,
    yaw,
    pitch,
    distance,
    look,
    look_pitch,
    zoomed,
    // Each periscope's own aim; older saves had one shared aim (`load_view`).
    scope_aims[if_saved "0.look"],
    gun_zoom,
    flak_index,
    free_eye,
    free_yaw,
    free_pitch,
    ship_yaw,
    ship_pitch,
    ship_distance,
    // Saves before the ship camera's toggle and zoom were saved keep the defaults.
    ship_loose [if_saved],
    ship_zoom [if_saved],
} [skip:
    // Saved by hand (`save_view`): unit ids without a `Default`.
    focus, ship_focus,
    // From the boat's model, the screen and the settings, set again after loading.
    periscope_height, periscope_eye, optic_radius, uzo_eye, bridge_eye, stations,
    outside_fov, stabilize,
    // Held keys and per-frame state.
    free_fwd, free_rise, ship_fit_pending, remote_shot,
    // Only behind the boat-lost results page, never saved.
    ship_surface,
    // The data set's, held by the game.
    optics, cameras,
]);

/// Writes the message log, the radio messages page and the captain's log (`[game log]`).
pub fn save_log(
    log: &opensh_gamesound::events::EventLog,
    radio: &[opensh_ui::hud::LogLine],
    captains_log: &[String],
    s: &mut opensh_save::DocSection,
) {
    use opensh_save::Persist;
    let lines: Vec<(opensh_sim::Tick, String)> = log.recent(usize::MAX).cloned().collect();
    lines.save(s, "lines");
    let radio: Vec<((u8, u8), String, String)> = radio
        .iter()
        .map(|l| (l.time, l.role.clone(), l.text.clone()))
        .collect();
    radio.save(s, "radio");
    captains_log.to_vec().save(s, "captains_log");
}

/// Reads what [`save_log`] wrote: the log's lines replace those of the game just loaded
/// (its other state, the reports last seen, starts as at a mission start).
pub fn load_log(
    log: &mut opensh_gamesound::events::EventLog,
    radio: &mut opensh_ui::hud::SharedList<opensh_ui::hud::LogLine>,
    captains_log: &mut opensh_ui::hud::SharedList<String>,
    s: &opensh_save::DocSection,
) -> Result<(), SaveError> {
    use opensh_save::Persist;
    let mut lines: Vec<(opensh_sim::Tick, String)> = Vec::new();
    lines.load(s, "lines")?;
    let mut fresh =
        opensh_gamesound::events::EventLog::new(log.messages().clone(), log.rules().clone());
    if let Some(v) = log.visibility() {
        fresh.set_visibility(v);
    }
    for (tick, text) in lines {
        fresh.push(tick, text);
    }
    *log = fresh;
    let mut saved: Vec<((u8, u8), String, String)> = Vec::new();
    saved.load(s, "radio")?;
    *radio = saved
        .into_iter()
        .map(|(time, role, text)| opensh_ui::hud::LogLine { time, role, text })
        .collect();
    let mut entries: Vec<String> = Vec::new();
    entries.load(s, "captains_log")?;
    *captains_log = entries.into();
    Ok(())
}

/// Writes the attack notepad's figures with its running speed clock and the TDC panel's
/// selection (tube, running depth, speed setting) (`[game notepad]`).
pub fn save_notepad(
    notepad: &crate::tdc_panel::Notepad,
    fire: &crate::controls::FireControl,
    s: &mut opensh_save::DocSection,
) {
    opensh_save::Persist::save(notepad, s, "notepad");
    opensh_save::Persist::save(fire, s, "fire");
}

/// Reads what [`save_notepad`] wrote (saves from before the selection keep the panel's).
pub fn load_notepad(
    notepad: &mut crate::tdc_panel::Notepad,
    fire: &mut crate::controls::FireControl,
    s: &opensh_save::DocSection,
) -> Result<(), SaveError> {
    opensh_save::Persist::load(notepad, s, "notepad")?;
    if s.get("fire.tube").is_some() {
        opensh_save::Persist::load(fire, s, "fire")?;
    }
    Ok(())
}

/// Writes the crew's reaction clocks (`[game crew]`: alarm, shake, damage, the boat's
/// torpedoes still running, the mounts' last shots, the watched contact).
pub fn save_crew(crews: &crate::world::crew::Crews, s: &mut opensh_save::DocSection) {
    opensh_save::Persist::save(crews.tracker(), s, "cues");
}

/// Reads what [`save_crew`] wrote.
pub fn load_crew(
    crews: &mut crate::world::crew::Crews,
    s: &opensh_save::DocSection,
) -> Result<(), SaveError> {
    opensh_save::Persist::load(crews.tracker_mut(), s, "cues")
}

/// Writes the station shown and the camera (`[game view]`; the eyes of the boat's model
/// and the screen's optic size are set again on load).
pub fn save_view(
    station: opensh_ui::hud::Station,
    view: &crate::view::View,
    s: &mut opensh_save::DocSection,
) {
    use opensh_save::Persist;
    s.set("station", format!("{station:?}"));
    view.save(s, "view");
    view.focus.map(|u| u.0).save(s, "view.focus");
    view.ship_focus.map(|u| u.0).save(s, "view.ship_focus");
}

/// The station of a [`save_view`] section (`None`: not saved or not known).
pub fn saved_station(s: &opensh_save::DocSection) -> Option<opensh_ui::hud::Station> {
    let name = s.get("station")?;
    opensh_ui::hud::Station::ALL
        .into_iter()
        .find(|st| format!("{st:?}") == name)
}

/// Reads the camera of a [`save_view`] section into `view` (after the station is set).
pub fn load_view(
    view: &mut crate::view::View,
    s: &opensh_save::DocSection,
) -> Result<(), SaveError> {
    use opensh_save::Persist;
    view.load(s, "view")?;
    // The saved ship camera distance stays (not fitted anew to the ship's length).
    view.ship_fit_pending = false;
    // A save from before the periscopes kept their own aims: both where the one was.
    if s.get("view.scope_aims.0.look").is_none() {
        view.scope_aims = [view.aim(); 2];
    }
    let mut focus: Option<u32> = None;
    focus.load(s, "view.focus")?;
    view.focus = focus.map(opensh_sim::UnitId);
    // Saves before the ridden ship was saved: the player's boat.
    let mut ship: Option<u32> = None;
    if s.get("view.ship_focus").is_some() {
        ship.load(s, "view.ship_focus")?;
    }
    view.ship_focus = ship.map(opensh_sim::UnitId);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_round_trip() {
        let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "VIIC", 40.0).unwrap();
        for src in [
            Source::Mission("data/SingleMissions/x.mis".into(), None),
            Source::Mission(
                "data/SingleMissions/x.mis".into(),
                Some(BoatChoice {
                    name: "VIIC/41".into(),
                    boat: (1, 2),
                    year: 1943,
                }),
            ),
            Source::Builtin("escort".into()),
            Source::Campaign(start),
            Source::Career,
        ] {
            let mut s = opensh_save::DocSection::new(PATROL_SECTION);
            src.write(&mut s);
            assert_eq!(Source::read(&s).unwrap(), src);
        }
    }

    #[test]
    fn both_periscope_aims_round_trip() {
        use crate::view::{Aim, View, ViewMode};
        let mut view = View::default();
        view.set_mode(ViewMode::Periscope);
        view.turn_optic(1.0, 0.05);
        view.set_mode(ViewMode::ObsPeriscope);
        view.turn_optic(-0.4, 0.0);
        view.zoom_step(1);
        let mut s = opensh_save::DocSection::new(VIEW_SECTION);
        save_view(opensh_ui::hud::Station::ObsPeriscope, &view, &mut s);
        let mut back = View::default();
        load_view(&mut back, &s).unwrap();
        assert_eq!(back.mode, ViewMode::ObsPeriscope);
        assert_eq!(back.aim(), view.aim());
        assert_eq!(back.scope_aims[0], view.scope_aims[0]);
        back.set_mode(ViewMode::Periscope);
        assert_eq!(
            back.aim(),
            view.scope_aim(opensh_sim::sensors::periscope::Scope::Attack)
        );

        // A save from before: one aim for both scopes.
        let mut old = opensh_save::DocSection::new(VIEW_SECTION);
        for (k, v) in s.entries() {
            if !k.starts_with("view.scope_aims") {
                old.set(k, v);
            }
        }
        let mut back = View::default();
        load_view(&mut back, &old).unwrap();
        let shared = Aim {
            look: view.look,
            look_pitch: view.look_pitch,
            zoomed: view.zoomed,
        };
        assert_eq!(back.scope_aims, [shared; 2]);
    }

    #[test]
    fn ship_camera_round_trips() {
        use crate::view::{View, ViewMode};
        let mut view = View::default();
        view.enter_ship();
        view.ship_on(Some(opensh_sim::UnitId(4)));
        view.ship_loose = true;
        view.ship_zoom = 2;
        view.ship_yaw = 1.25;
        assert_eq!(view.mode, ViewMode::Ship);
        let mut s = opensh_save::DocSection::new(VIEW_SECTION);
        save_view(opensh_ui::hud::Station::Bridge, &view, &mut s);
        let mut back = View::default();
        load_view(&mut back, &s).unwrap();
        assert_eq!(back.ship_focus, Some(opensh_sim::UnitId(4)));
        assert!(back.ship_loose);
        assert_eq!(back.ship_zoom, 2);
        assert_eq!(back.ship_yaw, 1.25);

        // A save from before: the defaults.
        let mut old = opensh_save::DocSection::new(VIEW_SECTION);
        for (k, v) in s.entries() {
            if !["view.ship_focus", "view.ship_loose", "view.ship_zoom"].contains(&k) {
                old.set(k, v);
            }
        }
        let mut back = View::default();
        load_view(&mut back, &old).unwrap();
        assert_eq!(back.ship_focus, None);
        assert!(!back.ship_loose);
        assert_eq!(back.ship_zoom, 0);
    }

    #[test]
    fn map_drawings_round_trip() {
        use crate::map::tools::{Drawing, Fix};
        use glam::DVec2;
        let info = crate::session::MissionInfo {
            start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        let new_map = || {
            crate::map::MapState::new(&info, None, opensh_gamesound::messages::Messages::default())
        };
        let mut map = new_map();
        let f = |x: f64, t: f64| Fix {
            pos: DVec2::new(x, -x / 3.0),
            time: t,
        };
        map.drawings = vec![
            Drawing::Mark(f(1.0, 2.5)),
            Drawing::Ruler(DVec2::ONE, DVec2::new(0.1, 0.2)),
            Drawing::Circle(DVec2::ZERO, DVec2::X),
            Drawing::Protractor(DVec2::X, DVec2::Y, DVec2::NEG_ONE),
            Drawing::Speed(f(3.0, 1.0), f(7.0, 9.0)),
            Drawing::Bearing {
                from: DVec2::X,
                to: DVec2::new(5.0, 6.0),
                label: 821,
            },
        ];
        map.course.waypoints = vec![DVec2::new(5.0, 6.0)];
        map.course.following = true;
        let mut s = opensh_save::DocSection::new(MAP_SECTION);
        save_map(&map, &mut s);
        let mut back = new_map();
        load_map(&mut back, &s).unwrap();
        assert_eq!(back.drawings, map.drawings);
        assert_eq!(back.course, map.course);
    }

    #[test]
    fn save_names_become_safe_file_names() {
        let d = Path::new("saves");
        assert_eq!(save_path(d, "My patrol"), d.join("My patrol.patrol"));
        assert_eq!(save_path(d, "a/b:c"), d.join("a_b_c.patrol"));
        assert_eq!(save_path(d, "  "), d.join("quicksave.patrol"));
    }
}
