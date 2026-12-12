//! The 2D pages besides the optics and the TDC (`documentation/ui.md`, "HUD and
//! stations"): captain's log, radio messages, recognition manual and the crew and damage
//! screen. Bound by item names where the layout has them and by the menu string an item
//! shows where it has none (the mods keep both, and the item ids, of these pages).

use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind};

use super::model::{HudModel, PageCommand};
use super::{Hot, find};
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect, UiTree};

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

/// The first `;` alternative of a menu string.
pub(crate) fn string(ui: &Ui, id: u32) -> String {
    let s = ui.strings.get(id).unwrap_or("");
    s.split(';').next().unwrap_or(s).trim_end().to_string()
}

/// Captain's log page: the entries' text with First / Previous / Next / Last (strings
/// 4020–4023) and Add Log Entry (4025) opening `AddLogEntryGrp`.
#[derive(Debug, Default)]
pub(crate) struct CaptainLog {
    pub text: Option<NodeIndex>,
    pub group: Option<ItemId>,
    pub edit: Option<ItemId>,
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
        }
    }

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, entry_open: bool) {
        if let Some(t) = self.text {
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
        }
    }

    /// `open`: the message shown (index into `model.radio_messages`), else the lists.
    pub fn update(&self, state: &mut UiState, model: &HudModel, open: Option<usize>) {
        let shown = open.and_then(|i| model.radio_messages.get(i));
        for (i, &(_, id)) in self.lists.iter().enumerate() {
            state.set_visible(id, shown.is_none());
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
            if let Some(m) = shown {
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
        let (m, t, kn) = (string(ui, 2027), string(ui, 2028), string(ui, 2029));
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

/// One compartment box of the crew screen.
#[derive(Debug, Clone)]
struct Compartment {
    /// Name (the check box's string, lower case).
    name: String,
    /// Title check box, its icon and the efficiency bar.
    items: Vec<ItemId>,
    bar: Option<ItemId>,
    /// The box frame (canvas rect) the figures stand in.
    frame: Option<(ItemId, Rect)>,
    /// The leader's portrait slot.
    leader: Option<ItemId>,
    /// The places the layout lays out in the box (crew figures), in reading order.
    places: Vec<ItemId>,
}

/// Crew figure size and spacing (canvas px; the figures are 16x40 cells of the
/// `petsea01` sheet, one sized slot in the layout).
const FIGURE: (f32, f32) = (16.0, 40.0);
const FIGURE_STEP: f32 = 18.0;

/// The crew and damage screen (`Page barracks` in its in-game use).
#[derive(Debug, Default)]
pub(crate) struct Crew {
    compartments: Vec<Compartment>,
    figures: Vec<ItemId>,
    hidden: Vec<ItemId>,
    /// Items of the page's other uses (the barracks in base: enlisting, awards, crewman
    /// details), hidden at sea.
    base_only: Vec<ItemId>,
    info: Option<ItemId>,
    hull: Option<ItemId>,
    cutaway: Option<ItemId>,
}

impl Crew {
    pub fn bind(ui: &Ui, page: NodeIndex) -> Crew {
        let tree = &ui.tree;
        let items = |kind| of_kind(tree, page, kind);
        let rect = |n: NodeIndex| tree.nodes[n].rect;
        let bars = items(ItemKind::ProgressBar);
        let frames: Vec<(NodeIndex, ItemId)> = items(ItemKind::StaticBitmap);
        let mut compartments = Vec::new();
        for (n, id) in items(ItemKind::CheckBox) {
            let Some(text) = tree.layout.items[n].text else {
                continue;
            };
            // The compartment names are strings 245..256 (`bridge` .. `damage control
            // team`).
            if !(245..=256).contains(&text) {
                continue;
            }
            let Some(cr) = rect(n) else { continue };
            // The bar under the title and the icon left of it share the box's left edge.
            let bar = bars
                .iter()
                .filter_map(|&(b, bid)| Some((rect(b)?, bid)))
                .filter(|(r, _)| r.y > cr.y && r.y < cr.y + 40.0 && (r.x - cr.x).abs() < 30.0)
                .min_by(|a, b| a.0.y.total_cmp(&b.0.y));
            let left = bar.map_or(cr.x - 23.0, |b| b.0.x);
            let icon = frames
                .iter()
                .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                .find(|(r, _)| (r.x - left).abs() < 1.0 && (r.y - cr.y).abs() < 8.0 && r.w < 30.0)
                .map(|f| f.1);
            let frame = frames
                .iter()
                .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                .find(|(r, _)| (r.x - left).abs() < 1.0 && r.y > cr.y + 20.0 && r.w > 60.0)
                .map(|(r, fid)| (fid, r));
            let leader = frame.and_then(|(_, fr)| {
                frames
                    .iter()
                    .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                    .find(|(r, _)| {
                        (r.w - 32.0).abs() < 1.0
                            && (r.h - 40.0).abs() < 1.0
                            && fr.contains(r.x + 1.0, r.y + 1.0)
                    })
                    .map(|f| f.1)
            });
            // The figures the layout places in the box (its largest arrangement).
            let mut places: Vec<(Rect, ItemId)> = frame
                .map(|(_, fr)| {
                    of_kind(tree, page, ItemKind::BitmapArray)
                        .into_iter()
                        .filter_map(|(a, aid)| {
                            let r = rect(a)?;
                            let fig = tree.layout.items[a]
                                .materials
                                .first()
                                .and_then(|m| m.as_ref())
                                .is_some_and(|m| m.path.to_ascii_lowercase().contains("petsea"));
                            (fig && r.w >= 1.0 && fr.contains(r.x + r.w * 0.5, r.y + r.h * 0.5))
                                .then_some((r, aid))
                        })
                        .collect()
                })
                .unwrap_or_default();
            places.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));
            let mut own = vec![id];
            own.extend(icon);
            own.extend(frame.map(|f| f.0));
            own.extend(leader);
            compartments.push(Compartment {
                name: string(ui, text).to_ascii_lowercase(),
                items: own,
                bar: bar.map(|b| b.1),
                frame,
                leader,
                places: places.into_iter().map(|p| p.1).collect(),
            });
        }
        // Figures: the `petsea01` arrays the engine places (parked at 0x0 size), and
        // their qualification badges (`QSmall`), not drawn.
        let mat = |n: NodeIndex| {
            tree.layout.items[n]
                .materials
                .first()
                .and_then(|m| m.as_ref())
                .map(|m| m.path.to_ascii_lowercase())
                .unwrap_or_default()
        };
        let parked = |n: NodeIndex| rect(n).is_some_and(|r| r.w < 1.0 || r.h < 1.0);
        let arrays = items(ItemKind::BitmapArray);
        let mut figures: Vec<ItemId> = arrays
            .iter()
            .filter(|&&(n, _)| parked(n) && mat(n).ends_with("petsea01.tga"))
            .map(|a| a.1)
            .collect();
        figures.sort_by_key(|i| i.0);
        let placed_figures: Vec<ItemId> = compartments
            .iter()
            .flat_map(|c| c.places.iter().copied())
            .collect();
        // Not drawn at sea: parked arrays, the place markers (`crew_sign`, the layout's
        // template places), the qualification badges (`QSmall`, no data in the model yet),
        // the compartment overlays and figures outside a box the binding found.
        let hidden = tree
            .subtree(page)
            .into_iter()
            .filter_map(|n| {
                let id = tree.layout.items[n].id;
                let m = mat(n);
                let kind = tree.layout.items[n].kind;
                let hide = (kind == ItemKind::BitmapArray && parked(n) && !figures.contains(&id))
                    || m.contains("crew_sign")
                    || m.contains("qsmall")
                    // Per-compartment overlays over the cutaways (damage states, Likely;
                    // no data in the model yet).
                    || m.contains("comp-")
                    || m.contains("snorkel")
                    || (m.contains("petsea") && !parked(n) && !placed_figures.contains(&id));
                hide.then_some(id)
            })
            .collect();
        let by_id = |low: u32| {
            let pid = tree.layout.items[page].id.0;
            let id = ItemId(pid & 0xFF00_0000 | low);
            tree.node(id).map(|_| id)
        };
        // Base-only items (our reading of the observed crew screen at sea, Likely):
        // buttons and radio rows (none at sea), the page title, unfilled format texts,
        // and everything below the compartment row but the two panel images.
        let row_bottom = compartments
            .iter()
            .filter_map(|c| c.frame.map(|f| f.1.bottom()))
            .fold(0.0f32, f32::max);
        let panels: Vec<NodeIndex> = of_kind(tree, page, ItemKind::StaticBitmap)
            .into_iter()
            .filter(|&(n, _)| {
                rect(n).is_some_and(|r| r.y >= row_bottom - 60.0 && r.w >= 200.0 && r.h >= 100.0)
            })
            .map(|p| p.0)
            .collect();
        let owned: Vec<ItemId> = compartments
            .iter()
            .flat_map(|c| c.items.iter().chain(&c.places).copied())
            .collect();
        let base_only = tree.nodes[page]
            .children
            .iter()
            .filter(|&&n| !panels.contains(&n))
            .filter_map(|&n| {
                let item = &tree.layout.items[n];
                let r = rect(n)?;
                if owned.contains(&item.id) || r.w < 1.0 || r.h < 1.0 {
                    return None;
                }
                let base = match item.kind {
                    ItemKind::Button | ItemKind::Radio | ItemKind::ScrollText => true,
                    ItemKind::StaticText => {
                        item.text.is_some_and(|t| string(ui, t).contains('%'))
                            // The page title (string 18, `BARRACKS`).
                            || item.text == Some(18)
                            || r.y >= row_bottom - 60.0
                    }
                    _ => r.y >= row_bottom - 60.0 && r.x < 1000.0,
                };
                base.then_some(item.id)
            })
            .collect();
        Crew {
            compartments,
            figures,
            hidden,
            base_only,
            // The top right block (observed: date, boat, hull integrity): `Info` and the
            // unnamed text below it (Likely).
            info: find::id(tree, page, "Info"),
            hull: by_id(0x0000_0404),
            cutaway: arrays
                .iter()
                .find(|&&(n, _)| mat(n).starts_with("typ") || mat(n).contains("/typ"))
                .map(|a| a.1),
        }
    }

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let Some(crew) = model.crew.as_ref() else {
            return;
        };
        for &h in self.hidden.iter().chain(&self.base_only) {
            state.set_visible(h, false);
        }
        let mut next_figure = self.figures.iter();
        for c in &self.compartments {
            let m = crew
                .compartments
                .iter()
                .find(|m| m.name.trim().eq_ignore_ascii_case(&c.name));
            for &i in &c.items {
                state.set_visible(i, m.is_some());
            }
            if let Some(b) = c.bar {
                state.set_visible(b, m.is_some());
                state.set_slider(b, m.map_or(0.0, |m| m.efficiency));
            }
            let Some(m) = m else {
                for &p in &c.places {
                    state.set_visible(p, false);
                }
                continue;
            };
            if !c.places.is_empty() {
                // The layout's places: the first ones hold the men, the rest stay empty.
                for (k, &p) in c.places.iter().enumerate() {
                    state.set_visible(p, k < m.crew.len());
                    if let Some(&look) = m.crew.get(k) {
                        state.set_value(p, look);
                    }
                }
                continue;
            }
            // Figures in rows from the leader's slot on, inside the box (our layout:
            // the engine places them at run time).
            let Some((_, fr)) = c.frame else { continue };
            let x0 = fr.x + 9.0 + if c.leader.is_some() { 34.0 } else { 0.0 };
            let (mut x, mut y) = (x0, fr.y + 8.0);
            for &look in &m.crew {
                let Some(&f) = next_figure.next() else { break };
                if x + FIGURE.0 > fr.right() - 4.0 {
                    x = fr.x + 9.0;
                    y += FIGURE.1 + 4.0;
                }
                state.set_visible(f, true);
                state.set_value(f, look);
                state.set_canvas_rect(f, Some(Rect::new(x, y, FIGURE.0, FIGURE.1)));
                x += FIGURE_STEP;
            }
        }
        for &f in next_figure {
            state.set_visible(f, false);
        }
        if let Some(i) = self.info {
            state.set_text(i, format!("{}|{}", crew.date, crew.boat));
        }
        if let Some(h) = self.hull {
            let pct = format!("{:.0}", crew.hull_integrity.clamp(0.0, 1.0) * 100.0);
            let s = string(ui, 589);
            state.set_text(h, s.replacen("%s", &pct, 1));
        }
        if let Some(c) = self.cutaway {
            state.set_value(c, crew.boat_type);
        }
    }
}
