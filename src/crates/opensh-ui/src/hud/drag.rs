//! Pictures pulled over the pages: the chart sheets and map tools (`Drag=true` items) and
//! the torpedoes of the weapons page (a drop on another place moves the torpedo).

use opensh_formats::menu::ItemId;

use super::{Hot, Hud, PageCommand, weapons};
use crate::Ui;

/// A torpedo being dragged on the weapons page.
#[derive(Debug, Clone, Copy)]
pub(super) struct WeaponDrag {
    group: weapons::WeaponGroup,
    slot: u8,
    /// The torpedo's picture (it follows the pointer).
    pict: ItemId,
    /// Pointer at the press (screen pixels) and the page's canvas → screen scale.
    start: (f32, f32),
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// Pages whose `Drag=true` pictures are not sheets: the weapons page's torpedoes and the
/// crew page's men have drags of their own.
const NOT_SHEET_PAGES: [u8; 3] = [0x27, 0x40, 0x67];

/// A chart sheet or map tool (the layout's `Drag=true` pictures: the packs' chart sheets,
/// protractor and nomograph on the map pages) being pulled over the page.
#[derive(Debug, Clone, Copy)]
pub(super) struct SheetDrag {
    /// The item that moves (the sheet, or the group of a tool's parts).
    unit: ItemId,
    /// Pointer at the press (screen pixels), the unit's shift then (canvas pixels) and the
    /// canvas -> screen scale.
    start: (f32, f32),
    base: (f32, f32),
    scale: f32,
}

/// Pointer travel (screen pixels) that turns a press on a torpedo into a drag.
pub(super) const WEAPON_DRAG_START: f32 = 4.0;

impl Hud {
    /// A press on a draggable picture of the layout (`Drag=true`: the packs' chart sheets,
    /// protractor and nomograph) that nothing clickable lies over: it is picked up and
    /// follows the pointer until let go, and stays where it was put. The parts of a tool
    /// move together (the unit is the part's parent when that is `Drag=true` too).
    pub(super) fn sheet_drag_start(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        self.sheet_drag = None;
        let items = &ui.tree.layout.items;
        let drags = |i: usize| {
            items[i]
                .get("Drag")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        };
        for p in self.placed.iter().rev().filter(|p| p.rect.contains(x, y)) {
            let item = &items[p.node];
            if self.hot.contains_key(&item.id) {
                return false;
            }
            if !drags(p.node)
                || NOT_SHEET_PAGES.contains(&item.id.page())
                || !item.materials.iter().any(Option::is_some)
            {
                continue;
            }
            let unit = ui.tree.nodes[p.node]
                .parent
                .filter(|&q| drags(q))
                .map_or(item.id, |q| items[q].id);
            self.sheet_drag = Some(SheetDrag {
                unit,
                start: (x, y),
                base: self.state.offset(unit).unwrap_or((0.0, 0.0)),
                scale: p.scale.max(1e-3),
            });
            return true;
        }
        false
    }

    /// Moves the picked-up sheet with the pointer; true while one is held.
    pub(super) fn sheet_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.sheet_drag else {
            return false;
        };
        let shift = (
            d.base.0 + (x - d.start.0) / d.scale,
            d.base.1 + (y - d.start.1) / d.scale,
        );
        self.state.set_offset(d.unit, Some(shift));
        true
    }

    /// A press on a torpedo of the weapons page may start a drag.
    pub(super) fn weapon_drag_start(&mut self, ui: &Ui, hit: ItemId, x: f32, y: f32) {
        self.weapon_drag = None;
        let Some(&Hot::Weapon(group, slot)) = self.hot.get(&hit) else {
            return;
        };
        let Some(w) = self.model.weapons.as_ref() else {
            return;
        };
        if group.torpedo(w, usize::from(slot)).is_none() {
            return;
        }
        let Some(pict) = self.weapons_view.pict(group, usize::from(slot)) else {
            return;
        };
        let scale = self
            .placed
            .iter()
            .find(|p| ui.tree.layout.items[p.node].id == hit)
            .map_or(1.0, |p| p.scale)
            .max(1e-3);
        self.weapon_drag = Some(WeaponDrag {
            group,
            slot,
            pict,
            start: (x, y),
            scale,
            moved: false,
        });
    }

    /// Moves the dragged torpedo's picture with the pointer; true while a drag runs.
    pub(super) fn weapon_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.weapon_drag else {
            return false;
        };
        let (dx, dy) = (x - d.start.0, y - d.start.1);
        d.moved |= dx.hypot(dy) >= WEAPON_DRAG_START;
        if d.moved {
            self.state
                .set_offset(d.pict, Some((dx / d.scale, dy / d.scale)));
        }
        self.weapon_drag = Some(d);
        d.moved
    }

    /// Drops a dragged torpedo: a drop on another place sends
    /// [`PageCommand::MoveTorpedo`] (by store places); the picture springs back either way
    /// (the simulation moves the torpedo). False when no drag ran (a click).
    pub(super) fn weapon_drag_end(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(d) = self.weapon_drag.take() else {
            return false;
        };
        self.state.set_offset(d.pict, None);
        if !d.moved {
            return false;
        }
        let target = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .filter(|&id| id != d.pict)
            .find_map(|id| match self.hot.get(&id) {
                Some(&Hot::Weapon(g, s)) => Some((g, s)),
                _ => None,
            });
        if let (Some((g, s)), Some(w)) = (target, self.model.weapons.as_ref()) {
            let from = d.group.place(w, usize::from(d.slot));
            let to = g.place(w, usize::from(s));
            if let (Some(from), Some(to)) = (from, to)
                && (d.group, from) != (g, to)
            {
                self.page_commands.push(PageCommand::MoveTorpedo {
                    from: (d.group, from as u8),
                    to: (g, to as u8),
                });
            }
        }
        true
    }

    /// The torpedo being dragged on the weapons page: (group, screen slot) and where the
    /// pointer went down (screen pixels), for tests and headless renders.
    pub fn weapon_drag(&self) -> Option<(weapons::WeaponGroup, u8, (f32, f32))> {
        self.weapon_drag
            .filter(|d| d.moved)
            .map(|d| (d.group, d.slot, d.start))
    }
}
