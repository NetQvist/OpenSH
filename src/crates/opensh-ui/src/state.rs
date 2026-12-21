//! Run-time state of the items on screen and pointer/keyboard handling. No game logic:
//! screens fill in values (texts, list rows, slider positions, needle angles, which groups
//! show) and react to the [`UiEvent`]s returned by the input methods.
//!
//! The four tint states follow `CmdStatesColors`/`StatesColors` in the layout file: not
//! selectable, selectable, selected, highlighted (`notes/formats/menu-ini/README.md`, order Likely).
//! Widget readings (check box slots, list arrows, slider thumbs) are in [`crate::widgets`].
//! Keyboard focus, the arrow keys' moves between controls, the list and selector keys, the
//! held list arrow's repeat and the row double click are in `state/focus.rs`. Show and
//! hide fades, list reveals, scrambled selector texts and typed or counted texts run in
//! `state/anim.rs`.

use std::collections::{HashMap, HashSet};

use opensh_formats::menu::{ItemId, ItemKind};

use crate::tree::{NodeIndex, Rect, UiTree};
use crate::widgets;

mod anim;
mod focus;
mod pointer;

pub use focus::{ARROW_REPEAT_SECONDS, Direction, ROW_DOUBLE_CLICK_SECONDS};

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
    /// A list row or selector value was activated: a double click on a row, or Enter on a
    /// focused list or selector. Screens map it to their default action (start, load).
    Activated {
        /// The list.
        item: ItemId,
        /// The row.
        row: usize,
    },
    /// Left or Right on a focused vertical list: the previous (`forward` false) or next
    /// entry of what the list shows (screens that page through something use it).
    Stepped {
        /// The list.
        item: ItemId,
        /// Next (true) or previous.
        forward: bool,
    },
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
            | UiEvent::SliderChanged { item, .. }
            | UiEvent::Activated { item, .. }
            | UiEvent::Stepped { item, .. } => item,
        }
    }
}

/// The interface's keys: editing keys for an edit box ([`UiState::key`]) and the
/// navigation keys of the keyboard focus ([`UiState::nav_key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Delete the last character.
    Backspace,
    /// Confirm; activates the focused control.
    Enter,
    /// Leave the field.
    Escape,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
    /// Tab: the next control in reading order.
    Tab,
}

/// Mutable UI state of the pages on screen.
#[derive(Debug, Clone, Default)]
pub struct UiState {
    /// Item under the pointer (interactive items only).
    pub hovered: Option<ItemId>,
    /// Item the pointer went down on.
    pub pressed: Option<ItemId>,
    /// Edit box taking typed text (its keyboard focus).
    pub focus: Option<ItemId>,
    /// The keyboard focus of the controls, a held list arrow and the last row click
    /// (`state/focus.rs`).
    keyboard: focus::Keyboard,
    selected: HashSet<ItemId>,
    disabled: HashSet<ItemId>,
    /// Items shown highlighted without the pointer on them ([`UiState::set_lit`]).
    lit: HashSet<ItemId>,
    hidden: HashSet<ItemId>,
    values: HashMap<ItemId, usize>,
    texts: HashMap<ItemId, String>,
    masked: HashSet<ItemId>,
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
    fills: HashMap<ItemId, (usize, f32)>,
    tabs: HashMap<ItemId, f32>,
    tabs_second: HashMap<ItemId, f32>,
    insets: HashMap<ItemId, (f32, f32)>,
    text_scales: HashMap<ItemId, f32>,
    ticker: f32,
    dragging: Option<ItemId>,
    /// Fades, reveals, scrambles and text animations (`state/anim.rs`).
    anim: anim::Animations,
}

impl UiState {
    /// The tint state of an item.
    pub fn interaction(&self, id: ItemId) -> Interaction {
        if self.disabled.contains(&id) {
            Interaction::Disabled
        } else if self.pointer_lit(id)
            || self.pressed == Some(id)
            || self.lit.contains(&id)
            || self.focus_lit(id)
        {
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
        } else if (self.pointer_lit(id) || self.focus_lit(id)) && self.pressed.is_none() {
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

    /// Shows or hides an item (and with it its subtree) at once; a fade of it
    /// ([`UiState::show`]) ends.
    pub fn set_visible(&mut self, id: ItemId, on: bool) {
        self.stop_fade(id);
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

    /// Masks an edit box: it draws one `*` per character while the text stays plain in
    /// the state (a password box; the data's items carry no such flag, *our choice*).
    pub fn set_masked(&mut self, id: ItemId, on: bool) {
        if on {
            self.masked.insert(id);
        } else {
            self.masked.remove(&id);
        }
    }

    /// True for a masked edit box ([`UiState::set_masked`]).
    pub fn is_masked(&self, id: ItemId) -> bool {
        self.masked.contains(&id)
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

    /// Draws the text of `id` at `scale` times its font's size (the message log's text
    /// size); wrapping and the lines that fit follow the larger or smaller glyphs. `None`
    /// or 1 restores the layout's size.
    pub fn set_text_scale(&mut self, id: ItemId, scale: Option<f32>) {
        match scale.filter(|s| s.is_finite() && *s > 0.0 && (*s - 1.0).abs() > 1e-6) {
            Some(s) => self.text_scales.insert(id, s),
            None => self.text_scales.remove(&id),
        };
    }

    /// The text scale of a text item (1 unless set).
    pub fn text_scale(&self, id: ItemId) -> f32 {
        self.text_scales.get(&id).copied().unwrap_or(1.0)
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

    /// Draws a second cell of a bitmap array over its shown one, from the left edge across
    /// `fraction` (0..=1) of the item's width (the weapons page's progress on a place at
    /// work); `None` removes it.
    pub fn set_fill(&mut self, id: ItemId, fill: Option<(usize, f32)>) {
        match fill {
            Some((cell, f)) => self.fills.insert(id, (cell, f.clamp(0.0, 1.0))),
            None => self.fills.remove(&id),
        };
    }

    /// The second cell drawn over a bitmap array and the share of its width, if any.
    pub fn fill(&self, id: ItemId) -> Option<(usize, f32)> {
        self.fills.get(&id).copied()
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

    /// Draws a text item's text `(dx, dy)` canvas pixels inside its box on every side
    /// (its bitmap keeps the whole box); `None` clears it.
    pub fn set_text_inset(&mut self, id: ItemId, inset: Option<(f32, f32)>) {
        match inset {
            Some(i) => self.insets.insert(id, i),
            None => self.insets.remove(&id),
        };
    }

    /// The text inset of an item, if set ([`UiState::set_text_inset`]).
    pub fn text_inset(&self, id: ItemId) -> Option<(f32, f32)> {
        self.insets.get(&id).copied()
    }

    /// The tab stops of a text item, if set.
    pub fn text_tab(&self, id: ItemId) -> Option<f32> {
        self.tabs.get(&id).copied()
    }

    /// Advances animations (the main-menu ticker, fades, reveals, scrambles, typed and
    /// counted texts) and a list arrow held by the pointer (its repeated steps wait in
    /// [`UiState::take_repeats`]) by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.ticker += dt.max(0.0);
        self.repeat_arrow(dt.max(0.0));
        self.tick_animations(dt.max(0.0));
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
mod tests;
