//! Replays in the front end (`documentation/game/replays.md`, "In the menus"): the data's
//! replay list page (`Page Replay`: a list box, Delete and Start, the title "REPLAY"),
//! reached from the SINGLE MISSION menu by an added "REPLAY" entry (*ours*: no page of the
//! data leads to it), and the pause menu's "Save Replay" (string 1921, an added copy of its
//! buttons; [`super::saves::PauseMenu`]).
//!
//! The game does the reading, writing and playing ([`Action::PlayReplay`],
//! [`Action::SaveReplay`]); the replays are the `*.replay` files of
//! [`super::FrontEndData::replays_dir`], newest first.

use std::path::Path;

use opensh_formats::menu::{Item, ItemId, ItemKind};

use super::frontend::{profile_line, strings as front, text_of};
use super::saves::{SavedPatrol, list_files};
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
use crate::state::UiEvent;

/// Menu strings of the replay pages and messages (stock string table; the mods keep them).
pub mod strings {
    /// "REPLAY": the list page's title, and the label of the entry to it.
    pub const REPLAY: u32 = 1452;
    /// "Delete" (the list page).
    pub const DELETE: u32 = 1971;
    /// "Start" (the list page).
    pub const START: u32 = 4010;
    /// "Save Replay" (the pause menu's added entry).
    pub const SAVE_REPLAY: u32 = 1921;
    /// "Delete replay?".
    pub const DELETE_QUESTION: u32 = 1972;
    /// "Overwrite replay?".
    pub const OVERWRITE: u32 = 2047;
    /// "Replay saved successfully!".
    pub const SAVED: u32 = 3024;
    /// "Replay save failed!".
    pub const FAILED: u32 = 3025;
}

/// File extension of replays (as the game writes them).
pub const EXTENSION: &str = "replay";

/// Ids of the items OpenSH adds (*ours*; free in every set's layout).
pub mod ids {
    /// The SINGLE MISSION menu's "REPLAY" entry (under SAVED MISSIONS).
    pub const ENTRY: u32 = 0x1F00_00F1;
    /// The pause menu's "Save Replay" (under Exit Patrol).
    pub const SAVE: u32 = 0x1A01_00F1;
}

/// The replays of `dir`, newest first.
pub fn list_replays(dir: &Path) -> Vec<SavedPatrol> {
    list_files(dir, EXTENSION)
}

/// A copy of the button showing `text` as item `id` (no name, no tooltip).
fn button_copy(cx: &ScreenCtx<'_>, text: u32, id: u32) -> Option<Item> {
    let template = cx.item_by_text(text, Some(ItemKind::Button))?;
    let mut copy = cx.ui.tree.layout.items[cx.ui.tree.node(template)?].clone();
    copy.id = ItemId(id);
    copy.name = None;
    copy.tooltip_text = None;
    Some(copy)
}

/// Adds the SINGLE MISSION menu's "REPLAY" entry (once per interface): a copy of SAVED
/// MISSIONS one row under it (the step from SINGLE MISSIONS to it). Not when the data set's
/// replay page has no place on the screen (GWX empties it).
pub(super) fn add_entry(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::ENTRY)).is_some() || !page_usable(cx) {
        return;
    }
    let y = |t: u32| {
        let id = cx.item_by_text(t, Some(ItemKind::Button))?;
        Some(cx.ui.tree.layout.items[cx.ui.tree.node(id)?].pos?.y)
    };
    let (Some(above), Some(below)) = (y(front::SINGLE_MISSIONS), y(front::SAVED_MISSIONS)) else {
        return;
    };
    let Some(mut copy) = button_copy(cx, front::SAVED_MISSIONS, ids::ENTRY) else {
        return;
    };
    copy.text = Some(strings::REPLAY);
    if let Some(p) = copy.pos.as_mut() {
        p.y = below + (below - above);
    }
    if let Some(n) = cx.ui.tree.push_item(copy) {
        cx.ui.tree.bring_to_front(n);
    }
}

/// Whether the layout's replay list page has its list box placed.
fn page_usable(cx: &ScreenCtx<'_>) -> bool {
    let tree = &cx.ui.tree;
    tree.find_page("Page Replay").is_some_and(|p| {
        tree.subtree(p).into_iter().any(|n| {
            let item = &tree.layout.items[n];
            item.kind == ItemKind::ListBox && item.pos.is_some()
        })
    })
}

/// Adds the pause menu's "Save Replay" (once per interface): a copy of Exit Patrol under
/// the lowest button of its column, as far below it as Exit Patrol is below Continue less
/// a button's height (the column's gap).
pub(super) fn add_save_button(cx: &mut ScreenCtx<'_>, (continue_text, exit_text): (u32, u32)) {
    if cx.ui.tree.node(ItemId(ids::SAVE)).is_some() {
        return;
    }
    let Some(exit) = cx.item_by_text(exit_text, Some(ItemKind::Button)) else {
        return;
    };
    let tree = &cx.ui.tree;
    let Some(node) = tree.node(exit) else {
        return;
    };
    let exit_item = &tree.layout.items[node];
    let Some(pe) = exit_item.pos else {
        return;
    };
    let gap = cx
        .item_by_text(continue_text, Some(ItemKind::Button))
        .and_then(|c| tree.layout.items[tree.node(c)?].pos)
        .map_or(5.0, |pc| (pc.y - pe.y - pc.h).abs());
    let parent = exit_item.parent;
    let bottom = tree
        .layout
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Button && i.parent == parent)
        .filter_map(|i| i.pos.map(|p| p.y - p.h))
        .fold(pe.y - pe.h, f32::min);
    let Some(mut copy) = button_copy(cx, exit_text, ids::SAVE) else {
        return;
    };
    copy.text = Some(strings::SAVE_REPLAY);
    if let Some(p) = copy.pos.as_mut() {
        p.y = bottom - gap;
    }
    // In front of the column's pictures, as the buttons are (stock's picture under it).
    if let Some(n) = cx.ui.tree.push_item(copy) {
        cx.ui.tree.bring_to_front(n);
    }
}

/// The replay list (`Page Replay`).
#[derive(Debug, Default)]
pub struct ReplayList {
    replays: Vec<SavedPatrol>,
    selected: usize,
}

impl ReplayList {
    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.replays = cx
            .data
            .replays_dir
            .as_deref()
            .map(list_replays)
            .unwrap_or_default();
        self.selected = self.selected.min(self.replays.len().saturating_sub(1));
        let rows = if self.replays.is_empty() {
            vec![cx.string(super::saves::strings::NOTHING)]
        } else {
            self.replays.iter().map(|s| s.name.clone()).collect()
        };
        if let Some(list) = list_box(cx) {
            cx.state.set_rows(list, rows);
            let row = (!self.replays.is_empty()).then_some(self.selected);
            cx.state.select_row(list, row, 1);
        }
    }

    /// The replay chosen, if any.
    pub fn selected(&self) -> Option<&SavedPatrol> {
        self.replays.get(self.selected)
    }
}

/// The page's list box.
fn list_box(cx: &ScreenCtx<'_>) -> Option<ItemId> {
    cx.pages.iter().find_map(|&p| {
        cx.ui.tree.subtree(p).into_iter().find_map(|n| {
            let item = &cx.ui.tree.layout.items[n];
            (item.kind == ItemKind::ListBox).then_some(item.id)
        })
    })
}

impl Screen for ReplayList {
    fn name(&self) -> &'static str {
        "replays"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page Replay"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { row, .. } => {
                self.selected = row.min(self.replays.len().saturating_sub(1));
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::START) => {
                    if let Some(r) = self.replays.get(self.selected) {
                        cx.emit(Action::PlayReplay(r.path.clone()));
                    }
                    Nav::Stay
                }
                Some(strings::DELETE) if !self.replays.is_empty() => Nav::Ask(Dialog {
                    tag: "delete replay",
                    title: String::new(),
                    text: cx.string(strings::DELETE_QUESTION),
                    buttons: vec![cx.string(front::YES), cx.string(front::NO)],
                }),
                _ if cx.is_named(id, "BackB") => Nav::Pop,
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete replay"
            && button == 0
            && let Some(r) = self.replays.get(self.selected)
        {
            if let Err(e) = std::fs::remove_file(&r.path) {
                tracing::warn!("deleting {}: {e}", r.path.display());
            }
            self.list(cx);
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests;
