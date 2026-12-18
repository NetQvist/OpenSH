use super::*;

/// The help page shown over a screen (the key table's `Help` in the front end's contexts).
#[derive(Debug)]
pub(super) struct HelpOverlay {
    pub(super) view: crate::hud::help::HelpView,
    pub(super) state: UiState,
}

#[derive(Debug)]
pub(super) struct Entry {
    pub(super) screen: Box<dyn Screen>,
    pub(super) state: UiState,
    pub(super) pages: Vec<NodeIndex>,
}

/// The screens on screen: a stack (the top one is shown and gets input) plus an optional
/// message box.
#[derive(Debug)]
pub struct ScreenStack {
    pub(super) stack: Vec<Entry>,
    pub(super) dialog: Option<(Dialog, UiState)>,
    /// The help page over the top screen (and its message box), if open.
    pub(super) help: Option<HelpOverlay>,
    pub(super) placed: Vec<Placed>,
    pub(super) hovered: Option<ItemId>,
    /// The pointer's last position (screen pixels), for tooltips.
    pub(super) pointer: Option<(f32, f32)>,
    /// Data the screens edit.
    pub data: FrontEndData,
    /// Interface sounds asked for since the last [`ScreenStack::take_sounds`].
    sounds: Vec<crate::sound::UiSound>,
}

impl ScreenStack {
    /// A stack with `root` entered.
    pub fn new(ui: &mut Ui, data: FrontEndData, root: Box<dyn Screen>) -> ScreenStack {
        let mut s = ScreenStack {
            stack: Vec::new(),
            dialog: None,
            help: None,
            placed: Vec::new(),
            hovered: None,
            pointer: None,
            data,
            sounds: Vec::new(),
        };
        let mut actions = Vec::new();
        s.push(ui, root, &mut actions);
        s
    }

    /// The interface sounds the inputs since the last call asked for (button clicks, check
    /// boxes).
    pub fn take_sounds(&mut self) -> Vec<crate::sound::UiSound> {
        std::mem::take(&mut self.sounds)
    }

    /// The name of the screen on top.
    pub fn current(&self) -> &'static str {
        self.stack.last().map_or("", |e| e.screen.name())
    }

    /// The open message box, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref().map(|(d, _)| d)
    }

    /// The open message box's item state (texts, shown answers, its place; for tests and
    /// debugging).
    pub fn dialog_state(&self) -> Option<&UiState> {
        self.dialog.as_ref().map(|(_, s)| s)
    }

    /// The pages drawn (bottom to top), the message box group last.
    pub fn pages(&self, ui: &Ui) -> Vec<NodeIndex> {
        let mut pages = self.stack.last().map_or(Vec::new(), |e| e.pages.clone());
        if self.dialog.is_some()
            && let Some(n) = ui.tree.node(ItemId(message::GROUP))
        {
            pages.push(n);
        }
        if let Some(n) = self.help.as_ref().and_then(|h| h.view.page) {
            pages.push(n);
        }
        pages
    }

    /// The help page is open over the screen.
    pub fn help_open(&self) -> bool {
        self.help.is_some()
    }

    /// Opens the data's help page over the screen (and its message box), on its first
    /// section; the page closes with its Close button, Escape or the help key again. Does
    /// nothing when the layout has no help page or it is open.
    pub fn open_help(&mut self, ui: &Ui) {
        if self.help.is_some() || self.stack.is_empty() {
            return;
        }
        let mut hot = std::collections::HashMap::new();
        let mut view = crate::hud::help::HelpView::bind(&ui.tree, &mut hot);
        let Some(page) = view.page else {
            return;
        };
        let mut state = Self::fresh_state(ui, &[page]);
        view.show(ui, &mut state, 1);
        self.help = Some(HelpOverlay { view, state });
        self.placed.clear();
    }

    /// The text the help page's list shows (for scripted input and tests).
    pub fn help_text(&self, list: ItemId) -> Option<String> {
        self.help
            .as_ref()
            .and_then(|h| h.state.text(list).map(str::to_string))
    }

    pub(super) fn is_help_key(&self, chord: &str) -> bool {
        self.data.help_keys.iter().any(|k| k == chord)
    }

    /// Input while the help page is open: it takes everything; its section buttons choose
    /// a section, Close, Escape and the help key close it.
    pub(super) fn handle_help(&mut self, ui: &Ui, input: Input) {
        let help_key = matches!(&input, Input::Chord(name) if self.is_help_key(name));
        let Some(h) = self.help.as_mut() else {
            return;
        };
        let group = h.view.page;
        let placed: Vec<Placed> = self
            .placed
            .iter()
            .filter(|p| Some(ui.tree.nodes[p.node].root) == group)
            .copied()
            .collect();
        let tree = &ui.tree;
        let clicked = match input {
            Input::PointerMoved { x, y } => {
                h.state.pointer_moved(tree, &placed, x, y);
                None
            }
            Input::PointerDown { x, y } => {
                h.state.pointer_pressed(tree, &placed, x, y);
                None
            }
            Input::PointerUp { x, y } => match h.state.pointer_released(tree, &placed, x, y) {
                Some(UiEvent::Clicked(id)) => Some(id),
                _ => None,
            },
            Input::Wheel { x, y, lines } => {
                h.state.wheel(tree, &placed, x, y, lines);
                None
            }
            Input::Key(Key::Escape) => h.view.close,
            Input::Chord(_) if help_key => h.view.close,
            _ => None,
        };
        let Some(id) = clicked else {
            return;
        };
        if Some(id) == h.view.close {
            self.help = None;
            self.placed.clear();
        } else if let Some(&(_, n)) = h.view.sections.iter().find(|(i, _)| *i == id) {
            h.view.show(ui, &mut h.state, n);
        }
    }

    /// The top screen's item state (for tests and debugging).
    pub fn state(&self) -> Option<&UiState> {
        self.stack.last().map(|e| &e.state)
    }

    pub(super) fn resolve_pages(ui: &Ui, screen: &dyn Screen) -> Vec<NodeIndex> {
        screen
            .pages()
            .into_iter()
            .filter_map(|p| {
                let n = ui.tree.find_page(p);
                if n.is_none() {
                    tracing::warn!(page = p, "ui: screen page missing");
                }
                n
            })
            .collect()
    }

    pub(super) fn fresh_state(ui: &Ui, pages: &[NodeIndex]) -> UiState {
        let mut state = UiState::default();
        for &p in pages {
            state.hide_modal_groups(&ui.tree, p);
            // The selection marker (`Sel`, an orange frame) is moved by the engine onto
            // the item in focus; it starts hidden (ours).
            for n in ui.tree.subtree(p) {
                let item = &ui.tree.layout.items[n];
                if find::is_named(&ui.tree, n, "sel") {
                    state.set_visible(item.id, false);
                }
            }
        }
        state
    }

    pub(super) fn push(&mut self, ui: &mut Ui, screen: Box<dyn Screen>, actions: &mut Vec<Action>) {
        let pages = Self::resolve_pages(ui, screen.as_ref());
        let state = Self::fresh_state(ui, &pages);
        self.stack.push(Entry {
            screen,
            state,
            pages,
        });
        self.enter_top(ui, false, actions);
    }

    pub(super) fn enter_top(&mut self, ui: &mut Ui, again: bool, actions: &mut Vec<Action>) {
        let Some(e) = self.stack.last_mut() else {
            return;
        };
        let mut cx = ScreenCtx {
            ui,
            state: &mut e.state,
            data: &mut self.data,
            pages: &e.pages,
            actions,
        };
        e.screen.enter(&mut cx, again);
        if !again {
            actions.push(Action::Entered(e.screen.name()));
        }
        self.placed.clear();
    }

    pub(super) fn apply(&mut self, ui: &mut Ui, nav: Nav, actions: &mut Vec<Action>) {
        match nav {
            Nav::Stay => {}
            Nav::Push(s) => self.push(ui, s, actions),
            Nav::Pop => {
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.enter_top(ui, true, actions);
                }
            }
            Nav::Replace(s) => {
                self.stack.pop();
                self.push(ui, s, actions);
            }
            Nav::Root(s) => {
                self.stack.clear();
                self.push(ui, s, actions);
            }
            Nav::Ask(d) => self.open_dialog(ui, d),
        }
    }

    pub(super) fn open_dialog(&mut self, ui: &Ui, d: Dialog) {
        let mut state = UiState::default();
        state.set_text(ItemId(message::TITLE), d.title.clone());
        state.set_text(ItemId(message::TEXT), d.text.clone());
        let slots = dialog_slots(ui, d.buttons.len());
        for (i, &b) in message::BUTTONS.iter().enumerate() {
            let label = slots
                .iter()
                .position(|&s| s == i)
                .and_then(|k| d.buttons.get(k));
            match label {
                Some(l) => state.set_text(ItemId(b), l.clone()),
                None => state.set_visible(ItemId(b), false),
            }
        }
        if ui.tree.node(ItemId(message::GROUP)).is_none() {
            tracing::warn!("ui: no message box group in the layout");
        }
        place_dialog(ui, &mut state);
        self.dialog = Some((d, state));
        self.placed.clear();
    }

    pub(super) fn with_top<R>(
        &mut self,
        ui: &mut Ui,
        actions: &mut Vec<Action>,
        f: impl FnOnce(&mut dyn Screen, &mut ScreenCtx<'_>) -> R,
    ) -> Option<R> {
        let e = self.stack.last_mut()?;
        let mut cx = ScreenCtx {
            ui,
            state: &mut e.state,
            data: &mut self.data,
            pages: &e.pages,
            actions,
        };
        Some(f(e.screen.as_mut(), &mut cx))
    }

    /// Feeds one input; returns the actions for the game.
    pub fn handle(&mut self, ui: &mut Ui, input: Input) -> Vec<Action> {
        let mut actions = Vec::new();
        if let Input::Tick(dt) = input {
            if let Some(e) = self.stack.last_mut() {
                e.state.tick(dt);
            }
            return actions;
        }
        if self.help.is_some() {
            self.handle_help(ui, input);
            return actions;
        }
        if let Input::Chord(name) = &input
            && self.dialog.is_some()
        {
            if self.is_help_key(name) {
                self.open_help(ui);
            }
            return actions;
        }
        if self.dialog.is_some() {
            self.handle_dialog(ui, input, &mut actions);
            return actions;
        }
        if let Input::Chord(name) = &input {
            if let Some(nav) = self
                .with_top(ui, &mut actions, |s, cx| s.chord(cx, name))
                .flatten()
            {
                self.apply(ui, nav, &mut actions);
            } else if self.is_help_key(name) {
                // A key no screen used: the table's `Help` opens the help page.
                self.open_help(ui);
            }
            return actions;
        }
        let pointer = match input {
            Input::PointerDown { x, y } => Some((PointerPhase::Down, x, y)),
            Input::PointerMoved { x, y } => Some((PointerPhase::Moved, x, y)),
            Input::PointerUp { x, y } => Some((PointerPhase::Up, x, y)),
            _ => None,
        };
        if let Some((_, x, y)) = pointer {
            self.pointer = Some((x, y));
        }
        if let Some((phase, x, y)) = pointer {
            let event = PointerEvent {
                phase,
                x,
                y,
                under: self
                    .placed
                    .iter()
                    .rev()
                    .filter(|p| p.rect.contains(x, y))
                    .map(|p| (ui.tree.layout.items[p.node].id, p.scale))
                    .collect(),
            };
            let taken = self
                .with_top(ui, &mut actions, |s, cx| s.pointer(cx, &event))
                .flatten();
            if let Some(nav) = taken {
                self.apply(ui, nav, &mut actions);
                return actions;
            }
        }
        let placed = std::mem::take(&mut self.placed);
        let escape_back = self
            .stack
            .last()
            .is_some_and(|e| e.screen.escape_goes_back());
        let event = {
            let Some(e) = self.stack.last_mut() else {
                return actions;
            };
            let tree = &ui.tree;
            let st = &mut e.state;
            match &input {
                Input::PointerMoved { x, y } => st.pointer_moved(tree, &placed, *x, *y),
                Input::PointerDown { x, y } => st.pointer_pressed(tree, &placed, *x, *y),
                Input::PointerUp { x, y } => st.pointer_released(tree, &placed, *x, *y),
                Input::Wheel { x, y, lines } => st.wheel(tree, &placed, *x, *y, *lines),
                Input::Text(t) => st.text_input(tree, t),
                Input::Key(Key::Escape) if st.focus.is_none() || escape_back => {
                    st.focus = None;
                    self.placed = placed;
                    let nav = self
                        .with_top(ui, &mut actions, |s, cx| s.back(cx))
                        .unwrap_or(Nav::Stay);
                    self.apply(ui, nav, &mut actions);
                    return actions;
                }
                Input::Key(k) => st.key(*k),
                Input::Tick(_) | Input::Chord(_) | Input::SecondaryDown { .. } => None,
            }
        };
        self.placed = placed;
        let hovered = self.stack.last().and_then(|e| e.state.hovered);
        if hovered != self.hovered {
            self.hovered = hovered;
            self.with_top(ui, &mut actions, |s, cx| s.hover(cx, hovered));
        }
        if let Some(ev) = event {
            match &ev {
                UiEvent::Clicked(_) => self.sounds.push(crate::sound::UiSound::Click),
                UiEvent::Toggled(_, on) => self.sounds.push(crate::sound::UiSound::Check(*on)),
                _ => {}
            }
            let is_back = matches!(ev, UiEvent::Clicked(id) if is_back_button(ui, id));
            let nav = self
                .with_top(ui, &mut actions, |s, cx| {
                    if is_back {
                        s.back(cx)
                    } else {
                        s.event(cx, &ev)
                    }
                })
                .unwrap_or(Nav::Stay);
            self.apply(ui, nav, &mut actions);
        }
        actions
    }

    pub(super) fn handle_dialog(&mut self, ui: &mut Ui, input: Input, actions: &mut Vec<Action>) {
        let Some(group) = ui.tree.node(ItemId(message::GROUP)) else {
            // No message box in this layout: answer with the first button.
            if let Some((d, _)) = self.dialog.take() {
                let nav = self
                    .with_top(ui, actions, |s, cx| s.dialog(cx, d.tag, 0))
                    .unwrap_or(Nav::Stay);
                self.apply(ui, nav, actions);
            }
            return;
        };
        // Only the message box takes the pointer while it is open.
        let placed: Vec<Placed> = self
            .placed
            .iter()
            .filter(|p| ui.tree.nodes[p.node].root == group)
            .copied()
            .collect();
        let Some((d, st)) = self.dialog.as_mut() else {
            return;
        };
        let slots = dialog_slots(ui, d.buttons.len());
        let tree = &ui.tree;
        let answer = match input {
            Input::PointerMoved { x, y } => {
                st.pointer_moved(tree, &placed, x, y);
                None
            }
            Input::PointerDown { x, y } => {
                st.pointer_pressed(tree, &placed, x, y);
                None
            }
            Input::PointerUp { x, y } => match st.pointer_released(tree, &placed, x, y) {
                Some(UiEvent::Clicked(id)) => message::BUTTONS
                    .iter()
                    .position(|&b| b == id.0)
                    .and_then(|i| slots.iter().position(|&s| s == i)),
                _ => None,
            },
            // Escape answers with the last button ("No").
            Input::Key(Key::Escape) => d.buttons.len().checked_sub(1),
            _ => None,
        };
        let Some(answer) = answer else {
            return;
        };
        self.sounds.push(crate::sound::UiSound::Click);
        let tag = d.tag;
        self.dialog = None;
        self.placed.clear();
        let nav = self
            .with_top(ui, actions, |s, cx| s.dialog(cx, tag, answer))
            .unwrap_or(Nav::Stay);
        self.apply(ui, nav, actions);
    }

    /// Draws the current screen (and message box) for `viewport`; keeps the placed items
    /// for the next inputs.
    pub fn draw(&mut self, ui: &mut Ui, viewport: Viewport) -> DrawList {
        let pages = self.pages(ui);
        let Some(top) = self.stack.last() else {
            return DrawList::default();
        };
        let mut list = ui.draw(
            &pages[..top.pages.len()],
            viewport,
            &top.state,
            &Default::default(),
        );
        if self.dialog.is_none() && self.help.is_none() && top.screen.cursor_tooltips() {
            cursor_tooltip(
                ui,
                &list.placed,
                top.state.hovered,
                self.pointer,
                viewport,
                &mut list.cmds,
            );
        }
        let mut next = top.pages.len();
        if let Some((_, st)) = &self.dialog {
            let mut d = ui.draw(&pages[next..=next], viewport, st, &Default::default());
            list.cmds.append(&mut d.cmds);
            list.placed.append(&mut d.placed);
            next += 1;
        }
        if let Some(h) = &self.help {
            let mut d = ui.draw(&pages[next..], viewport, &h.state, &Default::default());
            list.cmds.append(&mut d.cmds);
            list.placed.append(&mut d.placed);
        }
        self.placed = list.placed.clone();
        list
    }

    /// An item of the shown pages (message box included) by string id (`Text=`), for
    /// scripted input.
    pub fn item_by_text(&self, ui: &Ui, text: u32) -> Option<ItemId> {
        self.pages(ui).into_iter().find_map(|p| {
            ui.tree.subtree(p).into_iter().find_map(|n| {
                let item = &ui.tree.layout.items[n];
                (item.text == Some(text)).then_some(item.id)
            })
        })
    }

    /// An item of the shown pages by name (case-insensitive), for scripted input. Buttons,
    /// radios and check boxes come first, groups (containers, not click targets) last
    /// (`Page Uboat` names its tab radios, their panels' groups and a picture alike).
    pub fn item_named(&self, ui: &Ui, name: &str) -> Option<ItemId> {
        let rank = |k: ItemKind| match k {
            ItemKind::Button | ItemKind::Radio | ItemKind::CheckBox => 0,
            ItemKind::Group => 2,
            _ => 1,
        };
        let pages = self.pages(ui);
        let items = &ui.tree.layout.items;
        (0..3).find_map(|want: u8| {
            find::in_pages(&ui.tree, &pages, name)
                .find(|&n| rank(items[n].kind) == want)
                .map(|n| items[n].id)
        })
    }

    /// The message box's button `i` (0-based among the shown answers), for scripted input.
    pub fn dialog_button(&self, ui: &Ui, i: usize) -> Option<ItemId> {
        let (d, _) = self.dialog.as_ref()?;
        let slot = *dialog_slots(ui, d.buttons.len()).get(i)?;
        Some(ItemId(message::BUTTONS[slot]))
    }

    /// The screen rectangle of an item from the last draw.
    pub fn item_rect(&self, id: ItemId, ui: &Ui) -> Option<crate::tree::Rect> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| p.rect)
    }

    /// The screen rectangle centre of an item from the last draw (for scripted input).
    pub fn item_center(&self, id: ItemId, ui: &Ui) -> Option<(f32, f32)> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| (p.rect.x + p.rect.w * 0.5, p.rect.y + p.rect.h * 0.5))
    }

    /// Clicks an item of the last draw (pointer down and up at its centre); `None` when
    /// it was not drawn.
    pub fn click_item(&mut self, ui: &mut Ui, id: ItemId) -> Option<Vec<Action>> {
        let (x, y) = self.item_center(id, ui)?;
        self.click_at(ui, x, y)
    }

    /// Clicks at a screen point (moves there first).
    pub fn click_at(&mut self, ui: &mut Ui, x: f32, y: f32) -> Option<Vec<Action>> {
        let mut out = self.handle(ui, Input::PointerMoved { x, y });
        out.extend(self.handle(ui, Input::PointerDown { x, y }));
        out.extend(self.handle(ui, Input::PointerUp { x, y }));
        Some(out)
    }
}

/// The message-box button slots used for `n` answers: two answers take the middle
/// buttons, otherwise from the left (ours).
pub(crate) fn dialog_slots(ui: &Ui, n: usize) -> Vec<usize> {
    // Buttons the layout places (the mods position only the first two).
    let usable: Vec<usize> = (0..message::BUTTONS.len())
        .filter(|&i| {
            ui.tree
                .node(ItemId(message::BUTTONS[i]))
                .is_some_and(|node| ui.tree.nodes[node].rect.is_some())
        })
        .collect();
    if usable.len() < message::BUTTONS.len() {
        return usable.into_iter().take(n).collect();
    }
    // All four placed (stock): fewer answers use the middle ones (ours).
    match n {
        1 => vec![1],
        2 => vec![1, 2],
        3 => vec![0, 1, 2],
        _ => vec![0, 1, 2, 3],
    }
}

/// The back button of a page: an item named `BackB` (every stock sub-page has one, a
/// left-pointing arrow at the bottom left; observed).
pub(super) fn is_back_button(ui: &Ui, id: ItemId) -> bool {
    ui.tree
        .node(id)
        .is_some_and(|n| find::is_named(&ui.tree, n, "backb"))
}

/// Places the message box on its page's canvas in `state` before it is drawn (ours): the
/// box (its frame, `0x10000002`; without one, the union of its parts) centred on the
/// canvas, so it sits in the middle of the screen; and, where the layout places fewer
/// than four buttons (the packs place two at the box's left), the shown answers centred
/// under the box as stock's middle buttons are. The layout puts stock's box near the
/// centre of the 1024x768 canvas, but GWX's at the canvas origin, half off the canvas:
/// moved after drawing, it kept the page's cut (the frame's left and bottom edges lost).
/// Every part keeps its place in the box as the set's layout gives it.
pub(crate) fn place_dialog(ui: &Ui, state: &mut UiState) {
    let tree = &ui.tree;
    let Some(group) = tree.node(ItemId(message::GROUP)) else {
        return;
    };
    // Canvas rectangles before any shift.
    let rect_of = |id: u32| tree.node(ItemId(id)).and_then(|n| tree.nodes[n].rect);
    let parts = || {
        tree.subtree(group)
            .into_iter()
            .filter(|&n| n != group)
            .filter_map(|n| {
                let r = tree.nodes[n].rect?;
                (r.w > 0.0 && r.h > 0.0 && state.is_visible(tree.layout.items[n].id)).then_some(r)
            })
    };
    let Some(frame) = rect_of(message::FRAME).or_else(|| {
        parts().reduce(|a, b| {
            let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
            let (x1, y1) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
            crate::tree::Rect::new(x0, y0, x1 - x0, y1 - y0)
        })
    }) else {
        return;
    };
    let canvas = tree.canvas(group);
    let dx = canvas.width * 0.5 - (frame.x + frame.w * 0.5);
    let dy = canvas.height * 0.5 - (frame.y + frame.h * 0.5);
    state.set_offset(ItemId(message::GROUP), Some((dx, dy)));
    // The answers' row: centred under the box when the layout leaves the other buttons
    // unplaced (stock's four placed buttons are already centred: the middle two).
    let shown: Vec<(u32, crate::tree::Rect)> = message::BUTTONS
        .iter()
        .filter_map(|&b| Some((b, rect_of(b)?)))
        .collect();
    let answers: Vec<&(u32, crate::tree::Rect)> = shown
        .iter()
        .filter(|(b, _)| state.is_visible(ItemId(*b)))
        .collect();
    let row_dx = match (answers.first(), answers.last()) {
        (Some(a), Some(b)) if shown.len() < message::BUTTONS.len() => {
            frame.x + frame.w * 0.5 - (a.1.x + b.1.right()) * 0.5
        }
        _ => 0.0,
    };
    for &b in &message::BUTTONS {
        state.set_offset(ItemId(b), Some((row_dx, 0.0)));
    }
    // The title is one line in stock's box; a longer warning shrinks to fit it.
    state.set_text_fit(ItemId(message::TITLE), true);
}
