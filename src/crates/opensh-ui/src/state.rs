//! Interaction state of the items on screen (hover, pressed, selected, disabled, hidden,
//! bitmap index) and hit-testing. No game logic: screens read clicks and set values.
//!
//! The four tint states follow `CmdStatesColors`/`StatesColors` in the layout file: not
//! selectable, selectable, selected, highlighted (`menu-ini.md`, order Likely).

use std::collections::{HashMap, HashSet};

use opensh_formats::menu::{ItemId, ItemKind};

use crate::tree::{NodeIndex, Rect, UiTree};

/// The tint state of an item (index into `StatesColors`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interaction {
    /// Not selectable (disabled).
    Disabled = 0,
    /// Selectable (normal).
    Normal = 1,
    /// Selected.
    Selected = 2,
    /// Highlighted (hovered or pressed).
    Highlighted = 3,
}

/// True for kinds the pointer can interact with. Bitmap arrays only when `NeedFocus` is
/// set and they show a bitmap (they are also used as plain multi-state images, and
/// full-screen empty ones would swallow every hover).
pub fn is_interactive(tree: &UiTree, node: NodeIndex) -> bool {
    let item = &tree.layout.items[node];
    match item.kind {
        ItemKind::Button
        | ItemKind::CheckBox
        | ItemKind::Radio
        | ItemKind::Slider
        | ItemKind::EditBox
        | ItemKind::ListBox
        | ItemKind::HorizListBox => true,
        ItemKind::BitmapArray => {
            item.need_focus == Some(true) && item.materials.iter().any(Option::is_some)
        }
        _ => false,
    }
}

/// One item as placed on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// The node.
    pub node: NodeIndex,
    /// Screen rectangle.
    pub rect: Rect,
}

/// Mutable UI state of the pages on screen.
#[derive(Debug, Clone, Default)]
pub struct UiState {
    /// Item under the pointer (interactive items only).
    pub hovered: Option<ItemId>,
    /// Item the pointer went down on.
    pub pressed: Option<ItemId>,
    selected: HashSet<ItemId>,
    disabled: HashSet<ItemId>,
    hidden: HashSet<ItemId>,
    values: HashMap<ItemId, usize>,
}

impl UiState {
    /// The tint state of an item.
    pub fn interaction(&self, id: ItemId) -> Interaction {
        if self.disabled.contains(&id) {
            Interaction::Disabled
        } else if self.hovered == Some(id) || self.pressed == Some(id) {
            Interaction::Highlighted
        } else if self.selected.contains(&id) {
            Interaction::Selected
        } else {
            Interaction::Normal
        }
    }

    /// Marks an item selected or not.
    pub fn set_selected(&mut self, id: ItemId, on: bool) {
        if on {
            self.selected.insert(id);
        } else {
            self.selected.remove(&id);
        }
    }

    /// True if selected.
    pub fn is_selected(&self, id: ItemId) -> bool {
        self.selected.contains(&id)
    }

    /// Enables or disables an item.
    pub fn set_enabled(&mut self, id: ItemId, on: bool) {
        if on {
            self.disabled.remove(&id);
        } else {
            self.disabled.insert(id);
        }
    }

    /// Shows or hides an item (and with it its subtree).
    pub fn set_visible(&mut self, id: ItemId, on: bool) {
        if on {
            self.hidden.remove(&id);
        } else {
            self.hidden.insert(id);
        }
    }

    /// True unless hidden.
    pub fn is_visible(&self, id: ItemId) -> bool {
        !self.hidden.contains(&id)
    }

    /// Sets the bitmap index of a multi-bitmap item (e.g. which of five ammunition
    /// pictures a slot shows).
    pub fn set_value(&mut self, id: ItemId, index: usize) {
        self.values.insert(id, index);
    }

    /// The bitmap index (0 by default).
    pub fn value(&self, id: ItemId) -> usize {
        self.values.get(&id).copied().unwrap_or(0)
    }

    /// Hides the modal pop-ups of a page: groups (below the page) covering at least 90 %
    /// of the canvas, i.e. a dialog with its full-screen click-capture layer. The game
    /// shows them on events; a preview starts without them. Our heuristic.
    pub fn hide_modal_groups(&mut self, tree: &UiTree, page: NodeIndex) {
        let canvas = tree.canvas(page);
        for node in tree.subtree(page) {
            let item = &tree.layout.items[node];
            if item.kind == ItemKind::Group
                && tree.nodes[node]
                    .rect
                    .is_some_and(|r| r.w >= 0.9 * canvas.width && r.h >= 0.9 * canvas.height)
            {
                self.hidden.insert(item.id);
            }
        }
    }

    /// The topmost visible, enabled, interactive item at a screen point. `placed` is in
    /// draw order (later = on top).
    pub fn hit_test(&self, tree: &UiTree, placed: &[Placed], x: f32, y: f32) -> Option<ItemId> {
        placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y) && is_interactive(tree, p.node))
            .map(|p| tree.layout.items[p.node].id)
            .find(|id| !self.disabled.contains(id))
    }

    /// Pointer moved: updates the hovered item.
    pub fn pointer_moved(&mut self, tree: &UiTree, placed: &[Placed], x: f32, y: f32) {
        self.hovered = self.hit_test(tree, placed, x, y);
    }

    /// Primary button pressed.
    pub fn pointer_pressed(&mut self, tree: &UiTree, placed: &[Placed], x: f32, y: f32) {
        self.hovered = self.hit_test(tree, placed, x, y);
        self.pressed = self.hovered;
    }

    /// Primary button released: returns the clicked item (pressed and released on the same
    /// item). Clicking selects: check boxes toggle; items with `IdGroup` != 0 (radio
    /// groups, tab rows) select exclusively among their siblings with the same group id.
    pub fn pointer_released(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
    ) -> Option<ItemId> {
        let over = self.hit_test(tree, placed, x, y);
        let pressed = self.pressed.take();
        self.hovered = over;
        let id = over.filter(|o| Some(*o) == pressed)?;
        let node = tree.node(id)?;
        let item = &tree.layout.items[node];
        match (item.kind, item.id_group) {
            (ItemKind::CheckBox, _) => {
                let on = !self.is_selected(id);
                self.set_selected(id, on);
            }
            (_, Some(group)) if group != 0 => {
                if let Some(parent) = tree.nodes[node].parent {
                    for &sib in &tree.nodes[parent].children {
                        let s = &tree.layout.items[sib];
                        if s.id_group == Some(group) {
                            self.selected.remove(&s.id);
                        }
                    }
                }
                self.selected.insert(id);
            }
            (ItemKind::Radio, _) => {
                self.selected.insert(id);
            }
            _ => {}
        }
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::CanvasPolicy;
    use opensh_formats::menu::MenuLayout;

    const L: &str = "[G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0A I2]\r\nType=1032\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\n\
        [G0A I3]\r\nType=1031\r\nItemID=0xA000002\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\nNeedFocus=true\r\nIdGroup=2\r\nMat 0=a.tga\r\n\
        [G0A I4]\r\nType=1031\r\nItemID=0xA000003\r\nParentID=0xA000000\r\nPos=100,768,100,50\r\nNeedFocus=true\r\nIdGroup=2\r\nMat 0=a.tga\r\n\
        [G0A I7]\r\nType=1031\r\nItemID=0xA000006\r\nParentID=0xA000000\r\nPos=0,768,1024,768\r\nNeedFocus=true\r\n\
        [G0A I5]\r\nType=1033\r\nItemID=0xA000004\r\nParentID=0xA000000\r\nPos=300,768,100,50\r\n\
        [G0A I6]\r\nType=1029\r\nItemID=0xA000005\r\nParentID=0xA000000\r\nPos=500,768,100,50\r\n";

    fn setup() -> (UiTree, Vec<Placed>) {
        let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let placed = (1..t.nodes.len())
            .map(|n| Placed {
                node: n,
                rect: t.nodes[n].rect.unwrap(),
            })
            .collect();
        (t, placed)
    }

    #[test]
    fn hit_test_takes_topmost_interactive() {
        let (t, p) = setup();
        let mut s = UiState::default();
        assert_eq!(s.hit_test(&t, &p, 10.0, 10.0), Some(ItemId(0x0A00_0002)));
        assert_eq!(s.hit_test(&t, &p, 510.0, 10.0), None, "static text");
        s.set_enabled(ItemId(0x0A00_0002), false);
        assert_eq!(s.hit_test(&t, &p, 10.0, 10.0), Some(ItemId(0x0A00_0001)));
        assert_eq!(s.interaction(ItemId(0x0A00_0002)), Interaction::Disabled);
    }

    #[test]
    fn clicks_select_exclusively_and_toggle() {
        let (t, p) = setup();
        let mut s = UiState::default();
        s.pointer_pressed(&t, &p, 10.0, 10.0);
        assert_eq!(s.interaction(ItemId(0x0A00_0002)), Interaction::Highlighted);
        assert_eq!(
            s.pointer_released(&t, &p, 10.0, 10.0),
            Some(ItemId(0x0A00_0002))
        );
        s.pointer_pressed(&t, &p, 110.0, 10.0);
        s.pointer_released(&t, &p, 110.0, 10.0);
        assert!(!s.is_selected(ItemId(0x0A00_0002)));
        assert!(s.is_selected(ItemId(0x0A00_0003)));
        s.pointer_moved(&t, &p, 900.0, 10.0);
        assert_eq!(s.interaction(ItemId(0x0A00_0003)), Interaction::Selected);
        // Check box toggles; release elsewhere is no click.
        s.pointer_pressed(&t, &p, 310.0, 10.0);
        s.pointer_released(&t, &p, 310.0, 10.0);
        assert!(s.is_selected(ItemId(0x0A00_0004)));
        s.pointer_pressed(&t, &p, 310.0, 10.0);
        assert_eq!(s.pointer_released(&t, &p, 10.0, 10.0), None);
        assert!(s.is_selected(ItemId(0x0A00_0004)));
    }
}
