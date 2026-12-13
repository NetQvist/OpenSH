//! Saving and loading a patrol on the original pages (`documentation/saves.md`;
//! `notes/observed/presentation/exterior-rendering.md`, pause screen): the in-game pause menu
//! (`Page SaveInGame`: Options, Save, Continue, Exit Patrol, Save and exit; Save opens the
//! page's name box with the list of saves and OK) and the list of saved patrols
//! (`Page LoadInMission`, from SAVED MISSIONS: Load Save, Delete Save).
//!
//! The game does the saving and loading ([`Action::SaveGame`], [`Action::LoadGame`]); the
//! saves are the `*.patrol` files of [`saves_dir`].

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use opensh_formats::menu::ItemKind;

use super::frontend::{GameOptions, MainMenu, strings as front, text_of};
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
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
    /// Nothing to load.
    pub const NOTHING: u32 = 157;
}

/// File extension of patrol saves (as the game writes them).
pub const EXTENSION: &str = "patrol";

static SAVES_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Sets the folder of patrol saves (the game, from its settings path).
pub fn set_saves_dir(dir: Option<PathBuf>) {
    if let Ok(mut d) = SAVES_DIR.write() {
        *d = dir;
    }
}

/// The folder of patrol saves, if any.
pub fn saves_dir() -> Option<PathBuf> {
    SAVES_DIR.read().ok().and_then(|d| d.clone())
}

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
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, SavedPatrol)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION))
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

/// A free name `Patrol <n>` (the name box takes ten characters).
fn new_name(saves: &[SavedPatrol]) -> String {
    (1..)
        .map(|n| format!("Patrol {n}"))
        .find(|n| !saves.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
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
}

impl PauseMenu {
    fn name_box(&mut self, cx: &mut ScreenCtx<'_>, open: bool) {
        self.naming = open;
        let group = cx.items_named("Edit grp").first().copied();
        cx.show(group, open);
        if !open {
            return;
        }
        self.saves = saves_dir().map(|d| list_saves(&d)).unwrap_or_default();
        let rows = self.saves.iter().map(|s| s.name.clone()).collect();
        if let Some(list) = cx.items_named("NameList").first().copied() {
            cx.state.set_rows(list, rows);
            cx.state.select_row(list, None, 1);
        }
        let edit = cx.items_named("NameEdit").first().copied();
        cx.set_text(edit, new_name(&self.saves));
        if let Some(e) = edit {
            cx.state.focus = Some(e);
        }
    }

    fn typed_name(&self, cx: &ScreenCtx<'_>) -> String {
        cx.items_named("NameEdit")
            .first()
            .and_then(|&e| cx.state.text(e))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    fn save(&mut self, cx: &mut ScreenCtx<'_>, name: String) -> Nav {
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
                text: cx.string(strings::OVERWRITE),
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
        self.name_box(cx, false);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if cx.items_named("NameList").contains(&item) => {
                if let Some(s) = self.saves.get(row) {
                    let edit = cx.items_named("NameEdit").first().copied();
                    cx.set_text(edit, s.name.clone());
                }
                Nav::Stay
            }
            UiEvent::TextSubmitted(id) if cx.items_named("NameEdit").contains(&id) => {
                self.confirm(cx)
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(front::OK) if self.naming => self.confirm(cx),
                Some(strings::SAVE) => {
                    self.exit_after = false;
                    self.name_box(cx, true);
                    Nav::Stay
                }
                Some(strings::SAVE_AND_EXIT) => {
                    self.exit_after = true;
                    self.name_box(cx, true);
                    Nav::Stay
                }
                Some(strings::CONTINUE) => {
                    cx.emit(Action::ResumeGame);
                    Nav::Stay
                }
                Some(strings::EXIT) => {
                    cx.emit(Action::EndMission);
                    cx.data.game_running = false;
                    Nav::Replace(Box::new(MainMenu))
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
}

impl LoadSaves {
    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.saves = saves_dir().map(|d| list_saves(&d)).unwrap_or_default();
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
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::LOAD_SAVE) => {
                    if let Some(s) = self.saves.get(self.selected) {
                        cx.emit(Action::LoadGame(s.path.clone()));
                    }
                    Nav::Stay
                }
                Some(strings::DELETE) if !self.saves.is_empty() => Nav::Ask(Dialog {
                    tag: "delete",
                    title: String::new(),
                    text: cx.string(strings::DELETE_QUESTION),
                    buttons: vec![cx.string(front::YES), cx.string(front::NO)],
                }),
                _ if cx.items_named("BackB").contains(&id) => Nav::Pop,
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete"
            && button == 0
            && let Some(s) = self.saves.get(self.selected)
        {
            if let Err(e) = std::fs::remove_file(&s.path) {
                tracing::warn!("deleting {}: {e}", s.path.display());
            }
            self.list(cx);
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_names_skip_taken_ones() {
        let s = |n: &str| SavedPatrol {
            path: PathBuf::from(n),
            name: n.into(),
        };
        assert_eq!(new_name(&[]), "Patrol 1");
        assert_eq!(new_name(&[s("patrol 1"), s("Patrol 3")]), "Patrol 2");
    }
}
