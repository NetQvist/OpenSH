//! The weapons screen (`Page torpedo`; key `I` in the command room, or the weapons
//! officer's menu): the boat's side view, the tubes with their lamps, the bow and stern
//! room reserves and the external containers, each slot showing its torpedo type's picture
//! (`tmstor00.tga`, one cell per `[TORPEDO_TYPEn]` index), the "Auto Loading" tick, and a
//! torpedo's card (menu string 622 + the type: name, propulsion, speeds, ranges, guidance,
//! note) after a click on it.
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
//!
//! While the crew works on a place it shows a stand-in picture (cells 11 and 12 of the
//! pictures, [`stand_in`]): a tube being loaded, a deck container whose torpedo is brought
//! down, both places of a torpedo being restowed in its room's store, and every deck
//! container while the boat is dived; a tube being unloaded keeps its torpedo's picture.
//! As the work goes on the picture changes over from the left ([`WeaponGroup::fill`]): a
//! loaded tube fills with its torpedo, an unloaded one with the stand-in, a container
//! empties, a restowed place fills with the torpedo coming to it (or empties). Every tube
//! of a badly damaged torpedo room shows a stand-in, without the progress
//! ([`WeaponGroup::wrecked`]). An empty place shows the layout's empty-place outline
//! (the cell after the pictures). The layout's tooltip of the places is a stand-in too: a
//! place at work tells instead, beside the pointer, how long the work still takes
//! ("Loading in 01:20"), that it waits in the queue, or that the room has too few men
//! ([`slot_text`]); an idle place has no tooltip. Only a torpedo shown with its own picture
//! opens its card, and the card closes once its place is empty.

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::model::{HudModel, PageCommand, SlotWork, SlotWorkKind, TubeLamp, WeaponsModel};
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

    /// The work under way on screen slot `slot` of this group, if any.
    pub fn work(self, w: &WeaponsModel, slot: usize) -> Option<SlotWork> {
        let i = self.place(w, slot)?;
        match self {
            WeaponGroup::ForeTubes => w.fore_tubes.get(i).and_then(|t| t.work),
            WeaponGroup::AftTubes => w.aft_tubes.get(i).and_then(|t| t.work),
            WeaponGroup::ForeExternal => w.fore_external_work.get(i).copied().flatten(),
            WeaponGroup::AftExternal => w.aft_external_work.get(i).copied().flatten(),
            WeaponGroup::ForeReserve => w.fore_reserve_work.get(i).copied().flatten(),
            WeaponGroup::AftReserve => w.aft_reserve_work.get(i).copied().flatten(),
        }
    }

    /// The stand-in screen slot `slot` shows because its torpedo room is badly damaged
    /// (structure damage above [`WRECKED_ROOM_DAMAGE`]): every tube of that room, loaded or
    /// not, shows the stand-in of its torpedo ([`stand_in`]; an empty tube
    /// [`EMPTY_TUBE_STAND_IN`]). `None` for a tube of a sound room and for other places.
    pub fn wrecked(self, w: &WeaponsModel, slot: usize) -> Option<u8> {
        let stern = match self {
            WeaponGroup::ForeTubes => false,
            WeaponGroup::AftTubes => true,
            _ => return None,
        };
        self.place(w, slot)?;
        if w.room_damage[usize::from(stern)] <= WRECKED_ROOM_DAMAGE {
            return None;
        }
        Some(
            self.shown(w, slot)
                .map_or(EMPTY_TUBE_STAND_IN, |(_, t)| stand_in(t)),
        )
    }

    /// The picture cell screen slot `slot` shows and the torpedo type behind it: the
    /// torpedo's own picture, or a stand-in ([`stand_in`]) while it is loaded into a tube
    /// or brought down from a deck container, and on every deck container while the boat
    /// is dived; a tube being unloaded still shows its torpedo. `None`: an empty place.
    pub fn shown(self, w: &WeaponsModel, slot: usize) -> Option<(u8, u8)> {
        if let Some(work) = self.work(w, slot) {
            let t = work.torpedo.unwrap_or(0);
            return Some(match work.kind {
                SlotWorkKind::Unloading => (t, t),
                SlotWorkKind::Loading | SlotWorkKind::Moving | SlotWorkKind::Arriving => {
                    (stand_in(t), t)
                }
            });
        }
        let t = self.torpedo(w, slot)?;
        let deck = matches!(self, WeaponGroup::ForeExternal | WeaponGroup::AftExternal);
        Some(if deck && w.submerged {
            (stand_in(t), t)
        } else {
            (t, t)
        })
    }

    /// The picture drawn over the shown one while the work goes on, and the share of the
    /// place it covers from the left: a tube being loaded fills with its torpedo over the
    /// stand-in, one being unloaded with the stand-in over its torpedo, a deck container
    /// empties (`None`: the empty-place picture) over the stand-in. `None` while the work
    /// waits.
    pub fn fill(self, w: &WeaponsModel, slot: usize) -> Option<(Option<u8>, f32)> {
        let work = self.work(w, slot)?;
        if work.queued || work.done <= 0.0 {
            return None;
        }
        let t = work.torpedo.unwrap_or(0);
        let over = match work.kind {
            SlotWorkKind::Loading | SlotWorkKind::Arriving => Some(t),
            SlotWorkKind::Unloading => Some(stand_in(t)),
            SlotWorkKind::Moving => None,
        };
        Some((over, work.done.min(1.0)))
    }

    /// The torpedo whose card a click on screen slot `slot` opens: only a torpedo shown
    /// with its own picture (an empty place or a stand-in, also a tube of a badly damaged
    /// room, opens nothing).
    pub fn card(self, w: &WeaponsModel, slot: usize) -> Option<u8> {
        if self.wrecked(w, slot).is_some() {
            return None;
        }
        self.shown(w, slot)
            .filter(|&(cell, t)| cell == t)
            .map(|(_, t)| t)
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
    /// The place whose click opened the card (group, screen slot, torpedo type): the card
    /// closes once that place is empty ([`WeaponsPage::card_open`]).
    pub(super) card_place: Option<(WeaponGroup, u8, u8)>,
}

/// Number of picture cells of `tmstor00.tga` before the shadow cell, for an item without
/// materials (the layout's torpedo pictures list `Materials=14`: 13 pictures and the shadow,
/// read by [`picture_cells`]).
const PICTURE_CELLS: u8 = 13;

/// The materials of an item (0 when the layout lacks it).
fn materials(ui: &Ui, id: ItemId) -> usize {
    ui.tree
        .node(id)
        .and_then(|n| ui.tree.layout.items.get(n))
        .map_or(0, |item| item.materials.len())
}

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

/// The stand-in picture cell of a place whose torpedo of type `t` is on its way: cell 11
/// for the first three types, 12 for the others.
pub fn stand_in(t: u8) -> u8 {
    if t >= 3 { 12 } else { 11 }
}

/// Structure damage of a torpedo room (0..1) above which its tubes show stand-ins
/// ([`WeaponGroup::wrecked`]).
pub const WRECKED_ROOM_DAMAGE: f32 = 0.6;

/// The stand-in an empty tube of a badly damaged room shows: the later types' cell (an
/// empty place counts as no torpedo of the first three types).
pub const EMPTY_TUBE_STAND_IN: u8 = 12;

/// Menu strings of the places' pointer tooltips: waiting in the queue, the three kinds of
/// work (`Moving in %s`, `Loading in %s`, `Unloading in %s`), "N/A." and the crew
/// shortage (`Not enough crew in %s compartment`), the compartment names (bow torpedo
/// room 641, stern torpedo room 644).
const QUEUED_STRING: u32 = 9;
const MOVING_STRING: u32 = 26;
const LOADING_STRING: u32 = 27;
const UNLOADING_STRING: u32 = 28;
const NO_CREW_STRING: u32 = 148;
const NOT_AVAILABLE_STRING: u32 = 548;
const BOW_ROOM_STRING: u32 = 641;
const STERN_ROOM_STRING: u32 = 644;

/// The pointer tooltip of a place: the work under way there, its time left as `mm:ss`
/// (or the crew shortage that stops it) in the work's sentence, or "waiting in queue"
/// before it begins. `None` for an idle place: no tooltip.
pub(crate) fn slot_text(
    ui: &Ui,
    w: &WeaponsModel,
    group: WeaponGroup,
    slot: usize,
) -> Option<String> {
    let work = group.work(w, slot)?;
    if work.queued {
        return Some(ui.menu_string(QUEUED_STRING));
    }
    let time = match work.seconds_left {
        Some(s) => {
            let s = s.max(0.0) as i64;
            format!("{:02}:{:02}", s / 60, s % 60)
        }
        None => {
            let room = ui.menu_string(if work.stern {
                STERN_ROOM_STRING
            } else {
                BOW_ROOM_STRING
            });
            format!(
                "{} {}",
                ui.menu_string(NOT_AVAILABLE_STRING),
                ui.menu_string(NO_CREW_STRING).replacen("%s", &room, 1)
            )
        }
    };
    let sentence = match work.kind {
        SlotWorkKind::Moving | SlotWorkKind::Arriving => MOVING_STRING,
        SlotWorkKind::Loading => LOADING_STRING,
        SlotWorkKind::Unloading => UNLOADING_STRING,
    };
    Some(ui.menu_string(sentence).replacen("%s", &time, 1))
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
            card_place: None,
        }
    }

    /// The card shown: the model's, unless it was opened from a place that has emptied
    /// since (the torpedo loaded, fired or moved away), which closes it.
    pub fn card_open(&self, w: &WeaponsModel) -> Option<u8> {
        let card = w.card?;
        match self.card_place {
            Some((g, slot, t)) if t == card && g.shown(w, usize::from(slot)).is_none() => None,
            _ => Some(card),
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
                let cells = picture_cells(ui, s.pict);
                // A tube of a badly damaged room shows its stand-in (an empty one only where
                // the layout has the stand-in cells).
                let wrecked = g.wrecked(w, i);
                let shown = match (wrecked, g.shown(w, i)) {
                    (Some(c), Some((_, t))) => Some((c, t)),
                    (Some(c), None) if c < cells => Some((c, c)),
                    (_, shown) => shown,
                };
                // The empty-place outline: the cell after the pictures, where the layout
                // has one.
                let outline = (materials(ui, s.pict) > usize::from(cells)).then_some(cells);
                // A layout without the stand-in cells shows the torpedo itself.
                let cell_of = |cell: u8, t: u8| {
                    let cell = if cell < cells { cell } else { t };
                    usize::from(cell.min(cells - 1))
                };
                // An empty place shows the outline; without one its picture is drawn
                // clear, as a drop target: some layouts (OAE) have no plates under the
                // pictures.
                state.set_visible(s.pict, shown.is_some() || g.place(w, i).is_some());
                let clear = shown.is_none() && outline.is_none();
                state.set_tint(s.pict, clear.then_some(CLEAR));
                match shown {
                    Some((cell, t)) => state.set_value(s.pict, cell_of(cell, t)),
                    None => {
                        if let Some(o) = outline {
                            state.set_value(s.pict, usize::from(o));
                        }
                    }
                }
                // The work's progress: the picture changes over from the left (not on the
                // stand-in of a badly damaged room's tube).
                let fill = g.fill(w, i).filter(|_| wrecked.is_none());
                let fill = fill.and_then(|(over, done)| {
                    let cell = match over {
                        Some(c) => cell_of(c, g.work(w, i)?.torpedo.unwrap_or(0)),
                        None => usize::from(outline?),
                    };
                    Some((cell, done))
                });
                state.set_fill(s.pict, fill);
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
        let card = self.card_open(w);
        if let Some(d) = self.description {
            state.set_visible(d, card.is_some());
        }
        if let Some(t) = card {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{FontStore, TextureStore};
    use crate::hud::model::WeaponsTube;
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    fn ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(b""), CanvasPolicy::Auto),
            strings: StringTable::parse(
                b"9=Torpedo waiting in queue for loading\r\n26=Moving in %s\r\n\
                  27=Loading in %s\r\n28=Unloading in %s\r\n\
                  148=Not enough crew in %s compartment; efficiency\r\n548=N/A.\r\n\
                  641=Bow Torpedo\r\n644=Stern Torpedo\r\n",
            ),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn work(kind: SlotWorkKind, torpedo: u8) -> SlotWork {
        SlotWork {
            kind,
            torpedo: Some(torpedo),
            queued: false,
            seconds_left: Some(475.9),
            stern: false,
            done: 0.25,
        }
    }

    /// Bow tube I loading a type 4, tube II unloading a type 0, tube III idle with a
    /// type 1; one bow deck container (its torpedo on the way down), one stern container.
    fn model() -> WeaponsModel {
        let tube = |torpedo: Option<u8>, work: Option<SlotWork>| WeaponsTube {
            torpedo,
            work,
            ..Default::default()
        };
        WeaponsModel {
            fore_tubes: vec![
                tube(None, Some(work(SlotWorkKind::Loading, 4))),
                tube(Some(0), Some(work(SlotWorkKind::Unloading, 0))),
                tube(Some(1), None),
            ],
            fore_external: vec![Some(2)],
            fore_external_work: vec![Some(work(SlotWorkKind::Moving, 2))],
            aft_external: vec![Some(5)],
            aft_external_work: vec![None],
            ..Default::default()
        }
    }

    #[test]
    fn places_at_work_show_stand_ins() {
        let mut w = model();
        let g = WeaponGroup::ForeTubes;
        // Loading: the stand-in for the later types; unloading keeps the torpedo.
        assert_eq!(g.shown(&w, 0), Some((12, 4)));
        assert_eq!(g.shown(&w, 1), Some((0, 0)));
        assert_eq!(g.shown(&w, 2), Some((1, 1)));
        assert_eq!(WeaponGroup::ForeExternal.shown(&w, 0), Some((11, 2)));
        assert_eq!(WeaponGroup::AftExternal.shown(&w, 0), Some((5, 5)));
        // Only a torpedo shown as itself opens its card.
        assert_eq!(g.card(&w, 0), None);
        assert_eq!(g.card(&w, 1), Some(0));
        // Dived: the deck containers show stand-ins.
        w.submerged = true;
        assert_eq!(WeaponGroup::AftExternal.shown(&w, 0), Some((12, 5)));
        assert_eq!(WeaponGroup::AftExternal.card(&w, 0), None);
    }

    #[test]
    fn work_under_way_fills_the_place_from_the_left() {
        let mut w = model();
        let g = WeaponGroup::ForeTubes;
        // Loading: the torpedo over the stand-in; unloading: the stand-in over the
        // torpedo; a container: the empty place over the stand-in.
        assert_eq!(g.fill(&w, 0), Some((Some(4), 0.25)));
        assert_eq!(g.fill(&w, 1), Some((Some(11), 0.25)));
        assert_eq!(g.fill(&w, 2), None);
        assert_eq!(WeaponGroup::ForeExternal.fill(&w, 0), Some((None, 0.25)));
        // Waiting: nothing.
        w.fore_tubes[0].work.as_mut().unwrap().queued = true;
        assert_eq!(g.fill(&w, 0), None);
    }

    #[test]
    fn the_card_closes_when_its_place_empties() {
        let mut w = model();
        let mut page = WeaponsPage {
            card_place: Some((WeaponGroup::ForeTubes, 2, 1)),
            ..WeaponsPage::default()
        };
        w.card = Some(1);
        assert_eq!(page.card_open(&w), Some(1));
        // Tube III fired: its place is empty, the card goes.
        w.fore_tubes[2].torpedo = None;
        assert_eq!(page.card_open(&w), None);
        // A card opened elsewhere (another type, or with no place known) stays.
        w.card = Some(2);
        assert_eq!(page.card_open(&w), Some(2));
        page.card_place = None;
        w.card = Some(1);
        assert_eq!(page.card_open(&w), Some(1));
    }

    #[test]
    fn slot_texts_tell_the_work_and_its_time() {
        let ui = ui();
        let mut w = model();
        let g = WeaponGroup::ForeTubes;
        assert_eq!(
            slot_text(&ui, &w, g, 0).as_deref(),
            Some("Loading in 07:55")
        );
        assert_eq!(
            slot_text(&ui, &w, g, 1).as_deref(),
            Some("Unloading in 07:55")
        );
        assert_eq!(slot_text(&ui, &w, g, 2), None);
        assert_eq!(
            slot_text(&ui, &w, WeaponGroup::ForeExternal, 0).as_deref(),
            Some("Moving in 07:55")
        );
        assert_eq!(slot_text(&ui, &w, WeaponGroup::ForeReserve, 0), None);
        let first = w.fore_tubes[0].work.as_mut().unwrap();
        first.queued = true;
        assert_eq!(
            slot_text(&ui, &w, g, 0).as_deref(),
            Some("Torpedo waiting in queue for loading")
        );
        let first = w.fore_tubes[0].work.as_mut().unwrap();
        first.queued = false;
        first.seconds_left = None;
        assert_eq!(
            slot_text(&ui, &w, g, 0).as_deref(),
            Some("Loading in N/A. Not enough crew in Bow Torpedo compartment")
        );
    }

    /// The model with a restow in the bow store: a type 4 from place 0 swapping with the
    /// type 1 in place 2, and a type 2 from place 1 to the empty place 3.
    fn restowing() -> WeaponsModel {
        let mut w = model();
        w.fore_reserve = vec![Some(4), Some(2), Some(1), None];
        w.fore_reserve_work = vec![
            Some(work(SlotWorkKind::Arriving, 1)),
            Some(work(SlotWorkKind::Moving, 2)),
            Some(work(SlotWorkKind::Arriving, 4)),
            Some(work(SlotWorkKind::Arriving, 2)),
        ];
        w
    }

    #[test]
    fn restowed_places_show_stand_ins_filling_with_what_comes() {
        let w = restowing();
        let g = WeaponGroup::ForeReserve;
        // Each place shows the stand-in of the torpedo it ends up with and fills with it;
        // the place left empty empties.
        assert_eq!(g.shown(&w, 0), Some((11, 1)));
        assert_eq!(g.fill(&w, 0), Some((Some(1), 0.25)));
        assert_eq!(g.shown(&w, 2), Some((12, 4)));
        assert_eq!(g.fill(&w, 2), Some((Some(4), 0.25)));
        assert_eq!(g.shown(&w, 1), Some((11, 2)));
        assert_eq!(g.fill(&w, 1), Some((None, 0.25)));
        assert_eq!(g.fill(&w, 3), Some((Some(2), 0.25)));
        // A stand-in opens no card; an idle place does.
        assert_eq!(g.card(&w, 0), None);
        let mut idle = w.clone();
        idle.fore_reserve_work = vec![None; 4];
        assert_eq!(g.card(&idle, 0), Some(4));
        assert_eq!(g.fill(&idle, 0), None);
    }

    #[test]
    fn restowed_places_tell_the_time_left() {
        let ui = ui();
        let mut w = restowing();
        let g = WeaponGroup::ForeReserve;
        for slot in 0..4 {
            assert_eq!(
                slot_text(&ui, &w, g, slot).as_deref(),
                Some("Moving in 07:55")
            );
        }
        w.fore_reserve_work[3].as_mut().unwrap().queued = true;
        assert_eq!(
            slot_text(&ui, &w, g, 3).as_deref(),
            Some("Torpedo waiting in queue for loading")
        );
        assert_eq!(slot_text(&ui, &w, WeaponGroup::AftReserve, 0), None);
    }

    #[test]
    fn a_badly_damaged_room_shows_stand_ins_on_its_tubes() {
        let mut w = model();
        w.aft_tubes = vec![WeaponsTube {
            torpedo: Some(5),
            ..Default::default()
        }];
        let g = WeaponGroup::ForeTubes;
        // Sound rooms (and damage of 0.6, not above): no stand-ins beyond the work's.
        w.room_damage = [0.6, 0.0];
        assert!((0..3).all(|i| g.wrecked(&w, i).is_none()));
        assert_eq!(g.card(&w, 2), Some(1));
        // The bow room above 0.6: each bow tube the stand-in of its torpedo, the cards shut;
        // the stern tube stays.
        w.room_damage = [0.61, 0.0];
        assert_eq!(g.wrecked(&w, 0), Some(12), "loading a type 4");
        assert_eq!(g.wrecked(&w, 1), Some(11), "unloading a type 0");
        assert_eq!(g.wrecked(&w, 2), Some(11), "a type 1");
        assert_eq!(g.card(&w, 1), None);
        assert_eq!(g.card(&w, 2), None);
        assert_eq!(WeaponGroup::AftTubes.wrecked(&w, 0), None);
        assert_eq!(WeaponGroup::AftTubes.card(&w, 0), Some(5));
        // An empty tube of a wrecked room; a slot without a tube shows nothing.
        w.fore_tubes[2] = WeaponsTube::default();
        assert_eq!(g.wrecked(&w, 2), Some(EMPTY_TUBE_STAND_IN));
        assert_eq!(g.wrecked(&w, 3), None);
        // The stern room: a type 5.
        w.room_damage = [0.0, 0.9];
        assert_eq!(WeaponGroup::AftTubes.wrecked(&w, 0), Some(12));
        assert_eq!(g.wrecked(&w, 0), None);
        // Store places are not tubes.
        assert_eq!(WeaponGroup::AftReserve.wrecked(&w, 0), None);
    }
}
