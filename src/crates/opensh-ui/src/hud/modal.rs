//! The HUD's modal dialogs: the contact dialog ([`super::spotting`]) and the crew page's
//! burial question in the layout's message box.

use opensh_formats::menu::ItemId;

use super::{Hot, Hud, PageCommand, SpottedKind, SpottingAnswer};
use crate::Ui;
use crate::screens::Input;
use crate::tree::Rect;

/// Menu strings of the burial question (`Bury dead crew?`) and its answers (Yes, No).
const BURY_QUESTION: u32 = 400;
const ANSWERS: [u32; 2] = [10, 11];

impl Hud {
    /// Input while the contact dialog is open: only its lines and tick box react; every
    /// other input is swallowed (observed: no key works until a line is clicked).
    pub(super) fn handle_modal(&mut self, ui: &Ui, input: &Input) -> bool {
        let hit = |hud: &Self, x: f32, y: f32| {
            hud.hit(ui, x, y)
                .filter(|id| matches!(hud.hot.get(id), Some(Hot::Spotting(_))))
        };
        match *input {
            Input::PointerMoved { x, y } => {
                self.state.hovered = hit(self, x, y);
            }
            Input::PointerDown { x, y } => {
                let h = hit(self, x, y);
                self.pressed = h;
                self.state.pressed = h;
            }
            Input::PointerUp { x, y } => {
                let pressed = self.pressed.take();
                self.state.pressed = None;
                if let (Some(h), Some(p)) = (hit(self, x, y), pressed)
                    && h == p
                {
                    self.click(ui, h);
                }
            }
            Input::Tick(dt) => {
                self.tick(dt);
                return false;
            }
            _ => {}
        }
        true
    }

    /// Opens the contact dialog for `kind` (modal until a line is clicked; a dialog already
    /// open is replaced). Does nothing when the layout has no dialog.
    pub fn show_spotting(&mut self, ui: &Ui, kind: SpottedKind) {
        if !self.spotting.bound() {
            return;
        }
        self.drag = None;
        self.popup = None;
        self.spotting.show(kind, &mut self.state);
        self.refresh(ui);
    }

    /// Ticks or clears the open contact dialog's "Set as default action" (a kind with a
    /// saved answer opens ticked).
    pub fn set_spotting_ticked(&mut self, ui: &Ui, on: bool) {
        self.spotting.set_ticked(on, &mut self.state);
        self.refresh(ui);
    }

    /// The kind the open contact dialog is about (`None`: closed).
    pub fn spotting(&self) -> Option<SpottedKind> {
        self.spotting.open()
    }

    /// Whether the layout has the contact dialog.
    pub fn spotting_bound(&self) -> bool {
        self.spotting.bound()
    }

    /// Closes the contact dialog without an answer.
    pub fn close_spotting(&mut self, ui: &Ui) {
        self.spotting.close();
        self.refresh(ui);
    }

    /// Takes the contact dialog's answers since the last call.
    pub fn take_spotting_answers(&mut self) -> Vec<SpottingAnswer> {
        self.spotting.take_answers()
    }

    /// Opens "Bury dead crew?" (string 400) with Yes / No (strings 10, 11) in the layout's
    /// message box over the HUD (the observer, 2026-12-13: the crew page asks it; surfaced
    /// only, the simulation refusing submerged with string 405). Without the message box
    /// in the layout the order goes at once.
    pub(super) fn ask_bury(&mut self, ui: &Ui) {
        use crate::screens::message;
        if ui.tree.node(ItemId(message::GROUP)).is_none() {
            self.page_commands.push(PageCommand::BuryDead);
            return;
        }
        let text = |id: u32| ui.menu_string(id);
        self.state.set_text(ItemId(message::TITLE), String::new());
        self.state
            .set_text(ItemId(message::TEXT), text(BURY_QUESTION));
        let slots = crate::screens::dialog_slots(ui, 2);
        for (i, &b) in message::BUTTONS.iter().enumerate() {
            match slots.iter().position(|&s| s == i) {
                Some(k) => {
                    self.state.set_visible(ItemId(b), true);
                    self.state.set_text(ItemId(b), text(ANSWERS[k]));
                }
                None => self.state.set_visible(ItemId(b), false),
            }
        }
        crate::screens::place_dialog(ui, &mut self.state);
        self.bury_question = true;
    }

    /// Input while the burial question is open: Yes sends the order, No or Escape closes
    /// it; nothing else reaches the HUD.
    pub(super) fn handle_bury_question(&mut self, ui: &Ui, input: &Input) -> bool {
        match *input {
            Input::PointerUp { x, y } => {
                if let Some(yes) = self.bury_answer_at(ui, x, y) {
                    if yes {
                        self.page_commands.push(PageCommand::BuryDead);
                    }
                    self.bury_question = false;
                }
            }
            Input::Key(crate::state::Key::Escape) => self.bury_question = false,
            Input::Tick(dt) => {
                self.tick(dt);
                return false;
            }
            _ => {}
        }
        true
    }

    /// Whether the point is on the question's Yes (`true`) or No (`false`) button.
    fn bury_answer_at(&self, ui: &Ui, x: f32, y: f32) -> Option<bool> {
        let slots = crate::screens::dialog_slots(ui, 2);
        let buttons: Vec<ItemId> = slots
            .iter()
            .map(|&s| ItemId(crate::screens::message::BUTTONS[s]))
            .collect();
        let id = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .find(|id| buttons.contains(id))?;
        Some(Some(&id) == buttons.first())
    }

    /// The burial question's Yes and No buttons on screen (after [`Hud::draw`]); empty
    /// when it is not open.
    pub fn bury_question(&self, ui: &Ui) -> Vec<Rect> {
        if !self.bury_question {
            return Vec::new();
        }
        crate::screens::dialog_slots(ui, 2)
            .iter()
            .filter_map(|&s| {
                let id = ItemId(crate::screens::message::BUTTONS[s]);
                self.item_rect(ui, id)
            })
            .collect()
    }
}
