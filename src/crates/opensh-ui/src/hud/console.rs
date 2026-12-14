//! The console (`Page Console`, every set's layout: a wrapped text over the top half, its
//! lines held to the bottom, a one-line edit box and the `ConsoleBgnd` backdrop; the
//! key table's `Console`, Scroll Lock). The data gives the page and the key only, nothing
//! of what the console does, so its commands are OpenSH's own (`documentation/game/
//! controls.md`, "Console"): the HUD shows the page, takes the typed line and hands it to
//! the game ([`Hud::take_console_line`]); the game answers with [`Hud::console_print`].

use opensh_formats::menu::{ItemId, ItemKind};

use super::Hud;
use crate::screens::Input;
use crate::state::{Key, UiState};
use crate::tree::{NodeIndex, UiTree};

/// The layout page.
pub const PAGE: &str = "Page Console";
/// Lines kept in the console's text (older ones are dropped).
const MAX_LINES: usize = 64;

/// The console's items and state.
#[derive(Debug, Default)]
pub(crate) struct ConsolePage {
    /// The page, if the layout has it.
    pub page: Option<NodeIndex>,
    /// The page's text (its static text item).
    output: Option<ItemId>,
    /// The line being typed (its edit box).
    edit: Option<ItemId>,
    /// Shown.
    pub open: bool,
    /// The lines written so far, oldest first.
    lines: Vec<String>,
    /// A line typed and sent with Enter, not yet taken by the game.
    sent: Option<String>,
}

impl ConsolePage {
    /// Binds the page's text and edit box by their kinds (the items have no names).
    pub fn bind(tree: &UiTree) -> ConsolePage {
        let Some(page) = tree.find_page(PAGE) else {
            tracing::debug!("hud: no `{PAGE}` in the layout");
            return ConsolePage::default();
        };
        let of_kind = |kind: ItemKind| {
            tree.nodes[page]
                .children
                .iter()
                .map(|&c| &tree.layout.items[c])
                .find(|i| i.kind == kind)
                .map(|i| i.id)
        };
        ConsolePage {
            page: Some(page),
            output: of_kind(ItemKind::StaticText),
            edit: of_kind(ItemKind::EditBox),
            ..ConsolePage::default()
        }
    }

    fn show_lines(&self, state: &mut UiState) {
        if let Some(o) = self.output {
            state.set_text(o, self.lines.join("|"));
        }
    }
}

impl Hud {
    /// The console is shown (keys go to its edit box meanwhile).
    pub fn console_open(&self) -> bool {
        self.console.open
    }

    /// Whether the layout has the console page.
    pub fn has_console(&self) -> bool {
        self.console.page.is_some()
    }

    /// Shows or hides the console; shown, its edit box is empty and has the keys.
    pub fn set_console(&mut self, open: bool) {
        let c = &mut self.console;
        if c.page.is_none() {
            return;
        }
        c.open = open;
        if let Some(e) = c.edit {
            self.state.set_text(e, "");
        }
        self.state.focus = if open { c.edit } else { None };
        c.show_lines(&mut self.state);
    }

    /// Adds a line to the console's text (`|` in it starts another line).
    pub fn console_print(&mut self, line: &str) {
        let c = &mut self.console;
        c.lines.extend(line.split('|').map(str::to_string));
        let over = c.lines.len().saturating_sub(MAX_LINES);
        c.lines.drain(..over);
        c.show_lines(&mut self.state);
    }

    /// Empties the console's text.
    pub fn console_clear(&mut self) {
        self.console.lines.clear();
        self.console.show_lines(&mut self.state);
    }

    /// The line typed and sent with Enter since the last call.
    pub fn take_console_line(&mut self) -> Option<String> {
        self.console.sent.take()
    }

    /// A key or typed text while the console is open; always taken. Enter sends the
    /// line, Escape closes the console.
    pub(super) fn console_input(&mut self, ui: &crate::Ui, input: &Input) -> bool {
        let Some(edit) = self.console.edit else {
            return false;
        };
        self.state.focus = Some(edit);
        match input {
            Input::Text(t) => {
                self.state.text_input(&ui.tree, t);
            }
            Input::Key(Key::Escape) => self.set_console(false),
            Input::Key(Key::Enter) => {
                let line = self.state.text(edit).unwrap_or("").trim().to_string();
                self.state.set_text(edit, "");
                if !line.is_empty() {
                    self.console_print(&format!("- {line}"));
                    self.console.sent = Some(line);
                }
            }
            Input::Key(k) => {
                self.state.key(*k);
            }
            _ => return false,
        }
        true
    }
}
