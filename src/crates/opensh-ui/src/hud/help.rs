//! The help page (`Page help`, every set's layout; the key table's `Help`, F1): the data's
//! help file (`data/Menu/<lang>_help.txt`, [`crate::Ui::help`]) shown one section at a
//! time in the page's `Help list`, chosen by the page's buttons, closed by its `Close`
//! (`documentation/ui/screens/help-credits.md`, "Help page").
//!
//! A section button's item id ends in the section's number (stock `0x22000001` NAVIGATION
//! … `0x22000004`, the packs to `0x22000008`; each label's string id is 3950 plus the same
//! number). The page opens on the first section, its button lit. The file's tab length sets
//! the list's key column.

use opensh_formats::menu::{ItemId, ItemKind};

use super::{Hot, Hud};
use crate::Ui;
use crate::screens::Input;
use crate::state::UiState;
use crate::tree::{NodeIndex, UiTree};

/// The layout page.
pub const PAGE: &str = "Page help";
/// The page's title string ("HELP").
pub const TITLE: u32 = 3950;
/// The close button's string ("CLOSE"; GWX's close button is an icon without it).
pub const CLOSE: u32 = 3960;

/// What a click on the help page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpHot {
    /// Show section `n` (1 = the file's first).
    Section(usize),
    /// Close the page.
    Close,
}

/// The help page's items and state.
#[derive(Debug, Default)]
pub struct HelpView {
    /// The page, if the layout has it.
    pub page: Option<NodeIndex>,
    /// The text item the section shows in (`Help list`).
    list: Option<ItemId>,
    /// The section buttons with their section numbers, in layout order.
    pub sections: Vec<(ItemId, usize)>,
    /// The close button.
    pub close: Option<ItemId>,
    /// Shown.
    pub open: bool,
    /// The section shown (1-based).
    pub section: usize,
}

impl HelpView {
    /// Binds the page's list, buttons and close button (by name; the sections by id).
    pub(crate) fn bind(
        tree: &UiTree,
        hot: &mut std::collections::HashMap<ItemId, Hot>,
    ) -> HelpView {
        let Some(page) = tree.find_page(PAGE) else {
            tracing::debug!("hud: no `{PAGE}` in the layout");
            return HelpView::default();
        };
        let list = super::find::id(tree, page, "Help list");
        let close = super::find::id(tree, page, "Close");
        let sections: Vec<(ItemId, usize)> = tree
            .subtree(page)
            .into_iter()
            .map(|n| &tree.layout.items[n])
            .filter(|i| i.kind == ItemKind::Button && Some(i.id) != close)
            .map(|i| (i.id, (i.id.0 & 0xFF) as usize))
            .filter(|&(_, n)| n > 0)
            .collect();
        if let Some(c) = close {
            hot.insert(c, Hot::Help(HelpHot::Close));
        }
        for &(id, n) in &sections {
            hot.insert(id, Hot::Help(HelpHot::Section(n)));
        }
        HelpView {
            page: Some(page),
            list,
            sections,
            close,
            open: false,
            section: 1,
        }
    }

    /// Shows section `n` of `ui`'s help text in the list and lights its button. A button
    /// without a section in the help file is hidden; one the layout gives no label
    /// (string 3950 + its number, the GWX ninth) shows its section's own title.
    pub(crate) fn show(&mut self, ui: &Ui, state: &mut UiState, n: usize) {
        self.section = n;
        for &(id, k) in &self.sections {
            state.set_lit(id, k == n);
            state.set_visible(id, k <= ui.help.sections.len());
            if ui.strings.get(TITLE + k as u32).is_none()
                && let Some(section) = ui.help.section(k)
            {
                state.set_text(id, section.title.clone());
            }
        }
        let Some(list) = self.list else {
            return;
        };
        let text = ui
            .help
            .section(n)
            .map(|s| s.lines.join("|"))
            .unwrap_or_default();
        state.set_text(list, text);
        state.set_text_tab(list, (ui.help.tab > 0.0).then_some(ui.help.tab));
    }
}

/// Adds the section buttons the layout lacks for the help file's sections: the file may
/// have more sections than the page has buttons (GWX's English file has nine, its layout
/// eight buttons). Each extra button copies the last one and continues the column at the
/// step between the last two (ours: the data gives no position); its id continues the
/// numbering, its label is the section's own title (`HelpView::show`). Safe to call
/// again (after a language change): existing buttons are kept.
pub fn ensure_buttons(ui: &mut Ui) {
    let Some(page) = ui.tree.find_page(PAGE) else {
        return;
    };
    let close = super::find::id(&ui.tree, page, "Close");
    let mut buttons: Vec<(usize, usize)> = ui
        .tree
        .subtree(page)
        .into_iter()
        .filter(|&n| {
            let i = &ui.tree.layout.items[n];
            i.kind == ItemKind::Button && Some(i.id) != close && i.id.0 & 0xFF > 0
        })
        .map(|n| ((ui.tree.layout.items[n].id.0 & 0xFF) as usize, n))
        .collect();
    buttons.sort_unstable();
    let [.., (_, prev), (have, last)] = buttons[..] else {
        return;
    };
    let (prev, last) = (
        ui.tree.layout.items[prev].clone(),
        ui.tree.layout.items[last].clone(),
    );
    let (Some(a), Some(b)) = (prev.pos, last.pos) else {
        return;
    };
    for n in have + 1..=ui.help.sections.len().min(0xFF) {
        let mut item = last.clone();
        item.id = ItemId((last.id.0 & !0xFF) | n as u32);
        item.name = Some(format!("Section {n}"));
        item.text = None;
        item.keys.clear();
        item.pos = Some(opensh_formats::menu::Pos {
            y: b.y + (b.y - a.y) * (n - have) as f32,
            ..b
        });
        if let Some(node) = ui.tree.push_item(item) {
            ui.tree.bring_to_front(node);
        }
    }
}

impl Hud {
    /// The help page is shown.
    pub fn help_open(&self) -> bool {
        self.help.open
    }

    /// Whether the layout has the help page.
    pub fn has_help(&self) -> bool {
        self.help.page.is_some()
    }

    /// The help section shown (1 = the help file's first).
    pub fn help_section(&self) -> usize {
        self.help.section
    }

    /// The help page's section buttons (item, section number) and close button, for
    /// scripted input and tests.
    pub fn help_buttons(&self) -> (Vec<(ItemId, usize)>, Option<ItemId>) {
        (self.help.sections.clone(), self.help.close)
    }

    /// Shows or hides the help page; shown, it opens on the first section.
    pub fn set_help(&mut self, ui: &Ui, open: bool) {
        if self.help.page.is_none() {
            return;
        }
        self.help.open = open;
        self.drag = None;
        self.popup = None;
        if open {
            self.help.show(ui, &mut self.state, 1);
        }
    }

    /// A click on the help page.
    pub(super) fn help_click(&mut self, ui: &Ui, hot: HelpHot) {
        match hot {
            HelpHot::Close => self.set_help(ui, false),
            HelpHot::Section(n) => self.help.show(ui, &mut self.state, n),
        }
    }

    /// Input while the help page is open: only its buttons take the pointer (it covers
    /// the HUD); always taken but for time passing.
    pub(super) fn handle_help(&mut self, ui: &Ui, input: &Input) -> bool {
        let hit = |hud: &Self, x: f32, y: f32| {
            hud.hit(ui, x, y)
                .filter(|id| matches!(hud.hot.get(id), Some(Hot::Help(_))))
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
}
