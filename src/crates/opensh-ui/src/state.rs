//! Run-time state of the items on screen and pointer/keyboard handling. No game logic:
//! screens fill in values (texts, list rows, slider positions, needle angles, which groups
//! show) and react to the [`UiEvent`]s returned by the input methods.
//!
//! The four tint states follow `CmdStatesColors`/`StatesColors` in the layout file: not
//! selectable, selectable, selected, highlighted (`notes/formats/menu-ini/README.md`, order Likely).
//! Widget readings (check box slots, list arrows, slider thumbs) are in [`crate::widgets`].

use std::collections::{HashMap, HashSet};

use opensh_formats::menu::{ItemId, ItemKind};

use crate::tree::{NodeIndex, Rect, UiTree};
use crate::widgets;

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

/// The look of a button's bitmap: which of its material slots shows. The text keeps
/// following [`Interaction`] (hovered text lights in the highlighted colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonLook {
    /// Not selectable.
    Disabled,
    /// Selectable, the pointer elsewhere.
    Normal,
    /// Selected by the game.
    Selected,
    /// Under the pointer, not held.
    Hovered,
    /// Held down with the pointer on it, or lit by the game ([`UiState::set_lit`]).
    Down,
}

impl ButtonLook {
    /// Material slots to try in order (the first the item has shows). Slot 2 is the hover
    /// look: the three-look buttons have a distinct slot 2 and 3 (GWX's firing lever: the
    /// safety tag lifts in slot 2, the lever is down in slot 3) and the push buttons repeat
    /// the normal cell in slot 2 with the pressed cell in slot 3 (the periscope and TDC
    /// fire buttons), so they go down only while pressed. Buttons with nothing but slot 3
    /// (message-box bars) show it as their hover look.
    pub fn slots(self) -> &'static [usize] {
        match self {
            ButtonLook::Disabled => &[0, 1],
            ButtonLook::Normal => &[1, 0],
            ButtonLook::Selected => &[2, 1, 0],
            ButtonLook::Hovered => &[2, 3, 1, 0],
            ButtonLook::Down => &[3, 1, 0],
        }
    }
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
        | ItemKind::HorizListBox
        | ItemKind::ScrollText => true,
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
    /// Canvas → screen scale of its page.
    pub scale: f32,
}

/// The rows of a list box (`1037`) or the values of a horizontal list box (`1041`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListState {
    /// Row texts (the list's own `TextID<n>` strings unless a screen sets them).
    pub rows: Vec<String>,
    /// The selected row.
    pub selected: Option<usize>,
    /// First visible row (vertical lists).
    pub first: usize,
}

/// What an input did.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// A button, clickable image or radio button was clicked.
    Clicked(ItemId),
    /// A check box changed.
    Toggled(ItemId, bool),
    /// A list row or a horizontal list value was chosen.
    Selected {
        /// The list.
        item: ItemId,
        /// The row.
        row: usize,
    },
    /// A list or scroll text scrolled to a new first row/line.
    Scrolled {
        /// The list.
        item: ItemId,
        /// First visible row or line.
        first: usize,
    },
    /// A dial (a `Display=5` image the pointer turns: volume knobs, HUD dials) was turned
    /// to point at the pointer.
    DialTurned {
        /// The dial's needle or knob.
        item: ItemId,
        /// Pointer direction from the item centre, degrees clockwise from up (-180..180).
        degrees: f32,
    },
    /// A slider moved (fraction 0..1 of its range).
    SliderChanged {
        /// The slider.
        item: ItemId,
        /// New position.
        fraction: f32,
    },
    /// The text of an edit box changed.
    TextEdited(ItemId),
    /// Enter was pressed in an edit box.
    TextSubmitted(ItemId),
}

impl UiEvent {
    /// The item the event is about.
    pub fn item(&self) -> ItemId {
        match *self {
            UiEvent::Clicked(id)
            | UiEvent::Toggled(id, _)
            | UiEvent::TextEdited(id)
            | UiEvent::TextSubmitted(id) => id,
            UiEvent::Selected { item, .. }
            | UiEvent::Scrolled { item, .. }
            | UiEvent::DialTurned { item, .. }
            | UiEvent::SliderChanged { item, .. } => item,
        }
    }
}

/// Editing keys for [`UiState::key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Delete the last character.
    Backspace,
    /// Confirm.
    Enter,
    /// Leave the field.
    Escape,
}

/// Mutable UI state of the pages on screen.
#[derive(Debug, Clone, Default)]
pub struct UiState {
    /// Item under the pointer (interactive items only).
    pub hovered: Option<ItemId>,
    /// Item the pointer went down on.
    pub pressed: Option<ItemId>,
    /// Edit box with the keyboard focus.
    pub focus: Option<ItemId>,
    selected: HashSet<ItemId>,
    disabled: HashSet<ItemId>,
    /// Items shown highlighted without the pointer on them ([`UiState::set_lit`]).
    lit: HashSet<ItemId>,
    hidden: HashSet<ItemId>,
    values: HashMap<ItemId, usize>,
    texts: HashMap<ItemId, String>,
    lists: HashMap<ItemId, ListState>,
    sliders: HashMap<ItemId, f32>,
    angles: HashMap<ItemId, f32>,
    scroll: HashMap<ItemId, usize>,
    rects: HashMap<ItemId, Rect>,
    follow: HashMap<ItemId, ItemId>,
    offsets: HashMap<ItemId, (f32, f32)>,
    node_offsets: HashMap<NodeIndex, (f32, f32)>,
    turns: HashMap<NodeIndex, f32>,
    front: Vec<NodeIndex>,
    back: Vec<NodeIndex>,
    images: HashMap<ItemId, String>,
    crops: HashMap<ItemId, [f32; 4]>,
    highlight: HashMap<ItemId, (usize, [u8; 4])>,
    tints: HashMap<ItemId, [u8; 4]>,
    tabs: HashMap<ItemId, f32>,
    tabs_second: HashMap<ItemId, f32>,
    ticker: f32,
    dragging: Option<ItemId>,
}

impl UiState {
    /// The tint state of an item.
    pub fn interaction(&self, id: ItemId) -> Interaction {
        if self.disabled.contains(&id) {
            Interaction::Disabled
        } else if self.hovered == Some(id) || self.pressed == Some(id) || self.lit.contains(&id) {
            Interaction::Highlighted
        } else if self.selected.contains(&id) {
            Interaction::Selected
        } else {
            Interaction::Normal
        }
    }

    /// The bitmap look of a button: down only while the pointer that pressed it is still
    /// on it (dragged off it springs up), hovered without a press shows the hover look.
    pub fn button_look(&self, id: ItemId) -> ButtonLook {
        if self.disabled.contains(&id) {
            ButtonLook::Disabled
        } else if self.lit.contains(&id) || (self.pressed == Some(id) && self.hovered == Some(id)) {
            ButtonLook::Down
        } else if self.hovered == Some(id) && self.pressed.is_none() {
            ButtonLook::Hovered
        } else if self.selected.contains(&id) {
            ButtonLook::Selected
        } else {
            ButtonLook::Normal
        }
    }

    /// Shows an item highlighted (a button's `Mat 3`) whether or not the pointer is on it:
    /// a state the game lights, such as the optics card's accepted tick.
    pub fn set_lit(&mut self, id: ItemId, on: bool) {
        if on {
            self.lit.insert(id);
        } else {
            self.lit.remove(&id);
        }
    }

    /// Marks an item selected or not (check boxes: checked).
    pub fn set_selected(&mut self, id: ItemId, on: bool) {
        if on {
            self.selected.insert(id);
        } else {
            self.selected.remove(&id);
        }
    }

    /// True if selected (check boxes: checked).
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

    /// Replaces an item's text (e.g. a string filled with [`crate::format::format`], a
    /// mission briefing, a player name). `|` breaks lines as in the string tables.
    pub fn set_text(&mut self, id: ItemId, text: impl Into<String>) {
        self.texts.insert(id, text.into());
    }

    /// Goes back to the item's own `Text` string.
    pub fn clear_text(&mut self, id: ItemId) {
        self.texts.remove(&id);
    }

    /// The text set at run time, if any.
    pub fn text(&self, id: ItemId) -> Option<&str> {
        self.texts.get(&id).map(String::as_str)
    }

    /// Sets the rows of a list (selection and scroll are kept when still valid).
    pub fn set_rows(&mut self, id: ItemId, rows: Vec<String>) {
        let l = self.lists.entry(id).or_default();
        l.selected = l.selected.filter(|&s| s < rows.len());
        l.first = l.first.min(rows.len().saturating_sub(1));
        l.rows = rows;
    }

    /// Selects a row (and scrolls a vertical list so that it shows when `visible` rows fit).
    pub fn select_row(&mut self, id: ItemId, row: Option<usize>, visible: usize) {
        let l = self.lists.entry(id).or_default();
        l.selected = row.filter(|&r| r < l.rows.len());
        if let Some(r) = l.selected {
            let v = visible.max(1);
            if r < l.first {
                l.first = r;
            } else if r >= l.first + v {
                l.first = r + 1 - v;
            }
        }
    }

    /// A list's rows, selection and scroll.
    pub fn list(&self, id: ItemId) -> Option<&ListState> {
        self.lists.get(&id)
    }

    /// The selected row of a list.
    pub fn selected_row(&self, id: ItemId) -> Option<usize> {
        self.lists.get(&id).and_then(|l| l.selected)
    }

    /// Sets a slider position (fraction 0..1 of its range).
    pub fn set_slider(&mut self, id: ItemId, fraction: f32) {
        self.sliders.insert(id, fraction.clamp(0.0, 1.0));
    }

    /// The slider position if set at run time.
    pub fn slider(&self, id: ItemId) -> Option<f32> {
        self.sliders.get(&id).copied()
    }

    /// Turns a `Display=5` item (needle, knob) by `degrees` clockwise; use
    /// [`crate::dials::DialDef::angle`] to map a value.
    pub fn set_angle(&mut self, id: ItemId, degrees: f32) {
        self.angles.insert(id, degrees);
    }

    /// The angle of a `Display=5` item (0 by default).
    pub fn angle(&self, id: ItemId) -> f32 {
        self.angles.get(&id).copied().unwrap_or(0.0)
    }

    /// Scrolls a scroll text to its `line`-th line.
    pub fn set_scroll(&mut self, id: ItemId, line: usize) {
        self.scroll.insert(id, line);
    }

    /// First visible line of a scroll text.
    pub fn scroll(&self, id: ItemId) -> usize {
        self.scroll.get(&id).copied().unwrap_or(0)
    }

    /// Moves or resizes an item: `rect` (top-down canvas pixels of its page) replaces the
    /// layout's rectangle; the item keeps its piece's anchor. For leaves (a liquid column,
    /// a marker); children keep their own rectangles. `None` restores the layout's.
    pub fn set_canvas_rect(&mut self, id: ItemId, rect: Option<Rect>) {
        match rect {
            Some(r) => self.rects.insert(id, r),
            None => self.rects.remove(&id),
        };
    }

    /// The canvas rectangle set at run time, if any.
    pub fn canvas_rect(&self, id: ItemId) -> Option<Rect> {
        self.rects.get(&id).copied()
    }

    /// Shifts an item and its whole subtree by `(dx, dy)` canvas pixels (top-down), e.g. a
    /// slide-out panel pushed off the screen edge. Offsets of nested items add up;
    /// `None` (or a zero shift) restores the layout's place.
    pub fn set_offset(&mut self, id: ItemId, shift: Option<(f32, f32)>) {
        match shift {
            Some(s) if s != (0.0, 0.0) => self.offsets.insert(id, s),
            _ => self.offsets.remove(&id),
        };
    }

    /// The item's own shift (not including its parents').
    pub fn offset(&self, id: ItemId) -> Option<(f32, f32)> {
        self.offsets.get(&id).copied()
    }

    /// Shifts one node and its subtree, like [`UiState::set_offset`] but for that node
    /// alone: the packs give several chart sheets the same item id (OAE's lead-angle
    /// charts, its navigation-map sheets), and each is moved on its own. Adds to the id's
    /// shift; `None` (or zero) removes it.
    pub fn set_node_offset(&mut self, node: NodeIndex, shift: Option<(f32, f32)>) {
        match shift {
            Some(s) if s != (0.0, 0.0) => self.node_offsets.insert(node, s),
            _ => self.node_offsets.remove(&node),
        };
    }

    /// A node's own shift set by [`UiState::set_node_offset`].
    pub fn node_offset(&self, node: NodeIndex) -> Option<(f32, f32)> {
        self.node_offsets.get(&node).copied()
    }

    /// Turns a stretched picture (`Display=2`, e.g. a protractor disc) by `degrees`
    /// clockwise about its centre; 0 restores it. `Display=5` items use
    /// [`UiState::set_angle`].
    pub fn set_turn(&mut self, node: NodeIndex, degrees: f32) {
        if degrees.rem_euclid(360.0) == 0.0 {
            self.turns.remove(&node);
        } else {
            self.turns.insert(node, degrees.rem_euclid(360.0));
        }
    }

    /// The turn of a node set by [`UiState::set_turn`] (degrees clockwise, 0 by default).
    pub fn turn(&self, node: NodeIndex) -> f32 {
        self.turns.get(&node).copied().unwrap_or(0.0)
    }

    /// Brings a node and its subtree to the front of its page (drawn last, hit first);
    /// the last raised is front-most.
    pub fn raise(&mut self, node: NodeIndex) {
        self.front.retain(|&n| n != node);
        self.front.push(node);
    }

    /// Sends a node and its subtree to the back of its parent (drawn right after the
    /// parent, under its siblings); the last lowered is back-most.
    pub fn lower(&mut self, node: NodeIndex) {
        self.back.retain(|&n| n != node);
        self.back.push(node);
    }

    /// The lowered nodes, in the order lowered.
    pub fn back(&self) -> &[NodeIndex] {
        &self.back
    }

    /// The raised nodes, back to front.
    pub fn front(&self) -> &[NodeIndex] {
        &self.front
    }

    /// Shows the picture at a virtual path (e.g. a ship silhouette) stretched over the
    /// item instead of its layout material; `None` goes back to the material.
    pub fn set_image(&mut self, id: ItemId, path: Option<String>) {
        match path {
            Some(p) => self.images.insert(id, p),
            None => self.images.remove(&id),
        };
    }

    /// The picture set with [`UiState::set_image`].
    pub fn image(&self, id: ItemId) -> Option<&str> {
        self.images.get(&id).map(String::as_str)
    }

    /// Shows only part of the picture set with [`UiState::set_image`]: `u, v, w, h` as
    /// fractions of the texture (the layout's crop convention); `None` shows all of it.
    pub fn set_image_crop(&mut self, id: ItemId, crop: Option<[f32; 4]>) {
        match crop {
            Some(c) => self.crops.insert(id, c),
            None => self.crops.remove(&id),
        };
    }

    /// The crop set with [`UiState::set_image_crop`].
    pub fn image_crop(&self, id: ItemId) -> Option<[f32; 4]> {
        self.crops.get(&id).copied()
    }

    /// Draws `marker` (a frame such as the HUD's `Selection` or `Highlight`) over
    /// `target`: at the target's screen rectangle, after the rest of its page so that it
    /// shows on top. `None` returns it to its layout place.
    pub fn set_follow(&mut self, marker: ItemId, target: Option<ItemId>) {
        match target {
            Some(t) => self.follow.insert(marker, t),
            None => self.follow.remove(&marker),
        };
    }

    /// The item a marker follows.
    pub fn follow(&self, marker: ItemId) -> Option<ItemId> {
        self.follow.get(&marker).copied()
    }

    /// Draws the text of `id` from its `paragraph`-th `|`-separated paragraph on in
    /// `tint` (sRGB, straight alpha) instead of the item colour (the newest message of a
    /// log). `None` clears it.
    pub fn set_text_highlight(&mut self, id: ItemId, from: Option<(usize, [u8; 4])>) {
        match from {
            Some(h) => self.highlight.insert(id, h),
            None => self.highlight.remove(&id),
        };
    }

    /// The paragraph highlight of a text item.
    pub fn text_highlight(&self, id: ItemId) -> Option<(usize, [u8; 4])> {
        self.highlight.get(&id).copied()
    }

    /// Draws a bitmap item tinted `tint` (sRGB, straight alpha) instead of its `Color`
    /// (the weapons page's red extra-reserve plates); `None` restores the layout's.
    pub fn set_tint(&mut self, id: ItemId, tint: Option<[u8; 4]>) {
        match tint {
            Some(t) => self.tints.insert(id, t),
            None => self.tints.remove(&id),
        };
    }

    /// The run-time tint of a bitmap item, if any.
    pub fn tint(&self, id: ItemId) -> Option<[u8; 4]> {
        self.tints.get(&id).copied()
    }

    /// Sets the tab stops of a text item (every `px` canvas pixels: the help page's key
    /// column, [`crate::draw::TextStyle::tab`]); `None` clears them.
    pub fn set_text_tab(&mut self, id: ItemId, px: Option<f32>) {
        match px {
            Some(p) => self.tabs.insert(id, p),
            None => self.tabs.remove(&id),
        };
    }

    /// Sets the second column of a text item (the line's second run of TABs; the damage
    /// page's time column); `None` clears it.
    pub fn set_text_tab_second(&mut self, id: ItemId, px: Option<f32>) {
        match px {
            Some(p) => self.tabs_second.insert(id, p),
            None => self.tabs_second.remove(&id),
        };
    }

    /// The second column of a text item, if set.
    pub fn text_tab_second(&self, id: ItemId) -> Option<f32> {
        self.tabs_second.get(&id).copied()
    }

    /// The tab stops of a text item, if set.
    pub fn text_tab(&self, id: ItemId) -> Option<f32> {
        self.tabs.get(&id).copied()
    }

    /// Advances animations (the main-menu ticker) by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.ticker += dt.max(0.0);
    }

    /// Seconds of animation time so far (ticker position).
    pub fn ticker_time(&self) -> f32 {
        self.ticker
    }

    /// Hides the modal pop-ups of a page: groups (below the page) covering at least 90 %
    /// of the canvas, i.e. a dialog with its full-screen click-capture layer. The game
    /// shows them on events; a screen starts without them. Our heuristic.
    pub fn hide_modal_groups(&mut self, tree: &UiTree, page: NodeIndex) {
        for node in modal_groups(tree, page) {
            self.hidden.insert(tree.layout.items[node].id);
        }
    }

    /// The topmost visible, enabled, interactive item at a screen point. `placed` is in
    /// draw order (later = on top).
    pub fn hit_test(&self, tree: &UiTree, placed: &[Placed], x: f32, y: f32) -> Option<ItemId> {
        self.hit(tree, placed, x, y)
            .map(|p| tree.layout.items[p.node].id)
    }

    fn hit<'p>(&self, tree: &UiTree, placed: &'p [Placed], x: f32, y: f32) -> Option<&'p Placed> {
        placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y) && is_interactive(tree, p.node))
            .find(|p| !self.disabled.contains(&tree.layout.items[p.node].id))
    }

    /// Pointer moved: updates the hovered item; while a slider is dragged, moves it.
    pub fn pointer_moved(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
    ) -> Option<UiEvent> {
        self.hovered = self.hit_test(tree, placed, x, y);
        let id = self.dragging?;
        let p = placed.iter().find(|p| tree.layout.items[p.node].id == id)?;
        Some(self.drag(tree, p, x, y))
    }

    fn drag(&mut self, tree: &UiTree, p: &Placed, x: f32, y: f32) -> UiEvent {
        let item = &tree.layout.items[p.node];
        if item.kind == ItemKind::Slider {
            return self.drag_slider(tree, p, x, y);
        }
        let (cx, cy) = (p.rect.x + p.rect.w * 0.5, p.rect.y + p.rect.h * 0.5);
        UiEvent::DialTurned {
            item: item.id,
            degrees: (x - cx).atan2(cy - y).to_degrees(),
        }
    }

    fn drag_slider(&mut self, tree: &UiTree, p: &Placed, x: f32, y: f32) -> UiEvent {
        let item = &tree.layout.items[p.node];
        let f = self.slider(item.id).unwrap_or(0.0);
        let layout = widgets::slider(item, p.rect, f);
        let (steps, _) = widgets::slider_steps(item);
        let raw = layout.fraction_at(x, y);
        let fraction = (raw * steps as f32).round() / steps as f32;
        self.set_slider(item.id, fraction);
        UiEvent::SliderChanged {
            item: item.id,
            fraction,
        }
    }

    /// Primary button pressed. Sliders and dials (`Display=5` items the pointer can
    /// focus) start a drag and jump to the pointer.
    pub fn pointer_pressed(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
    ) -> Option<UiEvent> {
        let hit = self.hit(tree, placed, x, y).copied();
        self.hovered = hit.map(|p| tree.layout.items[p.node].id);
        self.pressed = self.hovered;
        let p = hit?;
        let item = &tree.layout.items[p.node];
        if item.kind == ItemKind::Slider || item.display == Some(5) {
            self.dragging = Some(item.id);
            return Some(self.drag(tree, &p, x, y));
        }
        None
    }

    /// Primary button released: the event of a click (pressed and released on the same
    /// item). Clicking selects: check boxes toggle; items with `IdGroup` != 0 (radio
    /// groups, tab rows) select exclusively among their siblings with the same group id;
    /// list rows select, list arrows scroll (vertical) or step the value (horizontal);
    /// edit boxes take the keyboard focus.
    pub fn pointer_released(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
    ) -> Option<UiEvent> {
        let hit = self.hit(tree, placed, x, y).copied();
        let pressed = self.pressed.take();
        let was_dragging = self.dragging.take();
        self.hovered = hit.map(|p| tree.layout.items[p.node].id);
        if was_dragging.is_some() {
            return None;
        }
        let p = hit.filter(|p| Some(tree.layout.items[p.node].id) == pressed)?;
        let node = p.node;
        let item = &tree.layout.items[node];
        let id = item.id;
        if item.kind != ItemKind::EditBox {
            self.focus = None;
        }
        match (item.kind, item.id_group) {
            (ItemKind::CheckBox, _) => {
                let on = !self.is_selected(id);
                self.set_selected(id, on);
                Some(UiEvent::Toggled(id, on))
            }
            (ItemKind::ListBox | ItemKind::HorizListBox, _) => self.list_click(tree, &p, x, y),
            (ItemKind::EditBox, _) => {
                self.focus = Some(id);
                Some(UiEvent::Clicked(id))
            }
            (ItemKind::ScrollText, _) => Some(UiEvent::Clicked(id)),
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
                Some(UiEvent::Clicked(id))
            }
            (ItemKind::Radio, _) => {
                self.selected.insert(id);
                Some(UiEvent::Clicked(id))
            }
            _ => Some(UiEvent::Clicked(id)),
        }
    }

    fn list_click(&mut self, tree: &UiTree, p: &Placed, x: f32, y: f32) -> Option<UiEvent> {
        let item = &tree.layout.items[p.node];
        let id = item.id;
        let layout = widgets::list(item, p.rect, p.scale);
        let visible = layout.rows.len();
        let horizontal = item.kind == ItemKind::HorizListBox;
        let l = self.lists.entry(id).or_default();
        let n = l.rows.len();
        let dir: Option<isize> = if layout.prev.is_some_and(|r| r.contains(x, y)) {
            Some(-1)
        } else if layout.next.is_some_and(|r| r.contains(x, y)) {
            Some(1)
        } else {
            None
        };
        if let Some(d) = dir {
            if n == 0 {
                return None;
            }
            if horizontal {
                let cur = l.selected.unwrap_or(0) as isize;
                let row = (cur + d).clamp(0, n as isize - 1) as usize;
                l.selected = Some(row);
                return Some(UiEvent::Selected { item: id, row });
            }
            let max_first = n.saturating_sub(visible);
            let first = (l.first as isize + d).clamp(0, max_first as isize) as usize;
            l.first = first;
            return Some(UiEvent::Scrolled { item: id, first });
        }
        if horizontal {
            return Some(UiEvent::Clicked(id));
        }
        let i = layout.rows.iter().position(|r| r.contains(x, y))?;
        let row = l.first + i;
        (row < n).then(|| {
            l.selected = Some(row);
            UiEvent::Selected { item: id, row }
        })
    }

    /// Mouse wheel over a list or scroll text: scrolls by `lines` (positive = down). A
    /// scroll text's first line is limited when it is drawn.
    pub fn wheel(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
        lines: i32,
    ) -> Option<UiEvent> {
        // Lists, scroll texts and wrapped static texts (briefings) scroll.
        let p = *placed.iter().rev().find(|p| {
            let item = &tree.layout.items[p.node];
            p.rect.contains(x, y)
                && self.is_visible(item.id)
                && (matches!(item.kind, ItemKind::ListBox | ItemKind::ScrollText)
                    || (item.kind == ItemKind::StaticText
                        && item.text_flags.unwrap_or(0) & crate::draw::TEXT_WRAP != 0))
        })?;
        let item = &tree.layout.items[p.node];
        let id = item.id;
        match item.kind {
            ItemKind::ListBox => {
                let visible = widgets::list(item, p.rect, p.scale).rows.len();
                let l = self.lists.entry(id).or_default();
                let max_first = l.rows.len().saturating_sub(visible);
                let first = (l.first as i64 + i64::from(lines)).clamp(0, max_first as i64) as usize;
                (first != l.first).then(|| {
                    l.first = first;
                    UiEvent::Scrolled { item: id, first }
                })
            }
            ItemKind::ScrollText | ItemKind::StaticText => {
                let cur = self.scroll(id) as i64;
                let first = (cur + i64::from(lines)).max(0) as usize;
                self.set_scroll(id, first);
                Some(UiEvent::Scrolled { item: id, first })
            }
            _ => None,
        }
    }

    /// Types text into the focused edit box (at most `TextMaxLen` characters when the
    /// item has it).
    pub fn text_input(&mut self, tree: &UiTree, text: &str) -> Option<UiEvent> {
        let id = self.focus?;
        let max = tree
            .node(id)
            .and_then(|n| widgets::key_f32(&tree.layout.items[n], "TextMaxLen"))
            .map_or(usize::MAX, |m| m.max(1.0) as usize);
        let s = self.texts.entry(id).or_default();
        let mut changed = false;
        for c in text.chars().filter(|c| !c.is_control()) {
            if s.chars().count() < max {
                s.push(c);
                changed = true;
            }
        }
        changed.then_some(UiEvent::TextEdited(id))
    }

    /// An editing key for the focused edit box.
    pub fn key(&mut self, key: Key) -> Option<UiEvent> {
        let id = self.focus?;
        match key {
            Key::Backspace => {
                let s = self.texts.entry(id).or_default();
                s.pop().map(|_| UiEvent::TextEdited(id))
            }
            Key::Enter => Some(UiEvent::TextSubmitted(id)),
            Key::Escape => {
                self.focus = None;
                None
            }
        }
    }
}

/// The modal pop-up groups of a page (see [`UiState::hide_modal_groups`]).
pub fn modal_groups(tree: &UiTree, page: NodeIndex) -> Vec<NodeIndex> {
    let canvas = tree.canvas(page);
    tree.subtree(page)
        .into_iter()
        .filter(|&node| {
            tree.layout.items[node].kind == ItemKind::Group
                && tree.nodes[node]
                    .rect
                    .is_some_and(|r| r.w >= 0.9 * canvas.width && r.h >= 0.9 * canvas.height)
        })
        .collect()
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
        [G0A I6]\r\nType=1029\r\nItemID=0xA000005\r\nParentID=0xA000000\r\nPos=500,768,100,50\r\n\
        [G0A I8]\r\nType=1037\r\nItemID=0xA000007\r\nParentID=0xA000000\r\nPos=0,600,300,100\r\nMaterials=12\r\nMat 8=u.tga\r\nMat 10=d.tga\r\nVisibleItems=4\r\n\
        [G0A I9]\r\nType=1041\r\nItemID=0xA000008\r\nParentID=0xA000000\r\nPos=400,600,200,32\r\nMaterials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\n\
        [G0A I10]\r\nType=1034\r\nItemID=0xA000009\r\nParentID=0xA000000\r\nPos=0,400,200,16\r\nSliderNumSteps=10\r\n\
        [G0A I11]\r\nType=1035\r\nItemID=0xA00000A\r\nParentID=0xA000000\r\nPos=0,300,200,30\r\nTextMaxLen=3\r\n\
        [G0A I12]\r\nType=1032\r\nItemID=0xA00000B\r\nParentID=0xA000000\r\nPos=700,768,100,50\r\n";

    /// A push button: hover is not down; a press is; dragged off it springs up and the
    /// release clicks nothing; a release on it clicks.
    #[test]
    fn button_down_only_while_pressed_on_it() {
        let (t, p) = setup();
        let b = ItemId(0x0A00_000B);
        let mut s = UiState::default();
        assert_eq!(s.button_look(b), ButtonLook::Normal);
        s.pointer_moved(&t, &p, 750.0, 10.0);
        assert_eq!(s.button_look(b), ButtonLook::Hovered);
        s.pointer_pressed(&t, &p, 750.0, 10.0);
        assert_eq!(s.button_look(b), ButtonLook::Down);
        assert_eq!(
            s.pointer_released(&t, &p, 750.0, 10.0),
            Some(UiEvent::Clicked(b))
        );
        assert_eq!(s.button_look(b), ButtonLook::Hovered);
        s.pointer_pressed(&t, &p, 750.0, 10.0);
        s.pointer_moved(&t, &p, 950.0, 10.0);
        assert_eq!(s.button_look(b), ButtonLook::Normal);
        s.pointer_moved(&t, &p, 750.0, 10.0);
        assert_eq!(s.button_look(b), ButtonLook::Down);
        s.pointer_moved(&t, &p, 950.0, 10.0);
        assert_eq!(s.pointer_released(&t, &p, 950.0, 10.0), None);
        assert_eq!(s.button_look(b), ButtonLook::Normal);
        // Lit by the game: down without the pointer; disabled wins.
        s.set_lit(b, true);
        assert_eq!(s.button_look(b), ButtonLook::Down);
        s.set_enabled(b, false);
        assert_eq!(s.button_look(b), ButtonLook::Disabled);
        // Hover slots: the data's slot 2, else the only highlight (slot 3).
        assert_eq!(ButtonLook::Hovered.slots()[..2], [2, 3]);
        assert_eq!(ButtonLook::Down.slots()[0], 3);
    }

    fn setup() -> (UiTree, Vec<Placed>) {
        let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let placed = (1..t.nodes.len())
            .map(|n| Placed {
                node: n,
                rect: t.nodes[n].rect.unwrap(),
                scale: 1.0,
            })
            .collect();
        (t, placed)
    }

    fn click(s: &mut UiState, t: &UiTree, p: &[Placed], x: f32, y: f32) -> Option<UiEvent> {
        s.pointer_pressed(t, p, x, y);
        s.pointer_released(t, p, x, y)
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
            Some(UiEvent::Clicked(ItemId(0x0A00_0002)))
        );
        click(&mut s, &t, &p, 110.0, 10.0);
        assert!(!s.is_selected(ItemId(0x0A00_0002)));
        assert!(s.is_selected(ItemId(0x0A00_0003)));
        s.pointer_moved(&t, &p, 900.0, 10.0);
        assert_eq!(s.interaction(ItemId(0x0A00_0003)), Interaction::Selected);
        // Check box toggles; release elsewhere is no click.
        assert_eq!(
            click(&mut s, &t, &p, 310.0, 10.0),
            Some(UiEvent::Toggled(ItemId(0x0A00_0004), true))
        );
        s.pointer_pressed(&t, &p, 310.0, 10.0);
        assert_eq!(s.pointer_released(&t, &p, 10.0, 10.0), None);
        assert!(s.is_selected(ItemId(0x0A00_0004)));
    }

    #[test]
    fn lists_select_scroll_and_step() {
        let (t, p) = setup();
        let mut s = UiState::default();
        let list = ItemId(0x0A00_0007);
        s.set_rows(list, (0..10).map(|i| format!("row {i}")).collect());
        // Rows are 25 high from top-down y 168; second row.
        assert_eq!(
            click(&mut s, &t, &p, 10.0, 168.0 + 30.0),
            Some(UiEvent::Selected { item: list, row: 1 })
        );
        // Down arrow at the bottom right scrolls.
        assert_eq!(
            click(&mut s, &t, &p, 290.0, 265.0),
            Some(UiEvent::Scrolled {
                item: list,
                first: 1
            })
        );
        assert_eq!(
            s.wheel(&t, &p, 10.0, 200.0, 10),
            Some(UiEvent::Scrolled {
                item: list,
                first: 6
            })
        );
        s.select_row(list, Some(2), 4);
        assert_eq!(s.list(list).unwrap().first, 2);
        let sel = ItemId(0x0A00_0008);
        s.set_rows(sel, vec!["English".into(), "German".into()]);
        assert_eq!(
            click(&mut s, &t, &p, 590.0, 180.0),
            Some(UiEvent::Selected { item: sel, row: 1 })
        );
        assert_eq!(
            click(&mut s, &t, &p, 590.0, 180.0),
            Some(UiEvent::Selected { item: sel, row: 1 }),
            "clamped at the end"
        );
    }

    #[test]
    fn sliders_drag_in_steps_and_edit_boxes_type() {
        let (t, p) = setup();
        let mut s = UiState::default();
        let slider = ItemId(0x0A00_0009);
        let y = 368.0 + 8.0;
        assert!(matches!(
            s.pointer_pressed(&t, &p, 8.0, y),
            Some(UiEvent::SliderChanged { fraction, .. }) if fraction == 0.0
        ));
        let ev = s.pointer_moved(&t, &p, 100.0, y);
        assert!(
            matches!(ev, Some(UiEvent::SliderChanged { item, fraction }) if item == slider && (fraction - 0.5).abs() < 1e-6)
        );
        assert_eq!(s.pointer_released(&t, &p, 100.0, y), None);
        assert_eq!(s.pointer_moved(&t, &p, 190.0, y), None, "drag ended");
        let edit = ItemId(0x0A00_000A);
        click(&mut s, &t, &p, 10.0, 470.0);
        assert_eq!(s.focus, Some(edit));
        s.text_input(&t, "Hans");
        assert_eq!(s.text(edit), Some("Han"), "TextMaxLen");
        s.key(Key::Backspace);
        assert_eq!(s.text(edit), Some("Ha"));
        assert_eq!(s.key(Key::Enter), Some(UiEvent::TextSubmitted(edit)));
    }
}
