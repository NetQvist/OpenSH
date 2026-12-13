//! The 2D pages besides the optics and the TDC (`documentation/ui/README.md`, "HUD and
//! stations"): captain's log, radio messages, recognition manual and the crew and damage
//! screen. Bound by item names where the layout has them and by the menu string an item
//! shows where it has none (the mods keep both, and the item ids, of these pages).

use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind};

use super::model::{CrewModel, HudModel, LOOK_EMPTY, LOOK_HIGHLIGHT, LOOK_WOUNDED, PageCommand};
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

/// Title string id minus description string id (245 `bridge` → 180 "When surfaced, the
/// watch crew ..."; `notes/content/rules/crew.md`).
const DESCRIPTION_OFFSET: u32 = 65;

/// The description text's left margin in its panel (canvas px; observed 10).
const DESCRIPTION_INSET: f32 = 10.0;

/// One compartment box of the crew screen.
#[derive(Debug, Clone)]
struct Compartment {
    /// Name (the check box's string, lower case).
    name: String,
    /// The title's string (245 `bridge` .. 256 `damage control team`).
    text: u32,
    /// Title check box, its icon, frame and leader seat (shown with the box).
    items: Vec<ItemId>,
    /// The title, icon, bar and leader seat with their layout rects (canvas).
    title: (ItemId, Rect),
    icon: Option<(ItemId, Rect)>,
    bar: Option<(ItemId, Rect)>,
    /// The box frame (canvas rect) the figures stand in; zero wide where the engine
    /// sizes the box (flak, deck casing, stern torpedo).
    frame: Option<(ItemId, Rect)>,
    /// The frame's picture (a dark swatch, stretched over the box).
    frame_image: Option<String>,
    /// The leader's portrait slot.
    leader: Option<(ItemId, Rect)>,
    /// Every portrait seat of the box, left to right (the leader's; the command room's
    /// CE, NO and WP posts).
    seats: Vec<ItemId>,
    /// The places the layout lays out in the box (crew figures), in reading order.
    places: Vec<ItemId>,
}

/// Where a compartment box goes for a crew model (canvas).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxPlace {
    /// The box.
    frame: Rect,
    /// Placed by the engine (the layout's own places do not fit): its items move with
    /// it and its figures flow in rows.
    moved: bool,
}

/// Title strings of the stern compartments sharing the lower row's left part with the
/// stern torpedo room (diesel, electric, stern quarters), of the stern torpedo room and of
/// the command room that ends the share.
const STERN_SHARE: [u32; 3] = [248, 249, 252];
const STERN_TORPEDO: u32 = 253;
const COMMAND_ROOM: u32 = 247;
/// Gap between boxes in a row (canvas px; the layout's boxes are 2 px apart).
const BOX_GAP: f32 = 2.0;
/// Width of a box the engine sizes by its places (flak, deck casing): margin plus one
/// figure step per place (observed on the original's crew page, an agent playing the
/// original stock game: flak 1 place 40 px, deck casing 3 places 80 px; Likely).
const GUN_BOX_MARGIN: f32 = 20.0;
/// First figure's offset in a box without a leader seat (observed 8 px).
const GUN_BOX_INSET: f32 = 8.0;
/// Tints of an occupied seat: the man under the pointer (the layout's highlighted state
/// colour, `CmdStatesColors`) and a dead man (ours).
const SEAT_HIGHLIGHT: [u8; 4] = [0xFF, 0xEE, 0xAA, 0xFF];
const SEAT_DEAD: [u8; 4] = [0xFF, 0x50, 0x50, 0xFF];

/// The seat portraits (`Menu/Data/ofaces/Off0<a><b>_0`, 256 × 64): 32 × 40 cells, read from
/// the pictures (Likely): 0 the man, +1 lit (light frame), 2 framed red (wounded), 4 all
/// red (dead), 6 a blue frame (unused here).
const SEAT_CELL_SIZE: (f32, f32) = (32.0 / 256.0, 40.0 / 64.0);
const SEAT_CELL_WOUNDED: usize = 2;
const SEAT_CELL_DEAD: usize = 4;

/// The portrait strip of a man at sea: one of the data's twelve faces (`a` 1..3 the face,
/// `b` 1..4: brown or blue jacket, without or with the peaked cap; read from the pictures).
/// The simulation's men carry no looks, so the face follows the man's number and officers
/// wear the cap (*our choice*).
fn seat_portrait(man: usize, officer: bool) -> String {
    let face = man % 3 + 1;
    let kind = 1 + usize::from(officer) + 2 * ((man / 3) % 2);
    format!("data/menu/data/ofaces/off0{face}{kind}_0.tga")
}

/// The crop of seat-portrait cell `cell` (fractions of the strip).
fn seat_cell(cell: usize) -> [f32; 4] {
    let (w, h) = SEAT_CELL_SIZE;
    [cell as f32 * w, 0.0, w, h]
}

/// Whether a figure look is an officer's (the sheet's officer cells: 0, 1, 4, 5, 8, 9).
fn is_officer(look: usize) -> bool {
    look < LOOK_EMPTY && look & 2 == 0
}

/// Height of a progress bar the layout parks at zero size (the other bars' 8 px).
const BAR_HEIGHT: f32 = 8.0;

/// One figure place of the crew page for a crew model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    /// The figure item.
    item: ItemId,
    /// The model compartment (index into [`CrewModel::compartments`]).
    compartment: usize,
    /// The man (index into its crew); `None`: an empty place.
    man: Option<usize>,
    /// Where a pool figure goes (canvas); `None` for the layout's own places.
    rect: Option<Rect>,
    /// A portrait seat (the leader's, an officer's post), not a figure.
    seat: bool,
}

/// Crew figure size and spacing (canvas px; the figures are 16x40 cells of the
/// `petsea01` sheet, one sized slot in the layout).
const FIGURE: (f32, f32) = (16.0, 40.0);
/// Figure step in a row (observed 20 px on the original's crew page).
const FIGURE_STEP: f32 = 20.0;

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
    /// A layout's hull-integrity ring (GWX: a paper mask over the hull text with a ring cut
    /// out of it, item `0x…0406`); with it the hull text shows the ring's colour band
    /// ([`hull_ring_colour`]).
    ring: Option<ItemId>,
    cutaway: Option<ItemId>,
    /// The page's dark panels (`bb00` swatches: boxes, the team's panel, the panels
    /// below the row) with their picture, stretched over the item.
    swatches: Vec<(ItemId, String)>,
    /// The panel text below the row that shows a compartment's title and description,
    /// with its rect (canvas): the panel's first scroll text, widened over the second and
    /// moved in by [`DESCRIPTION_INSET`] (*guess*, fitted to the owner's screenshots,
    /// 2026-12-13: the text starts 10 px in and wraps as there).
    description: Option<(ItemId, Rect)>,
}

/// The hull-integrity ring's colour (GWX's later edition, mod-pack documentation): grey
/// from 90 %, yellow from 60 %, red below. The shades are our choice.
pub fn hull_ring_colour(integrity: f32) -> [u8; 4] {
    let pct = (integrity.clamp(0.0, 1.0) * 100.0).round();
    if pct >= 90.0 {
        [170, 170, 170, 255]
    } else if pct >= 60.0 {
        [230, 200, 40, 255]
    } else {
        [210, 40, 30, 255]
    }
}

impl Crew {
    pub fn bind(ui: &Ui, page: NodeIndex) -> Crew {
        let tree = &ui.tree;
        let items = |kind| of_kind(tree, page, kind);
        let rect = |n: NodeIndex| tree.nodes[n].rect;
        let bars = items(ItemKind::ProgressBar);
        let frames: Vec<(NodeIndex, ItemId)> = items(ItemKind::StaticBitmap);
        let mut compartments = Vec::new();
        let mat_of = |n: NodeIndex| {
            tree.layout.items[n]
                .materials
                .first()
                .and_then(|m| m.as_ref())
                .map(|m| m.path.clone())
        };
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
            // Bars the engine places are parked at zero size: the bar listed just before
            // the title.
            let bar = bars
                .iter()
                .filter_map(|&(b, bid)| Some((rect(b)?, bid)))
                .filter(|(r, _)| r.y > cr.y && r.y < cr.y + 40.0 && (r.x - cr.x).abs() < 30.0)
                .min_by(|a, b| a.0.y.total_cmp(&b.0.y))
                .or_else(|| {
                    let parent = tree.nodes[n].parent?;
                    let siblings = &tree.nodes[parent].children;
                    let k = siblings.iter().position(|&c| c == n)?;
                    let b = *siblings.get(k.checked_sub(1)?)?;
                    (tree.layout.items[b].kind == ItemKind::ProgressBar)
                        .then(|| Some((rect(b)?, tree.layout.items[b].id)))
                        .flatten()
                });
            let left = bar.filter(|b| b.0.w >= 1.0).map_or(cr.x - 23.0, |b| b.0.x);
            let icon = frames
                .iter()
                .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                .find(|(r, _)| (r.x - left).abs() < 1.0 && (r.y - cr.y).abs() < 8.0 && r.w < 30.0)
                .map(|(r, fid)| (fid, r));
            // The frame: a box below the title at its left edge; zero wide where the
            // engine sizes it.
            let frame = frames
                .iter()
                .filter_map(|&(f, fid)| Some((rect(f)?, fid, f)))
                .find(|(r, _, _)| {
                    (r.x - left).abs() < 1.0
                        && r.y > cr.y + 20.0
                        && (r.w > 60.0 || (r.w < 1.0 && r.h >= 40.0))
                })
                .map(|(r, fid, f)| (fid, r, f));
            let frame_image = frame.and_then(|f| mat_of(f.2));
            let frame = frame.map(|(fid, r, _)| (fid, r));
            let mut seats: Vec<(ItemId, Rect)> = frame
                .filter(|f| f.1.w >= 1.0)
                .map(|(_, fr)| {
                    frames
                        .iter()
                        .filter_map(|&(f, fid)| Some((rect(f)?, fid)))
                        .filter(|(r, _)| {
                            (r.w - 32.0).abs() < 1.0
                                && (r.h - 40.0).abs() < 1.0
                                && fr.contains(r.x + 1.0, r.y + 1.0)
                        })
                        .map(|(r, fid)| (fid, r))
                        .collect()
                })
                .unwrap_or_default();
            seats.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
            seats.dedup_by_key(|s| s.0);
            let leader = seats.first().copied();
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
            own.extend(icon.map(|i| i.0));
            own.extend(frame.map(|f| f.0));
            own.extend(seats.iter().map(|l| l.0));
            compartments.push(Compartment {
                name: string(ui, text).to_ascii_lowercase(),
                text,
                items: own,
                title: (id, cr),
                icon,
                bar: bar.map(|(r, b)| (b, r)),
                frame,
                frame_image,
                leader,
                seats: seats.iter().map(|s| s.0).collect(),
                places: places.into_iter().map(|p| p.1).collect(),
            });
        }
        // A lower-row box the engine places (the stern torpedo room) takes the leader
        // seat the layout parks off the page: the last one no box holds (Likely: the
        // seats follow the boxes in the layout's id order, the stern torpedo room's
        // after the stern quarters').
        let claimed: Vec<ItemId> = compartments
            .iter()
            .flat_map(|c| c.seats.iter().copied())
            .collect();
        let mut parked_seats: Vec<(ItemId, Rect)> = frames
            .iter()
            .filter_map(|&(f, fid)| Some((rect(f)?, fid, f)))
            .filter(|(r, fid, f)| {
                (r.w - 32.0).abs() < 1.0
                    && (r.h - 40.0).abs() < 1.0
                    && !claimed.contains(fid)
                    && mat_of(*f).is_some_and(|m| m.to_ascii_lowercase().contains("off_sh"))
                    && !compartments.iter().any(|c| {
                        c.frame
                            .is_some_and(|(_, fr)| fr.contains(r.x + 1.0, r.y + 1.0))
                    })
            })
            .map(|(r, fid, _)| (fid, r))
            .collect();
        parked_seats.sort_by_key(|s| s.0.0);
        for c in compartments.iter_mut() {
            if c.leader.is_none() && c.frame.is_some_and(|f| f.1.w < 1.0 && f.1.h >= 100.0) {
                c.leader = parked_seats.pop();
                c.items.extend(c.leader.map(|l| l.0));
                c.seats.extend(c.leader.map(|l| l.0));
            }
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
            .filter_map(|c| c.frame.filter(|f| f.1.w >= 1.0).map(|f| f.1.bottom()))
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
        // The description panel: the scroll texts below the row, left to right.
        let mut scrolls: Vec<(ItemId, Rect)> = of_kind(tree, page, ItemKind::ScrollText)
            .into_iter()
            .filter_map(|(n, id)| Some((id, rect(n)?)))
            .filter(|(_, r)| r.y >= row_bottom - 60.0 && r.w >= 1.0)
            .collect();
        scrolls.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        let description = scrolls.first().map(|&(id, r)| {
            let right = scrolls
                .get(1)
                .filter(|s| (s.1.y - r.y).abs() < 1.0)
                .map_or(r.right(), |s| s.1.right());
            (
                id,
                Rect {
                    x: r.x + DESCRIPTION_INSET,
                    w: right - r.x,
                    ..r
                },
            )
        });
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
                        // Format texts (the whole string: the crew counts' `TOTAL
                        // CREW;Sailors: %02d ...` shows its part before `;` unfilled).
                        item.text.is_some_and(|t| ui.strings.get(t).is_some_and(|s| s.contains('%')))
                            // The page title (string 18, `BARRACKS`) and the counts'
                            // header (89, `Min Max Crt`; observed absent at sea).
                            || item.text == Some(18)
                            || item.text == Some(89)
                            || r.y >= row_bottom - 60.0
                    }
                    _ => r.y >= row_bottom - 60.0 && r.x < 1000.0,
                };
                base.then_some(item.id)
            })
            .collect();
        Crew {
            description,
            compartments,
            figures,
            hidden,
            base_only,
            // The top right block (observed: date, boat, hull integrity): `Info` and the
            // unnamed text below it (Likely).
            info: find::id(tree, page, "Info"),
            hull: by_id(0x0000_0404),
            ring: by_id(0x0000_0406),
            swatches: of_kind(tree, page, ItemKind::StaticBitmap)
                .into_iter()
                .filter_map(|(n, id)| {
                    let path = mat_of(n)?;
                    let file = path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    (file.starts_with("bb00") && rect(n).is_some_and(|r| r.w >= 1.0))
                        .then_some((id, path))
                })
                .collect(),
            cutaway: arrays
                .iter()
                .find(|&&(n, _)| mat(n).starts_with("typ") || mat(n).contains("/typ"))
                .map(|a| a.1),
        }
    }

    /// The model compartment shown by box `c` (index into [`CrewModel::compartments`]).
    fn model_of(crew: &CrewModel, c: &Compartment) -> Option<usize> {
        crew.compartments
            .iter()
            .position(|m| m.name.trim().eq_ignore_ascii_case(&c.name))
    }

    /// Where each box goes for `crew` (`None`: the boat has no such compartment or the
    /// layout no frame). The layout lays the boxes out for a boat without a stern torpedo
    /// room and parks the boxes the engine sizes at zero width: with a stern torpedo room
    /// the stern compartments share the lower row's left part with it in equal boxes
    /// (stern torpedo first; observed on a Type VIIC by an agent playing the original
    /// stock game); the flak and deck casing boxes are as wide as their places.
    fn boxes(&self, crew: &CrewModel) -> Vec<Option<BoxPlace>> {
        let present = |c: &Compartment| Self::model_of(crew, c);
        let mut out: Vec<Option<BoxPlace>> = self
            .compartments
            .iter()
            .map(|c| {
                let m = &crew.compartments[present(c)?];
                let (_, fr) = c.frame?;
                if fr.w >= 1.0 {
                    return Some(BoxPlace {
                        frame: fr,
                        moved: false,
                    });
                }
                if fr.h >= 100.0 {
                    // Placed with the row below.
                    return None;
                }
                let n = m.crew.len().max(m.capacity);
                Some(BoxPlace {
                    frame: Rect::new(fr.x, fr.y, GUN_BOX_MARGIN + FIGURE_STEP * n as f32, fr.h),
                    moved: true,
                })
            })
            .collect();
        let find = |text: u32| self.compartments.iter().position(|c| c.text == text);
        let (Some(st), Some(cmd)) = (find(STERN_TORPEDO), find(COMMAND_ROOM)) else {
            return out;
        };
        let c = &self.compartments[st];
        let (Some(_), Some((_, fr))) = (present(c), c.frame) else {
            return out;
        };
        let Some(end) = out[cmd].map(|b| b.frame.x - BOX_GAP) else {
            return out;
        };
        let mut share: Vec<usize> = STERN_SHARE
            .iter()
            .filter_map(|&t| find(t))
            .filter(|&i| out[i].is_some_and(|b| !b.moved))
            .collect();
        let Some(row) = share.first().and_then(|&i| out[i]).map(|b| b.frame) else {
            return out;
        };
        share.sort_by(|&a, &b| {
            let x = |i: usize| out[i].map_or(0.0, |b| b.frame.x);
            x(a).total_cmp(&x(b))
        });
        share.insert(0, st);
        let k = share.len() as f32;
        let w = (end - fr.x - BOX_GAP * (k - 1.0)) / k;
        for (j, &i) in share.iter().enumerate() {
            out[i] = Some(BoxPlace {
                frame: Rect::new(fr.x + j as f32 * (w + BOX_GAP), row.y, w, row.h),
                moved: true,
            });
        }
        out
    }

    /// Where every figure of the page goes for `crew`: the layout's places of a box (men
    /// first, then empty places up to the box's capacity) or, for boxes the engine places
    /// and boxes without places, figures in rows from the leader's seat on (the box's own
    /// places first, then the parked pool, then places other boxes leave unused).
    fn slots(&self, crew: &CrewModel) -> Vec<Slot> {
        let boxes = self.boxes(crew);
        let mut out = Vec::new();
        let mut flow = Vec::new();
        let mut used: Vec<ItemId> = Vec::new();
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let (Some(mi), Some(b)) = (Self::model_of(crew, c), b) else {
                continue;
            };
            let m = &crew.compartments[mi];
            // The seats take the leaders (officers first: the figure sheet's officer
            // looks), the small places the rest up to the box's capacity less the seats
            // (observed: a leader seat or the officers' posts and small places).
            let mut order: Vec<usize> = (0..m.crew.len()).collect();
            order.sort_by_key(|&k| !is_officer(m.crew[k]));
            let seated = order.len().min(c.seats.len());
            for (&seat, &k) in c.seats.iter().zip(&order) {
                out.push(Slot {
                    item: seat,
                    compartment: mi,
                    man: Some(k),
                    rect: None,
                    seat: true,
                });
            }
            let mut rest: Vec<usize> = order[seated..].to_vec();
            rest.sort_unstable();
            let places = m.capacity.saturating_sub(c.seats.len());
            let count = rest.len().max(places);
            let men: Vec<Option<usize>> = (0..count).map(|j| rest.get(j).copied()).collect();
            if !c.places.is_empty() && !b.moved {
                for (&p, &man) in c.places.iter().zip(&men) {
                    used.push(p);
                    out.push(Slot {
                        item: p,
                        compartment: mi,
                        man,
                        rect: None,
                        seat: false,
                    });
                }
                continue;
            }
            flow.push((c, mi, b.frame, men));
        }
        let mut spare: Vec<ItemId> = self
            .figures
            .iter()
            .copied()
            .chain(
                self.compartments
                    .iter()
                    .flat_map(|c| c.places.iter().copied())
                    .filter(|p| !used.contains(p)),
            )
            .collect();
        for (c, mi, fr, men) in flow {
            // Figures in rows from the leader's seat on, inside the box (the engine
            // places them at run time).
            let x0 = fr.x
                + if c.leader.is_some() {
                    9.0 + 34.0
                } else {
                    GUN_BOX_INSET
                };
            let first = if c.leader.is_some() {
                9.0
            } else {
                GUN_BOX_INSET
            };
            let (mut x, mut y) = (x0, fr.y + 8.0);
            for man in men {
                let own = c.places.iter().position(|p| spare.contains(p));
                let Some(f) = own
                    .map(|i| c.places[i])
                    .or_else(|| (!spare.is_empty()).then(|| spare[0]))
                else {
                    break;
                };
                spare.retain(|&s| s != f);
                if x + FIGURE.0 > fr.right() - 4.0 {
                    x = fr.x + first;
                    y += FIGURE.1 + 4.0;
                }
                out.push(Slot {
                    item: f,
                    compartment: mi,
                    man,
                    rect: Some(Rect::new(x, y, FIGURE.0, FIGURE.1)),
                    seat: false,
                });
                x += FIGURE_STEP;
            }
        }
        out
    }

    /// The man shown by item `item` (index into [`CrewModel`] compartment `.0`'s crew).
    pub fn man_at(&self, crew: &CrewModel, item: ItemId) -> Option<(usize, usize)> {
        self.slots(crew)
            .into_iter()
            .find(|s| s.item == item)
            .and_then(|s| Some((s.compartment, s.man?)))
    }

    /// The boxes shown for `crew`: (model compartment, frame item).
    pub fn frames(&self, crew: &CrewModel) -> Vec<(usize, ItemId)> {
        self.compartments
            .iter()
            .zip(self.boxes(crew))
            .filter_map(|(c, b)| Some((Self::model_of(crew, c)?, b.and(c.frame)?.0)))
            .collect()
    }

    /// The model compartment whose box holds item `item` (its title, bar, frame, leader
    /// seat or a figure in it).
    /// The description panel's text item.
    pub fn description(&self) -> Option<ItemId> {
        self.description.map(|d| d.0)
    }

    /// The model compartment whose title is item `item`.
    pub fn title_at(&self, crew: &CrewModel, item: ItemId) -> Option<usize> {
        let c = self.compartments.iter().find(|c| c.title.0 == item)?;
        Self::model_of(crew, c)
    }

    pub fn compartment_at(&self, crew: &CrewModel, item: ItemId) -> Option<usize> {
        if let Some(s) = self.slots(crew).into_iter().find(|s| s.item == item) {
            return Some(s.compartment);
        }
        let c = self
            .compartments
            .iter()
            .find(|c| c.items.contains(&item) || c.bar.is_some_and(|b| b.0 == item))?;
        Self::model_of(crew, c)
    }

    /// Moves a box's title, icon, bar, frame and leader seat where [`Crew::boxes`]
    /// puts it (back to the layout when it is not moved) and stretches the frame's dark
    /// swatch over it (the layout's `No stretch` frames are 2x2 texels; observed: dark
    /// boxes).
    fn place_box(&self, state: &mut UiState, c: &Compartment, b: Option<BoxPlace>) {
        let mut items: Vec<ItemId> = vec![c.title.0];
        items.extend(c.icon.map(|i| i.0));
        items.extend(c.bar.map(|i| i.0));
        items.extend(c.frame.map(|i| i.0));
        items.extend(c.leader.map(|i| i.0));
        for i in items {
            state.set_canvas_rect(i, None);
        }
        let Some((fid, fr)) = c.frame else { return };
        state.set_image(fid, c.frame_image.clone());
        let Some(b) = b.filter(|b| b.moved) else {
            return;
        };
        let to = b.frame;
        state.set_canvas_rect(fid, Some(to));
        // A box the layout parks off the page takes its offsets from a placed box of
        // the row (the diesel engines' first); a laid-out box moves sideways.
        let reference = if fr.w >= 1.0 {
            Some((
                fr,
                c.title.1,
                c.icon.map(|i| i.1),
                c.bar.map(|i| i.1),
                c.leader.map(|i| i.1),
            ))
        } else {
            self.compartments
                .iter()
                .filter(|o| STERN_SHARE.contains(&o.text))
                .find_map(|o| {
                    let (_, of) = o.frame.filter(|f| f.1.w >= 1.0 && f.1.h >= 100.0)?;
                    Some((
                        of,
                        o.title.1,
                        o.icon.map(|i| i.1),
                        o.bar.map(|i| i.1),
                        o.leader.map(|i| i.1),
                    ))
                })
        };
        let moved =
            |r: Rect, from: Rect| Rect::new(to.x + r.x - from.x, to.y + r.y - from.y, r.w, r.h);
        match reference {
            // A gun box: its title and icon stay; the bar runs over the box.
            _ if fr.h < 100.0 => {
                if let Some((bar, r)) = c.bar {
                    let h = if r.h >= 1.0 { r.h } else { BAR_HEIGHT };
                    state.set_canvas_rect(bar, Some(Rect::new(to.x, r.y, to.w, h)));
                }
            }
            Some((rf, title, icon, bar, leader)) => {
                state.set_canvas_rect(
                    c.title.0,
                    Some(Rect::new(
                        to.x + title.x - rf.x,
                        to.y + title.y - rf.y,
                        c.title.1.w,
                        c.title.1.h,
                    )),
                );
                if let (Some((id, own)), Some(r)) = (c.icon, icon) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
                if let (Some((id, _)), Some(r)) = (c.bar, bar) {
                    let r = moved(r, rf);
                    state.set_canvas_rect(id, Some(Rect::new(to.x, r.y, to.w, r.h)));
                }
                if let (Some((id, own)), Some(r)) = (c.leader, leader) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
            }
            None => {}
        }
    }

    /// Shows the crew at sea; `highlight` is the man under the pointer or being dragged
    /// ((compartment, man) as [`Crew::man_at`] gives).
    pub fn update(
        &self,
        ui: &Ui,
        state: &mut UiState,
        model: &HudModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
    ) {
        let Some(crew) = model.crew.as_ref() else {
            return;
        };
        self.show(ui, state, crew, highlight, info, true);
    }

    /// The portrait seats shown for `crew`: (seat item, model compartment, man).
    pub fn seats(&self, crew: &CrewModel) -> Vec<(ItemId, usize, usize)> {
        self.slots(crew)
            .into_iter()
            .filter(|s| s.seat)
            .filter_map(|s| Some((s.item, s.compartment, s.man?)))
            .collect()
    }

    /// Shows `crew` on the page: at sea ([`Crew::update`]) the base's items are hidden and
    /// the panel below the row describes compartment `info`; in base (the barracks,
    /// `screens::career_desk`) the base's items stay and the panel is left alone.
    pub fn show(
        &self,
        ui: &Ui,
        state: &mut UiState,
        crew: &CrewModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
        at_sea: bool,
    ) {
        for &h in &self.hidden {
            state.set_visible(h, false);
        }
        if at_sea {
            for &h in &self.base_only {
                state.set_visible(h, false);
            }
        }
        // The panel below the row: the title and description (strings 180.., in the
        // titles' order 245..) of the compartment last under the pointer.
        if let Some((d, r)) = self.description.filter(|_| at_sea) {
            let shown = info.and_then(|k| {
                self.compartments
                    .iter()
                    .find(|c| Self::model_of(crew, c) == Some(k))
            });
            state.set_visible(d, shown.is_some());
            if let Some(c) = shown {
                state.set_canvas_rect(d, Some(r));
                let text = ui.strings.get(c.text - DESCRIPTION_OFFSET).unwrap_or("");
                state.set_text(d, format!("{}||{}", string(ui, c.text), text.trim_end()));
            }
        }
        // The layout's `No stretch` dark swatches are 2x2 texels: stretched over their
        // items (observed: dark boxes and panels).
        for (id, path) in &self.swatches {
            state.set_image(*id, Some(path.clone()));
        }
        let boxes = self.boxes(crew);
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let m = Self::model_of(crew, c).map(|i| &crew.compartments[i]);
            let shown = m.is_some() && b.is_some();
            for &i in &c.items {
                state.set_visible(i, shown);
            }
            if let Some((bar, _)) = c.bar {
                state.set_visible(bar, shown);
                state.set_slider(bar, m.map_or(0.0, |m| m.efficiency));
            }
            for &p in &c.places {
                state.set_visible(p, false);
            }
            self.place_box(state, c, *b);
        }
        for &f in &self.figures {
            state.set_visible(f, false);
        }
        for &s in self.compartments.iter().flat_map(|c| &c.seats) {
            state.set_tint(s, None);
            if at_sea {
                state.set_image(s, None);
                state.set_image_crop(s, None);
            }
        }
        for slot in self.slots(crew) {
            let m = &crew.compartments[slot.compartment];
            if slot.seat && at_sea {
                // At sea the man's portrait: a cell of the data's portrait strips, lit
                // under the pointer, framed red when wounded, all red when dead.
                let k = slot.man.unwrap_or(0);
                let look = m.crew.get(k).copied().unwrap_or(LOOK_EMPTY);
                let id = m.members.get(k).map_or(k, |&i| usize::from(i));
                let cell = if m.dead.get(k).copied().unwrap_or(false) {
                    SEAT_CELL_DEAD
                } else if look < LOOK_EMPTY && look & LOOK_WOUNDED != 0 {
                    SEAT_CELL_WOUNDED
                } else {
                    0
                } + usize::from(highlight == Some((slot.compartment, k)));
                state.set_image(slot.item, Some(seat_portrait(id, is_officer(look))));
                state.set_image_crop(slot.item, Some(seat_cell(cell)));
                continue;
            }
            if slot.seat {
                // The seat's silhouette stays; the man under the pointer lights it, a dead
                // one shows red.
                let k = slot.man.unwrap_or(0);
                let tint = if highlight == Some((slot.compartment, k)) {
                    Some(SEAT_HIGHLIGHT)
                } else if m.dead.get(k).copied().unwrap_or(false) {
                    Some(SEAT_DEAD)
                } else {
                    None
                };
                state.set_tint(slot.item, tint);
                continue;
            }
            let look = match slot.man {
                Some(k) => {
                    let lit = highlight == Some((slot.compartment, k));
                    m.crew[k] + if lit { LOOK_HIGHLIGHT } else { 0 }
                }
                None => LOOK_EMPTY,
            };
            state.set_visible(slot.item, true);
            state.set_value(slot.item, look);
            state.set_canvas_rect(slot.item, slot.rect);
        }
        if let Some(i) = self.info {
            state.set_text(i, format!("{}|{}", crew.date, crew.boat));
        }
        if let Some(h) = self.hull {
            let pct = format!("{:.0}", crew.hull_integrity.clamp(0.0, 1.0) * 100.0);
            let s = string(ui, 589);
            state.set_text(h, s.replacen("%s", &pct, 1));
            let band = self
                .ring
                .map(|_| (0, hull_ring_colour(crew.hull_integrity)));
            state.set_text_highlight(h, band);
        }
        if let Some(c) = self.cutaway {
            state.set_value(c, crew.boat_type);
        }
    }
}
