//! The weapons screen (`Page torpedo`; key `I` in the command room, or the weapons
//! officer's menu): the boat's side view, the tubes with their lamps, the bow and stern
//! room reserves and the external containers, each slot showing its torpedo type's picture
//! (`tmstor00.tga`, one cell per `[TORPEDO_TYPEn]` index), the "Auto Loading" tick, and a
//! torpedo's card (menu string 622 + the type: name, propulsion, speeds, ranges, guidance,
//! note) after a click on it. Observed by an agent playing the original stock game
//! (2026-12-12, `notes/observed/ui/stations.md`, "Weapons screen").
//!
//! Slot names (stock, OAE and GWX keep them): bow tubes `Torpedo4_1..6`, bow reserve
//! `Torpedo6_1..17` (three columns of six from the right), stern tubes `Torpedo3`,
//! `Torpedo3_1`, stern reserve `Torpedo5`, `Torpedo5_1`, external containers stern group
//! `Torpedo1`, `Torpedo1_1..3` and bow group `Torpedo2`, `Torpedo2_1..7`; each with its
//! `BackTorpedo…` plate. Lamps `Tube I..VI` in the bow group, `Tube I..II` in the stern
//! group (cells grey, red, green as on the optics' panels).
//!
//! The bow room's extra places (`ForeResExtra`) are drawn on red plates in the row beside
//! the layout's "Extra Reserves" label (string 621; slots `Torpedo6_6`, `Torpedo6_12`), the
//! normal reserve places in the other slots in order. The original draws them among the
//! normal ones, so they can look like normal reserves (observed by an agent playing the
//! original stock game, 2026-12-12); OpenSH deliberately follows the layout's group.
//!
//! The "Auto Loading" tick switches the reloads; a torpedo dragged onto another place
//! sends [`PageCommand::MoveTorpedo`] (the simulation decides; a refused move springs
//! back). While dragging, the torpedo's picture follows the pointer.

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::model::{HudModel, PageCommand, TubeLamp, WeaponsModel};
use super::{Hot, find};
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, UiTree};

/// Which slot list of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponGroup {
    /// Bow tubes.
    ForeTubes,
    /// Stern tubes.
    AftTubes,
    /// Bow room reserve.
    ForeReserve,
    /// Stern room reserve.
    AftReserve,
    /// External containers, bow group.
    ForeExternal,
    /// External containers, stern group.
    AftExternal,
}

/// Bow reserve slots (0-based `Torpedo6_n` − 1) of the "Extra Reserves" row: the outer
/// row of the two full columns, beside the layout's label (string 621).
const EXTRA_SLOTS: [usize; 2] = [5, 11];

/// The tint of an empty place's picture: drawn clear, still a drop target.
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// Plate colour of the bow room's extra places (*ours*: a dull red; the layout's plates
/// are grey `0x585858`, the original paints these red at run time).
const EXTRA_PLATE: [u8; 4] = [0x8C, 0x2A, 0x24, 0xFE];

impl WeaponGroup {
    /// The store place shown in screen slot `slot` of this group (`None`: no place there).
    pub fn place(self, w: &WeaponsModel, slot: usize) -> Option<usize> {
        let place = match self {
            WeaponGroup::ForeReserve => {
                let intern = w.fore_reserve.len().saturating_sub(w.fore_extra);
                let row = &EXTRA_SLOTS[..w.fore_extra.min(EXTRA_SLOTS.len())];
                match row.iter().position(|&s| s == slot) {
                    Some(e) => intern + e,
                    None => {
                        let q = slot - row.iter().filter(|&&s| s < slot).count();
                        // More extra places than the row holds: they follow the normal ones.
                        if q < intern { q } else { q + row.len() }
                    }
                }
            }
            _ => slot,
        };
        (place < self.places(w)).then_some(place)
    }

    /// Whether screen slot `slot` holds one of the bow room's extra places.
    pub fn extra(self, w: &WeaponsModel, slot: usize) -> bool {
        self == WeaponGroup::ForeReserve
            && self
                .place(w, slot)
                .is_some_and(|p| p + w.fore_extra >= w.fore_reserve.len())
    }

    /// The torpedo type in screen slot `slot` of this group, if any.
    pub fn torpedo(self, w: &WeaponsModel, slot: usize) -> Option<u8> {
        let i = self.place(w, slot)?;
        match self {
            WeaponGroup::ForeTubes => w.fore_tubes.get(i).and_then(|t| t.torpedo),
            WeaponGroup::AftTubes => w.aft_tubes.get(i).and_then(|t| t.torpedo),
            WeaponGroup::ForeReserve => w.fore_reserve.get(i).copied().flatten(),
            WeaponGroup::AftReserve => w.aft_reserve.get(i).copied().flatten(),
            WeaponGroup::ForeExternal => w.fore_external.get(i).copied().flatten(),
            WeaponGroup::AftExternal => w.aft_external.get(i).copied().flatten(),
        }
    }

    /// Places the boat has in this group.
    fn places(self, w: &WeaponsModel) -> usize {
        match self {
            WeaponGroup::ForeTubes => w.fore_tubes.len(),
            WeaponGroup::AftTubes => w.aft_tubes.len(),
            WeaponGroup::ForeReserve => w.fore_reserve.len(),
            WeaponGroup::AftReserve => w.aft_reserve.len(),
            WeaponGroup::ForeExternal => w.fore_external.len(),
            WeaponGroup::AftExternal => w.aft_external.len(),
        }
    }
}

/// One slot: the torpedo picture and its plate.
#[derive(Debug, Clone, Copy)]
struct Slot {
    pict: ItemId,
    back: Option<ItemId>,
}

/// The weapons page's items.
#[derive(Debug, Default)]
pub(crate) struct WeaponsPage {
    pub page: Option<NodeIndex>,
    auto_loading: Option<ItemId>,
    submarine: Option<ItemId>,
    groups: Vec<(WeaponGroup, Vec<Slot>)>,
    fore_lamps: Vec<ItemId>,
    aft_lamps: Vec<ItemId>,
    description: Option<ItemId>,
    desc_text: Option<ItemId>,
    desc_pict: Option<ItemId>,
    /// Drag-and-drop helpers and the gun-slot markers, hidden (the dragged torpedo's own
    /// picture follows the pointer instead).
    hidden: Vec<ItemId>,
}

/// Number of picture cells of `tmstor00.tga` before the shadow cell, for an item without
/// materials (the layout's torpedo pictures list `Materials=14`: 13 pictures and the shadow,
/// read by [`picture_cells`]).
const PICTURE_CELLS: u8 = 13;

/// The picture cells of a torpedo picture item: its materials less the shadow cell.
fn picture_cells(ui: &Ui, id: ItemId) -> u8 {
    ui.tree
        .node(id)
        .and_then(|n| ui.tree.layout.items.get(n))
        .map(|item| item.materials.len().saturating_sub(1))
        .filter(|&n| n > 0)
        .map_or(PICTURE_CELLS, |n| n.min(usize::from(u8::MAX)) as u8)
}

/// Menu string of the card of torpedo type 0 (`622=T I (G7a)||Propulsion: ...`).
const CARD_STRING: u32 = 622;

/// The name of torpedo type `t`: its card's title (the menu string's first line, `T I
/// (G7a)`), if the strings have it.
pub(crate) fn torpedo_name(ui: &Ui, t: u8) -> Option<&str> {
    let s = ui.strings.get(CARD_STRING + u32::from(t))?;
    let name = s.split("||").next()?.trim();
    (!name.is_empty()).then_some(name)
}

/// Roman numerals of the lamps.
const ROMAN: [&str; 6] = ["I", "II", "III", "IV", "V", "VI"];

impl WeaponsPage {
    /// Binds the page `Page torpedo` (if the layout has it).
    pub fn bind(tree: &UiTree, hot: &mut HashMap<ItemId, Hot>) -> WeaponsPage {
        let Some(page) = tree.find_page("Page torpedo") else {
            return WeaponsPage::default();
        };
        let f = |n: &str| find::id(tree, page, n);
        let group = |name: &str| find::node(tree, page, name);
        let slots = |under: Option<NodeIndex>, names: &[String]| -> Vec<Slot> {
            let Some(g) = under else {
                return Vec::new();
            };
            names
                .iter()
                .map_while(|n| {
                    Some(Slot {
                        pict: find::id(tree, g, n)?,
                        back: find::id(tree, g, &format!("Back{n}")),
                    })
                })
                .collect()
        };
        let series = |base: &str, first_plain: bool, n: usize| -> Vec<String> {
            (0..n)
                .map(|i| match (first_plain, i) {
                    (true, 0) => base.to_string(),
                    (true, i) => format!("{base}_{i}"),
                    (false, i) => format!("{base}_{}", i + 1),
                })
                .collect()
        };
        let fore = group("ForeTorpedo");
        let aft = group("AftTorpedo");
        let ext = group("ExternTorpedo");
        let groups = vec![
            (
                WeaponGroup::ForeTubes,
                slots(fore, &series("Torpedo4", false, 6)),
            ),
            (
                WeaponGroup::ForeReserve,
                slots(fore, &series("Torpedo6", false, 17)),
            ),
            (
                WeaponGroup::AftTubes,
                slots(aft, &series("Torpedo3", true, 2)),
            ),
            (
                WeaponGroup::AftReserve,
                slots(aft, &series("Torpedo5", true, 2)),
            ),
            (
                WeaponGroup::AftExternal,
                slots(ext, &series("Torpedo1", true, 4)),
            ),
            (
                WeaponGroup::ForeExternal,
                slots(ext, &series("Torpedo2", true, 8)),
            ),
        ];
        for (g, list) in &groups {
            for (i, s) in list.iter().enumerate() {
                hot.insert(s.pict, Hot::Weapon(*g, i as u8));
                if let Some(b) = s.back {
                    hot.insert(b, Hot::Weapon(*g, i as u8));
                }
            }
        }
        let lamps = |under: Option<NodeIndex>, n: usize| -> Vec<ItemId> {
            under.map_or_else(Vec::new, |g| {
                ROMAN[..n]
                    .iter()
                    .map_while(|r| find::id(tree, g, &format!("Tube {r}")))
                    .collect()
            })
        };
        if let Some(a) = f("AutoLoading") {
            hot.insert(a, Hot::Page(PageCommand::ToggleAutoLoading));
        }
        let description = group("Description");
        let hidden = [
            "Sel", "Sel1", "Shadow", "S01", "S02", "S03", "A01", "A02", "M01", "CT",
        ]
        .iter()
        .filter_map(|n| f(n))
        .collect();
        WeaponsPage {
            page: Some(page),
            auto_loading: f("AutoLoading"),
            submarine: f("Submarine"),
            groups,
            fore_lamps: lamps(fore, 6),
            aft_lamps: lamps(aft, 2),
            description: description.map(|d| tree.layout.items[d].id),
            desc_text: description.and_then(|d| find::id(tree, d, "TorpDesc")),
            desc_pict: description.and_then(|d| find::id(tree, d, "TorpedoPict")),
            hidden,
        }
    }

    /// The torpedo picture of a screen slot.
    pub fn pict(&self, group: WeaponGroup, slot: usize) -> Option<ItemId> {
        self.groups
            .iter()
            .find(|(g, _)| *g == group)
            .and_then(|(_, s)| s.get(slot))
            .map(|s| s.pict)
    }

    /// Shows the boat's slots and the card.
    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let Some(w) = model.weapons.as_ref() else {
            return;
        };
        for &h in &self.hidden {
            state.set_visible(h, false);
        }
        if let Some(a) = self.auto_loading {
            state.set_selected(a, w.auto_loading);
        }
        if let Some(s) = self.submarine {
            state.set_value(s, w.boat_type.min(3));
        }
        for (g, slots) in &self.groups {
            for (i, s) in slots.iter().enumerate() {
                let torpedo = g.torpedo(w, i);
                // An empty place keeps its picture, drawn clear, as a drop target: some
                // layouts (OAE) have no plates under the pictures.
                state.set_visible(s.pict, torpedo.is_some() || g.place(w, i).is_some());
                state.set_tint(s.pict, torpedo.is_none().then_some(CLEAR));
                if let Some(t) = torpedo {
                    let cells = picture_cells(ui, s.pict);
                    state.set_value(s.pict, usize::from(t.min(cells - 1)));
                }
                if let Some(b) = s.back {
                    state.set_visible(b, g.place(w, i).is_some());
                    state.set_tint(b, g.extra(w, i).then_some(EXTRA_PLATE));
                }
            }
        }
        for (lamps, tubes) in [
            (&self.fore_lamps, &w.fore_tubes),
            (&self.aft_lamps, &w.aft_tubes),
        ] {
            for (i, &l) in lamps.iter().enumerate() {
                let tube = tubes.get(i);
                state.set_visible(l, tube.is_some());
                state.set_value(
                    l,
                    match tube.map(|t| t.lamp) {
                        Some(TubeLamp::Ready) => 2,
                        Some(TubeLamp::Loading) => 1,
                        _ => 0,
                    },
                );
            }
        }
        if let Some(d) = self.description {
            state.set_visible(d, w.card.is_some());
        }
        if let Some(t) = w.card {
            if let Some(id) = self.desc_text {
                let text = ui
                    .strings
                    .get(CARD_STRING + u32::from(t))
                    .unwrap_or("")
                    .to_string();
                state.set_text(id, text);
            }
            if let Some(p) = self.desc_pict {
                let cells = picture_cells(ui, p);
                state.set_value(p, usize::from(t.min(cells - 1)));
            }
        }
    }
}
