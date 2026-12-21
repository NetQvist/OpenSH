use super::*;

impl UiState {
    /// The topmost visible, enabled, interactive item at a screen point. `placed` is in
    /// draw order (later = on top).
    pub fn hit_test(&self, tree: &UiTree, placed: &[Placed], x: f32, y: f32) -> Option<ItemId> {
        self.hit(tree, placed, x, y)
            .map(|p| tree.layout.items[p.node].id)
    }

    pub(super) fn hit<'p>(
        &self,
        tree: &UiTree,
        placed: &'p [Placed],
        x: f32,
        y: f32,
    ) -> Option<&'p Placed> {
        placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y) && is_interactive(tree, p.node))
            .find(|p| !self.disabled.contains(&tree.layout.items[p.node].id))
    }

    /// Pointer moved: updates the hovered item (the keyboard focus follows it onto a new
    /// control); while a slider is dragged, moves it.
    pub fn pointer_moved(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        x: f32,
        y: f32,
    ) -> Option<UiEvent> {
        let before = self.hovered;
        self.hovered = self.hit_test(tree, placed, x, y);
        self.pointer_over(before, x, y);
        let id = self.dragging?;
        let p = placed.iter().find(|p| tree.layout.items[p.node].id == id)?;
        Some(self.drag(tree, p, x, y))
    }

    pub(super) fn drag(&mut self, tree: &UiTree, p: &Placed, x: f32, y: f32) -> UiEvent {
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

    pub(super) fn drag_slider(&mut self, tree: &UiTree, p: &Placed, x: f32, y: f32) -> UiEvent {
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
    /// focus) start a drag and jump to the pointer; a list's arrow steps at once and repeats
    /// while held ([`UiState::tick`]).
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
        if let Some(step) = self.arrow_press(tree, &p, x, y) {
            return step;
        }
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
    /// list rows select (a second click on the row within [`ROW_DOUBLE_CLICK_SECONDS`]
    /// activates it), list arrows scroll (vertical) or step the value (horizontal) when
    /// pressed; edit boxes take the typed text. The clicked control takes the keyboard
    /// focus.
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
        let held_arrow = self.keyboard.hold.take();
        self.hovered = hit.map(|p| tree.layout.items[p.node].id);
        if was_dragging.is_some() || held_arrow.is_some() {
            return None;
        }
        let p = hit.filter(|p| Some(tree.layout.items[p.node].id) == pressed)?;
        let item = &tree.layout.items[p.node];
        self.take_key_focus(item.id);
        match item.kind {
            ItemKind::ListBox | ItemKind::HorizListBox => {
                self.focus = None;
                self.list_click(tree, &p, x, y)
            }
            _ => self.activate_node(tree, p.node),
        }
    }

    /// What a click on a control does (also Enter on the focused one): check boxes toggle,
    /// `IdGroup` siblings select exclusively, radios select, edit boxes take the typed
    /// text; every other control is clicked.
    pub(super) fn activate_node(&mut self, tree: &UiTree, node: NodeIndex) -> Option<UiEvent> {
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

    pub(super) fn list_click(
        &mut self,
        tree: &UiTree,
        p: &Placed,
        x: f32,
        y: f32,
    ) -> Option<UiEvent> {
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
            return self.arrow_step(id, d, horizontal, visible, true);
        }
        if horizontal {
            return Some(UiEvent::Clicked(id));
        }
        let i = layout.rows.iter().position(|r| r.contains(x, y))?;
        let row = l.first + i;
        if row >= n {
            return None;
        }
        l.selected = Some(row);
        Some(self.row_clicked(id, row))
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

    /// An editing key for the edit box taking typed text (the navigation keys do nothing
    /// here: [`UiState::nav_key`]).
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
            Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End
            | Key::Tab => None,
        }
    }
}
