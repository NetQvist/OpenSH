//! Patrol saves of the running game: save and load at any moment of a mission or a
//! campaign patrol, the quick save (`documentation/saves.md`, "Patrol saves";
//! `documentation/game.md`, "Saving and loading").
//!
//! A save is the `[save]` header (kind `patrol`), `[patrol]` (what the game rebuilds the
//! scenario from: the [`Source`] and the seed), the simulation's sections
//! (`opensh_sim::save`), the game's own parts (`[game campaign]`: the campaign traffic in
//! play) and the end marker. Loading rebuilds the scenario from its source with the save's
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

/// What the scenario of a save is rebuilt from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A mission file (single mission, academy course) by virtual path.
    Mission(String),
    /// A built-in scenario (`slice`, `escort`, `air`).
    Builtin(String),
    /// A free campaign patrol (`--campaign`) from its start.
    Campaign(PatrolStart),
}

impl Source {
    /// One line for logs and the save list.
    pub fn describe(&self) -> String {
        match self {
            Source::Mission(p) => p.clone(),
            Source::Builtin(n) => format!("{n} scenario"),
            Source::Campaign(s) => format!("campaign patrol from {}", s.time),
        }
    }

    fn write(&self, s: &mut opensh_save::DocSection) {
        match self {
            Source::Mission(path) => {
                s.set("Source", "mission").set("Mission", path);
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
        }
    }

    fn read(s: &opensh_save::DocSection) -> Result<Source, SaveError> {
        let kind = s.require("Source")?;
        Ok(match kind {
            "mission" => Source::Mission(s.require("Mission")?.to_string()),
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
    if patrol.is_some_and(|p| p.career().is_some()) {
        return Err(Refused::NotYet(
            "career patrols cannot be saved mid-patrol yet",
        ));
    }
    if !anywhere && let Some(b) = opensh_sim::save::save_block(state) {
        return Err(Refused::Danger(b));
    }
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    if let Some(p) = patrol {
        p.save_state(doc.section_mut(CAMPAIGN_SECTION));
    }
    Ok(doc)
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
/// freshly loaded scenario.
pub fn rebuild(vfs: &Vfs, file: &PatrolFile) -> Result<Loaded> {
    let (mut scenario, mut patrol, own_weather) = match &file.source {
        Source::Mission(path) => (
            crate::session::load_scenario(vfs, Some(path), "slice", file.seed)?,
            None,
            true,
        ),
        Source::Builtin(name) => (
            crate::session::load_scenario(vfs, None, name, file.seed)?,
            None,
            false,
        ),
        Source::Campaign(start) => {
            let (s, p) = crate::campaign::patrol_scenario(vfs, start, file.seed)?;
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
pub fn load(vfs: &Vfs, path: &Path) -> Result<Loaded> {
    let profile = crate::campaign::career::save_profile(vfs);
    let file = read(path, &profile)?;
    rebuild(vfs, &file).map_err(|e| anyhow!("{e:#}"))
}

opensh_save::persist_struct!(crate::map_tools::Fix { pos, time });
opensh_save::persist_struct!(crate::map_course::PlottedCourse {
    waypoints,
    next,
    following,
    plotting,
});

/// A map drawing: its kind under `key`, its points under `key.a`, `key.b`, `key.c`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SavedDrawing(crate::map_tools::Drawing);

impl Default for SavedDrawing {
    fn default() -> Self {
        SavedDrawing(crate::map_tools::Drawing::Ruler(
            glam::DVec2::ZERO,
            glam::DVec2::ZERO,
        ))
    }
}

impl opensh_save::Persist for SavedDrawing {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use crate::map_tools::Drawing;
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
        }
    }

    fn load(&mut self, s: &opensh_save::DocSection, key: &str) -> Result<(), SaveError> {
        use crate::map_tools::{Drawing, Fix};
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_round_trip() {
        let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "VIIC", 40.0).unwrap();
        for src in [
            Source::Mission("data/SingleMissions/x.mis".into()),
            Source::Builtin("escort".into()),
            Source::Campaign(start),
        ] {
            let mut s = opensh_save::DocSection::new(PATROL_SECTION);
            src.write(&mut s);
            assert_eq!(Source::read(&s).unwrap(), src);
        }
    }

    #[test]
    fn map_drawings_round_trip() {
        use crate::map_tools::{Drawing, Fix};
        use glam::DVec2;
        let info = crate::session::MissionInfo {
            start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
        };
        let new_map =
            || crate::map::MapState::new(&info, None, crate::messages::Messages::default());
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
