//! Where a patrol save goes and which saves of an ironman career load
//! (`documentation/game/saving.md`, "Autosaves", "Quick save" and "Ironman careers").
//!
//! - **Autosaves** rotate: up to `slots` per career (a career patrol's saves share its
//!   career file) or per game (the run of [`super::run_of`]), named `Autosave <n>` with the
//!   lowest free number; once a career or game has `slots` of them, the oldest by the time
//!   stored in the save (not the file date) is written over. A save is written to a
//!   temporary file and renamed over the old one ([`super::write`]), so the oldest
//!   autosave stays whole until its replacement is complete.
//! - **The quick save** is the [`super::QUICK_SAVE`] file.
//! - **An ironman career** keeps one save, `Ironman <career>`: every save of it (Save, Save
//!   and exit, the quick-save key, the autosave points, leaving the game) writes that file,
//!   whatever name was asked for. A save of an ironman career loads only while it is the
//!   newest of the career in its folder and the career has not gone on past it (a patrol
//!   or the career ended since, by the career file).

use std::path::{Path, PathBuf};

use opensh_save::{SaveDoc, Value};
use opensh_ui::screens::saves::{SaveMark, list_saves, shown_saves};

use super::{CAREER_SECTION, QUICK_SAVE, SavedHead, Source, save_path};

/// File stem of the rotating autosaves: `Autosave 1`, `Autosave 2`, ...
pub const AUTOSAVE: &str = "Autosave";
/// File stem start of an ironman career's one save: `Ironman <career file stem>`.
pub const IRONMAN: &str = "Ironman";

/// Where a save of the running game goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveTarget {
    /// Under the name the player gave (the pause page's Save, Save and exit).
    Named(String),
    /// The quick save (the `Quick_save` key).
    Quick,
    /// The next of the rotating autosaves, up to `slots` per career or game.
    Auto {
        /// Autosaves kept per career or game.
        slots: usize,
    },
    /// An ironman career's one save only (leaving the game); nothing for another game.
    IronmanOnly,
}

/// Where a save was put.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The file.
    pub path: PathBuf,
    /// The save is an ironman career's one save (the asked-for name was not used).
    pub ironman: bool,
}

/// Whose a save is: the key its autosaves rotate under and, for an ironman career, the
/// name of its one save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOwner {
    /// The career (`career=<file>`) or, without one, the run ([`SaveMark::run`]).
    pub key: String,
    /// The one save's name of an ironman career (`None`: not one).
    pub ironman: Option<String>,
}

impl SaveOwner {
    /// The owner of a save body of the game started from `source` (before
    /// [`super::compose`] adds the `patrol` member): the same key [`owner_key`] gives the
    /// written save.
    pub fn of(source: &Source, body: &SaveDoc) -> SaveOwner {
        let seed = body
            .get(opensh_sim::save::SIM_SECTION)
            .and_then(|s| s.get("seed"))
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let head = SavedHead {
            source: source.saved(),
            seed,
            title: String::new(),
        };
        let career = body.get(CAREER_SECTION);
        let file = career_file(career);
        // The run names the career file as saved, empty or not (as `super::run_of` reads it).
        let raw = career.and_then(|c| c.get("file")).and_then(Value::as_str);
        let run = match opensh_save::to_value(&head) {
            Value::Object(patrol) => run_string(patrol, raw),
            _ => String::new(),
        };
        let ironman = is_ironman(career).then(|| ironman_name(file.as_deref().unwrap_or("")));
        SaveOwner {
            key: rotation_key(&run, file.as_deref()),
            ironman,
        }
    }
}

/// The key autosaves rotate under for a save marked `mark`: its career, else its run.
pub fn owner_key(mark: &SaveMark) -> String {
    rotation_key(&mark.run, mark.career.as_deref())
}

fn rotation_key(run: &str, career: Option<&str>) -> String {
    match career {
        Some(file) => format!("career={file}"),
        None => run.to_string(),
    }
}

/// A save's run: its `patrol` member without the title, and a career patrol's career file
/// ([`super::run_of`]).
pub(super) fn run_string(
    mut patrol: opensh_save::Map<String, Value>,
    career: Option<&str>,
) -> String {
    patrol.remove("title");
    let mut run = Value::Object(patrol).to_string();
    if let Some(file) = career {
        run.push_str(&format!(";career={file}"));
    }
    run
}

/// The career file named by a save's `career` member (`None`: none, or empty).
pub(super) fn career_file(career: Option<&Value>) -> Option<String> {
    career
        .and_then(|c| c.get("file"))
        .and_then(Value::as_str)
        .filter(|f| !f.is_empty())
        .map(str::to_string)
}

/// Whether a save's `career` member is an ironman career's.
pub(super) fn is_ironman(career: Option<&Value>) -> bool {
    career
        .and_then(|c| c.get("career"))
        .and_then(|c| c.get("ironman"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The one save of the ironman career kept in `career_file` (`Ironman <stem>`; `Ironman`
/// without a career file).
pub fn ironman_name(career_file: &str) -> String {
    let stem = Path::new(career_file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if stem.trim().is_empty() {
        IRONMAN.to_string()
    } else {
        format!("{IRONMAN} {stem}")
    }
}

impl SaveTarget {
    /// The file a save of `owner` goes to in `dir` (`None`: nothing is written, an
    /// [`SaveTarget::IronmanOnly`] save of another game). An ironman career's save always
    /// goes to its one save; autosaves rotate among `dir`'s ([`autosave_name`]).
    pub fn place(&self, dir: &Path, owner: &SaveOwner) -> Option<Placement> {
        if let Some(one) = &owner.ironman {
            return Some(Placement {
                path: save_path(dir, one),
                ironman: true,
            });
        }
        let name = match self {
            SaveTarget::Named(n) => n.clone(),
            SaveTarget::Quick => QUICK_SAVE.to_string(),
            SaveTarget::Auto { slots } => autosave_name(&autosave_files(dir), &owner.key, *slots),
            SaveTarget::IronmanOnly => return None,
        };
        Some(Placement {
            path: save_path(dir, &name),
            ironman: false,
        })
    }
}

/// One `Autosave <n>` file of the saves folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutosaveFile {
    /// Its number.
    pub number: u32,
    /// Its career or game ([`owner_key`]; `None`: not a readable save).
    pub key: Option<String>,
    /// When it was written, as stored in it.
    pub saved_at: Option<i64>,
}

/// The number of an autosave's file stem (`Autosave 3` → 3; any case).
pub fn autosave_number(stem: &str) -> Option<u32> {
    let (word, n) = stem.trim().rsplit_once(' ')?;
    if !word.trim().eq_ignore_ascii_case(AUTOSAVE) {
        return None;
    }
    n.parse().ok().filter(|&n| n >= 1)
}

/// The autosaves of `dir` with their careers or games and stored times.
pub fn autosave_files(dir: &Path) -> Vec<AutosaveFile> {
    list_saves(dir)
        .into_iter()
        .filter_map(|s| {
            let number = autosave_number(&s.name)?;
            let mark = super::run_of(&s.path);
            Some(AutosaveFile {
                number,
                key: mark.as_ref().map(owner_key),
                saved_at: mark.and_then(|m| m.saved_at),
            })
        })
        .collect()
}

/// The autosave to write for the career or game `key` among `files`: a new `Autosave <n>`
/// (the lowest number no autosave has) while it has fewer than `slots` (at least one),
/// else its oldest by stored time (a save that does not say counts as the oldest; then the
/// lowest number).
pub fn autosave_name(files: &[AutosaveFile], key: &str, slots: usize) -> String {
    let mine: Vec<&AutosaveFile> = files
        .iter()
        .filter(|f| f.key.as_deref() == Some(key))
        .collect();
    let number = if mine.len() < slots.max(1) {
        (1..)
            .find(|n| !files.iter().any(|f| f.number == *n))
            .unwrap_or(1)
    } else {
        mine.iter()
            .min_by_key(|f| (f.saved_at.unwrap_or(i64::MIN), f.number))
            .map_or(1, |f| f.number)
    };
    format!("{AUTOSAVE} {number}")
}

/// Whether the save at `path` is an ironman career's that may not load: the career has
/// gone on past it ([`SaveMark::stale`]) or a newer save of the career is in its folder
/// (the rule of the save list, `opensh_ui::screens::saves::shown_saves`). Any other save:
/// false.
pub fn ironman_superseded(path: &Path) -> bool {
    let Some(mark) = super::run_of(path) else {
        return false;
    };
    if !mark.ironman {
        return false;
    }
    if mark.stale {
        return true;
    }
    let Some(dir) = path.parent() else {
        return false;
    };
    let shown = shown_saves(list_saves(dir), &super::run_of);
    !shown.iter().any(|s| s.path.file_name() == path.file_name())
}

/// Whether the ironman career a patrol save carries (`saved`, its `career.career` member)
/// has gone on past it by the career file at `career_path`: the file holds more finished
/// patrols, or the career has ended there. False when the file cannot be read.
pub(super) fn career_moved_on(career_path: &Path, saved: &Value) -> bool {
    let Ok(text) = opensh_save::read_text(career_path) else {
        return false;
    };
    let Ok(doc) = SaveDoc::parse(&text) else {
        return false;
    };
    let Some(now) = doc.get(opensh_campaign::save::CAREER_SECTION) else {
        return false;
    };
    let patrols = |c: &Value| {
        c.get("patrols")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };
    let ended = |c: &Value| c.get("ended").is_some_and(|e| !e.is_null());
    patrols(now) > patrols(saved) || (ended(now) && !ended(saved))
}

/// The careers folder beside the saves folder of `save` (both are next to the settings
/// file: `crate::campaign::career::careers_dir`, [`super::saves_dir`]).
pub(super) fn careers_beside(save: &Path) -> Option<PathBuf> {
    let saves = save.parent()?;
    Some(
        saves
            .parent()?
            .join(crate::campaign::career::CAREERS_FOLDER),
    )
}
