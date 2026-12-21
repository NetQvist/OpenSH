//! Scrolling the message log and the captain's log, and the captain's log entry editor.

use super::{Hud, PageCommand, Station};
use crate::Ui;
use crate::tree::NodeIndex;

impl Hud {
    /// The captain's log entry editor is open: it holds the keyboard, so the window sends
    /// it every key (a station change closes it, [`Hud::update`]).
    pub fn log_entry_open(&self) -> bool {
        self.page_state.log_entry
    }

    /// Pages the captain's log by whole screens of lines.
    pub(super) fn scroll_captains_log(&mut self, ui: &mut Ui) {
        let Some(t) = self
            .stations
            .get(&Station::CaptainsLog)
            .and_then(|v| v.captains_text())
        else {
            return;
        };
        let Some((total, visible)) = self.wrapped_lines(ui, t) else {
            return;
        };
        self.captains_lines = (total, visible);
        let last = total.saturating_sub(1) / visible.max(1) * visible.max(1);
        let first = self.captains_first.map_or(last, |f| f.min(last));
        let id = ui.tree.layout.items[t].id;
        self.state.set_scroll(id, first);
    }

    /// (total wrapped lines, visible lines) of a text item's current text.
    fn wrapped_lines(&self, ui: &mut Ui, node: NodeIndex) -> Option<(usize, usize)> {
        let item = &ui.tree.layout.items[node];
        let (id, font) = (item.id, item.font?);
        let rect = ui.tree.nodes[node].rect?;
        let text = self.state.text(id).unwrap_or("").to_string();
        let font = ui
            .fonts
            .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font)
            .cloned()?;
        // The item's text size (`UiState::set_text_scale`): wider glyphs wrap sooner and
        // fewer lines fit.
        let k = self.state.text_scale(id);
        let total = if text.is_empty() {
            0
        } else {
            crate::draw::wrap_lines(&font, &text, rect.w / k, true).len()
        };
        let visible = ((rect.h / (font.line_height * k).max(1.0)).floor() as usize).max(1);
        Some((total, visible))
    }

    /// The message log's text size: `scale` times the layout font's size (1 = the data's
    /// look; `[Interface] LogTextSize`). Its wrapping and paging follow at the next draw
    /// ([`Hud::draw`] pages the log again each time).
    pub fn set_log_text_scale(&mut self, ui: &Ui, scale: f32) {
        if let Some(m) = self.items.messages {
            let id = ui.tree.layout.items[m].id;
            self.state.set_text_scale(id, Some(scale));
        }
    }

    /// Keeps the log at its newest lines unless the player scrolled back.
    pub(super) fn scroll_log(&mut self, ui: &mut Ui) {
        let Some(m) = self.items.messages else {
            return;
        };
        let Some((total, visible)) = self.wrapped_lines(ui, m) else {
            return;
        };
        let id = ui.tree.layout.items[m].id;
        let last = total.saturating_sub(visible);
        let first = self.log_first.map_or(last, |f| f.min(last));
        self.log_lines = (total, visible);
        self.state.set_scroll(id, first);
        if let Some(s) = self.items.msg_slider {
            let f = if last == 0 {
                1.0
            } else {
                first as f32 / last as f32
            };
            self.state.set_slider(s, f);
        }
    }

    pub(super) fn scroll_by(&mut self, lines: i32) {
        let (total, visible) = self.log_lines;
        let last = total.saturating_sub(visible);
        let cur = self.log_first.unwrap_or(last) as i64;
        let first = (cur + i64::from(lines)).clamp(0, last as i64) as usize;
        self.log_first = (first < last).then_some(first);
    }

    /// The captain's log entry editor: open (`Some(true)`), cancel (`Some(false)`) or
    /// OK (`None`, sends the text as [`PageCommand::LogEntry`]).
    pub(super) fn log_entry(&mut self, ui: &Ui, action: Option<bool>) {
        let edit = self
            .stations
            .get(&Station::CaptainsLog)
            .and_then(|v| v.captains_edit());
        match action {
            Some(true) => {
                self.page_state.log_entry = true;
                if let Some(e) = edit {
                    self.state.set_text(e, "");
                }
                self.state.focus = edit;
            }
            _ => {
                if action.is_none()
                    && let Some(e) = edit
                {
                    let text = self.state.text(e).unwrap_or("").trim().to_string();
                    if !text.is_empty() {
                        self.page_commands.push(PageCommand::LogEntry(text));
                    }
                }
                self.page_state.log_entry = false;
                self.state.focus = None;
            }
        }
        self.refresh(ui);
    }
}

#[cfg(test)]
mod tests {
    use crate::Ui;
    use crate::assets::{FontStore, TextureStore};
    use crate::hud::{Hud, HudModel, Station};
    use crate::screens::Input;
    use crate::state::Key;
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};

    /// The open log entry takes typed text and keys; Escape closes it, and so does a station
    /// change, after which keys are no longer taken.
    #[test]
    fn the_log_entry_holds_the_keyboard_until_closed() {
        let ui = Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(b""), CanvasPolicy::Auto),
            strings: StringTable::parse(b""),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        };
        let mut hud = Hud::new(&ui);
        let at = |station| HudModel {
            station,
            ..HudModel::default()
        };
        hud.update(&ui, at(Station::CaptainsLog));
        assert!(!hud.log_entry_open());
        assert!(
            !hud.handle(&ui, &Input::Text("a".into())),
            "closed: not taken"
        );
        hud.log_entry(&ui, Some(true));
        assert!(hud.log_entry_open());
        assert!(hud.handle(&ui, &Input::Text("a".into())));
        assert!(hud.handle(&ui, &Input::Key(Key::Left)));
        assert!(hud.handle(&ui, &Input::Key(Key::Escape)));
        assert!(!hud.log_entry_open());
        hud.log_entry(&ui, Some(true));
        hud.update(&ui, at(Station::NavigationMap));
        assert!(!hud.log_entry_open(), "a station change closes it");
        assert!(!hud.handle(&ui, &Input::Key(Key::Left)));
    }
}
