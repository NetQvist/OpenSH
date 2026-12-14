//! The 2D pages besides the optics and the TDC (`documentation/ui/README.md`, "HUD and
//! stations"): captain's log, radio messages, recognition manual and the crew and damage
//! screen. Bound by item names where the layout has them and by the menu string an item
//! shows where it has none (the mods keep both, and the item ids, of these pages).

mod crew;

use std::cell::Cell;
use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind};

use super::model::{HudModel, PageCommand};
use super::{Hot, find};
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, UiTree};

pub(crate) use crew::{Crew, seat_portrait_paths};

/// The first item under `under` whose `Text` is the string `text`.
fn by_text(tree: &UiTree, under: NodeIndex, text: u32) -> Option<(NodeIndex, ItemId)> {
    tree.subtree(under)
        .into_iter()
        .find(|&n| tree.layout.items[n].text == Some(text))
        .map(|n| (n, tree.layout.items[n].id))
}

/// Items of a kind under `under`, top to bottom.
fn of_kind(tree: &UiTree, under: NodeIndex, kind: ItemKind) -> Vec<(NodeIndex, ItemId)> {
    let mut v: Vec<(NodeIndex, ItemId)> = tree
        .subtree(under)
        .into_iter()
        .filter(|&n| tree.layout.items[n].kind == kind)
        .map(|n| (n, tree.layout.items[n].id))
        .collect();
    v.sort_by(|a, b| {
        let y = |n: NodeIndex| tree.nodes[n].rect.map_or(0.0, |r| r.y);
        y(a.0).total_cmp(&y(b.0))
    });
    v
}

/// A metre/knot/tonne value with its unit, or a dash.
fn val(v: Option<f32>, digits: usize, unit: &str) -> String {
    v.map_or_else(|| "-".into(), |v| format!("{v:.digits$} {unit}"))
}

/// Captain's log page: the entries' text with First / Previous / Next / Last (strings
/// 4020–4023) and Add Log Entry (4025) opening `AddLogEntryGrp`.
#[derive(Debug, Default)]
pub(crate) struct CaptainLog {
    pub text: Option<NodeIndex>,
    pub group: Option<ItemId>,
    pub edit: Option<ItemId>,
    /// The revision of the entries shown (the text is set again only on a new one).
    pub shown: Cell<Option<u64>>,
}

impl CaptainLog {
    pub fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> CaptainLog {
        for (i, s) in (4020..=4023).enumerate() {
            if let Some((_, id)) = by_text(tree, page, s) {
                hot.insert(id, Hot::LogNav(i as u8));
            }
        }
        if let Some((_, id)) = by_text(tree, page, 4025) {
            hot.insert(id, Hot::LogEntry(Some(true)));
        }
        let group = find::id(tree, page, "AddLogEntryGrp");
        if let Some(g) = find::node(tree, page, "AddLogEntryGrp") {
            if let Some(id) = find::id(tree, g, "Ok") {
                hot.insert(id, Hot::LogEntry(None));
            }
            if let Some(id) = find::id(tree, g, "Cancel") {
                hot.insert(id, Hot::LogEntry(Some(false)));
            }
        }
        CaptainLog {
            text: of_kind(tree, page, ItemKind::StaticText)
                .into_iter()
                .map(|t| t.0)
                .max_by(|&a, &b| area(tree, a).total_cmp(&area(tree, b))),
            group,
            edit: find::id(tree, page, "LogText"),
            shown: Cell::new(None),
        }
    }

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, entry_open: bool) {
        let revision = model.captains_log.revision();
        if let Some(t) = self.text
            && self.shown.replace(Some(revision)) != Some(revision)
        {
            let id = ui.tree.layout.items[t].id;
            state.set_text(id, model.captains_log.join("||"));
        }
        if let Some(g) = self.group {
            state.set_visible(g, entry_open);
        }
    }
}

fn area(tree: &UiTree, n: NodeIndex) -> f32 {
    tree.nodes[n].rect.map_or(0.0, |r| r.w * r.h)
}

/// Radio messages page: the received messages in the upper list (newest first); a
/// chosen message shows in the text item over the lists, `BackB` goes back (GWX names it
/// "back to messages"). The lower list is left empty (its use is not known). The two
/// buttons send a status (4030) or contact (4031) report.
#[derive(Debug, Default)]
pub(crate) struct Radio {
    pub lists: Vec<(NodeIndex, ItemId)>,
    pub text: Option<ItemId>,
    /// The messages' revision and the open message last shown (set again only on change).
    pub shown: Cell<Option<(u64, Option<usize>)>>,
}

impl Radio {
    pub fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Radio {
        for (s, c) in [
            (4030, PageCommand::SendStatusReport),
            (4031, PageCommand::SendContactReport),
        ] {
            if let Some((_, id)) = by_text(tree, page, s) {
                hot.insert(id, Hot::Page(c));
            }
        }
        if let Some(b) = find::children(tree, page)
            .into_iter()
            .find(|c| c.2.starts_with("backb"))
        {
            hot.insert(b.1, Hot::RadioBack);
        }
        let lists = of_kind(tree, page, ItemKind::ListBox);
        for &(_, id) in &lists {
            hot.insert(id, Hot::RadioList);
        }
        Radio {
            lists,
            text: of_kind(tree, page, ItemKind::StaticText)
                .first()
                .map(|t| t.1),
            shown: Cell::new(None),
        }
    }

    /// `open`: the message shown (index into `model.radio_messages`), else the lists.
    pub fn update(&self, state: &mut UiState, model: &HudModel, open: Option<usize>) {
        let shown = open.and_then(|i| model.radio_messages.get(i));
        let key = (model.radio_messages.revision(), open);
        let changed = self.shown.replace(Some(key)) != Some(key);
        for (i, &(_, id)) in self.lists.iter().enumerate() {
            state.set_visible(id, shown.is_none());
            if !changed {
                continue;
            }
            let rows = if i == 0 {
                model
                    .radio_messages
                    .iter()
                    .rev()
                    .map(|m| {
                        let first = m.text.split('|').next().unwrap_or("");
                        format!("{:02}:{:02}  {}", m.time.0, m.time.1, first)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if state.list(id).is_none_or(|l| l.rows != rows) {
                state.set_rows(id, rows);
            }
        }
        if let Some(t) = self.text {
            state.set_visible(t, shown.is_some());
            if changed && let Some(m) = shown {
                let head = if m.role.is_empty() {
                    format!("{:02}:{:02}", m.time.0, m.time.1)
                } else {
                    format!("{:02}:{:02}  {}", m.time.0, m.time.1, m.role)
                };
                state.set_text(t, format!("{head}||{}", m.text));
            }
        }
    }

    /// The message row under a point of the upper list, as an index into
    /// `model.radio_messages` (the list is newest first).
    pub fn row_at(
        &self,
        ui: &Ui,
        state: &UiState,
        placed: &[crate::state::Placed],
        model: &HudModel,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let &(node, id) = self.lists.first()?;
        let p = placed.iter().rev().find(|p| p.node == node)?;
        let layout = crate::widgets::list(&ui.tree.layout.items[node], p.rect, p.scale);
        let row = layout.rows.iter().position(|r| r.contains(x, y))?;
        let first = state.list(id).map_or(0, |l| l.first);
        let n = model.radio_messages.len();
        let i = first + row;
        (i < n).then(|| n - 1 - i)
    }
}

/// The recognition manual: the `Cover` when no page is open, else the `Unit` page with
/// name, silhouette (`Profile`), the six values and the `Selected` tick.
#[derive(Debug, Default)]
pub(crate) struct Manual {
    cover: Option<ItemId>,
    unit: Vec<ItemId>,
    name: Option<ItemId>,
    profile: Option<ItemId>,
    values: [Option<ItemId>; 6],
    selected: Option<ItemId>,
    zones: Option<ItemId>,
}

impl Manual {
    pub fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Manual {
        let f = |n: &str| find::id(tree, page, n);
        for (name, h) in [
            ("Prev unit", Hot::Page(PageCommand::RecognitionPage(-1))),
            ("Next unit", Hot::Page(PageCommand::RecognitionPage(1))),
            ("Previous", Hot::Page(PageCommand::RecognitionPage(-1))),
            ("Next", Hot::Page(PageCommand::RecognitionPage(1))),
            ("Selected", Hot::Page(PageCommand::RecognitionSelect)),
            (
                "Close manual",
                Hot::Cmd(super::HudCommand::ToggleRecognitionManual),
            ),
            (
                "Close book",
                Hot::Cmd(super::HudCommand::ToggleRecognitionManual),
            ),
            (
                "Close",
                Hot::Cmd(super::HudCommand::ToggleRecognitionManual),
            ),
        ] {
            if let Some(id) = f(name) {
                hot.insert(id, h);
            }
        }
        Manual {
            cover: f("Cover"),
            unit: ["Unit", "Unit info", "Browsing"]
                .iter()
                .filter_map(|n| f(n))
                .collect(),
            name: f("Name"),
            profile: f("Profile"),
            values: [
                "Length val",
                "Beam val",
                "Tonnage val",
                "Speed val",
                "Draft val",
                "Mast val",
            ]
            .map(&f),
            selected: f("Selected"),
            // The damage-zone strip of the editor (`Edit zones`): not part of the book.
            zones: f("Critical zones"),
        }
    }

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let page = model.recognition.as_ref();
        if let Some(c) = self.cover {
            state.set_visible(c, page.is_none());
        }
        for &u in &self.unit {
            state.set_visible(u, page.is_some());
        }
        if let Some(z) = self.zones {
            state.set_visible(z, false);
        }
        let Some(p) = page else {
            return;
        };
        let e = &p.entry;
        if let Some(n) = self.name {
            state.set_text(n, e.name.clone());
        }
        if let Some(pr) = self.profile {
            state.set_image(pr, e.silhouette.clone());
        }
        let (m, t, kn) = (
            ui.menu_string(2027),
            ui.menu_string(2028),
            ui.menu_string(2029),
        );
        let texts = [
            val(e.length, 1, &m),
            val(e.beam, 1, &m),
            val(e.tonnage, 0, &t),
            val(e.speed, 0, &kn),
            val(e.draft, 1, &m),
            val(e.mast, 1, &m),
        ];
        for (id, s) in self.values.iter().zip(texts) {
            if let Some(id) = id {
                state.set_text(*id, s);
            }
        }
        if let Some(s) = self.selected {
            state.set_selected(s, p.selected);
        }
    }
}
