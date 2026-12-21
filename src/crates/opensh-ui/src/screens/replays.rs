//! Replays in the front end (`documentation/game/replays.md`, "In the menus"): the data's
//! replay list page (`Page Replay`: a list box, Delete and Start, the title "REPLAY"),
//! reached from the SINGLE MISSION menu by an added "REPLAY" entry (*ours*: no page of the
//! data leads to it), and the pause menu's "Save Replay" (string 1921, an added copy of its
//! buttons; [`super::saves::PauseMenu`]).
//!
//! The list page has OpenSH's seek bar under the list (*ours*): a copy of the video
//! settings page's slider and of the page's top-left text line, which reads where the
//! playback begins (`From 0:12:00 of 1:30:00`, string 91900). Dragging the bar or the keys
//! Left/Right (one minute) and Shift+Left/Shift+Right (ten minutes) move it; Start plays the
//! chosen replay from there. The replay's length is read from the file's `replay` member
//! (`seconds`); a replay without it (an older format) plays from its start, without a bar.
//!
//! The game does the reading, writing and playing ([`Action::PlayReplay`],
//! [`Action::SaveReplay`]); the replays are the `*.replay` files of
//! [`super::FrontEndData::replays_dir`], newest first.

use std::io::BufRead;
use std::path::Path;

use opensh_formats::menu::{Item, ItemId, ItemKind};

use super::frontend::{profile_line, strings as front, text_of};
use super::own;
use super::saves::{SavedPatrol, list_files};
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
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
    /// The replay list's seek bar (a copy of the video settings page's slider).
    pub const SEEK: u32 = 0x1B00_00F1;
    /// The seek bar's text line: where the playback begins.
    pub const SEEK_TIME: u32 = 0x1B00_00F2;
}

/// The seek bar's steps: the keys Left/Right move it by [`SEEK_STEP`] seconds, with Shift
/// by [`SEEK_LONG_STEP`] (*ours*).
pub const SEEK_STEP: f64 = 60.0;
/// The seek bar's long step (seconds; *ours*).
pub const SEEK_LONG_STEP: f64 = 600.0;
/// Space between the list's bottom and the seek bar, and between the bar and its text line
/// (layout units; *ours*).
const SEEK_GAP: f32 = 12.0;

/// The simulated time a replay file covers, in seconds: its `replay` member's `seconds`,
/// read line by line up to that member (the file is not parsed whole; the save framework
/// writes a top-level member two spaces in, its fields four). `None` when the file does not
/// read or has no such member (an older format).
pub fn replay_span(path: &Path) -> Option<f64> {
    let file = std::fs::File::open(path).ok()?;
    let mut lines = std::io::BufReader::new(file).lines();
    lines
        .by_ref()
        .map_while(Result::ok)
        .find(|l| l.trim_end() == "  \"replay\": {")?;
    lines
        .map_while(Result::ok)
        .take_while(|l| l.starts_with("    "))
        .find_map(|l| {
            let value = l.trim().strip_prefix("\"seconds\":")?;
            value.trim().trim_end_matches(',').parse::<f64>().ok()
        })
        .filter(|s| s.is_finite() && *s >= 0.0)
}

/// `H:MM:SS` of `seconds`.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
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

/// Adds the replay list's seek bar and its text line (once per interface): copies of the
/// video settings page's slider and of a text line of the pages shown (an empty one if
/// there is one, otherwise the replay page's own, its title "REPLAY" on the data's pages:
/// its font and colour), under the list box, as wide as it. Without a slider to copy there is no bar
/// (the replays play from their start); without a text line, no line.
fn add_seek_bar(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::SEEK)).is_some() {
        return;
    }
    let tree = &cx.ui.tree;
    let Some(list) = list_box(cx).and_then(|id| tree.node(id)) else {
        return;
    };
    let list = tree.layout.items[list].clone();
    let Some(lp) = list.pos else {
        return;
    };
    let slider = tree.find_page("video settings").and_then(|p| {
        tree.subtree(p)
            .into_iter()
            .map(|n| &tree.layout.items[n])
            .find(|i| i.kind == ItemKind::Slider && i.pos.is_some())
            .cloned()
    });
    let Some(mut bar) = slider else {
        return;
    };
    // The pages top first, so the replay page's own line comes before the background's.
    let texts: Vec<_> = cx
        .pages
        .iter()
        .rev()
        .flat_map(|&p| tree.subtree(p))
        .map(|n| &tree.layout.items[n])
        .filter(|i| i.kind == ItemKind::StaticText && i.pos.is_some())
        .collect();
    let line = texts
        .iter()
        .find(|i| i.text == Some(0))
        .or(texts.first())
        .map(|&i| i.clone());
    let bar_h = bar.pos.map_or(16.0, |p| p.h);
    let bar_y = lp.y - lp.h - SEEK_GAP;
    bar.id = ItemId(ids::SEEK);
    bar.parent = list.parent;
    bar.name = Some("SeekBar".into());
    bar.tooltip_text = None;
    bar.pos = Some(opensh_formats::menu::Pos {
        x: lp.x,
        y: bar_y,
        w: lp.w,
        h: bar_h,
    });
    cx.ui.tree.push_item(bar);
    if let Some(mut text) = line {
        let h = text.pos.map_or(20.0, |p| p.h);
        text.id = ItemId(ids::SEEK_TIME);
        text.parent = list.parent;
        text.name = Some("SeekTime".into());
        text.text = None;
        text.tooltip_text = None;
        text.pos = Some(opensh_formats::menu::Pos {
            x: lp.x,
            y: bar_y - bar_h - SEEK_GAP / 2.0,
            w: lp.w,
            h,
        });
        cx.ui.tree.push_item(text);
    }
}

/// The replay list (`Page Replay`).
#[derive(Debug, Default)]
pub struct ReplayList {
    replays: Vec<SavedPatrol>,
    selected: usize,
    /// The chosen replay's length in seconds ([`replay_span`]; `None`: no seek bar).
    span: Option<f64>,
    /// Where its playback begins, seconds after its start (the seek bar).
    from: f64,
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
        self.choose(cx, self.selected);
    }

    /// Chooses the replay of `row`: its length read, the seek bar at its start.
    fn choose(&mut self, cx: &mut ScreenCtx<'_>, row: usize) {
        self.selected = row.min(self.replays.len().saturating_sub(1));
        self.span = self.selected().and_then(|r| replay_span(&r.path));
        self.from = 0.0;
        self.show_seek(cx);
    }

    /// Moves the playback's beginning to `from` seconds (kept within the replay).
    fn seek_to(&mut self, cx: &mut ScreenCtx<'_>, from: f64) {
        if let Some(span) = self.span {
            self.from = from.clamp(0.0, span).round();
            self.show_seek(cx);
        }
    }

    /// The seek bar and its line as the chosen replay stands (hidden without a length).
    fn show_seek(&self, cx: &mut ScreenCtx<'_>) {
        let (bar, line) = (ItemId(ids::SEEK), ItemId(ids::SEEK_TIME));
        let span = self.span.filter(|_| cx.ui.tree.node(bar).is_some());
        cx.state.set_visible(bar, span.is_some());
        cx.state.set_visible(line, span.is_some());
        if let Some(span) = span {
            let f = if span > 0.0 { self.from / span } else { 0.0 };
            cx.state.set_slider(bar, f as f32);
            let (at, of) = (clock(self.from), clock(span));
            let text = format(
                &cx.string(own::REPLAY_FROM),
                &[Arg::from(&at), Arg::from(&of)],
            );
            cx.state.set_text(line, text);
        }
    }

    /// The replay chosen, if any.
    pub fn selected(&self) -> Option<&SavedPatrol> {
        self.replays.get(self.selected)
    }

    /// Where the chosen replay's playback begins, seconds after its start (the seek bar).
    pub fn from(&self) -> f64 {
        self.from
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
        add_seek_bar(cx);
        profile_line(cx);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { row, .. } => {
                if row != self.selected {
                    self.choose(cx, row);
                }
                Nav::Stay
            }
            UiEvent::SliderChanged { item, fraction } if item.0 == ids::SEEK => {
                let span = self.span.unwrap_or(0.0);
                self.seek_to(cx, f64::from(fraction) * span);
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::START) => {
                    if let Some(r) = self.replays.get(self.selected) {
                        cx.emit(Action::PlayReplay {
                            path: r.path.clone(),
                            from: self.from,
                        });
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

    fn chord(&mut self, cx: &mut ScreenCtx<'_>, name: &str) -> Option<Nav> {
        let step = match name {
            "Left" => -SEEK_STEP,
            "Right" => SEEK_STEP,
            "Shift+Left" => -SEEK_LONG_STEP,
            "Shift+Right" => SEEK_LONG_STEP,
            _ => return None,
        };
        self.span?;
        self.seek_to(cx, self.from + step);
        Some(Nav::Stay)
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
