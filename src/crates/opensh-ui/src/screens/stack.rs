use super::*;
use crate::widgets;

/// The help page shown over a screen (the key table's `Help` in the front end's contexts).
#[derive(Debug)]
pub(super) struct HelpOverlay {
    pub(super) view: crate::hud::help::HelpView,
    pub(super) state: UiState,
}

/// How long a front-end page takes to fade in when it opens and out when it leaves,
/// seconds (*reference*).
pub const PAGE_FADE_SECONDS: f32 = 0.2;

/// The pages of the screen just left, fading out under the new one's own pages (drawn
/// only).
#[derive(Debug)]
pub(super) struct Leaving {
    pub(super) pages: Vec<NodeIndex>,
    pub(super) state: UiState,
    /// The new screen's leading pages the old one showed too (a shared background): the
    /// pages left are drawn over them, under the new screen's own pages.
    pub(super) below: usize,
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
    /// The pages of the screen just left while they fade out ([`PAGE_FADE_SECONDS`]).
    pub(super) leaving: Option<Leaving>,
    pub(super) dialog: Option<(Dialog, UiState)>,
    /// The help page over the top screen (and its message box), if open.
    pub(super) help: Option<HelpOverlay>,
    pub(super) placed: Vec<Placed>,
    pub(super) hovered: Option<ItemId>,
    /// The pointer's last position (screen pixels), for tooltips.
    pub(super) pointer: Option<(f32, f32)>,
    /// The control the pointer rests on, for its tooltip's wait and fade.
    pub(super) tip: crate::tooltip::PointerTip,
    /// Data the screens edit.
    pub data: FrontEndData,
    /// Interface sounds asked for since the last [`ScreenStack::take_sounds`].
    sounds: Vec<crate::sound::UiSound>,
    /// The screen took the last key as a chord ([`Screen::chord`]): the same key press's
    /// [`Input::Key`] that follows it does nothing more.
    chord_taken: bool,
}

impl ScreenStack {
    /// A stack with `root` entered.
    pub fn new(ui: &mut Ui, data: FrontEndData, root: Box<dyn Screen>) -> ScreenStack {
        let mut s = ScreenStack {
            stack: Vec::new(),
            leaving: None,
            dialog: None,
            help: None,
            placed: Vec::new(),
            hovered: None,
            pointer: None,
            tip: Default::default(),
            data,
            sounds: Vec::new(),
            chord_taken: false,
        };
        let mut actions = Vec::new();
        s.push(ui, root, &mut actions);
        // The first screen comes up at once: there is no page to fade from (*ours*).
        s.open_top(ui, &[]);
        s
    }

    /// Starts the opening animations of the top screen: the `fade` pages fade in over
    /// [`PAGE_FADE_SECONDS`], its lists reveal their rows ([`widgets::LIST_REVEAL_SECONDS`])
    /// and its titles (static texts named `Title`, *ours*) are typed in.
    pub(super) fn open_top(&mut self, ui: &Ui, fade: &[NodeIndex]) {
        let Some(e) = self.stack.last_mut() else {
            return;
        };
        let tree = &ui.tree;
        for &p in fade {
            let id = tree.layout.items[p].id;
            if e.state.is_visible(id) {
                e.state.set_visible(id, false);
                e.state.show(id, true, Some(PAGE_FADE_SECONDS));
            }
        }
        for &p in &e.pages {
            for n in tree.subtree(p) {
                let item = &tree.layout.items[n];
                match item.kind {
                    ItemKind::ListBox => {
                        e.state.reveal_list(item.id, widgets::LIST_REVEAL_SECONDS);
                    }
                    ItemKind::StaticText if find::is_named(tree, n, "title") => {
                        let chars = match e.state.text(item.id) {
                            Some(t) => t.chars().count(),
                            None => item.text.map_or(0, |t| ui.menu_string(t).chars().count()),
                        };
                        e.state.type_text(item.id, chars);
                    }
                    _ => {}
                }
            }
        }
    }

    /// The top screen changed from `old` (its pages and state): its pages that the new
    /// screen does not show fade out over it, the new screen's own pages fade in
    /// ([`PAGE_FADE_SECONDS`]); pages both show stay as they are.
    fn cross_fade(&mut self, ui: &Ui, old: (Vec<NodeIndex>, UiState)) {
        let (old_pages, mut state) = old;
        let new_pages = self.stack.last().map_or(Vec::new(), |e| e.pages.clone());
        let below = new_pages
            .iter()
            .take_while(|p| old_pages.contains(p))
            .count();
        let fade_in: Vec<NodeIndex> = new_pages
            .iter()
            .copied()
            .filter(|p| !old_pages.contains(p))
            .collect();
        let pages: Vec<NodeIndex> = old_pages
            .into_iter()
            .filter(|p| !new_pages.contains(p))
            .collect();
        for &p in &pages {
            state.show(ui.tree.layout.items[p].id, false, Some(PAGE_FADE_SECONDS));
        }
        self.leaving = (!pages.is_empty()).then_some(Leaving {
            pages,
            state,
            below,
        });
        self.open_top(ui, &fade_in);
    }

    /// Ends every animation on screen at once (a press, the wheel or a key does so before
    /// it is handled): no input waits for an animation.
    pub fn finish_animations(&mut self) {
        self.leaving = None;
        if let Some(e) = self.stack.last_mut() {
            e.state.finish_animations();
        }
        if let Some((_, st)) = self.dialog.as_mut() {
            st.finish_animations();
        }
        if let Some(h) = self.help.as_mut() {
            h.state.finish_animations();
        }
    }

    /// True while a page fades or an item of the top screen animates.
    pub fn animating(&self) -> bool {
        self.leaving.is_some() || self.stack.last().is_some_and(|e| e.state.animating())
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

    /// Whether the screen on top is dragging something ([`Screen::dragging`]).
    pub fn dragging(&self) -> bool {
        self.stack.last().is_some_and(|e| e.screen.dragging())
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
        let changes = match &nav {
            Nav::Push(_) | Nav::Replace(_) | Nav::Root(_) => true,
            Nav::Pop => self.stack.len() > 1,
            Nav::Stay | Nav::Ask(_) => false,
        };
        let old = self
            .stack
            .last()
            .filter(|_| changes)
            .map(|e| (e.pages.clone(), e.state.clone()));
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
        if let Some(old) = old {
            self.cross_fade(ui, old);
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
        // The message box or the help page over the screen takes the pointer: a list arrow
        // the screen held ends.
        let covered = self.help.is_some() || self.dialog.is_some();
        if let Input::Tick(dt) = input {
            let mut repeats = Vec::new();
            if let Some(e) = self.stack.last_mut() {
                if covered {
                    e.state.end_arrow_hold();
                }
                e.state.tick(dt);
                repeats = e.state.take_repeats();
            }
            if let Some(h) = self.help.as_mut() {
                // Its lists scroll by themselves; the steps need no screen.
                h.state.tick(dt);
                h.state.take_repeats();
            }
            self.tip.tick(dt);
            if let Some(l) = self.leaving.as_mut() {
                l.state.tick(dt);
                let tree = &ui.tree;
                if l.pages
                    .iter()
                    .all(|&p| !l.state.is_visible(tree.layout.items[p].id))
                {
                    self.leaving = None;
                }
            }
            if let Some((_, st)) = self.dialog.as_mut() {
                st.tick(dt);
            }
            // A list arrow held down steps on (`UiState::tick`), until a step opens a
            // message box or another screen.
            let depth = self.stack.len();
            for ev in repeats {
                if self.dialog.is_some() || self.help.is_some() || self.stack.len() != depth {
                    break;
                }
                self.dispatch(ui, ev, &mut actions);
            }
            // Work the screen finished in the background shows ([`Screen::tick`]).
            if self.dialog.is_none() && self.help.is_none() && self.stack.len() == depth {
                self.with_top(ui, &mut actions, |s, cx| s.tick(cx));
            }
            return actions;
        }
        if let Input::PointerUp { .. } = input {
            // A release on another screen, the message box or the help page ends a list
            // arrow held on a screen below them.
            let top = self.stack.len().saturating_sub(1);
            for (i, e) in self.stack.iter_mut().enumerate() {
                if covered || i < top {
                    e.state.end_arrow_hold();
                }
            }
        }
        // No input waits for an animation: a press, the wheel or a key ends them all and
        // is then taken as usual (a pointer move leaves them running).
        if matches!(
            input,
            Input::PointerDown { .. }
                | Input::SecondaryDown { .. }
                | Input::Wheel { .. }
                | Input::Text(_)
                | Input::Key(_)
                | Input::Chord(_)
        ) {
            self.finish_animations();
        }
        if std::mem::take(&mut self.chord_taken) && matches!(input, Input::Key(_)) {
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
                self.chord_taken = true;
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
                Input::Key(k) => st.nav_key(tree, &placed, *k),
                Input::Tick(_) | Input::Chord(_) | Input::SecondaryDown { .. } => None,
            }
        };
        self.placed = placed;
        // The control the help texts follow: the one a key moved to, else the pointer's.
        let hovered = self.stack.last().and_then(|e| {
            if e.state.key_focus_shown() {
                e.state.key_focus()
            } else {
                e.state.hovered
            }
        });
        if hovered != self.hovered {
            self.hovered = hovered;
            self.with_top(ui, &mut actions, |s, cx| s.hover(cx, hovered));
        }
        if let Some(ev) = event {
            self.dispatch(ui, ev, &mut actions);
        }
        actions
    }

    /// Hands an item event to the top screen (a back button goes back) with its sound.
    fn dispatch(&mut self, ui: &mut Ui, ev: UiEvent, actions: &mut Vec<Action>) {
        match &ev {
            UiEvent::Clicked(_) => self.sounds.push(crate::sound::UiSound::Click),
            UiEvent::Toggled(_, on) => self.sounds.push(crate::sound::UiSound::Check(*on)),
            _ => {}
        }
        // A value selector's new value shows scrambled for a few steps.
        if let UiEvent::Selected { item, .. } = ev
            && ui
                .tree
                .node(item)
                .is_some_and(|n| ui.tree.layout.items[n].kind == ItemKind::HorizListBox)
            && let Some(e) = self.stack.last_mut()
        {
            e.state.scramble(item);
        }
        let is_back = matches!(ev, UiEvent::Clicked(id) if is_back_button(ui, id));
        let nav = self
            .with_top(ui, actions, |s, cx| {
                if is_back {
                    s.back(cx)
                } else {
                    s.event(cx, &ev)
                }
            })
            .unwrap_or(Nav::Stay);
        self.apply(ui, nav, actions);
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
            // The arrow keys move between the answers, Enter gives the focused one.
            Input::Key(k) => match st.nav_key(tree, &placed, k) {
                Some(UiEvent::Clicked(id)) => message::BUTTONS
                    .iter()
                    .position(|&b| b == id.0)
                    .and_then(|i| slots.iter().position(|&s| s == i)),
                _ => None,
            },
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
        let tips = self.dialog.is_none() && self.help.is_none() && top.screen.cursor_tooltips();
        if !tips {
            self.tip.hover(None);
        } else {
            cursor_tooltip(
                ui,
                &list.placed,
                &mut self.tip,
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
        // The pages just left fade out over the pages both screens show and under the new
        // screen's own pages (drawn, never hit). The shared pages are drawn with each
        // state only to find where their commands end (and to place the pages left as
        // over them).
        if let Some(l) = &self.leaving
            && let Some(top) = self.stack.last()
        {
            let shared = &pages[..l.below.min(top.pages.len())];
            let none = Default::default();
            let at = ui.draw(shared, viewport, &top.state, &none).cmds.len();
            let skip = ui.draw(shared, viewport, &l.state, &none).cmds.len();
            let with: Vec<NodeIndex> = shared.iter().chain(&l.pages).copied().collect();
            let mut under = ui.draw(&with, viewport, &l.state, &none);
            let left = under.cmds.split_off(skip.min(under.cmds.len()));
            let at = at.min(list.cmds.len());
            list.cmds.splice(at..at, left);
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

/// The buttons the message box's `n` answers take, in order: the first `n` of its four that
/// the layout places (the packs place two); [`place_dialog`] places them by their count.
pub(crate) fn dialog_slots(ui: &Ui, n: usize) -> Vec<usize> {
    (0..message::BUTTONS.len())
        .filter(|&i| {
            ui.tree
                .node(ItemId(message::BUTTONS[i]))
                .is_some_and(|node| ui.tree.nodes[node].rect.is_some())
        })
        .take(n)
        .collect()
}

/// The back button of a page: an item named `BackB` (every stock sub-page has one, a
/// left-pointing arrow at the bottom left; observed).
pub(super) fn is_back_button(ui: &Ui, id: ItemId) -> bool {
    ui.tree
        .node(id)
        .is_some_and(|n| find::is_named(&ui.tree, n, "backb"))
}

/// Where the message box's group stands: (320, 300) of the 1024 × 768 layout counted from
/// the bottom, whatever the layout's `Pos` (`documentation/ui/placement.md`). On a larger canvas
/// the 1024 × 768 area is its middle (*ours*; the data's layouts are drawn for 1024 × 768).
pub const DIALOG_POINT: (f32, f32) = (320.0, 300.0);
/// The buttons' top above the group's point (`documentation/ui/screens/front-end.md`; each 64 × 32,
/// as every set's layout has them).
pub const DIALOG_BUTTON_TOP: f32 = 33.0;
/// The buttons' x from the group's point by their number, one to four
/// (`documentation/ui/screens/front-end.md`).
pub const DIALOG_BUTTON_X: [&[f32]; 4] = [
    &[96.0],
    &[63.0, 129.0],
    &[31.0, 96.0, 161.0],
    &[-1.0, 64.0, 128.0, 193.0],
];

/// Places the message box on its page's canvas in `state` before it is drawn, by the
/// fixed rule (`documentation/ui/screens/front-end.md`):
/// the group at [`DIALOG_POINT`], every part keeping its layout offset from it (stock's box
/// x 300-596, lines 326-468 from the top; GWX's layout puts the group at the canvas origin
/// and is moved there too); the shown answers placed afresh by their number
/// ([`DIALOG_BUTTON_X`], top [`DIALOG_BUTTON_TOP`] above the point).
pub(crate) fn place_dialog(ui: &Ui, state: &mut UiState) {
    let tree = &ui.tree;
    let Some(group) = tree.node(ItemId(message::GROUP)) else {
        return;
    };
    let Some(at) = tree.nodes[group].rect else {
        return;
    };
    let canvas = tree.canvas(group);
    // The 1024 × 768 area's corner on the canvas, y down.
    let (ax, ay) = (
        ((canvas.width - 1024.0) * 0.5).max(0.0),
        ((canvas.height - 768.0) * 0.5).max(0.0),
    );
    let (px, py) = (ax + DIALOG_POINT.0, ay + 768.0 - DIALOG_POINT.1);
    let (dx, dy) = (px - at.x, py - at.y);
    state.set_offset(ItemId(message::GROUP), Some((dx, dy)));
    // The answers by their number, relative to the group's layout point (the group's shift
    // moves them with it).
    let shown: Vec<u32> = message::BUTTONS
        .iter()
        .copied()
        .filter(|&b| state.is_visible(ItemId(b)))
        .filter(|&b| {
            tree.node(ItemId(b))
                .is_some_and(|n| tree.nodes[n].rect.is_some())
        })
        .collect();
    let xs = shown
        .len()
        .checked_sub(1)
        .and_then(|k| DIALOG_BUTTON_X.get(k))
        .copied()
        .unwrap_or(&[]);
    for (&b, &x) in shown.iter().zip(xs) {
        let Some(r) = tree.node(ItemId(b)).and_then(|n| tree.nodes[n].rect) else {
            continue;
        };
        let want = (at.x + x, at.y - DIALOG_BUTTON_TOP);
        state.set_offset(ItemId(b), Some((want.0 - r.x, want.1 - r.y)));
    }
}
