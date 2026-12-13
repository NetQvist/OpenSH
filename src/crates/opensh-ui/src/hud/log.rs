//! Scrolling the message log and the captain's log, and the captain's log entry editor.

use super::{Hud, PageCommand, Station};
use crate::Ui;
use crate::tree::NodeIndex;

impl Hud {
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
        let total = if text.is_empty() {
            0
        } else {
            crate::draw::wrap_lines(&font, &text, rect.w, true).len()
        };
        let visible = ((rect.h / font.line_height.max(1.0)).floor() as usize).max(1);
        Some((total, visible))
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
        let model = self.model.clone();
        self.update(ui, &model);
    }
}
