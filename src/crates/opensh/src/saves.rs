//! Patrol saves of the running game: save and load at any moment of a mission or a
//! campaign patrol (`documentation/saves.md`, "Patrol saves";
//! `documentation/game/saving.md`, "Saving and loading").
//!
//! A save is one JSON document: the header members (kind `patrol`), `patrol` (what the
//! game rebuilds the scenario from: the [`Source`], the seed and the title), `sim` (the
//! simulation, `opensh_sim::save`) and the game's own parts (`campaign`: the campaign
//! traffic in play; `career`: a career patrol's run with its career; `map`, `log`,
//! `notepad`, `view`, `crew`, `marks`, `speech`: the window's). Loading rebuilds the
//! scenario from its source with the save's seed, then restores the simulation and the game
//! parts into it, so the patrol runs on exactly from the saved moment.
//!
//! Every save carries a check value over its header and members ([`CHECK_MEMBER`]): a file
//! damaged on disk (cut off, a flipped bit) or edited by hand is refused with a reason
//! before anything is rebuilt.
//!
//! The header also carries a fingerprint of each data root's own files
//! (`SaveProfile::prints`). A save whose profile and layer names match but whose
//! fingerprints differ was made before a layer changed under the same folder name: [`load`]
//! rebuilds it, and the simulation's restore compares every unit's data-sized lists
//! (compartments, equipment, burn zones, mounts, tubes and storage slots, ...) with the
//! rebuilt scenario's first (`opensh_sim::save::unit_list_mismatches`). All equal: it
//! loads, with a warning naming the changed layers; any difference: it is refused with a
//! report naming the unit, the list and both lengths.
//!
//! Files live in the `saves` folder next to the settings file (`<name>.patrol`). The later
//! saves a load discards ([`PendingLoad`]) move into its `discarded` folder only once the
//! loaded game runs. Where the autosaves, the quick save and an ironman career's one save
//! go, and which saves of an ironman career load: `slots`.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use opensh_campaign::CampaignTime;
use opensh_save::{Header, Kind, SaveDoc, SaveError, SaveProfile, Schema, Value};
use opensh_sim::SimState;
use opensh_sim::data::UnitCatalog;
use opensh_sim::save::RestoreData;
use opensh_ui::missions::BoatChoice;
use opensh_ui::screens::saves::SaveMark;
use opensh_vfs::Vfs;

use crate::campaign::{PatrolStart, PatrolStreamer, mission_world};
use crate::session::Loaded;

mod slots;

pub use slots::{
    AUTOSAVE, AutosaveFile, IRONMAN, Placement, SaveOwner, SaveTarget, autosave_files,
    autosave_name, autosave_number, ironman_name, ironman_superseded, owner_key,
};

/// The patrol save format this build writes and reads (the base version).
pub const PATROL_FORMAT: u32 = 1;

/// The patrol save's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Patrol,
    oldest: 1,
    current: PATROL_FORMAT,
    steps: &[],
};

/// The member holding the save's check value: 64-bit FNV-1a over the header and every
/// other member ([`check_value`]), as 16 hex digits. A save without it (written before
/// saves had one) loads unchecked.
pub const CHECK_MEMBER: &str = "check";

/// File extension of patrol saves.
pub const EXTENSION: &str = "patrol";
/// File stem of a save given an empty name, and of the quick save (the `Quick_save` key).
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
/// The member of the crew's spoken reports still waiting to be said ([`save_speech`];
/// optional: a save without it starts with none waiting).
pub const SPEECH_SECTION: &str = "speech";
/// The window's members (`Game::save_parts`), restored after the scenario is rebuilt.
pub const WINDOW_SECTIONS: [&str; 7] = [
    MAP_SECTION,
    LOG_SECTION,
    NOTEPAD_SECTION,
    VIEW_SECTION,
    CREW_SECTION,
    MARKS_SECTION,
    SPEECH_SECTION,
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

/// The run a save belongs to and when it was written, for the load and delete questions
/// that take the later saves of the same run along (menu strings 94 and 1778). The run is
/// the scenario the save is rebuilt from (the `[patrol]` source and seed, not its title)
/// and a career patrol's career file: saves of one game, made one after another, share it.
/// The time is the header's `written` (UTC, to the second). A career patrol's save also
/// names its career file and whether the career is an ironman one; an ironman save is
/// stale when the career file in the careers folder beside the saves folder has gone on
/// past it (`slots`). `None` for a file that is not a save.
pub fn run_of(path: &Path) -> Option<SaveMark> {
    let text = opensh_save::read_text(path).ok()?;
    let doc = SaveDoc::parse(&text).ok()?;
    let mut mark = mark_of(&doc)?;
    if mark.ironman
        && let (Some(dir), Some(file), Some(saved)) = (
            slots::careers_beside(path),
            mark.career.as_deref(),
            doc.get(CAREER_SECTION).and_then(|c| c.get("career")),
        )
    {
        mark.stale = slots::career_moved_on(&dir.join(file), saved);
    }
    Some(mark)
}

/// [`run_of`] on the text of a save (no career file is read: never stale).
pub fn run_of_text(text: &str) -> Option<SaveMark> {
    mark_of(&SaveDoc::parse(text).ok()?)
}

fn mark_of(doc: &SaveDoc) -> Option<SaveMark> {
    let patrol = doc.get(PATROL_SECTION)?.as_object()?.clone();
    let career = doc.get(CAREER_SECTION);
    let file = career
        .and_then(|c| c.get("file"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let run = slots::run_string(patrol, file.as_deref());
    let saved_at = doc
        .get("written")
        .and_then(Value::as_str)
        .and_then(written_seconds);
    Some(SaveMark {
        run,
        saved_at,
        career: slots::career_file(career),
        ironman: slots::is_ironman(career),
        stale: false,
    })
}

/// Seconds since 1970-01-01 of a header time `YYYY-MM-DDTHH:MM:SSZ` (`None`: another
/// form, or empty).
pub fn written_seconds(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[19] != b'Z' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = text.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || d < 1 || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let month = u32::try_from(mo).ok()?;
    if d > i64::from(opensh_core::calendar::days_in_month(y, month)) {
        return None;
    }
    let days = opensh_core::calendar::days_from_civil(y, month, u32::try_from(d).ok()?);
    Some(days * 86_400 + h * 3600 + mi * 60 + sec)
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
        rules.world.clone(),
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

/// The text of a save: header, `patrol` (source, seed, title), `body` and the check value.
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
    let header = Header {
        format: SCHEMA.current,
        kind: SCHEMA.kind,
        profile: profile.clone(),
        build: opensh_save::BUILD.to_string(),
        written: opensh_save::utc_now(),
    };
    doc.put_value(CHECK_MEMBER, Value::from(check_value(&header, &doc)));
    opensh_save::compose_with(&header, &doc)
}

/// The check value of a save: 64-bit FNV-1a over the header's members and every member of
/// `doc` but [`CHECK_MEMBER`], walked as values (members in their order, numbers by kind
/// and bits, strings by length and bytes), so the layout of the text does not count and
/// any change to a value does. 16 hex digits.
pub fn check_value(header: &Header, doc: &SaveDoc) -> String {
    let mut h = Fnv::default();
    h.text(header.kind.as_str());
    h.word(u64::from(header.format));
    h.text(&header.profile.id);
    h.word(header.profile.layers.len() as u64);
    for layer in &header.profile.layers {
        h.text(layer);
    }
    // Only when the save has them: a save written before them checks as it did.
    if !header.profile.prints.is_empty() {
        h.bytes(b"p");
        h.word(header.profile.prints.len() as u64);
        for print in &header.profile.prints {
            h.text(print);
        }
    }
    h.text(&header.build);
    h.text(&header.written);
    for (name, value) in doc.sections().filter(|(n, _)| *n != CHECK_MEMBER) {
        h.text(name);
        h.value(value);
    }
    format!("{:016x}", h.0)
}

/// 64-bit FNV-1a, fed with tagged values ([`check_value`]).
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn word(&mut self, w: u64) {
        self.bytes(&w.to_le_bytes());
    }

    fn text(&mut self, s: &str) {
        self.word(s.len() as u64);
        self.bytes(s.as_bytes());
    }

    fn value(&mut self, v: &Value) {
        match v {
            Value::Null => self.bytes(b"n"),
            Value::Bool(b) => self.bytes(if *b { b"t" } else { b"f" }),
            Value::Number(n) => {
                if let Some(u) = n.as_u64() {
                    self.bytes(b"u");
                    self.word(u);
                } else if let Some(i) = n.as_i64() {
                    self.bytes(b"i");
                    self.word(i.cast_unsigned());
                } else {
                    self.bytes(b"d");
                    self.word(n.as_f64().unwrap_or(f64::NAN).to_bits());
                }
            }
            Value::String(s) => {
                self.bytes(b"s");
                self.text(s);
            }
            Value::Array(items) => {
                self.bytes(b"a");
                self.word(items.len() as u64);
                for item in items {
                    self.value(item);
                }
            }
            Value::Object(members) => {
                self.bytes(b"o");
                self.word(members.len() as u64);
                for (k, item) in members {
                    self.text(k);
                    self.value(item);
                }
            }
        }
    }
}

/// Checks a loaded save's check value, when it has one: it must match. A save without
/// one (written before saves had it) and one upgraded from an older format (its value was
/// over the old document) load unchecked.
fn verify(loaded: &mut opensh_save::Loaded) -> Result<(), SaveError> {
    let check = loaded.doc.remove(CHECK_MEMBER);
    let Some(check) = check.filter(|_| loaded.upgraded_from.is_none()) else {
        return Ok(());
    };
    if check.as_str() != Some(check_value(&loaded.header, &loaded.doc).as_str()) {
        return Err(SaveError::Syntax(
            "its contents do not match its check value (damaged or edited)".into(),
        ));
    }
    Ok(())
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

/// Reads save text made with the running `profile`: refused when it is not a patrol save,
/// of a newer format, made with other data, cut off or damaged (its check value).
pub fn parse(text: &str, running: &SaveProfile) -> Result<PatrolFile, SaveError> {
    parse_with_changes(text, running).map(|(file, _)| file)
}

/// [`parse`], with the data roots that changed since the save was made: those whose
/// fingerprint in the save's header differs from the running data's
/// ([`SaveProfile::changed_roots`], named by [`SaveProfile::root_name`]: `the base data`,
/// ``layer `name` ``). Empty when every one matches or the save has none (a save written
/// before saves had them loads as before).
pub fn parse_with_changes(
    text: &str,
    running: &SaveProfile,
) -> Result<(PatrolFile, Vec<String>), SaveError> {
    let mut loaded = opensh_save::load(text, &SCHEMA, running)?;
    verify(&mut loaded)?;
    let changed = loaded
        .header
        .profile
        .changed_roots(running)
        .into_iter()
        .map(|i| running.root_name(i))
        .collect();
    let head: SavedHead = loaded.doc.read(PATROL_SECTION)?;
    let file = PatrolFile {
        source: Source::of_saved(head.source),
        seed: head.seed,
        title: head.title,
        doc: loaded.doc,
    };
    Ok((file, changed))
}

/// Reads a save file.
pub fn read(path: &Path, running: &SaveProfile) -> Result<PatrolFile> {
    read_with_changes(path, running).map(|(file, _)| file)
}

/// Reads a save file with the data roots changed since it was made
/// ([`parse_with_changes`]).
pub fn read_with_changes(path: &Path, running: &SaveProfile) -> Result<(PatrolFile, Vec<String>)> {
    let text = opensh_save::read_text(path)?;
    parse_with_changes(&text, running).with_context(|| format!("loading {}", path.display()))
}

/// `the base data`, ``layer `a` and layer `b` ``: the changed roots for a message.
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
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
        Source::Mission(path, boat) => {
            let mut s = crate::session::load_scenario_as(
                vfs,
                Some(path),
                "slice",
                file.seed,
                boat.as_ref(),
            )?;
            // A save made without the campaign's world goes on without it.
            let p = match file.doc.get(CAMPAIGN_SECTION) {
                Some(_) => mission_world::attach(vfs, &mut s, file.seed, rules.world.clone())?,
                None => None,
            };
            (s, p, true)
        }
        Source::Builtin(name) => (
            crate::session::load_scenario(vfs, None, name, file.seed)?,
            None,
            false,
        ),
        Source::Campaign(start) => {
            let (s, p) =
                crate::campaign::patrol_scenario(vfs, start, file.seed, rules.world.clone())?;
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
    // casual button) back from the realism setting.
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
        "patrol save restored: {} at {:.0} s, {} units, fidelity {}",
        file.source.describe(),
        scenario.state.tick.seconds(),
        scenario.state.units.len(),
        scenario.state.fidelity.describe()
    );
    Ok(Loaded {
        scenario,
        own_weather,
        patrol,
    })
}

/// Reads and rebuilds a save file (the loader thread). A save made before some of the data
/// roots changed (their fingerprints differ, [`read_with_changes`]) is rebuilt all the same:
/// when every unit's data-sized lists still fit the changed data it loads (adapted) with a
/// warning naming the changed roots; otherwise the restore refuses it, before the running
/// game changes, with the report of `opensh_sim::save::unit_list_mismatches` prefixed by
/// the changed roots.
pub fn load(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    careers_dir: Option<&Path>,
    path: &Path,
) -> Result<Loaded> {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let (file, changed) = read_with_changes(path, &profile)?;
    if changed.is_empty() {
        return rebuild(vfs, rules, careers_dir, &file).map_err(|e| anyhow!("{e:#}"));
    }
    let changed = and_list(&changed);
    match rebuild(vfs, rules, careers_dir, &file) {
        Ok(loaded) => {
            tracing::warn!(
                "{}: {changed} changed since this save was made; its units still fit the \
                 data, so it loads adapted to the changed data",
                path.display()
            );
            Ok(loaded)
        }
        Err(e) => Err(anyhow!("{changed} changed since this save was made: {e:#}")),
    }
}

/// The folder, inside the saves folder, that the later saves a load discards move to.
pub const DISCARDED_FOLDER: &str = "discarded";
/// Most saves kept in the discarded folder: past it the oldest written go (*ours*).
pub const DISCARDED_KEPT: usize = 32;
/// File stem of the emergency save the crash report writes (`crate::crash`).
pub const EMERGENCY_SAVE: &str = "emergency";
/// Longest wait for the simulation's capture in an emergency save (*ours*).
pub const EMERGENCY_WAIT: Duration = Duration::from_secs(3);

/// A patrol save being loaded with the later saves of its run it discards (the load
/// question's yes, `opensh_ui::screens::saves`): nothing is removed until the loaded game
/// runs, and a refused load keeps every save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLoad {
    /// The save loaded.
    pub path: PathBuf,
    /// The later saves to discard once the game runs.
    pub discard: Vec<PathBuf>,
}

impl PendingLoad {
    /// The loaded game runs: the later saves move into the [`DISCARDED_FOLDER`] next to
    /// them ([`discard_saves`]). Returns where they went.
    pub fn succeeded(self) -> Vec<PathBuf> {
        let moved = discard_saves(&self.discard);
        if !moved.is_empty() {
            tracing::info!(
                "{} later saves of {} moved to the discarded saves",
                moved.len(),
                self.path.display()
            );
        }
        moved
    }

    /// The load was refused for `reason`: every save stays where it is.
    pub fn refused(self, reason: &str) {
        tracing::warn!(
            "loading {} refused, {} later saves kept: {reason}",
            self.path.display(),
            self.discard.len()
        );
    }
}

/// Moves `paths` into the [`DISCARDED_FOLDER`] of their folder (a free name there; a file
/// that cannot be moved stays, with a warning), then keeps the newest [`DISCARDED_KEPT`]
/// there. Returns the files' new places.
pub fn discard_saves(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut moved = Vec::new();
    let mut folders: Vec<PathBuf> = Vec::new();
    for path in paths {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        let bin = dir.join(DISCARDED_FOLDER);
        let target = std::fs::create_dir_all(&bin).map(|()| free_path(&bin, Path::new(name)));
        match target.and_then(|t| std::fs::rename(path, &t).map(|()| t)) {
            Ok(t) => {
                moved.push(t);
                if !folders.contains(&bin) {
                    folders.push(bin);
                }
            }
            Err(e) => tracing::warn!("discarding {}: {e}", path.display()),
        }
    }
    for bin in &folders {
        prune(bin, DISCARDED_KEPT);
    }
    moved
}

/// `name` in `dir`, or `<stem> (n).<ext>` when taken.
fn free_path(dir: &Path, name: &Path) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Removes the oldest (by file date) files of `dir` past the newest `keep`.
fn prune(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (_, old) in files.into_iter().skip(keep) {
        if let Err(e) = std::fs::remove_file(&old) {
            tracing::warn!("removing the discarded save {}: {e}", old.display());
        }
    }
}

/// An emergency save of the running game (the crash report, `crate::crash`): the
/// simulation thread's capture through `control` (the save path of the pause menu's Save,
/// without the window's parts, which the failing main thread may hold half changed),
/// composed and written as [`EMERGENCY_SAVE`] in `dir`. Refused when the thread does not
/// answer within `wait` (stopped, or the one that failed) or the game cannot be saved.
pub fn emergency_save(
    control: &mpsc::Sender<crate::sim_thread::SimControl>,
    source: &Source,
    profile: &SaveProfile,
    dir: &Path,
    wait: Duration,
) -> Result<PathBuf, String> {
    let (reply, answer) = mpsc::channel();
    control
        .send(crate::sim_thread::SimControl::Capture { reply })
        .map_err(|_| "the simulation thread has stopped".to_string())?;
    let captured = answer
        .recv_timeout(wait)
        .map_err(|_| "the simulation thread did not answer".to_string())?
        .map_err(|e| e.to_string())?;
    let body = captured.release();
    let text = compose(source, "", &body, profile);
    let path = save_path(dir, EMERGENCY_SAVE);
    write(&path, &text).map_err(|e| format!("{e:#}"))?;
    Ok(path)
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

/// The crew's waiting reports as saved (`speech`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedSpeech {
    /// The game clock (seconds) the reports' ages count on.
    game: f64,
    /// Every waiting report in the order queued.
    waiting: Vec<SavedReport>,
}

/// One waiting report as saved.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SavedReport {
    speaker: u32,
    priority: u8,
    /// Game seconds it may wait.
    timeout: f32,
    /// Heard from another compartment.
    #[serde(default)]
    intercom: bool,
    /// Its voice lines (the first is the key reports merge on).
    files: Vec<String>,
    /// Game time it was queued.
    queued: f64,
}

/// The crew's spoken reports still waiting (`speech`, from
/// `opensh_gamesound::audio::GameAudio::speech_snapshot`): each with its speaker, voice
/// lines, priority, timeout, channel and the game time it was queued, and the game clock.
pub fn save_speech(snapshot: &opensh_audio::speaker::SpeechSnapshot) -> Value {
    use opensh_audio::speaker::Channel;
    let waiting = snapshot
        .waiting
        .iter()
        .map(|w| SavedReport {
            speaker: w.request.speaker,
            priority: w.request.priority,
            timeout: w.request.timeout,
            intercom: w.request.channel == Channel::Intercom,
            files: w.request.files.clone(),
            queued: w.queued,
        })
        .collect();
    opensh_save::to_value(&SavedSpeech {
        game: snapshot.game,
        waiting,
    })
}

/// Reads what [`save_speech`] gave (for
/// `opensh_gamesound::audio::GameAudio::restore_speech`).
pub fn load_speech(saved: &Value) -> Result<opensh_audio::speaker::SpeechSnapshot, SaveError> {
    use opensh_audio::speaker::{Channel, SpeechRequest, SpeechSnapshot, WaitingReport};
    let s: SavedSpeech =
        opensh_save::from_value(saved).map_err(|e| SaveError::field(SPEECH_SECTION, e))?;
    let waiting = s
        .waiting
        .into_iter()
        .map(|r| WaitingReport {
            request: SpeechRequest {
                speaker: r.speaker,
                priority: r.priority,
                timeout: r.timeout,
                channel: if r.intercom {
                    Channel::Intercom
                } else {
                    Channel::Direct
                },
                files: r.files,
            },
            queued: r.queued,
        })
        .collect();
    Ok(SpeechSnapshot {
        game: s.game,
        waiting,
    })
}

/// The message log, the radio messages page and the captain's log as saved (`log`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SavedLog {
    lines: Vec<(opensh_sim::Tick, String)>,
    radio: Vec<SavedRadioLine>,
    captains_log: Vec<String>,
}

/// A radio messages page line as saved: time, sender, text and whether the player sent it
/// (the lower list); a save written before the lists were split has the first three only
/// and loads with every line received (*ours*).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum SavedRadioLine {
    Line((u8, u8), String, String, bool),
    Received((u8, u8), String, String),
}

impl SavedRadioLine {
    fn of(l: &opensh_ui::hud::LogLine) -> Self {
        use opensh_ui::hud::model::RadioCategory;
        SavedRadioLine::Line(
            l.time,
            l.role.clone(),
            l.text.clone(),
            l.category == RadioCategory::Sent,
        )
    }

    fn line(self) -> opensh_ui::hud::LogLine {
        use opensh_ui::hud::model::RadioCategory;
        let (time, role, text, sent) = match self {
            SavedRadioLine::Line(time, role, text, sent) => (time, role, text, sent),
            SavedRadioLine::Received(time, role, text) => (time, role, text, false),
        };
        opensh_ui::hud::LogLine {
            time,
            role,
            text,
            category: if sent {
                RadioCategory::Sent
            } else {
                RadioCategory::Received
            },
        }
    }
}

/// The message log, the radio messages page and the captain's log (`log`).
pub fn save_log(
    log: &opensh_gamesound::events::EventLog,
    radio: &[opensh_ui::hud::LogLine],
    captains_log: &[String],
) -> Value {
    opensh_save::to_value(&SavedLog {
        lines: log.recent(usize::MAX).cloned().collect(),
        radio: radio.iter().map(SavedRadioLine::of).collect(),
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
    *radio = s.radio.into_iter().map(SavedRadioLine::line).collect();
    *captains_log = s.captains_log.into();
    Ok(())
}

/// The attack notepad's figures with its running speed clock (`notepad`). The torpedo
/// settings are the TDC's, saved with the simulation (`FireControl::of_player`).
pub fn save_notepad(notepad: &opensh_hud::tdc_panel::Notepad) -> Value {
    opensh_save::json!({ "notepad": opensh_save::to_value(notepad) })
}

/// Reads what [`save_notepad`] gave.
pub fn load_notepad(
    notepad: &mut opensh_hud::tdc_panel::Notepad,
    saved: &Value,
) -> Result<(), SaveError> {
    let at = |e| SaveError::field(NOTEPAD_SECTION, e);
    let pad = opensh_save::member(saved, NOTEPAD_SECTION, "notepad")?;
    opensh_save::load_into(notepad, pad).map_err(|e| at(e.at_key("notepad")))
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
