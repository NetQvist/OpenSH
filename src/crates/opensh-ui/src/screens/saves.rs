//! Saving and loading a patrol on the game's pages (`documentation/saves.md`): the in-game pause menu
//! (`Page SaveInGame`: Options, Save, Continue, Exit Patrol, Save and exit; Save opens the
//! page's name box with the list of saves and OK; OpenSH adds "Save Replay" under the
//! column, whose name box lists the replays, [`super::replays`]) and the list of saved
//! patrols (`Page LoadInMission`, from SAVED MISSIONS: Load Save, Delete Save).
//!
//! Exit Patrol asks whether to abandon the mission (102) under a warning: abandoning (545),
//! or surrendering the boat (566) while an enemy has the boat detected
//! (`FrontEndData::detected`); Yes ends the mission on the debriefing under the matching
//! headline (`debrief::Leaving`, `documentation/game/patrols.md`, "Leaving a mission").
//!
//! The game does the saving and loading ([`Action::SaveGame`], [`Action::LoadGame`]); the
//! saves are the `*.patrol` files of [`super::FrontEndData::saves_dir`]. Loading never
//! removes a save here: the load question's later saves travel with the load, and the game
//! discards them only once the loaded game runs (a refused load keeps every save).
//!
//! An ironman career's saves that may no longer load are not listed ([`shown_saves`]):
//! one whose career has gone on past it, or that has a newer save of the career in the
//! folder (`documentation/game/saving.md`, "Ironman careers").

use std::path::{Path, PathBuf};

use opensh_formats::menu::ItemKind;

use super::debrief::{self, Debrief, Leaving};
use super::frontend::{GameOptions, MainMenu, strings as front, text_of};
use super::{Action, Dialog, Nav, Screen, ScreenCtx, replays};
use crate::state::UiEvent;

/// Menu strings of the pages (stock string table; the mods keep them).
pub mod strings {
    /// Load (pause page).
    pub const LOAD: u32 = 1922;
    /// Save.
    pub const SAVE: u32 = 1923;
    /// Continue.
    pub const CONTINUE: u32 = 1924;
    /// Exit Patrol.
    pub const EXIT: u32 = 1925;
    /// Save and exit.
    pub const SAVE_AND_EXIT: u32 = 1926;
    /// Options.
    pub const OPTIONS: u32 = 1928;
    /// Delete Save.
    pub const DELETE: u32 = 1715;
    /// Load Save.
    pub const LOAD_SAVE: u32 = 1716;
    /// Overwrite game save?
    pub const OVERWRITE: u32 = 1958;
    /// Delete game save?
    pub const DELETE_QUESTION: u32 = 1959;
    /// Loading this game save will delete all saves related with it, after this entry.
    /// Are you sure?
    pub const LOAD_DELETES_LATER: u32 = 94;
    /// Deleting this game save will delete all saves related with it, after this entry.
    /// Are you sure?
    pub const DELETE_DELETES_LATER: u32 = 1778;
    /// Nothing to load.
    pub const NOTHING: u32 = 157;
}

/// File extension of patrol saves (as the game writes them).
pub const EXTENSION: &str = "patrol";

/// One save in the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedPatrol {
    /// The file.
    pub path: PathBuf,
    /// Its name (the file stem).
    pub name: String,
}

/// The saves of `dir`, newest first.
pub fn list_saves(dir: &Path) -> Vec<SavedPatrol> {
    list_files(dir, EXTENSION)
}

/// The files of `dir` with extension `extension` (any case), newest first.
pub fn list_files(dir: &Path, extension: &str) -> Vec<SavedPatrol> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, SavedPatrol)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(extension))
        })
        .filter_map(|p| {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            let name = p.file_stem()?.to_string_lossy().into_owned();
            Some((t, SavedPatrol { path: p, name }))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    found.into_iter().map(|(_, s)| s).collect()
}

/// What the host reads from a save for the load and delete questions and the list
/// ([`super::FrontEndData::save_run`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveMark {
    /// The run the save belongs to: saves of one run share it.
    pub run: String,
    /// When the save was written, seconds since 1970-01-01 UTC, as the save itself says
    /// (`None`: it does not say; the file date stands in).
    pub saved_at: Option<i64>,
    /// The career file a career patrol's save belongs to (`None`: no career).
    pub career: Option<String>,
    /// The save belongs to an ironman career: only its newest save of the career loads.
    pub ironman: bool,
    /// An ironman save the career has gone on past (a patrol ended since, or the career
    /// did): it never loads.
    pub stale: bool,
}

/// When a save was made: the time stored in it and the file date, compared as
/// [`SaveTime::after`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SaveTime {
    stored: Option<i64>,
    file: Option<std::time::SystemTime>,
}

impl SaveTime {
    fn of(path: &Path, mark: &SaveMark) -> SaveTime {
        SaveTime {
            stored: mark.saved_at,
            file: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
        }
    }

    /// Made after `other`: by the stored times when both saves have one and they differ
    /// (a copied or restored file keeps its order), else by the file dates.
    fn after(&self, other: &SaveTime) -> bool {
        match (self.stored, other.stored) {
            (Some(a), Some(b)) if a != b => a > b,
            _ => matches!((self.file, other.file), (Some(a), Some(b)) if a > b),
        }
    }
}

/// The saves related with `saves[selected]` and made after it: those of the same run (the
/// host reads a save's run and stored time, [`super::FrontEndData::save_run`]) written
/// later ([`SaveTime::after`]), in list order. A save the host cannot read has no related
/// saves.
pub fn later_in_run(
    saves: &[SavedPatrol],
    selected: usize,
    mark_of: &dyn Fn(&Path) -> Option<SaveMark>,
) -> Vec<PathBuf> {
    let Some(chosen) = saves.get(selected) else {
        return Vec::new();
    };
    let Some(mark) = mark_of(&chosen.path) else {
        return Vec::new();
    };
    let at = SaveTime::of(&chosen.path, &mark);
    saves
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != selected)
        .filter(|(_, s)| {
            mark_of(&s.path)
                .is_some_and(|m| m.run == mark.run && SaveTime::of(&s.path, &m).after(&at))
        })
        .map(|(_, s)| s.path.clone())
        .collect()
}

/// The saves the list shows: every save but the older ones of an ironman career (one the
/// career has gone on past, [`SaveMark::stale`], or one another save of the same ironman
/// career was made after, [`SaveTime::after`]); they would not load. List order is kept.
pub fn shown_saves(
    saves: Vec<SavedPatrol>,
    mark_of: &dyn Fn(&Path) -> Option<SaveMark>,
) -> Vec<SavedPatrol> {
    let marks: Vec<Option<SaveMark>> = saves.iter().map(|s| mark_of(&s.path)).collect();
    let times: Vec<Option<SaveTime>> = saves
        .iter()
        .zip(&marks)
        .map(|(s, m)| m.as_ref().map(|m| SaveTime::of(&s.path, m)))
        .collect();
    let older = |i: usize| {
        let (Some(m), Some(at)) = (&marks[i], &times[i]) else {
            return false;
        };
        if !m.ironman {
            return false;
        }
        m.stale
            || marks.iter().zip(&times).enumerate().any(|(j, (o, t))| {
                j != i
                    && o.as_ref()
                        .is_some_and(|o| o.ironman && o.career.is_some() && o.career == m.career)
                    && t.as_ref().is_some_and(|t| t.after(at))
            })
    };
    let hidden: Vec<bool> = (0..saves.len()).map(older).collect();
    saves
        .into_iter()
        .zip(hidden)
        .filter(|(_, h)| !h)
        .map(|(s, _)| s)
        .collect()
}

/// Removes the files of `paths` (a failure is logged).
fn remove_all<'a>(paths: impl IntoIterator<Item = &'a Path>) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(p) {
            tracing::warn!("deleting {}: {e}", p.display());
        }
    }
}

/// A free name `Patrol <n>` (the name box takes ten characters).
fn new_name(saves: &[SavedPatrol]) -> String {
    free_name("Patrol", saves)
}

/// A free name `<word> <n>` among `taken`.
fn free_name(word: &str, taken: &[SavedPatrol]) -> String {
    (1..)
        .map(|n| format!("{word} {n}"))
        .find(|n| !taken.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
        .unwrap_or_default()
}

/// The pause menu over the running game (`Page SaveInGame`).
#[derive(Debug, Default)]
pub struct PauseMenu {
    saves: Vec<SavedPatrol>,
    /// The name box is open (Save).
    naming: bool,
    /// Save and exit asked for the name.
    exit_after: bool,
    /// Save Replay asked for the name: the box lists the replays.
    replay: bool,
}

impl PauseMenu {
    fn name_box(&mut self, cx: &mut ScreenCtx<'_>, open: bool) {
        self.naming = open;
        let group = cx.item_named("Edit grp");
        cx.show(group, open);
        if !open {
            return;
        }
        self.saves = if self.replay {
            cx.data.replays_dir.as_deref().map(replays::list_replays)
        } else {
            cx.data.saves_dir.as_deref().map(list_saves)
        }
        .unwrap_or_default();
        let rows = self.saves.iter().map(|s| s.name.clone()).collect();
        if let Some(list) = cx.item_named("NameList") {
            cx.state.set_rows(list, rows);
            cx.state.select_row(list, None, 1);
        }
        let edit = cx.item_named("NameEdit");
        let name = if self.replay {
            free_name("Replay", &self.saves)
        } else {
            new_name(&self.saves)
        };
        cx.set_text(edit, name);
        if let Some(e) = edit {
            cx.state.focus = Some(e);
        }
    }

    fn typed_name(&self, cx: &ScreenCtx<'_>) -> String {
        cx.item_named("NameEdit")
            .and_then(|e| cx.state.text(e))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    fn save(&mut self, cx: &mut ScreenCtx<'_>, name: String) -> Nav {
        if self.replay {
            cx.emit(Action::SaveReplay { name });
            self.name_box(cx, false);
            return Nav::Stay;
        }
        cx.emit(Action::SaveGame {
            name,
            exit: self.exit_after,
        });
        self.name_box(cx, false);
        if self.exit_after {
            cx.data.game_running = false;
            Nav::Replace(Box::new(MainMenu))
        } else {
            Nav::Stay
        }
    }

    /// OK in the name box: asks before overwriting a save of that name.
    fn confirm(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let name = self.typed_name(cx);
        if name.is_empty() {
            return Nav::Stay;
        }
        if self
            .saves
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&name))
        {
            return Nav::Ask(Dialog {
                tag: "overwrite",
                title: String::new(),
                text: cx.string(if self.replay {
                    replays::strings::OVERWRITE
                } else {
                    strings::OVERWRITE
                }),
                buttons: vec![cx.string(front::YES), cx.string(front::NO)],
            });
        }
        self.save(cx, name)
    }
}

impl Screen for PauseMenu {
    fn name(&self) -> &'static str {
        "pause menu"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page SaveInGame"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        replays::add_save_button(cx, (strings::CONTINUE, strings::EXIT));
        self.name_box(cx, false);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if cx.is_named(item, "NameList") => {
                if let Some(s) = self.saves.get(row) {
                    let edit = cx.item_named("NameEdit");
                    cx.set_text(edit, s.name.clone());
                }
                Nav::Stay
            }
            UiEvent::TextSubmitted(id) if cx.is_named(id, "NameEdit") => self.confirm(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(front::OK) if self.naming => self.confirm(cx),
                Some(strings::SAVE) => {
                    (self.exit_after, self.replay) = (false, false);
                    self.name_box(cx, true);
                    Nav::Stay
                }
                Some(strings::SAVE_AND_EXIT) => {
                    (self.exit_after, self.replay) = (true, false);
                    self.name_box(cx, true);
                    Nav::Stay
                }
                // Recording is off (or the game cannot be recorded): say so (own line).
                Some(replays::strings::SAVE_REPLAY) if !cx.data.replay_recorded => {
                    Nav::Ask(Dialog {
                        tag: "no replay",
                        title: String::new(),
                        text: cx.string(super::own::REPLAYS_OFF),
                        buttons: vec![cx.string(front::OK)],
                    })
                }
                Some(replays::strings::SAVE_REPLAY) => {
                    (self.exit_after, self.replay) = (false, true);
                    self.name_box(cx, true);
                    Nav::Stay
                }
                Some(strings::CONTINUE) => {
                    cx.emit(Action::ResumeGame);
                    Nav::Stay
                }
                // Leaving at sea asks first, the warning in front: abandoning the mission,
                // or surrendering the boat while the enemy has it detected.
                Some(strings::EXIT) => {
                    let leaving = Leaving::of(cx.data.detected);
                    Nav::Ask(Dialog {
                        tag: "leave",
                        title: cx.string(leaving.warning()),
                        text: cx.string(debrief::strings::ABANDON_QUESTION),
                        buttons: vec![cx.string(front::YES), cx.string(front::NO)],
                    })
                }
                Some(strings::OPTIONS) => Nav::Push(Box::new(GameOptions)),
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "overwrite" && button == 0 {
            let name = self.typed_name(cx);
            return self.save(cx, name);
        }
        // The mission ends on the debriefing; its Exit ends the game.
        if tag == "leave" && button == 0 {
            let leaving = Leaving::of(cx.data.detected);
            let summary = cx.data.mission_summary.take();
            let career = cx.data.career_patrol;
            return Nav::Replace(Box::new(Debrief::left(summary, leaving, career)));
        }
        Nav::Stay
    }

    /// Escape: the name box closes, else back to the game.
    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if self.naming {
            self.name_box(cx, false);
        } else {
            cx.emit(Action::ResumeGame);
        }
        Nav::Stay
    }
}

/// The saved patrols (`Page LoadInMission`, SAVED MISSIONS).
#[derive(Debug, Default)]
pub struct LoadSaves {
    saves: Vec<SavedPatrol>,
    selected: usize,
    /// The later saves of the selected one's run, found when a question is asked.
    later: Vec<PathBuf>,
}

impl LoadSaves {
    /// The later saves of the selected one's run (none without a host that names runs).
    fn find_later(&self, cx: &ScreenCtx<'_>) -> Vec<PathBuf> {
        match cx.data.save_run {
            Some(run_of) => later_in_run(&self.saves, self.selected, &run_of),
            None => Vec::new(),
        }
    }

    /// Loads the selected save (Load Save, or a save row activated); the later saves of
    /// its run ask first.
    fn load(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let Some(s) = self.saves.get(self.selected) else {
            return Nav::Stay;
        };
        self.later = self.find_later(cx);
        if self.later.is_empty() {
            cx.emit(Action::LoadGame {
                path: s.path.clone(),
                discard: Vec::new(),
            });
            return Nav::Stay;
        }
        Nav::Ask(Dialog {
            tag: "load",
            title: String::new(),
            text: cx.string(strings::LOAD_DELETES_LATER),
            buttons: vec![cx.string(front::YES), cx.string(front::NO)],
        })
    }

    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        let saves = cx
            .data
            .saves_dir
            .as_deref()
            .map(list_saves)
            .unwrap_or_default();
        // An ironman career's older saves are not offered (they would not load).
        self.saves = match cx.data.save_run {
            Some(run_of) => shown_saves(saves, &run_of),
            None => saves,
        };
        self.selected = self.selected.min(self.saves.len().saturating_sub(1));
        let rows = if self.saves.is_empty() {
            vec![cx.string(strings::NOTHING)]
        } else {
            self.saves.iter().map(|s| s.name.clone()).collect()
        };
        let list = cx.pages.iter().find_map(|&p| {
            cx.ui.tree.subtree(p).into_iter().find_map(|n| {
                let item = &cx.ui.tree.layout.items[n];
                (item.kind == ItemKind::ListBox).then_some(item.id)
            })
        });
        if let Some(list) = list {
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (!self.saves.is_empty()).then_some(self.selected), 1);
        }
    }
}

impl Screen for LoadSaves {
    fn name(&self) -> &'static str {
        "saved missions"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page LoadInMission"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { row, .. } => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                Nav::Stay
            }
            // A double click on a save (or Enter on the list) loads it.
            UiEvent::Activated { row, .. } => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                self.load(cx)
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::LOAD_SAVE) => self.load(cx),
                Some(strings::DELETE) if !self.saves.is_empty() => {
                    self.later = self.find_later(cx);
                    let text = if self.later.is_empty() {
                        strings::DELETE_QUESTION
                    } else {
                        strings::DELETE_DELETES_LATER
                    };
                    Nav::Ask(Dialog {
                        tag: "delete",
                        title: String::new(),
                        text: cx.string(text),
                        buttons: vec![cx.string(front::YES), cx.string(front::NO)],
                    })
                }
                _ if cx.is_named(id, "BackB") => Nav::Pop,
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        let later = std::mem::take(&mut self.later);
        let Some(s) = self.saves.get(self.selected).cloned() else {
            return Nav::Stay;
        };
        if button != 0 {
            return Nav::Stay;
        }
        match tag {
            "delete" => {
                remove_all(later.iter().map(PathBuf::as_path).chain([s.path.as_path()]));
                self.list(cx);
            }
            // The save loads; the game discards the later saves of the run once the
            // loaded game runs (a refused load keeps them).
            "load" => cx.emit(Action::LoadGame {
                path: s.path,
                discard: later,
            }),
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_saves_of_the_same_run_follow_the_selected_one() {
        let s = |n: &str| SavedPatrol {
            path: PathBuf::from(n),
            name: n.into(),
        };
        // Listed d, c, b, a; written a, b, c, d (the stored times). Runs: a, b and d are
        // one run, c another.
        let saves = [s("d"), s("c"), s("b"), s("a")];
        let mark_of = |p: &Path| {
            let name = p.to_str()?;
            Some(SaveMark {
                run: if name == "c" { "other" } else { "one" }.to_string(),
                saved_at: Some(match name {
                    "a" => 10,
                    "b" => 20,
                    "c" => 30,
                    _ => 40,
                }),
                ..Default::default()
            })
        };
        assert_eq!(
            later_in_run(&saves, 3, &mark_of),
            vec![PathBuf::from("d"), PathBuf::from("b")]
        );
        assert_eq!(later_in_run(&saves, 2, &mark_of), vec![PathBuf::from("d")]);
        assert!(later_in_run(&saves, 0, &mark_of).is_empty(), "the newest");
        assert!(
            later_in_run(&saves, 1, &mark_of).is_empty(),
            "alone in its run"
        );
        assert!(
            later_in_run(&saves, 3, &|_| None).is_empty(),
            "no run named"
        );
    }

    /// The stored time decides, not the place in the list (the file date): a save copied
    /// back into the folder lists as the newest but is not later than the ones written
    /// after it.
    #[test]
    fn the_stored_save_time_orders_a_run_not_the_file_date() {
        let s = |n: &str| SavedPatrol {
            path: PathBuf::from(n),
            name: n.into(),
        };
        // Listed by file date: old (copied back last), new, mid; written old, mid, new.
        let saves = [s("old"), s("new"), s("mid")];
        let mark_of = |p: &Path| {
            Some(SaveMark {
                run: "one".into(),
                saved_at: Some(match p.to_str()? {
                    "old" => 100,
                    "mid" => 200,
                    _ => 300,
                }),
                ..Default::default()
            })
        };
        assert_eq!(
            later_in_run(&saves, 0, &mark_of),
            vec![PathBuf::from("new"), PathBuf::from("mid")],
            "the copied-back oldest save"
        );
        assert_eq!(
            later_in_run(&saves, 2, &mark_of),
            vec![PathBuf::from("new")]
        );
        assert!(later_in_run(&saves, 1, &mark_of).is_empty());
        // Saves that do not say when they were made: the file dates (none here).
        let unmarked = |_: &Path| {
            Some(SaveMark {
                run: "one".into(),
                saved_at: None,
                ..Default::default()
            })
        };
        assert!(later_in_run(&saves, 0, &unmarked).is_empty());
    }

    #[test]
    fn deleting_removes_the_later_saves_and_loading_keeps_them_for_the_game() {
        use crate::Ui;
        use crate::assets::{FontStore, TextureStore};
        use crate::placement::Viewport;
        use crate::screens::{FrontEndData, ScreenStack};
        use crate::tree::{CanvasPolicy, UiTree};
        use opensh_formats::menu::{MenuLayout, StringTable};

        const L: &str = "[Main groups and pages]\r\nGroupsNo=2\r\n1=3E;Page LoadInMission\r\n\
            2=10;Page message\r\n\r\n\
            [G3E I1]\r\nType=1027\r\nItemID=0x3E000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G3E I2]\r\nType=1032\r\nItemID=0x3E000001\r\nParentID=0x3E000000\r\nPos=0,700,200,40\r\nText=1715\r\n\
            [G3E I3]\r\nType=1032\r\nItemID=0x3E000002\r\nParentID=0x3E000000\r\nPos=0,600,200,40\r\nText=1716\r\n\
            [G10 I1]\r\nType=1026\r\nItemID=0x10000000\r\nParentID=0x0\r\nPos=320,468,0,0\r\n\
            [G10 I2]\r\nType=1029\r\nItemID=0x64\r\nParentID=0x10000000\r\nPos=0,0,300,100\r\n\
            [G10 I3]\r\nType=1032\r\nItemID=0x7\r\nParentID=0x10000000\r\nPos=0,-110,64,32\r\n\
            [G10 I4]\r\nType=1032\r\nItemID=0x8\r\nParentID=0x10000000\r\nPos=70,-110,64,32\r\n";
        const S: &[u8] =
            b"10=Yes\r\n11=No\r\n94=Load asks\r\n1715=Delete Save\r\n1716=Load Save\r\n\
            1778=Delete asks\r\n1959=Delete one?\r\n";
        let dir = std::env::temp_dir().join(format!("opensh_saves_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut ui = Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(S),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let vp = Viewport::new(1024, 768);
        // Three saves a (oldest), b, c in one run, written one after the other.
        let make = || {
            for n in ["a", "b", "c"] {
                std::fs::write(dir.join(format!("{n}.patrol")), n).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        };
        // The saves do not say when they were made: the file dates order them.
        let data = || FrontEndData {
            saves_dir: Some(dir.clone()),
            save_run: Some(|_| {
                Some(SaveMark {
                    run: "run".to_string(),
                    saved_at: None,
                    ..Default::default()
                })
            }),
            ..Default::default()
        };
        // Delete asks 1778 and takes the later saves along; the oldest is the last row.
        make();
        let page = |selected| {
            Box::new(LoadSaves {
                selected,
                ..Default::default()
            })
        };
        let mut s = ScreenStack::new(&mut ui, data(), page(2));
        s.draw(&mut ui, vp);
        let del = s.item_by_text(&ui, strings::DELETE).expect("Delete Save");
        s.click_item(&mut ui, del);
        assert_eq!(s.dialog().expect("question").text, "Delete asks");
        s.draw(&mut ui, vp);
        let yes = s.dialog_button(&ui, 0).expect("Yes");
        s.click_item(&mut ui, yes);
        assert_eq!(list_files(&dir, EXTENSION).len(), 0, "all three went");
        // Loading asks 94, and No leaves everything.
        make();
        let mut s = ScreenStack::new(&mut ui, data(), page(1));
        s.draw(&mut ui, vp);
        let load = s.item_by_text(&ui, strings::LOAD_SAVE).expect("Load Save");
        let out = s.click_item(&mut ui, load).expect("on screen");
        assert!(out.is_empty());
        assert_eq!(s.dialog().expect("question").text, "Load asks");
        s.draw(&mut ui, vp);
        let no = s.dialog_button(&ui, 1).expect("No");
        s.click_item(&mut ui, no);
        assert_eq!(list_files(&dir, EXTENSION).len(), 3);
        // Yes loads the chosen one with the later save to discard; nothing is removed
        // yet (the game discards it once the loaded game runs).
        let mut s = ScreenStack::new(&mut ui, data(), page(1));
        s.draw(&mut ui, vp);
        let load = s.item_by_text(&ui, strings::LOAD_SAVE).expect("Load Save");
        s.click_item(&mut ui, load);
        s.draw(&mut ui, vp);
        let yes = s.dialog_button(&ui, 0).expect("Yes");
        let out = s.click_item(&mut ui, yes).expect("on screen");
        assert_eq!(list_files(&dir, EXTENSION).len(), 3, "every save stays");
        assert!(matches!(
            out.as_slice(),
            [Action::LoadGame { path, discard }]
                if path.ends_with("b.patrol")
                    && discard.len() == 1
                    && discard[0].ends_with("c.patrol")
        ));
        // The newest save has nothing later: it loads at once, discarding nothing.
        let mut s = ScreenStack::new(&mut ui, data(), page(0));
        s.draw(&mut ui, vp);
        let load = s.item_by_text(&ui, strings::LOAD_SAVE).expect("Load Save");
        let out = s.click_item(&mut ui, load).expect("on screen");
        assert!(s.dialog().is_none());
        assert!(matches!(
            out.as_slice(),
            [Action::LoadGame { path, discard }] if path.ends_with("c.patrol") && discard.is_empty()
        ));
        // A refused load: the game's message over the list; OK closes it, nothing else.
        s.tell(&ui, "Not loaded".into(), "newer format".into());
        let d = s.dialog().expect("the notice");
        assert_eq!(
            (d.tag, d.text.as_str()),
            (super::super::NOTICE, "newer format")
        );
        assert_eq!(d.buttons.len(), 1);
        s.draw(&mut ui, vp);
        let ok = s.dialog_button(&ui, 0).expect("OK");
        let out = s.click_item(&mut ui, ok).expect("on screen");
        assert!(out.is_empty() && s.dialog().is_none());
        assert_eq!(list_files(&dir, EXTENSION).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_names_skip_taken_ones() {
        let s = |n: &str| SavedPatrol {
            path: PathBuf::from(n),
            name: n.into(),
        };
        assert_eq!(new_name(&[]), "Patrol 1");
        assert_eq!(new_name(&[s("patrol 1"), s("Patrol 3")]), "Patrol 2");
    }

    #[test]
    fn exit_patrol_abandons_or_surrenders_as_the_enemy_has_the_boat_detected() {
        use crate::Ui;
        use crate::assets::{FontStore, TextureStore};
        use crate::placement::Viewport;
        use crate::screens::{FrontEndData, ScreenStack};
        use crate::tree::{CanvasPolicy, UiTree};
        use opensh_formats::menu::{ItemId, MenuLayout, StringTable};

        // The pause page's Exit Patrol, the message box and the debriefing (authored).
        const L: &str = "[Main groups and pages]\r\nGroupsNo=3\r\n1=3D;Page SaveInGame\r\n\
            2=10;Page message\r\n3=20;Page final\r\n\r\n\
            [G3D I1]\r\nType=1027\r\nItemID=0x3D000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G3D I2]\r\nType=1032\r\nItemID=0x3D000001\r\nParentID=0x3D000000\r\nPos=0,700,200,40\r\nText=1925\r\n\
            [G10 I1]\r\nType=1026\r\nItemID=0x10000000\r\nParentID=0x0\r\nPos=320,468,0,0\r\n\
            [G10 I2]\r\nType=1029\r\nItemID=0x64\r\nParentID=0x10000000\r\nPos=0,0,300,100\r\n\
            [G10 I3]\r\nType=1032\r\nItemID=0x7\r\nParentID=0x10000000\r\nPos=0,-110,64,32\r\n\
            [G10 I4]\r\nType=1032\r\nItemID=0x8\r\nParentID=0x10000000\r\nPos=70,-110,64,32\r\n\
            [G10 I5]\r\nType=1032\r\nItemID=0x9\r\nParentID=0x10000000\r\nPos=140,-110,64,32\r\n\
            [G10 I6]\r\nType=1032\r\nItemID=0xA\r\nParentID=0x10000000\r\nPos=210,-110,64,32\r\n\
            [G20 I1]\r\nType=1027\r\nItemID=0x20000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G20 I2]\r\nType=1032\r\nItemID=0x20000003\r\nParentID=0x20000000\r\nPos=440,125,550,40\r\nText=575\r\n\
            [G20 I3]\r\nType=1032\r\nItemID=0x20000004\r\nParentID=0x20000000\r\nPos=440,77,550,40\r\nText=576\r\n\
            [G20 I4]\r\nType=1029\r\nItemID=0x20000020\r\nParentID=0x20000000\r\nPos=275,235,295,32\r\n\
            [G20 I5]\r\nType=1029\r\nItemID=0x20000008\r\nParentID=0x20000000\r\nPos=50,635,800,20\r\n\
            [G20 I6]\r\nType=1029\r\nItemID=0x20000005\r\nParentID=0x20000000\r\nPos=50,673,800,38\r\nText=544\r\n";
        const S: &[u8] = b"10=Yes\r\n11=No\r\n102=Leave?\r\n545=Leaving now.\r\n\
            546=Boat left the mission.\r\n566=Giving up the boat.\r\n\
            568=Boat given up.\r\n569=Boat lost.\r\n575=Carry on\r\n576=Head home\r\n1925=Exit Patrol\r\n";
        let mut ui = Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(S),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let vp = Viewport::new(1024, 768);
        // In a career the headline is the way out's, outside one "U-Boat lost." (twoteam/
        // behaviour_spec_two_team.md 4.4 (A), round 9).
        for (career, detected, warning, headline) in [
            (true, false, "Leaving now.", "Boat left the mission."),
            (true, true, "Giving up the boat.", "Boat given up."),
            (false, false, "Leaving now.", "Boat lost."),
            (false, true, "Giving up the boat.", "Boat lost."),
        ] {
            let data = FrontEndData {
                game_running: true,
                detected,
                career_patrol: career,
                ..Default::default()
            };
            let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
            s.draw(&mut ui, vp);
            let exit = s.item_by_text(&ui, strings::EXIT).expect("Exit Patrol");
            assert!(s.click_item(&mut ui, exit).expect("on screen").is_empty());
            let d = s.dialog().expect("the question");
            assert_eq!((d.title.as_str(), d.text.as_str()), (warning, "Leave?"));
            s.draw(&mut ui, vp);
            let yes = s.dialog_button(&ui, 0).expect("Yes");
            s.click_item(&mut ui, yes);
            assert_eq!(s.current(), "debriefing");
            let st = s.state().unwrap();
            assert_eq!(st.text(ItemId(debrief::ids::HEADLINE)), Some(headline));
            assert!(!st.is_visible(ItemId(0x2000_0003)), "no Continue");
            s.draw(&mut ui, vp);
            let out = s.click_item(&mut ui, ItemId(0x2000_0004)).expect("Exit");
            assert!(out.contains(&Action::EndMission));
        }
    }

    /// The list hides an ironman career's older saves (a newer one of the career, or the
    /// career gone on past it) and keeps everything else, in list order.
    #[test]
    fn the_list_hides_an_ironman_careers_older_saves() {
        let s = |n: &str| SavedPatrol {
            path: PathBuf::from(n),
            name: n.into(),
        };
        let saves = vec![
            s("iron new"),
            s("free"),
            s("iron old"),
            s("gone"),
            s("other"),
        ];
        let mark_of = |p: &Path| {
            let name = p.to_str()?;
            let (career, ironman, at, stale) = match name {
                "iron new" => ("a.career", true, 200, false),
                "iron old" => ("a.career", true, 100, false),
                "gone" => ("b.career", true, 300, true),
                "other" => ("c.career", true, 50, false),
                _ => ("a.career", false, 10, false),
            };
            Some(SaveMark {
                run: name.into(),
                saved_at: Some(at),
                career: Some(career.into()),
                ironman,
                stale,
            })
        };
        let names: Vec<String> = shown_saves(saves.clone(), &mark_of)
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["iron new", "free", "other"]);
        // Without a host that reads saves nothing is hidden.
        assert_eq!(shown_saves(saves.clone(), &|_| None), saves);
    }
}
